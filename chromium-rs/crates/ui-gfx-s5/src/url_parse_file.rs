// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `url/url_parse_file.cc`: parsing of file URLs.
//!
//! The parser of the scheme and of the path, `ExtractScheme` and
//! `ParsePathInternal`, is in `url/third_party/mozilla/url_parse.cc`, which is
//! not in any crate yet. So the functions take them from the caller, through
//! [`ParseDeps`]. The Windows branches are not ported, as Linux and ChromeOS
//! do not use them.

use url_4::component::Component;
use url_4::url_parse_internal::{
    count_consecutive_slashes_or_backslashes, is_slash_or_backslash, trim_url,
};
use url_s1::canon_internal::CanonChar;
use url_s1::parsed::Parsed;

/// The parser functions of `url_parse.cc` that file URL parsing calls.
pub trait ParseDeps {
    /// `ExtractScheme`: sets `scheme` to the scheme of `spec`, and returns
    /// whether there is one.
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool;

    /// `ParsePathInternal`: splits the part of `spec` at `path` into the path,
    /// the query and the reference.
    fn parse_path_internal<T: CanonChar>(
        &self,
        spec: &[T],
        path: Component,
        out_path: &mut Component,
        out_query: &mut Component,
        out_ref: &mut Component,
    );
}

/// Converts an offset or a length to the `int` of a `Component`.
fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// `MakeRange`: the component from `begin` to `end`.
fn make_range(begin: usize, end: usize) -> Component {
    Component::new(to_i32(begin), to_i32(end.saturating_sub(begin)))
}

/// `FindNextSlash`: the index of the first slash or backslash at or after
/// `begin_index`, or the length of `spec`.
fn find_next_slash<T: CanonChar>(spec: &[T], begin_index: usize) -> usize {
    let mut idx = begin_index;
    while let Some(&unit) = spec.get(idx) {
        if is_slash_or_backslash(unit) {
            break;
        }
        idx += 1;
    }
    idx
}

/// `DoParseUnc`: parses a file URL whose host is the text after the slashes,
/// as in `file://host/path`.
fn do_parse_unc<T: CanonChar, D: ParseDeps>(
    deps: &D,
    url: &[T],
    after_slashes: usize,
    parsed: &mut Parsed,
) {
    let url_len = url.len();
    // Everything up until the first slash (or the end) is the host name. For
    // example, "file://foo/bar.txt" has the host "foo" and the path "/bar.txt".
    let next_slash = find_next_slash(url, after_slashes);
    if after_slashes < next_slash {
        parsed.host = make_range(after_slashes, next_slash);
    } else {
        parsed.host = Component::default();
    }
    if next_slash < url_len {
        deps.parse_path_internal(
            url,
            make_range(next_slash, url_len),
            &mut parsed.path,
            &mut parsed.query,
            &mut parsed.r#ref,
        );
    } else {
        parsed.path = Component::default();
    }
}

/// `DoParseLocalFile`: parses a file URL whose path begins at `path_begin`,
/// and which has no host.
fn do_parse_local_file<T: CanonChar, D: ParseDeps>(
    deps: &D,
    url: &[T],
    path_begin: usize,
    parsed: &mut Parsed,
) {
    parsed.host = Component::default();
    deps.parse_path_internal(
        url,
        make_range(path_begin, url.len()),
        &mut parsed.path,
        &mut parsed.query,
        &mut parsed.r#ref,
    );
}

