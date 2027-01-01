// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface of `chrome/browser/context_hub/memory_bank/memory_bank.h`.
//!
//! That header is in `chrome-browser-s33`, which is not ported yet, so this
//! crate has its own copy of the interface, with the same methods and the same
//! observer calls. The implementations in this crate are
//! [`InMemoryMemoryBank`](crate::in_memory_memory_bank::InMemoryMemoryBank) and
//! [`NoOpMemoryBank`](crate::noop_memory_bank::NoOpMemoryBank).
//!
//! A C++ callback that may be null is an `Option`. The C++ checks `if (callback)`
//! before it runs one, and the Rust code does the same.

use std::rc::Rc;

use chrome_browser_s14::memory_bank_entry::MemoryBankEntry;

/// `MemoryBank::OperationCompleteCallback`: `OnceCallback<void(bool)>`.
pub type OperationCompleteCallback = Option<Box<dyn FnOnce(bool)>>;

/// `MemoryBank::GetEntriesCallback`: `OnceCallback<void(std::vector<MemoryBankEntry>)>`.
pub type GetEntriesCallback = Option<Box<dyn FnOnce(Vec<MemoryBankEntry>)>>;

/// `MemoryBank::GetStringsCallback`: `OnceCallback<void(const std::vector<std::string>&)>`.
pub type GetStringsCallback = Option<Box<dyn FnOnce(&[String])>>;

/// `MemoryBank::Observer`. Each method has an empty default, as in C++.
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

/// `context_hub::MemoryBank`.
pub trait MemoryBank {
    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&mut self, observer: &Rc<dyn MemoryBankObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&mut self, observer: &Rc<dyn MemoryBankObserver>);

    /// `SaveMemoryBankEntry`: saves or updates an entry in the memory bank.
    fn save_memory_bank_entry(
        &mut self,
        entry: MemoryBankEntry,
        callback: OperationCompleteCallback,
    );

    /// `UpdateEntryAnnotations`: updates the annotations (tags, note, collection)
    /// of an existing entry.
    fn update_entry_annotations(
        &mut self,
        id: i64,
        tags: Vec<String>,
        note: Option<String>,
        collection: Option<String>,
        callback: OperationCompleteCallback,
    );

    /// `GetAllEntries`: returns all entries from the memory bank via the callback.
    fn get_all_entries(&self, callback: GetEntriesCallback);

    /// `GetEntriesByIds`: returns the entries for the given IDs via the callback.
    fn get_entries_by_ids(&self, ids: &[i64], callback: GetEntriesCallback);

    /// `DeleteEntries`: deletes entries from the memory bank.
    fn delete_entries(&mut self, ids: &[i64], callback: OperationCompleteCallback);

    /// `GetAllTags`: returns all unique tags via the callback.
    fn get_all_tags(&self, callback: GetStringsCallback);

    /// `GetAllCollections`: returns all unique collections via the callback.
    fn get_all_collections(&self, callback: GetStringsCallback);
}
