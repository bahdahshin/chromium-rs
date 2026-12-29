// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_system_url.{h,cc}`.
//!
//! A [`FileSystemURL`] is the virtual path of a file in a file system, with the
//! origin it belongs to. See the C++ class comment for the history and the
//! cracking of URLs, which this port keeps.
//!
//! The `url::Origin` of the C++ is the [`Origin`] of `url-s3`. The storage key
//! is the mojom struct, as the bucket locator needs it: see [`crate::storage_key`].

use std::cmp::Ordering;
use std::collections::BTreeSet;

use chromium_base::escape::escape_query_param_value;
use components_services_s1::storage::buckets::bucket_locator::BucketLocator;
use sql_s1::file_system_mount_option::{FileSystemMountOption, FlushPolicy};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::file_path::{FilePath, SafeBaseName};
use crate::file_system_types::FileSystemType;
use crate::file_system_util::VirtualPath;
use crate::file_system_util::{
    get_file_system_root_uri, get_file_system_type_string, gurl_from_bytes,
    parse_file_system_scheme_url,
};
use crate::storage_key::{
    create_first_party, debug_string, default_storage_key, origin_is_same_as_url, origin_of,
    origin_of_url, StorageKey,
};

/// `LocalRootScope`: a granted local root path, and the canonical parent of it
/// when the grant was made. They constrain the local file operations against
/// symbolic links. Both paths are separator-normalized with trailing separators
/// stripped. An empty `canonical_root_parent` skips the ancestor check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalRootScope {
    root_path: FilePath,
    canonical_root_parent: FilePath,
}

/// `NormalizeAndStrip`: the path with its trailing separators stripped. On POSIX
/// the separators need no normalization.
fn normalize_and_strip(path: &FilePath) -> FilePath {
    path.normalize_path_separators().strip_trailing_separators()
}

/// `AreComponentsEqual`: on POSIX, the components are compared as bytes.
fn are_components_equal(a: &[u8], b: &[u8]) -> bool {
    a == b
}

/// `ArePathsEqual`: true if `a` has components, and they are the components of
/// `b`.
fn are_paths_equal(a: &FilePath, b: &FilePath) -> bool {
    let a_components = a.get_components();
    let b_components = b.get_components();
    !a_components.is_empty()
        && a_components.len() == b_components.len()
        && a_components
            .iter()
            .zip(b_components.iter())
            .all(|(x, y)| are_components_equal(x, y))
}

/// `HasRelativeComponent`: whether a component is `.` or `..`.
fn has_relative_component(components: &[Vec<u8>]) -> bool {
    components.iter().any(|c| c == b".." || c == b".")
}

/// `AreSameStorageKey`: whether two URLs have the same storage key. Two opaque
/// origins of the non-sandboxed types are the same, whatever their nonces, so
/// that the file systems of those types are the same.
fn are_same_storage_key(a: &FileSystemURL, b: &FileSystemURL) -> bool {
    a.storage_key == b.storage_key
        || (a.type_ == b.type_
            && (a.type_ == FileSystemType::External || a.type_ == FileSystemType::Local)
            && a.storage_key.origin.nonce_if_opaque.is_some()
            && b.storage_key.origin.nonce_if_opaque.is_some())
}

impl LocalRootScope {
    /// `LocalRootScope(root_path, canonical_root_parent)`. The C++ default of the
    /// parent is an empty path, which the caller passes as `FilePath::new()`.
    pub fn new(root_path: FilePath, canonical_root_parent: FilePath) -> Self {
        Self {
            root_path: normalize_and_strip(&root_path),
            canonical_root_parent: normalize_and_strip(&canonical_root_parent),
        }
    }

    /// `root_path()`.
    pub fn root_path(&self) -> &FilePath {
        &self.root_path
    }

    /// `canonical_root_parent()`.
    pub fn canonical_root_parent(&self) -> &FilePath {
        &self.canonical_root_parent
    }

