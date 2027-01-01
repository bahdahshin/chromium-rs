// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `sync_startup_tracker.rs`. They port
//! `chrome/browser/sync/sync_startup_tracker_unittest.cc`.
//!
//! `TestSyncService` becomes [`FakeSyncService`], which has the same rules for
//! the four calls of the tracker: a service can start when it has sync consent
//! and no disable reason, the transport state is `Disabled` while a disable
//! reason is set, and `Paused` while there is a persistent auth error.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::sync_startup_tracker::{
    ServiceStartupState, SyncServiceStartupSource, SyncStartupObserver, SyncStartupTracker,
    TransportState,
};

/// `TestSyncService`: the state that the tests set.
struct FakeSyncService {
    has_sync_consent: Cell<bool>,
    not_signed_in: Cell<bool>,
    unrecoverable_error: Cell<bool>,
    has_persistent_auth_error: Cell<bool>,
    max_transport_state: Cell<TransportState>,
    observers: RefCell<Vec<Weak<dyn SyncStartupObserver>>>,
}

impl FakeSyncService {
    /// `TestSyncService()`: signed in with a sign-in account, but without sync
    /// consent.
    fn new() -> Self {
        Self {
            has_sync_consent: Cell::new(false),
            not_signed_in: Cell::new(false),
            unrecoverable_error: Cell::new(false),
            has_persistent_auth_error: Cell::new(false),
            max_transport_state: Cell::new(TransportState::Active),
            observers: RefCell::new(Vec::new()),
        }
    }

    /// `SetSignedIn(ConsentLevel::kSync)` and `SetSignedIn(ConsentLevel::kSignin)`.
    fn set_signed_in(&self, sync_consent: bool) {
        self.not_signed_in.set(false);
        self.has_sync_consent.set(sync_consent);
    }

    fn set_signed_out(&self) {
        self.has_sync_consent.set(false);
        self.has_persistent_auth_error.set(false);
        self.not_signed_in.set(true);
    }

    fn set_persistent_auth_error(&self) {
        assert!(!self.not_signed_in.get(), "the account must be signed in");
        self.has_persistent_auth_error.set(true);
    }

    fn set_has_unrecoverable_error(&self, has_error: bool) {
        self.unrecoverable_error.set(has_error);
    }

    fn set_max_transport_state(&self, state: TransportState) {
        assert_ne!(state, TransportState::Disabled);
        assert_ne!(state, TransportState::Paused);
        self.max_transport_state.set(state);
    }

    /// `SetMaxTransportState(INITIALIZING)` with a signed-in sync account.
    fn set_non_initialized(&self) {
        self.set_signed_in(true);
        self.set_max_transport_state(TransportState::Initializing);
    }

    fn has_disable_reason(&self) -> bool {
        self.not_signed_in.get() || self.unrecoverable_error.get()
    }
}

impl SyncServiceStartupSource for FakeSyncService {
    fn can_sync_feature_start(&self) -> bool {
        self.has_sync_consent.get() && !self.has_disable_reason()
    }

    fn has_unrecoverable_error(&self) -> bool {
        self.unrecoverable_error.get()
    }

    fn get_transport_state(&self) -> TransportState {
        if self.has_disable_reason() {
            return TransportState::Disabled;
        }
        if self.has_persistent_auth_error.get() {
            return TransportState::Paused;
        }
        self.max_transport_state.get()
    }

    fn is_engine_initialized(&self) -> bool {
        matches!(
            self.get_transport_state(),
            TransportState::PendingDesiredConfiguration
                | TransportState::Configuring
                | TransportState::Active
        )
    }

    fn add_observer(&self, observer: Weak<dyn SyncStartupObserver>) {
        self.observers.borrow_mut().push(observer);
    }

    fn remove_observer(&self, observer: &Weak<dyn SyncStartupObserver>) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Weak::ptr_eq(registered, observer));
    }
}

struct Fixture {
    queue: TaskQueue,
    service: Rc<FakeSyncService>,
    /// What the `MockCallback` received, in order.
    events: Rc<RefCell<Vec<ServiceStartupState>>>,
}

fn fixture() -> Fixture {
    Fixture {
        queue: TaskQueue::default(),
        service: Rc::new(FakeSyncService::new()),
        events: Rc::new(RefCell::new(Vec::new())),
    }
}

impl Fixture {
    /// `SyncStartupTracker tracker(&sync_service_, callback_.Get())`.
    fn start_tracker(&self) -> Rc<SyncStartupTracker> {
        let events = Rc::clone(&self.events);
        let source: Rc<dyn SyncServiceStartupSource> = self.service.clone();
        SyncStartupTracker::new(
            self.queue.clone(),
            source,
            Box::new(move |state| events.borrow_mut().push(state)),
        )
    }
}

#[test]
fn sync_already_initialized() {
    let fx = fixture();
    fx.service.set_signed_in(true);
    fx.service.set_max_transport_state(TransportState::Active);
    let _tracker = fx.start_tracker();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Complete]);
}

#[test]
fn sync_not_signed_in() {
    // A service that is not logged in gives a startup error.
    let fx = fixture();
    fx.service.set_signed_out();
    let _tracker = fx.start_tracker();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Error]);
}

#[test]
fn sync_auth_error() {
    // A persistent auth error gives a startup error.
    let fx = fixture();
    fx.service.set_persistent_auth_error();
    let _tracker = fx.start_tracker();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Error]);
}

#[test]
fn sync_delayed_initialization() {
    // A non-initialized service gives no callbacks to the observer.
    let fx = fixture();
    fx.service.set_non_initialized();
    let tracker = fx.start_tracker();
    assert!(fx.events.borrow().is_empty());

    // Now the service is initialized.
    fx.service.set_max_transport_state(TransportState::Active);
    tracker.on_state_changed();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Complete]);
}

#[test]
fn sync_delayed_auth_error() {
    // A non-initialized service gives no callbacks to the observer.
    let fx = fixture();
    fx.service.set_non_initialized();
    let tracker = fx.start_tracker();
    assert!(fx.events.borrow().is_empty());

    // Now the service has an auth error.
    fx.service.set_persistent_auth_error();
    tracker.on_state_changed();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Error]);
}

#[test]
fn sync_delayed_unrecoverable_error() {
    // A non-initialized service gives no callbacks to the observer.
    let fx = fixture();
    fx.service.set_non_initialized();
    let tracker = fx.start_tracker();
    assert!(fx.events.borrow().is_empty());

    // Now the service has an unrecoverable error.
    fx.service.set_has_unrecoverable_error(true);
    tracker.on_state_changed();
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Error]);
}

#[test]
fn tracking_cancelled() {
    // A non-initialized service gives no callbacks to the observer.
    let fx = fixture();
    fx.service.set_non_initialized();
    let tracker = fx.start_tracker();
    assert!(fx.events.borrow().is_empty());

    // Now, cancel the tracker. Its timeout must not fire either.
    drop(tracker);
    fx.queue.fast_forward_by(TimeDelta::from_secs(30));
    assert!(fx.events.borrow().is_empty());
}

#[test]
fn sync_timed_out() {
    // A non-initialized service gives no callbacks to the observer.
    let fx = fixture();
    fx.service.set_non_initialized();
    let _tracker = fx.start_tracker();
    assert!(fx.events.borrow().is_empty());

    // Now, advance the timer past the 10 second timeout.
    fx.queue.fast_forward_by(TimeDelta::from_secs(30));
    assert_eq!(*fx.events.borrow(), [ServiceStartupState::Timeout]);
}
