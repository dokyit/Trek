//! The list of steps a thread's agent works through (`trek_core::steps`), as the composer shows it:
//! kept with the thread, so it's there again after a restart, and behind it once the user asks for
//! something else.

use super::{LiveThread, Workspace};
use trek_core::steps::{Change, Steps};
use trek_core::store::Store;

impl LiveThread {
    /// The list Trek kept, for a thread that hasn't one in hand.
    pub(super) fn read_steps(&mut self, store: &Store, id: &str) {
        if self.steps.is_none() {
            self.steps = store.steps(id).unwrap_or_else(|e| {
                tracing::warn!("read the steps of {id}: {e:#}");
                None
            });
        }
    }

    fn keep_steps(&self, store: &Store, id: &str) {
        if let Some(steps) = &self.steps
            && let Err(e) = store.set_steps(id, steps)
        {
            tracing::warn!("keep the steps of {id}: {e:#}");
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
        // A thread at work that wasn't opened this run: what changes is the list it had.
        self.read_steps(store, id);
        let steps = self.steps.get_or_insert_default();
        let changed = steps.apply(agent, change, now);
        // Said once its turn was over: nothing on it is under way.
        if self.turn_started.is_none() {
            steps.rest();
        }
        if changed {
            self.keep_steps(store, id);
        }
    }

    /// The user asks for something else.
    pub(super) fn steps_past(&mut self, store: &Store, id: &str) {
        self.read_steps(store, id);
        if let Some(steps) = self.steps.as_mut().filter(|s| !s.past) {
            steps.past = true;
            self.keep_steps(store, id);
        }
    }

    /// The conversation goes back to before some of it: how far the list had come then, nobody
    /// knows.
    pub(super) fn steps_gone(&mut self, store: &Store, id: &str) {
        self.read_steps(store, id);
        if self.steps.is_some() {
            self.steps = Some(Steps::default());
            self.keep_steps(store, id);
        }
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
