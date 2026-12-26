// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/public/proto_database.{h,cc}`.
//!
//! `ProtoDatabase` is an interface. Its implementation, and the LevelDB
//! options type `leveldb_env::Options`, are not in the crates yet. The
//! implementation's associated types stand for them.
//!
//! Callbacks run where the C++ runs them, which the implementation decides.
//! A `std::unique_ptr` argument that C++ can leave null is an `Option`.
//!
//! Keys and serialized values are `std::string` in C++, which can hold any
//! bytes. They are `Vec<u8>` and `&[u8]` here, so no key is lost or changed by
//! a conversion to UTF-8.

use std::collections::BTreeMap;
use std::rc::Rc;

/// `leveldb_proto::Enums::InitStatus`. The values are not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitStatus {
    /// Failed to migrate between shared and unique databases, or failed to
    /// create a database that did not exist.
    Error = -1,
    /// Internal state. Never returned to clients.
    NotInitialized = 0,
    /// LevelDB initialized.
    Ok = 1,
    /// The database was corrupt. The unique database never returns this.
    Corrupt = 2,
    /// Invalid arguments, or the platform does not support LevelDB.
    InvalidOperation = 3,
}

/// `leveldb_proto::Enums::KeyIteratorAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyIteratorAction {
    /// Load the current entry and continue scanning.
    LoadAndContinue = 0,
    /// Skip the current entry and continue scanning.
    SkipAndContinue = 1,
    /// Load the current entry and stop scanning.
    LoadAndStop = 2,
    /// Skip the current entry and stop scanning.
    SkipAndStop = 3,
}

/// `leveldb_proto::Callbacks::InitCallback`.
pub type InitCallback = Box<dyn FnOnce(bool)>;
/// `leveldb_proto::Callbacks::InitStatusCallback`.
pub type InitStatusCallback = Box<dyn FnOnce(InitStatus)>;
/// `leveldb_proto::Callbacks::UpdateCallback`.
pub type UpdateCallback = Box<dyn FnOnce(bool)>;
/// `leveldb_proto::Callbacks::LoadKeysCallback`: the keys.
pub type LoadKeysCallback = Box<dyn FnOnce(bool, Option<Vec<Vec<u8>>>)>;
/// `leveldb_proto::Callbacks::DestroyCallback`.
pub type DestroyCallback = Box<dyn FnOnce(bool)>;
/// `leveldb_proto::Callbacks::LoadCallback`: the serialized entries.
pub type LoadCallback = Box<dyn FnOnce(bool, Option<Vec<Vec<u8>>>)>;
/// `leveldb_proto::Callbacks::GetCallback`: the serialized entry.
pub type GetCallback = Box<dyn FnOnce(bool, Option<Vec<u8>>)>;
/// `leveldb_proto::Callbacks::LoadKeysAndEntriesCallback`: the serialized
/// entries, by key.
pub type LoadKeysAndEntriesCallback = Box<dyn FnOnce(bool, Option<BTreeMap<Vec<u8>, Vec<u8>>>)>;

/// `leveldb_proto::Callbacks::Internal<T>::LoadCallback`.
pub type InternalLoadCallback<T> = Box<dyn FnOnce(bool, Option<Vec<T>>)>;
/// `leveldb_proto::Callbacks::Internal<T>::GetCallback`.
pub type InternalGetCallback<T> = Box<dyn FnOnce(bool, Option<T>)>;
/// `leveldb_proto::Callbacks::Internal<T>::LoadKeysAndEntriesCallback`.
pub type InternalLoadKeysAndEntriesCallback<T> =
    Box<dyn FnOnce(bool, Option<BTreeMap<Vec<u8>, T>>)>;

/// `leveldb_proto::Util::Internal<T>::KeyEntryVector`: key and value pairs.
pub type KeyEntryVector<T> = Vec<(Vec<u8>, T)>;

/// `leveldb_proto::KeyFilter`. A repeating callback, so it can be shared.
pub type KeyFilter = Rc<dyn Fn(&[u8]) -> bool>;

