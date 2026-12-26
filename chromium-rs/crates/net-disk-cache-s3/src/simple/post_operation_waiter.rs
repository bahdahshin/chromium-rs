// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/post_operation_waiter.{h,cc}`: the table of
//! entries that have an operation in progress, such as a doom or an open by
//! hash, and the operations that wait for it.
//!
//! The C++ class is reference counted. Here the caller shares the table, for
//! example in an `Rc<RefCell<_>>`.

use std::collections::HashMap;

use net_http_s4::external::OnceClosure;

/// `SimplePostOperationWaiterTable`.
#[derive(Default)]
pub struct SimplePostOperationWaiterTable {
    /// `entries_pending_operation_`: the operations that wait for each entry
    /// that has an operation in progress.
    entries_pending_operation: HashMap<u64, Vec<OnceClosure>>,
}

impl SimplePostOperationWaiterTable {
    /// `SimplePostOperationWaiterTable()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OnOperationStart(entry_hash)`: the entry has an operation in progress,
    /// so new operations on it wait.
    ///
    /// # Panics
    ///
    /// If the entry already has an operation in progress, as the C++ `CHECK`
    /// fails.
    pub fn on_operation_start(&mut self, entry_hash: u64) {
        let inserted = !self.entries_pending_operation.contains_key(&entry_hash);
        assert!(
            inserted,
            "SimplePostOperationWaiterTable: entry already pending"
        );
        self.entries_pending_operation
            .insert(entry_hash, Vec::new());
    }

    /// `OnOperationComplete(entry_hash)`: the operation on the entry is done,
    /// and the operations that waited for it run now, in order. The table is
    /// not borrowed by the callbacks, which are taken out first, so they may
    /// use the table.
    ///
    /// # Panics
    ///
    /// If the entry has no operation in progress, as the C++ `CHECK` fails.
    pub fn on_operation_complete(&mut self, entry_hash: u64) {
        let to_handle_waiters = self.entries_pending_operation.remove(&entry_hash);
        assert!(
            to_handle_waiters.is_some(),
            "SimplePostOperationWaiterTable: entry not pending"
        );
        for post_operation in to_handle_waiters.unwrap_or_default() {
            post_operation();
        }
    }

    /// `Find(entry_hash)`: the operations that wait for the entry, or `None` if
    /// the entry has no operation in progress.
    pub fn find(&mut self, entry_hash: u64) -> Option<&mut Vec<OnceClosure>> {
        self.entries_pending_operation.get_mut(&entry_hash)
    }

    /// `Has(entry_hash)`: true if the entry has an operation in progress.
    pub fn has(&self, entry_hash: u64) -> bool {
        self.entries_pending_operation.contains_key(&entry_hash)
    }
}
