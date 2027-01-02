// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sqlite_vfs/pending_file_set.h` and `pending_file_set.cc`.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;

/// `base::File`: a file handle that may be invalid, and that knows whether it
/// created its file. The handles are `std` files.
#[derive(Debug, Default)]
pub struct File {
    file: Option<std::fs::File>,
    created: bool,
}

impl File {
    /// Wraps an open file. `created` is true when opening the file made it.
    pub fn new(file: std::fs::File, created: bool) -> Self {
        Self {
            file: Some(file),
            created,
        }
    }

    /// `base::File::IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.file.is_some()
    }

    /// `base::File::GetLength()`: the length in bytes, or -1 on failure.
    pub fn get_length(&self) -> i64 {
        match &self.file {
            Some(file) => file
                .metadata()
                .ok()
                .and_then(|metadata| i64::try_from(metadata.len()).ok())
                .unwrap_or(-1),
            None => -1,
        }
    }

    /// `base::File::created()`: whether opening the file created it.
    pub fn created(&self) -> bool {
        self.created
    }

    /// `base::File::SetLength()`: whether the length was set.
    pub fn set_length(&self, length: u64) -> bool {
        match &self.file {
            Some(file) => file.set_len(length).is_ok(),
            None => false,
        }
    }
}

/// `sqlite_vfs::PendingFileSet`: the files and the shared lock that a database
/// needs, and that are handed to another process.
#[derive(Debug, Default)]
pub struct PendingFileSet {
    pub db_file: File,
    pub journal_file: File,
    pub wal_file: File,
    pub wal_index_file: File,
    /// Not on Windows.
    pub wal_index_file_read_only: File,
    /// An optional read-write region of memory shared by all processes
    /// accessing `db_file` that holds the locking state for the database. Locks
    /// are not released upon abnormal process termination.
    pub shared_lock: UnsafeSharedMemoryRegion,
    /// False if these handles grant read-only access to their respective
    /// objects. In this case, the database should be opened in read-only mode.
    pub read_write: bool,
    /// True if this file set was created for a WAL-mode database. An instance
    /// may have a `wal_file` handle (and an optional `wal_index_file` handle)
    /// even when `wal_mode` is false when migrating an existing WAL-mode
    /// database back to using a rollback journal. The same is true for the
    /// `journal_file` handle when `wal_mode` is true.
    pub wal_mode: bool,
}

impl PendingFileSet {
    /// `ComputeTotalFileSize()`: the total size of the database file and its
    /// rollback journal and write-ahead log, if present. The temporary WAL-index
    /// file isn't included. Files whose size can't be read are skipped.
    /// Performs blocking I/O.
    pub fn compute_total_file_size(&self) -> u64 {
        let mut total: i64 = 0;
        for file in [&self.db_file, &self.journal_file, &self.wal_file] {
            if file.is_valid() {
                // GetLength() returns a negative value on failure.
                total = total.saturating_add(file.get_length().max(0));
            }
        }
        // The total is never negative, so the conversion always succeeds.
        u64::try_from(total).unwrap_or(0)
    }

    /// `IsNewDatabase()`: whether `db_file` was newly created when this instance
    /// was made, rather than an existing database file being opened. This is
    /// only known in the process that made this instance.
    pub fn is_new_database(&self) -> bool {
        self.db_file.created()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let index = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "components_download_s1_pending_file_set_{}_{index}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            assert!(std::fs::create_dir_all(&path).is_ok());
            Self(path)
        }

        /// `CreateFile()`: a new file of `length` bytes.
        fn create_file(&self, name: &str, length: u64) -> File {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(self.0.join(name));
            let Ok(file) = file else {
                panic!("the test file {name} could not be created");
            };
            let file = File::new(file, true);
            assert!(file.is_valid());
            assert!(file.set_length(length));
            file
        }

        /// `OpenOrCreateFile()`: the file `name`, created if it does not exist.
        fn open_or_create_file(&self, name: &str) -> File {
            let path = self.0.join(name);
            let existed = path.exists();
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path);
            let Ok(file) = file else {
                panic!("the test file {name} could not be opened");
            };
            let file = File::new(file, !existed);
            assert!(file.is_valid());
            file
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn compute_total_file_size_without_files() {
        assert_eq!(PendingFileSet::default().compute_total_file_size(), 0);
    }

    #[test]
    fn compute_total_file_size() {
        let dir = TempDir::new();
        let mut pending_file_set = PendingFileSet {
            db_file: dir.create_file("db", 4096),
            ..PendingFileSet::default()
        };
        assert_eq!(pending_file_set.compute_total_file_size(), 4096);

        pending_file_set.journal_file = dir.create_file("journal", 512);
        pending_file_set.wal_file = dir.create_file("wal", 1024);
        assert_eq!(pending_file_set.compute_total_file_size(), 5632);

        // The WAL-index file isn't included.
        pending_file_set.wal_index_file = dir.create_file("wal_index", 32768);
        assert_eq!(pending_file_set.compute_total_file_size(), 5632);
    }

    #[test]
    fn is_new_database() {
        let dir = TempDir::new();
        assert!(!PendingFileSet::default().is_new_database());

        let new_file_set = PendingFileSet {
            db_file: dir.open_or_create_file("db"),
            ..PendingFileSet::default()
        };
        assert!(new_file_set.is_new_database());

        // Opening the existing database file doesn't make it new, even if its
        // journal file is created.
        let existing_file_set = PendingFileSet {
            db_file: dir.open_or_create_file("db"),
            journal_file: dir.open_or_create_file("journal"),
            ..PendingFileSet::default()
        };
        assert!(!existing_file_set.is_new_database());
    }
}
