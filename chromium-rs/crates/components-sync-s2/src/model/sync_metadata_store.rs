// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/sync_metadata_store.h`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use components_sync_base_2::DataType;

/// `SyncMetadataStore`: the interface that data types implement to persist sync
/// metadata. That is the per-entity metadata and the `DataTypeState` of each
/// type. The data types share [`SyncMetadataStoreChangeList`] with it.
///
/// Each method returns true on success.
///
/// [`SyncMetadataStoreChangeList`]: super::sync_metadata_store_change_list::SyncMetadataStoreChangeList
pub trait SyncMetadataStore {
    /// Updates the metadata row of `data_type` for the entity `storage_key`.
    fn update_entity_metadata(
        &mut self,
        data_type: DataType,
        storage_key: &str,
        metadata: &EntityMetadata,
    ) -> bool;

    /// Removes the metadata row of `data_type` for the entity `storage_key`.
    fn clear_entity_metadata(&mut self, data_type: DataType, storage_key: &str) -> bool;

    /// Updates the `DataTypeState` of `data_type`.
    fn update_data_type_state(
        &mut self,
        data_type: DataType,
        data_type_state: &DataTypeState,
    ) -> bool;

    /// Clears the `DataTypeState` of `data_type`.
    fn clear_data_type_state(&mut self, data_type: DataType) -> bool;
}
