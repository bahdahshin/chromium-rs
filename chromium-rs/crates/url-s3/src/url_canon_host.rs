// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalizes host names: `url/url_canon_host.cc`.
//!
//! The IDNA step (`IDNToASCII`, in `url/url_idna_icu.cc`) is behind the
//! [`third_party_api::icu::Idna`] trait, which the caller supplies. Every
//! function that can reach it takes the `idna` argument.
//!
//! The C++ templates over `char` and `char16_t` are the [`HostUnit`] trait,
//! implemented for `u8` and `u16`. Output is always a narrow [`CanonOutput`],
//! except for the internal buffers of the IDNA step, which are `u16`.

use third_party_api::icu::Idna;
use url_4::url_features::is_disallowing_space_character_in_url_host_parsing;
use url_4::url_parse_internal::UrlUnit;
use url_s1::canon_internal::CanonChar;
use url_s1::url_canon::CanonHostInfo;
use url_s1::url_canon::CanonMode;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::CanonOutputT;
use url_s1::url_canon::Family;
use url_s2::url_canon_internal::append_escaped_char;
use url_s2::url_canon_internal::append_invalid_narrow_string;
use url_s2::url_canon_internal::append_invalid_narrow_string_wide;
use url_s2::url_canon_internal::append_utf8_escaped_char;
use url_s2::url_canon_internal::convert_utf16_to_utf8;
use url_s2::url_canon_internal::convert_utf8_to_utf16;
use url_s2::url_canon_internal::decode_escaped;
use url_s2::url_canon_internal::is_in_c0_control_percent_encode_set;

use crate::url_canon_ip::canonicalize_ip_address;
use crate::url_canon_ip::canonicalize_ipv6_address;
use url_4::component::Component;

/// `kEsc`: the magic value for a character that is valid but must be escaped.
const ESC: u8 = 0xff;

/// `kHostCharLookup`: the canonical form of each ASCII character that a host
/// may contain. 0 means the character is not allowed, and `ESC` means it must
/// be escaped. Upper case letters are lower-cased.
const HOST_CHAR_LOOKUP: [u8; 0x80] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ESC, b'!', b'"', 0, b'$', 0, b'&', b'\'', b'(', b')', ESC, b'+', b',', b'-', b'.', 0, b'0',
    b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b':', b';', 0, b'=', 0, 0, 0, b'a', b'b',
    b'c', b'd', b'e', b'f', b'g', b'h', b'i', b'j', b'k', b'l', b'm', b'n', b'o', b'p', b'q', b'r',
    b's', b't', b'u', b'v', b'w', b'x', b'y', b'z', b'[', 0, b']', 0, b'_', b'`', b'a', b'b', b'c',
    b'd', b'e', b'f', b'g', b'h', b'i', b'j', b'k', b'l', b'm', b'n', b'o', b'p', b'q', b'r', b's',
    b't', b'u', b'v', b'w', b'x', b'y', b'z', b'{', 0, b'}', b'~', 0,
];

/// `kForbiddenHost`: the flag for a forbidden host code point.
const FORBIDDEN_HOST: u8 = 0x1;

/// `kHostCharacterTable`: the forbidden host code points of the URL Standard,
/// as flags. Only used for opaque hosts in non-special URLs.
const HOST_CHARACTER_TABLE: [u8; 128] = [
    1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 1,
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
];

/// `kMaxHostLength`: the RFC 1034 maximum length of a fully qualified domain
/// name.
const MAX_HOST_LENGTH: usize = 253;

/// `kMaxHostBufferLength`: the length of the input that IDNA processing may
/// take. UTS 46 can shrink a long string, so this is more than
/// [`MAX_HOST_LENGTH`].
const MAX_HOST_BUFFER_LENGTH: usize = MAX_HOST_LENGTH * 5;

/// The output unit of a host: `u8` for narrow text, `u16` for the IDNA buffers.
pub(crate) trait OutUnit: Copy + Default + From<u8> {
    /// `static_cast<OUTCHAR>(code)`: keeps the low bits of the code.
    fn from_code(code: u32) -> Self;
}

impl OutUnit for u8 {
    fn from_code(code: u32) -> Self {
        code as u8
    }
}

impl OutUnit for u16 {
    fn from_code(code: u32) -> Self {
        code as u16
    }
}

/// `IsForbiddenHostCodePoint`: whether the URL Standard forbids the code point
/// in a host. Non-ASCII code points are never forbidden.
pub(crate) fn is_forbidden_host_code_point(ch: u32) -> bool {
    // The forbidden code points are all ASCII, so the table has only 128 rows.
    match HOST_CHARACTER_TABLE.get(ch as usize) {
        Some(&flags) if ch <= 0x7f => flags & FORBIDDEN_HOST != 0,
        _ => false,
    }
}

