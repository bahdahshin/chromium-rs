// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/memory_bank/noop_memory_bank.h` and
//! `noop_memory_bank.cc`.

use std::rc::Rc;

use chrome_browser_s14::memory_bank_entry::MemoryBankEntry;

use crate::memory_bank::{
    GetEntriesCallback, GetStringsCallback, MemoryBank, MemoryBankObserver,
    OperationCompleteCallback,
};

/// `context_hub::NoOpMemoryBank`: a memory bank for when the MemoryBanks feature
/// flag is disabled. Every operation is a no-op that runs its callback at once.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpMemoryBank;

impl NoOpMemoryBank {
    /// `NoOpMemoryBank()`.
    pub fn new() -> Self {
        Self
    }
}

impl MemoryBank for NoOpMemoryBank {
    fn add_observer(&mut self, _observer: &Rc<dyn MemoryBankObserver>) {}

    fn remove_observer(&mut self, _observer: &Rc<dyn MemoryBankObserver>) {}

    fn save_memory_bank_entry(
        &mut self,
        _entry: MemoryBankEntry,
        callback: OperationCompleteCallback,
    ) {
        if let Some(callback) = callback {
            callback(false);
        }
    }

    fn update_entry_annotations(
        &mut self,
        _id: i64,
        _tags: Vec<String>,
        _note: Option<String>,
        _collection: Option<String>,
        callback: OperationCompleteCallback,
    ) {
        if let Some(callback) = callback {
            callback(false);
        }
    }

    fn get_all_entries(&self, callback: GetEntriesCallback) {
        if let Some(callback) = callback {
            callback(Vec::new());
        }
    }

    fn get_entries_by_ids(&self, _ids: &[i64], callback: GetEntriesCallback) {
        if let Some(callback) = callback {
            callback(Vec::new());
        }
    }

    fn delete_entries(&mut self, _ids: &[i64], callback: OperationCompleteCallback) {
        if let Some(callback) = callback {
            callback(false);
        }
    }

    fn get_all_tags(&self, callback: GetStringsCallback) {
        if let Some(callback) = callback {
            callback(&[]);
        }
    }

    fn get_all_collections(&self, callback: GetStringsCallback) {
        if let Some(callback) = callback {
            callback(&[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s14::memory_bank_entry::MemoryBankType;
    use std::cell::Cell;
    use std::rc::Rc;
    use url_parse_s1::gurl;

    #[test]
    fn mutations_report_failure_and_reads_are_empty() {
        let mut bank = NoOpMemoryBank::new();
        let entry = MemoryBankEntry::new(
            MemoryBankType::Tab,
            gurl("https://example.com/"),
            "Example".to_string(),
            None,
            None,
        );

        let saved = Rc::new(Cell::new(None));
        let saved_clone = Rc::clone(&saved);
        bank.save_memory_bank_entry(entry, Some(Box::new(move |ok| saved_clone.set(Some(ok)))));
        assert_eq!(saved.get(), Some(false));

        let deleted = Rc::new(Cell::new(None));
        let deleted_clone = Rc::clone(&deleted);
        bank.delete_entries(
            &[1, 2],
            Some(Box::new(move |ok| deleted_clone.set(Some(ok)))),
        );
        assert_eq!(deleted.get(), Some(false));

        let counted = Rc::new(Cell::new(usize::MAX));
        let counted_clone = Rc::clone(&counted);
        bank.get_all_entries(Some(Box::new(move |entries| {
            counted_clone.set(entries.len())
        })));
        assert_eq!(counted.get(), 0);
    }

    #[test]
    fn missing_callbacks_are_not_run() {
        let mut bank = NoOpMemoryBank;
        bank.delete_entries(&[1], None);
        bank.get_all_tags(None);
    }
}
