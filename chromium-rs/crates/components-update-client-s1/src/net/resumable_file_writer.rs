// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/net/resumable_file_writer.h` and `.cc`.
//!
//! The file is a `std::fs::File`. Errors are reported with the net error that
//! `net::FileErrorToNetError` gives for the matching `base::File::Error`.

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s2::net_error_list::{
    Error, ERR_ACCESS_DENIED, ERR_FAILED, ERR_FILE_NO_SPACE, ERR_INVALID_ARGUMENT,
    ERR_INVALID_RESPONSE, ERR_UNEXPECTED, OK,
};
use net_base_s2::net_errors::file_error_to_net_error;

use crate::network::ResumableDownloadResult;

/// `ResumableFileWriter::CloseReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Success,
    RequestFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unopened,
    Open,
    Closed,
}

/// `FileErrorToNetError`: `net::FileErrorToNetError`, but never `OK`.
fn file_error_to_net(file_error: FileError) -> Error {
    match file_error_to_net_error(file_error) {
        OK => ERR_FAILED,
        net_error => net_error,
    }
}

/// `base::File::OSErrorToFileError`, for the errno of an I/O error. Errors
/// without an errno map to `FAILED`, as C++ does for unknown errno values.
fn file_error_of(error: &io::Error) -> FileError {
    match error.raw_os_error() {
        // EACCES, EISDIR, EROFS, EPERM, EAGAIN
        Some(13 | 21 | 30 | 1 | 11) => FileError::ACCESS_DENIED,
        Some(16 | 26) => FileError::IN_USE, // EBUSY, ETXTBSY
        Some(17) => FileError::EXISTS,
        Some(5) => FileError::IO,
        Some(2) => FileError::NOT_FOUND,
        Some(23 | 24) => FileError::TOO_MANY_OPENED, // ENFILE, EMFILE
        Some(12) => FileError::NO_MEMORY,
        Some(28) => FileError::NO_SPACE,
        Some(20) => FileError::NOT_A_DIRECTORY,
        _ => FileError::FAILED,
    }
}

/// `O_NOFOLLOW` on Linux. Other systems open without this flag.
#[cfg(target_os = "linux")]
const O_NOFOLLOW: i32 = if cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)) {
    0o100000
} else {
    0o400000
};

#[derive(Clone, Copy)]
enum Access {
    /// `FLAG_OPEN | FLAG_READ | FLAG_WRITE | FLAG_NO_FOLLOW`.
    ReadWrite,
    /// `FLAG_OPEN | FLAG_READ | FLAG_NO_FOLLOW`.
    ReadOnly,
}

fn open_no_follow(path: &Path, access: Access) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    if let Access::ReadWrite = access {
        options.write(true);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(O_NOFOLLOW);
    }
    options.open(path)
}

fn error_result(net_error: Error) -> ResumableDownloadResult {
    ResumableDownloadResult {
        net_error,
        invalidate_partial_file: true,
        ..ResumableDownloadResult::default()
    }
}

/// `OpenAndVerifyLength`: opens the file and checks that it is not a directory
/// and that its length is `expected_offset`.
fn open_and_verify_length(
    path: &Path,
    access: Access,
    expected_offset: i64,
) -> Result<File, ResumableDownloadResult> {
    let file = open_no_follow(path, access)
        .map_err(|error| error_result(file_error_to_net(file_error_of(&error))))?;
    let info = file
        .metadata()
        .map_err(|error| error_result(file_error_to_net(file_error_of(&error))))?;
    if info.is_dir() {
        return Err(error_result(ERR_ACCESS_DENIED));
    }
    if info.len() as i64 != expected_offset {
        return Err(error_result(ERR_INVALID_RESPONSE));
    }
    Ok(file)
}

/// `ResumableFileWriter`.
pub struct ResumableFileWriter {
    file_path: PathBuf,
    /// Present while the file is open.
    file: Option<File>,
    /// Becomes `Open` when `open_for_append` or `open_for_truncate` succeeds,
    /// and stays `Open` until `flush_and_close`, even if an error closed `file`.
    state: State,
    /// Meaningful only while `state` is `Open`: true if `open_for_append`
    /// opened the file.
    is_append: bool,
    bytes_written: i64,
    /// The first latched error. `net_error == OK` means no error.
    error_outcome: ResumableDownloadResult,
}

impl ResumableFileWriter {
    /// `ResumableFileWriter(base::FilePath)`.
    pub fn new(file_path: PathBuf) -> Self {
        Self {
            file_path,
            file: None,
            state: State::Unopened,
            is_append: false,
            bytes_written: 0,
            error_outcome: ResumableDownloadResult::default(),
        }
    }

