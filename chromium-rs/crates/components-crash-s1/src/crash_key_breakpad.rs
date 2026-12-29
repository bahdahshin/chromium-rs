// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key_breakpad.cc`, and of the
//! Breakpad part of `crash_key.h`.
//!
//! This file is for CastOS, which still uses Breakpad. A value that is longer
//! than one storage slot is split into chunks named `name__1` to `name__N`, which
//! the crash collector joins again. The storage is `TransitionalCrashKeyStorage`
//! from `crash_key_internal`, which the embedder supplies.
//!
//! The C++ `CrashKeyStringBreakpad<N>` is `CrashKeyStringBreakpad<N>` here. It
//! has a different type from `crash_key::CrashKeyString<N>`, which is the
//! Crashpad key that Linux uses.

use std::sync::{Mutex, MutexGuard};

use crate::crash_key::CrashKeyLike;
use crate::crash_key_internal::{
    replace_crash_key_storage, with_crash_key_storage, TransitionalCrashKeyStorage,
    CRASH_KEY_STORAGE_KEY_SIZE, CRASH_KEY_STORAGE_NUM_ENTRIES, CRASH_KEY_STORAGE_VALUE_SIZE,
};

/// The index that means "this chunk is not stored". It is the number of entries.
const UNSET_STORAGE_SLOT_SENTINEL: usize = CRASH_KEY_STORAGE_NUM_ENTRIES;

/// Installs the storage of crash keys for this thread, or removes it with `None`.
/// Replaces `GetCrashKeyStorage()`, which creates the storage in C++.
pub fn install_crash_key_storage(storage: Option<Box<dyn TransitionalCrashKeyStorage>>) {
    replace_crash_key_storage(storage);
}

/// Returns true if the storage of crash keys is installed for this thread. The
/// crash keys do nothing without storage.
pub fn crash_key_storage_is_installed() -> bool {
    crate::crash_key_internal::crash_key_storage_is_installed()
}

/// Removes the storage of this thread. This is
/// `ResetCrashKeyStorageForTesting()`.
pub fn reset_crash_key_storage_for_testing() {
    replace_crash_key_storage(None);
}

/// The base of a Breakpad crash key. It has the name and the indexes of its
/// storage entries, one per chunk. The indexes are created on first use.
#[derive(Debug)]
pub struct CrashKeyStringImpl {
    name: &'static str,
    chunk_count: usize,
    /// If a chunk is set, its index in the storage. Otherwise the sentinel.
    indexes: Mutex<Vec<usize>>,
}

impl CrashKeyStringImpl {
    /// Creates a key with `chunk_count` storage slots. `chunk_count` is at least 1.
    pub const fn new(name: &'static str, chunk_count: usize) -> Self {
        Self {
            name,
            chunk_count,
            indexes: Mutex::new(Vec::new()),
        }
    }

    fn lock_indexes(&self) -> MutexGuard<'_, Vec<usize>> {
        let mut indexes = self
            .indexes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if indexes.len() != self.chunk_count {
            *indexes = vec![UNSET_STORAGE_SLOT_SENTINEL; self.chunk_count];
        }
        indexes
    }

    /// Sets the value. A value longer than the key's slots is truncated.
    pub fn set(&self, value: &[u8]) {
        // The key is at most this long, with its NUL byte.
        debug_assert!(self.name.len() < CRASH_KEY_STORAGE_KEY_SIZE);
        let mut indexes = self.lock_indexes();
        let name = self.name;
        with_crash_key_storage(|storage| set_chunks(name, &mut indexes, storage, value));
    }

    /// Clears the value, and frees every storage entry of the key.
    pub fn clear(&self) {
        let mut indexes = self.lock_indexes();
        with_crash_key_storage(|storage| clear_chunks(&mut indexes, storage));
    }

    /// Returns true if the first chunk is stored.
    pub fn is_set(&self) -> bool {
        self.lock_indexes()
            .first()
            .is_some_and(|&index| index != UNSET_STORAGE_SLOT_SENTINEL)
    }

    #[cfg(test)]
    fn indexes_for_test(&self) -> Vec<usize> {
        self.lock_indexes().clone()
    }
}

