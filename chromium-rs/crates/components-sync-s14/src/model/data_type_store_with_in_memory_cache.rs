// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_store_with_in_memory_cache.h` and `.cc`.
//!
//! The C++ class wraps a `DataTypeStore`. The write batches of that store have
//! `WriteData` and `DeleteData` in C++, but the `WriteBatch` of
//! `components-sync-s5` is a marker without methods. So the wrapped store is
//! taken through [`UnderlyingDataTypeStore`], which has the methods the cache
//! uses.

use std::collections::BTreeMap;

use chromium_proto::wire::Message;
use components_sync_base_2::data_type::DataType;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;

use super::data_type_store_base::{RecordList, WriteBatch};

/// The callback of `DataTypeStore::CallbackWithResult`.
pub type CallbackWithResult = Box<dyn FnOnce(Option<ModelError>)>;

/// The callback of `DataTypeStore::ReadAllDataAndMetadataCallback`. The store
/// comes back to the callback, since the read takes ownership of it.
pub type ReadAllDataAndMetadataCallback<S> =
    Box<dyn FnOnce(Box<S>, Option<ModelError>, Option<RecordList>, Option<Box<MetadataBatch>>)>;

/// The callback that a store factory gives its store to.
pub type StoreCallback<S> = Box<dyn FnOnce(Option<ModelError>, Option<Box<S>>)>;

/// `DataTypeStoreWithInMemoryCache::CreateCallback`.
pub type CreateCallback<E, S> = Box<
    dyn FnOnce(
        Option<ModelError>,
        Option<Box<DataTypeStoreWithInMemoryCache<E, S>>>,
        Option<Box<MetadataBatch>>,
    ),
>;

/// The store that the cache wraps: the methods of `DataTypeStore` that the
/// cache calls.
pub trait UnderlyingDataTypeStore {
    /// `CreateWriteBatch()`.
    fn create_write_batch(&mut self) -> Box<dyn WriteBatch>;

    /// `CommitWriteBatch`.
    fn commit_write_batch(
        &mut self,
        write_batch: Box<dyn WriteBatch>,
        callback: CallbackWithResult,
    );

    /// `DeleteAllDataAndMetadata`.
    fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CallbackWithResult,
    );

    /// `ReadAllDataAndMetadata`. The store is kept alive until the read is done,
    /// and then it is given back to `callback`.
    fn read_all_data_and_metadata(self: Box<Self>, callback: ReadAllDataAndMetadataCallback<Self>);
}

/// `DataTypeStoreWithInMemoryCache::WriteBatch`, with the entries of type `E`.
pub struct CacheWriteBatch<E: Message> {
    /// `underlying_batch_`.
    underlying_batch: Box<dyn WriteBatch>,
    /// `changes_`: a `None` value is a deletion.
    changes: BTreeMap<String, Option<E>>,
}

impl<E: Message> CacheWriteBatch<E> {
    /// `WriteBatchImpl(underlying_batch)`.
    fn new(underlying_batch: Box<dyn WriteBatch>) -> Self {
        Self {
            underlying_batch,
            changes: BTreeMap::new(),
        }
    }

    /// `WriteData`: writes `value` for the data with `id`.
    pub fn write_data(&mut self, id: &str, value: E) {
        self.underlying_batch.write_data(id, value.encode());
        self.changes.insert(id.to_owned(), Some(value));
    }

    /// `DeleteData`.
    pub fn delete_data(&mut self, id: &str) {
        self.underlying_batch.delete_data(id);
        self.changes.insert(id.to_owned(), None);
    }

    /// `GetMetadataChangeList`.
    pub fn get_metadata_change_list(&mut self) -> &mut dyn MetadataChangeList {
        self.underlying_batch.get_metadata_change_list()
    }

    /// `TakeMetadataChangesFrom`.
    pub fn take_metadata_changes_from(&mut self, mcl: Box<dyn MetadataChangeList>) {
        self.underlying_batch.take_metadata_changes_from(mcl);
    }

