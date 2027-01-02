// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/async_output_volume_monitor.{h,cc}`.
//!
//! Runs a blocking platform volume backend on a worker sequence and posts
//! deduplicated state updates back to the creating sequence.
//!
//! The worker sequence is a dedicated thread that runs the jobs in order. The
//! backend is created, used and destroyed on that thread only. The state
//! callback given to the backend may be called from any thread: it posts the
//! update to the [`TaskQueue`] of the monitor.
//!
//! Differences from the C++:
//! - The `StateChangedCallback` must be `Send + Sync`, because the updates are
//!   delivered from a `RemotePoster` task that can run on the monitor's thread
//!   only after it was posted from the worker. The `Rc` callback of
//!   `output_volume_monitor.h` cannot cross threads.
//! - The destruction of the backend is a job on the worker. It does not block
//!   the monitor's destructor. Tests wait for it through a channel that the fake
//!   backend sends on.

use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use chrome_browser_s37::output_volume_monitor::{OutputVolumeMonitor, OutputVolumeState};
use chromium_base::task::TaskQueue;

/// `ttc::OutputVolumeMonitor::StateChangedCallback`, for callers that run on any thread.
pub type StateChangedCallback = Arc<dyn Fn(&OutputVolumeState) + Send + Sync>;

/// `AsyncOutputVolumeMonitor::StateCallback`: may be called from any thread.
pub type StateCallback = Arc<dyn Fn(Option<OutputVolumeState>) + Send + Sync>;

/// `AsyncOutputVolumeMonitor::Backend`. Constructed and destroyed on the worker.
pub trait Backend {}

/// `AsyncOutputVolumeMonitor::BackendFactory`. Runs on the worker.
pub type BackendFactory = Box<dyn FnOnce(StateCallback) -> Box<dyn Backend> + Send>;

/// A job of the worker. It gets the backend that the worker holds.
type Job = Box<dyn FnOnce(&mut Option<Box<dyn Backend>>) + Send>;

/// The state that the creating sequence owns.
struct MainState {
    callback: StateChangedCallback,
    last_state: Option<OutputVolumeState>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `AsyncOutputVolumeMonitor::OnStateUpdated(state)`. Notifies only changes.
/// The callback runs after the lock is released.
fn on_state_updated(shared: &Mutex<MainState>, state: Option<OutputVolumeState>) {
    let notify = {
        let mut main = lock(shared);
        match state {
            None => {
                main.last_state = None;
                None
            }
            Some(new) if main.last_state == Some(new) => None,
            Some(new) => {
                main.last_state = Some(new);
                Some((Arc::clone(&main.callback), new))
            }
        }
    };
    if let Some((callback, new)) = notify {
        callback(&new);
    }
}

/// `AsyncOutputVolumeMonitor`.
pub struct AsyncOutputVolumeMonitor {
    shared: Arc<Mutex<MainState>>,
    /// The jobs for the worker. Taken on drop, so that the worker ends after the
    /// destruction job.
    worker: Option<mpsc::Sender<Job>>,
}

impl AsyncOutputVolumeMonitor {
    /// `AsyncOutputVolumeMonitor(callback, backend_factory)`. The updates are posted
    /// to `task_queue`, which is the current sequence of the monitor.
    pub fn new(
        task_queue: &TaskQueue,
        callback: StateChangedCallback,
        backend_factory: BackendFactory,
    ) -> Self {
        let shared = Arc::new(Mutex::new(MainState {
            callback,
            last_state: None,
        }));

        // The posted closure holds only a `Weak` reference, as `weak_factory_` does.
        let poster = task_queue.remote_poster();
        let weak = Arc::downgrade(&shared);
        let on_state: StateCallback = Arc::new(move |state| {
            let weak = weak.clone();
            poster.post(move || {
                if let Some(shared) = weak.upgrade() {
                    on_state_updated(&shared, state);
                }
            });
        });

        let (worker, jobs) = mpsc::channel::<Job>();
        thread::spawn(move || {
            let mut holder: Option<Box<dyn Backend>> = None;
            while let Ok(job) = jobs.recv() {
                job(&mut holder);
            }
        });

        // `holder_.emplace(...)`: the backend is created on the worker.
        let _ = worker.send(Box::new(move |holder: &mut Option<Box<dyn Backend>>| {
            *holder = Some(backend_factory(on_state));
        }));

        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// The jobs of the worker, for tests to wait for them.
    #[cfg(test)]
    fn worker_jobs(&self) -> Option<&mpsc::Sender<Job>> {
        self.worker.as_ref()
    }
}

impl Drop for AsyncOutputVolumeMonitor {
    /// The backend is destroyed on the worker, and the worker then ends.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.send(Box::new(|holder: &mut Option<Box<dyn Backend>>| {
                holder.take();
            }));
        }
    }
}

