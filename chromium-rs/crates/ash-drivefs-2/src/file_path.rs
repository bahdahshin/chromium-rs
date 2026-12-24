// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A slash-separated path, standing in for `base::FilePath` on Chrome OS.

/// A path such as `/root/My file.txt`. Components are separated by `/`. Empty
/// components are ignored when comparing paths, as in `base::FilePath`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl FilePath {
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    /// The text of the path, as `FilePath::value()` returns it.
    pub fn value(&self) -> &str {
        &self.0
    }

    /// `FilePath::AppendASCII`: adds one component, with a separator only when
    /// the path does not already end in one.
    pub fn append_ascii(&self, component: &str) -> Self {
        if self.0.ends_with('/') {
            Self(format!("{}{}", self.0, component))
        } else {
            Self(format!("{}/{}", self.0, component))
        }
    }

    /// `FilePath::IsParent`: whether `child` lies strictly below this path,
    /// at any depth. A path is not its own parent.
    pub fn is_parent(&self, child: &FilePath) -> bool {
        let parent = components(&self.0);
        let child = components(&child.0);
        child.len() > parent.len() && child.starts_with(&parent)
    }

    /// `FilePath::AppendRelativePath`: when `child` lies strictly below this
    /// path, appends the part of `child` after this path to `out` and returns
    /// true. Otherwise returns false and leaves `out` alone.
    pub fn append_relative_path(&self, child: &FilePath, out: &mut FilePath) -> bool {
        if !self.is_parent(child) {
            return false;
        }
        let parent_len = components(&self.0).len();
        let mut result = out.clone();
        for component in components(&child.0).into_iter().skip(parent_len) {
            result = result.append_ascii(component);
        }
        *out = result;
        true
    }
}

/// Splits a path into its non-empty components.
fn components(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_parent_is_strict_and_component_based() {
        let root = FilePath::new("/root");
        assert!(root.is_parent(&FilePath::new("/root/a")));
        assert!(root.is_parent(&FilePath::new("/root/a/b")));
        assert!(!root.is_parent(&FilePath::new("/root")));
        assert!(!root.is_parent(&FilePath::new("/rootx/a")));
        assert!(FilePath::new("/").is_parent(&FilePath::new("/root")));
    }

    #[test]
    fn append_relative_path_appends_to_out() {
        let mount = FilePath::new("/media/drive");
        let mut out = FilePath::new("/");
        assert!(mount.append_relative_path(&FilePath::new("/media/drive/a/b"), &mut out));
        assert_eq!(out.value(), "/a/b");
        let mut out = FilePath::new("/");
        assert!(!mount.append_relative_path(&FilePath::new("/elsewhere"), &mut out));
        assert_eq!(out.value(), "/");
    }
}