    /// `IsRootedAt(path)`: a lexical check only, without I/O.
    pub fn is_rooted_at(&self, path: &FilePath) -> bool {
        are_paths_equal(&self.root_path, &normalize_and_strip(path))
    }

    /// `GetRelativePath(path)`: `path` relative to the root path, which is empty
    /// for the root itself. `None` if the path is invalid, contains `.` or `..`,
    /// or is outside the root path.
    pub fn get_relative_path(&self, path: &FilePath) -> Option<FilePath> {
        let stripped = normalize_and_strip(path);
        if stripped.is_empty()
            || self.root_path.is_empty()
            || self.root_path.is_absolute() != stripped.is_absolute()
        {
            return None;
        }
        let root_components = self.root_path.get_components();
        let path_components = stripped.get_components();
        if root_components.is_empty()
            || path_components.len() < root_components.len()
            || has_relative_component(&root_components)
            || has_relative_component(&path_components)
        {
            return None;
        }
        let prefix_matches = root_components
            .iter()
            .zip(path_components.iter())
            .all(|(x, y)| are_components_equal(x, y));
        if !prefix_matches {
            return None;
        }
        let mut relative_path = FilePath::new();
        for component in path_components.iter().skip(root_components.len()) {
            relative_path = relative_path.append(component);
        }
        Some(relative_path)
    }

    /// `MatchesCanonicalRootParent(parent_path)`.
    pub fn matches_canonical_root_parent(&self, parent_path: &FilePath) -> bool {
        are_paths_equal(
            &normalize_and_strip(parent_path),
            &self.canonical_root_parent,
        )
    }
}

/// `FileSystemURL`: a virtual path in a file system, with its origin and type.
///
/// The fields of the URL string form are set when the URL is made, and the
/// fields of cracking are set from the mount points. See the C++ class comment.
#[derive(Clone, Debug)]
pub struct FileSystemURL {
    /// Whether this is a default constructed value.
    is_null: bool,
    is_valid: bool,
    storage_key: StorageKey,
    mount_type: FileSystemType,
    virtual_path: FilePath,
    // Fields that cracking sets. `mount_filesystem_id` is from the first round,
    // the others from the last round.
    mount_filesystem_id: Vec<u8>,
    type_: FileSystemType,
    path: FilePath,
    filesystem_id: Vec<u8>,
    mount_option: FileSystemMountOption,
    // Fields that are set explicitly.
    bucket: Option<BucketLocator>,
    local_root_scope: Option<LocalRootScope>,
}

impl Default for FileSystemURL {
    /// `FileSystemURL()`: a null and invalid URL.
    fn default() -> Self {
        Self {
            is_null: true,
            is_valid: false,
            storage_key: default_storage_key(),
            mount_type: FileSystemType::Unknown,
            virtual_path: FilePath::new(),
            mount_filesystem_id: Vec::new(),
            type_: FileSystemType::Unknown,
            path: FilePath::new(),
            filesystem_id: Vec::new(),
            mount_option: FileSystemMountOption::new(FlushPolicy::NoFlushOnCompletion),
            bucket: None,
            local_root_scope: None,
        }
    }
}

impl FileSystemURL {
    /// `FileSystemURL(filesystem_url, storage_key)`: parses the string form. The
    /// URL is valid if it parses, and its origin is the origin of the key.
    fn from_gurl(url: &GURL, storage_key: StorageKey) -> Self {
        let mut origin_url = GURL::default();
        let mut mount_type = FileSystemType::Unknown;
        let mut virtual_path = FilePath::new();
        let parsed = parse_file_system_scheme_url(
            url,
            Some(&mut origin_url),
            Some(&mut mount_type),
            Some(&mut virtual_path),
        );
        let is_valid = parsed && origin_is_same_as_url(&storage_key, &origin_url);
        Self {
            is_null: false,
            is_valid,
            storage_key,
            mount_type,
            path: virtual_path.clone(),
            virtual_path,
            mount_filesystem_id: Vec::new(),
            type_: mount_type,
            filesystem_id: Vec::new(),
            mount_option: FileSystemMountOption::default(),
            bucket: None,
            local_root_scope: None,
        }
    }

