// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/file_system_access/file_system_access_watch_scope.{h,cc}`.

use std::cmp::Ordering;

use content_public_s7::file_system_access_permission_context::HandleType;
use storage_browser_s1::file_system_types::FileSystemType;
use storage_browser_s1::file_system_url::{Comparator, FileSystemURL};
use storage_browser_s1::file_system_util::VirtualPath;

/// `FileSystemAccessWatchScope::WatchType`. The order is the C++ order, which
/// the ordering of the scope uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(non_camel_case_types)]
pub enum WatchType {
    kAllBucketFileSystems,
    kFile,
    kDirectoryNonRecursive,
    kDirectoryRecursive,
}

/// Describes the extent of the file system that is being observed, which can
/// be a single file, a directory and its contents, or a directory and all its
/// subdirectories.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSystemAccessWatchScope {
    /// Invalid if and only if `watch_type` is `kAllBucketFileSystems`.
    root_url: FileSystemURL,
    watch_type: WatchType,
}

/// `IsStrictParent`: `child` is directly below `parent`, or is a top-level
/// entry of a root `parent`.
fn is_strict_parent(parent: &FileSystemURL, child: &FileSystemURL) -> bool {
    parent.is_parent(child)
        && (*parent.path() == child.path().dir_name()
            || (VirtualPath::is_root_path(parent.path())
                && VirtualPath::get_components(child.path()).len() == 1))
}

impl FileSystemAccessWatchScope {
    fn new(root_url: FileSystemURL, watch_type: WatchType) -> Self {
        Self {
            root_url,
            watch_type,
        }
    }

    /// `GetScopeForFileWatch`.
    pub fn get_scope_for_file_watch(file_url: FileSystemURL) -> Self {
        Self::new(file_url, WatchType::kFile)
    }

    /// `GetScopeForDirectoryWatch`.
    pub fn get_scope_for_directory_watch(directory_url: FileSystemURL, is_recursive: bool) -> Self {
        let watch_type = if is_recursive {
            WatchType::kDirectoryRecursive
        } else {
            WatchType::kDirectoryNonRecursive
        };
        Self::new(directory_url, watch_type)
    }

    /// `GetScopeForAllBucketFileSystems`.
    pub fn get_scope_for_all_bucket_file_systems() -> Self {
        Self::new(FileSystemURL::default(), WatchType::kAllBucketFileSystems)
    }

    /// `IsRecursive`.
    pub fn is_recursive(&self) -> bool {
        match self.watch_type {
            WatchType::kFile | WatchType::kDirectoryNonRecursive => false,
            WatchType::kAllBucketFileSystems | WatchType::kDirectoryRecursive => true,
        }
    }

    /// `root_url`. The C++ code CHECKs that the URL is valid, which is not the
    /// case for `kAllBucketFileSystems`.
    ///
    /// # Panics
    ///
    /// Panics if the scope is `kAllBucketFileSystems`.
    pub fn root_url(&self) -> &FileSystemURL {
        assert!(self.root_url.is_valid(), "the root URL must be valid");
        &self.root_url
    }

    /// `GetWatchType`.
    pub fn get_watch_type(&self) -> WatchType {
        self.watch_type
    }

    /// `handle_type`.
    pub fn handle_type(&self) -> HandleType {
        match self.watch_type {
            WatchType::kFile => HandleType::File,
            WatchType::kAllBucketFileSystems
            | WatchType::kDirectoryNonRecursive
            | WatchType::kDirectoryRecursive => HandleType::Directory,
        }
    }

    /// `Contains(const storage::FileSystemURL& url)`: whether `url` is inside
    /// this scope.
    pub fn contains(&self, url: &FileSystemURL) -> bool {
        match self.watch_type {
            WatchType::kAllBucketFileSystems => url.type_() == FileSystemType::Temporary,
            WatchType::kFile => *url == *self.root_url(),
            WatchType::kDirectoryNonRecursive => {
                *url == *self.root_url() || is_strict_parent(self.root_url(), url)
            }
            WatchType::kDirectoryRecursive => {
                *url == *self.root_url() || self.root_url().is_parent(url)
            }
        }
    }

