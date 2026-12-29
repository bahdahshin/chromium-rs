// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls of `syncer::SyncService` that the two data type controllers make,
//! and the observer that they register with the service.
//!
//! The observer callbacks get a shared reference to the sync service, while
//! `SyncService::DataTypePreconditionChanged` needs a mutable one. So the
//! caller implements [`SyncServiceHandle`] with interior mutability, or by
//! posting the call to a task queue, and the observer calls it from its
//! callbacks.

use std::cell::Cell;
use std::rc::Rc;

use components_sync_base_2::DataType;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::SyncService;

/// The observer type that [`SyncServiceHandle::add_observer`] takes.
pub type ObserverRef = Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>;

/// The sync service as the controllers use it. The caller provides it.
pub trait SyncServiceHandle {
    /// `SyncService::AddObserver`.
    fn add_observer(&self, observer: ObserverRef);

    /// `SyncService::RemoveObserver`.
    fn remove_observer(&self, observer: &ObserverRef);

    /// `SyncService::DataTypePreconditionChanged`. The observer callbacks call
    /// this while the sync service notifies them, so the implementation must
    /// not need a borrow that the notification holds.
    fn data_type_precondition_changed(&self, data_type: DataType);

    /// `SyncService::GetUserSettings()->IsUsingExplicitPassphrase()`.
    fn is_using_explicit_passphrase(&self) -> bool;
}

/// The `SyncServiceObserver` of a controller. It asks the sync service to
/// re-evaluate the preconditions of its data type on every state change.
pub struct PreconditionObserver {
    data_type: DataType,
    sync_service: Rc<dyn SyncServiceHandle>,
    /// `ScopedObservation::IsObserving()`. Cleared by `OnSyncShutdown` when
    /// `forget_on_shutdown` is set.
    observing: Cell<bool>,
    /// Whether `OnSyncShutdown` ends the observation, as the contact info
    /// controller's `sync_service_observation_.Reset()` does. The wallet
    /// controller's `OnSyncShutdown` does nothing, so its observation goes on.
    forget_on_shutdown: bool,
}

impl PreconditionObserver {
    /// Creates an observer that is observing the service.
    pub fn new(
        data_type: DataType,
        sync_service: Rc<dyn SyncServiceHandle>,
        forget_on_shutdown: bool,
    ) -> Rc<Self> {
        Rc::new(Self {
            data_type,
            sync_service,
            observing: Cell::new(true),
            forget_on_shutdown,
        })
    }

    /// `ScopedObservation::IsObserving()`.
    pub fn is_observing(&self) -> bool {
        self.observing.get()
    }

    /// The body of `OnStateChanged`: `sync->DataTypePreconditionChanged(type())`.
    /// Once the observation is forgotten, the service's notifications do
    /// nothing, as they do in C++ after `ScopedObservation::Reset()`.
    fn precondition_changed(&self) {
        if !self.observing.get() {
            return;
        }
        self.sync_service
            .data_type_precondition_changed(self.data_type);
    }

    /// The body of `OnSyncShutdown`. The observation is forgotten here when it
    /// is set to be. The observer is not removed from the service during its
    /// own shutdown notification.
    fn sync_shutdown(&self) {
        if self.forget_on_shutdown {
            self.observing.set(false);
        }
    }
}

impl SyncServiceObserver for PreconditionObserver {
    type SyncService = dyn SyncService;

    /// `OnStateChanged(sync)`. The observer is only registered with the service
    /// of `sync_service`, so the service the callback names is that one.
    fn on_state_changed(&self, _sync: &dyn SyncService) {
        self.precondition_changed();
    }

    /// `OnSyncShutdown(sync)`.
    fn on_sync_shutdown(&self, _sync: &dyn SyncService) {
        self.sync_shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A sync service that records the data types whose preconditions changed.
    #[derive(Default)]
    struct RecordingSyncService {
        precondition_changes: RefCell<Vec<DataType>>,
    }

    impl SyncServiceHandle for RecordingSyncService {
        fn add_observer(&self, _observer: ObserverRef) {}

        fn remove_observer(&self, _observer: &ObserverRef) {}

        fn data_type_precondition_changed(&self, data_type: DataType) {
            self.precondition_changes.borrow_mut().push(data_type);
        }

        fn is_using_explicit_passphrase(&self) -> bool {
            false
        }
    }

    #[test]
    fn observer_asks_for_a_precondition_change_on_state_change() {
        let service = Rc::new(RecordingSyncService::default());
        let observer = PreconditionObserver::new(DataType::ContactInfo, service.clone(), true);
        observer.precondition_changed();
        assert_eq!(
            *service.precondition_changes.borrow(),
            vec![DataType::ContactInfo]
        );
    }

    #[test]
    fn forgotten_observation_does_not_ask_any_more() {
        let service = Rc::new(RecordingSyncService::default());
        let observer = PreconditionObserver::new(DataType::ContactInfo, service.clone(), true);
        observer.sync_shutdown();
        assert!(!observer.is_observing());
        observer.precondition_changed();
        assert!(service.precondition_changes.borrow().is_empty());
    }

    #[test]
    fn wallet_observation_goes_on_after_shutdown() {
        let service = Rc::new(RecordingSyncService::default());
        let observer =
            PreconditionObserver::new(DataType::AutofillWalletData, service.clone(), false);
        observer.sync_shutdown();
        assert!(observer.is_observing());
        observer.precondition_changed();
        assert_eq!(
            *service.precondition_changes.borrow(),
            vec![DataType::AutofillWalletData]
        );
    }
}
