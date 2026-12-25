// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/object_path.h` and `dbus/object_path.cc`.

use std::fmt;

/// A D-Bus object path, kept apart from plain strings.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectPath {
    value: String,
}

impl ObjectPath {
    /// Creates an object path with the given value. The value is not checked;
    /// use [`ObjectPath::is_valid`].
    pub fn new(value: &str) -> Self {
        Self {
            value: value.to_string(),
        }
    }

    /// Returns the value of the path.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Returns true if the value is a valid object path.
    pub fn is_valid(&self) -> bool {
        is_valid_object_path(&self.value)
    }
}

/// Writes the value of the path, as `PrintTo` does for gtest output.
pub fn print_to(path: &ObjectPath, out: &mut impl fmt::Write) -> fmt::Result {
    out.write_str(path.value())
}

/// Returns true if `value` is a valid D-Bus object path.
///
/// This is the port of `IsValidObjectPath()` in `dbus/string_util.cc`, which is
/// not in this slice. It is kept private here so that [`ObjectPath::is_valid`]
/// works.
fn is_valid_object_path(value: &str) -> bool {
    // A valid object path begins with '/'.
    if !value.starts_with('/') {
        return false;
    }
    // Elements are pieces delimited by '/'. For instance, "org", "chromium",
    // "Foo" are elements of "/org/chromium/Foo".
    let mut element_length = 0usize;
    for c in value.bytes().skip(1) {
        if c == b'/' {
            // No element may be the empty string.
            if element_length == 0 {
                return false;
            }
            element_length = 0;
        } else {
            // Each element must only contain "[A-Z][a-z][0-9]_".
            let is_valid_character =
                c.is_ascii_uppercase() || c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_';
            if !is_valid_character {
                return false;
            }
            element_length += 1;
        }
    }
    // A trailing '/' character is not allowed unless the path is the root path.
    if value.len() > 1 && value.ends_with('/') {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validity() {
        // The inputs of `dbus/string_util_unittest.cc`, `IsValidObjectPath`.
        for valid in ["/", "/foo/bar", "/hoge_fuga/piyo123", "/org/chromium/Foo"] {
            assert!(ObjectPath::new(valid).is_valid(), "{valid}");
        }
        for invalid in [
            "",
            "//",
            "/foo//bar",
            "/foo///bar",
            "/foo/",
            "/foo/bar/",
            "foo/bar",
            "/foo.bar",
            "/foo/*",
            "/foo/bar(1)",
            "org",
            "/a-b",
        ] {
            assert!(!ObjectPath::new(invalid).is_valid(), "{invalid}");
        }
    }

    #[test]
    fn ordering_follows_the_string() {
        assert!(ObjectPath::new("/a") < ObjectPath::new("/b"));
        assert_eq!(ObjectPath::new("/a"), ObjectPath::new("/a"));
    }

    #[test]
    fn print_to_writes_the_value() {
        let mut out = String::new();
        assert!(print_to(&ObjectPath::new("/x/y"), &mut out).is_ok());
        assert_eq!(out, "/x/y");
    }
}