    /// `EnsureCanOpen()`. Returns false if an error is latched, or if the
    /// writer was already opened, which latches `ERR_UNEXPECTED`.
    fn ensure_can_open(&mut self) -> bool {
        if self.error_outcome.net_error != OK {
            return false;
        }
        if self.state != State::Unopened {
            self.file = None;
            self.error_outcome = ResumableDownloadResult {
                net_error: ERR_UNEXPECTED,
                content_size: self.bytes_written,
                invalidate_partial_file: true,
                is_disk_full: false,
            };
            return false;
        }
        true
    }

    /// Opens the existing file for reading and writing, verifies its length,
    /// and seeks to `expected_offset`.
    pub fn open_for_append(&mut self, expected_offset: i64) -> ResumableDownloadResult {
        if !self.ensure_can_open() {
            return self.error_outcome;
        }
        if expected_offset < 0 {
            self.error_outcome = error_result(ERR_INVALID_ARGUMENT);
            return self.error_outcome;
        }
        let mut file =
            match open_and_verify_length(&self.file_path, Access::ReadWrite, expected_offset) {
                Ok(file) => file,
                Err(error) => {
                    self.error_outcome = error;
                    return self.error_outcome;
                }
            };
        if let Err(error) = file.seek(SeekFrom::Start(expected_offset as u64)) {
            self.error_outcome = error_result(file_error_to_net(file_error_of(&error)));
            return self.error_outcome;
        }
        self.file = Some(file);
        self.is_append = true;
        self.state = State::Open;
        ResumableDownloadResult::default()
    }

    /// Creates or truncates the file for writing.
    pub fn open_for_truncate(&mut self) -> ResumableDownloadResult {
        if !self.ensure_can_open() {
            return self.error_outcome;
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(O_NOFOLLOW);
        }
        match options.open(&self.file_path) {
            Ok(file) => {
                self.file = Some(file);
                self.is_append = false;
                self.state = State::Open;
                ResumableDownloadResult::default()
            }
            Err(error) => {
                let net_error = file_error_to_net(file_error_of(&error));
                self.error_outcome = ResumableDownloadResult {
                    net_error,
                    invalidate_partial_file: true,
                    is_disk_full: net_error == ERR_FILE_NO_SPACE,
                    ..ResumableDownloadResult::default()
                };
                self.error_outcome
            }
        }
    }

    /// Verifies that the existing file is not a directory and that its length
    /// is `expected_offset`, without leaving it open.
    pub fn verify_file_length(&mut self, expected_offset: i64) -> ResumableDownloadResult {
        if !self.ensure_can_open() {
            return self.error_outcome;
        }
        if expected_offset < 0 {
            self.error_outcome = error_result(ERR_INVALID_ARGUMENT);
            return self.error_outcome;
        }
        match open_and_verify_length(&self.file_path, Access::ReadOnly, expected_offset) {
            Ok(_file) => ResumableDownloadResult::default(),
            Err(error) => {
                self.error_outcome = error;
                self.error_outcome
            }
        }
    }

    /// Appends `data` at the current position. Returns the cumulative bytes
    /// written by this writer in `content_size`.
    pub fn write_chunk(&mut self, data: &[u8]) -> ResumableDownloadResult {
        if self.error_outcome.net_error != OK {
            return self.error_outcome;
        }
        if self.state != State::Open {
            self.error_outcome = ResumableDownloadResult {
                net_error: ERR_UNEXPECTED,
                content_size: self.bytes_written,
                invalidate_partial_file: true,
                is_disk_full: false,
            };
            return self.error_outcome;
        }
        let mut remaining = data;
        while !remaining.is_empty() {
            let len = remaining.len().min(i32::MAX as usize);
            let chunk = remaining.get(..len).unwrap_or(remaining);
            let written = match self.file.as_mut() {
                Some(file) => file.write(chunk),
                None => Err(io::Error::from_raw_os_error(9)),
            };
            let (file_error, written) = match written {
                Ok(0) => (FileError::FAILED, 0),
                Ok(written) => (FileError::OK, written),
                Err(error) => (file_error_of(&error), 0),
            };
            if file_error != FileError::OK {
                // The file is closed, and the error is latched.
                self.file = None;
                let net_error = file_error_to_net(file_error);
                let is_disk_full = net_error == ERR_FILE_NO_SPACE;
                self.error_outcome = ResumableDownloadResult {
                    net_error,
                    content_size: self.bytes_written,
                    invalidate_partial_file: file_error == FileError::IO || is_disk_full,
                    is_disk_full,
                };
                return self.error_outcome;
            }
            self.bytes_written += written as i64;
            remaining = remaining.get(written..).unwrap_or_default();
        }
        ResumableDownloadResult {
            net_error: OK,
            content_size: self.bytes_written,
            ..ResumableDownloadResult::default()
        }
    }

