//! Trek: a home for a window's input callback that keeps input arriving while the callback is
//! already running.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

use crate::{DispatchEventResult, PlatformInput};

type InputCallback = Box<dyn FnMut(PlatformInput) -> DispatchEventResult>;

/// Where a platform window keeps GPUI's input callback, with the same `take` and `set` as the
/// `Cell<Option<..>>` it replaces.
///
/// Platforms take the callback out to call it and put it back afterwards. If input arrives while
/// it's out (a nested message loop inside the call: on Windows, WebView2 creation waits in one,
/// and a click that opens a Browser tab creates a webview), a plain cell has nothing to give and
/// the event is lost: a mouse-up that never comes, a key that never lands. Here `take` hands out
/// a stand-in instead, which holds the event, and when the real callback comes back `set` runs
/// what was held through it, in order, before storing it.
///
/// A held event reports `propagate: true`, as if GPUI didn't handle it: the same answer the
/// platform gave before when it found no callback.
#[derive(Default)]
pub struct InputCallbackSlot {
    callback: Cell<Option<InputCallback>>,
    /// Whether the real callback is out (taken and not yet put back).
    lent: Cell<bool>,
    /// Addresses of the stand-ins handed out while it's out, so `set` knows them from the real
    /// one. Cleared when the real one comes back.
    stand_ins: RefCell<Vec<*const ()>>,
    held: Rc<RefCell<VecDeque<PlatformInput>>>,
}

impl InputCallbackSlot {
    /// The callback to call: the real one, or, while that is already being called, a stand-in
    /// that holds the event for it. `None` only before a callback was set.
    pub fn take(&self) -> Option<InputCallback> {
        if let Some(callback) = self.callback.take() {
            self.lent.set(true);
            return Some(callback);
        }
        if !self.lent.get() {
            return None;
        }
        let held = self.held.clone();
        let stand_in: InputCallback = Box::new(move |input| {
            held.borrow_mut().push_back(input);
            DispatchEventResult {
                propagate: true,
                default_prevented: false,
            }
        });
        self.stand_ins.borrow_mut().push(address(&stand_in));
        Some(stand_in)
    }

    /// Puts a callback back. A stand-in is dropped; the real callback first runs the input held
    /// while it was out, oldest first (and any that arrives meanwhile), then is stored.
    pub fn set(&self, callback: Option<InputCallback>) {
        let Some(mut callback) = callback else {
            self.callback.set(None);
            self.lent.set(false);
            self.stand_ins.borrow_mut().clear();
            return;
        };
        {
            let mut stand_ins = self.stand_ins.borrow_mut();
            if let Some(index) = stand_ins.iter().position(|a| *a == address(&callback)) {
                stand_ins.swap_remove(index);
                return;
            }
        }
        // Still lent while the held input runs, so input arriving meanwhile is held too and
        // delivered after it, not before.
        loop {
            let next = self.held.borrow_mut().pop_front();
            let Some(input) = next else { break };
            callback(input);
        }
        self.stand_ins.borrow_mut().clear();
        self.lent.set(false);
        self.callback.set(Some(callback));
    }

    /// Whether a callback is set (and not out).
    pub fn is_set(&self) -> bool {
        let callback = self.callback.take();
        let set = callback.is_some();
        self.callback.set(callback);
        set
    }
}

fn address(callback: &InputCallback) -> *const () {
    &**callback as *const dyn FnMut(PlatformInput) -> DispatchEventResult as *const ()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KeyUpEvent, Keystroke};

    fn key(name: &str) -> PlatformInput {
        PlatformInput::KeyUp(KeyUpEvent {
            keystroke: Keystroke::parse(name).unwrap(),
        })
    }

    fn name(input: &PlatformInput) -> String {
        match input {
            PlatformInput::KeyUp(event) => event.keystroke.key.clone(),
            other => format!("{other:?}"),
        }
    }

    /// A slot whose callback records what it's given, and whose `reenter` hook runs inside the
    /// call as a nested message loop would.
    fn recording_slot() -> (
        Rc<InputCallbackSlot>,
        Rc<RefCell<Vec<String>>>,
        Rc<RefCell<Option<Box<dyn Fn()>>>>,
    ) {
        let slot = Rc::new(InputCallbackSlot::default());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let reenter: Rc<RefCell<Option<Box<dyn Fn()>>>> = Rc::default();
        slot.set(Some(Box::new({
            let seen = seen.clone();
            let reenter = reenter.clone();
            move |input| {
                seen.borrow_mut().push(name(&input));
                let hook = reenter.borrow_mut().take();
                if let Some(hook) = hook {
                    hook();
                }
                DispatchEventResult {
                    propagate: false,
                    default_prevented: true,
                }
            }
        })));
        (slot, seen, reenter)
    }

    /// As a platform's message handler does: take, call, put back.
    fn deliver(slot: &InputCallbackSlot, input: PlatformInput) -> Option<DispatchEventResult> {
        let mut callback = slot.take()?;
        let result = callback(input);
        slot.set(Some(callback));
        Some(result)
    }

    #[test]
    fn input_arriving_while_the_callback_runs_is_delivered_after_it_in_order() {
        let (slot, seen, reenter) = recording_slot();
        *reenter.borrow_mut() = Some(Box::new({
            let slot = slot.clone();
            move || {
                // The nested loop delivers two events; neither reaches the callback yet.
                let result = deliver(&slot, key("b")).unwrap();
                assert!(result.propagate, "a held event reads as not handled");
                deliver(&slot, key("c"));
            }
        }));

        let result = deliver(&slot, key("a")).unwrap();
        assert!(!result.propagate, "the outer event gets the callback's own answer");
        assert_eq!(*seen.borrow(), ["a", "b", "c"]);
        assert!(slot.is_set());

        // The slot is back to normal: no stand-in, the next event goes straight through.
        deliver(&slot, key("d"));
        assert_eq!(*seen.borrow(), ["a", "b", "c", "d"]);
    }

    #[test]
    fn input_arriving_while_held_input_runs_waits_its_turn() {
        let (slot, seen, reenter) = recording_slot();
        *reenter.borrow_mut() = Some(Box::new({
            let slot = slot.clone();
            let reenter = reenter.clone();
            move || {
                // While "b" is delivered later, yet another event arrives.
                *reenter.borrow_mut() = Some(Box::new({
                    let slot = slot.clone();
                    move || {
                        deliver(&slot, key("z"));
                    }
                }));
                deliver(&slot, key("b"));
                deliver(&slot, key("c"));
            }
        }));

        deliver(&slot, key("a"));
        assert_eq!(*seen.borrow(), ["a", "b", "c", "z"]);
    }

    #[test]
    fn nothing_is_handed_out_before_a_callback_is_set() {
        let slot = InputCallbackSlot::default();
        assert!(slot.take().is_none());
        assert!(!slot.is_set());
    }
}
