// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/indexed_db/instance/backing_store.h`: the interface of the
//! IndexedDB data store of one bucket.
//!
//! Only the header is in a slice. Its `.cc` is in no slice, so there is no
//! implementation here. The C++ nested classes `BackingStore::Database`,
//! `BackingStore::Transaction` and `BackingStore::Cursor` are traits of the
//! same names at the top of this module. They are generic over [`Types`].
//!
//! The blink types that the header uses (`IndexedDBKey`, `IndexedDBKeyRange`,
//! `IndexedDBKeyPath`, the database and index metadata, the data loss info and
//! the memory dump and waitable event types) have no crate. The interface takes
//! them as associated types of [`Types`], and the implementation supplies them.
//! The types of the other crates are used as they are: `Status`, `StatusOr`,
//! `PartitionedLock`, `IndexedDBValue`, and the callbacks for the external
//! objects. The mojom types come from `chromium_mojom`.
//!
//! Differences from the C++:
//! - `std::u16string` and `std::u16string_view` are `&[u16]`, since a UTF-16
//!   string may hold any code units.
//! - `std::string` is `Vec<u8>` for the encoded key data, and `&str` for the
//!   dump name, which the code gives.
//! - `base::OnceClosure` and `BlobWriteCallback` are `Box<dyn FnOnce(..)>`.
//! - `blink::mojom::IDBValuePtr` is the owned mojom struct, since the mojom
//!   bindings here have no pointer wrapper.
//! - `uintptr_t` is `usize`, `uint32_t` is `u32`, and `uint64_t` is `u64`.
//! - `[[nodiscard]]` is not expressed. The results are `Result` or `Status`.
//! - The destructors are the `Drop` of the implementation.

use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::{
    IDBCursorDirection, IDBNameAndVersion, IDBTransactionDurability, IDBTransactionMode, IDBValue,
};
use components_safe_browsing_s3::indexed_db_value::IndexedDBValue;
use components_safe_browsing_s6::indexed_db_external_object_storage::{
    DeserializeFsaCallback, SerializeFsaCallback,
};
use components_safe_browsing_s6::status::{Status, StatusOr};
use components_services_s1::indexed_db::locks::partitioned_lock::PartitionedLock;

/// The types that the backing store interface uses from the other parts of
/// Chromium, which no crate ports yet.
pub trait Types {
    /// `blink::IndexedDBKey`: an encoded key.
    type Key;
    /// `blink::IndexedDBKeyRange`.
    type KeyRange;
    /// `blink::IndexedDBKeyPath`.
    type KeyPath;
    /// `blink::IndexedDBDatabaseMetadata`.
    type DatabaseMetadata;
    /// `blink::IndexedDBIndexMetadata`.
    type IndexMetadata;
    /// `IndexedDBDataLossInfo`.
    type DataLossInfo;
    /// `base::trace_event::ProcessMemoryDump`.
    type MemoryDump;
    /// `base::WaitableEvent`.
    type WaitableEvent;
    /// The blob handle of an external object, the `B` of `IndexedDBValue<B, T>`.
    type BlobHandle;
    /// The file system access handle of an external object, the `T` of
    /// `IndexedDBValue<B, T>` and of `SerializeFsaCallback`.
    type FsaHandle;
    /// The receiver of a deserialized file system access handle, the `R` of
    /// `DeserializeFsaCallback`.
    type FsaReceiver;
}

/// The value of a record, as the interface passes it.
pub type Value<T> = IndexedDBValue<<T as Types>::BlobHandle, <T as Types>::FsaHandle>;

/// `BlobWriteCallback`: `base::OnceCallback<void(Status)>`.
pub type BlobWriteCallback = Box<dyn FnOnce(Status)>;

/// `BackingStore::RecordIdentifier`. Used to identify a record in the database.
/// Consumers treat it as an opaque token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordIdentifier {
    /// The backend-specific number. SQLite: a row ID. LevelDB: a version.
    pub number: i64,
    /// SQLite and LevelDB: the encoded primary key bytes.
    pub data: Vec<u8>,
}

/// `BackingStore::Database`: a database in the backing store. One database may
/// have many connections and transactions.
pub trait Database<T: Types> {
    /// `GetMetadata()`: the metadata of the database, cached in memory.
    fn get_metadata(&self) -> &T::DatabaseMetadata;

    /// `GetDataLossInfo()`: the lost or corrupted data found when the database
    /// was opened.
    fn get_data_loss_info(&self) -> &T::DataLossInfo;

    /// `GetObjectStoreLockIdKey(object_store_id)`: the lock ID key of an object
    /// store. Not called on SQLite backing stores.
    fn get_object_store_lock_id_key(&self, object_store_id: i64) -> Vec<u8>;

    /// `CreateTransaction(durability, mode)`: a transaction on this database.
    fn create_transaction(
        &mut self,
        durability: IDBTransactionDurability,
        mode: IDBTransactionMode,
    ) -> Box<dyn Transaction<T>>;

