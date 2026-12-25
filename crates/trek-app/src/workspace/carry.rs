//! A thread's work carried on by another of the user's computers while this one is off, and
//! brought back (`docs/MULTI-MACHINE.md`, "Continuing a thread on another computer"; the wire is
//! `trek_remote`'s `protocol/carry.rs`, git's part `trek_core::carry`). This file is the side a
//! thread leaves from and comes back to; `here` is the side that has it meanwhile.
//!
//! One computer has the thread at any moment. Each keeps a record of it (`Carried`,
//! `Store::carried`), and a thread the other one has is closed here (`carry_closed`): no session
//! starts, nothing sent to it goes out, and nothing takes its transcript or files back. The record
//! that it's going is saved before the one request that hands it over, and an answer that's lost
//! is asked for again (`carry_settle`), so a crash or a dropped connection leaves it with one of
//! them. Only the person moves a thread, and only from here.

mod here;
pub(crate) use here::is_leftover;

use super::{Workspace, WorkspaceEvent};
use gpui_kit::{AsyncApp, Context, Task, WeakEntity};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use trek_core::carry::{self, Blocked, Landing, Way, Work};
use trek_core::lineage::{self, Link};
use trek_core::store::{Item, Thread, ToolStatus, now_ms};
use trek_core::worktree::Worktree;
use trek_core::{HandHolding, RunState, ThreadSource};
use trek_remote as tr;
use trek_remote::client::{Client, ClientError};

/// How often a computer that's still taking a thread is asked again whether it has it.
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// The most of a conversation there that its row here shows (all of it is in the file).
const SHOWN: usize = 100_000;
/// The most of what was told of earlier moves that goes along with another.
const EARLIER: usize = 24_000;
/// The name of a move's files as they're sent, so what's left of one can be told apart.
pub(crate) const FILE_EXT: &str = "trekwork";
/// What a thread's row says about work done elsewhere: `trek-carry:<move id>`.
pub(crate) const ROW: &str = "trek-carry:";

/// What a thread carried on elsewhere starts with unless the person writes something.
pub const CARRY_ON: &str = "Carry on where you left off.";