/// Stores `value` in the chunks of `indexes`, as `CrashKeyStringImpl::Set()` does.
fn set_chunks(
    name: &str,
    indexes: &mut [usize],
    storage: &mut dyn TransitionalCrashKeyStorage,
    value: &[u8],
) {
    let max_length = indexes.len() * CRASH_KEY_STORAGE_VALUE_SIZE;
    let value = value.get(..max_length).unwrap_or(value);
    let first_is_set = |indexes: &[usize]| {
        indexes
            .first()
            .is_some_and(|&index| index != UNSET_STORAGE_SLOT_SENTINEL)
    };

    // A key with one slot is stored directly.
    if indexes.len() == 1 {
        if first_is_set(indexes) {
            storage.set_value_at_index(indexes[0], value);
        } else {
            indexes[0] = storage.set_key_value(name, value);
        }
        return;
    }

    // A value that fits in one slot must not use the chunk name. The first
    // chunk is then stored under the plain name.
    if value.len() < CRASH_KEY_STORAGE_VALUE_SIZE - 1 {
        let second_is_set = indexes
            .get(1)
            .is_some_and(|&index| index != UNSET_STORAGE_SLOT_SENTINEL);
        if second_is_set {
            // It was chunked before, so clear all the chunks first.
            clear_chunks(indexes, storage);
            indexes[0] = storage.set_key_value(name, value);
        } else if first_is_set(indexes) {
            // The single entry was set before.
            storage.set_value_at_index(indexes[0], value);
        } else {
            // The key was not set before.
            indexes[0] = storage.set_key_value(name, value);
        }
        return;
    }

    // If the key was set with one slot only, its name changes from `name` to
    // `name__1`, so the old entry is removed.
    let second_is_unset = indexes
        .get(1)
        .is_none_or(|&index| index == UNSET_STORAGE_SLOT_SENTINEL);
    if first_is_set(indexes) && second_is_unset {
        storage.remove_at_index(indexes[0]);
        indexes[0] = UNSET_STORAGE_SLOT_SENTINEL;
    }

    // Split the value into chunks named `name__1` to `name__N`. A chunk holds
    // one byte less than a slot, because the storage adds the NUL byte.
    let mut offset = 0;
    for (chunk_number, slot) in indexes.iter_mut().enumerate() {
        if offset >= value.len() {
            storage.remove_at_index(*slot);
            *slot = UNSET_STORAGE_SLOT_SENTINEL;
            continue;
        }
        let end = value.len().min(offset + CRASH_KEY_STORAGE_VALUE_SIZE - 1);
        let chunk = value.get(offset..end).unwrap_or(&[]);
        offset = end;

        if *slot == UNSET_STORAGE_SLOT_SENTINEL {
            let chunk_name = format!("{}__{}", name, chunk_number + 1);
            *slot = storage.set_key_value(&chunk_name, chunk);
        } else {
            storage.set_value_at_index(*slot, chunk);
        }
    }
}

/// Frees every storage entry of `indexes`, and marks them unset.
fn clear_chunks(indexes: &mut [usize], storage: &mut dyn TransitionalCrashKeyStorage) {
    for slot in indexes.iter_mut() {
        storage.remove_at_index(*slot);
        *slot = UNSET_STORAGE_SLOT_SENTINEL;
    }
}

/// A crash key that is stored in the Breakpad storage, with room for
/// `MAX_LENGTH` bytes of value. It has one storage slot for each 128 bytes,
/// plus one more.
#[derive(Debug)]
pub struct CrashKeyStringBreakpad<const MAX_LENGTH: usize> {
    base: CrashKeyStringImpl,
}

impl<const MAX_LENGTH: usize> CrashKeyStringBreakpad<MAX_LENGTH> {
    /// The number of storage slots: `MAX_LENGTH / slot size + 1`.
    pub const CHUNK_COUNT: usize = MAX_LENGTH / CRASH_KEY_STORAGE_VALUE_SIZE + 1;

