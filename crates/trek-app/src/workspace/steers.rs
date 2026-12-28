//! What the user sends while an agent works is read within seconds, whatever the agent is waiting
//! on: an agent reads a message between its steps, and one step can be a command that runs for
//! half an hour.
//!
//! - Until the agent has read it, the message is a row above the prompt (`composer::queue`), not
//!   in the transcript: the row says what it waits on. Where the user may be looking at a view
//!   with no such row (`Workspace::no_row_for`), it's in the transcript at once, and has a row
//!   only once it has waited past the grace.
//! - What it waits for through Trek (another thread, a sub-agent, a page, a screen) ends at once,
//!   and tells the agent how to pick it up again (`IpcServer::user_wrote`). The work goes on.
//! - After [`STEER_GRACE`] the step it's on makes way (`Command::MakeWay`): the command goes on in
//!   the background. Trek stops nothing for it, so it's safe whatever the step is (a push, an
//!   install, a migration). Claude Code has a limit of its own: it stops a command 30 minutes
//!   after it was moved there.
//! - What can't be left running keeps the message waiting, and its row says on what. Send now
//!   stops that step, and the turn goes on with the message (`Command::ReadNow`).
//! - Once the agent has read it (`AgentEvent::Read`) it leaves the row for the transcript, where
//!   the agent took it.
//! - Its turn over (ended, stopped, failed, at a usage limit, its agent changed, or Trek quitting)
//!   while it's unread, it goes in the transcript there, ahead of what the turn ended on: the
//!   agent may have it all the same. Should Trek crash first, the next launch puts it there
//!   (`trek_core::queue::list_unread`).
//!
//! An agent can begin a turn by itself just as the user writes (a sub-agent of its own reports
//! back), so that Trek sends the message to begin one. The agent says that it waits
//! (`AgentEvent::Waits`), and it's waited for as if it had been sent into that turn.
//!
//! Trek keeps what waits, whoever sent it and whether it has a row or not, until the agent has it
//! for good (`LiveThread::waits_there`). `recover` sends it again if it never does, and `unsent`
//! keeps it should Trek close first (`LiveThread::may_be_lost`).
//!
//! An agent that never says what it has read (`trek_agents::takes_messages_mid_turn`) may have a
//! message as it's sent: it's only waited for behind what was running then, and goes in the
//! transcript once that has ended.
//!
//! Only for what the user sends: another thread's agent's message is read at the next step
//! (`follow_ups`), and so is what Trek itself says.

use super::{LiveThread, Workspace};
use crate::activity::{self, ToolKind};
use gpui_kit::Context;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use trek_agents::{Command, STEER_GRACE};
use trek_core::limit::{Queued, Unheard};
use trek_core::orchestrate as orch;
use trek_core::queue::Row;
use trek_core::store::{Item, ResumePoint, ToolStatus, now_ms};
use trek_core::transcript::new_id;
use trek_i18n::{Said, said};
use trek_remote as tr;

/// How often a step that couldn't make way yet is asked again: Claude Code can't move a command
/// in its first seconds.
const AGAIN: Duration = Duration::from_secs(1);
/// How long Send now has to work before it can be pressed again.
const STOPPING: Duration = Duration::from_secs(10);
/// The most of a step's name a row has room for.
const STEP_CHARS: usize = 48;

/// A message the user sent into a running turn that its agent hasn't read yet.
#[derive(Debug, Clone)]
pub struct Steer {
    text: String,
    images: Vec<PathBuf>,
    /// The words it went to the agent in, which may have more around the user's.
    sent_as: String,
    sent: Instant,
    /// The turn it was sent into (`LiveThread::turn_started`): it's read there or not at all.
    turn: Option<Instant>,
    /// The transcript row it gets. A rewind to it takes the session back to the point where it's
    /// read, in place of the one it held as it was sent.
    row: Row,
    /// The agent has said that it waits.
    told: bool,
    /// It's in the transcript already: it was sent to begin a turn, its turn went, or it was
    /// sent from a view with no row for it.
    pub(super) listed: bool,
    /// It has a row: at once when it's nowhere else, else once it has waited past the grace.
    shown: bool,
    /// The calls it waits behind, for an agent that doesn't say what it has read.
    behind: Option<Vec<String>>,
    /// Send now was pressed.
    now: Option<Instant>,
}

