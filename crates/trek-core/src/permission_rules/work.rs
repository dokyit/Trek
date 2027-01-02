//! How much work deciding one call may take: counted, never timed, so a line is decided the same
//! on every computer and every time.
//!
//! What reads, copies or searches a line spends from it as it goes. Once it's all spent, or a
//! reader gives a line up ([`stop`]), nothing more is read: [`spend`] leaves everything up to the
//! [`whole`] it's in by unwinding, so no answer is ever made of a line read in part. What was asked
//! of it then counts as not read: a deny refuses it, and no allow covers it.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

#[cfg(not(panic = "unwind"))]
compile_error!("a line that's too long to read is left by unwinding");

/// What one decision may spend: well under a second in a release build on a 2026 Mac,
/// and in the dev profile too.
pub(super) const MAX_WORK: usize = 50_000_000;

thread_local! {
    /// Outside a [`decision`] there's no end to it, as nothing there would catch [`stop`].
    static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
    /// How many [`whole`]s and [`decision`]s this thread is inside of.
    static INSIDE: Cell<usize> = const { Cell::new(0) };
    #[cfg(test)]
    pub(super) static BUDGET: Cell<usize> = const { Cell::new(MAX_WORK) };
    #[cfg(test)]
    static SPENT: Cell<usize> = const { Cell::new(0) };
}

/// What [`stop`] unwinds with. It starts no panic: the panic hook, which reports crashes, doesn't
/// hear of it.
struct Stopped;

fn budget() -> usize {
    #[cfg(test)]
    return BUDGET.get();
    #[cfg(not(test))]
    MAX_WORK
}

/// Runs `decide` with one budget for all of it, or, inside another decision, with what's left of
/// that one's.
pub(super) fn decision<T>(decide: impl FnOnce() -> T) -> T {
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            INSIDE.set(INSIDE.get() - 1);
            if INSIDE.get() == 0 {
                #[cfg(test)]
                SPENT.set(budget() - LEFT.get());
                LEFT.set(usize::MAX);
            }
        }
    }
    if INSIDE.replace(INSIDE.get() + 1) == 0 {
        LEFT.set(budget());
    }
    let _done = Done;
    decide()
}

/// What `read` makes of a line; `None` if it couldn't read all of it. (Nothing `read` changes is
/// used after that but the counts here and the parser's, which each line starts anew.)
pub(super) fn whole<T>(read: impl FnOnce() -> T) -> Option<T> {
    match decision(|| catch_unwind(AssertUnwindSafe(read))) {
        Ok(read) => Some(read),
        Err(why) if why.is::<Stopped>() => None,
        Err(panic) => resume_unwind(panic),
    }
}

/// Gives the line up: it isn't read to its end.
#[cold]
pub(super) fn stop() -> ! {
    resume_unwind(Box::new(Stopped))
}

/// Spends `steps`, each some 4 to 15 nanoseconds in a release build, and gives the line up if there aren't that many.
#[inline]
pub(super) fn spend(steps: usize) {
    match LEFT.get().checked_sub(steps) {
        Some(left) => LEFT.set(left),
        None => {
            LEFT.set(0);
            stop()
        }
    }
}

/// Spends what it costs to go through `words`.
pub(super) fn words(words: &[super::Word]) {
    spend(words.iter().map(|w| 4 + w.text.len() / 16).sum());
}

/// Spends what it costs to copy `words`.
pub(super) fn copied(words: &[super::Word]) {
    spend(words.iter().map(|w| 24 + w.text.len() / 16).sum());
}

/// Spends what it costs to copy or search `text`.
pub(super) fn text(text: &str) {
    spend(1 + text.len() / 16);
}

/// What the last decision on this thread spent.
#[cfg(test)]
pub(super) fn spent() -> usize {
    SPENT.get()
}