    /// Creates a key that is not set.
    pub const fn new(name: &'static str) -> Self {
        Self {
            base: CrashKeyStringImpl::new(name, Self::CHUNK_COUNT),
        }
    }

    pub fn set(&self, value: &[u8]) {
        self.base.set(value);
    }

    pub fn clear(&self) {
        self.base.clear();
    }

    pub fn is_set(&self) -> bool {
        self.base.is_set()
    }

    #[cfg(test)]
    fn indexes_for_test(&self) -> Vec<usize> {
        self.base.indexes_for_test()
    }
}

impl<const MAX_LENGTH: usize> CrashKeyLike for CrashKeyStringBreakpad<MAX_LENGTH> {
    fn set(&self, value: &[u8]) {
        CrashKeyStringBreakpad::set(self, value);
    }

    fn clear(&self) {
        CrashKeyStringBreakpad::clear(self);
    }
}

impl CrashKeyLike for CrashKeyStringImpl {
    fn set(&self, value: &[u8]) {
        CrashKeyStringImpl::set(self, value);
    }

    fn clear(&self) {
        CrashKeyStringImpl::clear(self);
    }
}

/// Returns the value stored for `key_name`, or an empty value. On Breakpad, a
/// long value is stored in chunks, which must be read one by one with the names
/// `<key name>__1`, `<key name>__2`, and so on.
pub fn get_crash_key_value(key_name: &str) -> Vec<u8> {
    with_crash_key_storage(|storage| storage.get_value_for_key(key_name))
        .flatten()
        .unwrap_or_default()
}

/// Initializes the crash key subsystem: installs the base crash key support.
/// Safe to call several times.
pub fn initialize_crash_keys() {
    crate::crash_key_base_support::initialize_crash_key_base_support();
}

/// Initializes the crash keys for tests.
pub fn initialize_crash_keys_for_testing() {
    initialize_crash_keys();
}