impl Steer {
    /// The user's `message`, which goes to the agent as `sent`.
    pub(super) fn new(message: &Queued, sent: &Queued, now: Instant) -> Self {
        Steer {
            text: message.text.trim().to_string(),
            images: message.images.clone(),
            sent_as: sent.text.trim().to_string(),
            sent: now,
            turn: None,
            row: Row {
                id: new_id(),
                at: now_ms(),
                after: None,
                resume: None,
            },
            told: false,
            listed: false,
            shown: false,
            behind: None,
            now: None,
        }
    }

    /// The row it has yet to get. `None`: it's in the transcript.
    pub(super) fn row_to_come(&self) -> Option<Box<Row>> {
        (!self.listed).then(|| Box::new(self.row.clone()))
    }
}

/// The one of `steers` that `text`, an agent's word on a message, is about.
fn about(steers: &[Steer], text: &str) -> Option<usize> {
    (steers.iter())
        .position(|s| [&s.sent_as, &s.text].iter().any(|w| *w == text.trim()))
        .or_else(|| {
            // (A message of pictures alone has no words, which every text would hold.)
            let holds = |w: &&String| !w.is_empty() && text.contains(w.as_str());
            (steers.iter()).position(|s| [&s.sent_as, &s.text].iter().any(holds))
        })
}

impl LiveThread {
    /// The calls running in its turn, oldest first, with their titles and details.
    fn running_calls(&self) -> Vec<(&str, &str, &str)> {
        let mut calls: Vec<_> = self
            .items
            .iter()
            .rev()
            .take_while(|i| !matches!(i, Item::TurnEnd { .. }))
            .filter_map(|i| match i {
                Item::Tool {
                    id,
                    title,
                    detail,
                    status: ToolStatus::Running,
                    ..
                } => Some((id.as_str(), title.as_str(), detail.as_str())),
                _ => None,
            })
            // A sub-agent in the background keeps its row running, and holds nothing up.
            .filter(|(id, ..)| {
                !self
                    .background
                    .iter()
                    .any(|b| b.task.call.as_deref() == Some(id))
            })
            .collect();
        calls.reverse();
        calls
    }

    /// `steer` goes in the transcript, at `ix`: the agent has it, or may have.
    fn land(&mut self, steer: &Steer, ix: usize) {
        if steer.listed {
            return;
        }
        let resume = steer.row.resume.clone().map(|p| ResumePoint {
            after: self.mark.clone().or(p.after),
            ..p
        });
        let message = Item::User {
            text: steer.text.clone(),
            images: (steer.images.iter())
                .map(|p| p.display().to_string())
                .collect(),
            at: Some(now_ms()),
            resume,
            aside: false,
        };
        self.items.insert_as(steer.row.id.clone(), ix, message);
        self.revision += 1;
    }

    /// Every message still waiting goes in the transcript. Whether any waited.
    pub(super) fn land_steers(&mut self) -> bool {
        self.keep_steers(|_| false)
    }

    /// The agent has taken in a message sent mid-turn: it goes in the transcript. Whether one
    /// waited for it.
    pub(super) fn steer_read(&mut self, text: &str) -> bool {
        // For one that says no more of it than this, that's having it for good.
        if !self.waits_there.iter().any(|m| m.is(text))
            && let Some(ix) = self.sent_into.iter().position(|m| m.is(text))
        {
            self.sent_into.remove(ix);
        }
        let Some(ix) = about(&self.steers, text) else {
            return false;
        };
        let steer = self.steers.remove(ix);
        self.land(&steer, self.items.len());
        true
    }

    /// A turn begins with `message`, whose `row` is for should it have to wait.
    pub(super) fn begins_with(&mut self, message: Unheard, row: Option<Steer>) {
        self.steers_out = (row.into_iter())
            .map(|s| Steer { listed: true, ..s })
            .collect();
        self.sent_into.clear();
        self.left.clear();
        self.began = Some(message.clone());
        self.unheard = Some(message);
    }

