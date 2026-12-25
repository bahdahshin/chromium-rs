// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalization of `mailto:` URLs: `url/url_canon_mailtourl.cc`.
//!
//! A mailto URL keeps only its scheme, path and query. The path is copied with
//! the lax path URL rules, escaping quotes, angle brackets, backticks, braces,
//! pipes, spaces, controls and non-ASCII characters.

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
use crate::url_canon_query::canonicalize_query;

/// True for a character of a mailbox path that must be escaped: spaces and
/// controls, non-ASCII, `"`, `<`, `>`, backtick, `{`, `|` and `}`.
fn should_encode_mailbox_character(uch: u32) -> bool {
    !(0x21..=0x7e).contains(&uch)
        || uch == 0x22
        || uch == 0x3c
        || uch == 0x3e
        || uch == 0x60
        || uch == 0x7b
        || uch == 0x7c
        || uch == 0x7d
}

/// Canonicalizes a mailto URL from `source`. Like `DoCanonicalizeMailtoUrl`.
fn do_canonicalize_mailto_url<T: CanonChar>(
    source: &Replacements<'_, T>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // A mailto URL uses only the scheme, path and query.
    new_parsed.username = Component::default();
    new_parsed.password = Component::default();
    new_parsed.host = Component::default();
    new_parsed.port = Component::default();
    new_parsed.r#ref = Component::default();

    // The scheme is known, so it is written without the general scheme code.
    new_parsed.scheme.begin = offset_of(output.length());
    output.append(b"mailto:");
    new_parsed.scheme.len = 6;

    let mut success = true;

    // Path
    if source.components().path.is_valid() {
        new_parsed.path.begin = offset_of(output.length());
        // Copy the path with the path URL rules, escaping non-ASCII and the
        // characters listed above. Most ASCII is left alone.
        let path_view = source.maybe_path().unwrap_or(&[]);
        let mut i = 0;
        while i < path_view.len() {
            let uch = path_view.get(i).map_or(0, |unit| unit.code());
            if should_encode_mailbox_character(uch) {
                success &= append_utf8_escaped_char(path_view, &mut i, output);
            } else {
                output.push_back(uch as u8);
            }
            i += 1;
        }
        new_parsed.path.len = offset_of(output.length()) - new_parsed.path.begin;
    } else {
        // No path at all.
        new_parsed.path.reset();
    }

    // Query: always the default UTF-8 converter.
    canonicalize_query(source.maybe_query(), None, output, &mut new_parsed.query);
    success
}

/// `CanonicalizeMailtoUrl`: canonicalizes the mailto URL `spec`, whose
/// components are `parsed`.
pub fn canonicalize_mailto_url<T: CanonChar>(
    spec: &[T],
    parsed: &Parsed,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    do_canonicalize_mailto_url(&Replacements::new(spec, parsed), output, new_parsed)
}

/// `ReplaceMailtoUrl` for 8-bit replacements.
pub fn replace_mailto_url<'a>(
    base: &'a [u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'a, u8>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let overridden = setup_override_components(replacements, base, base_parsed);
    do_canonicalize_mailto_url(&overridden, output, new_parsed)
}

