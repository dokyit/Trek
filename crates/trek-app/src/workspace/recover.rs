//! Turns that failed for a reason that passes are taken up again by Trek itself
//! (`trek_core::recover`), so a turn only counts as failed once that gives up:
//!
//! - The network: the thread pauses as at a usage limit, but offline (`Pause::offline`). Trek
//!   tries again after growing waits (15 s up to 5 min): a look at the connection and, if it's
//!   there, the agent is sent on its way. Between tries it looks every 15 s, and goes at once
//!   when it finds the connection back after finding it gone. A network wait that began with
//!   the connection already there goes at the first of those looks too, but once only until a
//!   look finds it gone again: after that it keeps its growing waits. Two hours of waits
//!   without getting through, and it gives up: the turn fails as it would have. A server that
//!   answers it can't (a 5xx, overloaded) is tried for about half an hour. A step finished
//!   ends the outage, so the next one starts afresh.
//! - What a retry sends: the messages the agent showed no sign of having, else "continue" (or
//!   what the user queued meanwhile, as their message). A retry adds no row to the transcript;
//!   one note says what Trek is doing, and is updated in place.
//! - Claude Code goes on by itself to the messages that waited behind the turn that failed.
//!   They're kept, and saved with the pause, until it says of each that it has it for good
//!   (`AgentEvent::Kept`): those don't go again, and the rest do.
//! - The agent's process crashed (or never answered as it started): restarted once, its session
//!   resumed, and told to continue.
//! - The answer ran into the output limit: told to continue, once.
//!
//! Not for a side chat, a thread on another machine, a Google agent on a personal plan (only
//! the user may drive one), or a turn of Muse's that failed as Muse was turned off.

use super::{Workspace, WorkspaceEvent, follow_ups};
use gpui_kit::{Context, Task};
use std::rc::Rc;
use std::time::Duration;
use trek_core::limit::{CONTINUE, Pause, Queued, Unheard};
use trek_core::recover::{self, Failure};
use trek_core::settings::FollowUp;
use trek_core::store::Item;
use trek_core::{AgentId, RunState};
use trek_i18n::{Said, said};

/// Says whether an agent's provider can be reached now. Trek's own look (`recover::online`)
/// when unset; tests answer for themselves.
pub type OnlineProbe = Rc<dyn Fn(&AgentId) -> async_channel::Receiver<bool>>;

/// How often Trek looks for the connection coming back while a thread waits for it, between its
/// tries.
const NETWORK_WATCH: Duration = Duration::from_secs(15);

/// Which wait for the connection a thread is in (`Workspace::wait_key`): when its outage
/// began, the tries so far and when the next is due.
type Wait = (i64, u32, Option<i64>);

/// One look of the watcher's: whose provider it asks, its answer to come, and the threads that
/// were waiting as it went out, each with the wait it was in.
type Look = (AgentId, async_channel::Receiver<bool>, Vec<(String, Wait)>);

/// What a retry sends, with no row in the transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quiet {
    /// "Continue where you left off."
    CarryOn,
    /// What the agent may never have had, again, exactly as it went.
    Again,
}

/// Recovery under way for a thread's turn: kept until a turn ends without failing.
#[derive(Debug, Clone, Default)]
pub struct Recovery {
    /// When the network first failed the turn (unix ms): an outage is on.
    since: Option<i64>,
    /// Tries in this outage that failed.
    tries: u32,
    /// Of those, answers from a server that it can't.
    served: u32,
    /// The agent was restarted after it crashed.
    restarted: bool,
    /// The agent was told to go on past its output limit.
    continued: bool,
    /// A wait was cut short on a look that found the connection there all along. Not again
    /// until a look finds it gone: what fails with the Mac online would be tried every look.
    went_early: bool,
}

impl Recovery {
    /// The agent finished a step, so it's getting through: the outage is over, and a later one
    /// starts with short waits and the full two hours.
    pub(super) fn reached(&mut self) {
        self.since = None;
        self.tries = 0;
        self.served = 0;
        self.went_early = false;
    }
}

/// What Trek does about a failed turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Wait for the connection, then resend: first looked at `next`.
    Offline {
        error: Said,
        since: i64,
        tries: u32,
        next: i64,
    },
    /// The agent crashed: start it again on its session, and continue.
    Restart { error: Said },
    /// The answer hit the output limit: continue.
    Continue { error: Said },
}

