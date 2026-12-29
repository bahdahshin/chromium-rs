// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/in_memory_metadata_change_list.h` and `.cc`.
//!
//! The change list is the default of `DataTypeSyncBridge::CreateMetadataChangeList`,
//! so it is ported here. Its changes are kept in memory until they are
//! transferred to another change list or dropped.
//!
//! The C++ destructor `CHECK`s that there are no changes, unless the change list
//! was made with `allow_changes_on_destruction`. The Rust `Drop` does the same
//! with `assert!`.

use std::collections::BTreeMap;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;

/// `ChangeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangeType {
    Update,
    Clear,
}

/// `MetadataChange`: a change to the metadata of one entity.
#[derive(Clone, Debug, PartialEq)]
struct MetadataChange {
    change_type: ChangeType,
    metadata: EntityMetadata,
}

/// `DataTypeStateChange`: a change to the data type state.
#[derive(Clone, Debug, PartialEq)]
struct DataTypeStateChange {
    change_type: ChangeType,
    state: DataTypeState,
}

/// `InMemoryMetadataChangeList`.
#[derive(Debug)]
pub struct InMemoryMetadataChangeList {
    /// If true, dropping the list does not assert that there are no changes.
    allow_changes_on_destruction: bool,
    /// The metadata changes, by storage key.
    metadata_changes: BTreeMap<String, MetadataChange>,
    /// The change to the data type state, if any.
    state_change: Option<DataTypeStateChange>,
}

impl InMemoryMetadataChangeList {
    /// `InMemoryMetadataChangeList(allow_changes_on_destruction)`. The C++
    /// default is `false`, which is [`InMemoryMetadataChangeList::new`].
    pub fn with_allow_changes_on_destruction(allow_changes_on_destruction: bool) -> Self {
        Self {
            allow_changes_on_destruction,
            metadata_changes: BTreeMap::new(),
            state_change: None,
        }
    }

    /// `InMemoryMetadataChangeList()`: the constructor with the C++ default.
    pub fn new() -> Self {
        Self::with_allow_changes_on_destruction(false)
    }

    /// `DropMetadataChangeForStorageKey`: removes the metadata change of
    /// `storage_key`, so that it is not transferred.
    pub fn drop_metadata_change_for_storage_key(&mut self, storage_key: &str) {
        self.metadata_changes.remove(storage_key);
    }
}

impl Default for InMemoryMetadataChangeList {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for InMemoryMetadataChangeList {
    /// `~InMemoryMetadataChangeList`: checks that all changes were transferred
    /// or dropped.
    fn drop(&mut self) {
        if !self.allow_changes_on_destruction {
            assert!(self.metadata_changes.is_empty());
            assert!(self.state_change.is_none());
        }
    }
}

impl MetadataChangeList for InMemoryMetadataChangeList {
    fn update_data_type_state(&mut self, data_type_state: &DataTypeState) {
        self.state_change = Some(DataTypeStateChange {
            change_type: ChangeType::Update,
            state: data_type_state.clone(),
        });
    }

    fn clear_data_type_state(&mut self) {
        self.state_change = Some(DataTypeStateChange {
            change_type: ChangeType::Clear,
            state: DataTypeState::default(),
        });
    }

    fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata) {
        self.metadata_changes.insert(
            storage_key.to_string(),
            MetadataChange {
                change_type: ChangeType::Update,
                metadata: metadata.clone(),
            },
        );
    }

    fn clear_metadata(&mut self, storage_key: &str) {
        self.metadata_changes.insert(
            storage_key.to_string(),
            MetadataChange {
                change_type: ChangeType::Clear,
                metadata: EntityMetadata::default(),
            },
        );
    }

    /// `TransferChangesTo`: replays the changes on `other`, in the order of the
    /// storage keys, and then the data type state. The list is empty afterwards.
    fn transfer_changes_to(&mut self, other: &mut dyn MetadataChangeList) {
        for (storage_key, change) in &self.metadata_changes {
            match change.change_type {
                ChangeType::Update => other.update_metadata(storage_key, &change.metadata),
                ChangeType::Clear => other.clear_metadata(storage_key),
            }
        }
        self.metadata_changes.clear();

        if let Some(state_change) = self.state_change.take() {
            match state_change.change_type {
                ChangeType::Update => other.update_data_type_state(&state_change.state),
                ChangeType::Clear => other.clear_data_type_state(),
            }
        }
    }

    fn drop_all_changes(&mut self) {
        self.metadata_changes.clear();
        self.state_change = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A change list that records the calls, as the C++ `MockMetadataChangeList`
    /// does under `StrictMock`.
    #[derive(Debug, PartialEq)]
    enum Call {
        UpdateDataTypeState(Box<DataTypeState>),
        ClearDataTypeState,
        UpdateMetadata(String, Box<EntityMetadata>),
        ClearMetadata(String),
    }

    #[derive(Default)]
    struct Recorder {
        calls: Vec<Call>,
    }

    impl MetadataChangeList for Recorder {
        fn update_data_type_state(&mut self, data_type_state: &DataTypeState) {
            self.calls
                .push(Call::UpdateDataTypeState(Box::new(data_type_state.clone())));
        }

        fn clear_data_type_state(&mut self) {
            self.calls.push(Call::ClearDataTypeState);
        }

        fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata) {
            self.calls.push(Call::UpdateMetadata(
                storage_key.to_string(),
                Box::new(metadata.clone()),
            ));
        }

        fn clear_metadata(&mut self, storage_key: &str) {
            self.calls
                .push(Call::ClearMetadata(storage_key.to_string()));
        }

        fn transfer_changes_to(&mut self, _other: &mut dyn MetadataChangeList) {
            panic!("the recorder is never the source of a transfer");
        }

        fn drop_all_changes(&mut self) {
            panic!("the recorder never drops changes");
        }
    }