    /// `FileSystemURL(storage_key, mount_type, virtual_path)`: a valid URL, not
    /// cracked.
    fn from_virtual_path(
        storage_key: StorageKey,
        mount_type: FileSystemType,
        virtual_path: &FilePath,
    ) -> Self {
        let virtual_path = virtual_path.normalize_path_separators();
        Self {
            is_null: false,
            is_valid: true,
            storage_key,
            mount_type,
            path: virtual_path.clone(),
            virtual_path,
            mount_filesystem_id: Vec::new(),
            type_: mount_type,
            filesystem_id: Vec::new(),
            mount_option: FileSystemMountOption::default(),
            bucket: None,
            local_root_scope: None,
        }
    }

    /// `FileSystemURL(...)`: a cracked URL, with the fields of the mount point
    /// and of the cracked location.
    #[allow(clippy::too_many_arguments)]
    fn from_cracked(
        storage_key: StorageKey,
        mount_type: FileSystemType,
        virtual_path: &FilePath,
        mount_filesystem_id: &[u8],
        cracked_type: FileSystemType,
        cracked_path: &FilePath,
        filesystem_id: &[u8],
        mount_option: FileSystemMountOption,
    ) -> Self {
        Self {
            is_null: false,
            is_valid: true,
            storage_key,
            mount_type,
            virtual_path: virtual_path.normalize_path_separators(),
            mount_filesystem_id: mount_filesystem_id.to_vec(),
            type_: cracked_type,
            path: cracked_path.normalize_path_separators(),
            filesystem_id: filesystem_id.to_vec(),
            mount_option,
            bucket: None,
            local_root_scope: None,
        }
    }

    /// `CreateSibling(sibling_name)`: a URL in the same directory, with the name
    /// `sibling_name`. The `path()` is changed in the same way, if it is not
    /// empty. A local root that is rooted at the path of this URL is re-rooted at
    /// the sibling. The callers must still check the permissions of the sibling.
    ///
    /// An invalid URL is returned if this one is not valid, or if its `path()` is
    /// not empty and does not end with the base name of the `virtual_path()`.
    pub fn create_sibling(&self, sibling_name: &SafeBaseName) -> FileSystemURL {
        let new_base_name = sibling_name.path();
        if !self.is_valid || new_base_name.is_empty() {
            return FileSystemURL::default();
        }
        let old_base_name = VirtualPath::base_name(&self.virtual_path);
        if !self.path.is_empty() && self.path.base_name() != old_base_name {
            return FileSystemURL::default();
        }
        let mut sibling = self.clone();
        sibling.virtual_path =
            VirtualPath::dir_name(&self.virtual_path).append(new_base_name.value());
        if !self.path.is_empty() {
            sibling.path = self.path.dir_name().append(new_base_name.value());
            if let Some(scope) = &self.local_root_scope {
                if scope.is_rooted_at(&self.path) {
                    sibling.set_local_root_scope(Some(LocalRootScope::new(
                        sibling.path.clone(),
                        scope.canonical_root_parent().clone(),
                    )));
                }
            }
        }
        sibling
    }

    /// `FileSystemURL::CreateForTest(url)`: the URL of `url`, not cracked. Only
    /// for tests.
    pub fn create_for_test(url: &GURL) -> FileSystemURL {
        Self::from_gurl(url, create_first_party(&origin_of_url(url)))
    }

    /// `FileSystemURL::CreateForTest(storage_key, mount_type, virtual_path)`. Only
    /// for tests.
    pub fn create_for_test_with_key(
        storage_key: StorageKey,
        mount_type: FileSystemType,
        virtual_path: &FilePath,
    ) -> FileSystemURL {
        Self::from_virtual_path(storage_key, mount_type, virtual_path)
    }