    /// What was just sent is `message`, sent before: it's made of the messages that was.
    pub(super) fn said_again(&mut self, message: Unheard) {
        // (The agent may have begun a turn by itself first.)
        let into = self.sent_into.iter_mut().rfind(|m| m.sent == message.sent);
        match into {
            Some(m) => *m = message,
            None => {
                self.began = Some(message.clone());
                self.unheard = Some(message);
            }
        }
    }

    /// A message waits in the turn the agent is on: it's kept until the agent has it for good. One
    /// sent into the turn is waited for already. One sent to begin a turn, or sent as the turn
    /// before ended, met one the agent began by itself: whether it's one of those, which has a row
    /// from now on.
    pub(super) fn message_waits(&mut self, text: &str) -> bool {
        // Of two in the same words, the one that began the turn isn't the one that waits.
        let message = match self.sent_into.iter().position(|m| m.is(text)) {
            Some(ix) => Some(self.sent_into.remove(ix)),
            None => {
                let began = self.began.take_if(|m| m.is(text));
                // The turn's output isn't for it.
                self.unheard = self.unheard.take().filter(|_| began.is_none());
                began
            }
        };
        self.waits_there.extend(message);

        // Only in the very words it was sent in: a short one's are in many others, another
        // agent's among them.
        let row = |s: &Steer| !s.told && s.sent_as == text.trim();
        if let Some(s) = self.steers.iter_mut().find(|s| row(s)) {
            s.told = true;
            return false;
        }
        let out = self.steers_out.iter().rposition(row);
        let (Some(turn), Some(ix)) = (self.turn_started, out) else {
            return false;
        };
        self.steers.push(Steer {
            turn: Some(turn),
            told: true,
            ..self.steers_out.remove(ix)
        });
        true
    }

    /// The agent has a message in its session for good: whatever becomes of its turn or its
    /// process, that isn't sent again.
    pub(super) fn message_kept(&mut self, text: &str) {
        for messages in [&mut self.left, &mut self.waits_there] {
            if let Some(ix) = messages.iter().position(|m| m.is(text)) {
                messages.remove(ix);
                return;
            }
        }
        self.unheard.take_if(|m| m.is(text));
        self.carry.take_if(|m| m.is(text));
    }

    /// The agent's process is gone. What was sent into its turn and it said nothing of, it may
    /// never have had (`says`: it would have said). What's still held here goes to the next one.
    pub(super) fn process_gone(&mut self, says: bool) {
        let mut held: Vec<(&String, &Vec<PathBuf>)> = (self.held.iter())
            .filter_map(|c| match c {
                Command::Prompt { text, images } => Some((text, images)),
                _ => None,
            })
            .collect();
        let mut is_held = |m: &Unheard| {
            let at = (held.iter()).position(|h| *h == (&m.sent.text, &m.sent.images));
            at.map(|ix| held.remove(ix)).is_some()
        };
        let first = self.unheard.take_if(|m| is_held(m));
        let (stay, gone): (Vec<_>, Vec<_>) =
            (std::mem::take(&mut self.sent_into).into_iter()).partition(|m| is_held(m) || !says);
        self.sent_into = first.into_iter().chain(stay).collect();
        self.waits_there.extend(gone);
    }

    /// What the agent may not have, as far as it has said (`says`: it says what waits). Not what
    /// it was sent into a turn that's over, if it's one that wouldn't say.
    pub(super) fn may_be_lost(&self, says: bool) -> impl Iterator<Item = &Unheard> {
        let running = self.turn_started.is_some();
        (self.carry.iter())
            .chain(self.unheard.iter().filter(move |_| running))
            .chain(&self.waits_there)
            .chain(self.sent_into.iter().filter(move |_| running || says))
    }

    /// Nothing the agent was sent goes again.
    pub(super) fn forget_sent(&mut self) {
        (self.began, self.unheard) = (None, None);
        for messages in [&mut self.sent_into, &mut self.left, &mut self.waits_there] {
            messages.clear();
        }
    }