    /// Flushes and closes the file. Deletes the file if it was opened with
    /// `open_for_truncate`, no bytes were written, and the request failed or an
    /// error occurred. Idempotent after closing.
    pub fn flush_and_close(&mut self, close_reason: CloseReason) -> ResumableDownloadResult {
        if self.state == State::Closed {
            return if self.error_outcome.net_error != OK {
                self.error_outcome
            } else {
                ResumableDownloadResult {
                    net_error: OK,
                    content_size: self.bytes_written,
                    ..ResumableDownloadResult::default()
                }
            };
        }
        let delete_empty = self.state == State::Open
            && !self.is_append
            && self.bytes_written == 0
            && (close_reason == CloseReason::RequestFailed || self.error_outcome.net_error != OK);
        if let Some(file) = self.file.take() {
            if !delete_empty && self.error_outcome.net_error == OK {
                if let Err(error) = file.sync_all() {
                    let net_error = file_error_to_net(file_error_of(&error));
                    self.error_outcome.net_error = net_error;
                    self.error_outcome.invalidate_partial_file = true;
                    self.error_outcome.is_disk_full = net_error == ERR_FILE_NO_SPACE;
                }
            }
            drop(file);
        }
        if delete_empty {
            // The result is ignored, as in C++.
            let _ = std::fs::remove_file(&self.file_path);
        }
        self.state = State::Closed;
        if self.error_outcome.net_error != OK {
            self.error_outcome.content_size = self.bytes_written;
            return self.error_outcome;
        }
        ResumableDownloadResult {
            net_error: OK,
            content_size: self.bytes_written,
            ..ResumableDownloadResult::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use net_base_s2::net_error_list::{
        ERR_ACCESS_DENIED, ERR_FILE_NOT_FOUND, ERR_INVALID_ARGUMENT, ERR_INVALID_RESPONSE,
        ERR_UNEXPECTED, OK,
    };

    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A unique directory that is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "update-client-resumable-{}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn part_path(&self) -> PathBuf {
            self.0.join("payload.part")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).expect("read file")
    }

    #[test]
    fn open_for_append_missing_file() {
        let dir = TempDir::new();
        let mut writer = ResumableFileWriter::new(dir.part_path());
        let result = writer.open_for_append(5);
        assert_eq!(result.net_error, ERR_FILE_NOT_FOUND);
        assert!(result.invalidate_partial_file);
    }

    #[test]
    fn open_for_append_length_mismatch() {
        let dir = TempDir::new();
        fs::write(dir.part_path(), "abc").expect("write");
        let mut writer = ResumableFileWriter::new(dir.part_path());
        let result = writer.open_for_append(5);
        assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
        assert!(result.invalidate_partial_file);
    }

    #[test]
    fn open_for_append_appends_and_reports_new_bytes_only() {
        let dir = TempDir::new();
        fs::write(dir.part_path(), "prefix-").expect("write");
        let mut writer = ResumableFileWriter::new(dir.part_path());
        assert_eq!(writer.open_for_append(7).net_error, OK);
        let write_result = writer.write_chunk(b"world");
        assert_eq!(write_result.net_error, OK);
        assert_eq!(write_result.content_size, 5);
        let close_result = writer.flush_and_close(CloseReason::Success);
        assert_eq!(close_result.net_error, OK);
        assert_eq!(close_result.content_size, 5);
        assert_eq!(read(&dir.part_path()), "prefix-world");
    }

    #[test]
    fn open_for_truncate_replaces_existing_file() {
        let dir = TempDir::new();
        fs::write(dir.part_path(), "stale-prefix").expect("write");
        let mut writer = ResumableFileWriter::new(dir.part_path());
        assert_eq!(writer.open_for_truncate().net_error, OK);
        assert_eq!(writer.write_chunk(b"fresh").net_error, OK);
        let close_result = writer.flush_and_close(CloseReason::Success);
        assert_eq!(close_result.net_error, OK);
        assert_eq!(close_result.content_size, 5);
        assert_eq!(read(&dir.part_path()), "fresh");
    }

