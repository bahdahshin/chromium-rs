// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/transferable_directory.h` and `.cc`.
//!
//! On some platforms a directory is sent as a handle across process
//! boundaries, and mounted to a path in the receiver. On Linux and ChromeOS the
//! directory is shared through the filesystem, so no handle is needed. Then
//! `open_for_transfer` and `mount` are not used, as in C++.

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

/// `network::TransferableDirectory`. It holds a path, and on platforms that need
/// it, a handle to the directory.
///
/// Difference from the C++: `mojo::PlatformHandle` is an `OwnedFd`, the file
/// descriptor that Linux uses for the handle.
#[derive(Debug, Default)]
pub struct TransferableDirectory {
    /// The path to the source directory for the producer, or the mounted location
    /// for the consumer. It is empty on the consumer until `mount` is called.
    path: PathBuf,
    /// The handle to the directory. `open_for_transfer` fills it on platforms
    /// that need it. `mount` mounts it at `path` and clears it.
    handle: Option<OwnedFd>,
}

impl TransferableDirectory {
    /// `TransferableDirectory()`: an empty directory with no handle.
    pub fn new() -> Self {
        Self::default()
    }

    /// `explicit TransferableDirectory(const base::FilePath&)`.
    pub fn from_path(path: PathBuf) -> Self {
        Self { path, handle: None }
    }

    /// `explicit TransferableDirectory(mojo::PlatformHandle)`. It is used by the
    /// Mojo traits of the directory, which are not in this crate.
    pub fn from_platform_handle(handle: OwnedFd) -> Self {
        Self {
            path: PathBuf::new(),
            handle: Some(handle),
        }
    }

    /// `TransferableDirectory::operator=(TransferableDirectory&&)`. The other
    /// directory's handle is taken if it has one, and its path otherwise.
    pub fn assign_from(&mut self, other: TransferableDirectory) {
        if other.has_valid_handle() {
            let mut other = other;
            self.handle = other.take_handle();
            self.path = PathBuf::new();
        } else {
            self.handle = None;
            self.path = other.path;
        }
    }

    /// `TransferableDirectory::operator=(const base::FilePath&)`.
    ///
    /// The path cannot change once `open_for_transfer` was called, so the C++
    /// code has a `DCHECK` here.
    pub fn assign_path(&mut self, path: PathBuf) {
        debug_assert!(!self.has_valid_handle());
        self.path = path;
    }

    /// `TransferableDirectory::path()`.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `TransferableDirectory::ClearPath()`.
    pub fn clear_path(&mut self) {
        self.path = PathBuf::new();
    }

    /// `HasValidHandle()`: true if a handle is held.
    pub fn has_valid_handle(&self) -> bool {
        self.handle.is_some()
    }

    /// `TransferableDirectory::IsOpenForTransferRequired()`. It is true on the
    /// platforms that need a handle to send a directory. The C++ value comes from
    /// `IS_DIRECTORY_TRANSFER_REQUIRED`, a build flag that is not in the source
    /// tree. This port uses false, see lib.rs.
    pub fn is_open_for_transfer_required() -> bool {
        false
    }

    /// `TransferableDirectory::OpenForTransfer()`. It gets a handle to `path`,
    /// and may block, so it is called on an I/O thread. Callers check
    /// [`Self::is_open_for_transfer_required`] first.
    ///
    /// The C++ code is `NOTREACHED` on Linux and ChromeOS. Here it asserts in
    /// debug builds and changes nothing.
    #[allow(clippy::assertions_on_constants)]
    pub fn open_for_transfer(&mut self) {
        debug_assert!(false, "Directory transfer not supported on this platform.");
    }

    /// `TransferableDirectory::NeedsMount()`: true if a handle must be mounted
    /// before the path can be used.
    pub fn needs_mount(&self) -> bool {
        self.has_valid_handle()
    }

    /// `TransferableDirectory::TakeHandle()`. The handle moves out, and the
    /// directory is left without one. C++ `DCHECK`s that there is one.
    pub fn take_handle(&mut self) -> Option<OwnedFd> {
        debug_assert!(self.has_valid_handle());
        self.handle.take()
    }

    /// `TransferableDirectory::Mount()`. It mounts the handle at the path and
    /// returns a closure that dismounts it. The closure is not run on delete, so
    /// that shutdown can skip the unmount.
    ///
    /// The C++ code is `NOTREACHED` on Linux and ChromeOS, as
    /// [`Self::open_for_transfer`] is. Here it asserts in debug builds and returns
    /// a closure that does nothing.
    #[allow(clippy::assertions_on_constants)]
    #[must_use]
    pub fn mount(&mut self) -> Box<dyn FnOnce()> {
        debug_assert!(false, "Directory transfer not supported on this platform.");
        Box::new(|| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const kDirPath: &str = "/some/directory";

    /// `TransferableDirectoryTest.ManipulatePathOnly`.
    #[test]
    fn manipulate_path_only() {
        // Initialize empty TransferableDirectory with path.
        let mut dir = TransferableDirectory::new();
        assert!(dir.path().as_os_str().is_empty());
        dir.assign_path(PathBuf::from(kDirPath));
        assert_eq!(dir.path(), Path::new(kDirPath));

        // Reassign to path.
        let kReassignedPath = "/reassigned/path";
        dir.assign_path(PathBuf::from(kReassignedPath));
        assert_eq!(dir.path(), Path::new(kReassignedPath));

        // Reassign to another TransferableDirectory.
        let mut assigned = TransferableDirectory::new();
        assigned.assign_from(dir);
        assert_eq!(assigned.path(), Path::new(kReassignedPath));

        // Construct with path.
        let constructed = TransferableDirectory::from_path(PathBuf::from(kDirPath));
        assert_eq!(constructed.path(), Path::new(kDirPath));
    }

    /// `TransferableDirectoryTest.OpenAndMountNotSupportedForPlatform`, the test
    /// that is active on Linux and ChromeOS.
    #[test]
    fn open_and_mount_not_supported_for_platform() {
        let mut dir = TransferableDirectory::new();
        dir.assign_path(PathBuf::from(kDirPath));
        assert_eq!(dir.path(), Path::new(kDirPath));

        assert!(!TransferableDirectory::is_open_for_transfer_required());
        assert!(!dir.needs_mount());
    }
}
