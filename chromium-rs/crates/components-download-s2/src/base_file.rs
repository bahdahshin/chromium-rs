// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for `base::File` (`base/files/file.h`), which no crate has.
//!
//! It holds an operating system file, or nothing. An invalid file is the
//! default value, as `base::File()` is. Only the operations that the files of
//! this crate use are here: opening a file for reading, whether it is valid,
//! its information, and duplicating it.

use std::fs::{File as StdFile, OpenOptions};
use std::path::Path;

#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

/// `O_NOFOLLOW` on Linux. The value differs by architecture, as in the kernel
/// headers: 0100000 on arm, aarch64, powerpc and powerpc64, 0400000 elsewhere.
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "arm",
        target_arch = "aarch64",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    )
))]
const O_NOFOLLOW: i32 = 0o100000;

/// `O_NOFOLLOW` on Linux, on the architectures that are not listed above.
#[cfg(all(
    target_os = "linux",
    not(any(
        target_arch = "arm",
        target_arch = "aarch64",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    ))
))]
const O_NOFOLLOW: i32 = 0o400000;

/// `base::File` as far as this crate uses it. The default value is invalid.
#[derive(Debug, Default)]
pub struct File {
    file: Option<StdFile>,
}

/// `base::File::Info`, the fields that the files of this crate read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub is_directory: bool,
    pub is_symbolic_link: bool,
}

impl File {
    /// `base::File()`: a file that is not valid.
    pub fn new() -> Self {
        Self { file: None }
    }

    /// `base::File(path, base::File::FLAG_OPEN | base::File::FLAG_READ)`.
    /// A file that cannot be opened is invalid.
    pub fn open_read(path: &Path) -> Self {
        Self {
            file: OpenOptions::new().read(true).open(path).ok(),
        }
    }

    /// `base::File(path, FLAG_OPEN | FLAG_READ | FLAG_NO_FOLLOW)`. A symbolic
    /// link in the last component is not followed, so the open fails.
    /// `FLAG_NO_FOLLOW` is honored on Linux only: elsewhere the flag is left
    /// out.
    pub fn open_read_no_follow(path: &Path) -> Self {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(target_os = "linux")]
        options.custom_flags(O_NOFOLLOW);
        Self {
            file: options.open(path).ok(),
        }
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.file.is_some()
    }

    /// `GetInfo()`. `None` if the file is not valid or its information cannot
    /// be read. As in `base::File`, the information is read from the open file,
    /// so `is_symbolic_link` is false for an open file.
    pub fn get_info(&self) -> Option<FileInfo> {
        let metadata = self.file.as_ref()?.metadata().ok()?;
        Some(FileInfo {
            is_directory: metadata.is_dir(),
            is_symbolic_link: metadata.file_type().is_symlink(),
        })
    }

    /// `Duplicate()`: a new handle for the same file. The duplicate of an
    /// invalid file, or a duplicate that the system refuses, is invalid.
    pub fn duplicate(&self) -> Self {
        Self {
            file: self.file.as_ref().and_then(|file| file.try_clone().ok()),
        }
    }
}