    /// `DeleteDatabase(locks, on_complete)`: deletes the database from the
    /// backing store, and resets its metadata to a mostly uninitialized state.
    /// If the database does not exist, this returns OK and `on_complete` need
    /// not run. The LevelDB backing store runs it anyway, which is harmless.
    fn delete_database(
        &mut self,
        locks: Vec<PartitionedLock>,
        on_complete: Box<dyn FnOnce()>,
    ) -> Status;
}

/// `BackingStore::Transaction`: the state and actions that the store-agnostic
/// transaction runs on the backing store. Each transaction is for one
/// [`Database`].
pub trait Transaction<T: Types> {
    /// `Begin(locks)`.
    fn begin(&mut self, locks: Vec<PartitionedLock>) -> Status;

    /// `CommitPhaseOne(blob_write_callback, serialize_fsa_handle)`: works out
    /// which blobs must be written, updates the primary blob journal, and
    /// starts writing the blob files asynchronously. The result is true if
    /// blob operations are pending, and then `blob_write_callback` runs later.
    /// It does not run otherwise.
    fn commit_phase_one(
        &mut self,
        blob_write_callback: BlobWriteCallback,
        serialize_fsa_handle: SerializeFsaCallback<T::FsaHandle>,
    ) -> StatusOr<bool>;

    /// `CommitPhaseTwo()`: called once the blob files are written. Commits the
    /// transaction, including the blob journal updates, and deletes the blob
    /// files that the transaction deleted and that no running script refers to.
    fn commit_phase_two(&mut self) -> Status;

    /// `Rollback()`.
    fn rollback(&mut self);

    /// `SetDatabaseVersion(version)`.
    fn set_database_version(&mut self, version: i64) -> Status;

    /// `CreateObjectStore(object_store_id, name, key_path, auto_increment)`.
    fn create_object_store(
        &mut self,
        object_store_id: i64,
        name: &[u16],
        key_path: T::KeyPath,
        auto_increment: bool,
    ) -> Status;

    /// `DeleteObjectStore(object_store_id)`.
    fn delete_object_store(&mut self, object_store_id: i64) -> Status;

    /// `RenameObjectStore(object_store_id, new_name)`.
    fn rename_object_store(&mut self, object_store_id: i64, new_name: &[u16]) -> Status;

    /// `ClearObjectStore(object_store_id)`: removes the data of the object
    /// store and keeps the object store.
    fn clear_object_store(&mut self, object_store_id: i64) -> Status;

    /// `CreateIndex(object_store_id, index)`: writes the new index metadata to
    /// the transaction.
    fn create_index(&mut self, object_store_id: i64, index: T::IndexMetadata) -> Status;

    /// `DeleteIndex(object_store_id, index_id)`: deletes the index metadata, but
    /// not the index entries.
    fn delete_index(&mut self, object_store_id: i64, index_id: i64) -> Status;

    /// `RenameIndex(object_store_id, index_id, new_name)`.
    fn rename_index(&mut self, object_store_id: i64, index_id: i64, new_name: &[u16]) -> Status;

    /// `GetRecord(object_store_id, key)`. When the record is not found, the
    /// value is empty.
    fn get_record(&mut self, object_store_id: i64, key: &T::Key) -> StatusOr<Value<T>>;

    /// `PutRecord(object_store_id, key, value)`: the identifier of the stored
    /// record.
    fn put_record(
        &mut self,
        object_store_id: i64,
        key: &T::Key,
        value: Value<T>,
    ) -> StatusOr<RecordIdentifier>;

    /// `DeleteRange(object_store_id, key_range)`.
    fn delete_range(&mut self, object_store_id: i64, key_range: &T::KeyRange) -> Status;

    /// `GetKeyGeneratorCurrentNumber(object_store_id)`.
    fn get_key_generator_current_number(&mut self, object_store_id: i64) -> StatusOr<i64>;

    /// `MaybeUpdateKeyGeneratorCurrentNumber(object_store_id, new_number,
    /// was_generated)`.
    fn maybe_update_key_generator_current_number(
        &mut self,
        object_store_id: i64,
        new_number: i64,
        was_generated: bool,
    ) -> Status;

    /// `KeyExistsInObjectStore(object_store_id, key)`: the identifier of the
    /// record with the key, if there is one.
    fn key_exists_in_object_store(
        &mut self,
        object_store_id: i64,
        key: &T::Key,
    ) -> StatusOr<Option<RecordIdentifier>>;

    /// `PutIndexDataForRecord(object_store_id, index_id, key, record)`.
    fn put_index_data_for_record(
        &mut self,
        object_store_id: i64,
        index_id: i64,
        key: &T::Key,
        record: &RecordIdentifier,
    ) -> Status;

    /// `GetFirstPrimaryKeyForIndexKey(object_store_id, index_id, key)`.
    fn get_first_primary_key_for_index_key(
        &mut self,
        object_store_id: i64,
        index_id: i64,
        key: &T::Key,
    ) -> StatusOr<T::Key>;

    /// `GetObjectStoreKeyCount(object_store_id, key_range)`.
    fn get_object_store_key_count(
        &mut self,
        object_store_id: i64,
        key_range: T::KeyRange,
    ) -> StatusOr<u32>;

