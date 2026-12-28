// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The operating-system calls that `file_conductor.cc` makes on Windows, as a
//! trait. The C++ calls `::MoveFileEx`, `::CopyFile`, `::DeleteFile` and the
//! others directly, and reads the error with `::GetLastError()`. Here each call
//! returns the error code, and the caller gets the code of the last attempt.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// The Windows error codes that `file_conductor.cc` looks at, and `Other` for
/// every other code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    /// `ERROR_FILE_NOT_FOUND`.
    FileNotFound,
    /// `ERROR_PATH_NOT_FOUND`.
    PathNotFound,
    /// `ERROR_ALREADY_EXISTS`.
    AlreadyExists,
    /// `ERROR_ACCESS_DENIED`.
    AccessDenied,
    /// `ERROR_SHARING_VIOLATION`.
    SharingViolation,
    /// `ERROR_NOT_SAME_DEVICE`.
    NotSameDevice,
    /// `ERROR_DIRECTORY`.
    Directory,
    /// Any other error code.
    Other(u32),
}

/// `FILE_ATTRIBUTE_READONLY`.
pub const FILE_ATTRIBUTE_READONLY: u32 = 0x1;

/// `INVALID_FILE_ATTRIBUTES`.
pub const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;

/// The file-system calls that the conductor makes. A backend supplies them.
pub trait FileSystem {
    /// `::CreateDirectory(path, nullptr)`.
    fn create_directory(&self, path: &Path) -> Result<(), FsError>;

    /// `::RemoveDirectory(path)`.
    fn remove_directory(&self, path: &Path) -> Result<(), FsError>;

    /// `::MoveFileEx(source, destination, MOVEFILE_COPY_ALLOWED)`.
    fn move_file_ex(&self, source: &Path, destination: &Path) -> Result<(), FsError>;

    /// `::CopyFile(source, destination, TRUE)`: fails if `destination` exists.
    fn copy_file(&self, source: &Path, destination: &Path) -> Result<(), FsError>;

    /// `::DeleteFile(path)`.
    fn delete_file(&self, path: &Path) -> Result<(), FsError>;

    /// `::GetFileAttributes(path)`: `INVALID_FILE_ATTRIBUTES` on failure.
    fn get_file_attributes(&self, path: &Path) -> u32;

    /// `::SetFileAttributes(path, attributes)`.
    fn set_file_attributes(&self, path: &Path, attributes: u32) -> Result<(), FsError>;

    /// `base::PathExists`.
    fn path_exists(&self, path: &Path) -> bool;

    /// `base::CreateTemporaryDirInDir(parent, {}, &out)`: a new directory with
    /// a unique name in `parent`, or `None` on failure.
    fn create_temporary_dir_in_dir(&self, parent: &Path) -> Option<PathBuf>;

    /// `base::DeletePathRecursively(path)`.
    fn delete_path_recursively(&self, path: &Path) -> bool;

    /// `base::FileEnumerator` with `FILES | DIRECTORIES`, not recursive, and
    /// `STOP_ENUMERATION` on error. Returns the entries in order. An `Err`
    /// entry is the error that ends the enumeration: it is the
    /// `FindFirstFileEx` error if it comes first, and the `FindNextFile` error
    /// after that. Returns no entries (and `Err`) if the directory cannot be
    /// opened at all.
    fn enumerate(&self, dir: &Path) -> Vec<Result<PathBuf, FsError>>;

    /// `base::PlatformThread::Sleep`.
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}