impl OutputVolumeMonitor for AsyncOutputVolumeMonitor {
    /// `GetState()`.
    fn get_state(&self) -> Option<OutputVolumeState> {
        lock(&self.shared).last_state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::thread::ThreadId;

    use chrome_browser_s37::output_volume_monitor::OutputVolumeMonitor;
    use chromium_base::task::TaskQueue;

    /// State that the fake backend shares with the test thread.
    #[derive(Default)]
    struct FakeBackendState {
        on_state: Option<StateCallback>,
        constructed_on_worker: bool,
    }

    /// `FakeBackend`: records where it was constructed and destroyed.
    struct FakeBackend {
        destroyed: mpsc::Sender<bool>,
        main_thread: ThreadId,
    }

    impl Backend for FakeBackend {}

    impl Drop for FakeBackend {
        fn drop(&mut self) {
            let on_worker = thread::current().id() != self.main_thread;
            let _ = self.destroyed.send(on_worker);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        main_thread: ThreadId,
        state: Arc<Mutex<FakeBackendState>>,
        events: Arc<Mutex<Vec<OutputVolumeState>>>,
        destroyed_rx: mpsc::Receiver<bool>,
        destroyed_tx: mpsc::Sender<bool>,
    }

    impl Fixture {
        fn new() -> Self {
            let (destroyed_tx, destroyed_rx) = mpsc::channel();
            Self {
                queue: TaskQueue::default(),
                main_thread: thread::current().id(),
                state: Arc::new(Mutex::new(FakeBackendState::default())),
                events: Arc::new(Mutex::new(Vec::new())),
                destroyed_rx,
                destroyed_tx,
            }
        }

        fn create_monitor(&self) -> AsyncOutputVolumeMonitor {
            let state = Arc::clone(&self.state);
            let destroyed = self.destroyed_tx.clone();
            let main_thread = self.main_thread;
            let factory: BackendFactory = Box::new(move |on_state: StateCallback| {
                let on_worker = thread::current().id() != main_thread;
                {
                    let mut guard = lock(&state);
                    guard.constructed_on_worker = on_worker;
                    guard.on_state = Some(on_state);
                }
                Box::new(FakeBackend {
                    destroyed,
                    main_thread,
                })
            });

            let events = Arc::clone(&self.events);
            let main_thread = self.main_thread;
            let callback: StateChangedCallback = Arc::new(move |state| {
                assert_eq!(thread::current().id(), main_thread);
                lock(&events).push(*state);
            });
            AsyncOutputVolumeMonitor::new(&self.queue, callback, factory)
        }

        /// Waits until the worker ran the jobs queued so far, then runs the posted
        /// updates on the test thread.
        fn flush(&self, monitor: &AsyncOutputVolumeMonitor) {
            if let Some(worker) = monitor.worker_jobs() {
                let (done_tx, done_rx) = mpsc::channel::<()>();
                let _ = worker.send(Box::new(move |_: &mut Option<Box<dyn Backend>>| {
                    let _ = done_tx.send(());
                }));
                let _ = done_rx.recv();
            }
            self.queue.run_until_idle();
        }

        /// `Emit`: calls the state callback that the backend holds. This may run
        /// on any thread.
        fn emit(&self, state: Option<OutputVolumeState>) {
            let callback = lock(&self.state).on_state.clone();
            let Some(callback) = callback else {
                panic!("the backend was constructed");
            };
            callback(state);
        }

        fn events(&self) -> Vec<OutputVolumeState> {
            lock(&self.events).clone()
        }
    }

    fn audible() -> OutputVolumeState {
        OutputVolumeState {
            muted: false,
            level: Some(0.5),
        }
    }

    fn muted() -> OutputVolumeState {
        OutputVolumeState {
            muted: true,
            level: Some(0.5),
        }
    }

    #[test]
    fn runs_backend_lifecycle_on_worker_sequence() {
        let fixture = Fixture::new();
        let monitor = fixture.create_monitor();
        assert_eq!(monitor.get_state(), None);
        fixture.flush(&monitor);
        assert!(lock(&fixture.state).constructed_on_worker);

        // The backend is destroyed on the worker.
        drop(monitor);
        assert_eq!(fixture.destroyed_rx.recv(), Ok(true));
    }

    #[test]
    fn forwards_and_deduplicates_updates() {
        let fixture = Fixture::new();
        let monitor = fixture.create_monitor();
        fixture.flush(&monitor);

        fixture.emit(Some(audible()));
        fixture.emit(Some(audible()));
        fixture.emit(Some(muted()));
        fixture.flush(&monitor);

        assert_eq!(monitor.get_state(), Some(muted()));
        assert_eq!(fixture.events(), vec![audible(), muted()]);
    }

    #[test]
    fn unknown_state_clears_cache_without_notifying() {
        let fixture = Fixture::new();
        let monitor = fixture.create_monitor();
        fixture.flush(&monitor);

        fixture.emit(Some(audible()));
        fixture.flush(&monitor);
        assert_eq!(monitor.get_state(), Some(audible()));

        fixture.emit(None);
        fixture.flush(&monitor);
        assert_eq!(monitor.get_state(), None);
        assert_eq!(fixture.events(), vec![audible()]);

        // Reporting the prior volume again after an unknown state notifies again.
        fixture.emit(Some(audible()));
        fixture.flush(&monitor);
        assert_eq!(monitor.get_state(), Some(audible()));
        assert_eq!(fixture.events(), vec![audible(), audible()]);
    }

    #[test]
    fn drops_updates_posted_after_destruction() {
        let fixture = Fixture::new();
        let monitor = fixture.create_monitor();
        fixture.flush(&monitor);

        drop(monitor);
        let destroyed = fixture.destroyed_rx.recv();
        assert_eq!(destroyed, Ok(true));

        fixture.emit(Some(OutputVolumeState {
            muted: true,
            level: Some(0.2),
        }));
        fixture.queue.run_until_idle();
        assert!(fixture.events().is_empty());
    }
}
