//! Messages not sent yet, kept across a restart. A composer's text lives in the composer, which
//! goes with the process, so what's typed is noted here as it changes (and what was noted is
//! saved now and then, for a crash, and as Trek quits). The next launch gives each composer back
//! what was its own, the first time it shows that thread or draft. Messages queued behind a turn
//! when Trek quit come back the same way, unsent: their turn is gone. Not those another thread's
//! agent sent (`follow_ups`): they're queued again, as they were.
//!
//! What was sent, and its agent may not have yet (`steers`), is kept from the moment it goes, for
//! a crash too. It goes again with the thread's resume or the user's next message (`carry_along`),
//! never by itself; the resume turned down, it's in the message box (`dismiss_interrupted`).

use super::switching::PendingSwitch;
use super::{Route, Scope, Workspace};
use gpui_kit::{App, Context};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::queue::{Queued, Unheard};
use trek_core::session_secrets;
use trek_core::store::{Unsent, own_key, spare_key};
use trek_core::{AgentId, Effort};

/// How long after the last keystroke someone is taken to be typing still: an update's restart
/// waits for it (`updater::wait::Moment::typing`).
pub const TYPING_QUIET: Duration = Duration::from_secs(30);

/// A move to another agent waiting for a thread's next message is kept beside the messages, by
/// this key and the thread's id: it's the user's pick, as much as what they typed.
const SWITCH_KEY: &str = "switch:";

/// What agents sent that waits in a thread, by this key and the thread's id (`KeptQueue`).
const QUEUE_KEY: &str = "queue:";

/// What a thread's agent was sent and may not have, by this key and the thread's id (`Unheard`s).
const WAITS_KEY: &str = "waits:";

/// What agents sent that waits in a thread, as it's kept.
#[derive(serde::Serialize, serde::Deserialize)]
struct KeptQueue {
    /// The user had stopped the thread: it still waits for them.
    #[serde(default)]
    stopped: bool,
    /// `LiveThread::sent_to_peers`.
    #[serde(default, skip_serializing_if = "none_sent")]
    sent_to_peers: usize,
    queued: Vec<Queued>,
}

fn none_sent(n: &usize) -> bool {
    *n == 0
}

/// What's known of the messages in progress.
#[derive(Default)]
pub struct UnsentBook {
    /// By `key`: the scope that typed it (`None`: it came from the last run).
    noted: HashMap<String, (Option<Scope>, Unsent)>,
    /// From the last run, until a composer asks for them.
    restored: HashMap<String, Unsent>,
    /// What the last run kept for a thread that can't be read, or can't be read itself: it goes
    /// back as it came.
    aside: Vec<Unsent>,
    /// By key, those being looked through (`old_drafts`): a message box gets one after that.
    pub(super) sorting: HashMap<String, Sorting>,
    /// Noted since it was last saved.
    dirty: bool,
    /// When the user last changed a message they haven't sent.
    typed: Option<Instant>,
    /// Another Trek has the data folder: what's kept there is its own.
    borrowed: bool,
    /// What the last run kept couldn't be read, none of it: it's still there, so nothing is saved
    /// over it in this run.
    unread: bool,
    /// The values agents were given in secret this run, taken out of whatever's kept. Its own
    /// copy: as Trek quits the secrets' files go (and `known` with them) before the last save.
    secrets: Arc<Vec<(String, String)>>,
}

/// A draft being looked through for what agents wrote (`old_drafts`): whether a message box has
/// asked for it meanwhile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sorting {
    Unasked,
    Asked,
}

impl UnsentBook {
    /// What the last run kept for threads and no message box has had yet: key, thread and words.
    pub(super) fn kept_for_threads(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.restored.iter().filter_map(|(key, m)| {
            let thread = key.strip_prefix("thread:")?;
            Some((key.as_str(), thread, m.text.as_str()))
        })
    }

