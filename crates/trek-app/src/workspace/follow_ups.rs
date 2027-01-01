//! The follow-ups queued behind a running turn, one by one: the composer's rows move them, send
//! one now, take one back to change it, or remove it (`composer::queue`). And the messages
//! another thread's agent sends (`send_to_thread`), which are queued only when they must be.
//!
//! The user's own (`Queued::from` is `None`): sent one per finished turn, and back in the
//! composer once the turn they were for stops or fails.
//!
//! An agent's:
//! - It joins the running turn, as the user's Return does. An agent that may turn a message down
//!   mid-turn (`trek_agents::takes_messages_mid_turn`) gets it once the turn ends instead.
//! - What agents sent and is waiting goes as one message, oldest first, in one turn
//!   (`trek_core::queue::together`).
//! - It never goes to the composer: it isn't the user's draft. Where the user's go back, it stays
//!   queued with its sender, and it's kept so across a restart (`unsent`).
//! - Left behind by a turn that stopped or failed, or by a quit, it goes when the thread goes on:
//!   with the resumed turn, with the user's next message, or with another an agent sends
//!   (`LiveThread::left_behind`). Opening the thread, or a sub-agent's report there, isn't that.
//! - It never goes while the thread waits for the user's answer (`NeedsApproval`, or a plan offered
//!   after its turn): it would answer for them.
//!
//! One from a thread that didn't start this one (`Queued::from_peer`) goes only while its sender may
//! write here (`Workspace::may_write`), which is looked at again as it's to go (`look_again`): the
//! setting, either thread's access or its plan mode may have changed since it was sent. Held then,
//! it's a row for the user to send (`Queued::by_hand`) or remove, and the rest goes on.
//!
//! The user's Stop always wins:
//! - After it (`LiveThread::stopped`) nothing an agent had sent goes by itself, whatever turn the
//!   agent takes on its own meanwhile (a watcher, a sub-agent's report) and even if the turn ended
//!   well before the stop reached it. It's a row to send or remove, or goes with the user's next
//!   message.
//! - One that comes while the stop is under way waits the same.
//! - The user's own that were queued go back to the composer, even if the turn ended well just as
//!   they pressed it: one of those starting by itself would undo the Stop, for agents' too.
//! - An agent may stop a turn for its message (`When::StopFirst`). A Stop from the user, before it
//!   or after, undoes that: the message waits.
//! - What an agent sends to a thread that's already stopped starts a turn, as it always has: that's
//!   a new message, sent after the Stop. `send_to_thread` tells the agent the user had stopped it.
//!   Only the agent that started the thread may, as only it may stop a turn: another's is refused.

use super::{LiveThread, UndoAction, Workspace, WorkspaceEvent};
use gpui_kit::Context;
use trek_agents::Command;
use trek_core::limit::Pause;
use trek_core::queue::{self, Queued, Unheard};
use trek_core::settings::FollowUp;
use trek_core::store::Item;
use trek_core::{RunState, orchestrate as orch, rewind};
use trek_i18n::t;

/// How an agent's message goes to a thread that's at work (`send_to_thread`'s `when`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum When {
    /// Into the running turn.
    #[default]
    Now,
    /// Once the turn is over.
    AfterTurn,
    /// The turn is stopped, then it goes.
    StopFirst,
}

impl When {
    pub fn parse(s: &str) -> Option<When> {
        Some(match s {
            "now" => When::Now,
            "after_turn" => When::AfterTurn,
            "stop_first" => When::StopFirst,
            _ => return None,
        })
    }
}

/// What became of an agent's message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// It's in the running turn.
    Joined,
    /// It waits for the turn to end, as asked.
    AfterTurn,
    /// The same, because its agent takes none mid-turn.
    CantJoin,
    /// The turn was told to stop, and the message goes as it has.
    StopFirst,
    /// The thread wasn't in a turn: the message started one.
    Started,
    /// The same, in a thread the user had stopped.
    StartedStopped,
    /// The user is stopping the turn: it waits for them.
    UserStopped,
    /// It waits for the usage limit to reset.
    AfterReset,
    /// It waits for the thread to be ready (its worktree being made, its agent updating).
    NotReady,
}

