// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/extensions_activity.h` and `.cc`.
//!
//! The C++ class is ref-counted and thread safe. The Rust type is shared with
//! `Arc`, and its records sit behind a `Mutex`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// `ExtensionsActivity::Record`: activity of one extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The human-readable ID of the extension.
    pub extension_id: String,
    /// How many times the extension successfully invoked a write operation
    /// through the bookmarks API since the last commit message.
    pub bookmark_write_count: u32,
}

/// `ExtensionsActivity::Records`, a `base::flat_map`, sorted by extension ID.
pub type Records = BTreeMap<String, Record>;

/// `ExtensionsActivity`.
#[derive(Debug, Default)]
pub struct ExtensionsActivity {
    records: Mutex<Records>,
}

impl ExtensionsActivity {
    /// The `ExtensionsActivity()` constructor.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Records> {
        // A poisoned lock still holds the records, as in C++ where a lock has
        // no poisoning.
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `GetAndClearRecords`: moves all current records into `buffer`, which
    /// is cleared first, and leaves no records behind.
    pub fn get_and_clear_records(&self, buffer: &mut Records) {
        let mut records = self.lock();
        buffer.clear();
        std::mem::swap(buffer, &mut records);
    }

    /// `PutRecords`: merges `records` with the current records. Counts are
    /// added with wrapping, as the C++ `uint32_t` addition wraps.
    pub fn put_records(&self, records: &Records) {
        let mut current = self.lock();
        for (id, record) in records {
            let entry = current.entry(id.clone()).or_default();
            entry.extension_id = record.extension_id.clone();
            entry.bookmark_write_count = entry
                .bookmark_write_count
                .wrapping_add(record.bookmark_write_count);
        }
    }

    /// `UpdateRecord`: increments the write count of `extension_id`.
    pub fn update_record(&self, extension_id: &str) {
        let mut records = self.lock();
        let record = records.entry(extension_id.to_owned()).or_default();
        record.extension_id = extension_id.to_owned();
        record.bookmark_write_count = record.bookmark_write_count.wrapping_add(1);
    }
}