    /// The calls the test expects, in any order, as `EXPECT_CALL` allows.
    fn expect_calls(recorder: &Recorder, expected: &[Call]) {
        assert_eq!(recorder.calls.len(), expected.len(), "{:?}", recorder.calls);
        for call in expected {
            assert!(recorder.calls.contains(call), "missing {call:?}");
        }
    }

    fn state_with_key(name: &str) -> DataTypeState {
        DataTypeState {
            encryption_key_name: Some(name.to_string()),
            ..Default::default()
        }
    }

    fn metadata_with_hash(hash: &str) -> EntityMetadata {
        EntityMetadata {
            client_tag_hash: Some(hash.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn should_transfer_nothing_if_empty_change_list() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        // The recorder verifies that no calls are issued.
        cl.transfer_changes_to(&mut recorder);
        expect_calls(&recorder, &[]);
    }

    #[test]
    fn should_transfer_update_data_type_state() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        let state = state_with_key("ekn");
        cl.update_data_type_state(&state);
        cl.transfer_changes_to(&mut recorder);
        expect_calls(&recorder, &[Call::UpdateDataTypeState(Box::new(state))]);
    }

    #[test]
    fn should_transfer_clear_data_type_state() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        cl.clear_data_type_state();
        cl.transfer_changes_to(&mut recorder);
        expect_calls(&recorder, &[Call::ClearDataTypeState]);
    }

    #[test]
    fn should_transfer_update_metadata() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        let metadata = metadata_with_hash("some_hash");
        cl.update_metadata("client_tag", &metadata);
        cl.transfer_changes_to(&mut recorder);
        expect_calls(
            &recorder,
            &[Call::UpdateMetadata(
                "client_tag".to_string(),
                Box::new(metadata),
            )],
        );
    }

    #[test]
    fn should_transfer_clear_metadata() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        cl.clear_metadata("client_tag");
        cl.transfer_changes_to(&mut recorder);
        expect_calls(&recorder, &[Call::ClearMetadata("client_tag".to_string())]);
    }

    #[test]
    fn should_transfer_multiple_changes() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        let state = state_with_key("ekn");
        cl.update_data_type_state(&state);
        let metadata1 = metadata_with_hash("some_hash1");
        cl.update_metadata("client_tag1", &metadata1);
        let metadata2 = metadata_with_hash("some_hash2");
        cl.update_metadata("client_tag2", &metadata2);
        cl.transfer_changes_to(&mut recorder);
        expect_calls(
            &recorder,
            &[
                Call::UpdateDataTypeState(Box::new(state)),
                Call::UpdateMetadata("client_tag1".to_string(), Box::new(metadata1)),
                Call::UpdateMetadata("client_tag2".to_string(), Box::new(metadata2)),
            ],
        );
    }

    #[test]
    fn should_transfer_clear_despite_prior_updates() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        // Updates that should be ignored due to the later clears.
        cl.update_data_type_state(&state_with_key("ekn"));
        cl.update_metadata("client_tag", &metadata_with_hash("some_hash"));
        cl.clear_data_type_state();
        cl.clear_metadata("client_tag");
        cl.transfer_changes_to(&mut recorder);
        expect_calls(
            &recorder,
            &[
                Call::ClearDataTypeState,
                Call::ClearMetadata("client_tag".to_string()),
            ],
        );
    }

    #[test]
    fn should_drop_metadata_change() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        let state = state_with_key("ekn");
        cl.update_data_type_state(&state);
        cl.update_metadata("client_tag1", &metadata_with_hash("some_hash1"));
        let metadata2 = metadata_with_hash("some_hash2");
        cl.update_metadata("client_tag2", &metadata2);
        // client_tag1 is not transferred because it was dropped.
        cl.drop_metadata_change_for_storage_key("client_tag1");
        cl.transfer_changes_to(&mut recorder);
        expect_calls(
            &recorder,
            &[
                Call::UpdateDataTypeState(Box::new(state)),
                Call::UpdateMetadata("client_tag2".to_string(), Box::new(metadata2)),
            ],
        );
    }

    #[test]
    fn drop_all_changes() {
        let mut recorder = Recorder::default();
        let mut cl = InMemoryMetadataChangeList::new();
        cl.update_data_type_state(&state_with_key("ekn"));
        cl.update_metadata("client_tag", &metadata_with_hash("some_hash"));
        cl.drop_all_changes();
        // Nothing should be transferred after DropAllChanges().
        cl.transfer_changes_to(&mut recorder);
        expect_calls(&recorder, &[]);
    }
}
