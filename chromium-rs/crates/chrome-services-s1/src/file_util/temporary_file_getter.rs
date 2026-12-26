// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/public/cpp/temporary_file_getter.{h,cc}`.
//!
//! The Mojo reply carries a `base::File` handle. Here the reply carries a
//! `std::fs::File`: the handle table that turns it into a Mojo handle is not
//! ported. The thread pool is also not ported: the request runs in the
//! calling thread, and the callback runs before `request_temporary_file`
//! returns.

use std::cell::Cell;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// `kMaxNumberOfFilesAllowed`.
const MAX_NUMBER_OF_FILES_ALLOWED: i32 = 10;

/// How often `create_and_open_temporary_file_in_dir` tries another name.
const MAX_NAME_ATTEMPTS: usize = 100;

/// Makes the names of the temporary files unique within this process.
static NAME_COUNTER: AtomicU64 = AtomicU64::new(0);

/// `base::CreateAndOpenTemporaryFileInDir`: creates a new file with a unique
/// name in `dir`, opened for reading and writing, with mode 0600 as `mkstemp`
/// makes it. Returns the file and its path, or `None` if no file could be
/// created.
pub fn create_and_open_temporary_file_in_dir(dir: &Path) -> Option<(File, PathBuf)> {
    for _ in 0..MAX_NAME_ATTEMPTS {
        let counter = NAME_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = dir.join(format!(
            "chrome-tmp-{}-{nanos}-{counter}",
            std::process::id()
        ));
        let result = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match result {
            Ok(file) => return Some((file, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// `TemporaryFileGetterHelper(num_files_requested)`, with the temporary
/// directory given. `temp_dir` is `None` when `base::GetTempDir` fails. The
/// file is unlinked right after it is created, so that it is deleted even if
/// the process crashes, and the open file stays usable.
pub fn temporary_file_getter_helper(
    num_files_requested: i32,
    temp_dir: Option<&Path>,
) -> Option<File> {
    if num_files_requested > MAX_NUMBER_OF_FILES_ALLOWED {
        return None;
    }
    let temp_dir = temp_dir?;
    let (temp_file, temp_path) = create_and_open_temporary_file_in_dir(temp_dir)?;
    // CreateAndOpenTemporaryFileInDir leaves deletion to the caller on POSIX.
    // The result of base::DeleteFile is not checked, as in the C++.
    let _ = std::fs::remove_file(&temp_path);
    Some(temp_file)
}

/// `TemporaryFileGetter`: hands out up to ten temporary files.
#[derive(Debug, Default)]
pub struct TemporaryFileGetter {
    /// `num_files_requested_`.
    num_files_requested: Cell<i32>,
}

impl TemporaryFileGetter {
    /// `TemporaryFileGetter()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RequestTemporaryFile(callback)`: `callback` gets the file, or `None`
    /// if the request is rejected. The count saturates instead of overflowing.
    pub fn request_temporary_file(&self, callback: impl FnOnce(Option<File>)) {
        let num_files_requested = self.num_files_requested.get().saturating_add(1);
        self.num_files_requested.set(num_files_requested);
        let temp_dir = std::env::temp_dir();
        callback(temporary_file_getter_helper(
            num_files_requested,
            Some(&temp_dir),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    /// A directory under the system temporary directory, removed on drop.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let counter = NAME_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "chrome-services-s1-{name}-{}-{counter}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn get_temp_file() {
        let dir = TestDir::new("get");
        assert!(temporary_file_getter_helper(1, Some(&dir.0)).is_some());
    }

    #[test]
    fn exceed_file_limit() {
        let dir = TestDir::new("limit");
        for i in 1..=10 {
            assert!(temporary_file_getter_helper(i, Some(&dir.0)).is_some());
        }
        assert!(temporary_file_getter_helper(11, Some(&dir.0)).is_none());
    }

    #[test]
    fn getter_exceeds_file_limit() {
        let getter = TemporaryFileGetter::new();
        for _ in 0..10 {
            let mut received = None;
            getter.request_temporary_file(|file| received = Some(file));
            assert!(matches!(received, Some(Some(_))));
        }
        let mut received = None;
        getter.request_temporary_file(|file| received = Some(file));
        assert!(matches!(received, Some(None)));
    }

    #[test]
    fn get_temp_file_write_read() {
        let dir = TestDir::new("rw");
        let Some(mut temp_file) = temporary_file_getter_helper(1, Some(&dir.0)) else {
            panic!("no temporary file");
        };
        let test_data = b"Some test data to write to temporary file getter";
        temp_file.write_all(test_data).expect("write");
        temp_file.seek(SeekFrom::Start(0)).expect("seek");
        let mut read_buffer = vec![0u8; test_data.len()];
        temp_file.read_exact(&mut read_buffer).expect("read");
        assert_eq!(read_buffer.as_slice(), test_data.as_slice());
    }

    #[test]
    fn temp_file_deleted_when_closed() {
        let dir = TestDir::new("deleted");
        let temp_file = temporary_file_getter_helper(1, Some(&dir.0));
        assert!(temp_file.is_some());
        // The file was unlinked when it was created.
        drop(temp_file);
        let entries = std::fs::read_dir(&dir.0).expect("read dir").count();
        assert_eq!(entries, 0);
    }

    #[test]
    fn no_temp_dir_gives_no_file() {
        assert!(temporary_file_getter_helper(1, None).is_none());
    }
}
