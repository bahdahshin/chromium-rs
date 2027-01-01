// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/external_mount_points.h` and `.cc`.
//!
//! `ExternalMountPoints` manages the external file system namespaces that are
//! identified by a mount name. The C++ class is reference counted and thread
//! safe, with a lock around its maps. Here it is an `Arc` of a struct with a
//! `Mutex`. The C++ `MountPoints` overrides are inherent methods, with the
//! same names. `CrackURL` takes the constructor of `FileSystemURL` from a
//! `GURL` as the trait [`FileSystemUrlFromGurl`], because `storage-browser-s1`
//! keeps that constructor private.

use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use chromium_base::value::{Dict, Value};
use sql_s1::file_system_mount_option::FileSystemMountOption;
use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_types::FileSystemType;
use storage_browser_s1::file_system_url::FileSystemURL;
use storage_browser_s1::file_system_util::get_file_system_type_string;
use storage_browser_s1::mount_points::MountPointInfo;
use storage_browser_s1::storage_key::StorageKey;
use url_s2::gurl::GURL;

/// `FileSystemURL(const GURL& url, const blink::StorageKey& storage_key)`: the
/// constructor that parses a file system URL. It is private in
/// `storage-browser-s1`, so the caller supplies it. An implementation must
/// return an invalid URL when `url` is not a file system URL of the origin of
/// `storage_key`.
pub trait FileSystemUrlFromGurl {
    /// Parses `url` as a file system URL of `storage_key`.
    fn file_system_url_from_gurl(&self, url: &GURL, storage_key: StorageKey) -> FileSystemURL;
}

/// The path separator on the platforms that this port covers.
const SEPARATOR: u8 = b'/';

/// `IsSeparator`, for POSIX paths.
fn is_separator(byte: u8) -> bool {
    byte == SEPARATOR
}

/// Normalizes file path so it has normalized separators and ends with exactly
/// one separator. Paths have to be normalized this way for use in
/// `GetVirtualPath` method. Separators cannot be completely stripped, or
/// `GetVirtualPath` could not working in some edge cases.
/// For example, /a/b/c(1)/d would be erroneously resolved as c/d if the
/// following mount points were registered: "/a/b/c", "/a/b/c(1)". (Note:
/// "/a/b/c" < "/a/b/c(1)" < "/a/b/c/").
fn normalize_file_path(path: &FilePath) -> FilePath {
    if path.is_empty() {
        return path.clone();
    }
    let mut path_str = path.strip_trailing_separators().value().to_vec();
    if !path_str.last().is_some_and(|&byte| is_separator(byte)) {
        path_str.push(SEPARATOR);
    }
    FilePath::from_bytes(path_str).normalize_path_separators()
}

/// `IsOverlappingMountPathForbidden`: media galleries may overlap other mount
/// points.
fn is_overlapping_mount_path_forbidden(file_system_type: FileSystemType) -> bool {
    file_system_type != FileSystemType::LocalMedia
        && file_system_type != FileSystemType::DeviceMedia
}

/// The last registered path that is not larger than `path`. The C++ gets it with
/// a reverse iterator from `upper_bound(path)`.
fn largest_at_most<'a>(
    map: &'a BTreeMap<FilePath, Vec<u8>>,
    path: &FilePath,
) -> Option<(&'a FilePath, &'a Vec<u8>)> {
    map.range((Bound::Unbounded, Bound::Included(path.clone())))
        .next_back()
}

/// The first registered path that is larger than `path`: `upper_bound(path)`.
fn smallest_above<'a>(
    map: &'a BTreeMap<FilePath, Vec<u8>>,
    path: &FilePath,
) -> Option<(&'a FilePath, &'a Vec<u8>)> {
    map.range((Bound::Excluded(path.clone()), Bound::Unbounded))
        .next()
}

/// `ExternalMountPoints::Instance`: one registered file system.
#[derive(Clone, Debug)]
struct Instance {
    file_system_type: FileSystemType,
    path: FilePath,
    mount_option: FileSystemMountOption,
}

impl Instance {
    fn new(
        file_system_type: FileSystemType,
        path: &FilePath,
        mount_option: FileSystemMountOption,
    ) -> Self {
        Self {
            file_system_type,
            path: path.strip_trailing_separators(),
            mount_option,
        }
    }
}

