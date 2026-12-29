// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/wait_for_signal_or_timeout.h`
//! and `.cc`.
//!
//! The C++ class posts its timeout on the current sequence. This port posts it
//! on the [`TaskQueue`] that the caller passes to [`WaitForSignalOrTimeout::new`].
//! Posted timeouts keep only a weak reference to the state, so dropping the
//! object cancels them, as the C++ weak pointers do. Callbacks run after the
//! state is released, so a callback may call back into the object.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

/// `WaitForSignalOrTimeout::Callback`. Its parameter is true if the callback
/// happened by a call of `signal` (as opposed to a timeout).
pub type Callback = Box<dyn FnOnce(bool)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// `Signal()` has not been called, yet.
    NotSignaled,
    /// `Signal()` has been called, but callback is not specified.
    SignalReceived,
    /// callback has been called.
    Done,
}

struct Inner {
    state: State,
    /// Only valid if `state` is `SignalReceived`. True if we moved into this
    /// state due to a `Signal()` call, and false if due to a timeout.
    in_state_signal_received_due_to_signal_call: bool,
    /// A generation counter. Every time `Reset()` or `OnEventOrTimeOut()` is
    /// called it is incremented, so outdated timeouts are ignored.
    generation_id: i32,
    callback: Option<Callback>,
}

/// `WaitForSignalOrTimeout`: calls a callback when a signal arrives or when a
/// timeout expires, whichever comes first.
pub struct WaitForSignalOrTimeout {
    queue: TaskQueue,
    inner: Rc<RefCell<Inner>>,
}

impl WaitForSignalOrTimeout {
    /// Creates a waiter that posts its timeouts on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            inner: Rc::new(RefCell::new(Inner {
                state: State::NotSignaled,
                in_state_signal_received_due_to_signal_call: false,
                generation_id: 0,
                callback: None,
            })),
        }
    }

    /// Triggers `callback` if it has not been called before, or registers that
    /// the signal occurred, so that the callback of `on_event_or_time_out` can
    /// be called immediately.
    pub fn signal(&self) {
        signal_handler(&self.inner, true);
    }

    /// Returns whether `signal` was called at least once or a timeout happened,
    /// and `reset` has not been called afterwards.
    pub fn is_signaled(&self) -> bool {
        let state = self.inner.borrow().state;
        state == State::SignalReceived || state == State::Done
    }

    /// Registers `callback` and calls it immediately if `signal` was called
    /// already. Starts a timeout, so that `callback` is called if no call of
    /// `signal` is observed within `timeout`. A previous timeout is replaced by
    /// a new one.
    pub fn on_event_or_time_out(&self, callback: Callback, timeout: TimeDelta) {
        let state = self.inner.borrow().state;
        match state {
            State::NotSignaled => {
                let (generation_id, old_callback) = {
                    let mut inner = self.inner.borrow_mut();
                    let old_callback = inner.callback.replace(callback);
                    // Invalidate previous timeouts.
                    inner.generation_id += 1;
                    (inner.generation_id, old_callback)
                };
                // Dropped after the borrow ends, since dropping a callback can run code.
                drop(old_callback);
                let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
                self.queue.post_delayed(timeout, move || {
                    if let Some(inner) = weak.upgrade() {
                        on_time_out(&inner, generation_id);
                    }
                });
            }
            State::SignalReceived => {
                let triggered_by_signal = {
                    let mut inner = self.inner.borrow_mut();
                    inner.state = State::Done;
                    inner.in_state_signal_received_due_to_signal_call
                };
                callback(triggered_by_signal);
            }
            State::Done => {
                self.reset();
                self.on_event_or_time_out(callback, timeout);
            }
        }
    }

    /// Resets the state machine so that no signal was observed, no callback is
    /// registered and no timeout is running.
    pub fn reset(&self) {
        let old_callback = {
            let mut inner = self.inner.borrow_mut();
            inner.state = State::NotSignaled;
            inner.generation_id += 1;
            inner.callback.take()
        };
        // Dropped after the borrow ends, since dropping a callback can run code.
        drop(old_callback);
    }
}

/// `WaitForSignalOrTimeout::OnTimeOut`: calls the signal handler if the timeout
/// belongs to the current generation.
fn on_time_out(inner: &RefCell<Inner>, generation_id: i32) {
    let current = inner.borrow().generation_id;
    if generation_id == current {
        signal_handler(inner, false);
    }
}

