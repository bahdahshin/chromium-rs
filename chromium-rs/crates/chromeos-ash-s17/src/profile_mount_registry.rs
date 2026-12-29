// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/file_manager/profile_mount_registry.h` and
//! `.cc`.
//!
//! `base::flat_map` is a sorted vector; here it is a `Vec` of pairs, which keeps
//! the same lookups and replacements. The lock is a `std::sync::Mutex`.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use storage_browser_s1::file_path::FilePath;

/// `ProfileMountRegistry`. Keeps, for each profile, the mount paths that its
/// file manager may use.
pub struct ProfileMountRegistry {
    /// `allowed_mounts_by_profile_ GUARDED_BY(lock_)`.
    allowed_mounts_by_profile: Mutex<Vec<(FilePath, Vec<FilePath>)>>,
}

static INSTANCE: OnceLock<ProfileMountRegistry> = OnceLock::new();

/// `IsManagedMountPath` of the anonymous namespace: true for a path strictly
/// below `/media/fuse` or `/media/archive`, without `..` components.
fn is_managed_mount_path(path: &FilePath) -> bool {
    if path.is_empty() || path.references_parent() {
        return false;
    }
    let fuse_root = FilePath::from_utf8_unsafe("/media/fuse");
    let archive_root = FilePath::from_utf8_unsafe("/media/archive");
    fuse_root.is_parent(path) || archive_root.is_parent(path)
}

impl ProfileMountRegistry {
    fn new() -> Self {
        Self {
            allowed_mounts_by_profile: Mutex::new(Vec::new()),
        }
    }

    /// `GetInstance`. The registry is created on first use and never destroyed,
    /// as with `base::NoDestructor`.
    pub fn get_instance() -> &'static ProfileMountRegistry {
        INSTANCE.get_or_init(ProfileMountRegistry::new)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(FilePath, Vec<FilePath>)>> {
        self.allowed_mounts_by_profile
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `SetAllowedMountPaths`: replaces the mount paths of `profile_path`, and
    /// keeps only the strict descendants of `/media/fuse` or `/media/archive`.
    /// An empty list removes the profile's entry.
    pub fn set_allowed_mount_paths(&self, profile_path: &FilePath, mount_paths: &[FilePath]) {
        let normalized_profile = profile_path.strip_trailing_separators();
        if normalized_profile.is_empty() || normalized_profile.references_parent() {
            return;
        }
        let mut filtered = Vec::with_capacity(mount_paths.len());
        for mount_path in mount_paths {
            let normalized = mount_path.strip_trailing_separators();
            if is_managed_mount_path(&normalized) {
                filtered.push(normalized);
            }
        }
        let mut map = self.lock();
        let position = map.iter().position(|(key, _)| *key == normalized_profile);
        if filtered.is_empty() {
            if let Some(index) = position {
                map.remove(index);
            }
        } else if let Some(index) = position {
            map[index].1 = filtered;
        } else {
            map.push((normalized_profile, filtered));
        }
    }

    /// `ClearAllowedMountPaths`: removes all mount paths of `profile_path`.
    pub fn clear_allowed_mount_paths(&self, profile_path: &FilePath) {
        let normalized_profile = profile_path.strip_trailing_separators();
        if normalized_profile.is_empty() {
            return;
        }
        let mut map = self.lock();
        map.retain(|(key, _)| *key != normalized_profile);
    }

    /// `IsMountPathAllowed`: true if `path` is, or is inside, a mount path that
    /// is registered for `profile_path`.
    pub fn is_mount_path_allowed(&self, profile_path: &FilePath, path: &FilePath) -> bool {
        if profile_path.is_empty() || path.is_empty() || path.references_parent() {
            return false;
        }
        let normalized_profile = profile_path.strip_trailing_separators();
        let normalized_path = path.strip_trailing_separators();
        let map = self.lock();
        let Some((_, mounts)) = map.iter().find(|(key, _)| *key == normalized_profile) else {
            return false;
        };
        mounts.iter().any(|mount_path| {
            *mount_path == normalized_path || mount_path.is_parent(&normalized_path)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(text: &str) -> FilePath {
        FilePath::from_utf8_unsafe(text)
    }

    #[test]
    fn set_keeps_only_managed_mount_paths() {
        let registry = ProfileMountRegistry::get_instance();
        let profile = fp("/home/user/profile-keep-managed");
        registry.set_allowed_mount_paths(
            &profile,
            &[
                fp("/media/fuse/drivefs-a"),
                fp("/media/archive/zip-b/"),
                fp("/media/fuse"),
                fp("/home/user/other"),
                fp("/media/fuse/../etc"),
            ],
        );
        assert!(registry.is_mount_path_allowed(&profile, &fp("/media/fuse/drivefs-a")));
        assert!(registry.is_mount_path_allowed(&profile, &fp("/media/fuse/drivefs-a/x/y")));
        assert!(registry.is_mount_path_allowed(&profile, &fp("/media/archive/zip-b")));
        assert!(!registry.is_mount_path_allowed(&profile, &fp("/media/fuse")));
        assert!(!registry.is_mount_path_allowed(&profile, &fp("/home/user/other")));
        registry.clear_allowed_mount_paths(&profile);
        assert!(!registry.is_mount_path_allowed(&profile, &fp("/media/fuse/drivefs-a")));
    }

    #[test]
    fn empty_list_removes_profile_entry() {
        let registry = ProfileMountRegistry::get_instance();
        let profile = fp("/home/user/profile-empty-list");
        registry.set_allowed_mount_paths(&profile, &[fp("/media/fuse/a")]);
        assert!(registry.is_mount_path_allowed(&profile, &fp("/media/fuse/a")));
        registry.set_allowed_mount_paths(&profile, &[fp("/media/fuse")]);
        assert!(!registry.is_mount_path_allowed(&profile, &fp("/media/fuse/a")));
    }

    #[test]
    fn invalid_profile_and_path_are_rejected() {
        let registry = ProfileMountRegistry::get_instance();
        let profile = fp("/home/user/profile-invalid");
        registry.set_allowed_mount_paths(&profile, &[fp("/media/fuse/c")]);
        assert!(!registry.is_mount_path_allowed(&FilePath::new(), &fp("/media/fuse/c")));
        assert!(!registry.is_mount_path_allowed(&profile, &FilePath::new()));
        assert!(!registry.is_mount_path_allowed(&profile, &fp("/media/fuse/../c")));
        registry.set_allowed_mount_paths(&fp("/home/../x"), &[fp("/media/fuse/c")]);
        assert!(!registry.is_mount_path_allowed(&fp("/home/../x"), &fp("/media/fuse/c")));
    }

    #[test]
    fn clear_of_empty_profile_is_a_no_op() {
        let registry = ProfileMountRegistry::get_instance();
        let profile = fp("/home/user/profile-clear");
        registry.set_allowed_mount_paths(&profile, &[fp("/media/archive/d")]);
        registry.clear_allowed_mount_paths(&FilePath::new());
        assert!(registry.is_mount_path_allowed(&profile, &fp("/media/archive/d")));
    }
}