    /// `GetIndexKeyCount(object_store_id, index_id, key_range)`.
    fn get_index_key_count(
        &mut self,
        object_store_id: i64,
        index_id: i64,
        key_range: T::KeyRange,
    ) -> StatusOr<u32>;

    /// `OpenObjectStoreKeyCursor(object_store_id, key_range, direction)`.
    fn open_object_store_key_cursor(
        &mut self,
        object_store_id: i64,
        key_range: &T::KeyRange,
        direction: IDBCursorDirection,
    ) -> StatusOr<Box<dyn Cursor<T>>>;

    /// `OpenObjectStoreCursor(object_store_id, key_range, direction)`.
    fn open_object_store_cursor(
        &mut self,
        object_store_id: i64,
        key_range: &T::KeyRange,
        direction: IDBCursorDirection,
    ) -> StatusOr<Box<dyn Cursor<T>>>;

    /// `OpenIndexKeyCursor(object_store_id, index_id, key_range, direction)`.
    fn open_index_key_cursor(
        &mut self,
        object_store_id: i64,
        index_id: i64,
        key_range: &T::KeyRange,
        direction: IDBCursorDirection,
    ) -> StatusOr<Box<dyn Cursor<T>>>;

    /// `OpenIndexCursor(object_store_id, index_id, key_range, direction)`.
    fn open_index_cursor(
        &mut self,
        object_store_id: i64,
        index_id: i64,
        key_range: &T::KeyRange,
        direction: IDBCursorDirection,
    ) -> StatusOr<Box<dyn Cursor<T>>>;

    /// `BuildMojoValue(value, deserialize_handle)`: the value for the mojom
    /// message.
    fn build_mojo_value(
        &mut self,
        value: Value<T>,
        deserialize_handle: DeserializeFsaCallback<T::FsaReceiver>,
    ) -> IDBValue;
}

/// `BackingStore::Cursor`: a position in a range of an object store or index.
pub trait Cursor<T: Types> {
    /// `GetKey()`.
    fn get_key(&self) -> &T::Key;

    /// `GetPrimaryKey()`.
    fn get_primary_key(&self) -> &T::Key;

    /// `TakeKey() &&`: takes the key out of the cursor, which ends it.
    fn take_key(self: Box<Self>) -> T::Key;

    /// `GetValue()`.
    fn get_value(&mut self) -> &mut Value<T>;

    /// `Continue()`: moves to the next position. The result is true if there
    /// is one.
    fn continue_cursor(&mut self) -> StatusOr<bool>;

    /// `Continue(key, primary_key)`: moves to the first position at or after
    /// the keys. The result is true if there is one.
    fn continue_to(&mut self, key: &T::Key, primary_key: &T::Key) -> StatusOr<bool>;

    /// `Advance(count)`: moves forward `count` positions. The result is true if
    /// there is a position.
    fn advance(&mut self, count: u32) -> StatusOr<bool>;

    /// `SavePosition()`: saves the position, to go back to it later.
    fn save_position(&mut self);

    /// `TryResetToLastSavedPosition()`.
    fn try_reset_to_last_saved_position(&mut self) -> Status;
}

/// `content::indexed_db::BackingStore`: the data store of one bucket, which
/// may contain many IndexedDB databases.
pub trait BackingStore<T: Types> {
    /// `CanOpportunisticallyClose()`.
    fn can_opportunistically_close(&self) -> bool;

    /// `OnForceClosing()`.
    fn on_force_closing(&mut self);

    /// `SignalWhenDestructionComplete(signal_on_destruction) &&`: signals the
    /// event when the store is destroyed. The store is consumed.
    fn signal_when_destruction_complete(self: Box<Self>, signal_on_destruction: &T::WaitableEvent);

    /// `StartPreCloseTasks(on_done)`.
    fn start_pre_close_tasks(&mut self, on_done: Box<dyn FnOnce()>);

    /// `StopPreCloseTasks()`.
    fn stop_pre_close_tasks(&mut self);

    /// `RunIdleTasks(long_idle)`.
    fn run_idle_tasks(&mut self, long_idle: bool);

    /// `EstimateSize(write_in_progress)`.
    fn estimate_size(&self, write_in_progress: bool) -> u64;

    /// `DatabaseExists(name)`.
    fn database_exists(&mut self, name: &[u16]) -> StatusOr<bool>;

    /// `GetDatabaseNamesAndVersions()`.
    fn get_database_names_and_versions(&mut self) -> StatusOr<Vec<IDBNameAndVersion>>;

    /// `CreateOrOpenDatabase(name)`.
    fn create_or_open_database(&mut self, name: &[u16]) -> StatusOr<Box<dyn Database<T>>>;

    /// `GetIdentifierForMemoryDump()`.
    fn get_identifier_for_memory_dump(&mut self) -> usize;

    /// `ReportMemoryUsage(pmd, dump_name)`. The result says whether it reported.
    fn report_memory_usage(&mut self, pmd: &mut T::MemoryDump, dump_name: &str) -> bool;

    /// `FlushForTesting()`.
    fn flush_for_testing(&mut self);
}
