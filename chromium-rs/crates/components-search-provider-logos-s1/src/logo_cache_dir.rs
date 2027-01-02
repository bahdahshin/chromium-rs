// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/search_provider_logos/logo_cache_dir.h` and
//! `logo_cache_dir_posix.cc`: a cache directory that does not follow symbolic
//! links.
//!
//! The C++ POSIX version keeps a file descriptor of the directory and uses
//! `openat` and `unlinkat`. `std` has no `openat`, so this port reaches the
//! entries through `/proc/self/fd/<n>`, which names the directory that the
//! descriptor holds. A directory replaced by a symbolic link after `open` does
//! not redirect later operations, as with `openat`. Every file operation still
//! opens with `O_NOFOLLOW`, checks that the entry is a regular file and writes
//! through a new file, as the C++ does.
//!
//! The `logo_cache_dir_default.cc` version, for systems other than POSIX, is not
//! ported: it is compiled only for Windows.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// `O_NOFOLLOW` on Linux. The value depends on the architecture: 0100000 on
/// arm, aarch64 and powerpc, and 0400000 elsewhere.
#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_NOFOLLOW: i32 = 0o400000;

/// `O_DIRECTORY` on Linux: 0040000 on arm, aarch64 and powerpc, and 0200000
/// elsewhere.
#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_DIRECTORY: i32 = 0o040000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_DIRECTORY: i32 = 0o200000;

#[cfg(test)]
mod tests;

/// `base::IsLink`: whether the path itself is a symbolic link.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// `base::FilePath::StripTrailingSeparators`.
pub(crate) fn strip_trailing_separators(path: &Path) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let mut end = bytes.len();
    while end > 1 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    PathBuf::from(OsStr::from_bytes(&bytes[..end]))
}

/// `FilePath::DirName`, for paths that have no parent as `.`.
fn dir_name(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// `open(dir, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)`.
fn open_directory(dir_path: &Path) -> Option<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW)
        .open(dir_path)
        .ok()
}

/// Whether the entry does not exist, as the C++ `errno == ENOENT` check.
fn is_missing(dir_path: &Path) -> bool {
    matches!(fs::symlink_metadata(dir_path), Err(error) if error.kind() == ErrorKind::NotFound)
}

fn is_cache_directory_or_parent_link(cache_directory: &Path) -> bool {
    cache_directory.as_os_str().is_empty()
        || is_link(cache_directory)
        || is_link(&dir_name(cache_directory))
}

/// `LogoCacheDir`.
#[derive(Debug, Default)]
pub struct LogoCacheDir {
    /// The opened directory, or `None` for an invalid handle.
    dir: Option<File>,
}

impl LogoCacheDir {
    /// `LogoCacheDir::Open`. Opens `cache_directory` without following symbolic
    /// links, creating it first when `create_if_missing` is true. Returns an
    /// invalid handle if the path is empty, missing (when not creating), or
    /// traverses a symlinked cache or parent directory.
    pub fn open(cache_directory: &Path, create_if_missing: bool) -> LogoCacheDir {
        let dir_path = strip_trailing_separators(cache_directory);
        if is_cache_directory_or_parent_link(&dir_path) {
            return LogoCacheDir::default();
        }
        if let Some(dir) = open_directory(&dir_path) {
            return LogoCacheDir { dir: Some(dir) };
        }
        // Only a missing directory is created, and only when asked to.
        if !create_if_missing || !is_missing(&dir_path) {
            return LogoCacheDir::default();
        }
        // `base::CreateDirectory()` succeeds if `dir_path` was replaced with a
        // symlink to an existing directory, so re-verify and open with
        // O_NOFOLLOW.
        if fs::create_dir_all(&dir_path).is_err() || is_cache_directory_or_parent_link(&dir_path) {
            return LogoCacheDir::default();
        }
        LogoCacheDir {
            dir: open_directory(&dir_path),
        }
    }

    /// `LogoCacheDir::IsValid`.
    pub fn is_valid(&self) -> bool {
        self.dir.is_some()
    }

    /// The path of `file_name` relative to the opened directory. The directory
    /// is reached through its descriptor, so a path that was swapped after
    /// `open` does not redirect the operation, as with the C++ `openat`.
    fn entry_path(&self, file_name: &OsStr) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        Some(PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd())).join(file_name))
    }

    /// `LogoCacheDir::ReadFile`. Reads the regular file `file_name` into
    /// `contents` without following symbolic links. Returns `true` on success.
    ///
    /// # Panics
    ///
    /// Panics if the handle is not valid (`CHECK(IsValid())`).
    pub fn read_file(&self, file_name: &OsStr, contents: &mut Vec<u8>) -> bool {
        assert!(
            self.is_valid(),
            "LogoCacheDir::read_file on an invalid handle"
        );
        let Some(file_path) = self.entry_path(file_name) else {
            return false;
        };
        // `O_NONBLOCK` keeps a FIFO planted at `file_name` from blocking.
        let Ok(mut file) = OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(&file_path)
        else {
            return false;
        };
        match file.metadata() {
            Ok(metadata) if metadata.is_file() => {}
            _ => return false,
        }
        file.read_to_end(contents).is_ok()
    }

    /// `LogoCacheDir::WriteFile`. Replaces `file_name` with a newly created
    /// regular file containing `data`, without following symbolic links or
    /// truncating hard-link targets. Returns `true` on success.
    ///
    /// # Panics
    ///
    /// Panics if the handle is not valid (`CHECK(IsValid())`).
    pub fn write_file(&self, file_name: &OsStr, data: &[u8]) -> bool {
        assert!(
            self.is_valid(),
            "LogoCacheDir::write_file on an invalid handle"
        );
        // Unlink any existing entry first so neither a symlink nor a hard link
        // at `file_name` can be followed or have its target truncated.
        if !self.remove_file(file_name) {
            return false;
        }
        let Some(file_path) = self.entry_path(file_name) else {
            return false;
        };
        let Ok(mut file) = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(O_NOFOLLOW)
            .mode(0o600)
            .open(&file_path)
        else {
            return false;
        };
        if file.write_all(data).is_err() {
            drop(file);
            let _ = fs::remove_file(&file_path);
            return false;
        }
        true
    }

    /// `LogoCacheDir::RemoveFile`. Unlinks `file_name` inside the cache
    /// directory. Returns `true` if the entry was removed or did not exist.
    ///
    /// # Panics
    ///
    /// Panics if the handle is not valid (`CHECK(IsValid())`).
    pub fn remove_file(&self, file_name: &OsStr) -> bool {
        assert!(
            self.is_valid(),
            "LogoCacheDir::remove_file on an invalid handle"
        );
        let Some(file_path) = self.entry_path(file_name) else {
            return false;
        };
        match fs::remove_file(file_path) {
            Ok(()) => true,
            Err(error) => error.kind() == ErrorKind::NotFound,
        }
    }
}

/// `O_NONBLOCK` on Linux: 04000 in asm-generic/fcntl.h, as on x86 and x86_64
/// (checked against the sysroot headers). Not compared for other
/// architectures, such as MIPS, SPARC and Alpha, which have other values.
const O_NONBLOCK: i32 = 0o4000;
