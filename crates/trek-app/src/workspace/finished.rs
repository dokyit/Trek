//! "Archive finished": every thread of a project that's done and read goes to Archived at once,
//! with one Undo that brings them all back. It leaves whatever still has something in it: a thread
//! at work, one waiting on the user, one with a message not sent, and the rest [`Workspace::
//! finished_threads`] names. What only its open pull request keeps is counted in the toast.
//! Archiving itself is `archive_quietly`'s, as for one thread (which an open pull request doesn't
//! hold back).

use super::attention::Why;
use super::{UndoAction, Workspace, WorkspaceEvent};
use gpui_kit::Context;
use std::collections::{HashMap, HashSet};
use trek_core::RunState;
use trek_core::store::{Section, Thread, now_ms};
use trek_i18n::t;

/// A project's threads that are done, as [`Workspace::finished_threads`] has them.
#[derive(Default)]
struct Done {
    /// To archive.
    take: Vec<String>,
    /// How many stay for one reason alone: their pull request, or a sub-agent's, is open.
    open_pr: usize,
}

impl Workspace {
    /// The threads "Archive finished" would take, by project (the empty id: those in none). Done
    /// and read, in the project's own list, with nothing going on in them or in a sub-agent of
    /// theirs. Left where they are:
    /// - what works, waits (on the user, a sub-agent, a limit's reset, the connection) or failed;
    /// - what holds a message not sent, or one queued;
    /// - what has a pull request still open (its checks, or a review, may call for it yet);
    /// - what the user hasn't read, or has on screen;
    /// - what they put somewhere: pinned, snoozed, "never settle", gone to another computer;
    /// - Study's sessions, and threads that live on another computer (there's no undo from here).
    ///
    /// Never by a guess: a thread it isn't sure of stays.
    pub fn finished_threads(&self) -> HashMap<String, Vec<String>> {
        (self.done_threads().into_iter())
            .filter(|(_, done)| !done.take.is_empty())
            .map(|(project, done)| (project, done.take))
            .collect()
    }

    fn done_threads(&self) -> HashMap<String, Done> {
        let now = now_ms();
        let study = trek_core::study::root();
        // Failing checks are an open pull request's: that's what keeps it.
        let calls: HashSet<String> = (self.needing_you().into_iter())
            .filter(|(_, why)| !matches!(why, Why::Checks(_)))
            .map(|(t, _)| t.id.clone())
            .chain(self.waiting_threads())
            .chain(self.waiting_on_sub_agents())
            .collect();
        // A sub-agent goes with its thread, so one with something in it keeps every thread above.
        let above: HashMap<&str, &str> = (self.threads.iter())
            .filter_map(|t| Some((t.id.as_str(), t.parent_id.as_deref()?)))
            .collect();
        let hold = |held: &mut HashSet<String>, id: &str| {
            let mut at = id;
            while let Some(up) = above.get(at).copied() {
                if !held.insert(up.to_string()) {
                    break;
                }
                at = up;
            }
        };
        let (mut held, mut pr_below) = (HashSet::new(), HashSet::new());
        for t in self.threads.iter().filter(|t| t.parent_id.is_some()) {
            if !self.at_rest(t) || self.on_screen(&t.id) {
                hold(&mut held, &t.id);
            }
            if self.pr_checks.open_pr(&t.id).is_some() {
                hold(&mut pr_below, &t.id);
            }
        }
        let mut out: HashMap<String, Done> = HashMap::new();
        for t in &self.threads {
            let finished = t.section(now) == Some(Section::Inbox)
                && !t.is_unseen()
                && !t.never_settle
                && !calls.contains(&t.id)
                && !held.contains(&t.id)
                && !self.on_screen(&t.id)
                && !crate::sidebar::look::is_study(t, &study)
                && self.at_rest(t);
            if !finished {
                continue;
            }
            let done = out
                .entry(t.project_id.clone().unwrap_or_default())
                .or_default();
            if self.pr_checks.open_pr(&t.id).is_some() || pr_below.contains(&t.id) {
                done.open_pr += 1;
            } else {
                done.take.push(t.id.clone());
            }
        }
        out
    }

    /// Nothing is going on in `t`, and nothing in it waits to go on: messages waiting for their
    /// turn, or handed back unsent while it was off screen, among them.
    fn at_rest(&self, t: &Thread) -> bool {
        let q = self.quiet(&t.id);
        let going = q.turn || q.background || q.sub_agents || q.asking || q.delegated || q.held;
        // A sub-agent's failure is its parent's to deal with; a thread's own is in `needing_you`.
        matches!(t.run_state, RunState::Idle | RunState::Failed)
            && !going
            && self.queued(&t.id) == 0
            && (self.live.get(&t.id)).is_none_or(|l| l.left_over.is_empty())
            && t.paused.is_none()
            && !self.holds_unsent(&t.id)
            && !self.interrupted.contains_key(&t.id)
            && !self.carry_closed(&t.id)
    }

    /// Archive `project`'s finished threads, as they are now: one that started again since its
    /// menu opened stays. Their worktrees stay on disk, so Undo gives back all there was. The toast
    /// also says how many stayed for their open pull request.
    pub fn archive_finished(&mut self, project: &str, cx: &mut Context<Self>) {
        let Done { take: ids, open_pr } = self.done_threads().remove(project).unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            self.archive_quietly(id, cx);
        }
        let archived = t!("threads-archived", count = ids.len());
        cx.emit(WorkspaceEvent::Toast {
            message: match open_pr {
                0 => archived,
                kept => t!(
                    "threads-archived-some-kept",
                    archived = archived,
                    kept = kept
                ),
            },
            undo: Some(UndoAction::UnarchiveAll(ids)),
        });
        cx.notify();
    }
}
