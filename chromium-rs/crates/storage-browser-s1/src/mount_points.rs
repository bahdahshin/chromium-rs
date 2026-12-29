// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/mount_points.{h,cc}`.

use sql_s1::file_system_mount_option::FileSystemMountOption;
use url_s2::gurl::GURL;

use crate::file_path::FilePath;
use crate::file_system_types::FileSystemType;
use crate::file_system_url::FileSystemURL;
use crate::storage_key::StorageKey;

/// `MountPoints::MountPointInfo`: a registered mount point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MountPointInfo {
    /// The name to be used to register the path. The registered file can be
    /// referred by a virtual path `/<filesystem_id>/<name>`. The name should not
    /// contain a separator `/`. The bytes are not checked as UTF-8.
    pub name: Vec<u8>,
    /// The path of the file.
    pub path: FilePath,
}

impl MountPointInfo {
    /// `MountPointInfo(name, path)`.
    pub fn new(name: &[u8], path: FilePath) -> Self {
        Self {
            name: name.to_vec(),
            path,
        }
    }
}

impl PartialOrd for MountPointInfo {
    /// `operator<`: compares the names only, for the STL containers.
    fn partial_cmp(&self, that: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(that))
    }
}

impl Ord for MountPointInfo {
    fn cmp(&self, that: &Self) -> std::cmp::Ordering {
        self.name.cmp(&that.name)
    }
}

/// `MountPoints`: a set of mount points for the File API. The C++ class has only
/// pure virtual methods, so it is a trait.
pub trait MountPoints {
    /// `RevokeFileSystem(mount_name)`: revokes the mount point. Returns false if
    /// `mount_name` is not registered.
    fn revoke_file_system(&mut self, mount_name: &[u8]) -> bool;

    /// `HandlesFileSystemMountType(type)`: whether this implementation handles
    /// file systems of this mount type.
    fn handles_file_system_mount_type(&self, file_system_type: FileSystemType) -> bool;

    /// `CrackURL(url, storage_key)`: cracks the URL made from `url` and
    /// `storage_key`. Use `FileSystemContext::CrackURL` where possible.
    fn crack_url(&self, url: &GURL, storage_key: &StorageKey) -> FileSystemURL;

    /// `CreateCrackedFileSystemURL(storage_key, type, virtual_path)`: a URL made
    /// from these parts, cracked as part of a registered mount point. Returns an
    /// empty, invalid URL if it does not belong to a mount point.
    fn create_cracked_file_system_url(
        &self,
        storage_key: &StorageKey,
        file_system_type: FileSystemType,
        virtual_path: &FilePath,
    ) -> FileSystemURL;

    /// `GetRegisteredPath(mount_name, path)`: the root path of a mount point.
    /// Returns false if `mount_name` is not valid.
    fn get_registered_path(&self, mount_name: &[u8], path: &mut FilePath) -> bool;

    /// `CrackVirtualPath(virtual_path, mount_name, type, cracked_id, path,
    /// mount_option)`: cracks the virtual path, which is the path part of a
    /// file system URL without the `/external` or `/isolated` prefix.
    ///
    /// The first component of `virtual_path` is the registered filesystem ID or
    /// mount name. Returns false if it is not one. `path` is empty if the type is
    /// isolated and there is no relative path.
    fn crack_virtual_path(
        &self,
        virtual_path: &FilePath,
        mount_name: &mut Vec<u8>,
        file_system_type: &mut FileSystemType,
        cracked_id: &mut Vec<u8>,
        path: &mut FilePath,
        mount_option: &mut FileSystemMountOption,
    ) -> bool;

    /// `CrackFileSystemURL(url)`: the same as `crack_url` and
    /// `create_cracked_file_system_url`, for a `FileSystemURL` that is already
    /// made. Used by `FileSystemContext` for the nested cracking.
    fn crack_file_system_url(&self, url: &FileSystemURL) -> FileSystemURL;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_point_info_orders_by_name() {
        let a = MountPointInfo::new(b"a", FilePath::from_utf8_unsafe("/x"));
        let b = MountPointInfo::new(b"b", FilePath::from_utf8_unsafe("/a"));
        assert!(a < b);
        assert_eq!(MountPointInfo::default().name, Vec::<u8>::new());
    }
}
