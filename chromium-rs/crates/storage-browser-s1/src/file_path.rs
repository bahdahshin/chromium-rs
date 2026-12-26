// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The POSIX behaviour of `base::FilePath` and `base::SafeBaseName`, for the
//! file system code of this crate.
//!
//! `base::FilePath` is not ported in another crate: `std::path::PathBuf`
//! normalizes its input (it drops `.` components and repeated or trailing
//! separators), which the file system paths must not do. So [`FilePath`] keeps
//! the bytes as they are, and the methods do what the POSIX code of
//! `base/files/file_path.cc` does. Only Linux and ChromeOS are ported, so there
//! are no drive letters, and `NormalizePathSeparators` does nothing.
//!
//! The string is a sequence of bytes, as `FilePath::StringType` is on POSIX. The
//! C++ `AsUTF8Unsafe` and `FromUTF8Unsafe` do not check the bytes, and neither
//! does this code.

/// `base::FilePath` on POSIX: a path that is a sequence of bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath {
    path: Vec<u8>,
}

/// `FilePath::IsSeparator`: on POSIX, only `/`.
fn is_separator(byte: u8) -> bool {
    byte == b'/'
}

/// `AreAllSeparators`: true for an empty input, as the C++ does.
fn are_all_separators(input: &[u8]) -> bool {
    input.iter().all(|&byte| is_separator(byte))
}

/// `FilePath::kCurrentDirectory`.
const CURRENT_DIRECTORY: &[u8] = b".";

/// `FilePath::kParentDirectory`.
const PARENT_DIRECTORY: &[u8] = b"..";

impl FilePath {
    /// `FilePath()`: the empty path.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FilePath(string)`: the path with these bytes. The bytes are not
    /// changed.
    pub fn from_bytes(path: Vec<u8>) -> Self {
        Self { path }
    }

    /// `FilePath::FromUTF8Unsafe`: on POSIX, the bytes of the string.
    pub fn from_utf8_unsafe(text: &str) -> Self {
        Self {
            path: text.as_bytes().to_vec(),
        }
    }

    /// `value()`: the bytes of the path.
    pub fn value(&self) -> &[u8] {
        &self.path
    }

    /// `AsUTF8Unsafe()`: on POSIX, the bytes of the path, not checked.
    pub fn as_utf8_unsafe(&self) -> &[u8] {
        &self.path
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.path.is_empty()
    }

    /// `NormalizePathSeparators()`: on POSIX, the path itself.
    pub fn normalize_path_separators(&self) -> FilePath {
        self.clone()
    }

    /// `IsAbsolute()`: whether the path starts with a separator.
    pub fn is_absolute(&self) -> bool {
        self.path.first().is_some_and(|&byte| is_separator(byte))
    }

    /// `IsNetwork()`: whether the path starts with two separators.
    fn is_network(&self) -> bool {
        self.path.len() > 1
            && self.path.first().is_some_and(|&b| is_separator(b))
            && self.path.get(1).is_some_and(|&b| is_separator(b))
    }

    /// `EndsWithSeparator()`.
    pub fn ends_with_separator(&self) -> bool {
        self.path.last().is_some_and(|&byte| is_separator(byte))
    }

    /// `AsEndingWithSeparator()`: the path, with one separator at the end unless
    /// it already has one or is empty.
    pub fn as_ending_with_separator(&self) -> FilePath {
        if self.ends_with_separator() || self.path.is_empty() {
            return self.clone();
        }
        let mut path = self.path.clone();
        path.push(b'/');
        FilePath { path }
    }

    /// `StripTrailingSeparatorsInternal()`, with the POSIX start position. The
    /// first byte is never removed, and at most one root separator is kept.
    fn strip_trailing_separators_internal(&mut self) {
        // On POSIX there is no drive letter, so `FindDriveLetter` returns npos
        // and `start` is `npos + 2`, which is 1.
        let start: usize = 1;
        let mut last_stripped: Option<usize> = None;
        let mut pos = self.path.len();
        while pos > start && self.path.get(pos - 1).is_some_and(|&b| is_separator(b)) {
            // If the string only has two separators and they're at the beginning,
            // don't strip them, unless the string began with more than two
            // separators.
            let first_is_separator = self.path.first().is_some_and(|&b| is_separator(b));
            if pos != start + 1 || last_stripped == Some(start + 2) || !first_is_separator {
                self.path.truncate(pos - 1);
                last_stripped = Some(pos);
            }
            pos -= 1;
        }
    }

    /// `StripTrailingSeparators()`.
    pub fn strip_trailing_separators(&self) -> FilePath {
        let mut new_path = self.clone();
        new_path.strip_trailing_separators_internal();
        new_path
    }

