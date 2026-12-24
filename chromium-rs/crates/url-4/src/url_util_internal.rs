// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Scheme comparison from `url/url_util_internal.h`.

use crate::component::Component;
use crate::url_parse_internal::UrlUnit;

/// Compares the text of `component` in `spec` with `compare_to`, ignoring
/// ASCII case.
///
/// An empty component matches only an empty `compare_to`. The C++ code tests
/// `compare_to[0] == 0`. A component whose range is outside `spec` does not
/// match.
pub fn compare_scheme_component<T: UrlUnit>(
    spec: &[T],
    component: &Component,
    compare_to: &str,
) -> bool {
    if component.is_empty() {
        return compare_to.is_empty();
    }
    match component.as_view_on(spec) {
        Some(view) => equals_ignore_ascii_case(view, compare_to.as_bytes()),
        None => false,
    }
}

fn to_ascii_lower(code: u32) -> u32 {
    if (u32::from(b'A')..=u32::from(b'Z')).contains(&code) {
        code + 32
    } else {
        code
    }
}

/// Like `base::EqualsCaseInsensitiveASCII`. Only A-Z are folded. Other code
/// units must match exactly.
fn equals_ignore_ascii_case<T: UrlUnit>(view: &[T], other: &[u8]) -> bool {
    view.len() == other.len()
        && view
            .iter()
            .zip(other)
            .all(|(&a, &b)| to_ascii_lower(a.code()) == to_ascii_lower(u32::from(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ignoring_ascii_case() {
        let spec = b"xHTTPSx";
        let component = Component::new(1, 5);
        assert!(compare_scheme_component(spec, &component, "https"));
        assert!(!compare_scheme_component(spec, &component, "http"));
    }

    #[test]
    fn empty_component_matches_only_empty_string() {
        let spec = b"abc";
        assert!(compare_scheme_component(spec, &Component::new(0, 0), ""));
        assert!(!compare_scheme_component(spec, &Component::new(0, 0), "a"));
        assert!(compare_scheme_component(spec, &Component::default(), ""));
    }

    #[test]
    fn non_ascii_units_do_not_fold() {
        let spec: Vec<u16> = "\u{c9}".encode_utf16().collect();
        // U+00C9 is not ASCII, so it does not equal 'e' ignoring case.
        assert!(!compare_scheme_component(&spec, &Component::new(0, 1), "e"));
    }
}