impl Plan {
    /// The agent is sent on its way at once: after a restart, or past the output limit.
    pub fn carries_on(&self) -> bool {
        matches!(self, Plan::Restart { .. } | Plan::Continue { .. })
    }

    /// Its process lives on, with what waited behind the turn, and goes on to that by itself.
    fn goes_on(&self) -> bool {
        matches!(self, Plan::Continue { .. })
    }

    /// What waited with the agent is sent again with what Trek does.
    pub(super) fn sends_again(&self) -> bool {
        !self.goes_on()
    }
}

/// Where the note of an outage sits under the user's last message.
fn waiting_row(items: &[Item]) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, i)| !matches!(i, Item::User { aside: false, .. }))
        .find(|(_, i)| matches!(i, Item::Notice { text } if recover::is_offline_note(text)))
        .map(|(ix, _)| ix)
}

/// The last error the transcript's latest turn shows, or its last notice ("Interrupted"):
/// what the turn ended on.
pub(super) fn turn_end_reason(items: &[Item]) -> Option<Said> {
    let mut notice = None;
    for i in items.iter().rev() {
        match i {
            Item::User { aside: false, .. } => break,
            Item::Error { text } => return Some(text.clone()),
            Item::Notice { text } if notice.is_none() => notice = Some(text.clone()),
            _ => {}
        }
    }
    notice
}

impl Workspace {
    /// `id`'s turn just failed (`exited`: its session ended with it). What Trek will do about
    /// it, if anything; the transcript's error says so. With nothing to do (not a passing
    /// failure, or recovery gave up), the error is made plain where it hides the fix, and the
    /// turn fails.
    pub(super) fn recovery_plan(&mut self, id: &str, exited: bool) -> Option<Plan> {
        let eligible = !crate::machines::is_remote(id)
            && self.thread(id).is_some_and(|t| t.side_of.is_none())
            && !self.held_from_schedules(id)
            && (self.live.get(id)).is_none_or(|l| l.muse_stopped.is_none());
        let now = self.now();
        let agent = self
            .thread(id)
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        // Of what it was sent, what would go again.
        let unheard = (self.live.get(id)).map(|l| [&l.left[..], &l.waits_there[..]].concat());
        let nothing_else = self.only_held(id, &unheard.unwrap_or_default());
        let live = self.live.get_mut(id)?;
        let error = turn_end_reason(&live.items)?;
        let class = recover::classify(&error);
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        let outage = eligible && matches!(class, Failure::Network | Failure::Server);
        let plan = match class {
            _ if !eligible => None,
            Failure::Network | Failure::Server => {
                let tries = if rec.since.is_some() {
                    rec.tries + 1
                } else {
                    0
                };
                let since = *rec.since.get_or_insert(now);
                rec.tries = tries;
                rec.served += u32::from(class == Failure::Server);
                (rec.served <= recover::SERVER_TRIES)
                    .then(|| recover::next_try(now, tries))
                    .flatten()
                    .map(|next| Plan::Offline {
                        error: error.clone(),
                        since,
                        tries,
                        next,
                    })
            }
            Failure::Crash if exited && !rec.restarted && !nothing_else => {
                rec.restarted = true;
                Some(Plan::Restart {
                    error: error.clone(),
                })
            }
            Failure::OutputLimit if !rec.continued => {
                rec.continued = true;
                Some(Plan::Continue {
                    error: error.clone(),
                })
            }
            _ => None,
        };
        // Said in place of the error: what Trek is doing about it. Given up, or nothing to do,
        // the error stays, said so the user knows what to fix.
        let note = match &plan {
            Some(Plan::Offline { .. }) => Some(recover::offline_note(error.clone())),
            Some(Plan::Restart { .. }) => Some(recover::restarted_note(error.clone(), &agent)),
            Some(Plan::Continue { .. }) => Some(recover::continued_note(error.clone())),
            None => None,
        };
        let replacement = match note {
            Some(note) => Some(Item::Notice { text: note }),
            None => {
                let fixed = match outage {
                    true => recover::gave_up(error.clone()),
                    false => recover::plain(error.clone()),
                };
                (fixed != error).then(|| Item::Error {
                    text: super::permission_requests::error_text(fixed),
                })
            }
        };
        if plan.is_none() {
            live.recovery = None;
            if outage {
                live.given_up = Unheard::joined(std::mem::take(&mut live.left));
            }
        }
        // One row for an outage: a try that failed again updates it and adds none, and giving
        // up takes its place.
        let last = |live: &super::LiveThread| {
            live.items
                .iter()
                .rposition(|i| matches!(i, Item::Error { text } if *text == error))
        };
        let row = (outage && !matches!(plan, Some(Plan::Offline { tries: 0, .. })))
            .then(|| waiting_row(&live.items))
            .flatten();
        match (row, replacement) {
            (Some(row), Some(new)) => {
                let gone = match plan {
                    // Still waiting: the row says the latest, and the error goes.
                    Some(_) => {
                        if let Some(item) = live.items.get_mut(row) {
                            *item = new;
                        }
                        last(live)
                    }
                    // Given up: the row goes, and the error says so.
                    None => {
                        if let Some(item) = last(live).and_then(|ix| live.items.get_mut(ix)) {
                            *item = new;
                        }
                        Some(row)
                    }
                };
                if let Some(gone) = gone {
                    let mut ix = 0;
                    live.items.retain(|_| {
                        ix += 1;
                        ix - 1 != gone
                    });
                }
            }
            (_, Some(new)) => {
                if let Some(item) = last(live).and_then(|ix| live.items.get_mut(ix)) {
                    *item = new;
                }
            }
            (_, None) => {}
        }
        live.revision += 1;
        plan
    }

