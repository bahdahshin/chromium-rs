// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fileapi/file_access_permissions.{h,cc}`.
//!
//! The C++ `base::Lock` protects the map. The Rust map sits behind a
//! `Mutex`, so the same lock is taken by each call, and it is never held while
//! another call runs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use storage_browser_s1::file_path::FilePath;
use url_s3::origin::Origin;

/// `FileAccessPermissions`: which origins may access which paths.
#[derive(Default)]
pub struct FileAccessPermissions {
    /// `path_map_`: the paths that each origin may access, keyed by origin.
    path_map: Mutex<BTreeMap<Origin, BTreeSet<FilePath>>>,
}

impl FileAccessPermissions {
    /// Creates an object with no permissions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Grants `origin` access to `path`.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if `path` is empty.
    pub fn grant_access_permission(&self, origin: &Origin, path: &FilePath) {
        assert!(!path.is_empty(), "the path must not be empty");
        let mut path_map = self.lock();
        path_map
            .entry(origin.clone())
            .or_default()
            .insert(path.clone());
    }

    /// Checks whether `origin` has permission to access `path`. The permission
    /// of a directory covers the files below it.
    #[must_use]
    pub fn has_access_permission(&self, origin: &Origin, path: &FilePath) -> bool {
        let path_map = self.lock();
        let Some(path_set) = path_map.get(origin) else {
            return false;
        };
        // Check this file and walk up its directory tree to find if this extension
        // has access to it.
        let mut current_path = path.strip_trailing_separators();
        let mut last_path = FilePath::new();
        while current_path != last_path {
            if path_set.contains(&current_path) {
                return true;
            }
            last_path = current_path.clone();
            current_path = current_path.dir_name();
        }
        false
    }

    /// Revokes all file permissions of `origin`.
    pub fn revoke_permissions(&self, origin: &Origin) {
        self.lock().remove(origin);
    }

    /// Takes the lock. A poisoned lock still holds the map, which is kept as it is.
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<Origin, BTreeSet<FilePath>>> {
        self.path_map
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(url: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &url_parse_s1::gurl(url))
    }

    fn path(text: &str) -> FilePath {
        FilePath::from_utf8_unsafe(text)
    }

    #[test]
    fn grant_and_check() {
        let permissions = FileAccessPermissions::new();
        let a = origin("https://a.com/");
        let b = origin("https://b.com/");
        assert!(!permissions.has_access_permission(&a, &path("/tmp/file.txt")));

        permissions.grant_access_permission(&a, &path("/tmp/file.txt"));
        assert!(permissions.has_access_permission(&a, &path("/tmp/file.txt")));
        // Other origins get nothing.
        assert!(!permissions.has_access_permission(&b, &path("/tmp/file.txt")));
        // Other files get nothing.
        assert!(!permissions.has_access_permission(&a, &path("/tmp/other.txt")));
    }

    #[test]
    fn directory_grant_covers_children() {
        let permissions = FileAccessPermissions::new();
        let a = origin("https://a.com/");
        permissions.grant_access_permission(&a, &path("/home/user/docs"));
        assert!(permissions.has_access_permission(&a, &path("/home/user/docs")));
        assert!(permissions.has_access_permission(&a, &path("/home/user/docs/")));
        assert!(permissions.has_access_permission(&a, &path("/home/user/docs/x/y.txt")));
        assert!(!permissions.has_access_permission(&a, &path("/home/user/docsx")));
        assert!(!permissions.has_access_permission(&a, &path("/home/user")));
    }

    #[test]
    fn revoke_removes_the_origin_only() {
        let permissions = FileAccessPermissions::new();
        let a = origin("https://a.com/");
        let b = origin("https://b.com/");
        permissions.grant_access_permission(&a, &path("/x"));
        permissions.grant_access_permission(&b, &path("/x"));
        permissions.revoke_permissions(&a);
        assert!(!permissions.has_access_permission(&a, &path("/x")));
        assert!(permissions.has_access_permission(&b, &path("/x")));
    }

