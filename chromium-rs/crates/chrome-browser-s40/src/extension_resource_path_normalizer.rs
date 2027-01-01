// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/extension_resource_path_normalizer.{h,cc}`.
//!
//! `base::FilePath` is not in any crate. [`FilePath`] below has the Linux
//! behaviour of the members that this file uses: components are separated by
//! `/`, empty components are dropped, and the bytes are kept as they are.

use std::collections::BTreeSet;

/// The name of the current directory, `.`.
const CURRENT_DIRECTORY: &[u8] = b".";
/// The name of the parent directory, `..`.
const PARENT_DIRECTORY: &[u8] = b"..";

/// A path on Linux, as `base::FilePath` stores it: raw bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilePath(Vec<u8>);

impl FilePath {
    /// Makes a path from raw bytes.
    pub fn new(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }

    /// The raw bytes of the path.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// `FilePath::empty()`.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `FilePath::GetComponents()` on Linux. A leading `/` is the first
    /// component. Empty components, such as those made by `//`, are dropped.
    pub fn components(&self) -> Vec<&[u8]> {
        let mut components = Vec::new();
        if self.0.is_empty() {
            return components;
        }
        if self.0.first() == Some(&b'/') {
            components.push(&self.0[..1]);
        }
        components.extend(self.0.split(|&b| b == b'/').filter(|c| !c.is_empty()));
        components
    }

    /// `FilePath::ReferencesParent()`: true if a component is `..`.
    pub fn references_parent(&self) -> bool {
        self.components().contains(&PARENT_DIRECTORY)
    }

    /// `FilePath::Append(component)` for a relative component on Linux.
    pub fn append(&self, component: &[u8]) -> Self {
        let mut bytes = self.0.clone();
        if bytes.is_empty() {
            bytes.extend_from_slice(component);
        } else {
            if bytes.last() != Some(&b'/') {
                bytes.push(b'/');
            }
            bytes.extend_from_slice(component);
        }
        Self(bytes)
    }
}

/// Normalizes an extension resource relative path: removes `.` components.
/// Returns `None` if the path references its parent, or if it is empty after
/// normalization. The C++ returns false and leaves `result` alone in those
/// cases.
pub fn normalize_extension_resource_path(path: &FilePath) -> Option<FilePath> {
    if path.references_parent() {
        return None;
    }
    let mut result = FilePath::default();
    for component in path.components() {
        if component != CURRENT_DIRECTORY {
            result = result.append(component);
        }
    }
    if result.is_empty() {
        return None;
    }
    Some(result)
}

/// Applies [`normalize_extension_resource_path`] to each path and keeps the
/// results that succeed.
pub fn normalize_extension_resource_paths(paths: &BTreeSet<FilePath>) -> BTreeSet<FilePath> {
    paths
        .iter()
        .filter_map(normalize_extension_resource_path)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> FilePath {
        FilePath::new(text.as_bytes())
    }

    #[test]
    fn normal_path() {
        assert_eq!(
            Some(path("icon.png")),
            normalize_extension_resource_path(&path("icon.png"))
        );
        assert_eq!(
            Some(path("src").append(b"icon.png")),
            normalize_extension_resource_path(&path("src/icon.png"))
        );
    }

    #[test]
    fn references_parent() {
        for text in ["../icon.png", "src/../icon.png", "src/icons/../icon.png"] {
            assert_eq!(
                None,
                normalize_extension_resource_path(&path(text)),
                "{text}"
            );
        }
    }

    #[test]
    fn empty_path() {
        for text in ["", ".", "././"] {
            assert_eq!(
                None,
                normalize_extension_resource_path(&path(text)),
                "{text:?}"
            );
        }
    }

    #[test]
    fn normalization_of_a_set() {
        let original_paths: BTreeSet<FilePath> = [
            "icon.png",
            "src/icon.png",
            "./src/././././icon.png",
            "../",
            "./",
        ]
        .into_iter()
        .map(path)
        .collect();
        let expected_paths: BTreeSet<FilePath> =
            [path("icon.png"), path("src").append(b"icon.png")]
                .into_iter()
                .collect();
        assert_eq!(
            expected_paths,
            normalize_extension_resource_paths(&original_paths)
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_are_kept() {
        let raw = FilePath::new(b"dir/\xff\xfe.png");
        assert_eq!(
            Some(FilePath::new(b"dir/\xff\xfe.png")),
            normalize_extension_resource_path(&raw)
        );
    }

    #[test]
    fn absolute_path_keeps_its_root() {
        assert_eq!(
            Some(path("/a/b")),
            normalize_extension_resource_path(&path("/a/./b"))
        );
    }
}