/// `WaitForSignalOrTimeout::SignalHandler`: calls the callback if one is
/// registered, else remembers the signal or timeout for later.
fn signal_handler(inner: &RefCell<Inner>, triggered_by_signal: bool) {
    let callback = {
        let mut state = inner.borrow_mut();
        match state.state {
            State::NotSignaled => {
                if state.callback.is_none() {
                    state.state = State::SignalReceived;
                    state.in_state_signal_received_due_to_signal_call = triggered_by_signal;
                    None
                } else {
                    state.state = State::Done;
                    state.callback.take()
                }
            }
            State::SignalReceived | State::Done => None,
        }
    };
    if let Some(callback) = callback {
        callback(triggered_by_signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Records the callbacks: how many were run, and the last flag.
    #[derive(Default)]
    struct Recorder {
        callbacks: Cell<i32>,
        last_triggered_by_signal: Cell<bool>,
    }

    impl Recorder {
        fn callback(self: &Rc<Self>) -> Callback {
            let recorder = Rc::clone(self);
            Box::new(move |triggered_by_signal: bool| {
                recorder.callbacks.set(recorder.callbacks.get() + 1);
                recorder.last_triggered_by_signal.set(triggered_by_signal);
            })
        }
    }

    fn setup() -> (TaskQueue, Rc<Recorder>) {
        (TaskQueue::default(), Rc::new(Recorder::default()))
    }

    #[test]
    fn init_then_signal() {
        let (queue, recorder) = setup();
        let wait = WaitForSignalOrTimeout::new(queue.clone());
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert_eq!(recorder.callbacks.get(), 0);
        assert!(!wait.is_signaled());
        wait.signal();
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(wait.is_signaled());
        assert!(recorder.last_triggered_by_signal.get());
        // Another signal call should be ignored.
        wait.signal();
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(wait.is_signaled());
        // Also the pending timeout should not trigger further callbacks.
        queue.fast_forward_by(TimeDelta::from_secs(35));
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
    }

    #[test]
    fn signal_then_init() {
        let (queue, recorder) = setup();
        let wait = WaitForSignalOrTimeout::new(queue.clone());
        assert!(!wait.is_signaled());
        // Trigger the signal before a callback handler is registered.
        wait.signal();
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 0);
        // Once the callback handler is registered, it should be called immediately.
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(recorder.last_triggered_by_signal.get());
        // Another signal call should be ignored.
        wait.signal();
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
        // Also the pending timeout should not trigger further callbacks.
        queue.fast_forward_by(TimeDelta::from_secs(35));
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
    }

    #[test]
    fn init_then_timeout() {
        let (queue, recorder) = setup();
        let wait = WaitForSignalOrTimeout::new(queue.clone());
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert!(!wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 0);
        queue.fast_forward_by(TimeDelta::from_secs(35));
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(!recorder.last_triggered_by_signal.get());
        // A late signal will be ignored.
        wait.signal();
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
    }

    #[test]
    fn destroyed_before_signal() {
        let (queue, recorder) = setup();
        {
            let wait = WaitForSignalOrTimeout::new(queue.clone());
            wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        }
        assert_eq!(recorder.callbacks.get(), 0);
        queue.fast_forward_by(TimeDelta::from_secs(35));
        assert_eq!(recorder.callbacks.get(), 0);
    }

    #[test]
    fn reset() {
        let (queue, recorder) = setup();
        let wait = WaitForSignalOrTimeout::new(queue.clone());
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert_eq!(recorder.callbacks.get(), 0);
        wait.signal();
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(wait.is_signaled());
        assert!(recorder.last_triggered_by_signal.get());
        wait.reset();
        assert!(!wait.is_signaled());
        // This signal does not trigger a callback because none is registered.
        wait.signal();
        assert_eq!(recorder.callbacks.get(), 1);
        // Now the callback happens immediately.
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert_eq!(recorder.callbacks.get(), 2);
        assert!(recorder.last_triggered_by_signal.get());
        wait.reset();
        // Finally, we simulate a timeout after the reset.
        assert!(!wait.is_signaled());
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        queue.fast_forward_by(TimeDelta::from_secs(35));
        assert_eq!(recorder.callbacks.get(), 3);
        assert!(!recorder.last_triggered_by_signal.get());
    }

    #[test]
    fn on_event_or_time_out_called_twice() {
        let (queue, recorder) = setup();
        let wait = WaitForSignalOrTimeout::new(queue.clone());
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert_eq!(recorder.callbacks.get(), 0);
        // Wait some time but not long enough for the timeout to trigger.
        queue.fast_forward_by(TimeDelta::from_secs(25));
        assert_eq!(recorder.callbacks.get(), 0);
        assert!(!wait.is_signaled());
        // This resets the state machine and starts a new wait.
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        queue.fast_forward_by(TimeDelta::from_secs(25));
        // The first timeout should not have triggered anything.
        assert_eq!(recorder.callbacks.get(), 0);
        assert!(!wait.is_signaled());
        // Wait some more time for the second timeout to kick in.
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(wait.is_signaled());
        assert!(!recorder.last_triggered_by_signal.get());
        // This resets the state machine (currently in done state) once more.
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        queue.fast_forward_by(TimeDelta::from_secs(25));
        // The first timeout should not have triggered anything.
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(!wait.is_signaled());
        // Wait some more time for the second timeout to kick in.
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(recorder.callbacks.get(), 2);
        assert!(wait.is_signaled());
        assert!(!recorder.last_triggered_by_signal.get());
    }

    /// Calls `signal` on the waiter when it is dropped.
    struct SignalOnDrop(Rc<WaitForSignalOrTimeout>);

    impl Drop for SignalOnDrop {
        fn drop(&mut self) {
            self.0.signal();
        }
    }

    #[test]
    fn replacing_callback_may_call_back_into_the_waiter() {
        let (queue, recorder) = setup();
        let wait = Rc::new(WaitForSignalOrTimeout::new(queue.clone()));
        let guard = SignalOnDrop(Rc::clone(&wait));
        wait.on_event_or_time_out(
            Box::new(move |_| {
                let _keep = &guard;
            }),
            TimeDelta::from_secs(30),
        );
        // Replacing the callback drops the old one, which signals the waiter.
        // The signal then runs the new callback, so no borrow may be held.
        wait.on_event_or_time_out(recorder.callback(), TimeDelta::from_secs(30));
        assert!(wait.is_signaled());
        assert_eq!(recorder.callbacks.get(), 1);
        assert!(recorder.last_triggered_by_signal.get());
    }
}