/// The maps that the lock of `ExternalMountPoints` protects.
#[derive(Debug, Default)]
struct State {
    /// `instance_map_`: mount name to instance. A `std::map` orders by the
    /// bytes of the name, as a `BTreeMap` of `Vec<u8>` does.
    instance_map: BTreeMap<Vec<u8>, Instance>,
    /// `path_to_name_map_`: reverse map from the registered path to its mount
    /// name.
    path_to_name_map: BTreeMap<FilePath, Vec<u8>>,
}

/// Manages external filesystem namespaces that are identified by 'mount name'
/// and are persisted until RevokeFileSystem is called.
///
/// Files in an external filesystem are identified by a filesystem URL like:
///
/// ```text
/// filesystem:<origin>/external/<mount_name>/relative/path
/// ```
#[derive(Debug)]
pub struct ExternalMountPoints {
    /// Whether the build is ChromeOS. The C++ has one code path for each
    /// build, chosen by `BUILDFLAG(IS_CHROMEOS)`. Both are ported, and the
    /// caller picks the one for its build.
    is_chromeos: bool,
    /// `lock_`.
    state: Mutex<State>,
}

/// The process-wide instance of `GetSystemInstance`. It is the non-ChromeOS
/// build's instance.
static SYSTEM_INSTANCE: OnceLock<Arc<ExternalMountPoints>> = OnceLock::new();

impl ExternalMountPoints {
    fn new(is_chromeos: bool) -> Self {
        Self {
            is_chromeos,
            state: Mutex::new(State::default()),
        }
    }