    /// Its turn is over, with `error` if it failed or was stopped.
    pub(super) fn turn_over(&mut self, error: Option<&str>) {
        self.began = None;
        self.left.extend(self.unheard.take());
        // Everything is answered, or the user wants none of it answered now.
        if matches!(error, None | Some("Interrupted")) {
            self.waits_there.clear();
        }
    }

    /// Keeps the messages `keep` says to. The rest go in the transcript, and are put aside, as the
    /// agent may say yet that one waits (`message_waits`). Whether any went.
    fn keep_steers(&mut self, keep: impl Fn(&Steer) -> bool) -> bool {
        let (kept, gone): (Vec<_>, Vec<_>) =
            (std::mem::take(&mut self.steers).into_iter()).partition(|s| keep(s));
        self.steers = kept;
        let any = !gone.is_empty();
        for steer in gone {
            // Ahead of what the turn ended on, which is told by being the last (`recover`).
            let ix = self.items.before_end(steer.row.after.as_deref());
            self.land(&steer, ix);
            self.steers_out.push(Steer {
                told: false,
                listed: true,
                ..steer
            });
        }
        any
    }

    /// A message of the user's the agent hasn't read yet.
    fn steer_unread(&self) -> bool {
        !self.steers.is_empty()
    }

    /// A turn begins: what was sent into the one before goes in the transcript, ahead of it.
    /// Whether any of it was unread, which Trek's waits were told and now aren't to go by.
    pub(super) fn steers_turn_begins(&mut self) -> bool {
        self._steers = None;
        self.land_steers()
    }

    /// The messages sent into a turn that isn't the one running go in the transcript: theirs
    /// went some other way than by beginning another (it ended, the agent was changed under it,
    /// the thread archived). Nothing reads them now, and nothing waits on them. Whether any went.
    fn steers_of_this_turn(&mut self) -> bool {
        let turn = self.turn_started.filter(|_| self.commands.is_some());
        self.keep_steers(|s| turn.is_some() && s.turn == turn)
    }
}

/// What the user knows a step by: "gh pr checks 12 --watch", "“Run the tests”", "linear
/// wait_for_issue".
fn step_name(title: &str, detail: &str) -> Said {
    let detail = detail.trim();
    match activity::tool_kind(title) {
        ToolKind::Agent => said!("steer-its-sub-agent"),
        ToolKind::Command if super::attention::is_sentence(detail) => {
            format!("“{}”", clip(detail)).into()
        }
        ToolKind::Command => {
            let line = super::attention::without_cd(detail);
            (line.lines().map(str::trim))
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .map_or_else(|| said!("steer-its-command"), |l| clip(l).into())
        }
        // Trek's own say what they did, not what they are.
        _ if activity::labelled(title) => said!("steer-its-step"),
        _ => match activity::op(title, detail, None) {
            op if op.text.is_empty() => op.verb,
            op => {
                let room = STEP_CHARS.saturating_sub(op.verb.chars().count() + 1);
                op.verb.and(" ", clip_to(&op.text, room.max(1)))
            }
        },
    }
}

fn clip(text: &str) -> String {
    clip_to(text, STEP_CHARS)
}

fn clip_to(text: &str, most: usize) -> String {
    match text.chars().count() > most {
        true => {
            let cut: String = text.chars().take(most - 1).collect();
            format!("{}…", cut.trim_end())
        }
        false => text.to_string(),
    }
}

impl Workspace {
    /// Whether what the user sends into `id`'s turn may be out of their sight until it's read, if
    /// it's only a row above the prompt: the editor's chat, side chats and the bots' page draw
    /// none, nor does every phone (`from_phone`).
    fn no_row_for(&self, id: &str, from_phone: bool) -> bool {
        from_phone
            || self
                .thread(id)
                .is_some_and(|t| t.editor_chat || t.side_of.is_some())
            || self.bot_of_thread(id).is_some()
    }