    /// `FileSystemURL::CreateForTest` with the cracked fields. Only for tests.
    #[allow(clippy::too_many_arguments)]
    pub fn create_for_test_cracked(
        storage_key: StorageKey,
        mount_type: FileSystemType,
        virtual_path: &FilePath,
        mount_filesystem_id: &[u8],
        cracked_type: FileSystemType,
        cracked_path: &FilePath,
        filesystem_id: &[u8],
        mount_option: FileSystemMountOption,
    ) -> FileSystemURL {
        Self::from_cracked(
            storage_key,
            mount_type,
            virtual_path,
            mount_filesystem_id,
            cracked_type,
            cracked_path,
            filesystem_id,
            mount_option,
        )
    }

    /// `TypeImpliesPathIsReal(type)`: whether the `path()` of a URL of this type
    /// is a real file, which can be opened, and not a string identifier.
    ///
    /// Must be called with the `type()` of a URL, and not with its `mount_type()`.
    /// The internal types of the C++ `NOTREACHED` are `false` here.
    pub fn type_implies_path_is_real(file_system_type: FileSystemType) -> bool {
        match file_system_type {
            // Public types, also exposed to JavaScript.
            FileSystemType::Temporary
            | FileSystemType::Persistent
            | FileSystemType::Isolated
            | FileSystemType::External => false,
            FileSystemType::Local
            | FileSystemType::LocalMedia
            | FileSystemType::LocalForPlatformApp
            | FileSystemType::DriveFs
            | FileSystemType::SmbFs
            | FileSystemType::FuseBox => true,
            FileSystemType::Unknown
            | FileSystemType::Test
            | FileSystemType::Dragged
            | FileSystemType::DeviceMedia
            | FileSystemType::Syncable
            | FileSystemType::SyncableForInternalSync
            | FileSystemType::Provided
            | FileSystemType::DeviceMediaAsFileStorage
            | FileSystemType::ArcContent
            | FileSystemType::ArcDocumentsProvider
            | FileSystemType::InMemory => false,
        }
    }

