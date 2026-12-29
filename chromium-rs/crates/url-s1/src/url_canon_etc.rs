// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalizers for the parts of a URL that are not big enough for their own
//! files: `url/url_canon_etc.cc`.
//!
//! These are whitespace removal, the scheme, user information, port and
//! fragment. They are the same for every URL type.

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;

use crate::canon_internal::append_escaped_char;
use crate::canon_internal::append_invalid_narrow_string;
use crate::canon_internal::append_string_of_type;
use crate::canon_internal::append_utf8_escaped_char;
use crate::canon_internal::CanonChar;
use crate::canon_internal::CHAR_USERINFO;
use crate::parsed::component_len;
use crate::parsed::offset_of;
use crate::parsed::parse_port;
use crate::parsed::PORT_INVALID;
use crate::parsed::PORT_UNSPECIFIED;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;

/// Each ASCII character's lowercase form, as allowed in a scheme. Zero means the
/// character is not allowed. This is `kSchemeCanonical` in C++.
#[rustfmt::skip]
const SCHEME_CANONICAL: [u8; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 43, 0, 45, 46, 0,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 0, 0, 0, 0, 0, 0,
    0, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111,
    112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 0, 0, 0, 0, 0,
    0, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111,
    112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 0, 0, 0, 0, 0,];

/// Which ASCII characters are escaped in a fragment (the fragment
/// percent-encode set). This is `kShouldEscapeCharInFragment` in C++.
#[rustfmt::skip]
const SHOULD_ESCAPE_CHAR_IN_FRAGMENT: [bool; 128] = [
    true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true,
    true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true,
    true, false, true, false, false, false, false, false, false, false, false, false, false, false, false, false,
    false, false, false, false, false, false, false, false, false, false, false, false, true, false, true, false,
    false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false,
    false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false,
    true, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false,
    false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true,];

/// True when `ch` should be removed from the middle of a URL: CR, LF and tab.
fn is_removable_url_whitespace(ch: u32) -> bool {
    ch == u32::from(b'\r') || ch == u32::from(b'\n') || ch == u32::from(b'\t')
}

/// True when `text` starts with `data:`, ignoring ASCII case.
fn starts_with_data_scheme<T: UrlUnit>(text: &[T]) -> bool {
    let data = b"data:";
    text.len() >= data.len()
        && text.iter().zip(data).all(|(unit, expected)| {
            let code = unit.code();
            code < 0x80 && u8::try_from(code).is_ok_and(|c| c.eq_ignore_ascii_case(expected))
        })
}

/// Removes CR, LF and tab from `input`, unless it is a `data:` URL. Returns the
/// text to use. The result is `input` itself when nothing is removed, and
/// otherwise it is written into `buffer`. Sets `*potentially_dangling_markup`
/// when a removed character is in `input` with a raw `<`.
///
/// This is `RemoveUrlWhitespace` in C++, for both character types.
pub fn remove_url_whitespace<'a, T: CanonChar>(
    input: &'a [T],
    buffer: &'a mut CanonOutputT<T>,
    mut potentially_dangling_markup: Option<&mut bool>,
) -> &'a [T] {
    let found_whitespace = input
        .iter()
        .any(|unit| is_removable_url_whitespace(unit.code()));
    if !found_whitespace {
        // Nothing to remove, so there is no need for the buffer.
        return input;
    }

    // Skip whitespace removal for `data:` URLs. The scheme is matched without
    // regard to case, and after any leading removable whitespace.
    let scheme_start = input
        .iter()
        .position(|unit| !is_removable_url_whitespace(unit.code()))
        .unwrap_or(input.len());
    let trimmed = input.get(scheme_start..).unwrap_or(&[]);
    if trimmed.len() > 5 && starts_with_data_scheme(trimmed) {
        return trimmed;
    }

    // Remove the whitespace into the new buffer and return it.
    for unit in input {
        if !is_removable_url_whitespace(unit.code()) {
            if let Some(flag) = potentially_dangling_markup.as_deref_mut() {
                if unit.code() == 0x3c {
                    *flag = true;
                }
            }
            buffer.push_back(*unit);
        }
    }
    let shared: &'a CanonOutputT<T> = buffer;
    shared.view()
}

/// The canonical form of one UTF-16 character in a scheme, or zero when it is
/// not allowed. This is `CanonicalSchemeChar` in C++.
pub fn canonical_scheme_char(ch: u16) -> u8 {
    if ch >= 0x80 {
        return 0; // Non-ASCII is not supported by schemes.
    }
    SCHEME_CANONICAL.get(usize::from(ch)).copied().unwrap_or(0)
}

/// True for an ASCII letter, which may start a scheme.
fn is_scheme_first_char(c: u8) -> bool {
    c.is_ascii_alphabetic()
}