    /// The row of the user's message `text`, on its way into `id`'s running turn, to be taken back
    /// to `resume` by a rewind to it. `None`: it's in the agent's hands as it goes, and the
    /// transcript has it now.
    pub(super) fn steer(
        &self,
        id: &str,
        text: &str,
        images: &[PathBuf],
        resume: Option<ResumePoint>,
        from_phone: bool,
        cx: &Context<Self>,
    ) -> Option<Steer> {
        // A command of the agent's own runs as a turn of its own, after this one.
        if orch::is_wake(text) || text.starts_with('/') {
            return None;
        }
        let says = trek_agents::takes_messages_mid_turn(&self.thread(id)?.agent);
        let live = self.live.get(id)?;
        let behind = (!says).then(|| {
            (live.running_calls().iter())
                .map(|(call, ..)| call.to_string())
                .collect::<Vec<_>>()
        });
        if behind.as_ref().is_some_and(Vec::is_empty) {
            return None;
        }
        let message = Queued::new(text, images.to_vec());
        let listed = self.no_row_for(id, from_phone);
        // (A failure said already may be all its turn ends with: that stays last.)
        let failed = |i: &Item| matches!(i, Item::Error { .. } | Item::Limit { .. });
        let last = live.items.iter().rposition(|i| !failed(i));
        let steer = Steer::new(&message, &message, cx.background_executor().now());
        Some(Steer {
            turn: live.turn_started,
            row: Row {
                after: last.and_then(|ix| live.items.id_at(ix)).map(str::to_string),
                resume,
                ..steer.row
            },
            listed,
            shown: !listed,
            behind,
            ..steer
        })
    }

    /// The message of `steer` has gone into `id`'s running turn, as `sent`.
    pub(super) fn steer_sent(
        &mut self,
        id: &str,
        steer: Steer,
        sent: &Queued,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.steers_of_this_turn();
        live.steers.push(Steer {
            sent_as: sent.text.trim().to_string(),
            ..steer
        });
        live.untold = true;
        self.watch_steers(id, cx);
        self.queue_changed(id, cx);
    }

