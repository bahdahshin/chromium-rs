// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::FilePath` that the Skottie resource map uses, for POSIX
//! systems. `base::FilePath` is not in `chromium-base`.

/// `base::FilePath`: a path that is stored as text.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

/// The separator on POSIX systems.
const SEPARATOR: char = '/';

impl FilePath {
    /// `FilePath(path)`.
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    /// `FromASCII`. On POSIX systems this is the same text.
    pub fn from_ascii(ascii: &str) -> Self {
        debug_assert!(ascii.is_ascii(), "FromASCII needs ASCII");
        Self(ascii.to_owned())
    }

    /// `value()`: the path text.
    pub fn value(&self) -> &str {
        &self.0
    }

    /// `IsAbsolute()`: true if the path starts with a separator.
    pub fn is_absolute(&self) -> bool {
        self.0.starts_with(SEPARATOR)
    }

    /// `Append(component)`: appends a relative component, with one separator
    /// between the two parts. The component must not be absolute.
    pub fn append(&self, component: &FilePath) -> FilePath {
        // Stop at the first NUL, as C++ does.
        let appended = component.0.split('\0').next().unwrap_or_default();
        debug_assert!(
            !appended.starts_with(SEPARATOR),
            "Append needs a relative path"
        );
        if self.0 == "." && !appended.is_empty() {
            return FilePath(appended.to_owned());
        }
        // Remove the trailing separators. The root stays.
        let trimmed = self.0.trim_end_matches(SEPARATOR);
        let base = if trimmed.is_empty() && !self.0.is_empty() {
            "/"
        } else {
            trimmed
        };
        let mut path = base.to_owned();
        if !appended.is_empty() && !path.is_empty() && !path.ends_with(SEPARATOR) {
            path.push(SEPARATOR);
        }
        path.push_str(appended);
        FilePath(path)
    }

    /// `NormalizePathSeparators()`. POSIX paths have only one separator, so the
    /// path is unchanged.
    pub fn normalize_path_separators(&self) -> FilePath {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_joins_with_one_separator() {
        let base = FilePath::from_ascii("test-resource-path-1");
        let name = FilePath::from_ascii("test-resource-name-1");
        assert_eq!(
            base.append(&name).value(),
            "test-resource-path-1/test-resource-name-1"
        );
        assert!(!base.is_absolute());
        assert!(FilePath::from_ascii("/a").is_absolute());
        assert_eq!(
            FilePath::from_ascii(".").append(&name).value(),
            "test-resource-name-1"
        );
        assert_eq!(
            FilePath::from_ascii("a/").append(&name).value(),
            "a/test-resource-name-1"
        );
        assert_eq!(
            FilePath::from_ascii("").append(&name).value(),
            "test-resource-name-1"
        );
        assert_eq!(
            FilePath::from_ascii("/").append(&name).value(),
            "/test-resource-name-1"
        );
    }
}
