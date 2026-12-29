// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_proto_db/session_proto_storage.h`. The class is a
//! template interface, so it is a trait with the type parameter `T`.
//!
//! Keys are byte strings, as C++ `std::string` may hold any bytes.

/// `SessionProtoStorage<T>::KeyAndValue`.
pub type KeyAndValue<T> = (Vec<u8>, T);

/// `SessionProtoStorage<T>::ContentEntry`: `ProtoDatabase<T>::KeyEntryVector`.
pub type ContentEntry<T> = Vec<KeyAndValue<T>>;

/// `SessionProtoStorage<T>::LoadCallback`. Receives whether the operation
/// succeeded, and the entries.
pub type LoadCallback<T> = Box<dyn FnOnce(bool, Vec<KeyAndValue<T>>)>;

/// `SessionProtoStorage<T>::OperationCallback`. Receives whether the operation
/// succeeded.
pub type OperationCallback = Box<dyn FnOnce(bool)>;

/// `SessionProtoStorage<T>`.
pub trait SessionProtoStorage<T> {
    /// `LoadOneEntry()`: loads the entry for `key`.
    fn load_one_entry(&self, key: &[u8], callback: LoadCallback<T>);

    /// `LoadAllEntries()`: loads all entries of the database.
    fn load_all_entries(&self, callback: LoadCallback<T>);

    /// `LoadContentWithPrefix()`: loads the entries whose key starts with
    /// `key_prefix`.
    fn load_content_with_prefix(&self, key_prefix: &[u8], callback: LoadCallback<T>);

    /// `PerformMaintenance()`: deletes the keys that contain
    /// `key_substring_to_match`, except the keys in `keys_to_keep`.
    fn perform_maintenance(
        &self,
        keys_to_keep: &[Vec<u8>],
        key_substring_to_match: &[u8],
        callback: OperationCallback,
    );

    /// `InsertContent()`: inserts `value` for `key`.
    fn insert_content(&self, key: &[u8], value: &T, callback: OperationCallback);

    /// `DeleteOneEntry()`: deletes the entry with `key`.
    fn delete_one_entry(&self, key: &[u8], callback: OperationCallback);

    /// `UpdateEntries()`. A `None` in place of a C++ null `unique_ptr` means
    /// that there is nothing to update or to remove.
    fn update_entries(
        &self,
        entries_to_update: Option<Vec<KeyAndValue<T>>>,
        keys_to_remove: Option<Vec<Vec<u8>>>,
        callback: OperationCallback,
    );

    /// `DeleteContentWithPrefix()`: deletes the entries whose key starts with
    /// `key_prefix`.
    fn delete_content_with_prefix(&self, key_prefix: &[u8], callback: OperationCallback);

    /// `DeleteAllContent()`.
    fn delete_all_content(&self, callback: OperationCallback);

    /// `Destroy()`: destroys the cached instance of the database.
    fn destroy(&self);
}