    /// `key`'s message says `text` now, where it said `was`. Nothing left of it, it's gone.
    pub(super) fn reword(&mut self, key: &str, was: &str, text: &str) {
        let change = |m: &mut Unsent| {
            if m.text == was {
                m.text = text.to_string();
            }
            !m.text.is_empty() || !m.images.is_empty()
        };
        if self.restored.get_mut(key).is_some_and(|m| !change(m)) {
            self.restored.remove(key);
        }
        if (self.noted.get_mut(key)).is_some_and(|(by, m)| by.is_none() && !change(m)) {
            self.noted.remove(key);
        }
        self.dirty = true;
    }

    /// `scope`'s message box has `text` and `images` for `key` now.
    fn note(&mut self, scope: &Scope, key: String, text: &str, images: Vec<PathBuf>) {
        if text.is_empty() && images.is_empty() {
            // Empty because it's still waiting for what was kept, unless what's gone was typed
            // there meanwhile.
            let typed_here =
                (self.noted.get(&key)).is_some_and(|(by, _)| by.as_ref() == Some(scope));
            if self.sorting.contains_key(&key) && !typed_here {
                return;
            }
            // Emptied: the message is gone, unless this composer never had it and another does (a
            // window opening on a thread whose message is in the main window's keeping).
            let theirs = self
                .noted
                .get(&key)
                .is_some_and(|(by, _)| by.as_ref().is_some_and(|by| by != scope));
            if !theirs && self.noted.remove(&key).is_some() {
                self.dirty = true;
            }
            return;
        }
        let same = self
            .noted
            .get(&key)
            .is_some_and(|(_, m)| m.text == text && m.images == images);
        if !same {
            self.dirty = true;
        }
        self.noted.insert(
            key.clone(),
            (
                Some(scope.clone()),
                Unsent {
                    key,
                    text: text.to_string(),
                    images,
                },
            ),
        );
    }

    /// The messages in progress, as they're kept: what no message box has had yet with what was
    /// typed there meanwhile (`sorting`).
    fn to_keep(&self) -> HashMap<String, Unsent> {
        let mut all: HashMap<String, Unsent> = (self.noted.values())
            .map(|(_, m)| (m.key.clone(), m.clone()))
            .collect();
        for (key, left) in &self.restored {
            match all.get_mut(key) {
                Some(m) if m != left => {
                    m.text = [left.text.as_str(), m.text.as_str()].join("\n\n");
                    m.images.splice(0..0, left.images.iter().cloned());
                }
                Some(_) => {}
                None => {
                    all.insert(key.clone(), left.clone());
                }
            }
        }
        all
    }

    /// `key`'s message was typed in a thread's own window, which closed: no message box has it
    /// now, so the next to show the thread takes it up (`take`), as it would what the last run
    /// kept.
    fn hand_over(&mut self, key: &str) {
        if let Some((by, m)) = self.noted.get_mut(key)
            && matches!(by, Some(Scope::Thread(_)))
        {
            *by = None;
            self.restored.insert(key.to_string(), m.clone());
        }
    }

    /// `key` holds a message: words, or an attachment alone.
    fn holds(&self, key: &str) -> bool {
        (self.noted.get(key))
            .is_some_and(|(_, m)| !m.text.trim().is_empty() || !m.images.is_empty())
    }

    pub(super) fn take(&mut self, key: &str) -> Option<(String, Vec<PathBuf>)> {
        let m = self.restored.remove(key)?;
        let images: Vec<PathBuf> = m.images.into_iter().filter(|p| p.exists()).collect();
        // Attachments gone from the disk are no message any more: what's left is what it holds.
        if let Some((None, kept)) = self.noted.get_mut(key)
            && kept.text == m.text
            && kept.images != images
        {
            kept.images = images.clone();
            if kept.text.is_empty() && kept.images.is_empty() {
                self.noted.remove(key);
            }
            self.dirty = true;
        }
        Some((m.text, images))
    }
}

/// A switch as it's kept: the agent's key, model, effort and account.
fn switch_text(p: &PendingSwitch) -> String {
    serde_json::json!({
        "agent": p.agent.key(),
        "model": p.model,
        "effort": p.effort.as_str(),
        "account": p.account,
    })
    .to_string()
}

