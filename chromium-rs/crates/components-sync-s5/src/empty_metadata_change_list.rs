// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/empty_metadata_change_list.h` and `.cc`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;

use components_sync_s2::model::metadata_change_list::MetadataChangeList;

/// `EmptyMetadataChangeList`: a [`MetadataChangeList`] that does not store
/// anything. Every call is accepted and ignored.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EmptyMetadataChangeList;

impl EmptyMetadataChangeList {
    /// `EmptyMetadataChangeList()`.
    pub fn new() -> Self {
        Self
    }
}

impl MetadataChangeList for EmptyMetadataChangeList {
    fn update_data_type_state(&mut self, _data_type_state: &DataTypeState) {}

    fn clear_data_type_state(&mut self) {}

    fn update_metadata(&mut self, _storage_key: &str, _metadata: &EntityMetadata) {}

    fn clear_metadata(&mut self, _storage_key: &str) {}

    fn transfer_changes_to(&mut self, _other: &mut dyn MetadataChangeList) {}

    fn drop_all_changes(&mut self) {}
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
    use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;

    use super::*;

    #[test]
    fn accepts_and_ignores_every_change() {
        let mut list = EmptyMetadataChangeList::new();
        let state = DataTypeState::default();
        let metadata = EntityMetadata::default();
        list.update_data_type_state(&state);
        list.clear_data_type_state();
        list.update_metadata("key", &metadata);
        list.clear_metadata("key");
        let mut other = EmptyMetadataChangeList::new();
        list.transfer_changes_to(&mut other);
        list.drop_all_changes();
    }
}
