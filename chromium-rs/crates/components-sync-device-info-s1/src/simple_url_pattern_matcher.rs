// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/url_pattern/simple_url_pattern_matcher.cc` that
//! needs neither `liburlpattern` nor `re2`. The rest of the file is not
//! ported: see the crate documentation.

/// `IsAbsolutePathname`: whether a pathname pattern starts with a slash.
///
/// Escaped slashes (`\/`) and slashes in an explicit group (`{/`) count as
/// leading slashes too, as in C++. A slash inside a custom regexp group does
/// not.
pub fn is_absolute_pathname(pathname: &str) -> bool {
    match pathname.as_bytes() {
        [] => false,
        [b'/', ..] => true,
        [b'\\' | b'{', b'/', ..] => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_pathname_is_not_absolute() {
        assert!(!is_absolute_pathname(""));
    }

    #[test]
    fn leading_slash_is_absolute() {
        assert!(is_absolute_pathname("/"));
        assert!(is_absolute_pathname("/foo"));
    }

    #[test]
    fn escaped_or_grouped_slash_is_absolute() {
        assert!(is_absolute_pathname("\\/foo"));
        assert!(is_absolute_pathname("{/foo}"));
    }

    #[test]
    fn relative_pathnames_are_not_absolute() {
        assert!(!is_absolute_pathname("foo"));
        assert!(!is_absolute_pathname("foo/"));
        assert!(!is_absolute_pathname("\\"));
        assert!(!is_absolute_pathname("{"));
        assert!(!is_absolute_pathname("\\foo"));
        assert!(!is_absolute_pathname("{foo}"));
    }
}
