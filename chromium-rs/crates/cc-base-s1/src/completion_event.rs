// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/completion_event.h`: an event that one thread signals once and
//! another thread waits for.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chromium_base::time::TimeDelta;

/// `base::WaitableEvent::ResetPolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResetPolicy {
    /// A wait or an `is_signaled` call that returns true resets the event.
    #[default]
    Automatic,
    /// The event stays signaled until it is recreated.
    Manual,
}

#[derive(Debug, Default)]
struct State {
    signaled: bool,
    /// Wait() or TimedWait() has been called and has not returned false.
    waited: bool,
    /// Signal() has been called. Like the DCHECK in the C++, this is never reset.
    signal_called: bool,
}

/// A one-shot completion event. The C++ checks that each of Wait and Signal is
/// called exactly once; the Rust port checks the same with `debug_assert!`.
#[derive(Debug)]
pub struct CompletionEvent {
    policy: ResetPolicy,
    state: Mutex<State>,
    changed: Condvar,
}

impl Default for CompletionEvent {
    /// The C++ default argument: an automatic reset policy.
    fn default() -> Self {
        Self::new(ResetPolicy::Automatic)
    }
}

impl CompletionEvent {
    /// `CompletionEvent(ResetPolicy policy)`. The event starts not signaled.
    pub fn new(policy: ResetPolicy) -> Self {
        Self {
            policy,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Blocks until the event is signaled. Returns at once if it already is.
    pub fn wait(&self) {
        {
            let mut state = self.lock();
            debug_assert!(!state.waited);
            state.waited = true;
        }
        if self.is_signaled() {
            // The event has already been signaled and cannot be re-signaled.
            return;
        }
        let mut state = self.lock();
        while !state.signaled {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        self.consume(&mut state);
    }

    /// Waits up to `max_time`. Returns true if the event was signaled. An
    /// infinite `max_time` waits without a limit.
    pub fn timed_wait(&self, max_time: TimeDelta) -> bool {
        {
            let mut state = self.lock();
            debug_assert!(!state.waited);
            state.waited = true;
        }
        let timeout = if max_time.is_infinite() {
            None
        } else {
            let micros = max_time.in_micros().max(0);
            Some(Duration::from_micros(micros.unsigned_abs()))
        };
        let mut state = self.lock();
        let signaled = match timeout {
            None => {
                while !state.signaled {
                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                true
            }
            Some(duration) => {
                let (guard, _) = self
                    .changed
                    .wait_timeout_while(state, duration, |s| !s.signaled)
                    .unwrap_or_else(PoisonError::into_inner);
                state = guard;
                state.signaled
            }
        };
        if signaled {
            self.consume(&mut state);
            return true;
        }
        state.waited = false;
        false
    }

    /// Returns true if the event is signaled. For an automatic event this
    /// resets it, like `base::WaitableEvent::IsSignaled`.
    pub fn is_signaled(&self) -> bool {
        let mut state = self.lock();
        if state.signaled {
            self.consume(&mut state);
            return true;
        }
        false
    }

    /// Puts the event in the signaled state and wakes the waiting threads.
    pub fn signal(&self) {
        let mut state = self.lock();
        debug_assert!(!state.signal_called);
        state.signal_called = true;
        state.signaled = true;
        self.changed.notify_all();
    }

    /// Resets the signal of an automatic event after it has been seen.
    fn consume(&self, state: &mut State) {
        if self.policy == ResetPolicy::Automatic {
            state.signaled = false;
        }
    }
}

impl Drop for CompletionEvent {
    fn drop(&mut self) {
        let state = self.lock();
        debug_assert!(state.waited);
        debug_assert!(state.signal_called);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn signal_then_wait_returns_at_once() {
        let event = CompletionEvent::new(ResetPolicy::Automatic);
        event.signal();
        event.wait();
    }

    #[test]
    fn wait_blocks_until_another_thread_signals() {
        let event = Arc::new(CompletionEvent::new(ResetPolicy::Automatic));
        let signaler = Arc::clone(&event);
        let thread = thread::spawn(move || signaler.signal());
        event.wait();
        assert!(thread.join().is_ok());
    }

    #[test]
    fn timed_wait_times_out_when_not_signaled() {
        let event = CompletionEvent::new(ResetPolicy::Manual);
        assert!(!event.timed_wait(TimeDelta::from_millis(1)));
        event.signal();
        assert!(event.timed_wait(TimeDelta::from_millis(1)));
    }

    #[test]
    fn timed_wait_returns_true_when_signaled_by_another_thread() {
        let event = Arc::new(CompletionEvent::new(ResetPolicy::Automatic));
        let signaler = Arc::clone(&event);
        let thread = thread::spawn(move || signaler.signal());
        assert!(event.timed_wait(TimeDelta::from_secs(30)));
        assert!(thread.join().is_ok());
    }

    #[test]
    fn automatic_event_is_reset_by_wait() {
        let event = CompletionEvent::new(ResetPolicy::Automatic);
        event.signal();
        event.wait();
        assert!(!event.is_signaled());
    }

    #[test]
    fn is_signaled_resets_an_automatic_event() {
        let event = CompletionEvent::new(ResetPolicy::Automatic);
        event.signal();
        assert!(event.is_signaled());
        assert!(!event.is_signaled());
        // is_signaled does not count as a wait, so the destructor's check
        // would fail here, as it does in the C++.
        std::mem::forget(event);
    }

    #[test]
    fn manual_event_stays_signaled() {
        let event = CompletionEvent::new(ResetPolicy::Manual);
        event.signal();
        assert!(event.is_signaled());
        assert!(event.is_signaled());
        assert!(event.timed_wait(TimeDelta::from_millis(1)));
    }

    #[test]
    fn negative_timeout_does_not_wait() {
        let event = CompletionEvent::new(ResetPolicy::Manual);
        assert!(!event.timed_wait(TimeDelta::from_millis(-5)));
        event.signal();
        assert!(event.timed_wait(TimeDelta::from_millis(-5)));
    }

    #[test]
    fn infinite_timeout_waits_for_signal() {
        let event = Arc::new(CompletionEvent::new(ResetPolicy::Automatic));
        let signaler = Arc::clone(&event);
        let thread = thread::spawn(move || signaler.signal());
        assert!(event.timed_wait(TimeDelta::MAX));
        assert!(thread.join().is_ok());
    }
}