    /// `ExternalMountPoints::GetSystemInstance()`. The instance is made on the
    /// first call, and lives until the process ends.
    pub fn get_system_instance() -> &'static ExternalMountPoints {
        SYSTEM_INSTANCE
            .get_or_init(Self::create_ref_counted)
            .as_ref()
    }

    /// `ExternalMountPoints::CreateRefCounted()`, for the build that is not
    /// ChromeOS.
    pub fn create_ref_counted() -> Arc<ExternalMountPoints> {
        Self::create_ref_counted_for_platform(false)
    }

    /// `ExternalMountPoints::CreateRefCounted()` for a build that is ChromeOS
    /// (`is_chromeos` is true) or not.
    pub fn create_ref_counted_for_platform(is_chromeos: bool) -> Arc<ExternalMountPoints> {
        Arc::new(Self::new(is_chromeos))
    }

    /// `ExternalMountPoints::GetDebugJSONForKey`. The callback gets the key and
    /// the value, as the C++ callback does.
    ///
    /// Entries whose mount name or path is not valid UTF-8 are left out. A
    /// `base::Value` string and a dictionary key are text here, and the C++
    /// keeps them as bytes.
    pub fn get_debug_json_for_key(key: &str, callback: impl FnOnce((&str, Value))) {
        let system_instance = Self::get_system_instance();
        let mut dict = Dict::new();
        {
            let state = system_instance.lock();
            for (name, instance) in &state.instance_map {
                let (Ok(name), Ok(path)) = (
                    std::str::from_utf8(name),
                    std::str::from_utf8(instance.path.as_utf8_unsafe()),
                ) else {
                    continue;
                };
                let type_string = get_file_system_type_string(instance.file_system_type);
                dict.insert(
                    name.to_string(),
                    Value::String(format!("{type_string} {path}")),
                );
            }
        }
        callback((key, Value::Dict(dict)));
    }

    /// Takes the lock. A poisoned lock is used as it is, as the C++ lock has no
    /// poisoning.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `RegisterFileSystem`: registers a new named external filesystem.
    ///
    /// The `path` is registered as the root path of the mount point which is
    /// identified by a URL "filesystem:.../external/mount_name".
    ///
    /// Returns false if the given name is already registered, or if the path
    /// overlaps an existing mount point (media galleries excepted). If not
    /// empty, `path` must be absolute. An empty path is allowed, but
    /// `get_virtual_path` does not work for those mount points.
    pub fn register_file_system(
        &self,
        mount_name: &[u8],
        file_system_type: FileSystemType,
        mount_option: FileSystemMountOption,
        path_in: &FilePath,
    ) -> bool {
        let mut state = self.lock();

        let path = normalize_file_path(path_in);
        if !self.validate_new_mount_point(&state, mount_name, file_system_type, &path) {
            return false;
        }

        state.instance_map.insert(
            mount_name.to_vec(),
            Instance::new(file_system_type, &path, mount_option),
        );
        if !path.is_empty() && is_overlapping_mount_path_forbidden(file_system_type) {
            // `std::map::insert` keeps the entry that is already there.
            state
                .path_to_name_map
                .entry(path)
                .or_insert_with(|| mount_name.to_vec());
        }
        true
    }

    /// `HandlesFileSystemMountType`.
    pub fn handles_file_system_mount_type(&self, file_system_type: FileSystemType) -> bool {
        file_system_type == FileSystemType::External
            || file_system_type == FileSystemType::LocalForPlatformApp
    }

    /// `RevokeFileSystem`: revokes the mount point. Returns false if
    /// `mount_name` is not registered.
    pub fn revoke_file_system(&self, mount_name: &[u8]) -> bool {
        let mut state = self.lock();
        let Some(instance) = state.instance_map.remove(mount_name) else {
            return false;
        };
        if is_overlapping_mount_path_forbidden(instance.file_system_type) {
            // The C++ erases the normalized path whether or not it is mapped to
            // this name.
            state
                .path_to_name_map
                .remove(&normalize_file_path(&instance.path));
        }
        true
    }

    /// `GetRegisteredPath`: the root path of a mount point. Returns false if
    /// `filesystem_id` is not registered.
    pub fn get_registered_path(&self, filesystem_id: &[u8], path: &mut FilePath) -> bool {
        let state = self.lock();
        let Some(instance) = state.instance_map.get(filesystem_id) else {
            return false;
        };
        *path = instance.path.clone();
        true
    }

    /// `CrackVirtualPath`: cracks the virtual path, which starts with the mount
    /// name. Returns false if the first component is not a mount name.
    ///
    /// The outputs are set only when the result is true, as in the C++, where
    /// `mount_name` and the other outputs are written after the lookup succeeds.
    /// `cracked_id` is never written, as in the C++.
    pub fn crack_virtual_path(
        &self,
        virtual_path: &FilePath,
        mount_name: &mut Vec<u8>,
        file_system_type: &mut FileSystemType,
        _cracked_id: &mut Vec<u8>,
        path: &mut FilePath,
        mount_option: &mut FileSystemMountOption,
    ) -> bool {
        // The path should not contain any '..' references.
        if virtual_path.references_parent() {
            return false;
        }

        // The virtual_path should comprise of <mount_name> and <relative_path>
        // parts.
        let components = virtual_path.get_components();
        let Some((first, rest)) = components.split_first() else {
            return false;
        };
        let maybe_mount_name = first.clone();

        let cracked_path = {
            let state = self.lock();
            let Some(instance) = state.instance_map.get(&maybe_mount_name) else {
                return false;
            };
            *mount_name = maybe_mount_name;
            *file_system_type = instance.file_system_type;
            *mount_option = instance.mount_option;
            instance.path.clone()
        };

        let mut cracked_path = cracked_path;
        for component in rest {
            cracked_path = cracked_path.append(component);
        }
        *path = cracked_path;
        // As in the C++, `cracked_id` is not written here.
        true
    }

    /// `CrackURL(url, storage_key)`: parses `url` as a file system URL of
    /// `storage_key` with `from_gurl`, then cracks it. Returns an empty, invalid
    /// URL if the parse fails or the URL does not belong to a mount point.
    pub fn crack_url(
        &self,
        from_gurl: &dyn FileSystemUrlFromGurl,
        url: &GURL,
        storage_key: &StorageKey,
    ) -> FileSystemURL {
        let filesystem_url = from_gurl.file_system_url_from_gurl(url, storage_key.clone());
        if !filesystem_url.is_valid() {
            return FileSystemURL::default();
        }
        self.crack_file_system_url(&filesystem_url)
    }

    /// `CreateCrackedFileSystemURL`: a URL made from these parts, cracked as
    /// part of a registered mount point. Returns an empty, invalid URL if it
    /// does not belong to a mount point.
    pub fn create_cracked_file_system_url(
        &self,
        storage_key: &StorageKey,
        file_system_type: FileSystemType,
        virtual_path: &FilePath,
    ) -> FileSystemURL {
        self.crack_file_system_url(&FileSystemURL::create_for_test_with_key(
            storage_key.clone(),
            file_system_type,
            virtual_path,
        ))
    }

    /// `AddMountPointInfosTo`: appends the registered mount points, as
    /// (name, path) pairs, in the order of the names.
    pub fn add_mount_point_infos_to(&self, mount_points: &mut Vec<MountPointInfo>) {
        let state = self.lock();
        for (name, instance) in &state.instance_map {
            mount_points.push(MountPointInfo::new(name, instance.path.clone()));
        }
    }

    /// `GetVirtualPath`: converts a path on a registered file system to the
    /// virtual path relative to the file system root. E.g. if 'Downloads' is
    /// mapped to '/usr/local/home/Downloads', and `path_in` is
    /// '/usr/local/home/Downloads/foo', `virtual_path` becomes 'Downloads/foo'.
    ///
    /// Returns false if the path is not part of any registered file system.
    /// Media gallery file systems do not count for this calculation.
    pub fn get_virtual_path(&self, path_in: &FilePath, virtual_path: &mut FilePath) -> bool {
        let state = self.lock();

        let path = normalize_file_path(path_in);
        // The largest registered path that is not larger than `path`. The
        // C++ gets it with a reverse iterator from `upper_bound(path)`.
        let Some((registered_path, mount_name)) = largest_at_most(&state.path_to_name_map, &path)
        else {
            return false;
        };

        *virtual_path = Self::create_virtual_root_path(mount_name);
        if registered_path == &path {
            return true;
        }
        // `AppendRelativePath`: the components of `path` below the registered
        // path are appended to the virtual root.
        if !registered_path.is_parent(&path) {
            return false;
        }
        let parent_len = registered_path.get_components().len();
        for component in path.get_components().iter().skip(parent_len) {
            *virtual_path = virtual_path.append(component);
        }
        true
    }

    /// `CreateVirtualRootPath`: the virtual root path that looks like
    /// `/<mount_name>`.
    pub fn create_virtual_root_path(mount_name: &[u8]) -> FilePath {
        FilePath::new().append(mount_name)
    }

    /// `CreateExternalFileSystemURL`.
    pub fn create_external_file_system_url(
        &self,
        storage_key: &StorageKey,
        mount_name: &[u8],
        path: &FilePath,
    ) -> FileSystemURL {
        // Avoid using FilePath::Append as path may be an absolute path.
        let mut joined = Self::create_virtual_root_path(mount_name).value().to_vec();
        joined.push(SEPARATOR);
        joined.extend_from_slice(path.value());
        self.create_cracked_file_system_url(
            storage_key,
            FileSystemType::External,
            &FilePath::from_bytes(joined),
        )
    }

    /// `RevokeAllFileSystems`: revokes all registered file systems. Used only
    /// by testing (for clean-ups).
    pub fn revoke_all_file_systems(&self) {
        let instance_map_copy = {
            let mut state = self.lock();
            // The map is moved out under the lock, and freed outside it.
            let copy = std::mem::take(&mut state.instance_map);
            state.path_to_name_map.clear();
            copy
        };
        drop(instance_map_copy);
    }

    /// `CrackFileSystemURL`: cracks a URL that is already made.
    fn crack_file_system_url(&self, url: &FileSystemURL) -> FileSystemURL {
        if !self.handles_file_system_mount_type(url.type_()) {
            return FileSystemURL::default();
        }

        let mut virtual_path = url.path().clone();
        if url.type_() == FileSystemType::LocalForPlatformApp {
            if self.is_chromeos {
                // On ChromeOS, find a mount point and virtual path for the
                // external fs.
                let mut found = FilePath::new();
                if !self.get_virtual_path(url.path(), &mut found) {
                    return FileSystemURL::default();
                }
                virtual_path = found;
            } else {
                // On other OS, it is simply a native local path.
                return FileSystemURL::create_for_test_cracked(
                    url.storage_key().clone(),
                    url.mount_type(),
                    url.virtual_path(),
                    url.mount_filesystem_id(),
                    FileSystemType::Local,
                    url.path(),
                    url.filesystem_id(),
                    *url.mount_option(),
                );
            }
        }

        let mut mount_name = Vec::new();
        let mut cracked_type = FileSystemType::Unknown;
        let mut cracked_id = Vec::new();
        let mut cracked_path = FilePath::new();
        let mut cracked_mount_option = FileSystemMountOption::default();

        if !self.crack_virtual_path(
            &virtual_path,
            &mut mount_name,
            &mut cracked_type,
            &mut cracked_id,
            &mut cracked_path,
            &mut cracked_mount_option,
        ) {
            return FileSystemURL::default();
        }

        let filesystem_id = if url.filesystem_id().is_empty() {
            mount_name.as_slice()
        } else {
            url.filesystem_id()
        };
        let cracked_id_or_name = if cracked_id.is_empty() {
            mount_name.as_slice()
        } else {
            cracked_id.as_slice()
        };
        FileSystemURL::create_for_test_cracked(
            url.storage_key().clone(),
            url.mount_type(),
            url.virtual_path(),
            filesystem_id,
            cracked_type,
            &cracked_path,
            cracked_id_or_name,
            cracked_mount_option,
        )
    }

    /// `ValidateNewMountPoint`: sanity checks on a new mount point. Checks
    /// that the name is not empty and is not registered, that the path is
    /// absolute and has no parent reference, and that the path does not
    /// overlap a registered path unless the type is a media gallery.
    ///
    /// The caller holds the lock, which is passed in as `state`.
    fn validate_new_mount_point(
        &self,
        state: &State,
        mount_name: &[u8],
        file_system_type: FileSystemType,
        path: &FilePath,
    ) -> bool {
        // Mount name must not be empty.
        if mount_name.is_empty() {
            return false;
        }

        // Verify there is no registered mount point with the same name.
        if state.instance_map.contains_key(mount_name) {
            return false;
        }

        // Allow empty paths.
        if path.is_empty() {
            return true;
        }

        // Verify path is legal.
        if path.references_parent() || !path.is_absolute() {
            return false;
        }

        if is_overlapping_mount_path_forbidden(file_system_type) {
            // The registered path that is not larger than the new one, which
            // the C++ finds with a reverse iterator from `upper_bound(path)`.
            if let Some((potential_parent, _)) = largest_at_most(&state.path_to_name_map, path) {
                if potential_parent == path || potential_parent.is_parent(path) {
                    return false;
                }
            }

            // The smallest registered path that is larger than the new one.
            if let Some((potential_child, _)) = smallest_above(&state.path_to_name_map, path) {
                if potential_child == path || path.is_parent(potential_child) {
                    return false;
                }
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sql_s1::file_system_mount_option::FlushPolicy;
    use storage_browser_s1::storage_key::{create_from_string_for_testing, origin_of};

    fn fp(text: &str) -> FilePath {
        FilePath::from_utf8_unsafe(text)
    }

    fn register(
        mount_points: &ExternalMountPoints,
        name: &str,
        file_system_type: FileSystemType,
        path: &str,
    ) -> bool {
        mount_points.register_file_system(
            name.as_bytes(),
            file_system_type,
            FileSystemMountOption::default(),
            &fp(path),
        )
    }

    #[test]
    fn add_mount_point() {
        let mount_points = ExternalMountPoints::create_ref_counted();

        // The cases of the C++ test for POSIX paths. The Windows separators
        // are compiled only for Windows.
        let cases: [(&str, &str, bool, Option<&str>); 27] = [
            ("test", "/foo/test", true, Some("/foo/test")),
            ("bbb", "/bbb", true, Some("/bbb")),
            ("test11", "/foo/test11", true, Some("/foo/test11")),
            ("test1", "/foo/test1", true, Some("/foo/test1")),
            ("", "", false, None),
            ("", "/ddd", false, None),
            ("empty_path", "", true, Some("")),
            ("not_base_name", "/x/y/z", true, Some("/x/y/z")),
            ("invalid", "../foo/invalid", false, None),
            ("relative", "foo/relative", false, None),
            ("path_exists", "/foo/test", false, None),
            ("test", "/foo/a/test_name_exists", false, Some("/foo/test")),
            ("a1", "/foo/test/a", false, None),
            ("foo1", "/foo", false, None),
            ("g", "/foo/a/b/c/d/e/f/g", true, Some("/foo/a/b/c/d/e/f/g")),
            ("ff", "/foo/a/b/c/d/e/ff", true, Some("/foo/a/b/c/d/e/ff")),
            ("yyy", "/zzz/yyy", true, Some("/zzz/yyy")),
            ("zzz1", "/zzz", false, None),
            ("xxx1", "/zzz/yyy/xxx", false, None),
            ("b", "/a/b", true, Some("/a/b")),
            ("a2", "/a", false, None),
            ("c1", "/a/b/c", false, None),
            ("root", "/", false, None),
            ("funky", "/tt/fun/../funky", false, None),
            ("win", "\\separators\\win", false, None),
            ("win1", "\\try/separators\\win1", false, None),
            ("win2", "try\\separators\\win2", false, None),
        ];

        for (name, path, success, _) in &cases {
            assert_eq!(
                *success,
                register(&mount_points, name, FileSystemType::Local, path),
                "Adding mount point: {name} with path {path}"
            );
        }

        for (i, (name, _, _, registered)) in cases.iter().enumerate() {
            let mut found_path = FilePath::new();
            let found = mount_points.get_registered_path(name.as_bytes(), &mut found_path);
            assert_eq!(registered.is_some(), found, "Test case: {i}");
            if let Some(expected) = registered {
                assert_eq!(fp(expected).normalize_path_separators(), found_path);
            }
        }
    }

    #[test]
    fn get_virtual_path() {
        let mount_points = ExternalMountPoints::create_ref_counted();

        register(&mount_points, "c", FileSystemType::Local, "/a/b/c");
        // Note that "/a/b/c" < "/a/b/c(1)" < "/a/b/c/".
        register(&mount_points, "c(1)", FileSystemType::Local, "/a/b/c(1)");
        register(&mount_points, "x", FileSystemType::Local, "/z/y/x");
        register(&mount_points, "o", FileSystemType::Local, "/m/n/o");
        // A mount point whose name does not match its path base name.
        register(&mount_points, "mount", FileSystemType::Local, "/root/foo");
        // A mount point with an empty path.
        register(&mount_points, "empty_path", FileSystemType::Local, "");

        let cases: [(&str, bool, &str); 19] = [
            ("", false, ""),
            ("/a/b", false, ""),
            ("/z/y", false, ""),
            ("/m/n", false, ""),
            ("/foo/mount", false, ""),
            ("/a/b/c1", false, ""),
            ("a/b/c", false, ""),
            ("/a/b/d/e", false, ""),
            ("/z/y/v/u", false, ""),
            ("/m/n/p/q", false, ""),
            ("/a/b/c", true, "c"),
            ("/z/y/x", true, "x"),
            ("/m/n/o", true, "o"),
            ("/a/b/c/d/e", true, "c/d/e"),
            ("/z/y/x/v/u", true, "x/v/u"),
            ("/m/n/o/p/q", true, "o/p/q"),
            ("/root/foo/a/b/c", true, "mount/a/b/c"),
            ("/root/foo", true, "mount"),
            ("/a/b/c(1)/d/e", true, "c(1)/d/e"),
        ];

        for (local_path, success, virtual_path) in cases.iter() {
            let mut out = fp("/mount");
            let found = mount_points.get_virtual_path(&fp(local_path), &mut out);
            assert_eq!(*success, found, "Resolving {local_path}");
            if !*success {
                continue;
            }
            assert_eq!(
                fp(virtual_path).normalize_path_separators(),
                out,
                "Resolving {local_path}"
            );
        }
    }

    #[test]
    fn handles_file_system_mount_type() {
        let mount_points = ExternalMountPoints::create_ref_counted();

        assert!(mount_points.handles_file_system_mount_type(FileSystemType::External));
        assert!(mount_points.handles_file_system_mount_type(FileSystemType::LocalForPlatformApp));

        for file_system_type in [
            FileSystemType::Isolated,
            FileSystemType::Temporary,
            FileSystemType::Persistent,
            FileSystemType::Test,
            FileSystemType::Local,
            FileSystemType::DriveFs,
            FileSystemType::Syncable,
        ] {
            assert!(!mount_points.handles_file_system_mount_type(file_system_type));
        }
    }

    #[test]
    fn create_cracked_file_system_url() {
        let mount_points = ExternalMountPoints::create_ref_counted();
        let storage_key = create_from_string_for_testing("http://chromium.org");

        register(&mount_points, "c", FileSystemType::Local, "/a/b/c");
        register(&mount_points, "c(1)", FileSystemType::DriveFs, "/a/b/c(1)");
        register(&mount_points, "empty_path", FileSystemType::Syncable, "");
        register(&mount_points, "mount", FileSystemType::DriveFs, "/root");

        // Try cracking invalid GURL.
        let invalid = mount_points.crack_url(
            &FakeFromGurl,
            &url_parse_s1::gurl("http://chromium.og"),
            &create_from_string_for_testing("http://chromium.og"),
        );
        assert!(!invalid.is_valid());

        // Isolated paths and native local paths are not cracked.
        let isolated = mount_points.create_cracked_file_system_url(
            &storage_key,
            FileSystemType::Isolated,
            &fp("c"),
        );
        assert!(!isolated.is_valid());
        let native_local = mount_points.create_cracked_file_system_url(
            &storage_key,
            FileSystemType::Local,
            &fp("c"),
        );
        assert!(!native_local.is_valid());

        let cases: [(&str, bool, FileSystemType, &str, &str); 15] = [
            ("c/d/e", true, FileSystemType::Local, "/a/b/c/d/e", "c"),
            (
                "c(1)/d/e",
                true,
                FileSystemType::DriveFs,
                "/a/b/c(1)/d/e",
                "c(1)",
            ),
            ("c(1)", true, FileSystemType::DriveFs, "/a/b/c(1)", "c(1)"),
            (
                "empty_path/a",
                true,
                FileSystemType::Syncable,
                "a",
                "empty_path",
            ),
            (
                "empty_path",
                true,
                FileSystemType::Syncable,
                "",
                "empty_path",
            ),
            (
                "mount/a/b",
                true,
                FileSystemType::DriveFs,
                "/root/a/b",
                "mount",
            ),
            ("mount", true, FileSystemType::DriveFs, "/root", "mount"),
            ("cc", false, FileSystemType::Unknown, "", ""),
            ("", false, FileSystemType::Unknown, "", ""),
            ("..", false, FileSystemType::Unknown, "", ""),
            // Absolute paths.
            ("/c/d/e", false, FileSystemType::Unknown, "", ""),
            ("/c(1)/d/e", false, FileSystemType::Unknown, "", ""),
            ("/empty_path", false, FileSystemType::Unknown, "", ""),
            // Path references parent.
            ("c/d/../e", false, FileSystemType::Unknown, "", ""),
            ("/empty_path/a/../b", false, FileSystemType::Unknown, "", ""),
        ];

        for (i, (path, expect_valid, expect_type, expect_path, expect_fs_id)) in
            cases.iter().enumerate()
        {
            let cracked = mount_points.create_cracked_file_system_url(
                &storage_key,
                FileSystemType::External,
                &fp(path),
            );
            assert_eq!(*expect_valid, cracked.is_valid(), "Test case index: {i}");
            if !*expect_valid {
                continue;
            }
            assert_eq!(
                origin_of(&storage_key),
                cracked.origin(),
                "Test case index: {i}"
            );
            assert_eq!(*expect_type, cracked.type_(), "Test case index: {i}");
            assert_eq!(
                fp(expect_path).normalize_path_separators(),
                *cracked.path(),
                "Test case index: {i}"
            );
            assert_eq!(
                fp(path).normalize_path_separators(),
                *cracked.virtual_path(),
                "Test case index: {i}"
            );
            assert_eq!(
                expect_fs_id.as_bytes(),
                cracked.filesystem_id(),
                "Test case index: {i}"
            );
            assert_eq!(
                FileSystemType::External,
                cracked.mount_type(),
                "Test case index: {i}"
            );
        }
    }

    #[test]
    fn crack_virtual_path() {
        let mount_points = ExternalMountPoints::create_ref_counted();

        register(&mount_points, "c", FileSystemType::Local, "/a/b/c");
        register(&mount_points, "c(1)", FileSystemType::DriveFs, "/a/b/c(1)");
        register(&mount_points, "empty_path", FileSystemType::Syncable, "");
        register(&mount_points, "mount", FileSystemType::DriveFs, "/root");

        let cases: [(&str, bool, FileSystemType, &str, &str); 15] = [
            ("c/d/e", true, FileSystemType::Local, "/a/b/c/d/e", "c"),
            (
                "c(1)/d/e",
                true,
                FileSystemType::DriveFs,
                "/a/b/c(1)/d/e",
                "c(1)",
            ),
            ("c(1)", true, FileSystemType::DriveFs, "/a/b/c(1)", "c(1)"),
            (
                "empty_path/a",
                true,
                FileSystemType::Syncable,
                "a",
                "empty_path",
            ),
            (
                "empty_path",
                true,
                FileSystemType::Syncable,
                "",
                "empty_path",
            ),
            (
                "mount/a/b",
                true,
                FileSystemType::DriveFs,
                "/root/a/b",
                "mount",
            ),
            ("mount", true, FileSystemType::DriveFs, "/root", "mount"),
            ("cc", false, FileSystemType::Unknown, "", ""),
            ("", false, FileSystemType::Unknown, "", ""),
            ("..", false, FileSystemType::Unknown, "", ""),
            // Absolute paths.
            ("/c/d/e", false, FileSystemType::Unknown, "", ""),
            ("/c(1)/d/e", false, FileSystemType::Unknown, "", ""),
            ("/empty_path", false, FileSystemType::Unknown, "", ""),
            // Path references parent.
            ("c/d/../e", false, FileSystemType::Unknown, "", ""),
            ("/empty_path/a/../b", false, FileSystemType::Unknown, "", ""),
        ];

        for (i, (path, expect_valid, expect_type, expect_path, expect_name)) in
            cases.iter().enumerate()
        {
            let mut cracked_name = Vec::new();
            let mut cracked_type = FileSystemType::Unknown;
            let mut cracked_id = Vec::new();
            let mut cracked_path = FilePath::new();
            let mut cracked_option = FileSystemMountOption::default();
            assert_eq!(
                *expect_valid,
                mount_points.crack_virtual_path(
                    &fp(path),
                    &mut cracked_name,
                    &mut cracked_type,
                    &mut cracked_id,
                    &mut cracked_path,
                    &mut cracked_option,
                ),
                "Test case index: {i}"
            );
            if !*expect_valid {
                continue;
            }
            assert_eq!(*expect_type, cracked_type, "Test case index: {i}");
            assert_eq!(
                fp(expect_path).normalize_path_separators(),
                cracked_path,
                "Test case index: {i}"
            );
            assert_eq!(
                expect_name.as_bytes(),
                cracked_name.as_slice(),
                "Test case index: {i}"
            );
            // No other filesystem is mounted with a non-empty filesystem ID.
            assert!(cracked_id.is_empty(), "Test case index: {i}");
        }
    }

    /// A stand-in for `FileSystemURL(url, storage_key)`. It parses the URL with
    /// the test constructor, and keeps it only if the origin of the URL is the
    /// origin of `storage_key`, as the real constructor checks.
    struct FakeFromGurl;

    impl FileSystemUrlFromGurl for FakeFromGurl {
        fn file_system_url_from_gurl(&self, url: &GURL, storage_key: StorageKey) -> FileSystemURL {
            let parsed = FileSystemURL::create_for_test(url);
            if !parsed.is_valid() || origin_of(&storage_key) != parsed.origin() {
                return FileSystemURL::default();
            }
            FileSystemURL::create_for_test_with_key(
                storage_key,
                parsed.mount_type(),
                parsed.virtual_path(),
            )
        }
    }

    #[test]
    fn crack_url_cracks_a_file_system_url() {
        let mount_points = ExternalMountPoints::create_ref_counted();
        let storage_key = create_from_string_for_testing("http://chromium.org");

        register(&mount_points, "c", FileSystemType::Local, "/a/b/c");

        let url = url_parse_s1::gurl("filesystem:http://chromium.org/external/c/d/e");
        let cracked = mount_points.crack_url(&FakeFromGurl, &url, &storage_key);
        assert!(cracked.is_valid());
        assert_eq!(FileSystemType::Local, cracked.type_());
        assert_eq!(
            fp("/a/b/c/d/e").normalize_path_separators(),
            *cracked.path()
        );
        assert_eq!(b"c", cracked.filesystem_id());

        // A key of another origin does not match the URL.
        let other_key = create_from_string_for_testing("http://example.com");
        assert!(!mount_points
            .crack_url(&FakeFromGurl, &url, &other_key)
            .is_valid());
    }

    #[test]
    fn mount_option() {
        let mount_points = ExternalMountPoints::create_ref_counted();

        mount_points.register_file_system(
            b"nosync",
            FileSystemType::Local,
            FileSystemMountOption::new(FlushPolicy::NoFlushOnCompletion),
            &fp("/nosync"),
        );
        mount_points.register_file_system(
            b"sync",
            FileSystemType::Local,
            FileSystemMountOption::new(FlushPolicy::FlushOnCompletion),
            &fp("/sync"),
        );

        let mut name = Vec::new();
        let mut file_system_type = FileSystemType::Unknown;
        let mut cracked_id = Vec::new();
        let mut option = FileSystemMountOption::default();
        let mut path = FilePath::new();
        assert!(mount_points.crack_virtual_path(
            &fp("nosync/file"),
            &mut name,
            &mut file_system_type,
            &mut cracked_id,
            &mut path,
            &mut option,
        ));
        assert_eq!(FlushPolicy::NoFlushOnCompletion, option.flush_policy());
        assert!(mount_points.crack_virtual_path(
            &fp("sync/file"),
            &mut name,
            &mut file_system_type,
            &mut cracked_id,
            &mut path,
            &mut option,
        ));
        assert_eq!(FlushPolicy::FlushOnCompletion, option.flush_policy());
    }
}
