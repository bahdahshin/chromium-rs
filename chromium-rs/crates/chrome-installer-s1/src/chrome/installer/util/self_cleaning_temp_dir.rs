// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/util/self_cleaning_temp_dir.h` and `.cc`.
//!
//! The directory is made with `std::fs`, and the scheduling for the reboot goes
//! through [`WindowsApi`]. Paths are `&str`, as in the rest of the slice.
//! `base::FilePath::DirName` is [`dir_name`].

use std::path::Path;

use crate::chrome::installer::util::delete_after_reboot_helper::{
    schedule_directory_for_deletion, schedule_file_system_entity_for_deletion,
};
use crate::windows_api::WindowsApi;

/// `base::FilePath::DirName()`: the path without its last component. A
/// relative name with no directory part gives `"."`, and a root gives itself.
pub fn dir_name(path: &str) -> String {
    match Path::new(path).parent() {
        Some(parent) if parent.as_os_str().is_empty() => ".".to_string(),
        Some(parent) => parent.to_string_lossy().into_owned(),
        None => path.to_string(),
    }
}

/// `base::PathExists`.
fn path_exists(path: &str) -> bool {
    Path::new(path).exists()
}

/// `base::DeletePathRecursively`: a path that does not exist counts as
/// deleted.
fn delete_path_recursively(path: &str) -> bool {
    let path = Path::new(path);
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    let result = if metadata.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// `SelfCleaningTempDir::GetTopDirToCreate(temp_parent_dir, base_dir)`: the
/// topmost directory that creating `temp_parent_dir` would create. Empty when
/// it exists.
pub fn get_top_dir_to_create(temp_parent_dir: &str) -> String {
    if path_exists(temp_parent_dir) {
        // Empty base_dir means that no extra directories are created.
        return String::new();
    }

    let mut parent_dir = temp_parent_dir.to_string();
    let mut base_dir: String;
    loop {
        base_dir = parent_dir.clone();
        parent_dir = dir_name(&parent_dir);
        if parent_dir == base_dir || path_exists(&parent_dir) {
            break;
        }
    }
    base_dir
}

/// `installer::SelfCleaningTempDir`: a temporary directory that is deleted
/// when it is dropped. Deleting it also removes the empty directories above
/// it that were made for it. What cannot be removed now is scheduled for
/// deletion at the reboot. Not copyable.
pub struct SelfCleaningTempDir<'a, W: WindowsApi> {
    api: &'a W,
    /// `base_dir_`: the topmost directory that was created. Empty when none.
    base_dir: String,
    /// `temp_dir_`: the temporary directory. Empty when not initialized.
    temp_dir: String,
}

impl<'a, W: WindowsApi> SelfCleaningTempDir<'a, W> {
    /// `SelfCleaningTempDir()`.
    pub fn new(api: &'a W) -> Self {
        Self {
            api,
            base_dir: String::new(),
            temp_dir: String::new(),
        }
    }

    /// `Initialize(parent_dir, temp_name)`: creates `temp_name` under
    /// `parent_dir`, with the parents that do not exist. An already
    /// initialized directory is not replaced.
    pub fn initialize(&mut self, parent_dir: &str, temp_name: &str) -> bool {
        debug_assert!(Path::new(parent_dir).is_absolute());
        debug_assert!(!temp_name.is_empty());

        if !self.temp_dir.is_empty() {
            // "Attempting to re-initialize a SelfCleaningTempDir."
            return false;
        }

        let temp_dir = Path::new(parent_dir).join(temp_name);
        let base_dir = get_top_dir_to_create(parent_dir);

        if std::fs::create_dir_all(&temp_dir).is_ok() {
            self.base_dir = base_dir;
            self.temp_dir = temp_dir.to_string_lossy().into_owned();
            return true;
        }
        false
    }

    /// `path()`: the temporary directory, or empty when it is not initialized.
    pub fn path(&self) -> &str {
        &self.temp_dir
    }

    /// `Delete()`: deletes the temporary directory and its contents, then the
    /// empty directories above it, up to the topmost one that was created.
    pub fn delete(&mut self) -> bool {
        if self.temp_dir.is_empty() {
            // "Attempting to Delete an uninitialized SelfCleaningTempDir."
            return false;
        }

        let mut next_dir = dir_name(&self.temp_dir);
        let mut schedule_deletes = false;

        // First delete the leaf directory recursively. If that fails, schedule
        // it and its contents for deletion at the reboot.
        if !delete_path_recursively(&self.temp_dir) {
            schedule_deletes = true;
            if !schedule_directory_for_deletion(self.api, &self.temp_dir) {
                // Entirely unexpected failure.
                return false;
            }
        }

        // Then delete or schedule each empty directory up to and including
        // base_dir. A directory that is not removed is scheduled, and so are
        // the ones above it.
        if !self.base_dir.is_empty() {
            loop {
                if !schedule_deletes && std::fs::remove_dir(&next_dir).is_err() {
                    schedule_deletes = true;
                }
                if schedule_deletes {
                    // The result is ignored, as in the C++ code.
                    let _ = schedule_file_system_entity_for_deletion(self.api, &next_dir);
                }
                if next_dir == self.base_dir {
                    // The topmost directory that was created.
                    break;
                }
                next_dir = dir_name(&next_dir);
            }
        }

        self.base_dir.clear();
        self.temp_dir.clear();
        true
    }
}

