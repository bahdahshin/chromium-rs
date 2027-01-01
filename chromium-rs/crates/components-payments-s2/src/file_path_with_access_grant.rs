// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/remote_cocoa/common/file_path_with_access_grant.h`.
//!
//! The header has no `.cc` in this slice. The macOS grant creation and
//! acquisition are in a `.mm` file that is not in the slice, and they are the
//! trait [`FileAccessGrants`], which the caller supplies. The kill switch
//! `kMacAppShimFileAccessGrants` is a feature whose default is set in that
//! file, so it is the `enabled` argument of the functions that need it.

use std::path::{Path, PathBuf};

/// Upper bound on serialized access grant bytes accepted over Mojo IPC.
/// `base::KiB(64)`.
pub const MAX_FILE_ACCESS_GRANT_SIZE: usize = 64 * 1024;

/// The macOS calls of the access grants, supplied by the caller.
pub trait FileAccessGrants {
    /// Creates the serialized grant for `path`. `None` when the path does not
    /// exist or the grant cannot be created.
    fn create_grant(&self, path: &Path) -> Option<Vec<u8>>;

    /// Acquires the access of `grant` for the current process, without
    /// showing UI. Returns true on success.
    fn acquire_grant(&self, path: &Path, grant: &[u8]) -> bool;
}

/// A macOS `PathBuf` with an opaque serialized file access grant (plain
/// `NSURL` bookmark data). The grant is optional.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilePathWithAccessGrant {
    path: PathBuf,
    access_grant: Vec<u8>,
}

impl FilePathWithAccessGrant {
    /// `FilePathWithAccessGrant()`: an empty path and no grant.
    pub fn new() -> Self {
        Self::default()
    }

    /// `explicit FilePathWithAccessGrant(base::FilePath path)`: a path with no
    /// grant. Makes no filesystem or Foundation calls.
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            path,
            access_grant: Vec::new(),
        }
    }

    /// The private constructor of the C++ that takes the grant bytes.
    fn from_parts(path: PathBuf, access_grant: Vec<u8>) -> Self {
        Self { path, access_grant }
    }

    /// `CreateWithAccessGrant(path)`: a path with a best-effort grant.
    ///
    /// When the kill switch is off, or `path` is empty or relative, or no grant
    /// is created, the result has no grant and keeps `path`.
    pub fn create_with_access_grant(
        enabled: bool,
        grants: &dyn FileAccessGrants,
        path: PathBuf,
    ) -> Self {
        if !enabled || path.as_os_str().is_empty() || !path.is_absolute() {
            return Self::from_path(path);
        }
        match grants.create_grant(&path) {
            Some(access_grant) if !access_grant.is_empty() => Self::from_parts(path, access_grant),
            _ => Self::from_path(path),
        }
    }

    /// `CreateWithRawAccessGrantForTesting(path, access_grant)`.
    pub fn create_with_raw_access_grant_for_testing(path: PathBuf, access_grant: Vec<u8>) -> Self {
        Self::from_parts(path, access_grant)
    }

    /// `AcquireAccess()`: acquires the grant, without changing the path, so that
    /// symlinks are preserved. Returns true iff the kill switch is on, a grant
    /// was present, and the acquisition succeeded.
    pub fn acquire_access(&self, enabled: bool, grants: &dyn FileAccessGrants) -> bool {
        if !enabled || self.access_grant.is_empty() {
            return false;
        }
        grants.acquire_grant(&self.path, &self.access_grant)
    }

    /// `path_without_acquiring_access()`: the stored path, without acquiring any
    /// grant.
    pub fn path_without_acquiring_access(&self) -> &Path {
        &self.path
    }

    /// `has_access_grant()`.
    pub fn has_access_grant(&self) -> bool {
        !self.access_grant.is_empty()
    }

    /// `access_grant()`.
    pub fn access_grant(&self) -> &[u8] {
        &self.access_grant
    }
}

