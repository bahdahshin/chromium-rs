// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the path validation of
//! `chromeos/ash/components/trash_service/trash_service_impl.h` and
//! `trash_service_impl.cc`.
//!
//! Only `ValidateAndCreateRestorePath` is ported here. The rest of the file is
//! not ported. `ParseTrashInfoFile` needs the deletion date, which comes from
//! `base::Time::FromUTCString`, NSPR's `PR_ParseTimeString`, a lenient parser
//! that no crate has. The `TrashServiceImpl` class and its Mojo receiver set
//! are not ported, since the class calls `ParseTrashInfoFile`.

use chromium_base::escape::{unescape_binary_url_component, unescape_rule};

/// `PATH_MAX` on Linux.
const PATH_MAX: usize = 4096;
/// `NAME_MAX` on Linux.
const NAME_MAX: usize = 255;
/// The token that starts the `Path=` line of a `.trashinfo` file.
const PATH_TOKEN: &[u8] = b"Path=";

/// `ValidateAndCreateRestorePath`: extracts and validates the path from a line
/// of the `.trashinfo` file. Returns `None` where the C++ returns an empty path.
///
/// `line` must not end with a newline; the caller strips it.
pub fn validate_and_create_restore_path(line: &[u8]) -> Option<String> {
    debug_assert!(!line.ends_with(b"\n"));

    let Some(escaped) = line.strip_prefix(PATH_TOKEN) else {
        // The C++ logs "Line does not start with 'Path='".
        return None;
    };

    let unescaped = unescape_binary_url_component(escaped, unescape_rule::NORMAL);
    if unescaped.len() >= PATH_MAX {
        // The C++ logs "Extracted path is too long".
        return None;
    }
    if unescaped.contains(&0) {
        // The C++ logs "Extracted path contains a NUL byte".
        return None;
    }
    // The C++ `base::IsStringUTF8` check.
    if !chromium_base::strings::is_string_utf8(&unescaped) {
        return None;
    }
    let path = String::from_utf8(unescaped).ok()?;

    let components = path_components(&path);
    // The first part should be "/".
    let (first, rest) = components.split_first()?;
    if *first != "/" {
        // The C++ logs "Extracted path is not absolute".
        return None;
    }
    // Only the root is left when the path is just "/".
    if rest.is_empty() {
        return None;
    }
    // Validate each remaining part.
    for part in rest {
        if *part == "." || *part == ".." || part.len() > NAME_MAX {
            return None;
        }
    }
    Some(path)
}

/// The components of a POSIX path, as `base::FilePath::GetComponents` gives
/// them: a leading "/" for an absolute path, then the names between the
/// separators, with repeated separators ignored.
fn path_components(path: &str) -> Vec<&str> {
    let mut components = Vec::new();
    if path.starts_with('/') {
        components.push("/");
    }
    components.extend(path.split('/').filter(|part| !part.is_empty()));
    components
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_an_absolute_path() {
        assert_eq!(
            validate_and_create_restore_path(b"Path=/foo/bar.txt"),
            Some("/foo/bar.txt".to_string())
        );
    }

    #[test]
    fn unescapes_percent_encoded_bytes() {
        assert_eq!(
            validate_and_create_restore_path(b"Path=/a%20b/c"),
            Some("/a b/c".to_string())
        );
    }

    #[test]
    fn rejects_a_missing_prefix() {
        assert_eq!(validate_and_create_restore_path(b"/foo/bar.txt"), None);
    }

    #[test]
    fn rejects_a_relative_path() {
        assert_eq!(validate_and_create_restore_path(b"Path=foo/bar.txt"), None);
    }

    #[test]
    fn rejects_the_root_alone() {
        assert_eq!(validate_and_create_restore_path(b"Path=/"), None);
    }

    #[test]
    fn rejects_dot_components() {
        assert_eq!(validate_and_create_restore_path(b"Path=/a/../b"), None);
        assert_eq!(validate_and_create_restore_path(b"Path=/a/./b"), None);
    }

    #[test]
    fn rejects_a_nul_byte() {
        assert_eq!(validate_and_create_restore_path(b"Path=/a%00b"), None);
    }

    #[test]
    fn rejects_invalid_utf8() {
        assert_eq!(validate_and_create_restore_path(b"Path=/a%FF"), None);
        // The noncharacter U+FFFF.
        assert_eq!(validate_and_create_restore_path(b"Path=/a%EF%BF%BF"), None);
    }

    #[test]
    fn rejects_a_component_longer_than_name_max() {
        let mut line = b"Path=/".to_vec();
        line.extend(std::iter::repeat_n(b'a', NAME_MAX + 1));
        assert_eq!(validate_and_create_restore_path(&line), None);
    }

    #[test]
    fn ignores_repeated_separators_when_splitting() {
        assert_eq!(path_components("//a///b/"), vec!["/", "a", "b"]);
    }
}
