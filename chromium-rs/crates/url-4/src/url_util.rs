// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! String helpers from `url/url_util.cc` and `url/url_util.h`: percent
//! decoding and encoding, `DomainIs` and the escape check.
//!
//! The functions that parse or canonicalize a whole URL are not here. See the
//! crate documentation.

use crate::canon_internal::{
    append_escaped_char, append_utf16_value, decode_escaped, is_component_char,
    read_utf8_char_lossy,
};

/// How `decode_url_escape_sequences` treats bytes that are not valid UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeUrlMode {
    /// UTF-8 decoding only. Each bad sequence becomes U+FFFD.
    Utf8,
    /// Try UTF-8. If any sequence is bad, map every byte to the UTF-16 code
    /// unit of the same value (ISO-8859-1), as Firefox and Safari do for
    /// `javascript:` URLs.
    Utf8OrIsomorphic,
}

/// Unescapes `input` and decodes the result to UTF-16.
///
/// The C++ version appends to an existing output buffer. This version returns
/// a new vector instead.
pub fn decode_url_escape_sequences_utf16(input: &str, mode: DecodeUrlMode) -> Vec<u16> {
    let input = input.as_bytes();
    if input.is_empty() {
        return Vec::new();
    }

    // Step 1: undo the %XX escapes. An escape that is not valid is copied as
    // a literal '%', and the characters after it are read as usual.
    let mut bytes = Vec::with_capacity(input.len());
    let mut i = 0;
    while let Some(&ch) = input.get(i) {
        if ch == b'%' {
            let mut at = i;
            let mut value = 0;
            if decode_escaped(input, &mut at, &mut value) {
                bytes.push(value);
                i = at;
            } else {
                bytes.push(b'%');
            }
        } else {
            bytes.push(ch);
        }
        i += 1;
    }

    // Step 2: decode the bytes as UTF-8 into UTF-16.
    let mut output: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&uch) = bytes.get(i) {
        if uch < 0x80 {
            output.push(u16::from(uch));
        } else {
            let (code_point, last, ok) = read_utf8_char_lossy(&bytes, i);
            if ok || mode == DecodeUrlMode::Utf8 {
                append_utf16_value(code_point, &mut output);
                i = last;
            } else {
                // A bad sequence was found in Utf8OrIsomorphic mode. Throw
                // away the decoded text and map every byte to a code unit.
                output.clear();
                output.extend(bytes.iter().map(|&b| u16::from(b)));
                break;
            }
        }
        i += 1;
    }
    output
}

/// Unescapes `input` and returns the result as a `String`. The UTF-16 is
/// always valid here, so the lossy conversion never replaces anything.
pub fn decode_url_escape_sequences(input: &str, mode: DecodeUrlMode) -> String {
    String::from_utf16_lossy(&decode_url_escape_sequences_utf16(input, mode))
}

/// Escapes `input` the way JavaScript's `encodeURIComponent` does. Characters
/// in the unreserved set stay as they are, and all others become `%XX`.
pub fn encode_uri_component(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for &c in input.as_bytes() {
        if is_component_char(c) {
            output.push(char::from(c));
        } else {
            append_escaped_char(c, &mut output);
        }
    }
    output
}

/// True if `c` does not need escaping in `encode_uri_component`.
pub fn is_uri_component_char(c: u8) -> bool {
    is_component_char(c)
}

