// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_user_events/user_event_data_type_controller.h` and `.cc`:
//! the data type controller of `USER_EVENTS`.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::{Rc, Weak};

use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::SyncService;
use components_sync_s9::data_type_controller::{
    DataTypeController, DelegateRef, PreconditionContext, PreconditionState, StopCallback,
};

/// `syncer::UserEventDataTypeController`: a `DataTypeController` for
/// `USER_EVENTS`, which clears its data when it stops, and which must stop and
/// clear its data when the passphrase is explicit.
///
/// The C++ class derives from `DataTypeController` and observes the
/// `SyncService`. Here it holds a `DataTypeController` and dereferences to it.
/// [`UserEventDataTypeController::new`] registers an observer target with the
/// service, which holds only a `Weak` reference to this object. The observer
/// is removed when this object is dropped, as the C++ destructor does.
pub struct UserEventDataTypeController<P: ?Sized> {
    controller: DataTypeController<P>,
    /// `sync_service_`. It must not be null and must outlive this object.
    sync_service: Rc<RefCell<dyn SyncService>>,
    /// The observer that is registered with `sync_service`.
    observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
}

/// The observer that the service calls. It holds a `Weak` reference to the
/// controller, so the service does not keep the controller alive.
struct UserEventObserver<P: ?Sized> {
    controller: Weak<UserEventDataTypeController<P>>,
}

impl<P: ?Sized + 'static> SyncServiceObserver for UserEventObserver<P> {
    type SyncService = dyn SyncService;

    /// `OnStateChanged(sync)`.
    fn on_state_changed(&self, _sync: &dyn SyncService) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_state_changed();
        }
    }

    /// `OnSyncShutdown(sync)`.
    fn on_sync_shutdown(&self, _sync: &dyn SyncService) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_sync_shutdown();
        }
    }
}

impl<P: ?Sized + 'static> UserEventDataTypeController<P> {
    /// `UserEventDataTypeController(sync_service, delegate_for_full_sync_mode,
    /// delegate_for_transport_mode)`: adds the controller as an observer of
    /// `sync_service`.
    pub fn new(
        sync_service: Rc<RefCell<dyn SyncService>>,
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: DelegateRef<P>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>> =
                Rc::new(UserEventObserver {
                    controller: weak.clone(),
                });
            Self {
                controller: DataTypeController::new(
                    DataType::UserEvents,
                    delegate_for_full_sync_mode,
                    Some(delegate_for_transport_mode),
                    None,
                ),
                sync_service,
                observer,
            }
        });
        let observer = Rc::clone(&this.observer);
        this.sync_service.borrow_mut().add_observer(observer);
        this
    }

    /// `Stop(fate, callback)`. Special case: for `USER_EVENTS` all data is
    /// cleared even when Sync is stopped temporarily, so the fate is ignored.
    pub fn stop(&self, _fate: SyncStopMetadataFate, callback: StopCallback) {
        // The C++ DCHECK(CalledOnValidSequence()) is in DataTypeController::stop.
        self.controller
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
    }

    /// `GetPreconditionState(context)`: with an explicit passphrase the data
    /// must be stopped and cleared.
    pub fn get_precondition_state(&self, _context: &PreconditionContext) -> PreconditionState {
        if self
            .sync_service
            .borrow()
            .get_user_settings()
            .is_using_explicit_passphrase()
        {
            PreconditionState::MustStopAndClearData
        } else {
            PreconditionState::PreconditionsMet
        }
    }

    /// `OnStateChanged(sync)`: `sync->DataTypePreconditionChanged(type())`.
    fn on_state_changed(&self) {
        self.sync_service
            .borrow_mut()
            .data_type_precondition_changed(self.controller.data_type());
    }

    /// `OnSyncShutdown(sync)`: nothing to do, as `this` is destroyed soon.
    fn on_sync_shutdown(&self) {}
}

impl<P: ?Sized> Drop for UserEventDataTypeController<P> {
    /// `~UserEventDataTypeController()`: `sync_service_->RemoveObserver(this)`.
    fn drop(&mut self) {
        self.sync_service
            .borrow_mut()
            .remove_observer(&self.observer);
    }
}

impl<P: ?Sized + 'static> Deref for UserEventDataTypeController<P> {
    type Target = DataTypeController<P>;

    fn deref(&self) -> &DataTypeController<P> {
        &self.controller
    }
}

#[cfg(test)]
mod tests;