/// `ScanHostname`: whether the host has non-ASCII characters, and whether it
/// has a percent sign.
fn scan_hostname<T: UrlUnit>(host: &[T]) -> (bool, bool) {
    let mut has_non_ascii = false;
    let mut has_escaped = false;
    for ch in host {
        let code = ch.code();
        if code >= 0x80 {
            has_non_ascii = true;
        } else if code == u32::from(b'%') {
            has_escaped = true;
        }
    }
    (has_non_ascii, has_escaped)
}

/// `DoSimpleHost`: canonicalizes a host of bytes, unescaping percent-escapes.
/// Non-ASCII characters are passed through unchanged. Returns whether the
/// output is a potentially valid host name.
pub(crate) fn do_simple_host<T: UrlUnit, O: OutUnit>(
    canon_mode: CanonMode,
    host: &[T],
    output: &mut CanonOutputT<O>,
    has_non_ascii: &mut bool,
) -> bool {
    *has_non_ascii = false;

    let mut success = true;
    let mut i = 0usize;
    while i < host.len() {
        let mut source = host.get(i).map_or(0, |unit| unit.code());
        if source == u32::from(b'%') {
            // Unescape first, if possible.
            let mut unescaped = 0u8;
            if !decode_escaped(host, &mut i, &mut unescaped) {
                // An invalid escape can never make the host valid. Write an
                // escaped percent so the URL still looks reasonable.
                append_escaped_char(b'%', output);
                success = false;
                i += 1;
                continue;
            }
            source = u32::from(unescaped);
        }

        if source < 0x80 {
            // ASCII: use the lookup table.
            let replacement = HOST_CHAR_LOOKUP.get(source as usize).copied().unwrap_or(0);
            if replacement == 0 {
                // Not allowed. Write it escaped and fail.
                append_escaped_char(source as u8, output);
                success = false;
            } else if replacement == ESC {
                // Valid, but it must be escaped.
                append_escaped_char(source as u8, output);
                if source == u32::from(b' ')
                    && is_disallowing_space_character_in_url_host_parsing(None)
                    && canon_mode != CanonMode::FileUrl
                {
                    success = false;
                }
            } else {
                // The lookup table gives the canonical (lower-case) character.
                output.push_back(O::from(replacement));
            }
        } else {
            // Non-ASCII: keep it, and remember that IDNA is needed.
            output.push_back(O::from_code(source));
            *has_non_ascii = true;
        }
        i += 1;
    }
    success
}

/// `DoIdnHost`: canonicalizes a host that needs IDNA conversion. Returns true
/// on success.
fn do_idn_host(
    idna: &dyn Idna,
    canon_mode: CanonMode,
    host_view: &[u16],
    output: &mut CanonOutput,
) -> bool {
    // The input is escaped before IDNA, because punycode cannot be escaped.
    let original_output_len = output.length();
    let mut url_escaped_host = CanonOutputT::<u16>::new();
    let mut has_non_ascii = false;
    do_simple_host(
        canon_mode,
        host_view,
        &mut url_escaped_host,
        &mut has_non_ascii,
    );
    if url_escaped_host.length() > MAX_HOST_BUFFER_LENGTH {
        append_invalid_narrow_string_wide(host_view, output);
        return false;
    }

    let Some(wide_output) = idna.to_ascii(url_escaped_host.view()) else {
        // Give up, and write a reasonable-looking representation of the input.
        append_invalid_narrow_string_wide(host_view, output);
        return false;
    };

    // Check the ASCII output like a normal host. This also unescapes it, since
    // IDNA can turn an escape into a fullwidth character.
    let success = do_simple_host(canon_mode, &wide_output, output, &mut has_non_ascii);
    if has_non_ascii {
        // IDNA can produce something that is not ASCII after all, for example
        // by making a percent sign that starts a new escape. Escape the input
        // and give up.
        output.set_length(original_output_len);
        append_invalid_narrow_string_wide(&wide_output, output);
        return false;
    }
    success
}

/// The `DoComplexHost` overloads, for the two input units. A host with escapes
/// or non-ASCII characters goes through unescaping and IDNA.
pub trait HostUnit: CanonChar {
    /// `DoComplexHost`.
    fn complex_host(
        idna: &dyn Idna,
        canon_mode: CanonMode,
        host: &[Self],
        has_non_ascii: bool,
        has_escaped: bool,
        output: &mut CanonOutput,
    ) -> bool;
}