fn switch_from(text: &str) -> Option<PendingSwitch> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let text = |key: &str| v.get(key).and_then(|s| s.as_str()).map(str::to_string);
    Some(PendingSwitch {
        agent: AgentId::from_key(&text("agent")?),
        model: text("model"),
        effort: Effort::parse(&text("effort")?)?,
        account: text("account"),
    })
}

/// The key a composer's message goes by: a thread's is the thread's wherever it's typed (a thread
/// window, the main window); a new thread's is the composer's own.
fn key_of(scope: &Scope, draft_key: &str) -> Option<String> {
    if draft_key.is_empty() {
        return None;
    }
    Some(match scope {
        _ if draft_key.starts_with("thread:") => draft_key.to_string(),
        Scope::Main | Scope::Thread(_) | Scope::Beside | Scope::Design => draft_key.to_string(),
        Scope::Ide => format!("ide|{draft_key}"),
        Scope::Side => format!("side|{draft_key}"),
    })
}

impl Workspace {
    /// At launch: what the last run kept.
    /// Another Trek has the data folder: what this one would save of the bots is as old as its
    /// start, so it neither saves them nor runs them.
    pub(super) fn second_here(&self) -> bool {
        self.unsent.borrowed
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn come_second(&mut self) {
        self.unsent.borrowed = true;
    }

    pub(super) fn load_unsent(&mut self, alone: bool) {
        self.unsent.borrowed = !alone;
        if !alone {
            return;
        }
        let kept = self.store.unsent_messages().unwrap_or_else(|e| {
            tracing::warn!("read unsent messages, so none are saved in this run: {e:#}");
            self.unsent.unread = true;
            vec![]
        });
        for m in kept {
            // It couldn't be used before, and something new had its key.
            if own_key(&m.key) != m.key {
                self.unsent.aside.push(m);
                continue;
            }
            let whose = [SWITCH_KEY, QUEUE_KEY, WAITS_KEY]
                .into_iter()
                .find_map(|kind| m.key.strip_prefix(kind));
            if whose.is_some_and(|id| self.thread(id).is_none() && !self.store.may_forget(id)) {
                self.unsent.aside.push(m);
                continue;
            }
            // A switch the user picked waits again for the thread's next message, while it's
            // still a move (the thread may have been moved some other way since) to an agent
            // that's still on.
            if let Some(id) = m.key.strip_prefix(SWITCH_KEY) {
                let moves = |p: &PendingSwitch| {
                    !self.settings.disabled_agents.contains(&p.agent.key())
                        && self
                            .thread(id)
                            .is_some_and(|t| t.agent != p.agent || t.account != p.account)
                };
                match switch_from(&m.text) {
                    Some(p) if moves(&p) => {
                        self.live.entry(id.to_string()).or_default().pending_switch = Some(p);
                    }
                    Some(_) => {}
                    None => {
                        tracing::warn!("the move waiting in {id} can't be read, and is left out");
                        self.unsent.aside.push(m);
                    }
                }
                continue;
            }
            if let Some(id) = m.key.strip_prefix(QUEUE_KEY) {
                let kept = serde_json::from_str::<KeptQueue>(&m.text);
                if kept.is_err() {
                    tracing::warn!("what waited in {id} can't be read, and is left out");
                    self.unsent.aside.push(m.clone());
                }
                if let Some(kept) = kept.ok().filter(|_| self.thread(id).is_some()) {
                    let live = self.live.entry(id.to_string()).or_default();
                    live.queued = kept.queued;
                    live.stopped = kept.stopped;
                    live.sent_to_peers = kept.sent_to_peers;
                    // Whatever it waited behind went with the last run.
                    live.left_behind = !live.queued.is_empty();
                }
                continue;
            }
            if let Some(id) = m.key.strip_prefix(WAITS_KEY) {
                let Ok(mut waits) = serde_json::from_str::<Vec<Unheard>>(&m.text) else {
                    tracing::warn!("what {id}'s agent may not have can't be read, and is left out");
                    self.unsent.aside.push(m);
                    continue;
                };
                if self.thread(id).is_some() {
                    for q in (waits.iter_mut()).flat_map(|u| u.said.iter_mut().chain([&mut u.sent]))
                    {
                        q.images.retain(|p| p.exists());
                    }
                    // Sent into the turn that was running and not read: it shows in the chat.
                    let said: Vec<Queued> = waits.iter().flat_map(|u| u.said.clone()).collect();
                    if let Err(e) = trek_core::queue::list_unread(&self.store, id, &said) {
                        tracing::warn!("list what {id}'s agent hadn't read: {e:#}");
                    }
                    self.carry_along(id, waits);
                    let live = self.live.entry(id.to_string()).or_default();
                    live.carry_left = live.carry.is_some();
                }
                continue;
            }
            self.unsent.restored.insert(m.key.clone(), m.clone());
            self.unsent.noted.insert(m.key.clone(), (None, m));
        }
    }

    /// The user has typed something in this run that isn't sent.
    pub(crate) fn has_typed(&self) -> bool {
        self.unsent.typed.is_some()
    }

    /// Thread `id` was deleted: what was typed for it goes too.
    pub(super) fn forget_unsent(&mut self, id: &str) {
        let its = ["thread:", SWITCH_KEY, QUEUE_KEY, WAITS_KEY].map(|kind| format!("{kind}{id}"));
        let stays = |key: &str| its.iter().all(|k| k != own_key(key));
        let book = &mut self.unsent;
        book.noted.retain(|key, _| stays(key));
        book.restored.retain(|key, _| stays(key));
        book.aside.retain(|m| stays(&m.key));
        book.dirty = true;
    }

    /// A switch was picked, or dropped, or a thread the user had stopped goes on: kept at the
    /// next save.
    pub(super) fn unsent_changed(&mut self) {
        self.unsent.dirty = true;
    }

    /// `secrets_to_scrub`, now: Trek is quitting, and the secrets' files are about to go.
    pub(super) fn keep_secrets_for_quit(&mut self) {
        self.secrets_to_scrub();
    }

    /// The values agents were given in secret this run, as last known.
    fn secrets_to_scrub(&mut self) -> Arc<Vec<(String, String)>> {
        let known = session_secrets::known();
        if known.len() > self.unsent.secrets.len() {
            self.unsent.secrets = known;
        }
        self.unsent.secrets.clone()
    }

    /// A composer's message changed (`draft_key`, the composer's key for what it shows). The
    /// sidebar draws again when a thread or a draft starts or stops holding a message.
    pub fn note_unsent(
        &mut self,
        scope: &Scope,
        draft_key: &str,
        text: &str,
        images: Vec<PathBuf>,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        self.unsent.typed = (!text.trim().is_empty()).then_some(now);
        let Some(key) = key_of(scope, draft_key) else {
            return;
        };
        // While a thread waits on a secret's card, what's typed for it may be the secret, pasted
        // in the wrong place (or put back by the composer's guard): none of it is kept. What was
        // kept before the card came up stays.
        if key
            .strip_prefix("thread:")
            .is_some_and(|id| self.asks_for_secret(id))
        {
            return;
        }
        // A message box puts away what was typed as its thread goes: not for one just deleted.
        let gone = |id: &str| {
            !crate::machines::is_remote(id)
                && self.thread(id).is_none()
                && self.store.was_deleted(id)
        };
        if key.strip_prefix("thread:").is_some_and(gone) {
            return;
        }
        let secrets = self.secrets_to_scrub();
        let text = session_secrets::scrub(text, &secrets);
        let held = self.unsent.holds(&key);
        self.unsent.note(scope, key.clone(), text.as_ref(), images);
        if held != self.unsent.holds(&key) {
            cx.notify();
            // Sent, it's kept with what its agent may not have yet (`keep_waiting`), from before
            // the message box was empty: not in both, should Trek crash.
            if held {
                self.save_unsent();
            }
        }
    }

    /// Thread `id` holds a message the user typed and didn't send, in a composer or kept from
    /// the last run. Queued messages aren't: they go by themselves. A thread on another machine
    /// holds one only if it was typed here: what its own Trek keeps isn't known here.
    pub fn holds_unsent(&self, id: &str) -> bool {
        self.unsent.holds(&format!("thread:{id}"))
    }

    /// Thread `id` holds a message not sent and isn't on screen anywhere (the main window, its
    /// split, the side chat, a window of its own): the sidebar's pencil, for what was left
    /// there. A thread on screen has its message in its composer, in plain view.
    pub fn left_unsent(&self, id: &str) -> bool {
        !self.on_screen(id) && self.holds_unsent(id)
    }

    /// The folders whose new thread holds a message the user typed and didn't send (`None`: the one
    /// in no project), on screen or not.
    fn unsent_drafts(&self) -> impl Iterator<Item = Option<PathBuf>> + '_ {
        (self.unsent.noted.keys())
            .filter(|key| self.unsent.holds(key))
            .filter_map(|key| key.strip_prefix("draft:"))
            .map(|path| (!path.is_empty()).then(|| PathBuf::from(path)))
    }

