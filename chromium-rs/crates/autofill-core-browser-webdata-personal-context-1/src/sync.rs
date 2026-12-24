// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The sync and storage side of the bridge: the data it reads and writes, and
//! the traits for the store, the change processor and the encryptor.
//!
//! The C++ bridge works with `syncer::DataTypeStore`,
//! `syncer::DataTypeLocalChangeProcessor` and `os_crypt_async::Encryptor`. Those
//! classes belong to other slices, so this module only describes what the bridge
//! needs from them.

use crate::proto::AutofillEntitySuppressionSpecifics;

/// `syncer::EntitySpecifics`, restricted to the one field this data type uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntitySpecifics {
    pub autofill_entity_suppression: Option<AutofillEntitySuppressionSpecifics>,
}

/// `syncer::EntityData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityData {
    pub name: String,
    pub specifics: EntitySpecifics,
}

/// The action of one `syncer::EntityChange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeAction {
    Add,
    Update,
    Delete,
}

/// `syncer::EntityChange`: one remote change with its storage key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityChange {
    pub storage_key: String,
    pub action: ChangeAction,
    pub data: EntityData,
}

/// One record read from the store: its key and its encrypted value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataRecord {
    pub id: String,
    pub value: Vec<u8>,
}

/// One change to the stored data, applied in order by the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataOp {
    Write { key: String, value: Vec<u8> },
    Delete { key: String },
}

/// One change to the metadata, as `syncer::MetadataChangeList` records it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataChange {
    Updated { storage_key: String },
    Deleted { storage_key: String },
}

/// `syncer::MetadataChangeList`. The change processor records into it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadataChangeList {
    pub changes: Vec<MetadataChange>,
}

/// `syncer::MetadataBatch`: the stored metadata of all entities.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadataBatch {
    pub entries: Vec<(String, Vec<u8>)>,
}

/// `syncer::DataTypeStore::WriteBatch`. The bridge fills it and passes it to
/// `DataTypeStore::commit_write_batch()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteBatch {
    pub metadata_change_list: MetadataChangeList,
    pub ops: Vec<DataOp>,
}

impl WriteBatch {
    /// Creates an empty batch that carries `metadata_change_list`.
    pub fn new(metadata_change_list: MetadataChangeList) -> Self {
        Self {
            metadata_change_list,
            ops: Vec::new(),
        }
    }

    /// `WriteBatch::WriteData()`.
    pub fn write_data(&mut self, key: &str, value: Vec<u8>) {
        self.ops.push(DataOp::Write {
            key: key.to_string(),
            value,
        });
    }

    /// `WriteBatch::DeleteData()`.
    pub fn delete_data(&mut self, key: &str) {
        self.ops.push(DataOp::Delete {
            key: key.to_string(),
        });
    }
}

/// An error reported to the change processor, or returned by the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelError {
    /// Suppressions cannot be stored because encryption is not available.
    AutofillEntitySuppressionEncryptionUnavailable,
    /// The store failed. The text is for logs.
    Storage(String),
}

/// Why a stored record was dropped while loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadDropReason {
    DecryptionFailed,
    ParseFailed,
    InvalidEntry,
}

/// The store of the data type: `syncer::DataTypeStore`.
///
/// The C++ store reports its results through callbacks that run later. This
/// trait returns them directly, so the bridge handles a result as soon as the
/// store has it.
pub trait DataTypeStore {
    /// Applies `batch` in order. Returns the error if the commit failed.
    fn commit_write_batch(&mut self, batch: WriteBatch) -> Option<ModelError>;

    /// Reads all records and all metadata.
    fn read_all_data_and_metadata(
        &mut self,
    ) -> Result<(Vec<DataRecord>, MetadataBatch), ModelError>;

    /// Deletes all data and metadata. `metadata_change_list` is the list the
    /// sync engine asked to be applied with the deletion.
    fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: MetadataChangeList,
    ) -> Option<ModelError>;
}

/// The change processor: `syncer::DataTypeLocalChangeProcessor`, with the
/// parts the bridge calls.
pub trait ChangeProcessor {
    /// `IsTrackingMetadata()`.
    fn is_tracking_metadata(&self) -> bool;

    /// `Put()`: tells Sync about a local entity.
    fn put(&mut self, storage_key: &str, data: EntityData, metadata: &mut MetadataChangeList);

    /// `Delete()`. The C++ origin argument is always `Unspecified` in this
    /// data type, so it is not passed.
    fn delete(&mut self, storage_key: &str, metadata: &mut MetadataChangeList);

    /// `GetPossiblyTrimmedRemoteSpecifics()`: the cached, trimmed specifics of
    /// a remote entity. Returns the default value if there are none.
    fn possibly_trimmed_remote_specifics(&self, storage_key: &str) -> EntitySpecifics;

    /// `ReportError()`.
    fn report_error(&mut self, error: ModelError);

    /// `ModelReadyToSync()`.
    fn model_ready_to_sync(&mut self, metadata: MetadataBatch);
}

/// `os_crypt_async::Encryptor`.
pub trait Encryptor {
    /// `IsEncryptionAvailable()`.
    fn is_encryption_available(&self) -> bool;

    /// `EncryptString()`. Returns `None` on failure.
    fn encrypt_string(&self, plaintext: &[u8]) -> Option<Vec<u8>>;

    /// `DecryptString()`. Returns `None` on failure.
    fn decrypt_string(&self, ciphertext: &[u8]) -> Option<Vec<u8>>;
}