    /// A prompt has left for `id`'s agent: Trek's own waits end now for a message the user sent
    /// into the turn. Not before, or the agent is told of one it hasn't been sent.
    pub(super) fn prompt_left(&mut self, id: &str) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if std::mem::take(&mut live.untold)
            && live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, true);
        }
    }

    pub(super) fn watch_steers(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let thread = id.to_string();
        live._steers = Some(cx.spawn(async move |this, cx| {
            loop {
                let wait = this.update(cx, |ws, cx| ws.steers_wait(&thread, cx));
                let Ok(Some(wait)) = wait else { return };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Have the step `id`'s messages wait behind make way, the grace over. How long until the
    /// next look; `None`: none waits.
    fn steers_wait(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Duration> {
        let now = cx.background_executor().now();
        let live = self.live.get_mut(id)?;
        let landed = live.steers_of_this_turn();
        let mut changed = landed;
        if landed
            && !live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, false);
        }
        for s in &mut live.steers {
            if (s.now).is_some_and(|at| now.duration_since(at) >= STOPPING) {
                s.now = None;
                changed = true;
            }
        }
        if live.steers.is_empty() {
            live._steers = None;
        }
        let graced = |s: &Steer| now.duration_since(s.sent) >= STEER_GRACE;
        for s in live.steers.iter_mut().filter(|s| !s.shown) {
            s.shown = graced(s);
            changed |= s.shown;
        }
        // Still held back itself, behind git work: there's nothing to make way for yet.
        // Nor while the user is asked something: a call that hasn't had their yes must not be
        // moved on without it.
        if live.steers.iter().any(graced)
            && live.held.is_empty()
            && live.permissions.is_empty()
            && let Some(tx) = &live.commands
        {
            let _ = tx.try_send(Command::MakeWay);
        }
        let next = (live.steers.iter())
            .filter(|s| !graced(s))
            .map(|s| STEER_GRACE.saturating_sub(now.duration_since(s.sent)))
            .chain((live.steers.iter().any(graced)).then_some(AGAIN))
            .min();
        if landed {
            self.persist_items(id, cx);
        }
        if changed {
            self.queue_changed(id, cx);
        }
        next
    }

    /// `id`'s agent has read something, or a step or its turn has ended: what no longer waits
    /// goes in the transcript.
    pub(super) fn steers_moved(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let mut landed = live.steers_of_this_turn();
        if !live.steers.is_empty() {
            let running: Vec<String> = (live.running_calls().iter())
                .map(|(call, ..)| call.to_string())
                .collect();
            landed |= live.keep_steers(|s| {
                (s.behind.as_ref()).is_none_or(|b| b.iter().any(|call| running.contains(call)))
            });
        }
        if !live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, false);
        }
        if landed {
            self.persist_items(id, cx);
        }
        self.queue_changed(id, cx);
    }

    /// The messages the user sent into `id`'s running turn that its agent hasn't read, each with
    /// what it waits on.
    pub fn steers(&self, id: &str) -> Vec<tr::Steer> {
        self.steers_saying(id, String::from)
    }

    /// `steers` for the composer: what each waits on is in the language the app shows.
    pub fn steers_shown(&self, id: &str) -> Vec<tr::Steer> {
        self.steers_saying(id, |s| s.shown().into_owned())
    }

    fn steers_saying(&self, id: &str, words: fn(Said) -> String) -> Vec<tr::Steer> {
        let Some(live) = self.live.get(id) else {
            return vec![];
        };
        if crate::machines::is_remote(id) {
            return live.machine_steers.clone();
        }
        // One of a turn that's gone goes in the transcript at the next look, and not shown until
        // then.
        let shown = |s: &&Steer| s.shown && s.turn == live.turn_started;
        if !live.steers.iter().any(|s| shown(&s)) {
            return vec![];
        }
        let calls = live.running_calls();
        let step = calls.last().map(|(_, title, detail)| {
            let name = step_name(title, detail);
            match calls.len() - 1 {
                0 => name,
                more => said!("steer-steps", step = name, more = more),
            }
        });
        let asks = !live.permissions.is_empty();
        let stopping = live.stop_asked.is_some() && live.stop_asked == live.turn_started;
        (live.steers.iter())
            .filter(shown)
            .map(|s| {
                let says = match &step {
                    _ if asks => said!("steer-after-answer"),
                    Some(step) if s.now.is_some() => said!("steer-stopping", step = step),
                    None if s.now.is_some() => said!("steer-sending"),
                    Some(step) => said!("steer-waiting", step = step),
                    None => said!("steer-next-step"),
                };
                tr::Steer {
                    text: s.text.clone(),
                    images: s.images.len() as u32,
                    says: words(says),
                    send_now: !asks && !stopping && s.now.is_none(),
                }
            })
            .collect()
    }

    /// Send now, on a message the agent hasn't read: the step it waits behind is stopped if it
    /// can't be left running, and the turn goes on with the message (with all of them, if several
    /// wait). Pressed again before that's had time to work (a second tap from the phone), it
    /// asks nothing more.
    pub fn steer_now(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if crate::machines::is_remote(id) {
            self.machine_steer_now(id, cx);
            return Ok(());
        }
        // What a turn that has gone was sent isn't this one's to read.
        self.steers_moved(id, cx);
        let now = cx.background_executor().now();
        let read = || "It's been read already.".to_string();
        let live = self.live.get_mut(id).ok_or_else(read)?;
        if !live.steer_unread() {
            return Err(read());
        }
        if !live.permissions.is_empty() {
            return Err("It's waiting for your answer first.".into());
        }
        if live.stop_asked.is_some() && live.stop_asked == live.turn_started {
            return Err("It's stopping.".into());
        }
        if !live.steers.iter().any(|s| s.now.is_none()) {
            return Ok(());
        }
        let sent = (live.commands.as_ref()).is_some_and(|tx| tx.try_send(Command::ReadNow).is_ok());
        if !sent {
            return Err("The agent isn't there to be told. Send it again.".into());
        }
        for s in &mut live.steers {
            s.now = Some(now);
        }
        self.queue_changed(id, cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steer(text: &str, images: usize, turn: Option<Instant>) -> Steer {
        let message = Queued::new(text, vec![PathBuf::from("shot.png"); images]);
        Steer {
            turn,
            ..Steer::new(&message, &message, Instant::now())
        }
    }

    fn said(live: &LiveThread) -> Vec<String> {
        (live.items.iter())
            .filter_map(|i| match i {
                Item::User { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// A picture sent alone has no words, which are in every message: another's being read
    /// says nothing of it.
    #[test]
    fn a_picture_alone_isnt_read_because_another_message_was() {
        let mut live = LiveThread::default();
        live.steers.push(steer("", 1, None));
        assert!(!live.steer_read("/tmp/report.txt is the file"));
        assert!(live.steer_unread() && said(&live).is_empty());
        assert!(live.steer_read(""));
        assert!(!live.steer_unread());
        assert_eq!(said(&live), [""]);
    }

    /// Read, a message goes in the transcript at the session's point where it was read: a rewind
    /// to it takes back what the agent did before it as well.
    #[test]
    fn a_message_read_goes_in_the_transcript_at_the_point_it_was_read() {
        let mut live = LiveThread::default();
        let mut waiting = steer("use the staging key", 0, None);
        waiting.row.resume = Some(ResumePoint {
            session: "s".into(),
            after: Some("sent".into()),
        });
        live.steers.push(waiting);
        live.mark = Some("read".into());
        assert!(live.steer_read("use the staging key"));
        let resume = (live.items.iter()).find_map(|i| match i {
            Item::User { resume, .. } => resume.clone(),
            _ => None,
        });
        assert_eq!(resume.and_then(|r| r.after).as_deref(), Some("read"));
    }

    fn sent(text: &str, sent_as: &str) -> (Unheard, Steer) {
        let (message, sent) = (Queued::new(text, vec![]), Queued::new(sent_as, vec![]));
        let row = Steer::new(&message, &sent, Instant::now());
        (Unheard::new(vec![message], sent), row)
    }

    /// The message a turn began with waits in it only if the agent says so of that very message.
    /// The turn's output isn't for it then: it's kept until the agent has it for good.
    #[test]
    fn only_the_message_itself_is_said_to_wait() {
        let mut live = LiveThread {
            turn_started: Some(Instant::now()),
            ..Default::default()
        };
        let (what, row) = sent("continue", "What an agent sent.\n\ncontinue");
        let words = what.sent.text.clone();
        live.begins_with(what.clone(), Some(row));
        assert!(!live.message_waits("Don't continue with the first one."));
        assert!(live.steers.is_empty() && live.waits_there.is_empty());
        assert_eq!(live.unheard, Some(what.clone()));

        assert!(live.message_waits(&words));
        assert_eq!(live.steers[0].text, "continue", "in the user's own words");
        assert_eq!(
            (&live.unheard, &live.waits_there),
            (&None, &vec![what.clone()])
        );
        assert!(!live.message_waits(&words), "once");

        // Read, it's off the row. It goes again until the agent has it for good.
        live.steer_read(&words);
        assert!(
            live.steers.is_empty() && said(&live).is_empty(),
            "it was listed"
        );
        live.message_kept("continue");
        assert_eq!(live.waits_there, [what]);
        live.message_kept(&words);
        assert!(live.waits_there.is_empty());
    }

    /// Two messages in the same words, behind one that's a part of both and began the turn: each
    /// has its row, and each is told of by itself.
    #[test]
    fn messages_in_the_same_words_are_told_apart_by_their_order() {
        let mut live = LiveThread {
            turn_started: Some(Instant::now()),
            ..Default::default()
        };
        let (first, row) = sent("continue", "continue");
        live.begins_with(first.clone(), Some(row));
        for note in ["one", "two"] {
            let (mut message, row) = sent("continue", "continue");
            message.said.push(Queued::new(note, vec![]));
            live.sent_into.push(message);
            live.steers.push(row);
        }
        assert!(!live.message_waits("continue") && !live.message_waits("continue"));
        assert!(live.steers_out.len() == 1 && live.steers.iter().all(|s| s.told));
        assert_eq!(live.unheard, Some(first.clone()), "that one doesn't wait");
        let left = |live: &LiveThread| -> Vec<String> {
            (live.waits_there.iter())
                .map(|m| m.said[1].text.clone())
                .collect()
        };
        assert_eq!(left(&live), ["one", "two"]);
        live.steer_read("continue");
        assert_eq!(live.steers.len(), 1);

        // The turn fails, and the agent has the first and then the second for good.
        live.turn_over(Some("The network"));
        assert_eq!((&live.unheard, &live.left), (&None, &vec![first]));
        live.message_kept("continue");
        assert!(live.left.is_empty() && left(&live) == ["one", "two"]);
        live.message_kept("continue");
        assert_eq!(left(&live), ["two"]);

        // Stopped, or answered, nothing goes again.
        live.turn_over(Some("Interrupted"));
        assert!(live.waits_there.is_empty());
    }

    /// An agent that says only what it has read (Codex): what it was sent into its turn is kept
    /// until then. Its process gone, what's still held here goes from here, and nothing else does.
    #[test]
    fn what_an_agent_hasnt_said_it_read_may_be_lost() {
        let texts = ["Look at the checks.", "one", "two", "three"];
        let [first, rest @ ..] = texts.map(|text| sent(text, text).0);
        let lost = |live: &LiveThread, says: bool| -> Vec<String> {
            let lost = live.may_be_lost(says);
            lost.map(|m| m.sent.text.clone()).collect()
        };
        let mut live = LiveThread {
            turn_started: Some(Instant::now()),
            ..Default::default()
        };
        live.begins_with(first, None);
        live.sent_into = rest.to_vec();
        assert_eq!(lost(&live, false), texts);
        live.steer_read("one");
        assert_eq!(lost(&live, false), [texts[0], "two", "three"]);

        for text in [texts[0], "three"] {
            live.held.push(Command::Prompt {
                text: text.into(),
                images: vec![],
            });
        }
        live.process_gone(true);
        live.turn_over(Some("exited"));
        assert!(live.left.is_empty() && live.waits_there == rest[1..2]);
        live.turn_started = None;
        assert_eq!(lost(&live, true), ["two", texts[0], "three"]);
        assert_eq!(lost(&live, false), ["two"], "it wouldn't say of the others");
    }

    #[test]
    fn a_step_goes_by_the_name_the_user_knows() {
        for (title, detail, name) in [
            (
                "Run command",
                "gh pr checks 12 --watch",
                "gh pr checks 12 --watch",
            ),
            ("Run command", "cd /some/where && cargo test", "cargo test"),
            (
                "Run command",
                "\n# wait for it\nsleep 300\necho done",
                "sleep 300",
            ),
            ("Run command", "Watch the CI run", "“Watch the CI run”"),
            ("Run command", "", "its command"),
            ("Subagent", "Look for callers", "its sub-agent"),
            ("mcp__linear__wait_for_issue", "", "linear wait_for_issue"),
        ] {
            assert_eq!(step_name(title, detail), name, "{title}: {detail}");
        }
        let long = step_name("Run command", &"x".repeat(200));
        assert_eq!(long.chars().count(), STEP_CHARS);
        assert!(long.ends_with('…'));
    }

    /// A message belongs to the turn it was sent into. When that one has gone and another has
    /// begun before Trek looked again, it goes in the transcript rather than wait in the new one.
    #[test]
    fn a_message_of_a_turn_that_went_isnt_kept_for_the_next() {
        let began = Instant::now();
        let (tx, _commands) = async_channel::unbounded();
        let mut live = LiveThread {
            commands: Some(tx),
            turn_started: Some(began),
            ..Default::default()
        };
        live.steers.push(steer("one", 0, live.turn_started));
        assert!(!live.steers_of_this_turn());

        live.turn_started = Some(began + Duration::from_millis(1));
        live.steers.push(steer("two", 0, live.turn_started));
        assert!(live.steers_of_this_turn());
        let left: Vec<_> = live.steers.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(left, ["two"]);
        assert_eq!(said(&live), ["one"]);

        // And with no session, or no turn, none is.
        live.commands = None;
        assert!(live.steers_of_this_turn() && live.steers.is_empty());
        assert_eq!(said(&live), ["one", "two"]);

        // A turn that begins takes none along, and says whether Trek's waits had been told.
        assert!(!live.steers_turn_begins());
        live.steers.push(steer("three", 0, live.turn_started));
        assert!(live.steers_turn_begins() && live.steers.is_empty());
        assert_eq!(said(&live), ["one", "two", "three"]);
    }
}