    /// `DirName()`: the path without its last component. A path with no
    /// separator is in the current directory, which is `.`.
    pub fn dir_name(&self) -> FilePath {
        let mut new_path = self.clone();
        new_path.strip_trailing_separators_internal();
        let last_separator = new_path.path.iter().rposition(|&b| is_separator(b));
        match last_separator {
            None => {
                // The path is in the current directory.
                new_path.path = CURRENT_DIRECTORY.to_vec();
            }
            Some(index) => {
                // The path is not in the current directory, so trim the basename.
                new_path.path.truncate(index + 1);
                // Remove any remaining trailing separators.
                new_path.strip_trailing_separators_internal();
            }
        }
        new_path
    }

    /// `BaseName()`: the part after the last separator. The separators at the
    /// end are not part of it. A path that is only one separator is kept.
    pub fn base_name(&self) -> FilePath {
        let mut new_path = self.clone();
        new_path.strip_trailing_separators_internal();
        let last_separator = new_path.path.iter().rposition(|&b| is_separator(b));
        if let Some(index) = last_separator {
            if index + 1 < new_path.path.len() {
                new_path.path.drain(..=index);
            }
        }
        new_path
    }

    /// `Append(component)`. A path that is the current directory is replaced by
    /// the component. A separator is added between the path and the component,
    /// unless the path already ends with one.
    pub fn append(&self, component: &[u8]) -> FilePath {
        // The C++ stops at the first NUL byte of the component.
        let component = match component.iter().position(|&b| b == 0) {
            Some(nul) => component.get(..nul).unwrap_or(component),
            None => component,
        };
        if self.path == CURRENT_DIRECTORY && !component.is_empty() {
            return FilePath {
                path: component.to_vec(),
            };
        }
        let mut new_path = self.strip_trailing_separators();
        if !component.is_empty() && !new_path.path.is_empty() {
            let ends_with_separator = new_path.path.last().is_some_and(|&b| is_separator(b));
            if !ends_with_separator {
                new_path.path.push(b'/');
            }
        }
        new_path.path.extend_from_slice(component);
        new_path
    }

    /// `GetComponents()`: the components of the path, in order. The root `/` is
    /// a component of its own. Empty components and separators are dropped; a
    /// `.` in the middle is kept, as in the C++.
    pub fn get_components(&self) -> Vec<Vec<u8>> {
        let mut ret_val: Vec<Vec<u8>> = Vec::new();
        if self.path.is_empty() {
            return ret_val;
        }
        let mut current = self.clone();
        // Capture path components.
        loop {
            let dir = current.dir_name();
            if current == dir {
                break;
            }
            let base = current.base_name();
            if !are_all_separators(&base.path) {
                ret_val.push(base.path);
            }
            current = dir;
        }
        // Capture the root, if any.
        let base = current.base_name();
        if !base.path.is_empty() && base.path != CURRENT_DIRECTORY {
            ret_val.push(base.path);
        }
        ret_val.reverse();
        ret_val
    }

    /// `ReferencesParent()`: whether a component is `..`.
    pub fn references_parent(&self) -> bool {
        if !self
            .path
            .windows(PARENT_DIRECTORY.len())
            .any(|w| w == PARENT_DIRECTORY)
        {
            return false;
        }
        self.get_components()
            .iter()
            .any(|component| component == PARENT_DIRECTORY)
    }

    /// `IsParent(child)`. The fast path of the C++ is off by default, so this is
    /// the slow path, `AppendRelativePath` without a result.
    pub fn is_parent(&self, child: &FilePath) -> bool {
        self.append_relative_path(child, None)
    }

    /// `AppendRelativePath(child, path)`: true if this path is a parent of
    /// `child`. If `out` is given, the components of `child` that are below this
    /// path are appended to it.
    fn append_relative_path(&self, child: &FilePath, out: Option<&mut FilePath>) -> bool {
        let parent_components = self.get_components();
        let child_components = child.get_components();
        if parent_components.is_empty() || parent_components.len() >= child_components.len() {
            return false;
        }
        let mut parent_index = 0usize;
        let mut child_index = 0usize;
        if let Some(parent_comp) = parent_components.first() {
            if are_all_separators(parent_comp) {
                let child_comp = match child_components.get(child_index) {
                    Some(comp) => comp,
                    None => return false,
                };
                if parent_comp.len() != child_comp.len() || !are_all_separators(child_comp) {
                    return false;
                }
                parent_index += 1;
                child_index += 1;
                if self.is_network() && parent_index < parent_components.len() {
                    let (Some(parent_next), Some(child_next)) = (
                        parent_components.get(parent_index),
                        child_components.get(child_index),
                    ) else {
                        return false;
                    };
                    if !parent_next.eq_ignore_ascii_case(child_next) {
                        return false;
                    }
                    parent_index += 1;
                    child_index += 1;
                }
            }
        }
        while parent_index < parent_components.len() {
            let (Some(parent_comp), Some(child_comp)) = (
                parent_components.get(parent_index),
                child_components.get(child_index),
            ) else {
                return false;
            };
            if parent_comp != child_comp {
                return false;
            }
            parent_index += 1;
            child_index += 1;
        }
        if let Some(path) = out {
            for child_comp in child_components.iter().skip(child_index) {
                *path = path.append(child_comp);
            }
        }
        true
    }
}

