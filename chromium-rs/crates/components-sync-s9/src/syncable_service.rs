// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/syncable_service.h` and `.cc`.

use std::rc::{Rc, Weak};

use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::deletion_origin::Location;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::model::sync_data::SyncDataList;

use crate::sync_change::SyncChangeList;
use crate::sync_change_processor::SyncChangeProcessor;

/// `SyncableService::StartSyncFlare`: a callback that asks the sync service to
/// start a data type.
pub type StartSyncFlare = Rc<dyn Fn(DataType)>;

/// `SyncableService`: the interface of a service that syncs one or more data
/// types with the sync engine. The methods without a default are pure virtual
/// in C++.
pub trait SyncableService {
    /// `WaitUntilReadyToSync`. Calls `done` once the service can sync.
    fn wait_until_ready_to_sync(&mut self, done: Box<dyn FnOnce()>);

    /// `WillStartInitialSync`. Does nothing by default.
    fn will_start_initial_sync(&mut self) {}

    /// `MergeDataAndStartSyncing`. Returns the error, or `None` on success.
    fn merge_data_and_start_syncing(
        &mut self,
        data_type: DataType,
        initial_sync_data: &SyncDataList,
        sync_processor: Box<dyn SyncChangeProcessor>,
    ) -> Option<ModelError>;

    /// `StopSyncing`.
    fn stop_syncing(&mut self, data_type: DataType);

    /// `OnBrowserShutdown`. Stops syncing by default.
    fn on_browser_shutdown(&mut self, data_type: DataType) {
        self.stop_syncing(data_type);
    }

    /// `StayStoppedAndMaybeClearData`. Does nothing by default.
    fn stay_stopped_and_maybe_clear_data(&mut self, _data_type: DataType) {}

    /// `ProcessSyncChanges`. Returns the error, or `None` on success.
    fn process_sync_changes(
        &mut self,
        from_here: Location,
        change_list: &SyncChangeList,
    ) -> Option<ModelError>;

    /// `GetClientTag`.
    fn get_client_tag(&self, entity_data: &EntityData) -> String;

    /// `SupportsGetClientTag`. True by default.
    fn supports_get_client_tag(&self) -> bool {
        true
    }
}

/// `SyncableService::AsWeakPtr`. The service is shared through an `Rc`, so the
/// weak pointer is a `Weak`.
pub fn as_weak_ptr<T: SyncableService + ?Sized>(this: &Rc<T>) -> Weak<T> {
    Rc::downgrade(this)
}
