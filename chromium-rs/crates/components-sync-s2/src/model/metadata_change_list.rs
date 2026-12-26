// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/metadata_change_list.h`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;

/// `MetadataChangeList`: how the processor and the service tell each other
/// about metadata. It records the changes to the global and per-entity metadata,
/// so that they can be passed to the storage of the data type. If there are
/// several updates or clears of the same record, the last one wins.
pub trait MetadataChangeList {
    /// Requests that the `DataTypeState` is updated in the storage.
    fn update_data_type_state(&mut self, data_type_state: &DataTypeState);

    /// Requests that the `DataTypeState` is cleared from the storage.
    fn clear_data_type_state(&mut self);

    /// Requests that a metadata entry is updated in the storage. The update can
    /// hold a deleted entry, when `metadata.is_deleted()` is true. That is not
    /// the same as clearing the entry, which is [`MetadataChangeList::clear_metadata`].
    fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata);

    /// Requests that a metadata entry is cleared from the storage.
    fn clear_metadata(&mut self, storage_key: &str);

    /// Moves all the accumulated changes into `other`, and leaves this list empty.
    /// Not all implementations support this.
    fn transfer_changes_to(&mut self, other: &mut dyn MetadataChangeList);

    /// Drops all the accumulated changes. Not all implementations support this.
    fn drop_all_changes(&mut self);
}