impl HostUnit for u8 {
    fn complex_host(
        idna: &dyn Idna,
        canon_mode: CanonMode,
        host: &[u8],
        has_non_ascii: bool,
        has_escaped: bool,
        output: &mut CanonOutput,
    ) -> bool {
        do_complex_host_narrow(idna, canon_mode, host, has_non_ascii, has_escaped, output)
    }
}

impl HostUnit for u16 {
    fn complex_host(
        idna: &dyn Idna,
        canon_mode: CanonMode,
        host: &[u16],
        has_non_ascii: bool,
        has_escaped: bool,
        output: &mut CanonOutput,
    ) -> bool {
        do_complex_host_wide(idna, canon_mode, host, has_non_ascii, has_escaped, output)
    }
}

/// `DoComplexHost` for 8-bit input: unescapes, converts to UTF-16, then runs
/// IDNA.
fn do_complex_host_narrow(
    idna: &dyn Idna,
    canon_mode: CanonMode,
    host: &[u8],
    has_non_ascii: bool,
    has_escaped: bool,
    output: &mut CanonOutput,
) -> bool {
    // Remember where the output was, to rewind to it below.
    let begin_length = output.length();
    let mut has_non_ascii = has_non_ascii;

    // The UTF-8 to convert: the input, or the unescaped copy written to the
    // output.
    let mut are_all_escaped_valid = true;
    let utf8_source: Vec<u8> = if has_escaped {
        // Unescape into the output. Most such hosts need no IDNA, so this is
        // usually the final result.
        if !do_simple_host(canon_mode, host, output, &mut has_non_ascii) {
            // The output may be non-ASCII now, so it still needs conversion.
            are_all_escaped_valid = false;
        }

        // Without non-ASCII characters, the unescaped output is complete.
        if !has_non_ascii {
            return are_all_escaped_valid;
        }
        output.view().get(begin_length..).unwrap_or(&[]).to_vec()
    } else {
        // No unescaping, so the input is used for IDNA.
        host.to_vec()
    };

    // Convert to UTF-16 for IDNA. The output is rewound first.
    let mut utf16 = CanonOutputT::<u16>::new();
    if !convert_utf8_to_utf16(&utf8_source, &mut utf16) {
        output.set_length(begin_length);
        append_invalid_narrow_string(&utf8_source, output);
        return false;
    }
    output.set_length(begin_length);

    // DoIdnHost also runs the ASCII canonicalization, and checks for IP
    // addresses.
    do_idn_host(idna, canon_mode, utf16.view(), output) && are_all_escaped_valid
}

/// `DoComplexHost` for 16-bit input: converts to UTF-8 if it must be unescaped,
/// then runs IDNA.
fn do_complex_host_wide(
    idna: &dyn Idna,
    canon_mode: CanonMode,
    host: &[u16],
    has_non_ascii: bool,
    has_escaped: bool,
    output: &mut CanonOutput,
) -> bool {
    if has_escaped {
        // Escaped characters are UTF-8, so convert to UTF-8, unescape, and do
        // the narrow version.
        let mut utf8 = CanonOutput::new();
        if !convert_utf16_to_utf8(host, &mut utf8) {
            append_invalid_narrow_string_wide(host, output);
            return false;
        }
        return do_complex_host_narrow(
            idna,
            canon_mode,
            utf8.view(),
            has_non_ascii,
            has_escaped,
            output,
        );
    }
    // No unescaping, so IDNA can run on the input directly.
    do_idn_host(idna, canon_mode, host, output)
}

/// `DoHostSubstring`: canonicalizes a host that is a special URL host, or part of
/// one.
fn do_host_substring<T: HostUnit>(
    idna: &dyn Idna,
    canon_mode: CanonMode,
    host: &[T],
    output: &mut CanonOutput,
) -> bool {
    let (has_non_ascii, has_escaped) = scan_hostname(host);

    if has_non_ascii || has_escaped {
        return T::complex_host(idna, canon_mode, host, has_non_ascii, has_escaped, output);
    }

    let mut has_non_ascii = false;
    let success = do_simple_host(canon_mode, host, output, &mut has_non_ascii);
    debug_assert!(!has_non_ascii);
    success
}

