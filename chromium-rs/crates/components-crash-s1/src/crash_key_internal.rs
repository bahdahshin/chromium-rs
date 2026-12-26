// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key_internal.h`.
//!
//! The C++ header uses Breakpad's `NonAllocatingMap`, which is third-party code
//! that no crate of this port has. Here it is the trait `TransitionalCrashKeyStorage`,
//! which the embedder supplies. The storage is per thread, as the rules of this
//! port require for global state.

use std::cell::RefCell;

/// The size of a key, including the NUL byte, in the storage.
pub const CRASH_KEY_STORAGE_KEY_SIZE: usize = 40;
/// The number of entries in the storage.
pub const CRASH_KEY_STORAGE_NUM_ENTRIES: usize = 200;
/// The size of a value, including the NUL byte, in the storage.
pub const CRASH_KEY_STORAGE_VALUE_SIZE: usize = 128;

/// The storage of crash keys for clients that do not use Crashpad (Breakpad).
///
/// The contract of the C++ `NonAllocatingMap` that the port relies on:
/// - `set_key_value()` stores `key` with `value`, and returns the index of the
///   entry, or `CRASH_KEY_STORAGE_NUM_ENTRIES` if the storage is full.
/// - A value is stored up to its first NUL byte, and at most
///   `CRASH_KEY_STORAGE_VALUE_SIZE - 1` bytes.
/// - `remove_at_index()` with `CRASH_KEY_STORAGE_NUM_ENTRIES` does nothing.
pub trait TransitionalCrashKeyStorage {
    /// Stores `key` with `value` in a free entry, and returns its index.
    fn set_key_value(&mut self, key: &str, value: &[u8]) -> usize;
    /// Replaces the value of the entry at `index`.
    fn set_value_at_index(&mut self, index: usize, value: &[u8]);
    /// Frees the entry at `index`.
    fn remove_at_index(&mut self, index: usize);
    /// Returns the value stored for `key`, if there is one.
    fn get_value_for_key(&self, key: &str) -> Option<Vec<u8>>;
    /// Returns the number of entries in use. Used by tests and diagnostics.
    fn entry_count(&self) -> usize;
}

thread_local! {
    static CRASH_KEY_STORAGE: RefCell<Option<Box<dyn TransitionalCrashKeyStorage>>> =
        const { RefCell::new(None) };
}

/// Installs `storage` for this thread, or removes the storage with `None`. The
/// previous storage is dropped after the slot is released, because dropping it
/// can run code.
pub(crate) fn replace_crash_key_storage(storage: Option<Box<dyn TransitionalCrashKeyStorage>>) {
    let previous = CRASH_KEY_STORAGE.with(|slot| slot.replace(storage));
    drop(previous);
}

/// Returns true if storage is installed for this thread.
pub(crate) fn crash_key_storage_is_installed() -> bool {
    CRASH_KEY_STORAGE.with(|slot| slot.borrow().is_some())
}

/// Runs `f` with the storage of this thread. Returns None if no storage is
/// installed. `f` must not install or remove storage.
pub(crate) fn with_crash_key_storage<R>(
    f: impl FnOnce(&mut dyn TransitionalCrashKeyStorage) -> R,
) -> Option<R> {
    CRASH_KEY_STORAGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        slot.as_mut().map(|storage| f(storage.as_mut()))
    })
}
