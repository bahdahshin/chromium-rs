// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/persistent_cache/pending_backend.h` and `.cc`.
//!
//! The friend declarations of the C++ header (for the SQLite backend and the
//! mojo traits) are left out: the Rust fields are private to this module, and
//! the code that needs them goes through the methods.

use components_download_s1::pending_file_set::PendingFileSet;

/// The state that is needed to connect to a backend. It is made by a backend
/// storage, and bound by a persistent cache.
#[derive(Debug, Default)]
pub struct PendingBackend {
    /// The data of the SQLite backend. If there is ever more than one type of
    /// backend, this becomes an enum.
    pending_file_set: PendingFileSet,
}

impl PendingBackend {
    /// `PendingBackend(sqlite_vfs::PendingFileSet pending_file_set)`.
    pub fn new(pending_file_set: PendingFileSet) -> Self {
        Self { pending_file_set }
    }

    /// `PendingBackend::ComputeTotalFileSize()`: the total size of the
    /// database file and its journal or write-ahead log, in bytes. Files whose
    /// size cannot be read are skipped. Performs blocking I/O.
    pub fn compute_total_file_size(&self) -> u64 {
        self.pending_file_set.compute_total_file_size()
    }

    /// `PendingBackend::IsNewDatabase()`: whether the database file was newly
    /// created when this instance was made. Only the process that made the
    /// instance knows this; it is false once the instance is sent elsewhere.
    pub fn is_new_database(&self) -> bool {
        self.pending_file_set.is_new_database()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_backend_has_no_size_and_is_not_new() {
        let backend = PendingBackend::default();
        assert_eq!(backend.compute_total_file_size(), 0);
        assert!(!backend.is_new_database());
    }
}