/// `DoOpaqueHost`: canonicalizes an opaque host, for non-special URLs.
fn do_opaque_host<T: CanonChar>(host: &[T], output: &mut CanonOutput) -> bool {
    // URL Standard: https://url.spec.whatwg.org/#concept-opaque-host-parser
    let mut i = 0usize;
    while i < host.len() {
        let Some(&unit) = host.get(i) else {
            break;
        };
        let ch = unit.code();
        // '[', ':' and ']' are checked later, by the IPv6 canonicalizer.
        if ch != u32::from(b'[')
            && ch != u32::from(b']')
            && ch != u32::from(b':')
            && is_forbidden_host_code_point(ch)
        {
            return false;
        }

        // The C0 control percent-encode set is escaped in UTF-8. Anything
        // else is kept as it is. Input that is not ASCII is always escaped, so
        // the narrow output receives only ASCII.
        if is_in_c0_control_percent_encode_set(unit) {
            append_utf8_escaped_char(host, &mut i, output);
        } else {
            output.push_back(ch as u8);
        }
        i += 1;
    }
    true
}

/// `DoHost`: canonicalizes the host at `host` in `spec`, and appends the result
/// to `output`. `host_info` gets the family and the position of the host.
fn do_host<T: HostUnit>(
    idna: &dyn Idna,
    canon_mode: CanonMode,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    // URL Standard: https://url.spec.whatwg.org/#host-parsing

    // Keep the output's length, to rewind to it later.
    let output_begin = output.length();

    if host.is_empty() {
        // Empty hosts need nothing.
        host_info.family = Family::Neutral;
        // An empty host is kept for non-special URLs. Component(0, 0) is
        // treated as invalid, as it always has been.
        if host.begin != 0 && host.len == 0 {
            host_info.out_host = Component::new(to_i32(output_begin), 0);
        } else {
            host_info.out_host = Component::default();
        }
        return;
    }

    let Some(host_view) = host.as_view_on(spec) else {
        // The component is outside the spec, so it is not a host.
        host_info.family = Family::Broken;
        host_info.out_host = Component::new(to_i32(output_begin), 0);
        return;
    };
    let special = matches!(canon_mode, CanonMode::SpecialUrl | CanonMode::FileUrl);
    let success = if special {
        do_host_substring(idna, canon_mode, host_view, output)
    } else {
        // URL Standard: https://url.spec.whatwg.org/#concept-opaque-host-parser
        do_opaque_host(host_view, output)
    };

    if success {
        // After the rest of the canonicalization, an IP address may be the
        // result. Check for one, and write its canonical form.
        let mut canon_ip = CanonOutput::new();
        let output_view = output.view().get(output_begin..).unwrap_or(&[]);
        if special {
            canonicalize_ip_address(output_view, &mut canon_ip, host_info);
        } else {
            // Non-special URLs have only IPv6 addresses.
            canonicalize_ipv6_address(output_view, &mut canon_ip, host_info);
        }

        // An IPv4 or IPv6 address replaces the text. Otherwise the host is a
        // host name, or a broken address, and stays in place.
        if host_info.is_ip_address() {
            output.set_length(output_begin);
            output.append(canon_ip.view());
        }
    } else {
        // Canonicalization failed. Set BROKEN to tell the caller.
        host_info.family = Family::Broken;
    }
    host_info.out_host = Component::new(
        to_i32(output_begin),
        to_i32(output.length().saturating_sub(output_begin)),
    );
}

/// `int` for a position or a length.
fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `CanonicalizeSpecialHost`: canonicalizes a host of a special URL (`http`,
/// `https`, `ws`, `wss`, `ftp` and `file`) into `output`. The position of the
/// host is set in `out_host`. Returns false if the host is broken.
pub fn canonicalize_special_host<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    out_host: &mut Component,
) -> bool {
    let mut host_info = CanonHostInfo::default();
    do_host(
        idna,
        CanonMode::SpecialUrl,
        spec,
        host,
        output,
        &mut host_info,
    );
    *out_host = host_info.out_host;
    host_info.family != Family::Broken
}

/// `CanonicalizeHost`: the same as [`canonicalize_special_host`].
pub fn canonicalize_host<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    out_host: &mut Component,
) -> bool {
    canonicalize_special_host(idna, spec, host, output, out_host)
}

/// `CanonicalizeFileHost`: canonicalizes the host of a `file:` URL.
pub fn canonicalize_file_host<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    out_host: &mut Component,
) -> bool {
    let mut host_info = CanonHostInfo::default();
    do_host(idna, CanonMode::FileUrl, spec, host, output, &mut host_info);
    *out_host = host_info.out_host;
    host_info.family != Family::Broken
}

/// `CanonicalizeNonSpecialHost`: canonicalizes the host of a non-special URL,
/// which can only be an opaque host or an IPv6 address.
pub fn canonicalize_non_special_host<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    out_host: &mut Component,
) -> bool {
    let mut host_info = CanonHostInfo::default();
    do_host(
        idna,
        CanonMode::NonSpecialUrl,
        spec,
        host,
        output,
        &mut host_info,
    );
    *out_host = host_info.out_host;
    host_info.family != Family::Broken
}