/// `CreateFilePathsWithAccessGrants`: a grant for each path.
pub fn create_file_paths_with_access_grants(
    enabled: bool,
    grants: &dyn FileAccessGrants,
    paths: &[PathBuf],
) -> Vec<FilePathWithAccessGrant> {
    paths
        .iter()
        .map(|path| {
            FilePathWithAccessGrant::create_with_access_grant(enabled, grants, path.clone())
        })
        .collect()
}

/// `WrapFilePathsWithoutAccessGrants`: the paths, with no grants.
pub fn wrap_file_paths_without_access_grants(paths: &[PathBuf]) -> Vec<FilePathWithAccessGrant> {
    paths
        .iter()
        .map(|path| FilePathWithAccessGrant::from_path(path.clone()))
        .collect()
}

/// `AcquireAccessAndExtractFilePaths`: acquires the grant of each file and
/// returns the paths.
pub fn acquire_access_and_extract_file_paths(
    enabled: bool,
    grants: &dyn FileAccessGrants,
    files: &[FilePathWithAccessGrant],
) -> Vec<PathBuf> {
    files
        .iter()
        .map(|file| {
            file.acquire_access(enabled, grants);
            file.path_without_acquiring_access().to_path_buf()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeGrants {
        acquired: RefCell<Vec<PathBuf>>,
    }

    impl FileAccessGrants for FakeGrants {
        fn create_grant(&self, path: &Path) -> Option<Vec<u8>> {
            // Only absolute paths in the fake file system have a grant.
            (path == Path::new("/exists")).then(|| b"grant".to_vec())
        }

        fn acquire_grant(&self, path: &Path, grant: &[u8]) -> bool {
            self.acquired.borrow_mut().push(path.to_path_buf());
            grant == b"grant"
        }
    }

    #[test]
    fn grant_is_created_for_absolute_existing_paths_when_enabled() {
        let grants = FakeGrants::default();
        let file = FilePathWithAccessGrant::create_with_access_grant(
            true,
            &grants,
            PathBuf::from("/exists"),
        );
        assert!(file.has_access_grant());
        assert_eq!(file.access_grant(), b"grant");
        assert_eq!(file.path_without_acquiring_access(), Path::new("/exists"));
    }

    #[test]
    fn no_grant_when_disabled_relative_empty_or_missing() {
        let grants = FakeGrants::default();
        for (enabled, path) in [
            (false, "/exists"),
            (true, "relative/exists"),
            (true, ""),
            (true, "/missing"),
        ] {
            let file = FilePathWithAccessGrant::create_with_access_grant(
                enabled,
                &grants,
                PathBuf::from(path),
            );
            assert!(!file.has_access_grant(), "path={path}");
            assert_eq!(file.path_without_acquiring_access(), Path::new(path));
        }
    }

    #[test]
    fn acquire_access_needs_the_switch_and_a_grant() {
        let grants = FakeGrants::default();
        let with_grant = FilePathWithAccessGrant::create_with_raw_access_grant_for_testing(
            PathBuf::from("/exists"),
            b"grant".to_vec(),
        );
        assert!(!with_grant.acquire_access(false, &grants));
        assert!(with_grant.acquire_access(true, &grants));
        assert_eq!(grants.acquired.borrow().len(), 1);

        let without = FilePathWithAccessGrant::from_path(PathBuf::from("/exists"));
        assert!(!without.acquire_access(true, &grants));
        assert_eq!(grants.acquired.borrow().len(), 1);
    }

    #[test]
    fn wrap_and_extract_round_trip() {
        let paths = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let wrapped = wrap_file_paths_without_access_grants(&paths);
        assert!(wrapped.iter().all(|file| !file.has_access_grant()));
        let grants = FakeGrants::default();
        assert_eq!(
            acquire_access_and_extract_file_paths(true, &grants, &wrapped),
            paths
        );
        assert!(grants.acquired.borrow().is_empty());
        let created = create_file_paths_with_access_grants(true, &grants, &paths);
        assert_eq!(created.len(), 2);
    }

    #[test]
    fn size_limit_is_64_kib() {
        assert_eq!(MAX_FILE_ACCESS_GRANT_SIZE, 65_536);
    }
}