    /// The project a new thread in `folder` is in: the folder's own, or the nearest one round it
    /// (a thread can work in a folder inside its repository).
    fn draft_project(&self, folder: &Path) -> Option<&trek_core::store::Project> {
        let users = &self.settings.user_projects;
        (self.projects.iter())
            .filter(|p| p.path == folder || (folder.starts_with(&p.path) && p.is_workspace(users)))
            .max_by_key(|p| p.path.components().count())
    }

    /// The projects whose new thread holds a message not sent, and whether the one in no project
    /// does: they stay in the sidebar without a thread.
    pub fn projects_with_unsent_draft(&self) -> (Vec<&trek_core::store::Project>, bool) {
        let hidden = &self.settings.hidden_projects;
        let (mut projects, mut none) = (vec![], false);
        for folder in self.unsent_drafts() {
            let Some(folder) = folder else {
                none = true;
                continue;
            };
            if let Some(p) = self.draft_project(&folder)
                && !hidden.contains(&p.path.display().to_string())
            {
                projects.push(p);
            }
        }
        projects.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        projects.dedup_by(|a, b| a.id == b.id);
        (projects, none)
    }

    /// The new thread left in `project` with a message not sent, for "Keep writing" to go back to:
    /// its own folder, the project's first. None while it's on screen.
    pub fn draft_left_unsent(&self, project: Option<&Path>) -> Option<Route> {
        (self.unsent_drafts())
            .filter(|folder| match (folder, project) {
                (None, None) => true,
                (Some(f), Some(p)) => self.draft_project(f).is_some_and(|own| own.path == p),
                _ => false,
            })
            .filter(|f| !matches!(&self.route, Route::Draft { project } if project == f))
            .min()
            .map(|project| Route::Draft { project })
    }