    #[test]
    fn flush_and_close_deletes_empty_truncated_file_only_on_failure() {
        let dir = TempDir::new();
        {
            let mut empty_success = ResumableFileWriter::new(dir.part_path());
            assert_eq!(empty_success.open_for_truncate().net_error, OK);
            assert_eq!(
                empty_success
                    .flush_and_close(CloseReason::Success)
                    .net_error,
                OK
            );
            assert!(dir.part_path().exists());
        }
        fs::remove_file(dir.part_path()).expect("remove");
        {
            let mut empty_failure = ResumableFileWriter::new(dir.part_path());
            assert_eq!(empty_failure.open_for_truncate().net_error, OK);
            assert_eq!(
                empty_failure
                    .flush_and_close(CloseReason::RequestFailed)
                    .net_error,
                OK
            );
            assert!(!dir.part_path().exists());
        }
        fs::write(dir.part_path(), "prefix").expect("write");
        {
            let mut append_failure = ResumableFileWriter::new(dir.part_path());
            assert_eq!(append_failure.open_for_append(6).net_error, OK);
            assert_eq!(
                append_failure
                    .flush_and_close(CloseReason::RequestFailed)
                    .net_error,
                OK
            );
            assert!(dir.part_path().exists());
        }
    }

    #[test]
    fn verify_file_length() {
        let dir = TempDir::new();
        {
            let mut missing = ResumableFileWriter::new(dir.part_path());
            let result = missing.verify_file_length(6);
            assert_eq!(result.net_error, ERR_FILE_NOT_FOUND);
            assert!(result.invalidate_partial_file);
        }
        fs::write(dir.part_path(), "prefix").expect("write");
        {
            let mut matching = ResumableFileWriter::new(dir.part_path());
            let result = matching.verify_file_length(6);
            assert_eq!(result.net_error, OK);
            assert!(!result.invalidate_partial_file);
        }
        {
            let mut mismatch = ResumableFileWriter::new(dir.part_path());
            let result = mismatch.verify_file_length(10);
            assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
            assert!(result.invalidate_partial_file);
        }
    }

    #[test]
    fn write_chunk_without_open_fails() {
        let dir = TempDir::new();
        let mut writer = ResumableFileWriter::new(dir.part_path());
        let result = writer.write_chunk(b"data");
        assert_eq!(result.net_error, ERR_UNEXPECTED);
        assert!(result.invalidate_partial_file);
        assert_eq!(
            writer.flush_and_close(CloseReason::Success).net_error,
            ERR_UNEXPECTED
        );
    }

    #[test]
    fn write_after_close_and_repeated_close_are_safe() {
        let dir = TempDir::new();
        let mut writer = ResumableFileWriter::new(dir.part_path());
        assert_eq!(writer.open_for_truncate().net_error, OK);
        let first_close = writer.flush_and_close(CloseReason::Success);
        assert_eq!(first_close.net_error, OK);
        assert_eq!(first_close.content_size, 0);
        assert!(dir.part_path().exists());
        // A second close with a failed request must not delete the empty file.
        let second_close = writer.flush_and_close(CloseReason::RequestFailed);
        assert_eq!(second_close.net_error, OK);
        assert_eq!(second_close.content_size, 0);
        assert!(dir.part_path().exists());
        let write_after_close = writer.write_chunk(b"late");
        assert_eq!(write_after_close.net_error, ERR_UNEXPECTED);
        assert!(write_after_close.invalidate_partial_file);
        assert_eq!(
            writer.flush_and_close(CloseReason::Success).net_error,
            ERR_UNEXPECTED
        );
    }

    #[test]
    fn sticky_error_preserved_across_methods_and_double_open() {
        let dir = TempDir::new();
        {
            let mut writer = ResumableFileWriter::new(dir.part_path());
            let first_error = writer.open_for_append(5);
            assert_eq!(first_error.net_error, ERR_FILE_NOT_FOUND);
            fs::write(dir.part_path(), "abcde").expect("write");
            assert_eq!(writer.open_for_append(5).net_error, ERR_FILE_NOT_FOUND);
            assert_eq!(writer.open_for_truncate().net_error, ERR_FILE_NOT_FOUND);
            assert_eq!(writer.verify_file_length(5).net_error, ERR_FILE_NOT_FOUND);
            assert_eq!(writer.write_chunk(b"x").net_error, ERR_FILE_NOT_FOUND);
            assert_eq!(
                writer.flush_and_close(CloseReason::RequestFailed).net_error,
                ERR_FILE_NOT_FOUND
            );
            assert!(dir.part_path().exists());
        }
        // Opening twice latches ERR_UNEXPECTED and keeps the append cleanup.
        fs::write(dir.part_path(), "prefix").expect("write");
        {
            let mut writer = ResumableFileWriter::new(dir.part_path());
            assert_eq!(writer.open_for_append(6).net_error, OK);
            let second_open = writer.open_for_truncate();
            assert_eq!(second_open.net_error, ERR_UNEXPECTED);
            assert!(second_open.invalidate_partial_file);
            assert_eq!(
                writer.flush_and_close(CloseReason::RequestFailed).net_error,
                ERR_UNEXPECTED
            );
            assert!(dir.part_path().exists());
        }
    }