    /// `Contains(const FileSystemAccessWatchScope& scope)`: whether `scope` is
    /// inside this scope.
    pub fn contains_scope(&self, scope: &FileSystemAccessWatchScope) -> bool {
        match self.watch_type {
            WatchType::kAllBucketFileSystems => {
                scope.watch_type == WatchType::kAllBucketFileSystems
                    || scope.root_url().type_() == FileSystemType::Temporary
            }
            WatchType::kFile => *self == *scope,
            WatchType::kDirectoryNonRecursive => {
                *self == *scope
                    || (scope.watch_type == WatchType::kFile
                        && is_strict_parent(self.root_url(), scope.root_url()))
            }
            WatchType::kDirectoryRecursive => {
                scope.watch_type != WatchType::kAllBucketFileSystems
                    && self.contains(scope.root_url())
            }
        }
    }
}

impl Eq for FileSystemAccessWatchScope {}

impl PartialOrd for FileSystemAccessWatchScope {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `operator<=>`: orders by the root URL, then by the watch type.
impl Ord for FileSystemAccessWatchScope {
    fn cmp(&self, other: &Self) -> Ordering {
        let comparator = Comparator;
        if comparator.compare(&self.root_url, &other.root_url) {
            Ordering::Less
        } else if comparator.compare(&other.root_url, &self.root_url) {
            Ordering::Greater
        } else {
            self.watch_type.cmp(&other.watch_type)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage_browser_s1::file_path::{FilePath, SafeBaseName};
    use storage_browser_s1::storage_key::create_from_string_for_testing;

    /// `CreateFileSystemURLFromPath`: a local file system URL for a path. The
    /// C++ test cracks the URL in a file system context, which has no Rust
    /// counterpart here, so the test URL is made from the virtual path.
    fn local_url(path: &str) -> FileSystemURL {
        FileSystemURL::create_for_test_with_key(
            create_from_string_for_testing("https://example.test/"),
            FileSystemType::Local,
            &FilePath::from_utf8_unsafe(path),
        )
    }

    fn sibling_of(url: &FileSystemURL, name: &str) -> FileSystemURL {
        let name = SafeBaseName::create_from_bytes(name.as_bytes()).expect("a valid base name");
        url.create_sibling(&name)
    }

    #[test]
    fn file_scope() {
        let file_url = local_url("/base/file");
        let scope = FileSystemAccessWatchScope::get_scope_for_file_watch(file_url.clone());
        assert!(scope.contains_scope(&scope));
        assert!(scope.contains(&file_url));
        assert!(!scope
            .contains_scope(&FileSystemAccessWatchScope::get_scope_for_all_bucket_file_systems()));

        let sibling_url = sibling_of(&file_url, "sibling");
        assert!(!scope.contains(&sibling_url));
        let sibling_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(sibling_url);
        assert!(!scope.contains_scope(&sibling_scope));
        assert!(!sibling_scope.contains_scope(&scope));

        let parent_url = local_url("/base");
        assert!(!scope.contains(&parent_url));
        let parent_non_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url.clone(), false);
        assert!(!scope.contains_scope(&parent_non_recursive));
        assert!(parent_non_recursive.contains_scope(&scope));
        let parent_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url, true);
        assert!(!scope.contains_scope(&parent_recursive));
        assert!(parent_recursive.contains_scope(&scope));

        // A file shouldn't have a child, but the case is checked anyway.
        let child_url = local_url("/base/file/child");
        assert!(!scope.contains(&child_url));
        let child_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(child_url);
        assert!(!scope.contains_scope(&child_scope));
        assert!(!child_scope.contains_scope(&scope));
    }

