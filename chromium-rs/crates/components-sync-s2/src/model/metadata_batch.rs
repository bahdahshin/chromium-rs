// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/metadata_batch.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;

/// `EntityMetadataMap`: the storage keys and the metadata of each entity, in the
/// order of the keys.
pub type EntityMetadataMap = BTreeMap<String, Box<EntityMetadata>>;

/// `MetadataBatch`: the sync metadata that a service passes to its processor.
#[derive(Default)]
pub struct MetadataBatch {
    metadata_map: EntityMetadataMap,
    state: DataTypeState,
}

impl MetadataBatch {
    /// Read-only access to the whole metadata map.
    pub fn get_all_metadata(&self) -> &EntityMetadataMap {
        &self.metadata_map
    }

    /// Takes the whole metadata map. The batch is left with an empty map. The
    /// caller usually swaps the protos out of the map.
    pub fn take_all_metadata(&mut self) -> EntityMetadataMap {
        std::mem::take(&mut self.metadata_map)
    }

    /// Adds `metadata` for `storage_key`. As `std::map::insert` does, an entry
    /// that is already there is kept, and the new metadata is dropped.
    pub fn add_metadata(&mut self, storage_key: &str, metadata: Box<EntityMetadata>) {
        self.metadata_map
            .entry(storage_key.to_string())
            .or_insert(metadata);
    }

    /// The `DataTypeState` of this batch.
    pub fn get_data_type_state(&self) -> &DataTypeState {
        &self.state
    }

    /// Sets the `DataTypeState` of this batch.
    pub fn set_data_type_state(&mut self, state: &DataTypeState) {
        self.state = state.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_metadata_for_a_key_is_kept() {
        let mut batch = MetadataBatch::default();
        let first = EntityMetadata {
            sequence_number: Some(1),
            ..Default::default()
        };
        let second = EntityMetadata {
            sequence_number: Some(2),
            ..Default::default()
        };
        batch.add_metadata("key", Box::new(first));
        batch.add_metadata("key", Box::new(second));
        let map = batch.get_all_metadata();
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("key").map(|m| m.sequence_number()), Some(1));
    }

    #[test]
    fn take_leaves_the_map_empty() {
        let mut batch = MetadataBatch::default();
        batch.add_metadata("a", Box::new(EntityMetadata::default()));
        let taken = batch.take_all_metadata();
        assert_eq!(taken.len(), 1);
        assert!(batch.get_all_metadata().is_empty());
    }

    #[test]
    fn data_type_state_is_copied() {
        let mut batch = MetadataBatch::default();
        let state = DataTypeState {
            cache_guid: Some("guid".to_string()),
            ..Default::default()
        };
        batch.set_data_type_state(&state);
        assert_eq!(batch.get_data_type_state().cache_guid(), "guid");
    }
}