    #[test]
    fn negative_expected_offset_rejected() {
        let dir = TempDir::new();
        let mut append_writer = ResumableFileWriter::new(dir.part_path());
        let append_result = append_writer.open_for_append(-1);
        assert_eq!(append_result.net_error, ERR_INVALID_ARGUMENT);
        assert!(append_result.invalidate_partial_file);
        let mut verify_writer = ResumableFileWriter::new(dir.part_path());
        let verify_result = verify_writer.verify_file_length(-1);
        assert_eq!(verify_result.net_error, ERR_INVALID_ARGUMENT);
        assert!(verify_result.invalidate_partial_file);
    }

    #[test]
    fn open_for_truncate_failure_does_not_delete_path() {
        let dir = TempDir::new();
        {
            let path = dir.0.join("missing_dir").join("part");
            let mut missing_parent = ResumableFileWriter::new(path);
            let open_result = missing_parent.open_for_truncate();
            assert_ne!(open_result.net_error, OK);
            assert!(open_result.invalidate_partial_file);
            assert_eq!(
                open_result.net_error,
                missing_parent
                    .flush_and_close(CloseReason::RequestFailed)
                    .net_error
            );
        }
        fs::create_dir(dir.part_path()).expect("create dir");
        {
            let mut dir_collision = ResumableFileWriter::new(dir.part_path());
            let open_result = dir_collision.open_for_truncate();
            assert_ne!(open_result.net_error, OK);
            assert!(open_result.invalidate_partial_file);
            assert_eq!(
                open_result.net_error,
                dir_collision
                    .flush_and_close(CloseReason::RequestFailed)
                    .net_error
            );
            assert!(dir.part_path().is_dir());
        }
    }

    #[test]
    fn multiple_chunks_and_non_empty_failed_truncate_preserved() {
        let dir = TempDir::new();
        let mut writer = ResumableFileWriter::new(dir.part_path());
        assert_eq!(writer.open_for_truncate().net_error, OK);
        let empty_write = writer.write_chunk(b"");
        assert_eq!(empty_write.net_error, OK);
        assert_eq!(empty_write.content_size, 0);
        let first_write = writer.write_chunk(b"hello ");
        assert_eq!(first_write.net_error, OK);
        assert_eq!(first_write.content_size, 6);
        let second_write = writer.write_chunk(b"world");
        assert_eq!(second_write.net_error, OK);
        assert_eq!(second_write.content_size, 11);
        let close_result = writer.flush_and_close(CloseReason::RequestFailed);
        assert_eq!(close_result.net_error, OK);
        assert_eq!(close_result.content_size, 11);
        assert_eq!(read(&dir.part_path()), "hello world");
    }

    #[test]
    fn rejects_directory_for_verify_and_append() {
        let dir = TempDir::new();
        fs::create_dir(dir.part_path()).expect("create dir");
        {
            let mut verify_writer = ResumableFileWriter::new(dir.part_path());
            let result = verify_writer.verify_file_length(0);
            assert_eq!(result.net_error, ERR_ACCESS_DENIED);
            assert!(result.invalidate_partial_file);
        }
        {
            let mut append_writer = ResumableFileWriter::new(dir.part_path());
            let result = append_writer.open_for_append(0);
            assert_eq!(result.net_error, ERR_ACCESS_DENIED);
            assert!(result.invalidate_partial_file);
        }
    }

    #[test]
    fn rejects_symlink_without_modifying_target() {
        let dir = TempDir::new();
        let target = dir.0.join("target");
        fs::write(&target, "prefix").expect("write");
        std::os::unix::fs::symlink(&target, dir.part_path()).expect("symlink");
        {
            let mut verify_writer = ResumableFileWriter::new(dir.part_path());
            let result = verify_writer.verify_file_length(6);
            assert_ne!(result.net_error, OK);
            assert!(result.invalidate_partial_file);
        }
        {
            let mut append_writer = ResumableFileWriter::new(dir.part_path());
            let result = append_writer.open_for_append(6);
            assert_ne!(result.net_error, OK);
            assert!(result.invalidate_partial_file);
        }
        {
            let mut truncate_writer = ResumableFileWriter::new(dir.part_path());
            let result = truncate_writer.open_for_truncate();
            assert_ne!(result.net_error, OK);
            assert!(result.invalidate_partial_file);
        }
        assert_eq!(read(&target), "prefix");
    }
}
