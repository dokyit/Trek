//! Turns that failed for a reason that passes are taken up again by Trek itself
//! (`trek_core::recover`), so a turn only counts as failed once that gives up:
//!
//! - The network: the thread pauses as at a usage limit, but offline (`Pause::offline`). Trek
//!   looks at the connection with back-off and, once it's back, sends "Continue where you left
//!   off." (or what the user queued meanwhile). Five resends that fail again, or half an hour,
//!   and it gives up: the turn fails as it would have.
//! - The agent's process crashed (or never answered as it started): restarted once, its session
//!   resumed, and told to continue.
//! - The answer ran into the output limit: told to continue, once.
//!
//! Not for a side chat, a thread on another machine, or a Google agent on a personal plan (only
//! the user may drive one).

use super::{Workspace, WorkspaceEvent};
use gpui_kit::{Context, Task};
use std::rc::Rc;
use trek_core::limit::{CONTINUE, Pause, Queued};
use trek_core::recover::{self, Failure};
use trek_core::store::Item;
use trek_core::{AgentId, RunState};

/// Says whether an agent's provider can be reached now. Trek's own look (`recover::online`)
/// when unset; tests answer for themselves.
pub type OnlineProbe = Rc<dyn Fn(&AgentId) -> async_channel::Receiver<bool>>;

/// Recovery under way for a thread's turn: kept until a turn ends without failing.
#[derive(Debug, Clone, Default)]
pub struct Recovery {
    /// When the network first failed the turn (unix ms).
    since: Option<i64>,
    /// Resends after the network failed that failed again.
    tries: u32,
    /// The user's message the last resend sent, to go again if it fails too.
    sent: Option<Queued>,
    /// The agent was restarted after it crashed.
    restarted: bool,
    /// The agent was told to go on past its output limit.
    continued: bool,
}

/// What Trek does about a failed turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Wait for the connection, then resend: first looked at `next`.
    Offline {
        error: String,
        since: i64,
        tries: u32,
        next: i64,
    },
    /// The agent crashed: start it again on its session, and continue.
    Restart { error: String },
    /// The answer hit the output limit: continue.
    Continue { error: String },
}

impl Plan {
    /// What goes to the agent at once: "continue", for a restart or past the output limit.
    pub fn resend(&self) -> Option<String> {
        match self {
            Plan::Offline { .. } => None,
            Plan::Restart { .. } | Plan::Continue { .. } => Some(CONTINUE.to_string()),
        }
    }
}