    /// `FileAccessChecks`: the same sequence of grants, checks and revokes as
    /// the C++ test, with the same origins and paths.
    #[test]
    fn file_access_checks() {
        let good_dir = path("/root/dir");
        let bad_dir = path("/root");
        let good_file = path("/root/dir/good_file.txt");
        let bad_file = path("/root/dir/bad_file.txt");
        let extension1_origin = origin("chrome-extension://ddammdhioacbehjngdmkjcjbnfginlla/");
        let extension2_origin = origin("chrome-extension://jkhdjkhkhsdkfhsdkhrterwmtermeter/");
        let app_origin = origin("chrome://file-manager");
        let permissions = FileAccessPermissions::new();

        // By default extension have no access to any local file.
        assert!(!permissions.has_access_permission(&extension1_origin, &good_dir));
        assert!(!permissions.has_access_permission(&extension1_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension1_origin, &bad_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_dir));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &bad_file));
        assert!(!permissions.has_access_permission(&app_origin, &good_dir));
        assert!(!permissions.has_access_permission(&app_origin, &good_file));
        assert!(!permissions.has_access_permission(&app_origin, &bad_file));

        // After granting file access to the handler extension for a given file, it
        // can only access that file an nothing else.
        permissions.grant_access_permission(&extension1_origin, &good_file);
        assert!(!permissions.has_access_permission(&extension1_origin, &good_dir));
        assert!(permissions.has_access_permission(&extension1_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension1_origin, &bad_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_dir));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &bad_file));
        assert!(!permissions.has_access_permission(&app_origin, &good_dir));
        assert!(!permissions.has_access_permission(&app_origin, &good_file));
        assert!(!permissions.has_access_permission(&app_origin, &bad_file));

        // After granting file access to the handler extension for a given directory,
        // it can access that directory and all files within it.
        permissions.grant_access_permission(&extension2_origin, &good_dir);
        assert!(!permissions.has_access_permission(&extension1_origin, &good_dir));
        assert!(permissions.has_access_permission(&extension1_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension1_origin, &bad_file));
        assert!(permissions.has_access_permission(&extension2_origin, &good_dir));
        assert!(permissions.has_access_permission(&extension2_origin, &good_file));
        assert!(permissions.has_access_permission(&extension2_origin, &bad_file));
        assert!(!permissions.has_access_permission(&app_origin, &good_dir));
        assert!(!permissions.has_access_permission(&app_origin, &good_file));
        assert!(!permissions.has_access_permission(&app_origin, &bad_file));

        // Finally, after granting permission to the app for the given directory
        // it can access that director all all files within it.
        permissions.grant_access_permission(&app_origin, &good_dir);
        assert!(!permissions.has_access_permission(&extension1_origin, &good_dir));
        assert!(permissions.has_access_permission(&extension1_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension1_origin, &bad_file));
        assert!(permissions.has_access_permission(&extension2_origin, &good_dir));
        assert!(permissions.has_access_permission(&extension2_origin, &good_file));
        assert!(permissions.has_access_permission(&extension2_origin, &bad_file));
        assert!(permissions.has_access_permission(&app_origin, &good_dir));
        assert!(permissions.has_access_permission(&app_origin, &good_file));
        assert!(permissions.has_access_permission(&app_origin, &bad_file));

        // After revoking rights for extensions, they should not be able to access
        // any file system element anymore.
        permissions.revoke_permissions(&extension1_origin);
        permissions.revoke_permissions(&extension2_origin);
        permissions.revoke_permissions(&app_origin);
        assert!(!permissions.has_access_permission(&extension1_origin, &good_dir));
        assert!(!permissions.has_access_permission(&extension1_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension1_origin, &bad_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_dir));
        assert!(!permissions.has_access_permission(&extension2_origin, &good_file));
        assert!(!permissions.has_access_permission(&extension2_origin, &bad_file));
        assert!(!permissions.has_access_permission(&app_origin, &good_dir));
        assert!(!permissions.has_access_permission(&app_origin, &good_file));
        assert!(!permissions.has_access_permission(&app_origin, &bad_file));
        // The parent of the directory is not granted by it.
        assert!(!permissions.has_access_permission(&app_origin, &bad_dir));
    }

    #[test]
    #[should_panic(expected = "must not be empty")]
    fn empty_path_is_refused() {
        let permissions = FileAccessPermissions::new();
        permissions.grant_access_permission(&origin("https://a.com/"), &path(""));
    }
}
