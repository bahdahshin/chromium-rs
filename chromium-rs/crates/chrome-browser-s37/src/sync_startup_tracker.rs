// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync/sync_startup_tracker.{h,cc}`.
//!
//! `SyncStartupTracker` waits for `SyncService` to finish starting, or to fail,
//! and then runs its callback once. The class makes four calls on the service,
//! and registers itself as an observer. Those are the [`SyncServiceStartupSource`]
//! trait. The timeout is a task on the `chromium_base` task queue.
//!
//! The C++ `g_wait_timeout` is one per process. Here it is a `static` with a
//! `Mutex`, because `TimeDelta` can be held in one.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Mutex;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
pub use components_sync_s6::service::sync_service::TransportState;

/// `SyncStartupTracker::ServiceStartupState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStartupState {
    /// Sync backend is still starting up.
    Pending,
    /// An error has been detected that prevents the sync backend from starting
    /// up.
    Error,
    /// Sync startup has completed (i.e. `SyncService::IsEngineInitialized()`
    /// returns true).
    Complete,
    /// Sync startup is taking too long. This can only be obtained when waiting
    /// for startup via `SyncStartupTracker`.
    Timeout,
}

/// `SyncStartupStateChangedCallback`: runs once, with the final state.
pub type SyncStartupStateChangedCallback = Box<dyn FnOnce(ServiceStartupState)>;

/// The calls that `SyncStartupTracker` makes on a `syncer::SyncService`, and the
/// observer registration of `ScopedObservation`.
pub trait SyncServiceStartupSource {
    /// `SyncService::CanSyncFeatureStart()`.
    fn can_sync_feature_start(&self) -> bool;
    /// `SyncService::HasUnrecoverableError()`.
    fn has_unrecoverable_error(&self) -> bool;
    /// `SyncService::GetTransportState()`.
    fn get_transport_state(&self) -> TransportState;
    /// `SyncService::IsEngineInitialized()`.
    fn is_engine_initialized(&self) -> bool;
    /// `ScopedObservation::Observe()`: `observer` gets the state changes and the
    /// shutdown of the service, until it is removed.
    fn add_observer(&self, observer: Weak<dyn SyncStartupObserver>);
    /// `ScopedObservation::Reset()`: removes `observer`.
    fn remove_observer(&self, observer: &Weak<dyn SyncStartupObserver>);
}

/// `syncer::SyncServiceObserver`, as `SyncStartupTracker` implements it.
pub trait SyncStartupObserver {
    /// `OnStateChanged(sync)`.
    fn on_state_changed(&self);
    /// `OnSyncShutdown(sync)`.
    fn on_sync_shutdown(&self);
}

/// `g_wait_timeout`: how long startup may take. `None` means no timeout.
static WAIT_TIMEOUT: Mutex<Option<TimeDelta>> = Mutex::new(Some(TimeDelta::from_secs(10)));