    /// A turn of `id`'s ended without failing (or the user stopped it): what recovery there
    /// was is over.
    pub(super) fn recovery_over(&mut self, id: &str) {
        if let Some(l) = self.live.get_mut(id) {
            l.recovery = None;
        }
    }

    /// The network failed `id`'s turn: the thread pauses until the connection is back. What
    /// was queued behind the turn waits with it, and so does what the agent showed no sign of
    /// having. Once it's working on a message, "continue" goes on from there.
    pub(super) fn pause_offline(&mut self, id: &str, plan: Plan, cx: &mut Context<Self>) {
        let Plan::Offline {
            error,
            since,
            tries,
            next,
        } = plan
        else {
            return;
        };
        let mut pause = Pause::offline(error.into(), since, next, tries);
        // The agent went on by itself while the thread was paused, and that turn failed too.
        let mut unsent = vec![];
        if let Some(mut old) = self.pause(id).cloned() {
            unsent = old.take_unsent();
            pause.queued = old.queued;
        }
        self.look_again(id);
        if let Some(l) = self.live.get_mut(id) {
            l.resuming = None;
            pause.served = l.recovery.as_ref().map_or(0, |r| r.served);
            unsent.append(&mut l.left);
            unsent.append(&mut l.waits_there);
            pause.queued.extend(follow_ups::take_to_wait(l));
        }
        pause.send_again(unsent);
        // A look from an earlier wait says nothing about this one.
        self.network_down.remove(id);
        self.mutate_thread(id, cx, |t| {
            t.paused = Some(pause);
            t.run_state = RunState::Idle;
        });
        self.keep_agents_queue();
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.schedule_limits(cx);
    }

    /// `id`'s agent is told at once to go on, as `plan` has it: what goes with that, of what the
    /// turn was sent (`left`) and what waited. If the thread was paused, the agent went on by
    /// itself: that pause is over, and what the user queued follows.
    pub(super) fn goes_again(
        &mut self,
        id: &str,
        plan: &Plan,
        left: Vec<Unheard>,
        cx: &mut Context<Self>,
    ) -> Option<Unheard> {
        let mut before = vec![];
        if let Some(mut pause) = self.pause(id).filter(|p| p.offline).cloned() {
            before = pause.take_unsent();
            self.mutate_thread(id, cx, |t| t.paused = None);
            if let Some(l) = self.live.get_mut(id) {
                l.queued.splice(0..0, pause.queued);
            }
            self.keep_agents_queue();
        }
        let live = self.live.get_mut(id)?;
        if plan.goes_on() {
            live.waits_there.splice(0..0, before);
            return self.to_send_again(id, left);
        }
        let waited = std::mem::take(&mut live.waits_there);
        self.to_send_again(id, [before, left, waited].concat())
    }