impl<W: WindowsApi> Drop for SelfCleaningTempDir<'_, W> {
    /// `~SelfCleaningTempDir()`: deletes the directory, if it is initialized.
    fn drop(&mut self) {
        if !self.temp_dir.is_empty() {
            let _ = self.delete();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::test_support::{FakeWindows, TempDir};

    fn exists(path: &Path) -> bool {
        path.is_dir()
    }

    #[test]
    fn top_level() {
        // The root exists, so no directory is created.
        assert_eq!(get_top_dir_to_create("/"), "");
    }

    #[test]
    fn top_level_plus_one() {
        // The parent is one level below the root, and does not exist.
        let parent_dir = format!("/chrome-installer-s1-missing-{}", std::process::id());
        assert!(!exists(Path::new(&parent_dir)));
        assert_eq!(get_top_dir_to_create(&parent_dir), parent_dir);
    }

    #[test]
    fn remove_unused_on_delete() {
        let api = FakeWindows::new();
        let work_dir = TempDir::new();

        // Make up some path under the temp dir.
        let parent_temp_dir = Path::new(work_dir.path()).join("One").join("Two");
        let parent_str = parent_temp_dir.to_string_lossy().into_owned();
        let three = parent_temp_dir.join("Three");
        let three_str = three.to_string_lossy().into_owned();
        let mut temp_dir = SelfCleaningTempDir::new(&api);
        assert!(temp_dir.initialize(&parent_str, "Three"));
        assert_eq!(three_str, temp_dir.path());
        assert!(exists(&three));
        assert!(temp_dir.delete());
        assert!(!exists(&three));
        assert!(!exists(&parent_temp_dir));
        assert!(!exists(parent_temp_dir.parent().unwrap_or(Path::new("/"))));
        assert!(exists(
            parent_temp_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(Path::new("/"))
        ));
        assert!(work_dir.delete());
        assert!(!exists(Path::new(work_dir.path())));
    }

    #[test]
    fn two_clients() {
        let api = FakeWindows::new();
        let work_dir = TempDir::new();

        // Make up some path under the temp dir.
        let parent_temp_dir = Path::new(work_dir.path()).join("One").join("Two");
        let parent_str = parent_temp_dir.to_string_lossy().into_owned();
        let three = parent_temp_dir.join("Three");
        let three_str = three.to_string_lossy().into_owned();
        let mut temp_dir1 = SelfCleaningTempDir::new(&api);
        let mut temp_dir2 = SelfCleaningTempDir::new(&api);
        // First client is created.
        assert!(temp_dir1.initialize(&parent_str, "Three"));
        // Second client is created in the same space.
        assert!(temp_dir2.initialize(&parent_str, "Three"));
        // Both clients are where they are expected.
        assert_eq!(three_str, temp_dir1.path());
        assert_eq!(three_str, temp_dir2.path());
        assert!(exists(&three));
        // Second client goes away.
        assert!(temp_dir2.delete());
        // The first is now useless.
        assert!(!exists(&three));
        // But the intermediate dirs are still present.
        assert!(exists(&parent_temp_dir));
        // Now the first goes away.
        assert!(temp_dir1.delete());
        // And cleans up after itself.
        assert!(!exists(&three));
        assert!(!exists(&parent_temp_dir));
        assert!(!exists(parent_temp_dir.parent().unwrap_or(Path::new("/"))));
        assert!(exists(
            parent_temp_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(Path::new("/"))
        ));
        assert!(work_dir.delete());
        assert!(!exists(Path::new(work_dir.path())));
    }

    #[test]
    fn remove_unused_on_destroy() {
        let api = FakeWindows::new();
        let work_dir = TempDir::new();

        let parent_temp_dir = Path::new(work_dir.path()).join("One").join("Two");
        let parent_str = parent_temp_dir.to_string_lossy().into_owned();
        let three = parent_temp_dir.join("Three");
        {
            let mut temp_dir = SelfCleaningTempDir::new(&api);
            assert!(temp_dir.initialize(&parent_str, "Three"));
            assert_eq!(three.to_string_lossy(), temp_dir.path());
            assert!(exists(&three));
        }
        assert!(!exists(&three));
        assert!(!exists(&parent_temp_dir));
        assert!(!exists(parent_temp_dir.parent().unwrap_or(Path::new("/"))));
        assert!(exists(
            parent_temp_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(Path::new("/"))
        ));
        assert!(work_dir.delete());
        assert!(!exists(Path::new(work_dir.path())));
    }

    #[test]
    fn leave_used_on_destroy() {
        let api = FakeWindows::new();
        let work_dir = TempDir::new();

        let parent_temp_dir = Path::new(work_dir.path()).join("One").join("Two");
        let parent_str = parent_temp_dir.to_string_lossy().into_owned();
        let three = parent_temp_dir.join("Three");
        {
            let mut temp_dir = SelfCleaningTempDir::new(&api);
            assert!(temp_dir.initialize(&parent_str, "Three"));
            assert_eq!(three.to_string_lossy(), temp_dir.path());
            assert!(exists(&three));
            // Drop a file in the parent, so that the parent is not empty.
            assert!(std::fs::write(parent_temp_dir.join("hi.txt"), b"hi, hon").is_ok());
        }
        assert!(!exists(&three));
        assert!(exists(&parent_temp_dir));
        // The parent could not be removed, so it is scheduled for the reboot.
        assert!(!api.pending_moves().is_empty());
        assert!(work_dir.delete());
        assert!(!exists(Path::new(work_dir.path())));
    }
}