fn current_wait_timeout() -> Option<TimeDelta> {
    // A poisoned lock still holds a valid value, so the value is used.
    *WAIT_TIMEOUT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `testing::ScopedSyncStartupTimeoutOverride`: sets the timeout until dropped.
/// `None` makes the trackers not report timeouts.
pub struct ScopedSyncStartupTimeoutOverride {
    old_wait_timeout: Option<TimeDelta>,
}

impl ScopedSyncStartupTimeoutOverride {
    pub fn new(wait_timeout: Option<TimeDelta>) -> Self {
        let mut guard = WAIT_TIMEOUT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let old_wait_timeout = *guard;
        *guard = wait_timeout;
        Self { old_wait_timeout }
    }
}

impl Drop for ScopedSyncStartupTimeoutOverride {
    fn drop(&mut self) {
        let mut guard = WAIT_TIMEOUT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = self.old_wait_timeout;
    }
}

/// `SyncStartupTracker`.
pub struct SyncStartupTracker {
    queue: TaskQueue,
    self_weak: Weak<Self>,
    /// The observed service. `None` once the observation is reset.
    observation: RefCell<Option<Rc<dyn SyncServiceStartupSource>>>,
    timeout_waiter: Cell<Option<TaskId>>,
    is_timed_out: Cell<bool>,
    callback: RefCell<Option<SyncStartupStateChangedCallback>>,
}

impl SyncStartupTracker {
    /// `SyncStartupTracker(sync_service, callback)`: starts observing
    /// `sync_service`, and runs `callback` when its startup completes or fails.
    /// Timeouts are posted to `queue`. If the tracker is dropped before
    /// `callback` runs, the callback is dropped without running.
    pub fn new(
        queue: TaskQueue,
        sync_service: Rc<dyn SyncServiceStartupSource>,
        callback: SyncStartupStateChangedCallback,
    ) -> Rc<Self> {
        let tracker = Rc::new_cyclic(|weak| Self {
            queue,
            self_weak: weak.clone(),
            observation: RefCell::new(Some(Rc::clone(&sync_service))),
            timeout_waiter: Cell::new(None),
            is_timed_out: Cell::new(false),
            callback: RefCell::new(Some(callback)),
        });
        sync_service.add_observer(tracker.observer());

        if let Some(timeout) = current_wait_timeout() {
            let weak = Rc::downgrade(&tracker);
            let id = tracker.queue.post_delayed(timeout, move || {
                if let Some(tracker) = weak.upgrade() {
                    tracker.on_startup_timeout();
                }
            });
            tracker.timeout_waiter.set(Some(id));
        }

        tracker.check_service_state();
        tracker
    }

    /// `GetServiceStartupState(sync_service)`: the state of the service.
    ///
    /// `None` stands for a missing service, which is a startup error, as in the
    /// C++.
    ///
    /// # Panics
    ///
    /// Panics when the service has an unrecoverable error while it can still
    /// start, and when the engine is not initialized in an active transport
    /// state (the CHECKs of the C++). Also panics for the disabled transport
    /// state (NOTREACHED in the C++).
    pub fn get_service_startup_state(
        sync_service: Option<&dyn SyncServiceStartupSource>,
    ) -> ServiceStartupState {
        // If no service exists or it can't be started, treat as a startup error.
        let Some(sync_service) = sync_service else {
            return ServiceStartupState::Error;
        };
        if !sync_service.can_sync_feature_start() {
            return ServiceStartupState::Error;
        }

        // Unrecoverable errors return false for CanSyncFeatureStart(), handled above.
        assert!(
            !sync_service.has_unrecoverable_error(),
            "an unrecoverable error must stop the feature from starting"
        );

        match sync_service.get_transport_state() {
            TransportState::Disabled => {
                unreachable!("NOTREACHED: the transport state is DISABLED")
            }
            TransportState::StartDeferred | TransportState::Initializing => {
                // No error detected yet, but the sync engine hasn't started up
                // yet, so we're in the pending state.
                ServiceStartupState::Pending
            }
            // Persistent auth errors lead to sync pausing.
            TransportState::Paused => ServiceStartupState::Error,
            TransportState::PendingDesiredConfiguration
            | TransportState::Configuring
            | TransportState::Active => {
                assert!(
                    sync_service.is_engine_initialized(),
                    "an active transport state needs an initialized engine"
                );
                ServiceStartupState::Complete
            }
        }
    }

    fn observer(&self) -> Weak<dyn SyncStartupObserver> {
        self.self_weak.clone()
    }

    /// Checks the service state, and runs the callback once the state is final.
    /// Runs it after the observation is reset, so that the callback may drop
    /// the tracker.
    fn check_service_state(&self) {
        let source = self.observation.borrow().clone();
        let mut state = Self::get_service_startup_state(source.as_deref());
        if state == ServiceStartupState::Pending {
            if self.is_timed_out.get() {
                state = ServiceStartupState::Timeout;
            } else {
                // Still waiting for sync to finish starting up.
                return;
            }
        }

        self.stop_timeout_waiter();
        self.reset_observation();

        // The C++ CHECKs that the callback is still there. It is taken out here,
        // so the callback can only run once.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(state);
        }
    }

    fn on_startup_timeout(&self) {
        self.is_timed_out.set(true);
        self.check_service_state();
    }

    fn stop_timeout_waiter(&self) {
        if let Some(id) = self.timeout_waiter.take() {
            self.queue.cancel(id);
        }
    }

    /// `ScopedObservation::Reset()`.
    fn reset_observation(&self) {
        let source = self.observation.borrow_mut().take();
        if let Some(source) = source {
            source.remove_observer(&self.observer());
        }
    }
}

impl SyncStartupObserver for SyncStartupTracker {
    fn on_state_changed(&self) {
        if self.observation.borrow().is_none() {
            // The observation is reset, so the C++ would not be called.
            return;
        }
        self.check_service_state();
    }

    fn on_sync_shutdown(&self) {
        self.reset_observation();
    }
}

impl Drop for SyncStartupTracker {
    fn drop(&mut self) {
        // The timer stops and the observation is removed, as in the C++ members.
        if let Some(id) = self.timeout_waiter.take() {
            self.queue.cancel(id);
        }
        let source = self.observation.borrow_mut().take();
        if let Some(source) = source {
            source.remove_observer(&self.observer());
        }
    }
}
