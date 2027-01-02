// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/download_protection/path_sanitizer.{h,cc}`.
//!
//! The C++ class reads the home directory with `base::PathService::Get(DIR_HOME)`
//! in its constructor. Here the caller passes that directory to [`PathSanitizer::new`],
//! and [`PathSanitizer::from_environment`] reads it from the environment.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Replaces the home directory at the start of a path with `~`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSanitizer {
    home_path: PathBuf,
}

impl PathSanitizer {
    /// Creates a sanitizer for the home directory `home_directory`.
    pub fn new(home_directory: PathBuf) -> Self {
        Self {
            home_path: home_directory,
        }
    }

    /// Creates a sanitizer for the home directory of the environment.
    ///
    /// Returns `None` where the C++ constructor hits `NOTREACHED()`, that is,
    /// when the home directory cannot be found.
    pub fn from_environment() -> Option<Self> {
        let home = std::env::home_dir()?;
        Some(Self::new(home))
    }

    /// Returns the home directory.
    pub fn get_home_directory(&self) -> &Path {
        &self.home_path
    }

    /// Replaces `file_path` with `~/<rest>` if it is inside the home directory.
    /// Paths outside the home directory, and the home directory itself, are not
    /// changed.
    pub fn strip_home_directory(&self, file_path: &mut PathBuf) {
        let mut sanitized_path = PathBuf::from("~");
        // `file_path` is overwritten only if a relative path is found.
        if append_relative_path(&self.home_path, file_path, &mut sanitized_path) {
            *file_path = sanitized_path;
        }
    }
}

/// The components of a path, as `base::FilePath::GetComponents` gives them for
/// a path on POSIX: the root is `/`, and separators in the middle are dropped.
fn components(path: &Path) -> Vec<OsString> {
    path.components()
        .filter_map(|component| match component {
            Component::Prefix(_) => None,
            Component::RootDir => Some(OsString::from("/")),
            Component::CurDir => Some(OsString::from(".")),
            Component::ParentDir => Some(OsString::from("..")),
            Component::Normal(name) => Some(name.to_os_string()),
        })
        .collect()
}

/// Port of `base::FilePath::AppendRelativePath`. If `child` is strictly below
/// `parent`, appends the components of `child` that follow `parent` to `path`
/// and returns true. Otherwise returns false and leaves `path` unchanged.
fn append_relative_path(parent: &Path, child: &Path, path: &mut PathBuf) -> bool {
    let parent_components = components(parent);
    let child_components = components(child);

    if parent_components.is_empty() || parent_components.len() >= child_components.len() {
        return false;
    }

    // Component-wise comparison, with the root compared as a component.
    let parent_matches = parent_components
        .iter()
        .zip(child_components.iter())
        .all(|(parent_comp, child_comp)| parent_comp == child_comp);
    if !parent_matches {
        return false;
    }
    let mut extended = path.clone();
    for component in child_components.iter().skip(parent_components.len()) {
        extended.push(component);
    }
    *path = extended;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_directory() -> PathBuf {
        PathBuf::from("/")
    }

    #[test]
    fn home_directory_is_not_empty() {
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        assert!(!path_sanitizer.get_home_directory().as_os_str().is_empty());
        // The environment may not have a home directory. If it has one, it is not empty.
        if let Some(from_env) = PathSanitizer::from_environment() {
            assert!(!from_env.get_home_directory().as_os_str().is_empty());
        }
    }

    #[test]
    fn dont_strip_home_directory_test() {
        // A path that is not in the home directory is not changed.
        let mut path = root_directory().join("not_in_home_directory.ext");
        let path_expected = path.clone();
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        path_sanitizer.strip_home_directory(&mut path);
        assert_eq!(path.as_os_str(), path_expected.as_os_str());
    }

    #[test]
    fn do_strip_home_directory_test() {
        // A path in the home directory is replaced with "~".
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        let mut path = path_sanitizer
            .get_home_directory()
            .join("in_home_directory.ext");
        let path_expected = PathBuf::from("~").join("in_home_directory.ext");
        path_sanitizer.strip_home_directory(&mut path);
        assert_eq!(path.as_os_str(), path_expected.as_os_str());
    }

    #[test]
    fn home_directory_itself_is_not_changed() {
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        let mut path = PathBuf::from("/home/user");
        path_sanitizer.strip_home_directory(&mut path);
        assert_eq!(path, PathBuf::from("/home/user"));
    }

    #[test]
    fn sibling_with_same_prefix_is_not_changed() {
        // "/home/username" is not below "/home/user".
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        let mut path = PathBuf::from("/home/username/file.ext");
        path_sanitizer.strip_home_directory(&mut path);
        assert_eq!(path, PathBuf::from("/home/username/file.ext"));
    }

    #[test]
    fn nested_path_keeps_all_components() {
        let path_sanitizer = PathSanitizer::new(PathBuf::from("/home/user"));
        let mut path = PathBuf::from("/home/user/Downloads/a/b.zip");
        path_sanitizer.strip_home_directory(&mut path);
        assert_eq!(path, PathBuf::from("~/Downloads/a/b.zip"));
    }
}
