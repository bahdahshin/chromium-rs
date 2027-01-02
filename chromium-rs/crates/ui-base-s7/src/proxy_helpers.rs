// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::PostSyncTask` and the callbacks that run on the thread that made them:
//! helpers for the proxies between the GPU process and the DRM thread.
//!
//! The C++ task runner is a `chromium_base::task::RemotePoster` here: a task
//! posted through it runs on the thread of its `TaskQueue`. The C++ default task
//! runner of the calling thread is passed in explicitly.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

use chromium_base::task::RemotePoster;

/// `base::WaitableEvent` with `ResetPolicy::AUTOMATIC` and
/// `InitialState::NOT_SIGNALED`: a `wait` returns after a `signal`, and resets
/// the event.
#[derive(Debug, Default)]
pub struct WaitableEvent {
    signaled: Mutex<bool>,
    condition: Condvar,
}

impl WaitableEvent {
    /// Makes an event that is not signaled.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Signal()`: lets one waiting `wait` call return.
    pub fn signal(&self) {
        let mut signaled = self.signaled.lock().unwrap_or_else(PoisonError::into_inner);
        *signaled = true;
        self.condition.notify_one();
    }

    /// `Wait()`: blocks until the event is signaled, then resets it.
    pub fn wait(&self) {
        let mut signaled = self.signaled.lock().unwrap_or_else(PoisonError::into_inner);
        while !*signaled {
            signaled = self
                .condition
                .wait(signaled)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *signaled = false;
    }

    /// `IsSignaled()`.
    pub fn is_signaled(&self) -> bool {
        *self.signaled.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `ui::PostSyncTask(task_runner, callback)`: posts `callback` to the thread of
/// `task_runner` and blocks until the callback signals the event it gets.
///
/// Nothing is waited for when the task cannot be posted, for example because
/// the queue is gone.
pub fn post_sync_task(
    task_runner: &RemotePoster,
    callback: impl FnOnce(&WaitableEvent) + Send + 'static,
) {
    let event = Arc::new(WaitableEvent::new());
    let task_event = Arc::clone(&event);
    let success = task_runner.post(move || callback(&task_event));
    if success {
        event.wait();
    }
}

/// `ui::CreateSafeOnceCallback(callback)`: a callback that runs `callback` on the
/// thread of `origin`, when it is called from any thread. The argument is one
/// value; several arguments are passed as a tuple.
///
/// The callback is dropped without running when the queue of `origin` is gone.
pub fn create_safe_once_callback<A>(
    origin: RemotePoster,
    callback: impl FnOnce(A) + Send + 'static,
) -> impl FnOnce(A) + Send + 'static
where
    A: Send + 'static,
{
    move |args: A| {
        origin.post(move || callback(args));
    }
}

/// `ui::CreateSafeRepeatingCallback(callback)`: like
/// [`create_safe_once_callback`], for a callback that can run many times.
pub fn create_safe_repeating_callback<A>(
    origin: RemotePoster,
    callback: impl Fn(A) + Send + Sync + 'static,
) -> impl Fn(A) + Send + Sync + 'static
where
    A: Send + 'static,
{
    let callback = Arc::new(callback);
    move |args: A| {
        let callback = Arc::clone(&callback);
        origin.post(move || callback(args));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread::{self, ThreadId};
    use std::time::Duration;

    /// The values that the callbacks of the test write.
    #[derive(Default)]
    struct State {
        value_type: i32,
        move_type: Option<Box<i32>>,
        original_string: String,
        derived_string: String,
        /// The thread of the test, which runs the main queue.
        main_thread: Option<ThreadId>,
        /// The thread that simulates the DRM thread.
        drm_thread: Option<ThreadId>,
        /// Set by the quit callback, when the test can stop.
        quit: bool,
    }

    /// Checks that the running thread is the one the C++ `ThreadChecker`
    /// would accept.
    fn expect_thread(expected: Option<ThreadId>) {
        assert_eq!(expected, Some(thread::current().id()));
    }

    fn set_drm_checker_thread(state: &Arc<Mutex<State>>) {
        // `SetDrmChecker()`: the checker is bound to the DRM thread, which is the
        // thread that runs this task.
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        state.drm_thread = Some(thread::current().id());
    }

    #[test]
    fn post_task() {
        // The main thread runs its own queue. The DRM thread runs another one,
        // and its poster is sent back here.
        let main_queue = TaskQueue::default();
        let main_poster = main_queue.remote_poster();
        let state = Arc::new(Mutex::new(State {
            main_thread: Some(thread::current().id()),
            ..State::default()
        }));

        let stop = Arc::new(AtomicBool::new(false));
        let (poster_sender, poster_receiver) = mpsc::channel();
        let drm_stop = Arc::clone(&stop);
        let drm_thread = thread::spawn(move || {
            let drm_queue = TaskQueue::default();
            let _ = poster_sender.send((drm_queue.remote_poster(), thread::current().id()));
            while !drm_stop.load(Ordering::SeqCst) {
                drm_queue.run_until_remote_task(Duration::from_millis(10));
            }
        });
        let (drm_poster, drm_id) = poster_receiver
            .recv()
            .expect("the DRM thread sends its poster");

        // Binds the checker on the DRM thread.
        {
            let state = Arc::clone(&state);
            drm_poster.post(move || set_drm_checker_thread(&state));
        }

        // Test passing a type by value.
        {
            let value_state = Arc::clone(&state);
            let value_callback = move |a: i32| {
                expect_thread(
                    value_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .main_thread,
                );
                let mut state = value_state.lock().unwrap_or_else(PoisonError::into_inner);
                state.value_type = a + 1;
            };
            let safe_value_callback =
                create_safe_once_callback(main_poster.clone(), value_callback);
            let drm_state = Arc::clone(&state);
            drm_poster.post(move || {
                expect_thread(
                    drm_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .drm_thread,
                );
                safe_value_callback(100 + 1);
            });
        }

        // Test passing a move-only type.
        state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .move_type = Some(Box::new(50));
        {
            let move_state = Arc::clone(&state);
            let move_callback = move |mut p: Box<i32>| {
                expect_thread(
                    move_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .main_thread,
                );
                *p += 1;
                let mut state = move_state.lock().unwrap_or_else(PoisonError::into_inner);
                // `move_type_.swap(p)`: the test then checks the old value.
                let old = state.move_type.replace(p);
                assert_eq!(old.as_deref(), Some(&50));
            };
            let safe_move_callback = create_safe_once_callback(main_poster.clone(), move_callback);
            let drm_state = Arc::clone(&state);
            drm_poster.post(move || {
                expect_thread(
                    drm_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .drm_thread,
                );
                // `MoveType(100, callback)`.
                let p = Box::new(100 + 1);
                safe_move_callback(p);
            });
        }

        // Test that passing a type that supports both move and value semantics
        // defaults to value.
        let original = "This is a string".to_owned();
        state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .original_string = original.clone();
        {
            let string_state = Arc::clone(&state);
            let string_callback = move |mut a: String| {
                expect_thread(
                    string_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .main_thread,
                );
                a.push('r');
                string_state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .derived_string = a;
            };
            let safe_string_callback =
                create_safe_once_callback(main_poster.clone(), string_callback);
            let drm_state = Arc::clone(&state);
            drm_poster.post(move || {
                expect_thread(
                    drm_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .drm_thread,
                );
                // `StringType(a, callback)` with `a.append("e")`.
                let mut a = original;
                a.push('e');
                safe_string_callback(a);
            });
        }

        // Shuts the run loop down: the quit runs on the DRM thread, and then
        // the quit callback runs on the main thread.
        {
            let quit_state = Arc::clone(&state);
            let quit_callback = move |_a: i32| {
                expect_thread(
                    quit_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .main_thread,
                );
                quit_state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .quit = true;
            };
            let safe_quit_callback = create_safe_once_callback(main_poster.clone(), quit_callback);
            let drm_state = Arc::clone(&state);
            drm_poster.post(move || {
                expect_thread(
                    drm_state
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .drm_thread,
                );
                // `QuitFunction(42)` posts `QuitFunctionCallback(8)` to the main
                // thread. The quit callback runs in its place.
                safe_quit_callback(8);
            });
        }

        // Runs the main queue until the quit callback has run.
        let mut waited = TimeDelta::ZERO;
        loop {
            {
                let state = state.lock().unwrap_or_else(PoisonError::into_inner);
                if state.quit {
                    break;
                }
            }
            main_queue.run_until_remote_task(Duration::from_millis(10));
            waited += TimeDelta::from_millis(10);
            assert!(waited < TimeDelta::from_secs(30), "the test timed out");
        }

        stop.store(true, Ordering::SeqCst);
        drm_thread.join().expect("the DRM thread ends");
        assert_ne!(drm_id, thread::current().id());

        let state = state.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(state.value_type, 102);
        assert_eq!(state.move_type.as_deref(), Some(&102));
        assert_eq!(state.original_string, "This is a string");
        assert_eq!(state.derived_string, "This is a stringer");
    }

    #[test]
    fn waitable_event_is_reset_by_a_wait() {
        let event = Arc::new(WaitableEvent::new());
        assert!(!event.is_signaled());
        let signaler = Arc::clone(&event);
        let handle = thread::spawn(move || signaler.signal());
        event.wait();
        handle.join().expect("the signaling thread ends");
        assert!(!event.is_signaled());
    }

    #[test]
    fn post_sync_task_waits_until_the_task_signals() {
        let ran = Arc::new(AtomicBool::new(false));
        let ran_in_task = Arc::clone(&ran);
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let queue = TaskQueue::default();
            let _ = sender.send(queue.remote_poster());
            // The queue runs the posted task, then the loop ends.
            queue.run_until_remote_task(Duration::from_secs(5));
        });
        let drm_poster = receiver.recv().expect("the thread sends its poster");
        drm_poster.post(move || {
            ran_in_task.store(true, Ordering::SeqCst);
        });
        handle.join().expect("the thread ends");
        assert!(ran.load(Ordering::SeqCst));

        // A queue that is still running accepts the sync task, and the call
        // returns once the task signals.
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            let queue = TaskQueue::default();
            let _ = sender.send(queue.remote_poster());
            while !thread_stop.load(Ordering::SeqCst) {
                queue.run_until_remote_task(Duration::from_millis(10));
            }
        });
        let running_poster = receiver.recv().expect("the thread sends its poster");
        post_sync_task(&running_poster, |event| event.signal());
        stop.store(true, Ordering::SeqCst);
        handle.join().expect("the thread ends");
    }
}