/// Which computer has a thread's work, as the store keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub(crate) enum Carried {
    /// It went from here to another computer.
    Away(Away),
    /// It went and came back.
    Home(Home),
    /// It came here from another computer.
    Visit(Visit),
    /// Written by a later Trek, or damaged: another computer may have it.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Away {
    pub move_id: String,
    /// The computer it's on, and its name as it went.
    pub host: String,
    pub name: String,
    /// The thread there, once that computer said it has it.
    #[serde(default)]
    pub there: Option<String>,
    pub sent: Work,
    /// The folder it worked in here.
    pub dir: PathBuf,
    /// The person asked for it back, and it isn't here yet.
    #[serde(default)]
    pub returning: bool,
    /// Why it didn't come back when it was last asked for.
    #[serde(default)]
    pub lost: Option<String>,
    /// What was told of moves before this one.
    #[serde(default)]
    pub earlier: String,
    /// The messages that went with it, which wait here until that computer has them.
    #[serde(default)]
    pub went: Vec<String>,
    /// What was known of the thread before, for when it goes on here without that computer.
    #[serde(default)]
    pub before: Option<Box<Carried>>,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Home {
    pub move_id: String,
    pub host: String,
    pub name: String,
    /// What the agent is told of the work done there.
    pub handover: String,
    /// The agent has had it.
    #[serde(default)]
    pub told: bool,
    /// The other computer is still to hear that it's back.
    #[serde(default)]
    pub untold: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Visit {
    pub move_id: String,
    /// The device it came from (as this computer knows it), and its name.
    pub from: String,
    pub name: String,
    pub sent: Work,
    pub step: Step,
    pub handover: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Step {
    /// It's worked on here.
    Here,
    /// Stopped and packed: the other computer is fetching it.
    Packed,
    /// It's back there.
    Gone,
    /// The person kept it here while it was on its way back.
    Kept,
}

/// A move under way here, in memory: Trek quitting now leaves the thread as it was.
struct Busy {
    stage: Stage,
    name: String,
    /// Set once it's called off: what's being packed is put away again.
    off: Arc<AtomicBool>,
    /// What was packed for it, by its move and folder: put away when it's called off.
    packed: Option<(String, PathBuf)>,
    _task: Task<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Ending the session and packing the work.
    Packing,
    /// Sending it: how much of it is there, of 100.
    Sending(u8),
    /// The one request that hands it over is out.
    Asking,
    /// Fetching it back, of 100.
    Fetching(u8),
    /// Putting it in place here.
    Placing,
}

#[derive(Default)]
pub(crate) struct Carries {
    records: HashMap<String, Carried>,
    busy: HashMap<String, Busy>,
    here: here::Taking,
}

/// What the bar in a closed thread's composer says and offers.
#[derive(Debug, Clone, PartialEq)]
pub enum CarryBar {
    /// On its way there, or being fetched back: `cancel` while nothing has changed hands.
    Moving {
        name: String,
        stage: Stage,
        cancel: bool,
    },
    /// `open`: the thread there.
    There {
        name: String,
        open: Option<String>,
        reachable: bool,
        /// Why it can't be fetched from there, if it can't.
        lost: Option<String>,
    },
    /// The other computer hasn't said whether it took it.
    Unsure {
        name: String,
    },
    /// Here, going back to the computer it came from.
    GoingBack {
        name: String,
    },
    BackThere {
        name: String,
    },
    /// Nothing readable says where it is.
    Unknown,
}

/// Why `id` can't go, and what would: read for the sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum CarryReady {
    /// The project there, the access it will have, and whether that's less than here.
    Ready {
        project_id: String,
        access: HandHolding,
        lowered: bool,
    },
    /// That computer hasn't got the project.
    NoProject(String),
    Not(String),
}

/// The folder of a move's files.
fn files_of(move_id: &str) -> PathBuf {
    carry::bundles_dir().join(move_id)
}

/// Make the folder of a move's files, for its user alone.
fn make_files(move_id: &str) -> anyhow::Result<PathBuf> {
    let dir = files_of(move_id);
    trek_private::create_dir(&carry::bundles_dir())?;
    trek_private::create_dir(&dir)?;
    Ok(dir)
}

fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Take away the files of moves that none of the records (`kept`, as the store has them) names:
/// deleted since, or called off as Trek quit. Not today's: another Trek on this data folder may
/// be at one.
fn sweep(kept: &str) {
    let Ok(entries) = std::fs::read_dir(carry::bundles_dir()) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let old = (e.metadata().ok())
            .and_then(|m| m.modified().ok()?.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        if carry::valid_id(&name) && !kept.contains(name.as_str()) && old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// `text` without the secrets agents were given and what reads as one.
fn clean(text: &str) -> String {
    let secrets = trek_core::session_secrets::known();
    let text = trek_core::session_secrets::scrub(text, &secrets);
    crate::share::render::redact_secrets(&text)
}

/// The end of `text`, `max` bytes at most, from the start of a line.
fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut at = text.len() - max;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    let rest = &text[at..];
    rest.find('\n').map_or(rest, |n| &rest[n + 1..])
}

/// How a hand-over file is named to the agent that gets it.
fn where_it_is(whole: Option<&Path>) -> String {
    whole.map_or_else(String::new, |p| {
        format!(
            " The whole conversation from there is in “{}”: search it when you need an exact error, path, number or command from it.",
            p.display()
        )
    })
}

/// `handover` without the words that name `file` of move `move_id`.
fn without_file(handover: &str, move_id: &str, file: &str) -> String {
    handover.replace(&where_it_is(Some(&files_of(move_id).join(file))), "")
}

fn percent(done: u64, total: u64) -> u8 {
    (done.min(total) * 100).checked_div(total).unwrap_or(100) as u8
}

/// `client`'s error for a person: what the other computer said, or what went wrong on the way.
fn said_by(e: &ClientError) -> String {
    match e {
        ClientError::Server { message, .. } => message.clone(),
        ClientError::TooLarge(_) => {
            format!(
                "It's more than {}, the most Trek sends at once",
                tr::upload_size_words(tr::MAX_UPLOAD)
            )
        }
        other => other.to_string(),
    }
}

/// Whether nobody can tell from `e` what the other computer did.
fn unsure(e: &ClientError) -> bool {
    matches!(
        e,
        ClientError::Disconnected | ClientError::Stopped(_) | ClientError::Unexpected(_)
    )
}

fn code_of(e: &ClientError) -> Option<tr::ErrorCode> {
    match e {
        ClientError::Server { code, .. } => Some(*code),
        _ => None,
    }
}

/// What goes, as it's put together here.
struct Trip {
    id: String,
    move_id: String,
    host: String,
    name: String,
    project_id: String,
    message: String,
    access: HandHolding,
    /// As in [`Away::went`].
    went: Vec<String>,
    client: Arc<Client>,
    dir: PathBuf,
    off: Arc<AtomicBool>,
}

/// How handing a thread over ended.
enum Went {
    There(String),
    /// It didn't go, and is here as it was.
    Not(String),
    Unsure,
}

/// How fetching it back ended.
enum Came {
    Home {
        pack: Box<tr::CarryPack>,
        place: Place,
    },
    /// It's still there: `stay`, that computer is to hear so.
    Not {
        why: String,
        stay: bool,
    },
    /// That computer hasn't got it to give.
    Lost(String),
    Unsure,
}

/// Where the work was put.
enum Place {
    /// In the folder it left.
    Same,
    /// That folder changed meanwhile, or is gone: in a worktree of its own.
    Worktree(Worktree),
}

impl Workspace {
    // ---- records ----

    /// Read the records at launch, before anything is sent or opened.
    pub(super) fn load_carried(&mut self, cx: &mut Context<Self>) {
        let rows = self.store.carried().unwrap_or_else(|e| {
            tracing::warn!("read which computers have which threads: {e:#}");
            vec![]
        });
        let kept: String = rows.iter().map(|(_, data)| data.as_str()).collect();
        self.carries.records = rows
            .into_iter()
            .map(|(id, data)| (id, serde_json::from_str(&data).unwrap_or(Carried::Unknown)))
            .collect();
        // One that can't be read may be any of them.
        if !(self.carries.records.values()).any(|c| *c == Carried::Unknown) {
            cx.background_executor()
                .spawn(async move { sweep(&kept) })
                .detach();
        }
    }

    pub(crate) fn carried(&self, id: &str) -> Option<&Carried> {
        self.carries.records.get(id)
    }

    /// Keep `record` for thread `id` (`None`: it's an ordinary thread). Says whether it's saved:
    /// nothing is asked of another computer on the strength of one that isn't.
    fn keep_carried(&mut self, id: &str, record: Option<Carried>) -> bool {
        let data = match &record {
            Some(r) => match serde_json::to_string(r) {
                Ok(d) => Some(d),
                Err(e) => {
                    tracing::warn!("write which computer has {id}: {e}");
                    return false;
                }
            },
            None => None,
        };
        if let Err(e) = self.store.set_carried(id, data.as_deref()) {
            tracing::warn!("keep which computer has {id}: {e:#}");
            return false;
        }
        match record {
            Some(r) => self.carries.records.insert(id.to_string(), r),
            None => self.carries.records.remove(id),
        };
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.threads_gen += 1;
        true
    }

    fn away(&self, id: &str) -> Option<&Away> {
        match self.carried(id)? {
            Carried::Away(a) => Some(a),
            _ => None,
        }
    }

    /// Whether another computer has thread `id`, or it's on its way: nothing here may work on it.
    pub fn carry_closed(&self, id: &str) -> bool {
        self.carries.busy.contains_key(id)
            || match self.carried(id) {
                Some(Carried::Away(_) | Carried::Unknown) => true,
                Some(Carried::Visit(v)) => matches!(v.step, Step::Packed | Step::Gone),
                Some(Carried::Home(_)) | None => false,
            }
    }

    /// Why thread `id` takes no messages, for an agent or a phone that sent it one.
    pub fn carry_closed_why(&self, id: &str) -> Option<String> {
        if !self.carry_closed(id) {
            return None;
        }
        if let Some(b) = self.carries.busy.get(id) {
            return Some(match b.stage {
                Stage::Fetching(_) | Stage::Placing => {
                    format!("This thread is coming back from {}.", b.name)
                }
                _ => format!("This thread is moving to {}.", b.name),
            });
        }
        Some(match self.carried(id) {
            Some(Carried::Away(a)) => format!("This thread is on {} now.", a.name),
            Some(Carried::Visit(v)) if v.step == Step::Gone => {
                format!("This thread is back on {}.", v.name)
            }
            Some(Carried::Visit(v)) => format!("This thread is going back to {}.", v.name),
            _ => "This thread is on another computer.".into(),
        })
    }

    /// Say so in a toast, for something the person did here. True when it's closed.
    pub(super) fn carry_refuses(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(message) = self.carry_closed_why(id) else {
            return false;
        };
        cx.emit(WorkspaceEvent::Toast {
            message,
            undo: None,
        });
        true
    }

    /// The thread here that went to machine thread `remote` (a local id, `machines::local_id`).
    pub fn carry_home_of(&self, remote: &str) -> Option<String> {
        let (host, tid) = crate::machines::split_id(remote)?;
        self.carries.records.iter().find_map(|(id, c)| match c {
            Carried::Away(a) if a.host == host && a.there.as_deref() == Some(tid) => {
                Some(id.clone())
            }
            _ => None,
        })
    }

    pub fn carry_bar(&self, id: &str) -> Option<CarryBar> {
        if let Some(b) = self.carries.busy.get(id) {
            return Some(CarryBar::Moving {
                name: b.name.clone(),
                stage: b.stage,
                cancel: matches!(b.stage, Stage::Packing | Stage::Sending(_)),
            });
        }
        Some(match self.carried(id)? {
            Carried::Away(a) => match &a.there {
                Some(tid) => CarryBar::There {
                    name: a.name.clone(),
                    open: Some(crate::machines::local_id(&a.host, tid))
                        .filter(|r| self.thread(r).is_some()),
                    reachable: self.machines.get(&a.host).is_some_and(|m| m.reachable()),
                    lost: a.lost.clone(),
                },
                None => CarryBar::Unsure {
                    name: a.name.clone(),
                },
            },
            Carried::Visit(v) => match v.step {
                Step::Packed => CarryBar::GoingBack {
                    name: v.name.clone(),
                },
                Step::Gone => CarryBar::BackThere {
                    name: v.name.clone(),
                },
                Step::Here | Step::Kept => return None,
            },
            Carried::Home(_) => return None,
            Carried::Unknown => CarryBar::Unknown,
        })
    }

    // ---- what the agent is told ----

    /// What a session of `id` that starts without its agent's own history is told of the work on
    /// other computers, ahead of the recap.
    pub(super) fn carry_recap(&self, id: &str) -> Option<String> {
        match self.carried(id)? {
            Carried::Visit(v) => Some(v.handover.clone()),
            Carried::Home(h) if h.told => Some(h.handover.clone()),
            Carried::Away(a) => Some(a.earlier.clone()),
            _ => None,
        }
        .filter(|t| !t.is_empty())
    }

    /// The first message after the thread came back goes with what happened there.
    pub(super) fn carry_prompt(&mut self, id: &str, text: String) -> String {
        // A command goes as typed, or the agent wouldn't know it for one.
        if text.trim_start().starts_with('/') {
            return text;
        }
        let Some(Carried::Home(h)) = self.carried(id).filter(|_| !self.carry_closed(id)) else {
            return text;
        };
        if h.told || h.handover.is_empty() {
            return text;
        }
        let mut h = h.clone();
        h.told = true;
        let told = format!("{}\n\nThe user's message now:\n\n{text}", h.handover);
        self.keep_carried(id, Some(Carried::Home(h)));
        told
    }

    /// Where the conversations from other computers are, for `id`'s agent to read.
    pub(super) fn carry_read_dir(&self, id: &str) -> Option<PathBuf> {
        let move_id = match self.carried(id)? {
            Carried::Visit(v) => &v.move_id,
            Carried::Home(h) => &h.move_id,
            _ => return None,
        };
        Some(files_of(move_id)).filter(|d| d.is_dir())
    }

    // ---- whether it can go ----

    /// Whether thread `id` is one the person could carry on elsewhere with its work: an ordinary
    /// thread of their own, in a repository. Others only have their words sent
    /// (`continue_on_machine`).
    pub fn can_carry(&self, id: &str) -> bool {
        let Some(t) = self.thread(id) else {
            return false;
        };
        !crate::machines::is_remote(id)
            && t.parent_id.is_none()
            && t.side_of.is_none()
            && !t.editor_chat
            && t.source == ThreadSource::Trek
            && !self.held_for_muse(id)
            && self.thread_bot(id).is_none()
            && !(t.cwd.as_deref()).is_some_and(super::study::is_study_folder)
            && super::in_repo(t.cwd.as_deref())
    }

    /// Whether `id` can go to machine `host` now.
    pub fn carry_ready(&self, id: &str, host: &str) -> CarryReady {
        let not = |why: String| CarryReady::Not(why);
        let (Some(t), Some(m)) = (self.thread(id), self.machines.get(host)) else {
            return not("That computer isn't paired any more.".into());
        };
        let name = &m.entry.name;
        if let Some(why) = self.carry_closed_why(id) {
            return not(why);
        }
        if let Some(why) = self.machine_unavailable_why(host) {
            return not(why);
        }
        if !m.entry.paired.serves(tr::feature::CARRY) {
            return not(format!("{name} needs a newer Trek for this."));
        }
        if !self.can_carry(id) {
            return not("This thread can't go to another computer.".into());
        }
        // The computer it came from asks this one for it.
        if let Some(Carried::Visit(v)) = self.carried(id)
            && v.step != Step::Kept
        {
            return not(format!(
                "It came from {}. Bring it back there first.",
                v.name
            ));
        }
        if self.secret_muse_behind(id) {
            return not("Muse had a say in this thread, so it stays on this computer.".into());
        }
        if self.live.get(id).is_some_and(|l| l.preparing || l.removing) {
            return not("Its worktree is still being made.".into());
        }
        if let Some(other) = (t.cwd.as_deref()).and_then(|c| self.working_in_checkout(c, id)) {
            return not(format!(
                "“{other}” is working in the same folder. Wait for it, or stop it."
            ));
        }
        if !m.agents.iter().any(|a| a.key == t.agent.key()) {
            return not(format!(
                "{} isn't set up on {name}.",
                t.agent.display_name()
            ));
        }
        let Some(project) = self.project_dir(t) else {
            return not("This thread has no project.".into());
        };
        let project_name = self.project_name(&project);
        let Some(project_id) = m.project_for(&project, &project_name) else {
            return CarryReady::NoProject(project_name);
        };
        let lowered = t.hand_holding == HandHolding::FullAccess && !m.full_access;
        CarryReady::Ready {
            project_id,
            access: match lowered {
                true => HandHolding::AutoAcceptEdits,
                false => t.hand_holding,
            },
            lowered,
        }
    }

    /// The message it would start with there: what waits in its queue, or `CARRY_ON`.
    pub fn carry_message(&self, id: &str) -> String {
        let queued = self.carry_queued(id);
        match queued.is_empty() {
            true => CARRY_ON.to_string(),
            false => queued.join("\n\n"),
        }
    }

    /// The person's queued messages that go along (not those with pictures).
    fn carry_queued(&self, id: &str) -> Vec<String> {
        self.live.get(id).map_or_else(Vec::new, |l| {
            (l.queued.iter())
                .filter(|q| !q.from_agent() && q.images.is_empty())
                .map(|q| q.text.clone())
                .collect()
        })
    }

    // ---- going ----

    /// Carry thread `id` on on machine `host`, starting with `message`: its session here ends, its
    /// commits and changed files go there, and it's closed here until it's brought back.
    pub fn carry_to(
        &mut self,
        id: &str,
        host: &str,
        message: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (project_id, access) = match self.carry_ready(id, host) {
            CarryReady::Ready {
                project_id, access, ..
            } => (project_id, access),
            CarryReady::NoProject(p) => return Err(format!("{p} isn't on that computer yet.")),
            CarryReady::Not(why) => return Err(why),
        };
        let message = message.trim().to_string();
        if message.is_empty() {
            return Err("Say what to do next there.".into());
        }
        let (Some(dir), Some((name, client))) = (
            self.thread(id).and_then(|t| t.cwd.clone()),
            (self.machines.get(host)).and_then(|m| Some((m.entry.name.clone(), m.client.clone()?))),
        ) else {
            return Err("That computer isn't connected.".into());
        };
        self.ensure_loaded(id, cx);
        let mut went = self.carry_queued(id);
        // Kept as any message not sent yet, so it's back in the composer if the thread doesn't go.
        if message != CARRY_ON && message != went.join("\n\n") {
            let live = self.live.entry(id.to_string()).or_default();
            live.left_over
                .push(trek_core::queue::Queued::new(message.clone(), vec![]));
            went.push(message.clone());
            self.unsent_changed();
        }
        let off = Arc::new(AtomicBool::new(false));
        let trip = Trip {
            id: id.to_string(),
            move_id: uuid::Uuid::new_v4().to_string(),
            host: host.to_string(),
            name: name.clone(),
            project_id,
            message,
            access,
            went,
            client,
            dir,
            off: off.clone(),
        };
        // Closed from here on, so that the turn's end sends nothing on.
        let thread = id.to_string();
        self.carries.busy.insert(
            thread.clone(),
            Busy {
                stage: Stage::Packing,
                name,
                off,
                packed: Some((trip.move_id.clone(), trip.dir.clone())),
                _task: Task::ready(()),
            },
        );
        let ended = self.carry_stop(id, cx);
        let task = cx.spawn(async move |this, cx| {
            for e in ended {
                e.await;
            }
            let _ = this.update(cx, |ws, cx| ws.carry_stopped(&trip.id, cx));
            let went = go(&this, cx, &trip).await;
            let _ = this.update(cx, |ws, cx| ws.carry_went(&trip, went, cx));
        });
        if let Some(b) = self.carries.busy.get_mut(&thread) {
            b._task = task;
        }
        cx.notify();
        Ok(())
    }

    /// End `id`'s session and its sub-agents': done once nothing of theirs writes in the folder.
    /// Then `carry_stopped`: the last thing a session says can still make its thread look at work.
    fn carry_stop(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<Task<()>> {
        // A pause would send it on by itself once it's over.
        self.stop_waiting(id, cx);
        self.mutate_thread(id, cx, |t| t.paused = None);
        let mut all = vec![id.to_string()];
        let mut at = 0;
        while let Some(parent) = all.get(at).cloned() {
            let kids = (self.threads.iter())
                .filter(|t| t.parent_id.as_deref() == Some(&parent) && !all.contains(&t.id))
                .map(|t| t.id.clone())
                .collect::<Vec<_>>();
            all.extend(kids);
            at += 1;
        }
        for t in &all {
            // A turn that ends with its session was stopped, not lost.
            if let Some(l) = self.live.get_mut(t) {
                l.stop_asked = l.turn_started;
            }
        }
        all.iter().map(|t| self.end_session(t, cx)).collect()
    }

    fn carry_stopped(&mut self, id: &str, cx: &mut Context<Self>) {
        self.stop_children(id, cx);
        self.stop_session(id, cx);
        self.leave_behind(id);
        self.forget_interrupted(id);
    }

    /// Change what the bar says of `id`'s move.
    fn carry_stage(&mut self, id: &str, stage: Stage, cx: &mut Context<Self>) {
        if let Some(b) = self.carries.busy.get_mut(id).filter(|b| b.stage != stage) {
            b.stage = stage;
            cx.notify();
        }
    }

    /// Call a move off while the work is still being packed or sent.
    pub fn carry_cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        let going = (self.carries.busy.get(id))
            .is_some_and(|b| matches!(b.stage, Stage::Packing | Stage::Sending(_)));
        if !going {
            return;
        }
        if let Some(b) = self.carries.busy.remove(id) {
            b.off.store(true, Ordering::SeqCst);
            if let Some((move_id, dir)) = b.packed {
                self.carry_put_away(&move_id, &dir, cx);
            }
        }
        self.carry_stopped(id, cx);
        self.carry_open_again(id, cx);
    }

    /// The thread is worked on here again: what was held for it comes back to the composer, and
    /// what others sent it goes in.
    fn carry_open_again(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.threads_gen += 1;
        self.hand_back_queued(id, cx);
        self.deliver_wakes(id, cx);
        cx.notify();
    }

    fn carry_went(&mut self, trip: &Trip, went: Went, cx: &mut Context<Self>) {
        let id = trip.id.as_str();
        self.carries.busy.remove(id);
        match went {
            Went::There(tid) => self.carry_arrived(id, &tid, cx),
            Went::Not(why) => self.carry_never_went(id, &trip.name, &why, cx),
            Went::Unsure => {
                // Back already, it can say.
                self.carry_settle(&trip.host.clone(), cx);
            }
        }
        cx.notify();
    }

    /// The other computer has `id`, as its thread `tid`.
    fn carry_arrived(&mut self, id: &str, tid: &str, cx: &mut Context<Self>) {
        let Some(mut away) = self.away(id).cloned() else {
            return;
        };
        away.there = Some(tid.to_string());
        let remote = crate::machines::local_id(&away.host, tid);
        let row = lineage::row(Link::ContinuedIn, &remote, &format!("on {}", away.name));
        let move_id = away.move_id.clone();
        // What went with it isn't waiting here any more; what came since still is. After a
        // restart they're one message, kept for the composer.
        let key = format!("thread:{id}");
        self.unsent.reword(&key, &away.went.join("\n\n"), "");
        if let Some(l) = self.live.get_mut(id) {
            for text in std::mem::take(&mut away.went) {
                let same = |q: &trek_core::queue::Queued| {
                    !q.from_agent() && q.images.is_empty() && q.text == text
                };
                if let Some(at) = l.queued.iter().position(same) {
                    l.queued.remove(at);
                } else if let Some(at) = l.left_over.iter().position(same) {
                    l.left_over.remove(at);
                }
            }
        }
        self.keep_carried(id, Some(Carried::Away(away)));
        self.unsent_changed();
        self.carry_say(id, row, cx);
        remove(&files_of(&move_id).join("out.bundle"));
        cx.notify();
    }

    /// It didn't go: the thread is here as it was.
    fn carry_never_went(&mut self, id: &str, name: &str, why: &str, cx: &mut Context<Self>) {
        if let Some(a) = self.away(id).cloned() {
            self.carry_put_away(&a.move_id, &a.dir, cx);
            self.keep_carried(id, a.before.map(|b| *b));
        }
        cx.emit(WorkspaceEvent::Failure {
            message: format!("Couldn't continue on {name}: {why}"),
        });
        self.carry_open_again(id, cx);
    }

    /// Take away what was packed for move `move_id`, in the repository and beside it.
    fn carry_put_away(&self, move_id: &str, dir: &Path, cx: &mut Context<Self>) {
        let (move_id, dir) = (move_id.to_string(), dir.to_path_buf());
        cx.background_executor()
            .spawn(async move {
                let _ = carry::forget(&dir, &move_id);
                remove(&files_of(&move_id).join("out.bundle"));
                remove(&files_of(&move_id).join("home.bundle"));
            })
            .detach();
    }

    /// Put `row` at the end of `id`'s transcript, once.
    fn carry_say(&mut self, id: &str, row: Item, cx: &mut Context<Self>) {
        self.ensure_loaded(id, cx);
        let Item::Tool { id: row_id, .. } = &row else {
            return;
        };
        let live = self.live.entry(id.to_string()).or_default();
        let there = (live.items.iter()).any(|i| matches!(i, Item::Tool { id, .. } if id == row_id));
        if !there {
            live.items.push(row);
            live.revision += 1;
        }
        self.persist_items(id, cx);
    }

    // ---- once the other computer answers again ----

    /// Machine `host` can be asked again: threads whose move it hadn't answered for are settled,
    /// those on their way back go on coming, and it hears of those that are back.
    pub(crate) fn carry_settle(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(client) = (self.machines.get(host))
            .filter(|m| m.reachable())
            .and_then(|m| m.client.clone())
        else {
            return;
        };
        let mine: Vec<(String, Carried)> = (self.carries.records.iter())
            .filter(|(id, _)| !self.carries.busy.contains_key(*id))
            .filter(|(_, c)| match c {
                Carried::Away(a) => a.host == host && (a.there.is_none() || a.returning),
                Carried::Home(h) => h.host == host && h.untold,
                _ => false,
            })
            .map(|(id, c)| (id.clone(), c.clone()))
            .collect();
        for (id, record) in mine {
            match record {
                Carried::Away(a) if a.there.is_none() => self.carry_ask_whether(&id, &a, cx),
                Carried::Away(_) => self.carry_bring_back(&id, cx),
                Carried::Home(h) => self.carry_tell_done(&id, &h, client.clone(), cx),
                _ => {}
            }
        }
    }

    /// Ask the other computer whether it took `id`, until it says.
    fn carry_ask_whether(&mut self, id: &str, away: &Away, cx: &mut Context<Self>) {
        let Some(client) = self.machines.get(&away.host).and_then(|m| m.client.clone()) else {
            return;
        };
        let (thread, move_id, name) = (id.to_string(), away.move_id.clone(), away.name.clone());
        let task = cx.spawn(async move |this, cx| {
            let said = loop {
                match client.carry_state(&move_id).await {
                    // Still at it.
                    Err(e) if code_of(&e) == Some(tr::ErrorCode::Conflict) => {
                        cx.background_executor().timer(ASK_AGAIN).await;
                    }
                    said => break said,
                }
            };
            let _ = this.update(cx, |ws, cx| {
                ws.carries.busy.remove(&thread);
                match said {
                    Ok(tid) => ws.carry_arrived(&thread, &tid, cx),
                    Err(e) if code_of(&e) == Some(tr::ErrorCode::NotFound) => ws.carry_never_went(
                        &thread,
                        &name,
                        "the connection dropped on the way. Try again.",
                        cx,
                    ),
                    // It dropped again: asked when it's back.
                    Err(e) => tracing::info!("carry {thread}: {e}"),
                }
                cx.notify();
            });
        });
        self.carries.busy.insert(
            id.to_string(),
            Busy {
                stage: Stage::Asking,
                name: away.name.clone(),
                off: Default::default(),
                packed: None,
                _task: task,
            },
        );
        cx.notify();
    }

    /// Tell the other computer that `id` is back here.
    fn carry_tell_done(
        &mut self,
        id: &str,
        home: &Home,
        client: Arc<Client>,
        cx: &mut Context<Self>,
    ) {
        let (id, move_id, name) = (id.to_string(), home.move_id.clone(), home.name.clone());
        cx.spawn(async move |this, cx| {
            let said = client.carry_done(&move_id).await;
            let _ = this.update(cx, |ws, cx| {
                let kept = match said {
                    Ok(()) => false,
                    // Its thread was deleted there: nothing to close.
                    Err(e) if code_of(&e) == Some(tr::ErrorCode::NotFound) => false,
                    Err(e) if code_of(&e) == Some(tr::ErrorCode::Conflict) => true,
                    Err(e) => {
                        tracing::info!("carry {id} done: {e}");
                        return;
                    }
                };
                if let Some(Carried::Home(h)) = ws.carried(&id)
                    && h.move_id == move_id
                {
                    let mut h = h.clone();
                    h.untold = false;
                    ws.keep_carried(&id, Some(Carried::Home(h)));
                }
                if kept {
                    cx.emit(WorkspaceEvent::Toast {
                        message: format!(
                            "It was kept on {name} too, so the two go on apart from here."
                        ),
                        undo: None,
                    });
                }
            });
        })
        .detach();
    }

    // ---- coming back ----

    /// Bring thread `id` back: its agent there stops, and what it did comes here. Out of reach, it
    /// says so and nothing changes.
    pub fn carry_bring_back(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.carries.busy.contains_key(id) {
            return;
        }
        let Some(mut away) = self.away(id).filter(|a| a.there.is_some()).cloned() else {
            return;
        };
        if let Some(message) = self.machine_unavailable_why(&away.host) {
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            });
            return;
        }
        let (Some(client), Some(project)) = (
            self.machines.get(&away.host).and_then(|m| m.client.clone()),
            self.thread(id).and_then(|t| self.project_dir(t)),
        ) else {
            return;
        };
        // Kept, so that a dropped connection or a restart goes on with it.
        away.returning = true;
        away.lost = None;
        if !self.keep_carried(id, Some(Carried::Away(away.clone()))) {
            cx.emit(WorkspaceEvent::Failure {
                message: format!(
                    "Couldn't bring it back from {}: Trek couldn't save.",
                    away.name
                ),
            });
            return;
        }
        let thread = id.to_string();
        let name = away.name.clone();
        let task = cx.spawn(async move |this, cx| {
            let came = come(&this, cx, &thread, &away, &project, &client).await;
            let stay = matches!(came, Came::Not { stay: true, .. });
            let _ = this.update(cx, |ws, cx| ws.carry_came(&thread, &away, came, cx));
            if stay {
                let _ = client.carry_stay(&away.move_id).await;
            }
        });
        self.carries.busy.insert(
            id.to_string(),
            Busy {
                stage: Stage::Fetching(0),
                name,
                off: Default::default(),
                packed: None,
                _task: task,
            },
        );
        cx.notify();
    }

    fn carry_came(&mut self, id: &str, away: &Away, came: Came, cx: &mut Context<Self>) {
        self.carries.busy.remove(id);
        let mut still = away.clone();
        still.returning = false;
        match came {
            Came::Home { pack, place } => return self.carry_is_home(id, away, *pack, place, cx),
            Came::Not { why, .. } => {
                still.lost = Some(why.clone());
                self.keep_carried(id, Some(Carried::Away(still)));
                cx.emit(WorkspaceEvent::Failure {
                    message: format!("Couldn't bring it back from {}: {why}", away.name),
                });
            }
            Came::Lost(why) => {
                still.lost = Some(why);
                self.keep_carried(id, Some(Carried::Away(still)));
            }
            // It goes on once that computer answers (`carry_settle`), perhaps by now.
            Came::Unsure => {
                let host = away.host.clone();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ASK_AGAIN).await;
                    let _ = this.update(cx, |ws, cx| ws.carry_settle(&host, cx));
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// The work is in place: the thread opens again, and the other computer hears so.
    fn carry_is_home(
        &mut self,
        id: &str,
        away: &Away,
        pack: tr::CarryPack,
        place: Place,
        cx: &mut Context<Self>,
    ) {
        let whole = files_of(&away.move_id).join("home.md");
        let mut handover = format!(
            "This conversation went on for a while on another of the user's computers, {}, and is back here. The commits and changed files from there are in place here now, uncommitted where they were.{}",
            away.name,
            where_it_is(whole.is_file().then_some(whole.as_path())),
        );
        let mut detail = match pack.stays.len() {
            0 => String::new(),
            1 => format!("{} stayed there", pack.stays[0]),
            n => format!("{n} files stayed there: {}", pack.stays.join(", ")),
        };
        if let Place::Worktree(wt) = &place {
            handover.push_str(&format!(
                " The folder this thread had changed meanwhile, so they're in a worktree of its own: {}.",
                wt.path.display()
            ));
            let moved = format!("in {}, as the folder here changed meanwhile", wt.branch);
            detail = match detail.is_empty() {
                true => moved,
                false => format!("{moved}. {detail}"),
            };
        }
        handover.push_str("\n\n");
        handover.push_str(&clean(&pack.handover));
        if !away.earlier.is_empty() {
            handover = format!("{}\n\n{handover}", tail(&away.earlier, EARLIER));
        }
        let output = std::fs::read_to_string(&whole).unwrap_or_default();
        let row = Item::Tool {
            id: format!("{ROW}{}", away.move_id),
            title: format!("Worked on {}", away.name),
            detail,
            output: tail(&output, SHOWN).to_string(),
            status: ToolStatus::Done,
        };
        if let Place::Worktree(wt) = place {
            // Agents keep their sessions by folder, and rewinds go by the one it had.
            self.mutate_thread(id, cx, |t| {
                t.cwd = Some(wt.path.clone());
                t.worktree = Some(wt);
                t.native_id = None;
                t.native_at = None;
                t.reopen = None;
            });
            if let Some(l) = self.live.get_mut(id) {
                l.mark = None;
            }
        }
        self.mutate_thread(id, cx, |t| {
            t.run_state = RunState::Idle;
            t.updated_at = now_ms();
        });
        self.carry_say(id, row, cx);
        let home = Home {
            move_id: away.move_id.clone(),
            host: away.host.clone(),
            name: away.name.clone(),
            handover,
            told: false,
            untold: true,
        };
        // Not saved, the other computer still has it as far as anyone can tell after a restart.
        if !self.keep_carried(id, Some(Carried::Home(home.clone()))) {
            let mut still = away.clone();
            still.returning = false;
            still.lost = Some("Trek couldn't save".into());
            self.carries
                .records
                .insert(id.to_string(), Carried::Away(still));
            cx.notify();
            return;
        }
        self.carry_put_away(&away.move_id, &away.dir, cx);
        if let Some(cwd) = self.thread(id).and_then(|t| t.cwd.clone()) {
            self.refresh_git_at(cwd, cx);
        }
        if let Some(client) = self.machines.get(&away.host).and_then(|m| m.client.clone()) {
            self.carry_tell_done(id, &home, client, cx);
        }
        self.carry_open_again(id, cx);
    }

    /// Open `id` here as it left, without the work done there: the person's choice when that
    /// computer can't be asked (`carry_bar`). The two go on apart from then on.
    pub fn carry_take_back(&mut self, id: &str, cx: &mut Context<Self>) {
        let away = match self.carried(id) {
            Some(Carried::Away(a)) => Some(a.clone()),
            Some(Carried::Unknown) => None,
            _ => return,
        };
        if self.carries.busy.contains_key(id) {
            return;
        }
        if let Some(a) = &away {
            self.carry_put_away(&a.move_id, &a.dir, cx);
        }
        self.keep_carried(id, away.and_then(|a| a.before).map(|b| *b));
        self.carry_open_again(id, cx);
    }
}

/// Wait until `id`'s conversation is read, and hand it to `f`.
async fn with_loaded<T>(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncApp,
    id: &str,
    f: impl FnOnce(&mut Workspace, &mut Context<Workspace>) -> T,
) -> Option<T> {
    this.update(cx, |ws, cx| ws.ensure_loaded(id, cx)).ok()?;
    for _ in 0..400 {
        let loaded = this
            .read_with(cx, |ws, _| {
                ws.live.get(id).is_some_and(|l| l.loaded && !l.loading)
            })
            .ok()?;
        if loaded {
            return this.update(cx, f).ok();
        }
        cx.background_executor()
            .timer(Duration::from_millis(25))
            .await;
    }
    None
}

/// Where a file's progress is heard: each step moves `id`'s bar.
fn progress(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncApp,
    id: &str,
    stage: fn(u8) -> Stage,
) -> impl FnMut(u64, u64) + Send + 'static {
    let (tx, rx) = async_channel::unbounded::<u8>();
    let (this, id) = (this.clone(), id.to_string());
    cx.spawn(async move |cx| {
        while let Ok(p) = rx.recv().await {
            if this
                .update(cx, |ws, cx| ws.carry_stage(&id, stage(p), cx))
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
    let mut last = None;
    move |done, total| {
        let p = percent(done, total);
        if last != Some(p) {
            last = Some(p);
            let _ = tx.try_send(p);
        }
    }
}

/// Hand a thread over (`carry_on`). Everything up to `carry_take` can be called off or fail and
/// leave nothing behind.
async fn go(this: &WeakEntity<Workspace>, cx: &mut AsyncApp, trip: &Trip) -> Went {
    let not = |e: &dyn std::fmt::Display| Went::Not(e.to_string());
    // What the agent and the row there say, now that its last turn is over.
    let told = with_loaded(this, cx, &trip.id, |ws, _| ws.carry_take_of(trip)).await;
    let Some(Some((mut take, whole, earlier, before))) = told else {
        return Went::Not("its conversation couldn't be read".into());
    };
    let bg = cx.background_executor().clone();
    let dir = trip.dir.clone();
    let asked = bg
        .spawn(async move {
            match carry::blocked(&dir) {
                Some(b) => Err(blocked_words(b).to_string()),
                None => carry::ask_about(&dir).map_err(|e| e.to_string()),
            }
        })
        .await;
    let commits = match asked {
        Ok(c) => c,
        Err(why) => return Went::Not(why),
    };
    let known = match trip.client.carry_ask(&trip.project_id, commits).await {
        Ok(known) => known,
        Err(e) => return not(&said_by(&e)),
    };
    if known.is_empty() {
        return Went::Not(format!(
            "its copy of this project shares no commit with the one here. Pull it on {}, or push from here, then try again.",
            trip.name
        ));
    }
    let (dir, move_id, off) = (trip.dir.clone(), trip.move_id.clone(), trip.off.clone());
    let packed = bg
        .spawn(async move {
            let files = make_files(&move_id)?;
            let bundle = files.join(format!("work.{FILE_EXT}"));
            let talk = files.join(format!("conversation.{FILE_EXT}"));
            trek_private::write(&talk, clean(&whole).as_bytes())?;
            let pack = carry::pack(&dir, &move_id, Way::Out, &known, &bundle);
            // Called off meanwhile: nothing of it stays.
            if off.load(Ordering::SeqCst) || pack.is_err() {
                let _ = carry::forget(&dir, &move_id);
                let _ = std::fs::remove_dir_all(&files);
            }
            anyhow::Ok((pack?, bundle, talk))
        })
        .await;
    let (pack, bundle, talk) = match packed {
        Ok(p) => p,
        Err(e) => return not(&format!("{e:#}")),
    };
    // Whatever becomes of it, what's sent isn't kept here.
    let _gone = Leftovers {
        files: vec![bundle.clone(), talk.clone()],
    };
    let from = crate::machines::this_name();
    let mut sent = vec![];
    for (path, tell) in [(talk, false), (bundle, true)] {
        let client = trip.client.clone();
        let from = from.clone();
        let mut heard = tell.then(|| progress(this, cx, &trip.id, Stage::Sending));
        let up = bg
            .spawn(async move {
                client
                    .upload_file(&path, &from, false, |done, total| {
                        if let Some(h) = &mut heard {
                            h(done, total)
                        }
                    })
                    .await
            })
            .await;
        match up {
            Ok(u) => sent.push(u.upload_id),
            Err(e) => {
                forget_later(&bg, &trip.dir, &trip.move_id);
                return not(&said_by(&e));
            }
        }
    }
    take.work = work_out(&pack.work);
    take.bundle = sent.pop().unwrap_or_default();
    take.transcript = sent.pop();
    // Kept first: from here on only the other computer can say who has it.
    let away = Away {
        move_id: trip.move_id.clone(),
        host: trip.host.clone(),
        name: trip.name.clone(),
        there: None,
        sent: pack.work,
        dir: trip.dir.clone(),
        returning: false,
        lost: None,
        earlier,
        went: trip.went.clone(),
        before,
        at: now_ms(),
    };
    let kept = this.update(cx, |ws, cx| {
        let reachable = (ws.machines.get(&trip.host)).is_some_and(|m| m.reachable());
        let kept = reachable && ws.keep_carried(&trip.id, Some(Carried::Away(away)));
        if kept {
            ws.carry_stage(&trip.id, Stage::Asking, cx);
        }
        (reachable, kept)
    });
    match kept {
        Ok((_, true)) => {}
        Ok((false, _)) => {
            forget_later(&bg, &trip.dir, &trip.move_id);
            return Went::Not("it stopped answering.".into());
        }
        _ => {
            forget_later(&bg, &trip.dir, &trip.move_id);
            return Went::Not("Trek couldn't save.".into());
        }
    }
    match trip.client.carry_take(take).await {
        Ok(tid) => Went::There(tid),
        Err(e) if unsure(&e) => Went::Unsure,
        Err(e) => not(&said_by(&e)),
    }
}

/// Files that go once this does.
struct Leftovers {
    files: Vec<PathBuf>,
}

impl Drop for Leftovers {
    fn drop(&mut self) {
        for f in &self.files {
            remove(f);
        }
    }
}

fn forget_later(bg: &gpui_kit::BackgroundExecutor, dir: &Path, move_id: &str) {
    let (dir, move_id) = (dir.to_path_buf(), move_id.to_string());
    bg.spawn(async move {
        let _ = carry::forget(&dir, &move_id);
        let _ = std::fs::remove_dir_all(files_of(&move_id));
    })
    .detach();
}

/// Fetch a thread's work back and put it in place (`carry_bring_back`).
async fn come(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncApp,
    id: &str,
    away: &Away,
    project: &Path,
    client: &Arc<Client>,
) -> Came {
    let move_id = away.move_id.clone();
    let pack = match client.carry_back(&move_id).await {
        Ok(p) => p,
        Err(e) if unsure(&e) => return Came::Unsure,
        Err(e) => {
            return match code_of(&e) {
                Some(tr::ErrorCode::NotFound) => {
                    Came::Lost(format!("It isn't on {} any more", away.name))
                }
                Some(tr::ErrorCode::Conflict) => Came::Lost(said_by(&e)),
                _ => Came::Not {
                    why: said_by(&e),
                    stay: false,
                },
            };
        }
    };
    let not = |why: String| Came::Not { why, stay: true };
    let Some(back) = work_in(&pack.work) else {
        return not("what it sent isn't a thread's work.".into());
    };
    let bg = cx.background_executor().clone();
    let files = match make_files(&move_id) {
        Ok(f) => f,
        Err(e) => return not(format!("{e:#}")),
    };
    let bundle = files.join("home.bundle");
    let talk = files.join("home.md");
    for (what, total, into) in [
        (tr::CarryFile::Transcript, pack.transcript, talk),
        (tr::CarryFile::Bundle, pack.bundle, bundle.clone()),
    ] {
        remove(&into);
        let (client, move_id) = (client.clone(), move_id.clone());
        let heard = progress(this, cx, id, Stage::Fetching);
        let got = bg
            .spawn(async move { client.carry_file(&move_id, what, total, &into, heard).await })
            .await;
        match got {
            Ok(()) => {}
            Err(e) if unsure(&e) => return Came::Unsure,
            Err(e) => return not(said_by(&e)),
        }
    }
    // Another thread may be at work in that folder by now, or have a worktree since.
    let Ok((taken, copy, busy)) = this.update(cx, |ws, cx| {
        ws.carry_stage(id, Stage::Placing, cx);
        (
            ws.worktrees_taken(),
            ws.project_prefs(project).worktree_copy,
            ws.working_in_checkout(&away.dir, id).is_some(),
        )
    }) else {
        return Came::Unsure;
    };
    let title = this
        .read_with(cx, |ws, _| ws.thread(id).map(|t| t.title.clone()))
        .ok()
        .flatten()
        .unwrap_or_default();
    let (away, project) = (away.clone(), project.to_path_buf());
    let placed = bg
        .spawn(async move { place(&away, &project, &back, &bundle, busy, &title, &taken, &copy) })
        .await;
    match placed {
        Ok(place) => Came::Home {
            pack: Box::new(pack),
            place,
        },
        Err(e) => not(format!("{e:#}")),
    }
}

/// Put the work that came back in the folder it left, when that's as it was, and in a worktree of
/// its own otherwise: nothing changed here meanwhile is written over.
#[allow(clippy::too_many_arguments)]
fn place(
    away: &Away,
    project: &Path,
    back: &Work,
    bundle: &Path,
    busy: bool,
    title: &str,
    taken: &[Worktree],
    copy: &[String],
) -> anyhow::Result<Place> {
    let repo = match away.dir.is_dir() {
        true => away.dir.as_path(),
        false => project,
    };
    carry::receive(repo, &away.move_id, Way::Back, bundle, back)?;
    let landing = match busy {
        true => Landing::Changed,
        false => carry::landing(&away.dir, &away.sent, back)?,
    };
    if landing != Landing::Changed {
        carry::put_back(&away.dir, landing, &away.sent, back)?;
        return Ok(Place::Same);
    }
    let wt =
        trek_core::worktree::plan(&trek_core::worktree::worktrees_dir(), project, title, taken)?;
    carry::check_out(project, &wt, back, copy)?;
    Ok(Place::Worktree(wt))
}

fn work_out(w: &Work) -> tr::CarryWork {
    tr::CarryWork {
        head: w.head.clone(),
        files: w.files.clone(),
        branch: w.branch.clone(),
    }
}

fn work_in(w: &tr::CarryWork) -> Option<Work> {
    (carry::valid_commit(&w.head) && carry::valid_commit(&w.files)).then(|| Work {
        head: w.head.clone(),
        files: w.files.clone(),
        branch: w.branch.clone(),
    })
}

/// Why a folder's work can't be packed as it stands.
pub fn blocked_words(b: Blocked) -> &'static str {
    match b {
        Blocked::NotGit => "its folder isn't a git repository.",
        Blocked::NoCommit => "its repository has no commit yet. Commit once first.",
        Blocked::Halfway => "a merge or rebase is halfway in its folder. Finish it first.",
    }
}

impl Workspace {
    /// The worktrees threads here have.
    fn worktrees_taken(&self) -> Vec<Worktree> {
        (self.threads.iter())
            .filter_map(|t| t.worktree.clone())
            .chain(self.carries.here.planned.iter().cloned())
            .collect()
    }

    /// What the other computer is asked to take (its files still to be named), the conversation
    /// for its agent to look things up in, and what's kept here of moves before.
    fn carry_take_of(
        &self,
        trip: &Trip,
    ) -> Option<(tr::CarryTake, String, String, Option<Box<Carried>>)> {
        let t: &Thread = self.thread(&trip.id)?;
        let before = self.carried(&trip.id).cloned();
        // What was told of a move before names a file here, which the other computer hasn't got.
        let (earlier, told) = match &before {
            Some(Carried::Home(Home {
                handover, move_id, ..
            })) => (handover.clone(), without_file(handover, move_id, "home.md")),
            Some(Carried::Visit(Visit {
                handover, move_id, ..
            })) => (handover.clone(), without_file(handover, move_id, "in.md")),
            _ => Default::default(),
        };
        let mut handover = self.carry_story(t)?;
        if !told.is_empty() {
            handover = format!("{}\n\n{handover}", tail(&told, EARLIER));
        }
        let take = tr::CarryTake {
            move_id: trip.move_id.clone(),
            project_id: trip.project_id.clone(),
            work: tr::CarryWork {
                head: String::new(),
                files: String::new(),
                branch: None,
            },
            bundle: String::new(),
            transcript: None,
            title: clean(&t.title),
            agent: t.agent.key(),
            model: t.model.clone(),
            effort: Some(t.effort.as_str().to_string()),
            access: crate::machines::access_of(trip.access),
            handover,
            message: trip.message.clone(),
            rules: self.rules_to_carry(&trip.id),
            plan: self.live.get(&trip.id).is_some_and(|l| l.plan),
            kept_from_muse: t.kept_from_muse,
            computer: crate::machines::this_name(),
            from: String::new(),
        };
        let whole = self.transcript_markdown(&trip.id);
        Some((take, whole, earlier, before.map(Box::new)))
    }

    /// The conversation of `t` for the agent that takes it over, secrets taken out.
    fn carry_story(&self, t: &Thread) -> Option<String> {
        let from = self.switch_name(&t.agent, t.model.clone());
        let story = self
            .handover(&t.id, t, &from, &t.agent, t.model.as_deref(), false)
            .map(|h| h.text)
            .unwrap_or_default();
        Some(clean(&story))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_story_keeps_its_end_from_the_start_of_a_line() {
        assert_eq!(tail("short", 10), "short");
        assert_eq!(tail("one\ntwo\nthree", 9), "three");
        // Never inside a letter.
        assert_eq!(tail("ééé", 3), "é");
    }

    #[test]
    fn only_a_lost_answer_leaves_doubt() {
        let refused = |code| ClientError::Server {
            code,
            message: "No".into(),
        };
        for e in [
            refused(tr::ErrorCode::Conflict),
            refused(tr::ErrorCode::NotFound),
            ClientError::TooLarge(1),
        ] {
            assert!(!unsure(&e), "{e:?}");
        }
        assert!(unsure(&ClientError::Disconnected));
    }

    #[test]
    fn a_record_reads_back_and_a_later_treks_is_unknown() {
        let home = Carried::Home(Home {
            move_id: "m".into(),
            host: "h".into(),
            name: "Studio".into(),
            handover: "It went well.".into(),
            told: false,
            untold: true,
        });
        let text = serde_json::to_string(&home).unwrap();
        assert_eq!(serde_json::from_str::<Carried>(&text).unwrap(), home);
        let later = r#"{"is":"lent","to":["a"]}"#;
        assert_eq!(
            serde_json::from_str::<Carried>(later).unwrap(),
            Carried::Unknown
        );
    }

    #[test]
    fn how_much_is_sent_is_never_over_a_hundred() {
        assert_eq!(
            (percent(0, 0), percent(1, 3), percent(9, 3)),
            (100, 33, 100)
        );
    }
}