    /// `unsent` as one message to send again to `id`. A command among them goes by itself: after
    /// the rest, it's queued. Trek's own "continue" goes only if there's nothing else.
    fn to_send_again(&mut self, id: &str, unsent: Vec<Unheard>) -> Option<Unheard> {
        let unsent = self.leave_held(id, unsent);
        let trek = |u: &Unheard| u.said.iter().all(|q| self.goes_on_with(&q.text));
        let (mut trek, others): (Vec<_>, Vec<_>) = unsent.into_iter().partition(trek);
        let (mut commands, others): (Vec<_>, Vec<_>) =
            others.into_iter().partition(Unheard::is_command);
        let again = Unheard::joined(others)
            .or_else(|| (!commands.is_empty()).then(|| commands.remove(0)))
            .or_else(|| trek.pop());
        self.queue_commands(id, commands);
        again
    }

    /// `unsent` goes along with the next message to `id`, with what does already. Not Trek's own
    /// word to go on: the message says more. Nor a command, which goes by itself: that's queued.
    pub(super) fn carry_along(&mut self, id: &str, mut unsent: Vec<Unheard>) {
        let live = self.live.entry(id.to_string()).or_default();
        let before = live.carry.take();
        live.carry_left &= before.is_some();
        unsent.splice(0..0, before);
        let trek = |u: &Unheard| u.said.iter().all(|q| self.goes_on_with(&q.text));
        unsent.retain(|u| !trek(u));
        let (commands, others) = unsent.into_iter().partition(Unheard::is_command);
        self.queue_commands(id, commands);
        let carry = Unheard::joined(others).filter(|u| self.is_lost(u));
        if let Some(l) = self.live.get_mut(id) {
            l.carry = carry;
        }
    }

    fn queue_commands(&mut self, id: &str, commands: Vec<Unheard>) {
        if let Some(l) = self.live.get_mut(id).filter(|_| !commands.is_empty()) {
            let said = commands.into_iter().flat_map(|u| u.said);
            l.queued.splice(0..0, said);
        }
    }

    /// What `id`'s agent may not have, but for Trek's own word to it.
    pub(super) fn may_be_lost(&self, id: &str) -> Vec<Unheard> {
        let (Some(live), Some(thread)) = (self.live.get(id), self.thread(id)) else {
            return vec![];
        };
        let says = trek_agents::says_what_waits(&thread.agent);
        (live.may_be_lost(says).filter(|u| self.is_lost(u)).cloned()).collect()
    }

    /// Kept at once when it changes, as Trek may close or crash before the agent has it.
    pub(super) fn keep_waiting(&mut self, id: &str) {
        if crate::machines::is_remote(id) {
            return;
        }
        let waits = self.may_be_lost(id);
        let Some(live) = self.live.get_mut(id).filter(|l| l.waits_saved != waits) else {
            return;
        };
        live.waits_saved = waits;
        self.save_unsent();
    }

    /// The user took back `rows` of `id`'s transcript, the turns that failed among them: they go
    /// on from there themselves. What they took back is never sent again, and what else waited to
    /// be is theirs too.
    pub(super) fn messages_taken_back(
        &mut self,
        id: &str,
        rows: &[String],
        cx: &mut Context<Self>,
    ) {
        if let Some(l) = self.live.get_mut(id) {
            l.forget_sent();
            let carry = l.carry.take().into_iter().collect();
            l.carry = Unheard::joined(Unheard::without(carry, rows));
        }
        self.keep_waiting(id);
        if self.pause(id).is_some_and(|p| p.offline) {
            self.update_pause(id, cx, |p| {
                let left = Unheard::without(p.take_unsent(), rows);
                p.send_again(left);
            });
            self.end_pause(id, false, cx);
        }
    }

    /// Whether `agent`'s provider can be reached, as the answer comes in.
    fn look_online(&self, agent: &AgentId) -> async_channel::Receiver<bool> {
        match &self.online_probe {
            Some(probe) => probe(agent),
            None => {
                let (tx, rx) = async_channel::bounded(1);
                let agent = agent.clone();
                trek_core::runtime().spawn(async move {
                    let _ = tx.send(recover::online(&agent).await).await;
                });
                rx
            }
        }
    }