/// The last error the transcript's latest turn shows, or its last notice ("Interrupted"):
/// what the turn ended on.
pub(super) fn turn_end_reason(items: &[Item]) -> Option<String> {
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
            && !self.held_from_schedules(id);
        let now = self.now();
        let agent = self
            .thread(id)
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        let live = self.live.get_mut(id)?;
        let error = turn_end_reason(&live.items)?;
        let class = recover::classify(&error);
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        let plan = match class {
            _ if !eligible => None,
            Failure::Network => {
                let tries = if rec.since.is_some() {
                    rec.tries + 1
                } else {
                    0
                };
                let since = *rec.since.get_or_insert(now);
                rec.tries = tries;
                recover::next_try(since, now, tries).map(|next| Plan::Offline {
                    error: error.clone(),
                    since,
                    tries,
                    next,
                })
            }
            Failure::Crash if exited && !rec.restarted => {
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
        let tries = rec.tries;
        let text = match &plan {
            Some(Plan::Offline { .. }) => Some(recover::offline_note(&error)),
            Some(Plan::Restart { .. }) => Some(format!(
                "{} · Trek restarted {agent} to carry on.",
                error.trim().trim_end_matches('.')
            )),
            Some(Plan::Continue { .. }) => Some(format!(
                "{} · Trek asked it to carry on.",
                error.trim().trim_end_matches('.')
            )),
            None => None,
        };
        let fixed = match (&plan, class) {
            (None, Failure::Network) if eligible => recover::gave_up(&error, tries),
            (None, _) => recover::plain(&error),
            _ => error.clone(),
        };
        if plan.is_none() {
            live.recovery = None;
        }
        // A resend that failed again says nothing new: its bar counts the tries.
        if let Some(Plan::Offline { tries: 1.., .. }) = &plan
            && let Some(pos) = live
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Error { text } if *text == error))
        {
            let mut ix = 0;
            live.items.retain(|_| {
                ix += 1;
                ix - 1 != pos
            });
            live.revision += 1;
            return plan;
        }
        let replacement = match text {
            Some(note) => Some(Item::Notice { text: note }),
            None if fixed != error => Some(Item::Error { text: fixed }),
            None => None,
        };
        if let Some(new) = replacement
            && let Some(i) = live
                .items
                .rfind_mut(|i| matches!(i, Item::Error { text } if *text == error))
        {
            *i = new;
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
    /// was queued behind the turn waits with it, after the user's message a resend had sent.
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
        let (sent, queued) = match self.live.get_mut(id) {
            Some(l) => {
                l.resuming = None;
                (
                    l.recovery.as_mut().and_then(|r| r.sent.take()),
                    std::mem::take(&mut l.queued),
                )
            }
            None => (None, vec![]),
        };
        let mut pause = Pause::offline(error, since, next, tries);
        if let Some(old) = self.pause(id) {
            pause.queued = old.queued.clone();
        }
        pause.queued.extend(sent);
        pause.queued.extend(
            queued
                .into_iter()
                .map(|(text, images)| Queued { text, images }),
        );
        self.mutate_thread(id, cx, |t| {
            t.paused = Some(pause);
            t.run_state = RunState::Idle;
        });
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.schedule_limits(cx);
    }

    /// `id`'s offline pause is due: look at the connection. Back, the turn goes again; still
    /// down, the next look is later, until recovery gives up.
    pub(super) fn retry_when_online(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(agent) = self.thread(id).map(|t| t.agent.clone()) else {
            return;
        };
        if !self.limit_checks.insert(id.to_string()) {
            return;
        }
        let rx = match &self.online_probe {
            Some(probe) => probe(&agent),
            None => {
                let (tx, rx) = async_channel::bounded(1);
                trek_core::runtime().spawn(async move {
                    let _ = tx.send(recover::online(&agent).await).await;
                });
                rx
            }
        };
        let id = id.to_string();
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let up = rx.recv().await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                this.limit_checks.remove(&id);
                // Called off, or carried on by hand, meanwhile.
                let Some(pause) = this.pause(&id).filter(|p| p.offline && p.resume).cloned() else {
                    this.schedule_limits(cx);
                    return;
                };
                let now = this.now();
                if up {
                    this.resend(&id, pause, cx);
                } else {
                    match recover::next_try(pause.since, now, pause.tries) {
                        Some(at) => this.mutate_thread(&id, cx, |t| {
                            if let Some(p) = t.paused.as_mut() {
                                p.resets_at = Some(at);
                            }
                        }),
                        None => this.give_up_offline(&id, cx),
                    }
                }
                this.schedule_limits(cx);
            });
        });
        self.keep(task);
    }

    /// "Try now" on an offline pause: the turn goes again at once, connection or not.
    pub fn retry_offline_now(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pause) = self.pause(id).filter(|p| p.offline).cloned() {
            self.resend(id, pause, cx);
            self.schedule_limits(cx);
        }
    }

    /// The connection is back: send what waited for it (or "continue"), keeping count of the
    /// tries, so one that fails again pauses again with the same deadline.
    fn resend(&mut self, id: &str, pause: Pause, cx: &mut Context<Self>) {
        self.mutate_thread(id, cx, |t| t.paused = None);
        self.ensure_loaded(id, cx);
        let mut messages = pause.messages().into_iter();
        let Some(first) = messages.next() else { return };
        let running = self.turn_running(id);
        let live = self.live.entry(id.to_string()).or_default();
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        rec.since = Some(pause.since);
        rec.tries = pause.tries;
        rec.sent = (!pause.queued.is_empty()).then(|| first.clone());
        if running {
            live.queued.insert(0, (first.text, first.images));
        } else {
            self.send_to(id, first.text, first.images, cx);
        }
        let live = self.live.entry(id.to_string()).or_default();
        live.queued.extend(messages.map(|q| (q.text, q.images)));
        live.revision += 1;
        cx.notify();
    }

    /// Recovery gave up on `id`: half an hour without the connection. The turn failed after
    /// all: it says so, its stop is recorded as failed, and the user hears it as any failure.
    fn give_up_offline(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pause) = self.pause(id).cloned() else {
            return;
        };
        let text = recover::gave_up(&pause.message, pause.tries);
        self.mutate_thread(id, cx, |t| {
            t.paused = None;
            t.run_state = RunState::Failed;
        });
        if let Some(l) = self.live.get_mut(id) {
            l.recovery = None;
            l.items.push(Item::Error { text: text.clone() });
            l.revision += 1;
        }
        if let Err(e) = self.store.fail_last_stop(id, &text) {
            tracing::warn!("record failed turn of {id}: {e:#}");
        }
        crate::privacy::count_action("turn-failed");
        self.hand_back_offline(id, pause.queued, cx);
        self.persist_items(id, cx);
        // A sub-agent's parent hears it failed; the user hears of their own threads.
        self.task_turn_ended(id, false, cx);
        if let Some(t) = self.thread(id).filter(|t| t.parent_id.is_none()).cloned() {
            cx.emit(WorkspaceEvent::Attention {
                message: format!("Failed: {}", t.title),
                thread: id.to_string(),
                button: None,
            });
        }
        cx.notify();
    }

    fn hand_back_offline(&mut self, id: &str, queued: Vec<Queued>, cx: &mut Context<Self>) {
        if queued.is_empty() {
            return;
        }
        let text = queued
            .iter()
            .map(|q| q.text.as_str())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let images = queued.into_iter().flat_map(|q| q.images).collect();
        cx.emit(WorkspaceEvent::RestoreQueued {
            thread: id.to_string(),
            text,
            images,
        });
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
        assert_eq!(
            Plan::Continue { error: "x".into() }.resend().as_deref(),
            Some(CONTINUE)
        );
    }
}
