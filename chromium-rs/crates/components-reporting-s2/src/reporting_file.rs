// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/file.h` and `file.cc`.
//!
//! The functions that record a data loss take the [`Histograms`] to record
//! into, in place of the global `UmaHistogramEnumeration`. The contents of
//! the files are bytes: the data may be binary, so it is `Vec<u8>`.
//!
//! [`FileEnumerator`] stands for `base::FileEnumerator`, which base does not
//! have in this tree.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use chromium_base::metrics::Histograms;
use chromium_base::strings::match_pattern;
use components_reporting_s1::status::{error, Status};
use components_services_s2::reporting_errors::{DataLossErrorReason, UMA_DATA_LOSS_ERROR_REASON};
use components_skills_s1::statusor::{ErrorStatus, StatusOr};

/// `ENOTDIR` on Linux, which `stat` reports for a path below a file.
const ENOTDIR: i32 = 20;

/// Records a data loss reason, as `UmaHistogramEnumeration` does.
fn record_data_loss(histograms: &Histograms, reason: DataLossErrorReason) {
    histograms.record(UMA_DATA_LOSS_ERROR_REASON, i64::from(reason as i32));
}

/// `base::FileEnumerator`: the entries of a directory, in the order that
/// the C++ visits them. The entries are read when the enumerator is created.
///
/// A recursive enumeration visits subdirectories too. A directory is an entry
/// only if [`FileEnumerator::DIRECTORIES`] is given, and a file only if
/// [`FileEnumerator::FILES`] is given. `pattern` is matched against the name
/// of each entry with `*` and `?` wildcards; `None` matches every name.
#[derive(Debug)]
pub struct FileEnumerator {
    entries: std::vec::IntoIter<PathBuf>,
}

impl FileEnumerator {
    /// `base::FileEnumerator::FILES`.
    pub const FILES: u32 = 1;
    /// `base::FileEnumerator::DIRECTORIES`.
    pub const DIRECTORIES: u32 = 2;

    /// Enumerates `root`. Unreadable directories are skipped, as the C++
    /// enumerator skips them.
    pub fn new(root: &Path, recursive: bool, file_type: u32, pattern: Option<&str>) -> Self {
        let mut results = Vec::new();
        let mut directories = vec![root.to_path_buf()];
        while let Some(directory) = directories.pop() {
            let Ok(read_dir) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in read_dir.flatten() {
                let path = entry.path();
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                if is_dir && recursive {
                    directories.push(path.clone());
                }
                let wanted_type = if is_dir {
                    file_type & Self::DIRECTORIES != 0
                } else {
                    file_type & Self::FILES != 0
                };
                let name = entry.file_name();
                let matches = match pattern {
                    None => true,
                    Some(pattern) => match_pattern(name.as_encoded_bytes(), pattern.as_bytes()),
                };
                if wanted_type && matches {
                    results.push(path);
                }
            }
        }
        Self {
            entries: results.into_iter(),
        }
    }
}

impl Iterator for FileEnumerator {
    type Item = PathBuf;

    fn next(&mut self) -> Option<PathBuf> {
        self.entries.next()
    }
}

/// `DeleteFileWarnIfFailed`: deletes the path, whether it is a file or a
/// directory. The directory must be empty. Returns true if the deletion
/// succeeds, or if the path does not exist. The C++ logs a warning if the
/// deletion fails, which is not written here.
pub fn delete_file_warn_if_failed(path: &Path) -> bool {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        // The same as `base::DeleteFile`: a path that does not exist counts as
        // deleted.
        Err(error) => {
            return error.kind() == std::io::ErrorKind::NotFound
                || error.raw_os_error() == Some(ENOTDIR);
        }
    };
    let deleted = if metadata.is_dir() {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    };
    deleted.is_ok()
}

/// `DeleteFilesWarnIfFailed`: deletes the entries of `dir_enum` for which
/// `pred` returns true. `None` deletes every entry. Each entry is deleted with
/// [`delete_file_warn_if_failed`]. Returns true if all the files are deleted.
///
/// The C++ has an overload for an lvalue and one for an rvalue enumerator.
/// Here the enumerator is taken by value.
pub fn delete_files_warn_if_failed(
    dir_enum: FileEnumerator,
    pred: Option<&dyn Fn(&Path) -> bool>,
) -> bool {
    let mut files_to_delete: Vec<PathBuf> = dir_enum
        .filter(|path| pred.is_none_or(|pred| pred(path)))
        .collect();

    // Starting from deeper paths so that directories are always emptied first
    // if the files there are to be deleted. This is done by deleting the file
    // with the longest full path first, which is the size of the path string.
    files_to_delete.sort_by(|a, b| {
        b.as_os_str()
            .as_encoded_bytes()
            .len()
            .cmp(&a.as_os_str().as_encoded_bytes().len())
    });
    let mut success = true;
    for file_to_delete in &files_to_delete {
        if !delete_file_warn_if_failed(file_to_delete) {
            success = false;
        }
    }
    success
}

