// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_user_events/user_event_data_type_controller.h` and `.cc`:
//! the data type controller of `USER_EVENTS`.

use std::ops::Deref;
use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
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
/// The observer is not registered by this class: the embedder forwards
/// `OnStateChanged()` to [`UserEventDataTypeController::on_state_changed`].
pub struct UserEventDataTypeController<P: ?Sized> {
    controller: DataTypeController<P>,
    /// `sync_service_`. It must not be null and must outlive this object.
    sync_service: Rc<dyn SyncService>,
}

impl<P: ?Sized + 'static> UserEventDataTypeController<P> {
    /// `UserEventDataTypeController(sync_service, delegate_for_full_sync_mode,
    /// delegate_for_transport_mode)`.
    pub fn new(
        sync_service: Rc<dyn SyncService>,
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: DelegateRef<P>,
    ) -> Self {
        Self {
            controller: DataTypeController::new(
                DataType::UserEvents,
                delegate_for_full_sync_mode,
                Some(delegate_for_transport_mode),
                None,
            ),
            sync_service,
        }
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
            .get_user_settings()
            .is_using_explicit_passphrase()
        {
            PreconditionState::MustStopAndClearData
        } else {
            PreconditionState::PreconditionsMet
        }
    }

    /// `OnStateChanged(sync)`: the precondition of the data type may have
    /// changed. The observer hands out the service only by shared reference,
    /// so the embedder passes it here mutably.
    pub fn on_state_changed(&self, sync: &mut dyn SyncService) {
        sync.data_type_precondition_changed(self.controller.data_type());
    }

    /// `OnSyncShutdown(sync)`: nothing to do, as `this` is destroyed soon.
    pub fn on_sync_shutdown(&self) {}
}

impl<P: ?Sized + 'static> Deref for UserEventDataTypeController<P> {
    type Target = DataTypeController<P>;

    fn deref(&self) -> &DataTypeController<P> {
        &self.controller
    }
}