    /// `ExtractChanges`: the changes, by ID. A `None` value is a deletion.
    fn extract_changes(&mut self) -> BTreeMap<String, Option<E>> {
        std::mem::take(&mut self.changes)
    }

    /// `WriteBatchImpl::ExtractUnderlying`.
    fn extract_underlying(self) -> Box<dyn WriteBatch> {
        self.underlying_batch
    }
}

/// `DataTypeStoreWithInMemoryCache`: a store that keeps a copy of all its data
/// in memory. `E` is the protocol buffer of the entries.
pub struct DataTypeStoreWithInMemoryCache<E: Message, S: UnderlyingDataTypeStore> {
    /// `underlying_store_`.
    underlying_store: Box<S>,
    /// `in_memory_data_`: the entries by ID.
    in_memory_data: BTreeMap<String, E>,
}

impl<E: Message, S: UnderlyingDataTypeStore + 'static> DataTypeStoreWithInMemoryCache<E, S> {
    /// `CreateAndLoad`: creates the store with `store_factory`, loads its data
    /// and metadata, and gives the ready store to `callback`. On an error both the
    /// store and the metadata are `None`.
    ///
    /// # Panics
    ///
    /// Panics if `store_factory` gives neither a store nor an error.
    pub fn create_and_load(
        store_factory: Box<dyn FnOnce(DataType, StoreCallback<S>)>,
        data_type: DataType,
        callback: CreateCallback<E, S>,
    ) {
        store_factory(
            data_type,
            Box::new(move |error, store| match (error, store) {
                (Some(error), _) => callback(Some(error), None, None),
                (None, Some(underlying_store)) => {
                    underlying_store.read_all_data_and_metadata(Box::new(
                        move |underlying_store, error, data_records, metadata_batch| {
                            if let Some(error) = error {
                                callback(Some(error), None, None);
                            } else {
                                let store =
                                    Self::new(underlying_store, data_records.unwrap_or_default());
                                callback(None, Some(Box::new(store)), metadata_batch);
                            }
                        },
                    ))
                }
                (None, None) => panic!("the store factory gave neither a store nor an error"),
            }),
        );
    }

    /// The private constructor. Each record that parses as `E` goes into the
    /// cache. A record that does not parse is left out.
    fn new(underlying_store: Box<S>, data_records: RecordList) -> Self {
        let mut in_memory_data = BTreeMap::new();
        for record in data_records {
            if let Ok(entry) = E::decode(&record.value) {
                in_memory_data.insert(record.id, entry);
            }
        }
        Self {
            underlying_store,
            in_memory_data,
        }
    }

    /// `CreateWriteBatch`.
    pub fn create_write_batch(&mut self) -> CacheWriteBatch<E> {
        CacheWriteBatch::new(self.underlying_store.create_write_batch())
    }

    /// `CommitWriteBatch`: applies the changes to the cache, then commits the
    /// batch to the store.
    pub fn commit_write_batch(
        &mut self,
        mut write_batch: CacheWriteBatch<E>,
        callback: CallbackWithResult,
    ) {
        for (id, update) in write_batch.extract_changes() {
            match update {
                Some(entry) => {
                    self.in_memory_data.insert(id, entry);
                }
                None => {
                    self.in_memory_data.remove(&id);
                }
            }
        }
        self.underlying_store
            .commit_write_batch(write_batch.extract_underlying(), callback);
    }

    /// `DeleteAllDataAndMetadata`.
    pub fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CallbackWithResult,
    ) {
        self.in_memory_data.clear();
        self.underlying_store
            .delete_all_data_and_metadata(metadata_change_list, callback);
    }

    /// `in_memory_data()`: the cache, by ID.
    pub fn in_memory_data(&self) -> &BTreeMap<String, E> {
        &self.in_memory_data
    }

    /// `ExtractUnderlyingStoreForTest`.
    pub fn extract_underlying_store_for_test(self) -> Box<S> {
        self.underlying_store
    }
}

#[cfg(test)]
mod tests;
