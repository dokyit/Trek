//! The list of steps a thread's agent works through (`trek_core::steps`), as the composer shows it:
//! kept with the thread, so it's there again after a restart, and behind it once the user asks for
//! something else.

use super::{LiveThread, Workspace};
use trek_core::steps::{Change, Steps};
use trek_core::store::Store;

/// Something that happened to a thread's list. Whether it changed it.
pub(super) type Happened = Box<dyn FnOnce(&mut Steps) -> bool>;

impl LiveThread {
    /// The list Trek kept, for a thread that hasn't one in hand. False where it can't be read now.
    pub(super) fn read_steps(&mut self, store: &Store, id: &str) -> bool {
        if self.steps.is_none() {
            match store.steps(id) {
                Ok(steps) => self.steps = steps,
                Err(e) => {
                    tracing::warn!("read the steps of {id}: {e:#}");
                    return false;
                }
            }
        }
        true
    }

    /// Take in what happened to the list, and keep it. What the store can't read or write now waits
    /// for the next change or the transcript's next save, so the list it has is never written over
    /// unread.
    pub(super) fn save_steps(&mut self, store: &Store, id: &str) {
        if self.steps_happened.is_empty() && !self.steps_unsaved || !self.read_steps(store, id) {
            return;
        }
        let steps = self.steps.get_or_insert_default();
        for happened in self.steps_happened.drain(..) {
            self.steps_unsaved |= happened(steps);
        }
        // Said once its turn was over: nothing on it is under way.
        if self.turn_started.is_none() {
            steps.rest();
        }
        if self.steps_unsaved {
            match store.set_steps(id, steps) {
                Ok(()) => self.steps_unsaved = false,
                Err(e) => tracing::warn!("keep the steps of {id}: {e:#}"),
            }
        }
    }

    /// `agent` said `change` of its list at `now`.
    pub(super) fn steps_changed(
        &mut self,
        store: &Store,
        id: &str,
        agent: &str,
        change: Change,
        now: i64,
    ) {
        let agent = agent.to_string();
        (self.steps_happened).push(Box::new(move |steps| steps.apply(&agent, change, now)));
        self.save_steps(store, id);
    }

    /// The user asks for something else.
    pub(super) fn steps_past(&mut self, store: &Store, id: &str) {
        self.steps_happened.push(Box::new(|steps| {
            !steps.steps.is_empty() && !std::mem::replace(&mut steps.past, true)
        }));
        self.save_steps(store, id);
    }

    /// The conversation goes back to before some of it: how far the list had come then, nobody
    /// knows.
    pub(super) fn steps_gone(&mut self, store: &Store, id: &str) {
        self.steps_happened
            .push(Box::new(|steps| std::mem::take(steps) != Steps::default()));
        self.save_steps(store, id);
    }
}

impl Workspace {
    /// The list `id`'s agent works through, where there's one to show, and whether it's at it now.
    pub fn steps(&self, id: &str) -> Option<(&Steps, bool)> {
        let live = self.live.get(id)?;
        let steps = live.steps.as_ref()?;
        let agent = self.thread(id)?.agent.key();
        (steps.shows(&agent)).then_some((steps, live.turn_started.is_some()))
    }
}
