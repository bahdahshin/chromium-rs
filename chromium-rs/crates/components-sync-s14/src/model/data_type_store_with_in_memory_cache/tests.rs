// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `data_type_store_with_in_memory_cache_unittest.cc`.
//!
//! The C++ tests use the in-memory `DataTypeStore` of `DataTypeStoreTestUtil`
//! and a mock store. Here [`FakeStore`] plays both roles: it keeps its records
//! and metadata in memory, and it can be told to fail on read. A write is applied
//! when it is made, and commit only reports success, so the fake does not model
//! the atomicity of a real commit.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics;
use chromium_proto::wire::Message;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::deletion_origin::Location;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s5::in_memory_metadata_change_list::InMemoryMetadataChangeList;

use super::super::data_type_store_base::{Record, RecordList, WriteBatch};
use super::{
    CallbackWithResult, DataTypeStoreWithInMemoryCache, ReadAllDataAndMetadataCallback,
    StoreCallback, UnderlyingDataTypeStore,
};

type Entry = DataTypeStoreWithInMemoryCache<SecurityEventSpecifics, FakeStore>;

/// The data and metadata of a [`FakeStore`].
#[derive(Default)]
struct FakeState {
    records: BTreeMap<String, Vec<u8>>,
    metadata: BTreeMap<String, Box<EntityMetadata>>,
}

type Shared = Rc<RefCell<FakeState>>;

/// A metadata change list that writes each change to the store when it is made.
struct WriteThroughChangeList {
    shared: Shared,
}

impl MetadataChangeList for WriteThroughChangeList {
    fn update_data_type_state(&mut self, _data_type_state: &DataTypeState) {}

    fn clear_data_type_state(&mut self) {}

    fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata) {
        self.shared
            .borrow_mut()
            .metadata
            .insert(storage_key.to_owned(), Box::new(metadata.clone()));
    }

    fn clear_metadata(&mut self, storage_key: &str) {
        self.shared.borrow_mut().metadata.remove(storage_key);
    }

    fn transfer_changes_to(&mut self, _other: &mut dyn MetadataChangeList) {
        // Changes are written when they are made, so none is pending here.
    }

    fn drop_all_changes(&mut self) {}
}

/// A write batch of [`FakeStore`].
struct FakeBatch {
    shared: Shared,
    change_list: WriteThroughChangeList,
}

impl WriteBatch for FakeBatch {
    fn write_data(&mut self, id: &str, value: Vec<u8>) {
        self.shared
            .borrow_mut()
            .records
            .insert(id.to_owned(), value);
    }

    fn delete_data(&mut self, id: &str) {
        self.shared.borrow_mut().records.remove(id);
    }

    fn get_metadata_change_list(&mut self) -> &mut dyn MetadataChangeList {
        &mut self.change_list
    }
}

/// An in-memory underlying store. It fails its reads when `fail_read` is set.
struct FakeStore {
    shared: Shared,
    fail_read: bool,
}

impl FakeStore {
    fn new(shared: Shared) -> Self {
        Self {
            shared,
            fail_read: false,
        }
    }
}

fn generic_error() -> ModelError {
    ModelError::new(
        Location {
            file_name: "components/sync/model/data_type_store_with_in_memory_cache_unittest.cc",
            line_number: 1,
        },
        ModelErrorType::GenericTestError,
    )
}

impl UnderlyingDataTypeStore for FakeStore {
    fn create_write_batch(&mut self) -> Box<dyn WriteBatch> {
        Box::new(FakeBatch {
            shared: self.shared.clone(),
            change_list: WriteThroughChangeList {
                shared: self.shared.clone(),
            },
        })
    }

    fn commit_write_batch(
        &mut self,
        _write_batch: Box<dyn WriteBatch>,
        callback: CallbackWithResult,
    ) {
        callback(None);
    }

    fn delete_all_data_and_metadata(
        &mut self,
        _metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CallbackWithResult,
    ) {
        let mut state = self.shared.borrow_mut();
        state.records.clear();
        state.metadata.clear();
        drop(state);
        callback(None);
    }

    fn read_all_data_and_metadata(self: Box<Self>, callback: ReadAllDataAndMetadataCallback<Self>) {
        if self.fail_read {
            callback(self, Some(generic_error()), None, None);
            return;
        }
        let (records, metadata_batch) = {
            let state = self.shared.borrow();
            let records: RecordList = state
                .records
                .iter()
                .map(|(id, value)| Record::new(id.clone(), value.clone()))
                .collect();
            let mut metadata_batch = MetadataBatch::default();
            for (storage_key, metadata) in &state.metadata {
                metadata_batch.add_metadata(storage_key, metadata.clone());
            }
            (records, metadata_batch)
        };
        callback(self, None, Some(records), Some(Box::new(metadata_batch)));
    }
}