/// `CanonicalizeHostVerbose`: as [`canonicalize_host`], but also sets
/// `host_info` to the family of the host.
///
/// The C++ `const char*` overload is the same as this one, with the text up to
/// the end of `host` as the input. Callers pass the slice.
pub fn canonicalize_host_verbose<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    canonicalize_special_host_verbose(idna, spec, host, output, host_info);
}

/// `CanonicalizeSpecialHostVerbose`.
pub fn canonicalize_special_host_verbose<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    do_host(idna, CanonMode::SpecialUrl, spec, host, output, host_info);
}

/// `CanonicalizeFileHostVerbose`.
pub fn canonicalize_file_host_verbose<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    do_host(idna, CanonMode::FileUrl, spec, host, output, host_info);
}

/// `CanonicalizeNonSpecialHostVerbose`.
pub fn canonicalize_non_special_host_verbose<T: HostUnit>(
    idna: &dyn Idna,
    spec: &[T],
    host: &Component,
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    do_host(
        idna,
        CanonMode::NonSpecialUrl,
        spec,
        host,
        output,
        host_info,
    );
}

/// `CanonicalizeHostSubstring`: canonicalizes a part of a special host, which
/// has no port or path. Returns false if the host is not valid.
pub fn canonicalize_host_substring<T: HostUnit>(
    idna: &dyn Idna,
    host_view: &[T],
    output: &mut CanonOutput,
) -> bool {
    do_host_substring(idna, CanonMode::SpecialUrl, host_view, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::icu::Idna;

    /// An IDNA stand-in for tests that only use ASCII hosts. It accepts nothing,
    /// so a test with a non-ASCII host fails the way it would without ICU.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    fn host_of(spec: &str) -> Component {
        Component::new(0, to_i32(spec.len()))
    }

    fn special(spec: &str) -> Option<String> {
        let mut out = CanonOutput::new();
        let mut out_host = Component::default();
        let ok = canonicalize_special_host(
            &NoIdna,
            spec.as_bytes(),
            &host_of(spec),
            &mut out,
            &mut out_host,
        );
        ok.then(|| String::from_utf8_lossy(out.view()).into_owned())
    }

    #[test]
    fn lower_cases_and_keeps_allowed_characters() {
        assert_eq!(special("ExAmple.COM").as_deref(), Some("example.com"));
        assert_eq!(special("a-b_c.d1").as_deref(), Some("a-b_c.d1"));
    }

    #[test]
    fn rejects_forbidden_characters_by_escaping_them() {
        assert_eq!(special("exa<mple"), None);
        let mut out = CanonOutput::new();
        let mut out_host = Component::default();
        let spec = b"exa<mple";
        canonicalize_special_host(&NoIdna, spec, &host_of("exa<mple"), &mut out, &mut out_host);
        assert_eq!(out.view(), b"exa%3Cmple");
    }

    #[test]
    fn unescapes_percent_sequences() {
        assert_eq!(special("%41bc.com").as_deref(), Some("abc.com"));
        assert_eq!(special("%zz.com"), None);
    }

    #[test]
    fn finds_ip_addresses() {
        assert_eq!(special("0x7f.1").as_deref(), Some("127.0.0.1"));
        assert_eq!(special("[::1]").as_deref(), Some("[::1]"));
    }

    #[test]
    fn opaque_hosts_for_non_special_urls() {
        // '~' is not forbidden, so it is kept. A space is forbidden.
        let spec = b"a~b";
        let mut out = CanonOutput::new();
        let mut out_host = Component::default();
        let ok = canonicalize_non_special_host(
            &NoIdna,
            spec,
            &Component::new(0, 3),
            &mut out,
            &mut out_host,
        );
        assert!(ok);
        assert_eq!(out.view(), b"a~b");
        let mut out = CanonOutput::new();
        let ok = canonicalize_non_special_host(
            &NoIdna,
            b"a b",
            &Component::new(0, 3),
            &mut out,
            &mut out_host,
        );
        assert!(!ok);
    }

    #[test]
    fn empty_host_is_neutral() {
        let mut out = CanonOutput::new();
        let mut host_info = CanonHostInfo::default();
        canonicalize_host_verbose(
            &NoIdna,
            b"",
            &Component::new(0, 0),
            &mut out,
            &mut host_info,
        );
        assert_eq!(host_info.family, Family::Neutral);
        assert_eq!(host_info.out_host, Component::default());
    }
}