/// `DoParseFileUrl`: parses the file URL `url`.
fn do_parse_file_url<T: CanonChar, D: ParseDeps>(deps: &D, url: &[T]) -> Parsed {
    // Strip leading and trailing spaces and control characters.
    let (begin, end) = trim_url(url, true);
    let url = url.get(..end).unwrap_or(url);

    // Find the scheme, if any.
    let mut num_slashes = count_consecutive_slashes_or_backslashes(url, begin);
    let mut parsed = Parsed::default();

    // ExtractScheme does not understand file names with colons in them, in
    // which case it returns the text up to the colon as the scheme. So "/foo.c:5"
    // is a file, but "foo.c:5" has the scheme "foo.c:".
    let after_scheme = if num_slashes == 0
        && deps.extract_scheme(url.get(begin..).unwrap_or(&[]), &mut parsed.scheme)
    {
        // Offset the results, since ExtractScheme was given a substring.
        parsed.scheme.begin = parsed.scheme.begin.saturating_add(to_i32(begin));
        usize::try_from(parsed.scheme.end())
            .unwrap_or(0)
            .saturating_add(1)
    } else {
        // No scheme found.
        parsed.scheme = Component::default();
        begin
    };

    // Empty specs, which contain only whitespace or control characters, or only
    // the scheme (as in "file:"), have no path.
    if after_scheme == url.len() {
        return parsed;
    }

    num_slashes = count_consecutive_slashes_or_backslashes(url, after_scheme);
    let after_slashes = after_scheme + num_slashes;

    // A file URL with exactly two slashes has a host component.
    if num_slashes == 2 {
        do_parse_unc(deps, url, after_slashes, &mut parsed);
        return parsed;
    }

    // The common case: the full path follows the scheme (modulo slashes), as in
    // "file://c:/foo". Everything from there to the end is the path. Empty hosts
    // have length 0 rather than invalid. The last slash is part of the path if
    // there is one.
    let path_begin = if num_slashes > 0 {
        after_scheme + num_slashes - 1
    } else {
        after_scheme
    };
    do_parse_local_file(deps, url, path_begin, &mut parsed);
    parsed
}

/// `ParseFileUrl`: parses the file URL `url`, which is narrow or UTF-16 text.
pub fn parse_file_url<T: CanonChar, D: ParseDeps>(deps: &D, url: &[T]) -> Parsed {
    do_parse_file_url(deps, url)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scheme is the text before the first colon, if there is no slash before
    /// it. The path is everything up to a query or a reference.
    struct TestDeps;

    impl ParseDeps for TestDeps {
        fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
            let Some(colon) = spec.iter().position(|&c| c.code() == u32::from(b':')) else {
                return false;
            };
            let has_slash = spec[..colon].iter().any(|&c| c.code() == u32::from(b'/'));
            if has_slash {
                return false;
            }
            *scheme = Component::new(0, to_i32(colon));
            true
        }

        fn parse_path_internal<T: CanonChar>(
            &self,
            spec: &[T],
            path: Component,
            out_path: &mut Component,
            out_query: &mut Component,
            out_ref: &mut Component,
        ) {
            let begin = usize::try_from(path.begin).unwrap_or(0);
            let end = usize::try_from(path.end()).unwrap_or(0);
            let text = spec.get(begin..end).unwrap_or(&[]);
            let stop = text
                .iter()
                .position(|&c| c.code() == u32::from(b'?') || c.code() == u32::from(b'#'))
                .unwrap_or(text.len());
            *out_path = make_range(begin, begin + stop);
            *out_query = Component::default();
            *out_ref = Component::default();
        }
    }

    #[test]
    fn local_file_url_has_no_host() {
        let parsed = parse_file_url(&TestDeps, b"file:///tmp/a.txt");
        assert_eq!(parsed.scheme, Component::new(0, 4));
        assert!(!parsed.host.is_valid());
        assert_eq!(parsed.path, Component::new(7, 10));
    }

    #[test]
    fn file_url_with_two_slashes_has_a_host() {
        let parsed = parse_file_url(&TestDeps, b"file://host/x");
        assert_eq!(parsed.host, Component::new(7, 4));
        assert_eq!(parsed.path, Component::new(11, 2));
    }

    #[test]
    fn path_without_scheme_is_a_local_file() {
        let parsed = parse_file_url(&TestDeps, b"/foo");
        assert!(!parsed.scheme.is_valid());
        assert!(!parsed.host.is_valid());
        assert_eq!(parsed.path, Component::new(0, 4));
    }

    #[test]
    fn utf16_input_gives_the_same_components() {
        let text: Vec<u16> = "file:///tmp/a.txt".encode_utf16().collect();
        let parsed = parse_file_url(&TestDeps, &text);
        assert_eq!(parsed.path, Component::new(7, 10));
    }
}
