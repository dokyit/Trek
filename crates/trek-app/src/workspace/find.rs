//! Finding a thread by its id, and the sub-agents of one, without a look at every thread there is:
//! both are asked many times over for each change on screen.

use std::cell::RefCell;
use std::collections::HashMap;
use trek_core::store::Thread;

/// Where threads stood in the list as last looked for.
#[derive(Default)]
pub(super) struct Places {
    /// By id. Checked against the list before it's taken: threads move as others come and go.
    at: RefCell<HashMap<String, usize>>,
    /// The sub-agents of each thread, and the list they were worked out of.
    children: RefCell<(Option<(u64, usize)>, HashMap<String, Vec<usize>>)>,
    /// How many threads have been looked at for all that.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) looked: std::cell::Cell<usize>,
}

impl Places {
    fn count(&self, _threads: usize) {
        #[cfg(any(test, feature = "test-support"))]
        self.looked.set(self.looked.get() + _threads);
    }

    pub(super) fn thread<'a>(&self, threads: &'a [Thread], id: &str) -> Option<&'a Thread> {
        let at = self.at.borrow().get(id).copied();
        if let Some(t) = at.and_then(|ix| threads.get(ix)).filter(|t| t.id == id) {
            self.count(1);
            return Some(t);
        }
        self.count(threads.len());
        let ix = threads.iter().position(|t| t.id == id);
        let mut at = self.at.borrow_mut();
        match ix {
            Some(ix) => at.insert(id.to_string(), ix),
            None => at.remove(id),
        };
        ix.map(|ix| &threads[ix])
    }

    /// The sub-agents of `parent`, as they stand in `threads`. `moved` counts the changes to
    /// those (`Workspace::threads_gen`): which thread started which never changes without one.
    pub(super) fn children<'a>(
        &self,
        threads: &'a [Thread],
        moved: u64,
        parent: &str,
    ) -> Vec<&'a Thread> {
        let now = Some((moved, threads.len()));
        let mut kept = self.children.borrow_mut();
        if kept.0 != now {
            self.count(threads.len());
            kept.1.clear();
            for (ix, t) in threads.iter().enumerate() {
                if let Some(parent) = &t.parent_id {
                    kept.1.entry(parent.clone()).or_default().push(ix);
                }
            }
            kept.0 = now;
        }
        let of = kept.1.get(parent).into_iter().flatten();
        of.filter_map(|ix| threads.get(*ix)).collect()
    }
}
