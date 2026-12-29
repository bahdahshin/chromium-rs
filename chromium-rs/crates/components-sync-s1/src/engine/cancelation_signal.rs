// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cancelation_signal.h` and `.cc`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

/// The handler that is told when the signal is sent. It may be called from a
/// foreign thread while the signal's lock is held, so it must not block.
pub trait CancelationSignalObserver: Send + Sync {
    /// `OnCancelationSignalReceived`.
    fn on_cancelation_signal_received(&self);
}

#[derive(Default)]
struct State {
    /// True once `signal` has been called.
    signalled: bool,
    /// The registered handler. It is not owned: the owner must unregister it
    /// before it goes away.
    handler: Option<Weak<dyn CancelationSignalObserver>>,
}

/// Lets one thread cancel work that another thread runs.
#[derive(Default)]
pub struct CancelationSignal {
    /// Protects all the state of the signal.
    state: Mutex<State>,
}

impl CancelationSignal {
    /// `CancelationSignal()`.
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `TryRegisterHandler`: registers `handler`, unless the signal was already
    /// sent, in which case it returns false. The handler must be unregistered
    /// before the signal is dropped.
    pub fn try_register_handler(&self, handler: &Arc<dyn CancelationSignalObserver>) -> bool {
        let mut state = self.state();
        debug_assert!(state.handler.is_none());
        if state.signalled {
            return false;
        }
        state.handler = Some(Arc::downgrade(handler));
        true
    }

    /// `UnregisterHandler`: removes the handler that was registered.
    pub fn unregister_handler(&self, handler: &Arc<dyn CancelationSignalObserver>) {
        let mut state = self.state();
        debug_assert!(state
            .handler
            .as_ref()
            .is_some_and(|registered| Weak::ptr_eq(registered, &Arc::downgrade(handler))));
        state.handler = None;
    }

    /// `IsSignalled`: true once [`Self::signal`] has been called.
    pub fn is_signalled(&self) -> bool {
        self.state().signalled
    }

    /// `Signal`: sets the flag, and calls the registered handler if there is
    /// one. The handler runs with the lock held, as in the C++.
    pub fn signal(&self) {
        let mut state = self.state();
        debug_assert!(!state.signalled);
        state.signalled = true;
        if let Some(handler) = state.handler.as_ref().and_then(Weak::upgrade) {
            handler.on_cancelation_signal_received();
        }
    }
}

impl Drop for CancelationSignal {
    fn drop(&mut self) {
        debug_assert!(self.state().handler.is_none());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::thread;

    use super::*;

    /// A manual reset event, the `base::WaitableEvent` of the tests.
    #[derive(Default)]
    struct Event {
        signalled: Mutex<bool>,
        changed: Condvar,
    }

    impl Event {
        fn signal(&self) {
            *self
                .signalled
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = true;
            self.changed.notify_all();
        }

        fn wait(&self) {
            let mut signalled = self
                .signalled
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            while !*signalled {
                signalled = self
                    .changed
                    .wait(signalled)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// The task that waits until it is cancelled.
    struct BlockingTask {
        event: Event,
        cancel_signal: Arc<CancelationSignal>,
        was_started: AtomicBool,
    }

    impl CancelationSignalObserver for BlockingTask {
        fn on_cancelation_signal_received(&self) {
            self.event.signal();
        }
    }

    impl BlockingTask {
        /// `Run`: registers as the handler and waits, or does nothing when the
        /// signal was already sent.
        fn run(self: &Arc<Self>, task_start_signal: &Event, task_done_signal: &Event) {
            let handler: Arc<dyn CancelationSignalObserver> = Arc::clone(self) as _;
            if self.cancel_signal.try_register_handler(&handler) {
                self.was_started.store(true, Ordering::SeqCst);
                task_start_signal.signal();
                self.event.wait();
            }
            task_done_signal.signal();
        }

        /// Unregisters the handler, if the task started.
        fn unregister_if_started(self: &Arc<Self>) {
            if self.was_started.load(Ordering::SeqCst) {
                let handler: Arc<dyn CancelationSignalObserver> = Arc::clone(self) as _;
                self.cancel_signal.unregister_handler(&handler);
            }
        }
    }

    /// The fixture of the tests, which runs the blocking task on a thread.
    struct Fixture {
        signal: Arc<CancelationSignal>,
        task_start_event: Arc<Event>,
        task_done_event: Arc<Event>,
        blocking_task: Arc<BlockingTask>,
    }

    impl Fixture {
        fn new() -> Self {
            let signal = Arc::new(CancelationSignal::new());
            Self {
                blocking_task: Arc::new(BlockingTask {
                    event: Event::default(),
                    cancel_signal: Arc::clone(&signal),
                    was_started: AtomicBool::new(false),
                }),
                signal,
                task_start_event: Arc::new(Event::default()),
                task_done_event: Arc::new(Event::default()),
            }
        }

        /// Starts the blocking task on a background thread, without waiting.
        fn start_blocking_task_async(&self) {
            let task = Arc::clone(&self.blocking_task);
            let start = Arc::clone(&self.task_start_event);
            let done = Arc::clone(&self.task_done_event);
            thread::spawn(move || task.run(&start, &done));
        }

        /// Starts the blocking task, and waits until it has started.
        fn start_blocking_task_and_wait_for_it_to_start(&self) {
            self.start_blocking_task_async();
            self.task_start_event.wait();
        }

        fn cancel_blocking(&self) {
            self.signal.signal();
        }

        /// Waits until the task has finished, and says whether it never started.
        fn verify_task_not_started(&self) -> bool {
            self.task_done_event.wait();
            !self.blocking_task.was_started.load(Ordering::SeqCst)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.blocking_task.unregister_if_started();
        }
    }

    struct FakeObserver;

    impl CancelationSignalObserver for FakeObserver {
        fn on_cancelation_signal_received(&self) {}
    }

    #[test]
    fn check_flags() {
        let observer: Arc<dyn CancelationSignalObserver> = Arc::new(FakeObserver);
        let signal = CancelationSignal::new();
        assert!(!signal.is_signalled());
        signal.signal();
        assert!(signal.is_signalled());
        assert!(!signal.try_register_handler(&observer));
    }

    #[test]
    fn cancel_early() {
        let fixture = Fixture::new();
        fixture.cancel_blocking();
        fixture.start_blocking_task_async();
        assert!(fixture.verify_task_not_started());
    }

    #[test]
    fn cancel() {
        let fixture = Fixture::new();
        fixture.start_blocking_task_and_wait_for_it_to_start();
        // Wait for the task to finish, and check that it has been started.
        fixture.cancel_blocking();
        assert!(!fixture.verify_task_not_started());
    }

    #[test]
    fn unregistered_handler_is_not_called() {
        let signal = CancelationSignal::new();
        let observer: Arc<dyn CancelationSignalObserver> = Arc::new(FakeObserver);
        assert!(signal.try_register_handler(&observer));
        signal.unregister_handler(&observer);
        signal.signal();
        assert!(signal.is_signalled());
    }
}