/// Appends the scheme of `input` and a colon. The scheme is written in lowercase
/// and characters that are not allowed are escaped, so it is never shortened.
/// `out_scheme` is the scheme, not counting the colon.
///
/// Returns false when the scheme is empty or not valid. For an empty scheme, the
/// colon is still written.
pub fn canonicalize_scheme<T: CanonChar>(
    input: Option<&[T]>,
    output: &mut CanonOutput,
    out_scheme: &mut Component,
) -> bool {
    let input = match input {
        Some(text) if !text.is_empty() => text,
        _ => {
            // The scheme is unspecified or empty, so convert it to empty by
            // appending a colon.
            *out_scheme = Component::new(offset_of(output.length()), 0);
            output.push_back(b':');
            return false;
        }
    };

    // The output scheme starts from the current position.
    out_scheme.begin = offset_of(output.length());

    // Danger: this must not strip any characters. It only emits the canonical
    // version (valid or escaped) of each input character. Stripping would put it
    // out of sync with FindAndCompareScheme.
    let mut success = true;
    let mut i = 0;
    while i < input.len() {
        let ch = input.get(i).map_or(0, |unit| unit.code());
        let mut replacement = 0u8;
        if ch < 0x80 {
            let table_entry = SCHEME_CANONICAL.get(ch as usize).copied().unwrap_or(0);
            if i == 0 {
                // The first letter of a scheme needs a special check.
                if is_scheme_first_char(ch as u8) {
                    replacement = table_entry;
                }
            } else {
                replacement = table_entry;
            }
        }

        if replacement != 0 {
            output.push_back(replacement);
        } else if ch == u32::from(b'%') {
            // Canonicalizing the scheme again must give the same result. Since
            // invalid characters are escaped, keep the percent so that it is not
            // escaped twice. The scheme is invalid.
            success = false;
            output.push_back(b'%');
        } else {
            // An invalid character: store it escaped, and mark the scheme invalid.
            // The return value of the escaper is ignored, as it already failed.
            success = false;
            append_utf8_escaped_char(input, &mut i, output);
        }
        i += 1;
    }

    // The scheme ends before the colon.
    out_scheme.len = offset_of(output.length()) - out_scheme.begin;
    output.push_back(b':');
    success
}

/// Appends the user information, `username:password@`. Empty names and empty
/// passwords are left out. `out_username` and `out_password` are the ranges of
/// the two parts of the output. Returns true; the parts are escaped as needed.
pub fn canonicalize_user_info<T: CanonChar>(
    username: Option<&[T]>,
    password: Option<&[T]>,
    output: &mut CanonOutput,
    out_username: &mut Component,
    out_password: &mut Component,
) -> bool {
    let username = username.filter(|text| !text.is_empty());
    let password = password.filter(|text| !text.is_empty());
    if username.is_none() && password.is_none() {
        // Common case: no user info.
        *out_username = Component::default();
        *out_password = Component::default();
        return true;
    }

    // Write the username. This escapes characters not valid in a username.
    out_username.begin = offset_of(output.length());
    if let Some(text) = username {
        append_string_of_type(text, CHAR_USERINFO, output);
    }
    out_username.len = offset_of(output.length()) - out_username.begin;

    // A password needs the separator. Empty passwords are dropped.
    if let Some(text) = password {
        output.push_back(b':');
        out_password.begin = offset_of(output.length());
        append_string_of_type(text, CHAR_USERINFO, output);
        out_password.len = offset_of(output.length()) - out_password.begin;
    } else {
        *out_password = Component::default();
    }

    output.push_back(b'@');
    true
}

/// Appends `:port`, unless the port is missing or the scheme's default. An
/// invalid port is copied so that it can be seen, and the result is false.
pub fn canonicalize_port<T: CanonChar>(
    port_view: Option<&[T]>,
    default_port_for_scheme: i32,
    output: &mut CanonOutput,
    out_port: &mut Component,
) -> bool {
    let Some(view) = port_view else {
        *out_port = Component::default();
        return true; // Leave port empty.
    };
    let port_num = parse_port(view, &Component::new(0, component_len(view.len())));
    if port_num == PORT_UNSPECIFIED || port_num == default_port_for_scheme {
        *out_port = Component::default();
        return true; // Leave port empty.
    }

    if port_num == PORT_INVALID {
        // Copy the text, so the user can see what the error was.
        output.push_back(b':');
        out_port.begin = offset_of(output.length());
        append_invalid_narrow_string(view, output);
        out_port.len = offset_of(output.length()) - out_port.begin;
        return false;
    }

    // The port is a number from 0 to 65535, written in decimal after a colon.
    output.push_back(b':');
    out_port.begin = offset_of(output.length());
    for unit in port_num.to_string().bytes() {
        output.push_back(unit);
    }
    out_port.len = offset_of(output.length()) - out_port.begin;
    true
}

