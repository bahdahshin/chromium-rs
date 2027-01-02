// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/string_util.cc`.

/// Returns true if the specified string is a valid object path.
///
/// This implementation is based upon D-Bus Specification Version 0.19.
pub fn is_valid_object_path(value: &[u8]) -> bool {
    // A valid object path begins with '/'.
    let Some((first, rest)) = value.split_first() else {
        return false;
    };
    if *first != b'/' {
        return false;
    }

    // Elements are pieces delimited by '/'. For instance, "org", "chromium",
    // "Foo" are elements of "/org/chromium/Foo".
    let mut element_empty = true;
    for &c in rest {
        if c == b'/' {
            // No element may be the empty string.
            if element_empty {
                return false;
            }
            element_empty = true;
        } else {
            // Each element must only contain "[A-Z][a-z][0-9]_".
            let is_valid_character = c.is_ascii_alphanumeric() || c == b'_';
            if !is_valid_character {
                return false;
            }
            element_empty = false;
        }
    }

    // A trailing '/' character is not allowed unless the path is the root path.
    !(value.len() > 1 && value.last() == Some(&b'/'))
}

#[cfg(test)]
mod tests {
    use super::is_valid_object_path;

    #[test]
    fn is_valid_object_path_cases() {
        assert!(is_valid_object_path(b"/"));
        assert!(is_valid_object_path(b"/foo/bar"));
        assert!(is_valid_object_path(b"/hoge_fuga/piyo123"));
        // Empty string.
        assert!(!is_valid_object_path(b""));
        // Empty element.
        assert!(!is_valid_object_path(b"//"));
        assert!(!is_valid_object_path(b"/foo//bar"));
        assert!(!is_valid_object_path(b"/foo///bar"));
        // Trailing '/'.
        assert!(!is_valid_object_path(b"/foo/"));
        assert!(!is_valid_object_path(b"/foo/bar/"));
        // Not beginning with '/'.
        assert!(!is_valid_object_path(b"foo/bar"));
        // Invalid characters.
        assert!(!is_valid_object_path(b"/foo.bar"));
        assert!(!is_valid_object_path(b"/foo/*"));
        assert!(!is_valid_object_path(b"/foo/bar(1)"));
    }
}