/// `leveldb_proto::KeyIteratorController`.
pub type KeyIteratorController = Rc<dyn Fn(&[u8]) -> KeyIteratorAction>;

/// `leveldb_proto::ProtoDatabase<P, T>`. Each method is asynchronous in C++,
/// and calls `callback` when it completes.
pub trait ProtoDatabase<P, T = P> {
    /// The read options of `leveldb::ReadOptions`.
    type ReadOptions;
    /// The options of `leveldb_env::Options`, for a unique database.
    type DbOptions;

    /// `Init(callback)`.
    fn init(&mut self, callback: InitStatusCallback);

    /// `Init(unique_db_options, callback)`. The options are used only when a
    /// unique database is loaded.
    fn init_with_options(
        &mut self,
        unique_db_options: &Self::DbOptions,
        callback: InitStatusCallback,
    );

    /// `UpdateEntries`: saves `entries_to_save` and deletes `keys_to_remove`.
    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    );

    /// `UpdateEntriesWithRemoveFilter`: deletes the entries that match
    /// `delete_key_filter`, then saves `entries_to_save`. An entry to save is
    /// kept even if it matches the filter.
    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    );

    /// `LoadEntries`: loads every entry.
    fn load_entries(&mut self, callback: InternalLoadCallback<T>);

    /// `LoadEntriesWithFilter`: loads the entries whose key matches `filter`.
    fn load_entries_with_filter(&mut self, filter: &KeyFilter, callback: InternalLoadCallback<T>);

    /// `LoadEntriesWithFilter` with read options and a key prefix.
    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        options: &Self::ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadCallback<T>,
    );

    /// `LoadKeysAndEntries`.
    fn load_keys_and_entries(&mut self, callback: InternalLoadKeysAndEntriesCallback<T>);

    /// `LoadKeysAndEntriesWithFilter`.
    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<T>,
    );

    /// `LoadKeysAndEntriesWithFilter` with read options and a key prefix.
    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        filter: &KeyFilter,
        options: &Self::ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<T>,
    );

    /// `LoadKeysAndEntriesInRange`: keys with `start <= key <= end`.
    fn load_keys_and_entries_in_range(
        &mut self,
        start: &[u8],
        end: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<T>,
    );

    /// `LoadKeysAndEntriesWhile`: scans in key order from `start`, and the
    /// controller says for each key whether to load it and whether to go on.
    fn load_keys_and_entries_while(
        &mut self,
        start: &[u8],
        controller: &KeyIteratorController,
        callback: InternalLoadKeysAndEntriesCallback<T>,
    );

    /// `LoadKeys`: loads every key.
    fn load_keys(&mut self, callback: LoadKeysCallback);

    /// `GetEntry`: loads the entry for `key`. `None` means there is no such
    /// entry, and the success flag is still true.
    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<T>);

    /// `Destroy`: destroys the database.
    fn destroy(&mut self, callback: DestroyCallback);
}

/// The options that `CreateSimpleOptions` sets. Stands for
/// `leveldb_env::Options`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpleOptions {
    pub create_if_missing: bool,
    /// Zero means the minimum.
    pub max_open_files: i32,
    pub write_buffer_size: usize,
}

/// `kDatabaseWriteBufferSizeBytes`.
const DATABASE_WRITE_BUFFER_SIZE_BYTES: usize = 512 * 1024;
/// `kDatabaseWriteBufferSizeBytesForLowEndDevice`.
const DATABASE_WRITE_BUFFER_SIZE_BYTES_FOR_LOW_END_DEVICE: usize = 128 * 1024;

/// `CreateSimpleOptions()`. `is_low_end_device` is what
/// `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()` returns. The
/// C++ reads it once, into a static, and the caller passes the same value each
/// time here.
pub fn create_simple_options(is_low_end_device: bool) -> SimpleOptions {
    SimpleOptions {
        create_if_missing: true,
        max_open_files: 0,
        write_buffer_size: if is_low_end_device {
            DATABASE_WRITE_BUFFER_SIZE_BYTES_FOR_LOW_END_DEVICE
        } else {
            DATABASE_WRITE_BUFFER_SIZE_BYTES
        },
    }
}
