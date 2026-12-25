// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalization of URLs whose path is opaque, such as `about:blank` and
//! `javascript:`: `url/url_canon_pathurl.cc`.
//!
//! The path of such a URL is copied with the lax rules of path URLs. Only the
//! C0 controls and non-ASCII characters are escaped.

use url_4::component::Component;

use crate::canon_internal::append_utf8_escaped_char;
use crate::canon_internal::CanonChar;
use crate::parsed::offset_of;
use crate::parsed::ComponentExt;
use crate::parsed::Parsed;
use crate::url_canon::setup_override_components;
use crate::url_canon::setup_utf16_override_components;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::Replacements;
use crate::url_canon_etc::canonicalize_ref;
use crate::url_canon_etc::canonicalize_scheme;
use crate::url_canon_query::canonicalize_query;

/// True for a character of the C0 control percent-encode set: a control, or
/// anything past `~`.
fn is_in_c0_control_percent_encode_set(ch: u32) -> bool {
    !(0x20..=0x7e).contains(&ch)
}

/// Appends a path, with the path URL escaping. A `separator` of zero adds
/// nothing before the path. A missing path leaves `new_component` invalid.
/// Like `DoCanonicalizePathComponent`.
fn do_canonicalize_path_component<T: CanonChar>(
    source: Option<&[T]>,
    separator: u8,
    output: &mut CanonOutput,
    new_component: &mut Component,
) {
    let Some(source_value) = source else {
        // An empty part.
        new_component.reset();
        return;
    };
    if separator != 0 {
        output.push_back(separator);
    }
    // Copy the path with the lax rules of path URLs: convert to UTF-8, and
    // escape only the C0 control percent-encode set.
    new_component.begin = offset_of(output.length());
    let mut i = 0;
    while i < source_value.len() {
        let uch = source_value.get(i).map_or(0, |unit| unit.code());
        if is_in_c0_control_percent_encode_set(uch) {
            append_utf8_escaped_char(source_value, &mut i, output);
        } else {
            output.push_back(uch as u8);
        }
        i += 1;
    }
    new_component.len = offset_of(output.length()) - new_component.begin;
}

/// Canonicalizes a path URL from `source`. Like `DoCanonicalizePathUrl`.
fn do_canonicalize_path_url<T: CanonChar>(
    source: &Replacements<'_, T>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // The scheme, with its colon.
    let success = canonicalize_scheme(source.maybe_scheme(), output, &mut new_parsed.scheme);

    // A path URL has no authority.
    new_parsed.username.reset();
    new_parsed.password.reset();
    new_parsed.host.reset();
    new_parsed.port.reset();

    // Parsing the path cannot fail, see
    // https://url.spec.whatwg.org/#cannot-be-a-base-url-path-state
    do_canonicalize_path_component(source.maybe_path(), 0, output, &mut new_parsed.path);

    // Like mailto:, the query always uses the default UTF-8 converter.
    canonicalize_query(source.maybe_query(), None, output, &mut new_parsed.query);
    canonicalize_ref(source.maybe_ref(), output, &mut new_parsed.r#ref);
    success
}

/// `CanonicalizePathUrl`: canonicalizes the path URL `spec`, whose components
/// are `parsed`.
pub fn canonicalize_path_url<T: CanonChar>(
    spec: &[T],
    parsed: &Parsed,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    do_canonicalize_path_url(&Replacements::new(spec, parsed), output, new_parsed)
}

/// `CanonicalizePathUrlPath`: appends the path `source` with the path URL
/// escaping, and sets `new_component` to it. A missing path leaves it invalid.
pub fn canonicalize_path_url_path<T: CanonChar>(
    source: Option<&[T]>,
    output: &mut CanonOutput,
    new_component: &mut Component,
) {
    do_canonicalize_path_component(source, 0, output, new_component);
}

/// `ReplacePathUrl` for 8-bit replacements. The base URL `base` has the
/// components `base_parsed`, and `replacements` override some of them.
pub fn replace_path_url<'a>(
    base: &'a [u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'a, u8>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let overridden = setup_override_components(replacements, base, base_parsed);
    do_canonicalize_path_url(&overridden, output, new_parsed)
}