impl Delivery {
    pub fn key(self) -> &'static str {
        match self {
            Delivery::Joined => "joined_turn",
            Delivery::AfterTurn | Delivery::CantJoin => "waits_for_turn_end",
            Delivery::StopFirst => "stopped_then_sent",
            Delivery::Started | Delivery::StartedStopped => "started_turn",
            Delivery::UserStopped => "waits_for_user",
            Delivery::AfterReset => "waits_for_limit_reset",
            Delivery::NotReady => "waits_until_ready",
        }
    }

    /// What its sender is told.
    pub fn note(self) -> &'static str {
        match self {
            Delivery::Joined => "Your message joined its running turn.",
            Delivery::AfterTurn => "It's working: your message waits for its turn to end.",
            Delivery::CantJoin => {
                "It's working, and its agent takes no messages mid-turn: yours waits for its turn to end. To reach it sooner, send with when \"stop_first\"."
            }
            Delivery::StopFirst => {
                "Its turn was stopped, and your message goes to it as its next one."
            }
            Delivery::Started => "Sent: it starts a turn with your message.",
            Delivery::StartedStopped => {
                "Sent: it starts a turn with your message. The user had stopped this thread's last turn."
            }
            Delivery::UserStopped => {
                "The user is stopping this thread: your message waits there, and goes when they send it or write there next."
            }
            Delivery::AfterReset => {
                "It's paused at a usage limit: your message goes when that resets."
            }
            Delivery::NotReady => "It isn't ready yet: your message goes as soon as it is.",
        }
    }

    /// `note`, for a sender that didn't start the thread and so can't stop its turn.
    pub fn note_to_peer(self) -> &'static str {
        match self {
            Delivery::CantJoin => {
                "It's working, and its agent takes no messages mid-turn: yours waits for its turn to end."
            }
            _ => self.note(),
        }
    }
}

/// `live`'s queue, to wait in a pause (a usage limit, no connection) and go as that ends. The user
/// having stopped the thread, what agents sent stays where it is, as does what's held.
pub(super) fn take_to_wait(live: &mut LiveThread) -> Vec<Queued> {
    let stopped = live.stopped;
    let (stay, go) = std::mem::take(&mut live.queued)
        .into_iter()
        .partition(|q| q.held || (stopped && q.from_agent()));
    live.queued = stay;
    go
}

impl Workspace {
    /// There's still something for `id`'s queue to wait behind: a turn, its agent's sub-agents, or
    /// whatever holds its messages. Otherwise the next message simply goes.
    pub fn queue_waits(&self, id: &str) -> bool {
        self.live
            .get(id)
            .is_some_and(|l| l.turn_started.is_some() || l.background_agents().next().is_some())
            || self.holds_queue(id)
    }

    /// Messages waiting in `id`: behind its turn, for its limit's reset, or for the user.
    pub fn messages_waiting(&self, id: &str) -> usize {
        self.queued(id) + self.pause(id).map_or(0, |p| p.queued.len())
    }

    /// Messages agents sent that wait in `id` with nothing to wait behind: for the user, or for the
    /// thread to go on.
    pub fn left_from_agents(&self, id: &str) -> usize {
        if self.queue_waits(id) {
            return 0;
        }
        self.live
            .get(id)
            .map_or(0, |l| l.queued.iter().filter(|q| q.from_agent()).count())
    }

    /// The user stopped `id`'s last turn, and it hasn't been sent anything since.
    pub fn user_stopped(&self, id: &str) -> bool {
        self.live
            .get(id)
            .is_some_and(|l| l.stopped && l.turn_started.is_none())
    }

    pub(super) fn queue_changed(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(id) {
            live.revision += 1;
        }
        // The queue rides in the thread's row on the phone.
        self.threads_gen += 1;
        cx.notify();
    }

