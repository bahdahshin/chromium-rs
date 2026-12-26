// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_file_enumerator.h` and `.cc`, for
//! Linux and other POSIX systems.
//!
//! The C++ uses `opendir` and `readdir`. Here `std::fs::read_dir` does the same.
//! Like `GetFileInfo` in C++, the file information follows symbolic links.

use std::fs::{self, ReadDir};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chromium_base::time::{Time, TimeDelta};
use net_http_s4::disk_cache::FileEnumerationEntry;

/// `SimpleFileEnumerator`: lists the files directly in a directory. Symbolic
/// links to directories and subdirectories are skipped.
pub struct SimpleFileEnumerator {
    path: PathBuf,
    /// `None` once the enumeration has finished, or failed.
    dir: Option<ReadDir>,
    has_error: bool,
}

/// `SimpleFileEnumerator::Entry`.
pub type Entry = FileEnumerationEntry;

impl SimpleFileEnumerator {
    /// Opens `root_path`. If that fails, [`SimpleFileEnumerator::has_error`]
    /// is true and [`Iterator::next`] returns `None`.
    pub fn new(root_path: &Path) -> Self {
        match fs::read_dir(root_path) {
            Ok(dir) => Self {
                path: root_path.to_path_buf(),
                dir: Some(dir),
                has_error: false,
            },
            Err(_) => Self {
                path: root_path.to_path_buf(),
                dir: None,
                has_error: true,
            },
        }
    }

    /// `HasError`: true if an error was found during the enumeration.
    pub fn has_error(&self) -> bool {
        self.has_error
    }

    /// `Next`, as the `Iterator` implementation. Returns `None` at the end, and after an error.
    /// Calling it again after the end is allowed.
    fn next_entry(&mut self) -> Option<Entry> {
        let dir = self.dir.as_mut()?;
        loop {
            let dir_entry = match dir.next() {
                None => break,
                Some(Ok(dir_entry)) => dir_entry,
                Some(Err(_)) => {
                    // `readdir` failed. The C++ logs it and stops.
                    self.has_error = true;
                    self.dir = None;
                    return None;
                }
            };
            let path = self.path.join(dir_entry.file_name());
            // `GetFileInfo` follows symbolic links, as `stat` does.
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                continue;
            }
            let last_accessed = metadata
                .accessed()
                .map(system_time_to_time)
                .unwrap_or_default();
            let last_modified = metadata
                .modified()
                .map(system_time_to_time)
                .unwrap_or_default();
            let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
            return Some(Entry::new(path, size, last_accessed, last_modified));
        }
        self.dir = None;
        None
    }
}

/// The time since the Unix epoch, to the microsecond, as `base::Time`.
fn system_time_to_time(time: SystemTime) -> Time {
    let micros = match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX),
        Err(before_epoch) => {
            -i64::try_from(before_epoch.duration().as_micros()).unwrap_or(i64::MAX)
        }
    };
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

impl Iterator for SimpleFileEnumerator {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        self.next_entry()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The directory with the test data. The data file has 13 bytes, and the
    /// test writes it, since the data is not in this crate.
    fn make_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "net-disk-cache-s5-enumerator-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("subdir")).expect("create test directory");
        fs::write(root.join("test.txt"), b"Hello, world!").expect("write test file");
        root
    }

    #[test]
    fn root() {
        let root = make_root("root");
        let mut enumerator = SimpleFileEnumerator::new(&root);
        let entry = enumerator.next();
        assert!(entry.is_some());
        let entry = entry.expect("one entry");
        assert_eq!(entry.path, root.join("test.txt"));
        assert_eq!(entry.size, 13);
        assert!(!enumerator.has_error());

        // No directories are listed, and no files of subdirectories either.
        assert_eq!(None, enumerator.next());
        assert!(!enumerator.has_error());

        // Calling next after the end is allowed.
        assert_eq!(None, enumerator.next());
        assert!(!enumerator.has_error());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn not_found() {
        let root = make_root("not-found").join("not-found");
        let mut enumerator = SimpleFileEnumerator::new(&root);
        assert_eq!(None, enumerator.next());
        assert_eq!(None, enumerator.next());
        assert!(enumerator.has_error());
    }
}