    /// Thread `id`'s own window closed: what was typed there and not sent goes to the next
    /// message box to show the thread, as what the last run kept does.
    pub(super) fn window_left_unsent(&mut self, id: &str) {
        self.unsent.hand_over(&format!("thread:{id}"));
    }

    /// What the last run kept for `draft_key`, once. Attachments that have gone are left out.
    pub fn take_restored_message(
        &mut self,
        scope: &Scope,
        draft_key: &str,
    ) -> Option<(String, Vec<PathBuf>)> {
        let key = key_of(scope, draft_key)?;
        if let Some(s) = self.unsent.sorting.get_mut(&key) {
            *s = Sorting::Asked;
            return None;
        }
        self.unsent.take(&key)
    }

    /// Someone is in the middle of typing a message.
    pub fn typing_now(&self, cx: &App) -> bool {
        self.unsent
            .typed
            .is_some_and(|at| cx.background_executor().now().duration_since(at) < TYPING_QUIET)
    }

    /// Keep what's noted, with what's queued behind turns: those go with the process too. A
    /// message and what was queued behind it become one, as a turn that fails hands them back.
    /// Whether it's saved: what wasn't is tried again with the next change.
    pub fn save_unsent(&mut self) -> bool {
        if self.unsent.borrowed || self.unsent.unread {
            return false;
        }
        let secrets = self.secrets_to_scrub();
        let mut all = self.unsent.to_keep();
        for (id, live) in self
            .live
            .iter()
            .filter(|(id, _)| !crate::machines::is_remote(id))
        {
            // A command is one only by itself: it comes back as if it had been queued.
            let (commands, mut waits): (Vec<Unheard>, Vec<Unheard>) = self
                .may_be_lost(id)
                .into_iter()
                .partition(Unheard::is_command);
            if !waits.is_empty() {
                waits.sort_by_key(|u| u.order);
                let images = waits.iter().flat_map(|u| u.sent.images.clone()).collect();
                for q in waits
                    .iter_mut()
                    .flat_map(|u| u.said.iter_mut().chain([&mut u.sent]))
                {
                    session_secrets::scrub_string(&mut q.text, &secrets);
                }
                if let Ok(text) = serde_json::to_string(&waits) {
                    let key = format!("{WAITS_KEY}{id}");
                    all.insert(key.clone(), Unsent { key, text, images });
                }
            }
            let (theirs, mine): (Vec<&Queued>, Vec<&Queued>) =
                (commands.iter().flat_map(|u| &u.said))
                    .chain(&live.queued)
                    .chain(&live.left_over)
                    .partition(|q| q.from_agent());
            // With nothing waiting, that the user stopped it is still told whoever sends next, and
            // what its own agent sent others still counts.
            if !theirs.is_empty() || live.stopped || live.sent_to_peers > 0 {
                let key = format!("{QUEUE_KEY}{id}");
                let mut queued: Vec<Queued> = theirs.into_iter().cloned().collect();
                for q in &mut queued {
                    session_secrets::scrub_string(&mut q.text, &secrets);
                }
                let kept = KeptQueue {
                    stopped: live.stopped,
                    sent_to_peers: live.sent_to_peers,
                    queued,
                };
                if let Ok(text) = serde_json::to_string(&kept) {
                    all.insert(
                        key.clone(),
                        Unsent {
                            key,
                            text,
                            images: vec![],
                        },
                    );
                }
            }
            for Queued { text, images, .. } in mine {
                let key = format!("thread:{id}");
                let m = all.entry(key.clone()).or_insert_with(|| Unsent {
                    key,
                    text: String::new(),
                    images: vec![],
                });
                if !text.is_empty() {
                    if !m.text.is_empty() {
                        m.text.push_str("\n\n");
                    }
                    m.text.push_str(text);
                }
                m.images.extend(images.iter().cloned());
            }
            if let Some(p) = &live.pending_switch {
                let key = format!("{SWITCH_KEY}{id}");
                all.insert(
                    key.clone(),
                    Unsent {
                        key,
                        text: switch_text(p),
                        images: vec![],
                    },
                );
            }
        }
        // What was put aside stays, beside anything new that has its key now.
        for m in &mut self.unsent.aside {
            if all.contains_key(&m.key) {
                m.key = spare_key(&m.key);
            }
            all.insert(m.key.clone(), m.clone());
        }
        // Nothing an agent was given in secret is kept, whatever it came in with.
        for m in all.values_mut() {
            session_secrets::scrub_string(&mut m.text, &secrets);
        }
        let saved = self.store.save_unsent_messages(all.values());
        if let Err(e) = &saved {
            tracing::warn!("save unsent messages: {e:#}");
        }
        self.unsent.dirty = saved.is_err();
        saved.is_ok()
    }