    #[test]
    fn directory_scope() {
        let dir_url = local_url("/base/dir");
        let scope =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(dir_url.clone(), false);
        assert!(scope.contains_scope(&scope));
        assert!(scope.contains(&dir_url));
        assert!(!scope
            .contains_scope(&FileSystemAccessWatchScope::get_scope_for_all_bucket_file_systems()));

        let sibling_url = sibling_of(&dir_url, "sibling");
        assert!(!scope.contains(&sibling_url));
        let sibling_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(sibling_url);
        assert!(!scope.contains_scope(&sibling_scope));
        assert!(!sibling_scope.contains_scope(&scope));

        let parent_url = local_url("/base");
        assert!(!scope.contains(&parent_url));
        let parent_non_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url.clone(), false);
        assert!(!scope.contains_scope(&parent_non_recursive));
        // The non-recursive scope of a parent does not contain a directory below it.
        assert!(!parent_non_recursive.contains_scope(&scope));
        let parent_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url, true);
        assert!(!scope.contains_scope(&parent_recursive));
        assert!(parent_recursive.contains_scope(&scope));

        // A direct child is in scope, a grandchild is not.
        let child_url = local_url("/base/dir/child");
        assert!(dir_url.is_parent(&child_url));
        assert!(scope.contains(&child_url));
        let child_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(child_url.clone());
        assert!(scope.contains_scope(&child_scope));
        assert!(!child_scope.contains_scope(&scope));
        let grandchild_url = local_url("/base/dir/child/grand");
        assert!(child_url.is_parent(&grandchild_url));
        assert!(!scope.contains(&grandchild_url));
        let grandchild_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(grandchild_url);
        assert!(!scope.contains_scope(&grandchild_scope));
        assert!(!grandchild_scope.contains_scope(&scope));
    }

    #[test]
    fn recursive_directory_scope() {
        let dir_url = local_url("/base/dir");
        let scope =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(dir_url.clone(), true);
        assert!(scope.contains_scope(&scope));
        assert!(scope.contains(&dir_url));
        assert!(!scope
            .contains_scope(&FileSystemAccessWatchScope::get_scope_for_all_bucket_file_systems()));

        let sibling_url = sibling_of(&dir_url, "sibling");
        assert!(!scope.contains(&sibling_url));
        let sibling_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(sibling_url);
        assert!(!scope.contains_scope(&sibling_scope));
        assert!(!sibling_scope.contains_scope(&scope));

        let parent_url = local_url("/base");
        assert!(!scope.contains(&parent_url));
        let parent_non_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url.clone(), false);
        assert!(!scope.contains_scope(&parent_non_recursive));
        assert!(!parent_non_recursive.contains_scope(&scope));
        let parent_recursive =
            FileSystemAccessWatchScope::get_scope_for_directory_watch(parent_url, true);
        assert!(!scope.contains_scope(&parent_recursive));
        assert!(parent_recursive.contains_scope(&scope));

        // Children and grandchildren are in scope.
        let child_url = local_url("/base/dir/child");
        assert!(dir_url.is_parent(&child_url));
        assert!(scope.contains(&child_url));
        let child_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(child_url.clone());
        assert!(scope.contains_scope(&child_scope));
        assert!(!child_scope.contains_scope(&scope));
        let grandchild_url = local_url("/base/dir/child/grand");
        assert!(child_url.is_parent(&grandchild_url));
        assert!(scope.contains(&grandchild_url));
        let grandchild_scope = FileSystemAccessWatchScope::get_scope_for_file_watch(grandchild_url);
        assert!(scope.contains_scope(&grandchild_scope));
        assert!(!grandchild_scope.contains_scope(&scope));
    }

    #[test]
    fn all_bucket_file_systems_scope() {
        let scope = FileSystemAccessWatchScope::get_scope_for_all_bucket_file_systems();
        assert!(scope.contains_scope(&scope));

        let dir_url = local_url("/base");
        assert_eq!(dir_url.type_(), FileSystemType::Local);
        assert!(!scope.contains(&dir_url));

        let bucket_url = FileSystemURL::create_for_test_with_key(
            create_from_string_for_testing("https://example.test/"),
            FileSystemType::Temporary,
            &FilePath::from_utf8_unsafe("testing"),
        );
        assert_eq!(bucket_url.type_(), FileSystemType::Temporary);
        assert!(scope.contains(&bucket_url));
    }
}
