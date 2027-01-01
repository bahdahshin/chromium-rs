// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/memory_bank/memory_bank.h`.
//!
//! The header is the interface of the memory bank. Its two implementations are
//! in other files, so this file is the traits [`MemoryBank`] and
//! [`MemoryBankObserver`], with the default bodies of the observer methods.
//! The entries are [`MemoryBankEntry`] of `chrome-browser-s14`. The C++ raw
//! observer pointers are `Rc`s here, and the C++ `base::OnceCallback` values are
//! boxed `FnOnce`s. The mutating methods take `&self`, as the implementations
//! keep their state in cells.

use std::rc::Rc;

use chrome_browser_s14::memory_bank_entry::MemoryBankEntry;

/// `MemoryBank::Observer`. Each method has an empty default body, as in C++.
pub trait MemoryBankObserver {
    /// Called when `entry` is saved. If an entry with the same ID already
    /// exists, it has been replaced by `entry`.
    fn on_memory_bank_entry_added(&self, _entry: &MemoryBankEntry) {}

    /// Called when the annotations of the entry with `id` are updated. The given
    /// annotations replace the previous ones.
    fn on_memory_bank_entry_updated(
        &self,
        _id: i64,
        _tags: &[String],
        _note: Option<&str>,
        _collection: Option<&str>,
    ) {
    }

    /// Called when entries are deleted. `ids` may contain IDs that did not match
    /// an existing entry, which observers should ignore.
    fn on_memory_bank_entries_deleted(&self, _ids: &[i64]) {}
}

/// `MemoryBank::OperationCompleteCallback`.
pub type OperationCompleteCallback = Box<dyn FnOnce(bool)>;

/// `MemoryBank::GetEntriesCallback`.
pub type GetEntriesCallback = Box<dyn FnOnce(Vec<MemoryBankEntry>)>;

/// `MemoryBank::GetStringsCallback`.
pub type GetStringsCallback = Box<dyn FnOnce(&[String])>;

/// The interface of a memory bank.
pub trait MemoryBank {
    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn MemoryBankObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn MemoryBankObserver>);

    /// Saves or updates an entry in the memory bank.
    fn save_memory_bank_entry(&self, entry: MemoryBankEntry, callback: OperationCompleteCallback);

    /// Updates the annotations (tags, note, collection) for an existing entry.
    fn update_entry_annotations(
        &self,
        id: i64,
        tags: Vec<String>,
        note: Option<String>,
        collection: Option<String>,
        callback: OperationCompleteCallback,
    );

    /// Deletes entries from the memory bank.
    fn delete_entries(&self, ids: &[i64], callback: OperationCompleteCallback);

    /// Returns all entries from the memory bank via the callback.
    fn get_all_entries(&self, callback: GetEntriesCallback);

    /// Returns entries for the given IDs from the memory bank via the callback.
    fn get_entries_by_ids(&self, ids: &[i64], callback: GetEntriesCallback);

    /// Returns all unique tags from the memory bank via the callback.
    fn get_all_tags(&self, callback: GetStringsCallback);

    /// Returns all unique collections from the memory bank via the callback.
    fn get_all_collections(&self, callback: GetStringsCallback);
}