/// True if `input` has a '%' that is not followed by two hex digits.
pub fn has_invalid_url_escape_sequences(input: &str) -> bool {
    let input = input.as_bytes();
    let mut i = 0;
    while let Some(&ch) = input.get(i) {
        if ch == b'%' {
            let mut value = 0;
            if !decode_escaped(input, &mut i, &mut value) {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// True if `canonical_host` is `canonical_domain`, or ends with
/// "." followed by `canonical_domain`.
///
/// For example, "www.google.com" matches "google.com", "com", and
/// "www.google.com". "www.iamnotgoogle.com" does not match "google.com".
/// Both inputs must already be canonical. The domain must be lowercase.
pub fn domain_is(canonical_host: &str, canonical_domain: &str) -> bool {
    let host = canonical_host.as_bytes();
    let domain = canonical_domain.as_bytes();
    if host.is_empty() || domain.is_empty() {
        return false;
    }

    // A trailing dot on the host is ignored, unless the domain also ends in
    // a dot.
    let mut host_len = host.len();
    if host.last() == Some(&b'.') && domain.last() != Some(&b'.') {
        host_len -= 1;
    }
    if host_len < domain.len() {
        return false;
    }

    // The compared part of the host starts at this offset.
    let host_first_pos = host_len - domain.len();
    if host.get(host_first_pos..host_len) != Some(domain) {
        return false;
    }

    // Any extra characters before the match must end with a dot. So
    // "www.google.com" matches "google.com", and "www.iamnotgoogle.com" does
    // not.
    if domain.first() != Some(&b'.')
        && host_len > domain.len()
        && host_first_pos
            .checked_sub(1)
            .and_then(|p| host.get(p))
            .copied()
            != Some(b'.')
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_escape_sequences_like_the_cpp_test() {
        // (input, expected output). The expected text is the same as the C++
        // test's bytes, written as Rust text.
        let cases: &[(&str, &str)] = &[
            ("hello, world", "hello, world"),
            (
                "%01%02%03%04%05%06%07%08%09%0a%0B%0C%0D%0e%0f/",
                "\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0B\x0C\x0D\x0e\x0f/",
            ),
            (
                "%10%11%12%13%14%15%16%17%18%19%1a%1B%1C%1D%1e%1f/",
                "\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1B\x1C\x1D\x1e\x1f/",
            ),
            (
                "%20%21%22%23%24%25%26%27%28%29%2a%2B%2C%2D%2e%2f/",
                " !\"#$%&'()*+,-.//",
            ),
            (
                "%30%31%32%33%34%35%36%37%38%39%3a%3B%3C%3D%3e%3f/",
                "0123456789:;<=>?/",
            ),
            (
                "%40%41%42%43%44%45%46%47%48%49%4a%4B%4C%4D%4e%4f/",
                "@ABCDEFGHIJKLMNO/",
            ),
            (
                "%50%51%52%53%54%55%56%57%58%59%5a%5B%5C%5D%5e%5f/",
                "PQRSTUVWXYZ[\\]^_/",
            ),
            (
                "%60%61%62%63%64%65%66%67%68%69%6a%6B%6C%6D%6e%6f/",
                "`abcdefghijklmno/",
            ),
            (
                "%70%71%72%73%74%75%76%77%78%79%7a%7B%7C%7D%7e%7f/",
                "pqrstuvwxyz{|}~\x7f/",
            ),
            ("%e4%bd%a0%e5%a5%bd", "\u{4f60}\u{597d}"),
            // U+FFFF is a noncharacter. It is not replaced with U+FFFD.
            ("%ef%bf%bf", "\u{ffff}"),
            // U+FDD0 is a noncharacter.
            ("%ef%b7%90", "\u{fdd0}"),
            // U+FFFD itself.
            ("%ef%bf%bd", "\u{fffd}"),
        ];
        for &(input, expected) in cases {
            for mode in [DecodeUrlMode::Utf8OrIsomorphic, DecodeUrlMode::Utf8] {
                assert_eq!(
                    expected,
                    decode_url_escape_sequences(input, mode),
                    "{input}"
                );
            }
        }

        // %00 decodes to a NUL character, not to the text "%00".
        assert_ne!(
            "%00",
            decode_url_escape_sequences("%00", DecodeUrlMode::Utf8)
        );
    }

    #[test]
    fn decode_invalid_utf8_depends_on_mode() {
        struct Case {
            input: &'static str,
            expected_iso: Vec<u16>,
            expected_utf8: Vec<u16>,
        }
        let cases = [
            Case {
                // E4 A0 is bad, then E5 A5 BD is U+597D.
                input: "%e4%a0%e5%a5%bd",
                expected_iso: vec![0x00e4, 0x00a0, 0x00e5, 0x00a5, 0x00bd],
                expected_utf8: vec![0xfffd, 0x597d],
            },
            Case {
                input: "%e5%a5%bd%e4%a0",
                expected_iso: vec![0x00e5, 0x00a5, 0x00bd, 0x00e4, 0x00a0],
                expected_utf8: vec![0x597d, 0xfffd],
            },
            Case {
                // Both sequences are cut short, so each is one error.
                input: "%e4%a0%e5%bd",
                expected_iso: vec![0x00e4, 0x00a0, 0x00e5, 0x00bd],
                expected_utf8: vec![0xfffd, 0xfffd],
            },
        ];
        for case in cases {
            assert_eq!(
                case.expected_iso,
                decode_url_escape_sequences_utf16(case.input, DecodeUrlMode::Utf8OrIsomorphic)
            );
            assert_eq!(
                case.expected_utf8,
                decode_url_escape_sequences_utf16(case.input, DecodeUrlMode::Utf8)
            );
        }
    }

    #[test]
    fn encodes_uri_components_like_the_cpp_test() {
        let cases: &[(&str, &str)] = &[
            ("hello, world", "hello%2C%20world"),
            (
                "\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E\x0F",
                "%01%02%03%04%05%06%07%08%09%0A%0B%0C%0D%0E%0F",
            ),
            (
                "\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
                "%10%11%12%13%14%15%16%17%18%19%1A%1B%1C%1D%1E%1F",
            ),
            (" !\"#$%&'()*+,-./", "%20!%22%23%24%25%26%27()*%2B%2C-.%2F"),
            ("0123456789:;<=>?", "0123456789%3A%3B%3C%3D%3E%3F"),
            ("@ABCDEFGHIJKLMNO", "%40ABCDEFGHIJKLMNO"),
            ("PQRSTUVWXYZ[\\]^_", "PQRSTUVWXYZ%5B%5C%5D%5E_"),
            ("`abcdefghijklmno", "%60abcdefghijklmno"),
            ("pqrstuvwxyz{|}~\x7f", "pqrstuvwxyz%7B%7C%7D~%7F"),
        ];
        for &(input, expected) in cases {
            assert_eq!(expected, encode_uri_component(input), "{input}");
        }
    }

    #[test]
    fn domain_is_matches_subdomains_only_on_dot_boundaries() {
        let cases: &[(&str, &str, bool)] = &[
            ("google.com", "google.com", true),
            ("www.google.com", "google.com", true),
            ("www.google.com.cn", "google.com", false),
            ("www.google.comm", "google.com", false),
            ("www.iamnotgoogle.com", "google.com", false),
            // The host is not lowercased here, so "Google.com" does not match.
            ("www.google.com", "Google.com", false),
            // A host ending in a dot matches with or without the dot.
            ("www.google.com.", "google.com", true),
            ("www.google.com.", "google.com.", true),
            ("www.google.com.", ".com", true),
            ("www.google.com.", ".com.", true),
            // A host without the dot does not match a domain with it.
            ("www.google.com", "google.com.", false),
            // Two trailing dots do not match.
            ("www.google.com..", "google.com", false),
            ("www.google.com", "", false),
            ("", "www.google.com", false),
            ("", "", false),
        ];
        for &(host, domain, expected) in cases {
            assert_eq!(expected, domain_is(host, domain), "({host}, {domain})");
        }
    }

    #[test]
    fn reports_invalid_url_escape_sequences() {
        let cases: &[(&str, bool)] = &[
            ("", false),
            ("%", true),
            ("a", false),
            ("g", false),
            ("A", false),
            ("G", false),
            (":", false),
            ("]", false),
            ("\x00", false),
            ("\x01", false),
            ("£", false),
            ("Hello world", false),
            (
                "Here: [%25] <-- a percent-encoded percent character.",
                false,
            ),
            ("%00", false),
            ("%20", false),
            ("%02", false),
            ("%ff", false),
            ("%FF", false),
            ("%0a", false),
            ("%0A", false),
            ("abc%FF", false),
            ("%FFabc", false),
            ("abc%FFabc", false),
            ("hello %FF world", false),
            ("%20hello%20world", false),
            ("%25", false),
            ("%25%25", false),
            ("%250", false),
            ("%259", false),
            ("%25A", false),
            ("%25F", false),
            ("%0a:", false),
            ("%%", true),
            ("%2", true),
            ("%a", true),
            ("%A", true),
            ("%g", true),
            ("%G", true),
            ("%:", true),
            ("%[", true),
            ("%F", true),
            ("%£", true),
            ("abc%", true),
            ("abc%%", true),
            ("abc%%%", true),
            ("abc%a", true),
            ("%a:", true),
            ("%:a", true),
            ("%::", true),
            ("%ag", true),
            ("%ga", true),
            ("%-1", true),
            ("%1-", true),
            ("%0£", true),
        ];
        for &(input, expected) in cases {
            assert_eq!(
                expected,
                has_invalid_url_escape_sequences(input),
                "{input:?}"
            );
        }
    }
}