    /// `id`'s turn is over, or stopping: what agents sent and is still there waits for the thread to
    /// go on. Kept so at once (`unsent`), as is the user's Stop.
    pub(super) fn leave_behind(&mut self, id: &str) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let theirs = live.queued.iter().any(|q| q.from_agent());
        live.left_behind |= theirs;
        if theirs || live.stopped {
            self.keep_agents_queue();
        }
    }

    /// An agent's new message is to go in `id`: what others had sent and was left there may go
    /// with it.
    pub(super) fn agents_may_go(&mut self, id: &str) {
        let live = self.live.entry(id.to_string()).or_default();
        (live.stopped, live.left_behind) = (false, false);
    }

    /// `message` waits in `id`, last.
    pub(super) fn queue_push(&mut self, id: &str, message: Queued, cx: &mut Context<Self>) {
        let agents = message.from_agent();
        (self.live.entry(id.to_string()).or_default().queued).push(message);
        if agents {
            self.keep_agents_queue();
        }
        self.queue_changed(id, cx);
    }

    /// Move queued message `ix` to place `to`.
    pub fn queue_move(&mut self, id: &str, ix: usize, to: usize, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if ix == to || ix >= live.queued.len() || to >= live.queued.len() {
            return;
        }
        let message = live.queued.remove(ix);
        live.queued.insert(to, message);
        self.queue_changed(id, cx);
    }

    /// Take queued message `ix` off the queue.
    pub fn queue_take(&mut self, id: &str, ix: usize, cx: &mut Context<Self>) -> Option<Queued> {
        let live = self.live.get_mut(id).filter(|l| ix < l.queued.len())?;
        let message = live.queued.remove(ix);
        if message.from_agent() {
            self.keep_agents_queue();
        }
        self.queue_changed(id, cx);
        Some(message)
    }

    /// Put a message back at place `ix` (at the end, if the queue has since got shorter). Nothing
    /// left to wait behind, one of the user's goes back to the composer rather than sit there
    /// unsent: the one showing the thread, or the first to show it again (an undo from a toast,
    /// with the thread off screen, has no composer to take it). An agent's stays a row.
    pub fn queue_put(&mut self, id: &str, ix: usize, message: Queued, cx: &mut Context<Self>) {
        if !message.from_agent() && !self.queue_waits(id) {
            if !self.on_screen(id) {
                let live = self.live.entry(id.to_string()).or_default();
                live.left_over.push(message);
                live.revision += 1;
                return;
            }
            cx.emit(WorkspaceEvent::RestoreQueued {
                thread: id.to_string(),
                text: message.text,
                images: message.images,
            });
            return;
        }
        let agents = message.from_agent();
        // It was taken from what waits for the limit's reset: back there.
        if agents && self.pause(id).is_some_and(|p| p.resume) {
            self.update_pause(id, cx, |p| p.queued.insert(ix.min(p.queued.len()), message));
            return;
        }
        let waits = self.queue_waits(id);
        let live = self.live.entry(id.to_string()).or_default();
        let at = ix.min(live.queued.len());
        live.queued.insert(at, message);
        if agents {
            live.left_behind |= !waits;
            self.keep_agents_queue();
        }
        self.queue_changed(id, cx);
    }

    /// Remove queued message `ix`, with a toast to take that back.
    pub fn queue_remove(&mut self, id: &str, ix: usize, cx: &mut Context<Self>) {
        let Some(message) = self.queue_take(id, ix, cx) else {
            return;
        };
        self.say_removed(id, ix, message, cx);
    }

    pub(super) fn say_removed(
        &mut self,
        id: &str,
        ix: usize,
        message: Queued,
        cx: &mut Context<Self>,
    ) {
        cx.emit(WorkspaceEvent::Toast {
            message: t!("queue-removed"),
            undo: Some(UndoAction::Requeue {
                thread: id.to_string(),
                ix,
                message,
            }),
        });
    }

    /// Why a message queued in `id` can't go this moment. `None`: it can, into the running turn or
    /// as a turn of its own.
    pub fn cant_send_now(&self, id: &str) -> Option<String> {
        let t = self.thread(id)?;
        let live = self.live.get(id)?;
        if t.run_state == RunState::NeedsYou || !live.permissions.is_empty() {
            return Some("It's waiting for your answer first.".into());
        }
        if self.holds_messages(id) {
            return Some("It goes as soon as the thread is ready.".into());
        }
        if live.turn_started.is_none() {
            return self
                .held_back(id)
                .then(|| "It's paused at a usage limit.".to_string());
        }
        if live.stop_asked == live.turn_started {
            return Some("It's stopping.".into());
        }
        (!trek_agents::takes_messages_mid_turn(&t.agent))
            .then(|| format!("{} takes it once this turn ends.", t.agent.display_name()))
    }

    /// Send queued message `ix` now: into the running turn, or as a turn of its own. What else is
    /// queued keeps waiting.
    pub fn queue_send_now(
        &mut self,
        id: &str,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(why) = self.cant_send_now(id) {
            return Err(why);
        }
        let gone = || "That message isn't queued any more.".to_string();
        let at = |ws: &Self| {
            let l = ws.live.get(id)?;
            l.queued.get(ix).cloned()
        };
        let message = at(self).ok_or_else(gone)?;
        // Muse's goes only as it was allowed, as when its turn comes.
        self.muse_look_again(id, cx);
        if at(self).as_ref() != Some(&message) {
            return Err(gone());
        }
        let mut message = self.queue_take(id, ix, cx).ok_or_else(gone)?;
        message.by_hand = !message.awaited_by.is_empty();
        self.deliver(id, message, Some(FollowUp::Steer), false, cx);
        Ok(())
    }

    /// Send `message`, another thread's agent's, to `id`. The caller has checked that it may, and
    /// that the thread isn't waiting for the user's answer.
    pub(super) fn send_from_agent(
        &mut self,
        id: &str,
        message: Queued,
        when: When,
        cx: &mut Context<Self>,
    ) -> Delivery {
        self.ensure_loaded(id, cx);
        if self.holds_messages(id) {
            if !self.turn_running(id) {
                self.agents_may_go(id);
            }
            self.deliver(id, message, None, false, cx);
            return Delivery::NotReady;
        }
        let takes = self
            .thread(id)
            .is_some_and(|t| trek_agents::takes_messages_mid_turn(&t.agent));
        let live = self.live.entry(id.to_string()).or_default();
        if live.turn_started.is_some() && live.commands.is_some() {
            let stopping = live.stop_asked == live.turn_started;
            // The message that began the turn is still held back (for its checkpoint): there's
            // nothing to stop yet, and stopping would lose it.
            let unsent = (live.held.iter()).any(|c| matches!(c, Command::Prompt { .. }));
            if stopping && !live.stop_first {
                self.queue_push(id, message, cx);
                return Delivery::UserStopped;
            }
            if !stopping {
                // A turn since the one that was stopped or failed.
                (live.stopped, live.left_behind) = (false, false);
            }
            if when == When::StopFirst && !unsent {
                live.stop_first = true;
                self.queue_push(id, message, cx);
                if !stopping {
                    self.stop_turn(id, true, cx);
                }
                return Delivery::StopFirst;
            }
            if when != When::AfterTurn && takes && !stopping {
                self.deliver(id, message, Some(FollowUp::Steer), false, cx);
                return Delivery::Joined;
            }
            self.queue_push(id, message, cx);
            return match when {
                When::AfterTurn => Delivery::AfterTurn,
                _ if stopping => Delivery::StopFirst,
                _ => Delivery::CantJoin,
            };
        }
        if self
            .pause(id)
            .is_some_and(|p| p.resets_at.is_some() && !p.offline)
            && !self.held_from_schedules(id)
        {
            self.deliver(id, message, None, false, cx);
            return Delivery::AfterReset;
        }
        let stopped = self.user_stopped(id);
        let out = !self.running_children(id).is_empty()
            || (self.live.get(id)).is_some_and(|l| l.background_agents().next().is_some());
        // Between turns, it's at work through its sub-agents: they're what there is to stop.
        let stops = when == When::StopFirst && out;
        if stops {
            self.stop_turn(id, true, cx);
        }
        // With what agents had sent before it, if that still waits: one message.
        self.queue_push(id, message, cx);
        self.send_agents_queue(id, cx);
        match (stops, stopped) {
            (true, _) => Delivery::StopFirst,
            (_, true) => Delivery::StartedStopped,
            _ => Delivery::Started,
        }
    }

    /// Look again at which messages waiting in `id` may go by themselves (`Queued::held`). Each
    /// time one is about to.
    pub(super) fn look_again(&mut self, id: &str) {
        let Some(live) = self.live.get(id) else {
            return;
        };
        if live.queued.iter().all(|q| q.awaited_by.is_empty()) {
            return;
        }
        let held: Vec<bool> = (live.queued.iter()).map(|q| self.is_held(id, q)).collect();
        if let Some(live) = self.live.get_mut(id) {
            for (q, held) in live.queued.iter_mut().zip(held) {
                q.held = held;
            }
        }
    }

    /// What waited out `pause` and may not go by itself now stays in `id`, as rows.
    pub(super) fn keep_held(&mut self, id: &str, pause: &mut Pause) {
        let (held, go) = std::mem::take(&mut pause.queued)
            .into_iter()
            .partition(|q| self.is_held(id, q));
        pause.queued = go;
        self.hold(id, held, &pause.queued);
    }

    /// `unsent`, which is to go to `id`'s agent again, without what may not go by itself now: that
    /// stays, as rows.
    pub(super) fn leave_held(&mut self, id: &str, unsent: Vec<Unheard>) -> Vec<Unheard> {
        let (go, held) = Unheard::leave_out(unsent, |q| self.is_held(id, q));
        if !held.is_empty() {
            let goes: Vec<Queued> = go.iter().flat_map(|u| u.said.clone()).collect();
            let held = (held.into_iter())
                .map(|q| Queued { went: true, ..q })
                .collect();
            self.hold(id, held, &goes);
            self.keep_agents_queue();
        }
        go
    }

    /// `held` stays in `id`, as rows. Until the user sends them nobody waits for their answer, but
    /// for the senders of what `goes`. Nor does one that never went end its sender's wait for the
    /// answer to an earlier message.
    fn hold(&mut self, id: &str, held: Vec<Queued>, goes: &[Queued]) {
        if held.is_empty() {
            return;
        }
        for by in held.iter().filter(|q| q.went).flat_map(|q| &q.awaited_by) {
            if !goes.iter().any(|q| q.awaited_by.contains(by)) {
                self.stop_awaiting_for(id, by);
            }
        }
        let live = self.live.entry(id.to_string()).or_default();
        let held = held.into_iter().map(|q| Queued {
            held: true,
            went: false,
            ..q
        });
        live.queued.splice(0..0, held);
        live.revision += 1;
    }

    /// `id`'s last turn began with a message from a thread that didn't start it, and that message
    /// is the user's to send now: there's nothing else for the agent to go on with.
    pub(super) fn only_held(&self, id: &str, unsent: &[Unheard]) -> bool {
        let peers = |items: &[Item]| {
            let end = items.iter().rposition(|i| !rewind::ends_turn(i));
            let start = end.and_then(|end| rewind::turn_start(items, end + 1));
            start.is_some_and(|ix| {
                matches!(&items[ix], Item::User { text, .. } if queue::said_by_peer(text).is_some())
            })
        };
        let mut said = unsent.iter().flat_map(|u| &u.said).peekable();
        said.peek().is_some()
            && said.all(|q| self.is_held(id, q))
            && self.live.get(id).is_some_and(|l| peers(&l.items))
    }

    /// Send what agents sent and is waiting in `id`, as one message.
    pub(super) fn send_agents_queue(&mut self, id: &str, cx: &mut Context<Self>) {
        self.look_again(id);
        let taken = self
            .live
            .get_mut(id)
            .and_then(|l| queue::take_from_agents(&mut l.queued, true));
        if let Some(message) = taken {
            self.deliver(id, message, None, false, cx);
        }
    }

    /// What goes next from `id`'s queue now that a turn has ended well, or the thread is ready: its
    /// first message, what agents sent counting as one. `mine`: the user's may go. Agents' may
    /// unless it was left behind or is held, or the user stopped the thread or is being asked
    /// something.
    pub(super) fn next_queued(&mut self, id: &str, mine: bool) -> Option<Queued> {
        self.look_again(id);
        let live = self.live.get_mut(id)?;
        let theirs = !live.stopped && !live.left_behind && live.permissions.is_empty();
        let goes = |q: &Queued| match q.from_agent() {
            true => theirs && !q.held,
            false => mine,
        };
        let at = live.queued.iter().position(goes)?;
        // One only as it goes: until then each is a row of its own, to send or remove.
        if live.queued[at].from_agent() {
            live.queued = queue::together(std::mem::take(&mut live.queued));
        }
        Some(live.queued.remove(at))
    }

    /// What agents sent, to go now that the turn was stopped for it. `None` if the user stopped the
    /// turn after all, or is being asked something.
    pub(super) fn next_queued_from_agents(&mut self, id: &str) -> Option<Queued> {
        self.look_again(id);
        let live = self.live.get_mut(id)?;
        (!live.stopped && live.permissions.is_empty())
            .then(|| queue::take_from_agents(&mut live.queued, true))
            .flatten()
    }

    /// `text` is Trek's own word to go on, after a restart or a limit, not one of the user's.
    pub(super) fn goes_on_with(&self, text: &str) -> bool {
        text == trek_core::limit::CONTINUE || text == self.resume_message()
    }

    /// What agents sent that a message starting a turn in `id` takes along: what a stop, a failure
    /// or a quit had left waiting. Not for Trek's word that a sub-agent or a thread is done (the
    /// user's Stop would be undone by it), nor Muse's, nor a command, which goes alone.
    pub(super) fn takes_along(&mut self, id: &str, message: &Queued) -> Option<Queued> {
        let text = message.text.as_str();
        if message.from_agent()
            || orch::is_wake(text)
            || text.starts_with('/')
            || trek_core::bots::muse_control::said_by_muse(text).is_some()
        {
            return None;
        }
        self.look_again(id);
        queue::take_from_agents(&mut self.live.get_mut(id)?.queued, false)
    }

    /// Give messages that were to go back: the user's to the composer, agents' as rows (they were
    /// first in line).
    pub(super) fn hand_back(&mut self, id: &str, queued: Vec<Queued>, cx: &mut Context<Self>) {
        let (theirs, mine): (Vec<_>, Vec<_>) = queued.into_iter().partition(Queued::from_agent);
        if !theirs.is_empty() {
            let live = self.live.entry(id.to_string()).or_default();
            live.queued.splice(0..0, theirs);
            live.left_behind |= live.turn_started.is_none();
            self.keep_agents_queue();
            self.queue_changed(id, cx);
        }
        if mine.is_empty() {
            return;
        }
        // Off screen there's no composer to take them: they're kept for the thread's next
        // showing (`hand_back_queued`), and saved with what else is unsent.
        if !self.on_screen(id) {
            let live = self.live.entry(id.to_string()).or_default();
            live.left_over.extend(mine);
            live.revision += 1;
            self.keep_agents_queue();
            return;
        }
        let text = mine
            .iter()
            .map(|q| trek_core::bots::muse_control::to_compose(&q.text))
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        cx.emit(WorkspaceEvent::RestoreQueued {
            thread: id.to_string(),
            text,
            images: mine.into_iter().flat_map(|q| q.images).collect(),
        });
    }

    /// The user's own messages queued in `id`, taken out.
    pub(super) fn take_mine(&mut self, id: &str) -> Vec<Queued> {
        let Some(live) = self.live.get_mut(id) else {
            return vec![];
        };
        let (theirs, mine) = std::mem::take(&mut live.queued)
            .into_iter()
            .partition(Queued::from_agent);
        live.queued = theirs;
        mine
    }
}