    /// What agents sent and is waiting has changed: kept at once, since a crash would lose a
    /// message its sender was told is waiting, or send one twice.
    pub(crate) fn keep_agents_queue(&mut self) -> bool {
        self.save_unsent()
    }

    /// Housekeeping: what changed since the last save, in case Trek doesn't get to quit.
    pub(super) fn save_unsent_if_changed(&mut self) {
        if self.unsent.dirty {
            self.save_unsent();
        }
    }

    /// Note an editor, to know later whether it has unsaved edits (`unsaved_files`).
    pub fn note_editor(&mut self, editor: gpui_kit::WeakEntity<crate::editor::EditorView>) {
        self.editors.retain(|e| e.upgrade().is_some());
        self.editors.push(editor);
    }

    /// Files open in the editor with edits not saved. A scratch buffer has nowhere to go.
    pub fn unsaved_files(&self, cx: &App) -> usize {
        self.unsaved_editors(cx).len()
    }

    /// The editors of `unsaved_files`, to save them before a quit.
    pub fn unsaved_editors(&self, cx: &App) -> Vec<gpui_kit::Entity<crate::editor::EditorView>> {
        self.editors
            .iter()
            .filter_map(|e| e.upgrade())
            .filter(|e| {
                let e = e.read(cx);
                e.dirty && !e.scratch
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An attachment kept from the last run and gone from the disk since is no message any more.
    #[test]
    fn a_kept_attachment_that_is_gone_is_no_message() {
        let mut book = UnsentBook::default();
        let m = Unsent {
            key: "draft:/p".into(),
            text: String::new(),
            images: vec!["/nowhere/gone.png".into()],
        };
        book.restored.insert(m.key.clone(), m.clone());
        book.noted.insert(m.key.clone(), (None, m));
        assert!(book.holds("draft:/p"));
        assert_eq!(book.take("draft:/p"), Some((String::new(), vec![])));
        assert!(!book.holds("draft:/p"));
        assert!(book.dirty, "and it isn't kept again");
    }

    #[test]
    fn a_threads_message_goes_by_the_thread_a_new_threads_by_its_composer() {
        assert_eq!(
            key_of(&Scope::Main, "thread:a").as_deref(),
            Some("thread:a")
        );
        assert_eq!(
            key_of(&Scope::Thread("a".into()), "thread:a").as_deref(),
            Some("thread:a"),
            "the same message wherever the thread is shown"
        );
        assert_eq!(key_of(&Scope::Ide, "thread:a").as_deref(), Some("thread:a"));
        assert_eq!(
            key_of(&Scope::Main, "draft:/p").as_deref(),
            Some("draft:/p")
        );
        assert_eq!(
            key_of(&Scope::Ide, "draft:/p").as_deref(),
            Some("ide|draft:/p"),
            "the editor's new chat isn't the main window's"
        );
        assert_eq!(
            key_of(&Scope::Side, "draft:/p").as_deref(),
            Some("side|draft:/p")
        );
        assert_eq!(key_of(&Scope::Main, ""), None);
    }

    /// A draft from the last run is being looked through: what's typed in its message box
    /// meanwhile, and sent or cleared there, is the box's own, and the draft is kept all along.
    #[test]
    fn whats_typed_while_a_draft_is_looked_through_comes_and_goes_by_itself() {
        let key = "thread:a".to_string();
        let left = Unsent {
            key: key.clone(),
            text: "left".into(),
            images: vec![],
        };
        let mut book = UnsentBook::default();
        book.restored.insert(key.clone(), left.clone());
        book.noted.insert(key.clone(), (None, left));
        book.sorting.insert(key.clone(), Sorting::Asked);
        let kept = |b: &UnsentBook| b.to_keep().get(&key).map(|m| m.text.clone());
        let note = |b: &mut UnsentBook, scope: &Scope, text: &str| {
            b.note(scope, key.clone(), text, vec![])
        };

        note(&mut book, &Scope::Main, "");
        assert_eq!(kept(&book).as_deref(), Some("left"), "empty while it waits");
        note(&mut book, &Scope::Main, "typed");
        assert_eq!(kept(&book).as_deref(), Some("left\n\ntyped"));
        note(&mut book, &Scope::Ide, "");
        assert_eq!(kept(&book).as_deref(), Some("left\n\ntyped"), "not its");
        note(&mut book, &Scope::Main, "");
        assert_eq!(kept(&book).as_deref(), Some("left"), "cleared");

        // Looked through, an agent's all of it: nothing is left to keep.
        book.reword(&key, "left", "");
        assert_eq!(kept(&book), None);
    }
}