    /// `TypeImpliesPathIsReal()` on this URL, for its `type()`.
    pub fn path_is_real(&self) -> bool {
        Self::type_implies_path_is_real(self.type_)
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// `storage_key()`: the storage key of the URL.
    pub fn storage_key(&self) -> &StorageKey {
        &self.storage_key
    }

    /// `origin()`: the origin of the URL.
    pub fn origin(&self) -> Origin {
        origin_of(&self.storage_key)
    }

    /// `type()`: the type of the cracked URL.
    pub fn type_(&self) -> FileSystemType {
        self.type_
    }

    /// `path()`: the cracked path. Its meaning depends on `type()`.
    pub fn path(&self) -> &FilePath {
        &self.path
    }

    /// `virtual_path()`: the path of the URL, before cracking.
    pub fn virtual_path(&self) -> &FilePath {
        &self.virtual_path
    }

    /// `filesystem_id()`: the ID or mount name of the innermost cracking.
    pub fn filesystem_id(&self) -> &[u8] {
        &self.filesystem_id
    }

    /// `mount_filesystem_id()`: the ID or mount name of the outermost cracking.
    pub fn mount_filesystem_id(&self) -> &[u8] {
        &self.mount_filesystem_id
    }

    /// `mount_type()`: the type of the URL, before cracking.
    pub fn mount_type(&self) -> FileSystemType {
        self.mount_type
    }

    /// `mount_option()`.
    pub fn mount_option(&self) -> &FileSystemMountOption {
        &self.mount_option
    }

    /// `bucket()`: the bucket of the URL, if it has one.
    pub fn bucket(&self) -> Option<&BucketLocator> {
        self.bucket.as_ref()
    }

    /// `SetBucket(bucket)`.
    pub fn set_bucket(&mut self, bucket: BucketLocator) {
        self.bucket = Some(bucket);
    }

    /// `GetBucket()`: the bucket of the URL, or the default bucket of its storage
    /// key.
    pub fn get_bucket(&self) -> BucketLocator {
        match &self.bucket {
            Some(bucket) => bucket.clone(),
            None => BucketLocator::for_default_bucket(self.storage_key.clone()),
        }
    }

    /// `local_root_scope()`: the granted local root, if there is one.
    pub fn local_root_scope(&self) -> Option<&LocalRootScope> {
        self.local_root_scope.as_ref()
    }

    /// `SetLocalRootScope(root_scope)`.
    pub fn set_local_root_scope(&mut self, root_scope: Option<LocalRootScope>) {
        self.local_root_scope = root_scope;
    }

    /// `ToGURL()`: the `filesystem:` URL of this URL. The URL is empty if this
    /// one is not valid.
    pub fn to_gurl(&self) -> GURL {
        let deps = Url::default();
        if !self.is_valid {
            return GURL::default();
        }
        let root = get_file_system_root_uri(
            &origin_of(&self.storage_key).get_url(&deps),
            self.mount_type,
        );
        if !root.is_valid() {
            return GURL::default();
        }
        let mut url_string = root.spec().to_vec();
        // Exactly match with DOMFileSystemBase::createFileSystemURL()'s encoding
        // behavior, where the path is escaped by KURL::encodeWithURLEscapeSequences
        // which is essentially encodeURIComponent except '/'.
        let escaped = escape_query_param_value(self.virtual_path.value(), false);
        let escaped = escaped.replace("%2F", "/");
        url_string.extend_from_slice(escaped.as_bytes());
        // Build nested GURL.
        gurl_from_bytes(&url_string)
    }

    /// `DebugString()`: a description of the URL, for logs. The C++ string may
    /// hold any bytes, so the result is bytes.
    pub fn debug_string(&self) -> Vec<u8> {
        if !self.is_valid {
            return b"invalid filesystem: URL".to_vec();
        }
        let deps = Url::default();
        let mut ss: Vec<u8> = Vec::new();
        match self.mount_type {
            // Include the GURL if the GURL serialization is possible.
            FileSystemType::Temporary
            | FileSystemType::Persistent
            | FileSystemType::External
            | FileSystemType::Isolated
            | FileSystemType::Test => {
                ss.extend_from_slice(b"{ uri: ");
                let root = get_file_system_root_uri(
                    &origin_of(&self.storage_key).get_url(&deps),
                    self.mount_type,
                );
                ss.extend_from_slice(root.spec());
            }
            // Otherwise list the origin and path separately.
            _ => ss.extend_from_slice(b"{ path: "),
        }
        // filesystem_id will be non empty for (and only for) cracked URLs.
        if !self.filesystem_id.is_empty() {
            ss.extend_from_slice(self.virtual_path.value());
            ss.extend_from_slice(b" (");
            ss.extend_from_slice(get_file_system_type_string(self.type_).as_bytes());
            ss.push(b'@');
            ss.extend_from_slice(&self.filesystem_id);
            ss.push(b':');
            ss.extend_from_slice(self.path.value());
            ss.push(b')');
        } else {
            ss.extend_from_slice(self.path.value());
        }
        ss.extend_from_slice(b", storage key: ");
        ss.extend_from_slice(&debug_string(&self.storage_key));
        if let Some(bucket) = &self.bucket {
            ss.extend_from_slice(b", bucket id: ");
            ss.extend_from_slice(bucket.id.get_unsafe_value().to_string().as_bytes());
        }
        ss.extend_from_slice(b" }");
        ss
    }

    /// `IsParent(child)`: whether this URL is a strict parent of `child`.
    pub fn is_parent(&self, child: &FileSystemURL) -> bool {
        self.is_in_same_file_system(child)
            && (self.path.is_parent(&child.path)
                || (VirtualPath::is_root_path(&self.path)
                    && !VirtualPath::is_root_path(&child.path)))
    }

    /// `IsInSameFileSystem(other)`. An invalid URL is never in the same file
    /// system.
    pub fn is_in_same_file_system(&self, other: &FileSystemURL) -> bool {
        are_same_storage_key(self, other)
            && self.is_valid()
            && other.is_valid()
            && self.type_ == other.type_
            && self.filesystem_id == other.filesystem_id
            && self.bucket == other.bucket
    }
}

impl PartialEq for FileSystemURL {
    /// `operator==`. The virtual path is not compared, nor the local root scope.
    fn eq(&self, that: &Self) -> bool {
        if self.is_null && that.is_null {
            return true;
        }
        are_same_storage_key(self, that)
            && self.type_ == that.type_
            && self.path == that.path
            && self.filesystem_id == that.filesystem_id
            && self.is_valid == that.is_valid
            && self.bucket == that.bucket
    }
}

impl Eq for FileSystemURL {}

impl PartialOrd for FileSystemURL {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FileSystemURL {
    /// `operator<=>`: the order of the type, path, filesystem ID, validity and
    /// bucket, after the storage key.
    fn cmp(&self, that: &Self) -> Ordering {
        if self.is_null && that.is_null {
            return Ordering::Equal;
        }
        if !are_same_storage_key(self, that) {
            return if self.storage_key < that.storage_key {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        (
            self.type_,
            &self.path,
            &self.filesystem_id,
            self.is_valid,
            &self.bucket,
        )
            .cmp(&(
                that.type_,
                &that.path,
                &that.filesystem_id,
                that.is_valid,
                &that.bucket,
            ))
    }
}

/// `FileSystemURL::Comparator`: the order that a `FileSystemURLSet` uses. It
/// differs from `Ord` in that it compares the storage key, then the type, the
/// filesystem ID, the bucket and the path.
#[derive(Clone, Copy, Debug, Default)]
pub struct Comparator;

impl Comparator {
    /// `operator()`: whether `lhs` is before `rhs`. Both must be valid.
    pub fn compare(&self, lhs: &FileSystemURL, rhs: &FileSystemURL) -> bool {
        debug_assert!(lhs.is_valid && rhs.is_valid);
        if !are_same_storage_key(lhs, rhs) {
            return lhs.storage_key < rhs.storage_key;
        }
        if lhs.type_ != rhs.type_ {
            return lhs.type_ < rhs.type_;
        }
        if lhs.filesystem_id != rhs.filesystem_id {
            return lhs.filesystem_id < rhs.filesystem_id;
        }
        if lhs.bucket != rhs.bucket {
            return lhs.bucket < rhs.bucket;
        }
        lhs.path < rhs.path
    }
}

/// A `FileSystemURL` that is ordered by [`Comparator`], for a [`FileSystemURLSet`].
#[derive(Clone, Debug)]
pub struct ComparatorOrdered(pub FileSystemURL);

impl PartialEq for ComparatorOrdered {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ComparatorOrdered {}

impl PartialOrd for ComparatorOrdered {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ComparatorOrdered {
    fn cmp(&self, other: &Self) -> Ordering {
        if Comparator.compare(&self.0, &other.0) {
            Ordering::Less
        } else if Comparator.compare(&other.0, &self.0) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

/// `FileSystemURLSet`: a set of URLs, ordered by [`Comparator`].
pub type FileSystemURLSet = BTreeSet<ComparatorOrdered>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_components_are_detected() {
        assert!(has_relative_component(&[b"a".to_vec(), b"..".to_vec()]));
        assert!(!has_relative_component(&[b"a".to_vec()]));
    }

    #[test]
    fn scope_normalizes_its_paths() {
        let scope = LocalRootScope::new(FilePath::from_utf8_unsafe("/a/dir/"), FilePath::new());
        assert_eq!(scope.root_path(), &FilePath::from_utf8_unsafe("/a/dir"));
        assert!(scope.canonical_root_parent().is_empty());
    }
}