/// Writes all of `data` to `file`. Returns the number of bytes written, or
/// `None` if a write failed. The C++ write count is `-1` in the error
/// message for `None`.
fn write_all_counting(file: &mut File, data: &[u8]) -> Option<usize> {
    let mut written = 0;
    while written < data.len() {
        match file.write(&data[written..]) {
            Ok(0) => return None,
            Ok(count) => written += count,
            Err(_) => return None,
        }
    }
    Some(written)
}

/// Returns the bytes of `file_path` from `offset` to its end, or an error if
/// one was encountered.
pub fn maybe_read_file(
    file_path: &Path,
    offset: i64,
    histograms: &Histograms,
) -> StatusOr<Vec<u8>> {
    let mut file = match File::open(file_path) {
        Ok(file) => file,
        Err(_) => {
            record_data_loss(histograms, DataLossErrorReason::FailedToOpenFile);
            return Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                format!("Could not open health data file {}", file_path.display()),
            )));
        }
    };

    let size = match file.metadata() {
        Ok(metadata) => i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        Err(_) => {
            record_data_loss(histograms, DataLossErrorReason::FailedToReadFileInfo);
            return Err(ErrorStatus::new(Status::new(
                error::DATA_LOSS,
                format!("Failed to read data file info {}", file_path.display()),
            )));
        }
    };
    let remaining = match size.checked_sub(offset) {
        Some(remaining) if remaining >= 0 => remaining,
        _ => {
            record_data_loss(histograms, DataLossErrorReason::FailedToReadFileInfo);
            return Err(ErrorStatus::new(Status::new(
                error::DATA_LOSS,
                format!("Failed to read data file info {}", file_path.display()),
            )));
        }
    };

    // The length comes from the file system, not from the data.
    let length = usize::try_from(remaining).unwrap_or(usize::MAX);
    let mut result = vec![0u8; length];
    let read_ok = match u64::try_from(offset) {
        Ok(position) => {
            let mut total = 0;
            if file.seek(SeekFrom::Start(position)).is_ok() {
                while total < result.len() {
                    match file.read(&mut result[total..]) {
                        Ok(0) => break,
                        Ok(count) => total += count,
                        Err(_) => break,
                    }
                }
            }
            total == result.len()
        }
        // A negative offset cannot be read.
        Err(_) => false,
    };
    if !read_ok {
        record_data_loss(histograms, DataLossErrorReason::FailedToReadFile);
        return Err(ErrorStatus::new(Status::new(
            error::DATA_LOSS,
            format!("Failed to read data file {}", file_path.display()),
        )));
    }

    Ok(result)
}

/// `AppendLine`: appends `data` with a new line to `file_path`. The file is
/// created if it does not exist.
pub fn append_line(file_path: &Path, data: &[u8], histograms: &Histograms) -> Status {
    let mut file = match OpenOptions::new().create(true).append(true).open(file_path) {
        Ok(file) => file,
        Err(_) => {
            record_data_loss(histograms, DataLossErrorReason::FailedToOpenFile);
            return Status::new(
                error::NOT_FOUND,
                format!("Could not open health data file {}", file_path.display()),
            );
        }
    };

    let mut line = Vec::with_capacity(data.len() + 1);
    line.extend_from_slice(data);
    line.push(b'\n');
    let written = write_all_counting(&mut file, &line);
    if written != Some(line.len()) {
        record_data_loss(histograms, DataLossErrorReason::FailedToWriteFile);
        let write_count = written.map_or(-1, |count| count as i64);
        return Status::new(
            error::DATA_LOSS,
            format!(
                "Failed to write health data file {} write count={}",
                file_path.display(),
                write_count
            ),
        );
    }
    Status::status_ok().clone()
}