/// The result of [`create_and_load_store_with_cache`].
struct Loaded {
    error: Option<ModelError>,
    store: Option<Box<Entry>>,
    metadata_batch: Option<Box<MetadataBatch>>,
}

/// Runs `DataTypeStoreWithInMemoryCache::create_and_load` with `factory`, and
/// returns what its callback got.
fn create_and_load_store_with_cache(
    factory: Box<dyn FnOnce(DataType, StoreCallback<FakeStore>)>,
) -> Loaded {
    let slot: Rc<RefCell<Option<Loaded>>> = Rc::new(RefCell::new(None));
    let callback_slot = slot.clone();
    Entry::create_and_load(
        factory,
        DataType::SecurityEvents,
        Box::new(move |error, store, metadata_batch| {
            *callback_slot.borrow_mut() = Some(Loaded {
                error,
                store,
                metadata_batch,
            });
        }),
    );
    let loaded = slot.borrow_mut().take();
    let Some(loaded) = loaded else {
        panic!("the callback of create_and_load runs synchronously");
    };
    loaded
}

/// A factory that gives `store` to the caller.
fn factory_for(store: FakeStore) -> Box<dyn FnOnce(DataType, StoreCallback<FakeStore>)> {
    Box::new(move |_data_type, callback| callback(None, Some(Box::new(store))))
}

/// Writes `entry` and `metadata` to `store`, as one batch.
fn write_to_store(
    store: &mut FakeStore,
    storage_key: &str,
    entry: &SecurityEventSpecifics,
    metadata: &EntityMetadata,
) {
    let mut batch = store.create_write_batch();
    batch.write_data(storage_key, entry.encode());
    let mut change_list = InMemoryMetadataChangeList::new();
    change_list.update_metadata(storage_key, metadata);
    batch.take_metadata_changes_from(Box::new(change_list));
    store.commit_write_batch(batch, Box::new(|_error| {}));
}

fn new_shared() -> Shared {
    Rc::new(RefCell::new(FakeState::default()))
}

#[test]
fn loads_empty_store() {
    let loaded = create_and_load_store_with_cache(factory_for(FakeStore::new(new_shared())));
    assert!(loaded.error.is_none());
    let Some(store) = loaded.store else {
        panic!("the store is loaded");
    };
    assert!(store.in_memory_data().is_empty());
    let Some(metadata_batch) = loaded.metadata_batch else {
        panic!("the metadata batch is given");
    };
    assert!(metadata_batch.get_all_metadata().is_empty());
}

#[test]
fn loads_populated_store() {
    let shared = new_shared();
    let mut underlying = FakeStore::new(shared.clone());
    let storage_key = "12345";
    let entry_in_store = SecurityEventSpecifics {
        event_time_usec: Some(12345),
        ..SecurityEventSpecifics::default()
    };
    let metadata_in_store = EntityMetadata {
        creation_time: Some(54321),
        ..EntityMetadata::default()
    };
    write_to_store(
        &mut underlying,
        storage_key,
        &entry_in_store,
        &metadata_in_store,
    );

    let loaded = create_and_load_store_with_cache(factory_for(underlying));
    assert!(loaded.error.is_none());
    let Some(store) = loaded.store else {
        panic!("the store is loaded");
    };
    assert_eq!(store.in_memory_data().len(), 1);
    let Some(cached) = store.in_memory_data().get(storage_key) else {
        panic!("the entry is cached by its storage key");
    };
    assert_eq!(cached.event_time_usec, entry_in_store.event_time_usec);
    let Some(metadata_batch) = loaded.metadata_batch else {
        panic!("the metadata batch is given");
    };
    assert_eq!(metadata_batch.get_all_metadata().len(), 1);
    let Some(metadata) = metadata_batch.get_all_metadata().get(storage_key) else {
        panic!("the metadata is given by its storage key");
    };
    assert_eq!(metadata.creation_time, metadata_in_store.creation_time);
}

#[test]
fn handles_store_creation_error() {
    let factory: Box<dyn FnOnce(DataType, StoreCallback<FakeStore>)> =
        Box::new(|_data_type, callback| callback(Some(generic_error()), None));
    let loaded = create_and_load_store_with_cache(factory);
    let Some(error) = loaded.error else {
        panic!("the error is reported");
    };
    assert_eq!(error.type_(), ModelErrorType::GenericTestError);
    assert!(loaded.store.is_none());
    assert!(loaded.metadata_batch.is_none());
}

#[test]
fn handles_store_load_error() {
    let mut underlying = FakeStore::new(new_shared());
    underlying.fail_read = true;
    let loaded = create_and_load_store_with_cache(factory_for(underlying));
    let Some(error) = loaded.error else {
        panic!("the read error is reported");
    };
    assert_eq!(error.type_(), ModelErrorType::GenericTestError);
    assert!(loaded.store.is_none());
    assert!(loaded.metadata_batch.is_none());
}
