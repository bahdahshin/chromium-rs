// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_store.h`.
//!
//! `DataTypeStore` derives from `DataTypeStoreBase`, which is in
//! `components/sync/model/data_type_store_base.h`. That header is not ported, so
//! the types it provides are declared here as stand-ins: [`IdList`],
//! [`Record`], [`RecordList`] and the marker trait [`WriteBatch`]. Their
//! methods are not part of this file.
//!
//! ## Differences from the C++
//!
//! - Each callback is a boxed `FnOnce`. A `unique_ptr` argument that may be
//!   null is an `Option`.

use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;

use components_sync_base_2::data_type::DataType;

/// Stand-in for `DataTypeStoreBase::IdList`.
pub type IdList = Vec<String>;

/// Stand-in for `DataTypeStoreBase::Record`: the storage ID of a record and its
/// data. The data is a serialized protocol buffer, so it is bytes, not text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub data: Vec<u8>,
}

/// Stand-in for `DataTypeStoreBase::RecordList`.
pub type RecordList = Vec<Record>;

/// Stand-in for `DataTypeStoreBase::WriteBatch`. Its methods are not ported.
pub trait WriteBatch {}

/// `DataTypeStore::InitCallback`: receives the error, and the store if it was
/// created.
pub type InitCallback = Box<dyn FnOnce(Option<ModelError>, Option<Box<dyn DataTypeStore>>)>;

/// `DataTypeStore::CallbackWithResult`.
pub type CallbackWithResult = Box<dyn FnOnce(Option<ModelError>)>;

/// `DataTypeStore::ReadDataCallback`.
pub type ReadDataCallback = Box<dyn FnOnce(Option<ModelError>, Option<RecordList>, Option<IdList>)>;

/// `DataTypeStore::ReadAllDataCallback`.
pub type ReadAllDataCallback = Box<dyn FnOnce(Option<ModelError>, Option<RecordList>)>;

/// `DataTypeStore::ReadMetadataCallback`.
pub type ReadMetadataCallback = Box<dyn FnOnce(Option<ModelError>, Option<Box<MetadataBatch>>)>;

/// `DataTypeStore::ReadAllDataAndMetadataCallback`.
pub type ReadAllDataAndMetadataCallback =
    Box<dyn FnOnce(Option<ModelError>, Option<RecordList>, Option<Box<MetadataBatch>>)>;

/// `DataTypeStore::PreprocessCallback`: runs on the backend, and returns an
/// error if the records could not be processed.
pub type PreprocessCallback = Box<dyn FnOnce(Option<RecordList>) -> Option<ModelError>>;

/// `DataTypeStore`: the storage of one data type, which keeps its data and its
/// metadata.
pub trait DataTypeStore {
    /// `ReadData`: the records of `id_list`, and the IDs that were not found.
    fn read_data(&mut self, id_list: &IdList, callback: ReadDataCallback);

    /// `ReadAllData`: all records.
    fn read_all_data(&mut self, callback: ReadAllDataCallback);

    /// `ReadAllMetadata`: all metadata.
    fn read_all_metadata(&mut self, callback: ReadMetadataCallback);

    /// `ReadAllDataAndMetadata`: all records and all metadata.
    fn read_all_data_and_metadata(&mut self, callback: ReadAllDataAndMetadataCallback);

    /// `ReadAllDataAndPreprocess`: the records are preprocessed on the backend
    /// sequence, and then `completion` runs on the frontend sequence.
    fn read_all_data_and_preprocess(
        &mut self,
        preprocess_on_backend_sequence_callback: PreprocessCallback,
        completion_on_frontend_sequence_callback: CallbackWithResult,
    );

    /// `CreateWriteBatch()`: a batch without metadata changes.
    fn create_write_batch(&mut self) -> Box<dyn WriteBatch>;

    /// `CreateWriteBatch(metadata_change_list)`. If it is `None`, an empty
    /// metadata change list is made, as in C++.
    fn create_write_batch_with_metadata(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
    ) -> Box<dyn WriteBatch>;

    /// `CommitWriteBatch`: writes the batch, then runs `callback`.
    fn commit_write_batch(
        &mut self,
        write_batch: Box<dyn WriteBatch>,
        callback: CallbackWithResult,
    );

    /// `DeleteAllDataAndMetadata`: removes all data and all metadata. If
    /// `metadata_change_list` is present, it is cleared and its changes are
    /// dropped.
    fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
        callback: CallbackWithResult,
    );
}

/// `RepeatingDataTypeStoreFactory`: creates a store for a data type, any number
/// of times.
pub type RepeatingDataTypeStoreFactory = Box<dyn FnMut(DataType, InitCallback)>;

/// `OnceDataTypeStoreFactory`: creates a store for a data type, once.
pub type OnceDataTypeStoreFactory = Box<dyn FnOnce(DataType, InitCallback)>;