/// `MaybeWriteFile`: overwrites or creates a file at `file_path` with the
/// contents `data`.
pub fn maybe_write_file(file_path: &Path, data: &[u8], histograms: &Histograms) -> Status {
    let mut file = match File::create(file_path) {
        Ok(file) => file,
        Err(_) => {
            return Status::new(
                error::NOT_FOUND,
                format!("Could not open data file {}", file_path.display()),
            );
        }
    };

    let written = write_all_counting(&mut file, data);
    if written != Some(data.len()) {
        record_data_loss(histograms, DataLossErrorReason::FailedToWriteFile);
        let write_count = written.map_or(-1, |count| count as i64);
        return Status::new(
            error::DATA_LOSS,
            format!(
                "Failed to write data file {} write count={}",
                file_path.display(),
                write_count
            ),
        );
    }

    Status::status_ok().clone()
}

/// `RemoveAndTruncateLine`: removes the first `pos` bytes from the file and
/// also the rest of the line that the byte at position `pos` is on. Returns
/// the position of the first byte after the removed line, in the file as it
/// was before.
pub fn remove_and_truncate_line(
    file_path: &Path,
    pos: u32,
    histograms: &Histograms,
) -> StatusOr<u32> {
    let content = maybe_read_file(file_path, i64::from(pos), histograms)?;
    let mut offset: u32 = 0;
    // Search for next new line after pos.
    while (offset as usize) < content.len() {
        let byte = content.get(offset as usize).copied();
        offset += 1;
        if byte == Some(b'\n') {
            break;
        }
    }

    // Check if the last line was removed.
    let remaining: &[u8] = content.get(offset as usize..).unwrap_or(&[]);

    let status = maybe_write_file(file_path, remaining, histograms);
    if !status.ok() {
        return Err(ErrorStatus::new(status));
    }
    Ok(pos.wrapping_add(offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// `base::ScopedTempDir`: a new directory, removed when dropped.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "reporting-file-test-{}-{}-{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create the temporary directory");
            Self { path }
        }

        /// `CreateTemporaryFileInDir`.
        fn create_file(&self) -> PathBuf {
            let path = self.path.join("temp_file");
            File::create(&path).expect("create the temporary file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    const NEW_FILE: &str = "to_create.txt";
    const WRITE_DATA_ONE: &[u8] = b"hello world!";
    const WRITE_DATA_TWO: &[u8] = b"bye world!";
    const MULTI_LINE_DATA: &[u8] = b"12\n34\n56\n78\n";
    const MULTI_LINE_DATA_LINE_LENGTH: usize = 3;
    const OVERFLOW_POS: i64 = 256;

    fn remove_and_truncate_test(
        file_path: &Path,
        expected_lines_removed: usize,
        histograms: &Histograms,
    ) {
        let remove_status = remove_and_truncate_line(file_path, 0, histograms);
        assert!(remove_status.is_ok(), "{:?}", remove_status.err());
        let read_status = maybe_read_file(file_path, 0, histograms);
        let read = read_status.expect("read the file");
        assert_eq!(
            &MULTI_LINE_DATA[expected_lines_removed * MULTI_LINE_DATA_LINE_LENGTH..],
            read.as_slice()
        );
    }

    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn delete_file_warn_if_failed_test() {
        let temp_dir = TempDir::new();
        let file_path = temp_dir.create_file();
        assert!(file_path.exists());

        // Delete an existing file without permission. Setting the directory
        // read-only stops the deletion, unless the process bypasses file
        // permissions (as root does). The check is skipped then.
        let mut permissions = fs::metadata(&temp_dir.path)
            .expect("metadata")
            .permissions();
        permissions.set_readonly(true);
        if fs::set_permissions(&temp_dir.path, permissions.clone()).is_ok() {
            let still_writable = File::create(temp_dir.path.join("probe")).is_ok();
            if still_writable {
                let _ = fs::remove_file(temp_dir.path.join("probe"));
            } else {
                assert!(
                    !delete_file_warn_if_failed(&file_path),
                    "Deletion of an existing file without permission should fail"
                );
            }
        }
        // Restore the permissions, so the directory can be removed.
        permissions.set_readonly(false);
        fs::set_permissions(&temp_dir.path, permissions).expect("restore permissions");

        // Delete with permission.
        assert!(file_path.exists());
        assert!(
            delete_file_warn_if_failed(&file_path),
            "Deletion of an existing file should succeed"
        );
        assert!(!file_path.exists(), "File failed to be deleted");

        // Delete a non-existing file.
        assert!(!file_path.exists());
        assert!(
            delete_file_warn_if_failed(&file_path),
            "Deletion of a nonexisting file should succeed"
        );
    }

    #[test]
    fn delete_files_warn_if_failed_test() {
        let temp_dir = TempDir::new();
        let file_path = temp_dir.create_file();
        // Empty the directory.
        assert!(delete_files_warn_if_failed(
            FileEnumerator::new(&temp_dir.path, false, FileEnumerator::FILES, Some("*")),
            None,
        ));
        assert!(
            !file_path.exists(),
            "Deletion succeeds but {} still exists.",
            file_path.display()
        );
    }

    #[test]
    fn delete_files_warn_if_failed_sub_sub_dir() {
        let temp_dir = TempDir::new();
        let subdir = temp_dir.path.join("subdir0");
        fs::create_dir_all(subdir.join("subdir1").join("subdir2")).expect("create directories");

        // Empty the directory, recursively.
        assert!(delete_files_warn_if_failed(
            FileEnumerator::new(
                &temp_dir.path,
                true,
                FileEnumerator::FILES | FileEnumerator::DIRECTORIES,
                None,
            ),
            None,
        ));
        assert!(
            !subdir.exists(),
            "{} is not empty.",
            temp_dir.path.display()
        );
    }

    #[test]
    fn read_write_file() {
        let temp_dir = TempDir::new();
        let file_path = temp_dir.create_file();
        let histograms = Histograms::default();

        let write_status = maybe_write_file(&file_path, WRITE_DATA_ONE, &histograms);
        assert!(write_status.ok(), "{write_status}");
        let read = maybe_read_file(&file_path, 0, &histograms).expect("read");
        assert_eq!(WRITE_DATA_ONE, read.as_slice());

        // Overwrite file.
        let write_status = maybe_write_file(&file_path, WRITE_DATA_TWO, &histograms);
        assert!(write_status.ok(), "{write_status}");
        let read = maybe_read_file(&file_path, 0, &histograms).expect("read");
        assert_eq!(WRITE_DATA_TWO, read.as_slice());

        // Read file at an out of bounds index.
        let read_status = maybe_read_file(&file_path, OVERFLOW_POS, &histograms);
        let error = read_status.expect_err("reading past the end must fail");
        assert_eq!(error::DATA_LOSS, error.code());
        assert_eq!(
            1,
            histograms.count(
                UMA_DATA_LOSS_ERROR_REASON,
                DataLossErrorReason::FailedToReadFileInfo as i64
            )
        );
    }

    #[test]
    fn append_line() {
        let temp_dir = TempDir::new();
        let file_path = temp_dir.create_file();
        let histograms = Histograms::default();

        // Create files.
        let status = super::append_line(&temp_dir.path.join(NEW_FILE), WRITE_DATA_ONE, &histograms);
        assert!(status.ok(), "{status}");
        let status = super::append_line(&file_path, WRITE_DATA_ONE, &histograms);
        assert!(status.ok(), "{status}");
        let read = maybe_read_file(&file_path, 0, &histograms).expect("read");
        assert_eq!([WRITE_DATA_ONE, b"\n"].concat(), read);

        let status = super::append_line(&file_path, WRITE_DATA_TWO, &histograms);
        assert!(status.ok(), "{status}");
        let read = maybe_read_file(&file_path, 0, &histograms).expect("read");
        assert_eq!(
            [WRITE_DATA_ONE, b"\n", WRITE_DATA_TWO, b"\n"].concat(),
            read
        );
    }

    #[test]
    fn remove_and_truncate_line_test() {
        let temp_dir = TempDir::new();
        let file_path = temp_dir.create_file();
        let histograms = Histograms::default();
        let write_status = maybe_write_file(&file_path, MULTI_LINE_DATA, &histograms);
        assert!(write_status.ok(), "{write_status}");

        // Load test data into string for substr method.
        let mut expected_lines_removed = 1;
        // Remove at beginning of line.
        remove_and_truncate_test(&file_path, expected_lines_removed, &histograms);
        expected_lines_removed += 1;
        // Remove at middle of line.
        remove_and_truncate_test(&file_path, expected_lines_removed, &histograms);
        expected_lines_removed += 1;
        // Remove at end of line.
        remove_and_truncate_test(&file_path, expected_lines_removed, &histograms);
        expected_lines_removed += 1;
        // Remove at end of file.
        remove_and_truncate_test(&file_path, expected_lines_removed, &histograms);
    }
}