/// `base::SafeBaseName`: a file name that is not absolute, does not reference
/// the parent directory and does not end with a separator. It is made with
/// [`SafeBaseName::create`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeBaseName {
    path: FilePath,
}

impl SafeBaseName {
    /// `SafeBaseName::Create(path)`: the base name of `path`, if it is a safe
    /// base name.
    pub fn create(path: &FilePath) -> Option<SafeBaseName> {
        let basename = path.base_name();
        if !basename.is_absolute()
            && !basename.references_parent()
            && !basename.ends_with_separator()
        {
            return Some(SafeBaseName { path: basename });
        }
        None
    }

    /// `SafeBaseName::Create(string)`: the same, for a string.
    pub fn create_from_bytes(path: &[u8]) -> Option<SafeBaseName> {
        Self::create(&FilePath::from_bytes(path.to_vec()))
    }

    /// `path()`: the base name.
    pub fn path(&self) -> &FilePath {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(text: &str) -> FilePath {
        FilePath::from_utf8_unsafe(text)
    }

    #[test]
    fn strip_trailing_separators_keeps_one_root() {
        assert_eq!(fp("a//").strip_trailing_separators(), fp("a"));
        assert_eq!(fp("/a/").strip_trailing_separators(), fp("/a"));
        assert_eq!(fp("//").strip_trailing_separators(), fp("//"));
        assert_eq!(fp("///").strip_trailing_separators(), fp("/"));
        assert_eq!(fp("////").strip_trailing_separators(), fp("/"));
        assert_eq!(fp("/").strip_trailing_separators(), fp("/"));
        assert_eq!(fp("").strip_trailing_separators(), fp(""));
    }

    #[test]
    fn dir_and_base_names() {
        assert_eq!(fp("a/b").dir_name(), fp("a"));
        assert_eq!(fp("a/b").base_name(), fp("b"));
        assert_eq!(fp("b").dir_name(), fp("."));
        assert_eq!(fp("/b").dir_name(), fp("/"));
        assert_eq!(fp("/").base_name(), fp("/"));
        assert_eq!(fp("a/b/").base_name(), fp("b"));
    }

    #[test]
    fn append_adds_one_separator() {
        assert_eq!(fp("a").append(b"b"), fp("a/b"));
        assert_eq!(fp("a/").append(b"b"), fp("a/b"));
        assert_eq!(fp(".").append(b"b"), fp("b"));
        assert_eq!(fp("").append(b"b"), fp("b"));
        assert_eq!(fp("/").append(b"b"), fp("/b"));
        assert_eq!(fp("a").append(b""), fp("a"));
    }

    #[test]
    fn components_include_the_root() {
        assert_eq!(
            fp("/a/b").get_components(),
            vec![b"/".to_vec(), b"a".to_vec(), b"b".to_vec()]
        );
        assert!(fp("").get_components().is_empty());
        assert_eq!(
            fp("a/./b").get_components(),
            vec![b"a".to_vec(), b".".to_vec(), b"b".to_vec()]
        );
    }

    #[test]
    fn parent_relation() {
        assert!(fp("dir").is_parent(&fp("dir/child")));
        assert!(!fp("dir").is_parent(&fp("dir")));
        assert!(!fp("dir").is_parent(&fp("other/child")));
        assert!(!fp("").is_parent(&fp("a")));
    }

    #[test]
    fn references_parent_only_for_a_component() {
        assert!(fp("a/../b").references_parent());
        assert!(!fp("a..b").references_parent());
    }

    #[test]
    fn safe_base_name_rules() {
        assert!(SafeBaseName::create(&fp("file.txt")).is_some());
        assert!(SafeBaseName::create(&fp("/")).is_none());
        assert_eq!(
            SafeBaseName::create(&fp("/abs")).map(|s| s.path().clone()),
            Some(fp("abs"))
        );
        assert!(SafeBaseName::create(&fp("..")).is_none());
        assert_eq!(
            SafeBaseName::create(&fp("dir/x")).map(|s| s.path().clone()),
            Some(fp("x"))
        );
    }
}
