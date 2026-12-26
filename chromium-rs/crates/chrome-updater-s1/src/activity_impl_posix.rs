// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity_impl_posix.cc`.
//!
//! `base::PathIsWritable` calls `access(W_OK)`. Only the standard library is
//! used here, so the check opens the file for writing without truncating it,
//! and treats a failed open as not writable. The C++ `ClearActiveBit` opens the
//! parent directory and uses `fstatat` and `unlinkat` on it. This port uses
//! `symlink_metadata` and `remove_file` on the full path instead, which has the
//! same result unless the directory changes between the two calls.

use std::fs::{self, OpenOptions};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::activity_impl_util_posix::ActivityUtilPosix;
use crate::updater_scope::UpdaterScope;

/// `ClearActiveBit(home_dir, id)`: removes the active file of `id` in
/// `home_dir`, if it is owned by the owner of `home_dir`. Errors are ignored,
/// as in C++.
pub fn clear_active_bit_in_home_dir(util: &dyn ActivityUtilPosix, home_dir: &Path, id: &str) {
    let Ok(home_metadata) = fs::metadata(home_dir) else {
        return;
    };
    let Some(active_file_path) = util.get_active_file(home_dir, id) else {
        return;
    };
    // `fstatat` with `AT_SYMLINK_NOFOLLOW`: a symbolic link is not followed.
    let Ok(active_file_metadata) = fs::symlink_metadata(&active_file_path) else {
        return;
    };
    if active_file_metadata.uid() != home_metadata.uid() {
        return;
    }
    // `unlinkat` with no flags removes a file, not a directory.
    let _ = fs::remove_file(&active_file_path);
}

/// `GetActiveBit(scope, id)`: whether an app `id` is active in any home
/// directory of `scope`. The active file must exist and be writable.
pub fn get_active_bit(util: &dyn ActivityUtilPosix, scope: UpdaterScope, id: &str) -> bool {
    util.get_home_dir_paths(scope).iter().any(|path| {
        util.get_active_file(path, id).is_some_and(|active_file| {
            active_file.exists() && OpenOptions::new().write(true).open(&active_file).is_ok()
        })
    })
}

/// `ClearActiveBit(scope, id)`: clears the active bit of `id` in every home
/// directory of `scope`.
pub fn clear_active_bit(util: &dyn ActivityUtilPosix, scope: UpdaterScope, id: &str) {
    for home_dir in util.get_home_dir_paths(scope) {
        clear_active_bit_in_home_dir(util, &home_dir, id);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    /// A util whose home directory is `home`, with active files in
    /// `home/.local/Actives`. An id with a path separator is rejected.
    struct TestUtil {
        home: PathBuf,
    }

    impl ActivityUtilPosix for TestUtil {
        fn get_home_dir_paths(&self, _scope: UpdaterScope) -> Vec<PathBuf> {
            vec![self.home.clone()]
        }

        fn get_active_file(&self, home_dir: &Path, id: &str) -> Option<PathBuf> {
            if id.is_empty() || id == "." || id == ".." || id.contains('/') {
                return None;
            }
            Some(home_dir.join(".local").join("Actives").join(id))
        }
    }

    /// Creates a fresh home directory for a test, and returns its path.
    fn make_home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!(
            "chrome-updater-s1-activity-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&home);
        let actives = home.join(".local").join("Actives");
        assert!(fs::create_dir_all(&actives).is_ok());
        home
    }

    #[test]
    fn active_bit_is_set_and_cleared() {
        let home = make_home("set_and_clear");
        let util = TestUtil { home: home.clone() };
        let id = "COM.GOOGLE.CHROME";
        assert!(!get_active_bit(&util, UpdaterScope::User, id));

        let active_file = home.join(".local").join("Actives").join(id);
        assert!(fs::write(&active_file, b"").is_ok());
        assert!(get_active_bit(&util, UpdaterScope::User, id));

        clear_active_bit(&util, UpdaterScope::User, id);
        assert!(!active_file.exists());
        assert!(!get_active_bit(&util, UpdaterScope::User, id));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn invalid_ids_are_not_active() {
        let home = make_home("invalid_ids");
        let util = TestUtil { home: home.clone() };
        assert!(!get_active_bit(&util, UpdaterScope::User, ".."));
        assert!(!get_active_bit(&util, UpdaterScope::User, "a/b"));
        clear_active_bit(&util, UpdaterScope::User, "a/../b");
        let _ = fs::remove_dir_all(&home);
    }
}
