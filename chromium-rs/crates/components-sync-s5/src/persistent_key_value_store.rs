// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/public/persistent_key_value_store.h` and `.cc`.

/// `PersistentKeyValueStore::Result`: the outcome of one operation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Result {
    /// Whether the operation succeeded. Failure may be due to a low level
    /// database error, or a missing key or value pair. Defaults to false.
    pub success: bool,
    /// For `get` operations, the value of the key, if it exists. The value is
    /// bytes, since the C++ `std::string` may hold any bytes.
    pub get_result: Option<Vec<u8>>,
}

/// `PersistentKeyValueStore::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(Result)>;

/// `PersistentKeyValueStore`: a generic persistent key-value cache. Its size is
/// limited by the feed configuration. Once the values exceed that size, the
/// older keys are evicted. The age of a key is set only by the last `put`.
pub trait PersistentKeyValueStore {
    /// Erases all data in the store.
    fn clear_all(&mut self, callback: ResultCallback);

    /// Writes or overwrites a key and value pair. Keys and values are bytes, as
    /// the C++ `std::string` may hold any bytes.
    fn put(&mut self, key: &[u8], value: &[u8], callback: ResultCallback);

    /// Gets a value by key.
    fn get(&mut self, key: &[u8], callback: ResultCallback);

    /// Deletes a value by key.
    fn delete(&mut self, key: &[u8], callback: ResultCallback);
}