/// Appends `#ref`, escaping the characters of the fragment percent-encode set,
/// and non-ASCII characters. An absent ref writes nothing, and an empty ref
/// writes only the `#`.
pub fn canonicalize_ref<T: CanonChar>(
    input: Option<&[T]>,
    output: &mut CanonOutput,
    out_ref: &mut Component,
) {
    let Some(input) = input else {
        // The common case of no ref.
        *out_ref = Component::default();
        return;
    };

    // The separator is written even when the ref is empty but present.
    output.push_back(b'#');
    out_ref.begin = offset_of(output.length());

    let mut i = 0;
    while i < input.len() {
        let ch = input.get(i).map_or(0, |unit| unit.code());
        if ch < 0x80 {
            let escape = SHOULD_ESCAPE_CHAR_IN_FRAGMENT
                .get(ch as usize)
                .copied()
                .unwrap_or(false);
            if escape {
                append_escaped_char(ch as u8, output);
            } else {
                output.push_back(ch as u8);
            }
        } else {
            append_utf8_escaped_char(input, &mut i, output);
        }
        i += 1;
    }
    out_ref.len = offset_of(output.length()) - out_ref.begin;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheme_of(text: &str) -> (bool, String, Component) {
        let mut out = CanonOutput::new();
        let mut scheme = Component::default();
        let ok = canonicalize_scheme(Some(text.as_bytes()), &mut out, &mut scheme);
        (ok, String::from_utf8_lossy(out.view()).into_owned(), scheme)
    }

    #[test]
    fn scheme_is_lowercased() {
        let (ok, text, scheme) = scheme_of("HTTP");
        assert!(ok);
        assert_eq!("http:", text);
        assert_eq!(Component::new(0, 4), scheme);
    }

    #[test]
    fn scheme_must_start_with_a_letter() {
        let (ok, text, _) = scheme_of("1a");
        assert!(!ok);
        assert_eq!("%31a:", text);
    }

    #[test]
    fn empty_scheme_writes_only_the_colon() {
        let mut out = CanonOutput::new();
        let mut scheme = Component::default();
        assert!(!canonicalize_scheme::<u8>(None, &mut out, &mut scheme));
        assert_eq!(b":", out.view());
        assert_eq!(Component::new(0, 0), scheme);
    }

    #[test]
    fn whitespace_is_removed_outside_data_urls() {
        let mut buffer = CanonOutput::new();
        let mut dangling = false;
        let text = b"ht\ntp\t://a<b";
        let out = remove_url_whitespace(&text[..], &mut buffer, Some(&mut dangling));
        assert_eq!(b"http://a<b", out);
        assert!(dangling);
    }

    #[test]
    fn data_urls_keep_their_whitespace() {
        let mut buffer = CanonOutput::new();
        let text = b"DATA:\na";
        let out = remove_url_whitespace(&text[..], &mut buffer, None);
        assert_eq!(&text[..], out);
    }

    #[test]
    fn canonical_scheme_char_rejects_non_ascii() {
        assert_eq!(b'a', canonical_scheme_char(u16::from(b'A')));
        assert_eq!(0, canonical_scheme_char(0xe9));
    }

    #[test]
    fn port_is_written_unless_default() {
        let mut out = CanonOutput::new();
        let mut port = Component::default();
        assert!(canonicalize_port(
            Some(&b"0080"[..]),
            80,
            &mut out,
            &mut port
        ));
        assert_eq!(b"", out.view());
        assert!(canonicalize_port(
            Some(&b"8080"[..]),
            80,
            &mut out,
            &mut port
        ));
        assert_eq!(b":8080", out.view());
        assert_eq!(Component::new(1, 4), port);
    }

    #[test]
    fn invalid_port_is_copied_and_fails() {
        let mut out = CanonOutput::new();
        let mut port = Component::default();
        assert!(!canonicalize_port(
            Some(&b"x y"[..]),
            80,
            &mut out,
            &mut port
        ));
        assert_eq!(b":x%20y", out.view());
    }

    #[test]
    fn user_info_drops_empty_parts() {
        let mut out = CanonOutput::new();
        let mut user = Component::default();
        let mut pass = Component::default();
        assert!(canonicalize_user_info(
            Some(&b"u"[..]),
            Some(&b""[..]),
            &mut out,
            &mut user,
            &mut pass
        ));
        assert_eq!(b"u@", out.view());
        assert_eq!(Component::new(0, 1), user);
        assert_eq!(Component::default(), pass);
    }

    #[test]
    fn ref_escapes_fragment_characters() {
        let mut out = CanonOutput::new();
        let mut reference = Component::default();
        canonicalize_ref(Some(&b"a b\"<"[..]), &mut out, &mut reference);
        assert_eq!(b"#a%20b%22%3C", out.view());
        assert_eq!(Component::new(1, 11), reference);
    }
}