/// Resets the storage and the base crash key support.
pub fn reset_crash_keys_for_testing() {
    reset_crash_key_storage_for_testing();
    crate::crash_key_base_support::set_crash_key_implementation(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A storage in memory, with the behaviour of the Breakpad storage that the
    /// port relies on: a fixed number of entries, values cut at the first NUL
    /// byte and at 127 bytes.
    #[derive(Default)]
    struct FakeStorage {
        entries: Vec<Option<(String, Vec<u8>)>>,
    }

    impl FakeStorage {
        fn new() -> Self {
            Self {
                entries: vec![None; CRASH_KEY_STORAGE_NUM_ENTRIES],
            }
        }

        fn stored(value: &[u8]) -> Vec<u8> {
            let until_nul = value.split(|&byte| byte == 0).next().unwrap_or(&[]);
            until_nul
                .get(..CRASH_KEY_STORAGE_VALUE_SIZE - 1)
                .unwrap_or(until_nul)
                .to_vec()
        }
    }

    impl TransitionalCrashKeyStorage for FakeStorage {
        fn set_key_value(&mut self, key: &str, value: &[u8]) -> usize {
            let Some(index) = self.entries.iter().position(|entry| entry.is_none()) else {
                return CRASH_KEY_STORAGE_NUM_ENTRIES;
            };
            if let Some(entry) = self.entries.get_mut(index) {
                *entry = Some((key.to_string(), Self::stored(value)));
            }
            index
        }

        fn set_value_at_index(&mut self, index: usize, value: &[u8]) {
            if let Some(Some((_, stored))) = self.entries.get_mut(index) {
                *stored = Self::stored(value);
            }
        }

        fn remove_at_index(&mut self, index: usize) {
            if let Some(entry) = self.entries.get_mut(index) {
                *entry = None;
            }
        }

        fn get_value_for_key(&self, key: &str) -> Option<Vec<u8>> {
            self.entries
                .iter()
                .flatten()
                .find_map(|(name, value)| (name == key).then(|| value.clone()))
        }

        fn entry_count(&self) -> usize {
            self.entries.iter().filter(|entry| entry.is_some()).count()
        }
    }

    /// Installs a fresh storage for this test thread.
    fn setup() {
        reset_crash_key_storage_for_testing();
        install_crash_key_storage(Some(Box::new(FakeStorage::new())));
        initialize_crash_keys();
        assert!(crash_key_storage_is_installed());
    }

    fn count() -> usize {
        with_crash_key_storage(|storage| storage.entry_count()).unwrap_or(0)
    }

    fn value_of(key: &str) -> Option<String> {
        get_crash_key_value_opt(key).map(|bytes| String::from_utf8_lossy(&bytes).to_string())
    }

    fn get_crash_key_value_opt(key: &str) -> Option<Vec<u8>> {
        with_crash_key_storage(|storage| storage.get_value_for_key(key)).flatten()
    }

    const SENTINEL: usize = CRASH_KEY_STORAGE_NUM_ENTRIES;

    #[test]
    fn constant_assertions() {
        assert_eq!(CRASH_KEY_STORAGE_VALUE_SIZE, 128);
    }

    #[test]
    fn allocation_creates_one_slot_per_chunk() {
        setup();
        let key1: CrashKeyStringBreakpad<32> = CrashKeyStringBreakpad::new("short");
        assert_eq!(key1.indexes_for_test(), vec![SENTINEL]);

        // An extra slot is made for a length equal to the value size.
        let key2: CrashKeyStringBreakpad<128> = CrashKeyStringBreakpad::new("extra");
        assert_eq!(key2.indexes_for_test(), vec![SENTINEL, SENTINEL]);

        let key3: CrashKeyStringBreakpad<395> = CrashKeyStringBreakpad::new("large");
        assert_eq!(
            key3.indexes_for_test(),
            vec![SENTINEL, SENTINEL, SENTINEL, SENTINEL]
        );
        reset_crash_key_storage_for_testing();
    }

    #[test]
    fn set_and_clear_single() {
        setup();
        let key: CrashKeyStringBreakpad<32> = CrashKeyStringBreakpad::new("test-key");
        assert_eq!(get_crash_key_value_opt("test-key"), None);
        assert_eq!(count(), 0);

        key.set(b"value");
        assert_eq!(count(), 1);
        assert_eq!(value_of("test-key").as_deref(), Some("value"));

        key.set(b"value 2");
        assert_eq!(count(), 1);
        assert_eq!(value_of("test-key").as_deref(), Some("value 2"));

        key.clear();
        assert_eq!(get_crash_key_value_opt("test-key"), None);
        assert_eq!(count(), 0);
        reset_crash_key_storage_for_testing();
    }

    #[test]
    fn set_chunked() {
        setup();
        let chunk1 = [b'A'; 128];
        let chunk2 = [b'B'; 128];
        let chunk3 = [b'C'; 128];
        let key: CrashKeyStringBreakpad<400> = CrashKeyStringBreakpad::new("chunky");
        assert_eq!(count(), 0);

        let mut big = Vec::new();
        big.extend_from_slice(&chunk1);
        big.extend_from_slice(&chunk2);
        big.extend_from_slice(&chunk3);
        key.set(&big);
        assert_eq!(count(), 4);
        // The storage adds a NUL byte, so no byte is lost when chunking.
        assert_eq!(value_of("chunky__1"), Some("A".repeat(127)));
        assert_eq!(value_of("chunky__2"), Some(format!("A{}", "B".repeat(126))));
        assert_eq!(
            value_of("chunky__3"),
            Some(format!("{}{}", "BB", "C".repeat(125)))
        );
        assert_eq!(value_of("chunky__4"), Some("CCC".to_string()));

        let chunk4 = [b'D'; 240];
        key.set(&chunk4);
        assert_eq!(count(), 2);
        assert_eq!(value_of("chunky__1"), Some("D".repeat(127)));
        assert_eq!(value_of("chunky__2"), Some("D".repeat(240 - 127)));
        assert_eq!(value_of("chunky__3"), None);

        key.clear();
        assert_eq!(count(), 0);
        reset_crash_key_storage_for_testing();
    }

    #[test]
    fn set_two_chunked() {
        setup();
        let key1: CrashKeyStringBreakpad<600> = CrashKeyStringBreakpad::new("big");
        let key2: CrashKeyStringBreakpad<256> = CrashKeyStringBreakpad::new("small");
        assert_eq!(count(), 0);

        key1.set(&[b'1'; 200]);
        assert_eq!(count(), 2);
        assert_eq!(value_of("big__1"), Some("1".repeat(127)));
        assert_eq!(value_of("big__2"), Some("1".repeat(73)));

        key2.set(&[b'2'; 256]);
        assert_eq!(count(), 5);
        assert_eq!(value_of("big__1"), Some("1".repeat(127)));
        assert_eq!(value_of("big__2"), Some("1".repeat(73)));
        assert_eq!(value_of("small__1"), Some("2".repeat(127)));
        assert_eq!(value_of("small__2"), Some("2".repeat(127)));
        assert_eq!(value_of("small__3"), Some("2".repeat(2)));

        key1.set(&[b'3'; 510]);
        assert_eq!(count(), 8);
        assert_eq!(value_of("big__1"), Some("3".repeat(127)));
        assert_eq!(value_of("big__2"), Some("3".repeat(127)));
        assert_eq!(value_of("big__3"), Some("3".repeat(127)));
        assert_eq!(value_of("big__4"), Some("3".repeat(127)));
        assert_eq!(value_of("big__5"), Some("3".repeat(2)));
        assert_eq!(value_of("small__1"), Some("2".repeat(127)));
        assert_eq!(value_of("small__2"), Some("2".repeat(127)));
        assert_eq!(value_of("small__3"), Some("2".repeat(2)));

        key2.clear();
        assert_eq!(count(), 5);
        assert_eq!(value_of("big__1"), Some("3".repeat(127)));
        assert_eq!(value_of("big__2"), Some("3".repeat(127)));
        assert_eq!(value_of("big__3"), Some("3".repeat(127)));
        assert_eq!(value_of("big__4"), Some("3".repeat(127)));
        assert_eq!(value_of("big__5"), Some("3".repeat(2)));
        reset_crash_key_storage_for_testing();
    }

    #[test]
    fn chunk_single_entry() {
        setup();
        let key: CrashKeyStringBreakpad<200> = CrashKeyStringBreakpad::new("split");
        assert_eq!(count(), 0);

        key.set(b"test");
        assert_eq!(count(), 1);
        assert_eq!(value_of("split").as_deref(), Some("test"));

        let mut long = vec![b'z'; 127];
        long.extend_from_slice(b"bloop");
        key.set(&long);
        assert_eq!(count(), 2);
        assert_eq!(value_of("split__1"), Some("z".repeat(127)));
        assert_eq!(value_of("split__2").as_deref(), Some("bloop"));

        key.set(b"abcdefg");
        assert_eq!(count(), 1);
        assert_eq!(value_of("split").as_deref(), Some("abcdefg"));

        key.set(b"hijklmnop");
        assert_eq!(count(), 1);
        assert_eq!(value_of("split").as_deref(), Some("hijklmnop"));
        reset_crash_key_storage_for_testing();
    }

    #[test]
    fn no_storage_means_no_op() {
        reset_crash_key_storage_for_testing();
        let key: CrashKeyStringBreakpad<32> = CrashKeyStringBreakpad::new("nothing");
        key.set(b"value");
        assert!(!key.is_set());
        assert!(get_crash_key_value("nothing").is_empty());
    }

    #[test]
    fn get_crash_key_value_reads_storage() {
        setup();
        let key: CrashKeyStringBreakpad<32> = CrashKeyStringBreakpad::new("read");
        key.set(b"stored");
        assert_eq!(get_crash_key_value("read"), b"stored".to_vec());
        reset_crash_key_storage_for_testing();
    }
}