/// `ReplaceMailtoUrl` for UTF-16 replacements. As in the C++ code, the result
/// of converting their text to UTF-8 is not checked.
pub fn replace_mailto_url_utf16(
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, u16>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let mut utf8 = CanonOutputT::new_raw(1024);
    let (_setup_ok, overridden) =
        setup_utf16_override_components(replacements, &mut utf8, base, base_parsed);
    do_canonicalize_mailto_url(&overridden, output, new_parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailto_escapes_path_characters() {
        let spec = b"mailto:a b\"c@x?q=1";
        let input = Parsed {
            scheme: Component::new(0, 6),
            path: Component::new(7, 7),
            query: Component::new(15, 3),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        assert!(canonicalize_mailto_url(
            &spec[..],
            &input,
            &mut out,
            &mut parsed
        ));
        assert_eq!(b"mailto:a%20b%22c@x?q=1", out.view());
        assert_eq!(Component::new(7, 11), parsed.path);
        assert_eq!(Component::new(19, 3), parsed.query);
    }

    #[test]
    fn mailto_without_path_has_invalid_path() {
        let spec = b"mailto:?x";
        let input = Parsed {
            scheme: Component::new(0, 6),
            query: Component::new(8, 1),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        canonicalize_mailto_url(&spec[..], &input, &mut out, &mut parsed);
        assert_eq!(Component::default(), parsed.path);
        assert_eq!(b"mailto:?x", out.view());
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

    /// Port of `URLCanonTest.ReplaceMailtoUrl`. The bases are the parses that
    /// `ParseMailtoUrl` gives for the three C++ inputs.
    #[test]
    fn replace_mailto_url_cases() {
        let none = None;
        // "mailto:jon@foo.com?body=sup"
        let with_query = Parsed {
            scheme: Component::new(0, 6),
            path: Component::new(7, 11),
            query: Component::new(19, 8),
            ..Parsed::default()
        };
        // "mailto:"
        let empty = Parsed {
            scheme: Component::new(0, 6),
            path: Component::new(7, 0),
            ..Parsed::default()
        };
        // "mailto:addr1"
        let addr = Parsed {
            scheme: Component::new(0, 6),
            path: Component::new(7, 5),
            ..Parsed::default()
        };
        let base_a: &[u8] = b"mailto:jon@foo.com?body=sup";
        let base_b: &[u8] = b"mailto:";
        let base_c: &[u8] = b"mailto:addr1";
        type Texts = [Option<&'static str>; 8];
        let cases: [(&[u8], &Parsed, Texts, &str); 10] = [
            // Replace everything.
            (
                base_a,
                &with_query,
                [
                    Some("mailto"),
                    none,
                    none,
                    none,
                    none,
                    Some("addr1"),
                    Some("to=tony"),
                    none,
                ],
                "mailto:addr1?to=tony",
            ),
            // Replace nothing.
            (
                base_a,
                &with_query,
                [none; 8],
                "mailto:jon@foo.com?body=sup",
            ),
            // Replace the path.
            (
                base_a,
                &with_query,
                [none, none, none, none, none, Some("jason"), none, none],
                "mailto:jason?body=sup",
            ),
            // Replace the query.
            (
                base_a,
                &with_query,
                [none, none, none, none, none, none, Some("custom=1"), none],
                "mailto:jon@foo.com?custom=1",
            ),
            // Replace the path and the query.
            (
                base_a,
                &with_query,
                [
                    none,
                    none,
                    none,
                    none,
                    none,
                    Some("jason"),
                    Some("custom=1"),
                    none,
                ],
                "mailto:jason?custom=1",
            ),
            // An empty query still leaves the question mark.
            (
                base_a,
                &with_query,
                [none, none, none, none, none, none, Some(""), none],
                "mailto:jon@foo.com?",
            ),
            // Clear the query.
            (
                base_a,
                &with_query,
                [none, none, none, none, none, none, Some("|"), none],
                "mailto:jon@foo.com",
            ),
            // Clear the path.
            (
                base_a,
                &with_query,
                [none, none, none, none, none, Some("|"), none, none],
                "mailto:?body=sup",
            ),
            // Clear the path and the query.
            (
                base_b,
                &empty,
                [none, none, none, none, none, Some("|"), Some("|"), none],
                "mailto:",
            ),
            // The ref has no effect on a mailto URL.
            (
                base_c,
                &addr,
                [none, none, none, none, none, none, none, Some("BLAH")],
                "mailto:addr1",
            ),
        ];
        for (base, parsed, texts, expected) in cases {
            let r = replacements_from(texts);
            let mut out = CanonOutput::new();
            let mut new_parsed = Parsed::default();
            replace_mailto_url(base, parsed, &r, &mut out, &mut new_parsed);
            assert_eq!(expected.as_bytes(), out.view(), "case {expected}");
        }
    }
}
