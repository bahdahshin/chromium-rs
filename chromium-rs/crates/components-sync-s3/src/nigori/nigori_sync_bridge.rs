// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_sync_bridge.h`.

use components_sync_s2::model::model_error::ModelError;

/// `NigoriSyncBridge`: applies the sync changes to the Nigori model.
pub trait NigoriSyncBridge {
    /// `EntityData`: the entity that the bridge reads and writes. The class is
    /// not in any crate yet, so the caller names it.
    type EntityData;

    /// `MergeFullSyncData`: the initial merge of the local and the sync data.
    fn merge_full_sync_data(&mut self, data: Option<Self::EntityData>) -> Option<ModelError>;

    /// `ApplyIncrementalSyncChanges`: applies the changes from the server.
    fn apply_incremental_sync_changes(
        &mut self,
        data: Option<Self::EntityData>,
    ) -> Option<ModelError>;

    /// `GetDataForCommit`: the Nigori data to commit.
    fn get_data_for_commit(&mut self) -> Option<Box<Self::EntityData>>;

    /// `GetDataForDebugging`: the Nigori data for chrome://sync-internals.
    fn get_data_for_debugging(&mut self) -> Option<Box<Self::EntityData>>;

    /// `ApplyDisableSyncChanges`: sync is disabled, so all data and metadata
    /// are deleted.
    fn apply_disable_sync_changes(&mut self);
}