    /// `id`'s offline pause is due: look at the connection. Back, the turn goes again; still
    /// down, that was a try, and the next is later, until recovery gives up.
    pub(super) fn retry_when_online(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(agent) = self.thread(id).map(|t| t.agent.clone()) else {
            return;
        };
        if !self.limit_checks.insert(id.to_string()) {
            return;
        }
        let rx = self.look_online(&agent);
        let asked = self.wait_key(id);
        let id = id.to_string();
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let up = rx.recv().await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                this.limit_checks.remove(&id);
                if this.staff_holds_back(&id, cx) {
                    this.schedule_limits(cx);
                    return;
                }
                // Called off, or carried on by hand, meanwhile: what this look found says
                // nothing about a wait that came after the one it was for.
                let same = this.wait_key(&id) == asked;
                let Some(pause) = this
                    .pause(&id)
                    .filter(|p| same && p.offline && p.resume)
                    .cloned()
                else {
                    this.schedule_limits(cx);
                    return;
                };
                if up {
                    this.resend(&id, pause, cx);
                } else {
                    this.found_down(&id);
                    let tries = pause.tries + 1;
                    match recover::next_try(this.now(), tries) {
                        Some(at) => this.update_pause(&id, cx, |p| {
                            p.tries = tries;
                            p.resets_at = Some(at);
                        }),
                        None => this.give_up_offline(&id, cx),
                    }
                }
                this.schedule_limits(cx);
            });
        });
        self.keep(task);
    }

    /// A look found no connection for `id`: finding it again is news.
    fn found_down(&mut self, id: &str) {
        self.network_down.insert(id.to_string());
        if let Some(r) = self.live.get_mut(id).and_then(|l| l.recovery.as_mut()) {
            r.went_early = false;
        }
    }

    /// Which wait for the connection `id` is in, to tell it from a later one.
    fn wait_key(&self, id: &str) -> Option<Wait> {
        self.pause(id)
            .filter(|p| p.offline)
            .map(|p| (p.since, p.tries, p.resets_at))
    }

    /// The threads waiting for the connection, each with its agent.
    fn waiting_offline(&self) -> Vec<(String, AgentId)> {
        self.threads
            .iter()
            .filter(|t| t.paused.as_ref().is_some_and(|p| p.offline && p.resume))
            .map(|t| (t.id.clone(), t.agent.clone()))
            .collect()
    }

    /// While a thread waits for the connection, look for it between its tries, and act on what
    /// each look finds (`network_looked`).
    pub(super) fn watch_network(&mut self, cx: &mut Context<Self>) {
        if self.network_watch.is_some() || self.waiting_offline().is_empty() {
            return;
        }
        self.network_watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(NETWORK_WATCH).await;
                let Ok(looks) = this.update(cx, |this, cx| {
                    // One look for each agent, however many of its threads wait.
                    let mut looks: Vec<Look> = vec![];
                    for (id, agent) in this.waiting_offline() {
                        let Some(wait) = this.wait_key(&id) else {
                            continue;
                        };
                        match looks.iter_mut().find(|(a, _, _)| *a == agent) {
                            Some((_, _, waits)) => waits.push((id, wait)),
                            None => {
                                let rx = this.look_online(&agent);
                                looks.push((agent, rx, vec![(id, wait)]));
                            }
                        }
                    }
                    // Each is acted on as it comes in: a provider slow to answer (5 s for
                    // each host that says nothing) holds up no other's threads.
                    looks
                        .into_iter()
                        .map(|(_, rx, waits)| {
                            cx.spawn(async move |this, cx| {
                                let up = rx.recv().await.unwrap_or(false);
                                let _ =
                                    this.update(cx, |this, cx| this.network_looked(&waits, up, cx));
                            })
                        })
                        .collect::<Vec<Task<()>>>()
                }) else {
                    return;
                };
                for look in looks {
                    look.await;
                }
                let watching = this.update(cx, |this, _| {
                    let watching = !this.waiting_offline().is_empty();
                    if !watching {
                        this.network_watch = None;
                        this.network_down.clear();
                    }
                    watching
                });
                if !watching.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// What a look of the watcher's found, for the waits that were on as it went out: one that
    /// began since waits for the next look. A thread goes at once when the connection is back
    /// after a look found it gone. One whose wait began with it already there goes too, once
    /// (`Recovery::went_early`): not after a server's answer, which the connection says nothing
    /// about, nor in a first wait, which is no longer than the time between looks.
    fn network_looked(&mut self, waits: &[(String, Wait)], up: bool, cx: &mut Context<Self>) {
        for (id, wait) in waits {
            if self.wait_key(id) != Some(*wait) {
                continue;
            }
            if !up {
                self.found_down(id);
                continue;
            }
            // Not while a try is looking at it this moment.
            if self.limit_checks.contains(id) {
                continue;
            }
            let back = self.network_down.contains(id);
            let early = !back
                && self.pause(id).is_some_and(|p| {
                    p.tries > 0 && recover::classify(&p.message) == Failure::Network
                })
                && !(self.live.get(id))
                    .and_then(|l| l.recovery.as_ref())
                    .is_some_and(|r| r.went_early);
            if !(back || early) || self.staff_holds_back(id, cx) {
                continue;
            }
            self.retry_offline_now(id, cx);
            // Gone, not put off for something else going on in the thread.
            if early && self.pause(id).is_none() {
                let live = self.live.entry(id.clone()).or_default();
                live.recovery.get_or_insert_default().went_early = true;
            }
        }
    }

    /// "Try now" on an offline pause: the turn goes again at once, connection or not.
    pub fn retry_offline_now(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pause) = self.pause(id).filter(|p| p.offline).cloned() {
            self.resend(id, pause, cx);
            self.schedule_limits(cx);
        }
    }

    /// The user's Stop on a thread that waits for the connection: Trek doesn't try again. What
    /// was queued goes back to the composer.
    pub(super) fn stop_waiting(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.pause(id).is_some_and(|p| p.offline) {
            return;
        }
        self.ensure_loaded(id, cx);
        self.end_pause(id, false, cx);
        self.network_down.remove(id);
        if let Some(l) = self.live.get_mut(id) {
            l.items.push(Item::Notice {
                text: said!("notice-stopped-waiting"),
            });
            l.revision += 1;
        }
        self.persist_items(id, cx);
        // A sub-agent's parent hears it was stopped.
        self.task_turn_ended(id, true, cx);
    }

    /// Sends the agent on its way again: what it showed no sign of having, or "continue".
    /// Either way the transcript gets no new row.
    pub(super) fn carry_on(&mut self, id: &str, unheard: Option<Unheard>, cx: &mut Context<Self>) {
        match unheard {
            Some(u) => {
                self.quiet_prompt = Some(Quiet::Again);
                self.deliver(id, u.sent.clone(), Some(FollowUp::Steer), false, cx);
                // Still the same messages, however they were put together to send.
                if let Some(l) = self.live.get_mut(id) {
                    l.said_again(u);
                }
                self.keep_waiting(id);
            }
            None => {
                self.quiet_prompt = Some(Quiet::CarryOn);
                let message = Queued::new(CONTINUE, vec![]);
                self.deliver(id, message, Some(FollowUp::Steer), false, cx);
            }
        }
    }

    /// Of messages an agent never got, the ones to give back: not Trek's own word to it.
    pub(super) fn lost(&self, said: Vec<Queued>) -> Vec<Queued> {
        said.into_iter()
            .filter(|q| {
                !self.goes_on_with(&q.text)
                    && !trek_core::orchestrate::is_wake(&q.text)
                    && trek_core::bots::muse_control::said_by_muse(&q.text).is_none()
            })
            .collect()
    }

    /// Something of the user's, or of another agent's, is in `u`.
    fn is_lost(&self, u: &Unheard) -> bool {
        !self.lost(u.said.clone()).is_empty()
    }

    /// The connection is back: send the agent what it may never have had, or what the user
    /// queued meanwhile, or "continue". The count of tries is kept, so one that fails again
    /// pauses again and waits longer.
    fn resend(&mut self, id: &str, mut pause: Pause, cx: &mut Context<Self>) {
        self.ensure_loaded(id, cx);
        // Something else is going on in the thread: the wait goes on, and looks again shortly.
        if self.turn_running(id) || self.holds_messages(id) {
            let at = self.now() + NETWORK_WATCH.as_millis() as i64;
            self.update_pause(id, cx, |p| p.resets_at = Some(at));
            return;
        }
        self.mutate_thread(id, cx, |t| t.paused = None);
        self.network_down.remove(id);
        let live = self.live.entry(id.to_string()).or_default();
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        rec.since = Some(pause.since);
        rec.tries = pause.tries;
        rec.served = pause.served;
        // With what the last run left, if Trek was closed in the outage.
        let mut unsent = pause.take_unsent();
        unsent.extend(live.carry.take());
        let nothing_else = self.only_held(id, &unsent);
        self.keep_held(id, &mut pause);
        if nothing_else && pause.queued.is_empty() {
            self.leave_held(id, unsent);
            self.recovery_over(id);
            self.queue_changed(id, cx);
            self.deliver_wakes(id, cx);
            return;
        }
        // What the user queued says more than a "continue" that never got there.
        let unheard =
            (self.to_send_again(id, unsent)).filter(|u| pause.queued.is_empty() || self.is_lost(u));
        if unheard.is_none() && !pause.queued.is_empty() {
            let mut messages = pause.messages().into_iter();
            if let Some(first) = messages.next() {
                self.deliver(id, first, None, true, cx);
            }
            (self.live.entry(id.to_string()).or_default().queued).extend(messages);
        } else {
            let follow = if pause.queued.is_empty() {
                vec![]
            } else {
                pause.messages()
            };
            self.carry_on(id, unheard, cx);
            (self.live.entry(id.to_string()).or_default().queued).extend(follow);
        }
        self.keep_agents_queue();
        self.queue_changed(id, cx);
    }

    /// Recovery gave up on `id`: two hours of waits without the connection. The turn failed
    /// after all: it says so, its stop is recorded as failed, and the user hears it as any failure.
    fn give_up_offline(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(mut pause) = self.pause(id).cloned() else {
            return;
        };
        let text = super::permission_requests::error_text(recover::gave_up(&pause.message));
        self.mutate_thread(id, cx, |t| {
            t.paused = None;
            t.run_state = RunState::Failed;
        });
        if let Some(l) = self.live.get_mut(id) {
            l.recovery = None;
            if let Some(row) = waiting_row(&l.items) {
                let mut ix = 0;
                l.items.retain(|_| {
                    ix += 1;
                    ix - 1 != row
                });
            }
            l.items.push(Item::Error { text: text.clone() });
            l.revision += 1;
        }
        if let Err(e) = self.store.fail_last_stop(id, &text) {
            tracing::warn!("record failed turn of {id}: {e:#}");
        }
        crate::privacy::count_failed_turn(Some(&pause.message));
        let unsent = pause.take_unsent().into_iter().flat_map(|u| u.said);
        let mut back = self.lost(unsent.collect());
        back.extend(pause.queued);
        self.hand_back(id, back, cx);
        self.persist_items(id, cx);
        // A sub-agent's parent hears it failed; the user hears of their own threads.
        self.task_turn_ended(id, false, cx);
        if let Some(t) = self.thread(id).filter(|t| t.parent_id.is_none()).cloned() {
            cx.emit(WorkspaceEvent::Attention {
                message: said!("alert-failed", title = &t.title),
                thread: id.to_string(),
                button: None,
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_ends_on_its_last_error_or_notice() {
        let user = |text: &str| Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let items = vec![
            user("first"),
            Item::Error { text: "old".into() },
            user("second"),
            Item::Notice {
                text: "Interrupted".into(),
            },
        ];
        assert_eq!(turn_end_reason(&items).as_deref(), Some("Interrupted"));
        let items = vec![
            user("go"),
            Item::Error {
                text: "ECONNRESET".into(),
            },
            Item::Notice {
                text: "later note".into(),
            },
        ];
        assert_eq!(turn_end_reason(&items).as_deref(), Some("ECONNRESET"));
        assert_eq!(turn_end_reason(&[user("clean")]), None);
        assert!(Plan::Continue { error: "x".into() }.carries_on());
    }
}