/// `ReplacePathUrl` for UTF-16 replacements. Their text is converted to UTF-8
/// first. As in the C++ code, the result of that conversion is not checked.
pub fn replace_path_url_utf16(
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, u16>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let mut utf8 = CanonOutputT::new_raw(1024);
    let (_setup_ok, overridden) =
        setup_utf16_override_components(replacements, &mut utf8, base, base_parsed);
    do_canonicalize_path_url(&overridden, output, new_parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_url_escapes_only_controls_and_non_ascii() {
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let spec = b"javascript:a b\x01\xc3\xa9";
        let input = Parsed {
            scheme: Component::new(0, 10),
            path: Component::new(11, 6),
            ..Parsed::default()
        };
        assert!(canonicalize_path_url(
            &spec[..],
            &input,
            &mut out,
            &mut parsed
        ));
        assert_eq!(b"javascript:a b%01%C3%A9", out.view());
        assert_eq!(Component::new(0, 10), parsed.scheme);
        assert_eq!(Component::new(11, 12), parsed.path);
        assert!(!parsed.host.is_valid());
    }

    #[test]
    fn path_url_keeps_query_and_ref() {
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let spec = b"data:x?a b#c d";
        let input = Parsed {
            scheme: Component::new(0, 4),
            path: Component::new(5, 1),
            query: Component::new(7, 3),
            r#ref: Component::new(11, 3),
            ..Parsed::default()
        };
        canonicalize_path_url(&spec[..], &input, &mut out, &mut parsed);
        assert_eq!(b"data:x?a%20b#c%20d", out.view());
    }

    #[test]
    fn path_url_path_without_separator() {
        let mut out = CanonOutput::new();
        let mut component = Component::default();
        canonicalize_path_url_path(Some(&b"a\x7f"[..]), &mut out, &mut component);
        assert_eq!(b"a%7F", out.view());
        assert_eq!(Component::new(0, 4), component);
    }

    #[test]
    fn path_url_path_missing_is_invalid() {
        let mut out = CanonOutput::new();
        let mut component = Component::new(0, 3);
        canonicalize_path_url_path::<u8>(None, &mut out, &mut component);
        assert_eq!(Component::default(), component);
        assert_eq!(b"", out.view());
    }

    /// One replacement per component, in the order scheme, username, password,
    /// host, port, path, query and ref. `None` leaves a component alone, `"|"`
    /// clears it, and other text sets it. This is `SetupReplComp` in the C++
    /// test.
    fn replacements_from(texts: [Option<&'static str>; 8]) -> Replacements<'static, u8> {
        let [scheme, username, password, host, port, path, query, fragment] = texts;
        let mut r = Replacements::default();
        if let Some(text) = scheme {
            if text == "|" {
                r.clear_scheme();
            } else {
                r.set_scheme_str(text.as_bytes());
            }
        }
        if let Some(text) = username {
            if text == "|" {
                r.clear_username();
            } else {
                r.set_username_str(text.as_bytes());
            }
        }
        if let Some(text) = password {
            if text == "|" {
                r.clear_password();
            } else {
                r.set_password_str(text.as_bytes());
            }
        }
        if let Some(text) = host {
            if text == "|" {
                r.clear_host();
            } else {
                r.set_host_str(text.as_bytes());
            }
        }
        if let Some(text) = port {
            if text == "|" {
                r.clear_port();
            } else {
                r.set_port_str(text.as_bytes());
            }
        }
        if let Some(text) = path {
            if text == "|" {
                r.clear_path();
            } else {
                r.set_path_str(text.as_bytes());
            }
        }
        if let Some(text) = query {
            if text == "|" {
                r.clear_query();
            } else {
                r.set_query_str(text.as_bytes());
            }
        }
        if let Some(text) = fragment {
            if text == "|" {
                r.clear_ref();
            } else {
                r.set_ref_str(text.as_bytes());
            }
        }
        r
    }

    /// Port of `URLCanonTest.ReplacePathUrl`, for the base `data:foo`.
    #[test]
    fn replace_path_url_cases() {
        let base: &[u8] = b"data:foo";
        let parsed = Parsed {
            scheme: Component::new(0, 4),
            path: Component::new(5, 3),
            ..Parsed::default()
        };
        let none = None;
        let cases: [([Option<&str>; 8], &str); 5] = [
            // Replace everything.
            (
                [
                    Some("javascript"),
                    none,
                    none,
                    none,
                    none,
                    Some("alert('foo?');"),
                    none,
                    none,
                ],
                "javascript:alert('foo?');",
            ),
            // Replace nothing.
            ([none; 8], "data:foo"),
            // Replace the scheme only.
            (
                [Some("javascript"), none, none, none, none, none, none, none],
                "javascript:foo",
            ),
            // Replace the path only.
            (
                [none, none, none, none, none, Some("bar"), none, none],
                "data:bar",
            ),
            // Clear the path.
            (
                [none, none, none, none, none, Some("|"), none, none],
                "data:",
            ),
        ];
        for (texts, expected) in cases {
            let r = replacements_from(texts);
            let mut out = CanonOutput::new();
            let mut new_parsed = Parsed::default();
            replace_path_url(base, &parsed, &r, &mut out, &mut new_parsed);
            assert_eq!(expected.as_bytes(), out.view(), "case {expected}");
        }
    }
}
