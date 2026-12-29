// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/url_canon_internal.h` and `url/url_canon_internal.cc`: the character
//! classes, the escaping and UTF helpers, and the component override helpers
//! that the canonicalizers share.
//!
//! The C++ header is a template over `char` and `char16_t`. Here those are
//! [`CanonChar`] units, and each function that the C++ overloads for both is
//! one generic function. The functions that exist only for narrow text are
//! named `..._narrow`, and the wide ones `..._wide`, where the C++ overload
//! differs.

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::url_canon::CanonMode;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::CanonOutputT;
use url_s1::url_canon::Replacements;

/// The output of UTF-16 text: `CanonOutputT<char16_t>` in C++.
pub type CanonOutputW = CanonOutputT<u16>;

// Character type handling -----------------------------------------------------

/// `CHAR_QUERY`: characters that do not need escaping in queries.
pub const CHAR_QUERY: u8 = 1;
/// `CHAR_USERINFO`: valid in the username and password fields.
pub const CHAR_USERINFO: u8 = 2;
/// `CHAR_IPV4`: valid in an IPv4 address (digits, dot and `x` for hex).
pub const CHAR_IPV4: u8 = 4;
/// `CHAR_HEX`: valid in an ASCII hex digit, as in a `%`-escape.
pub const CHAR_HEX: u8 = 8;
/// `CHAR_DEC`: valid in an ASCII decimal digit.
pub const CHAR_DEC: u8 = 16;
/// `CHAR_OCT`: valid in an ASCII octal digit.
pub const CHAR_OCT: u8 = 32;
/// `CHAR_COMPONENT`: characters that do not need escaping in
/// `encodeURIComponent`.
pub const CHAR_COMPONENT: u8 = 64;

/// The character flags of each 8-bit character: `kSharedCharTypeTable`.
#[rustfmt::skip]
pub const SHARED_CHAR_TYPE_TABLE: [u8; 256] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x43, 0x00, 0x00, 0x03, 0x03, 0x03, 0x00, 0x43, 0x43, 0x43, 0x03, 0x03, 0x43, 0x47, 0x01,
    0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x5f, 0x5f, 0x01, 0x01, 0x00, 0x01, 0x00, 0x01,
    0x01, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43,
    0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x47, 0x43, 0x43, 0x01, 0x01, 0x01, 0x01, 0x43,
    0x01, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43,
    0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x43, 0x47, 0x43, 0x43, 0x01, 0x01, 0x01, 0x43, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Strings at least this long are scanned in chunks for queries, in
/// `AppendStringOfType`.
pub const MINIMUM_LENGTH_FOR_SIMD: usize = 50;

/// The character written for undecodable or invalid input.
pub const UNICODE_REPLACEMENT_CHARACTER: u32 = 0xfffd;

/// Maps the high nibble of an ASCII character to the amount to subtract, so
/// that a hex digit gives its value: `kCharToHexLookup`.
pub const CHAR_TO_HEX_LOOKUP: [u8; 8] = [0, b'0', b'A' - 10, b'a' - 10, 0, 0, 0, 0];

/// `IsCharOfType`: whether the 8-bit character `c` has the flags in `ty`.
pub fn is_char_of_type(c: u8, ty: u8) -> bool {
    SHARED_CHAR_TYPE_TABLE
        .get(usize::from(c))
        .is_some_and(|flags| flags & ty != 0)
}

/// `IsQueryChar`.
pub fn is_query_char(c: u8) -> bool {
    is_char_of_type(c, CHAR_QUERY)
}

/// `IsIPv4Char`.
pub fn is_ipv4_char(c: u8) -> bool {
    is_char_of_type(c, CHAR_IPV4)
}

/// `IsHexChar`.
pub fn is_hex_char(c: u8) -> bool {
    is_char_of_type(c, CHAR_HEX)
}

/// `IsComponentChar`.
pub fn is_component_char(c: u8) -> bool {
    is_char_of_type(c, CHAR_COMPONENT)
}

/// `HexCharToValue`. The C++ version assumes `c` is a hex digit: call
/// [`is_hex_char`] first. Other input gives a meaningless value, as it does in
/// C++, and nothing here panics.
pub fn hex_char_to_value(c: u8) -> i32 {
    let lookup = CHAR_TO_HEX_LOOKUP
        .get(usize::from(c / 0x20))
        .copied()
        .unwrap_or(0);
    i32::from(c) - i32::from(lookup)
}

/// `IsDot`: the number of units that the start of `spec` takes as a dot. This
/// is 1 for a literal `.`, 3 for an escaped `%2e`, and 0 otherwise.
pub fn is_dot<T: UrlUnit>(spec: &[T]) -> usize {
    let at = |i: usize| spec.get(i).map(|c| c.code());
    if at(0) == Some(u32::from(b'.')) {
        return 1;
    }
    if at(0) == Some(u32::from(b'%'))
        && at(1) == Some(u32::from(b'2'))
        && matches!(at(2), Some(0x65) | Some(0x45))
    {
        return 3;
    }
    0
}

/// `CanonicalSchemeChar`: the canonical form of a scheme character, or 0 when
/// it is not a valid scheme character. It is defined in `url_canon_etc.cc`,
/// which is ported in the `url-s1` crate.
pub fn canonical_scheme_char(ch: u16) -> u8 {
    url_s1::url_canon_etc::canonical_scheme_char(ch)
}

// Escaping functions ---------------------------------------------------------

const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

fn hex_digit(v: u8) -> u8 {
    HEX_DIGITS
        .get(usize::from(v & 0xf))
        .copied()
        .unwrap_or(b'0')
}

/// `AppendEscapedChar`: writes `ch` as `%XX`, always escaped.
pub fn append_escaped_char<O: Copy + Default + From<u8>>(ch: u8, output: &mut CanonOutputT<O>) {
    output.push_back(O::from(b'%'));
    output.push_back(O::from(hex_digit(ch >> 4)));
    output.push_back(O::from(hex_digit(ch)));
}

/// `AppendCharToOutput`.
pub fn append_char_to_output(ch: u8, output: &mut CanonOutput) {
    output.push_back(ch);
}

/// `DoAppendUtf8`: writes the UTF-8 bytes of `char_value`, each through
/// `appender`. The value must be a valid code point; nothing checks it.
fn do_append_utf8(char_value: u32, output: &mut CanonOutput, appender: fn(u8, &mut CanonOutput)) {
    if char_value <= 0x7f {
        appender(char_value as u8, output);
    } else if char_value <= 0x7ff {
        // 110xxxxx 10xxxxxx
        appender((0xc0 | (char_value >> 6)) as u8, output);
        appender((0x80 | (char_value & 0x3f)) as u8, output);
    } else if char_value <= 0xffff {
        // 1110xxxx 10xxxxxx 10xxxxxx
        appender((0xe0 | (char_value >> 12)) as u8, output);
        appender((0x80 | ((char_value >> 6) & 0x3f)) as u8, output);
        appender((0x80 | (char_value & 0x3f)) as u8, output);
    } else {
        // 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx
        appender((0xf0 | (char_value >> 18)) as u8, output);
        appender((0x80 | ((char_value >> 12) & 0x3f)) as u8, output);
        appender((0x80 | ((char_value >> 6) & 0x3f)) as u8, output);
        appender((0x80 | (char_value & 0x3f)) as u8, output);
    }
}

/// `AppendUtf8Value`: writes `char_value` as UTF-8, without escaping ASCII.
pub fn append_utf8_value(char_value: u32, output: &mut CanonOutput) {
    do_append_utf8(char_value, output, append_char_to_output);
}

/// `AppendUtf8EscapedValue`: writes `char_value` as UTF-8, escaping every byte.
pub fn append_utf8_escaped_value(char_value: u32, output: &mut CanonOutput) {
    do_append_utf8(char_value, output, append_escaped_char::<u8>);
}

/// `AppendUtf16Value`: writes `code_point` as UTF-16, with a surrogate pair
/// when it is above 0xFFFF.
pub fn append_utf16_value(code_point: u32, output: &mut CanonOutputW) {
    if code_point > 0xffff {
        output.push_back((code_point >> 10).wrapping_add(0xd7c0) as u16);
        output.push_back(((code_point & 0x3ff) | 0xdc00) as u16);
    } else {
        output.push_back(code_point as u16);
    }
}

/// `ReadUtfCharLossy`: reads one code point at `*begin`, leaving `*begin` on
/// the last unit used. Returns false, with U+FFFD, for invalid input. Both the
/// narrow and the wide C++ overloads are this function.
pub fn read_utf_char_lossy<T: CanonChar>(
    str: &[T],
    begin: &mut usize,
    code_point_out: &mut u32,
) -> bool {
    let (code_point, success) = <T as CanonChar>::read_utf_char_lossy(str, begin);
    *code_point_out = code_point;
    success
}

/// `AppendUtf8EscapedChar`: reads one code point at `*begin` and writes it as
/// escaped UTF-8. Returns whether the input was valid. Both C++ overloads are
/// this function.
pub fn append_utf8_escaped_char<T: CanonChar>(
    str: &[T],
    begin: &mut usize,
    output: &mut CanonOutput,
) -> bool {
    let mut code_point = 0;
    let success = read_utf_char_lossy(str, begin, &mut code_point);
    append_utf8_escaped_value(code_point, output);
    success
}

/// `IsInC0ControlPercentEncodeSet`: the URL Standard's C0 control percent-encode
/// set, which is every unit outside 0x20 to 0x7E.
pub fn is_in_c0_control_percent_encode_set<T: UrlUnit>(ch: T) -> bool {
    let code = ch.code();
    !(0x20..=0x7e).contains(&code)
}

/// `Is8BitChar`: whether the unit fits in 8 bits. Both C++ overloads are this
/// function. Every narrow unit does.
pub fn is_8bit_char<T: UrlUnit>(c: T) -> bool {
    c.code() <= 255
}

/// `DecodeEscaped`: reads the `%XX` escape at `*begin`. On success, sets
/// `*unescaped_value`, moves `*begin` to its last digit and returns true. On
/// failure, changes neither.
pub fn decode_escaped<T: UrlUnit>(spec: &[T], begin: &mut usize, unescaped_value: &mut u8) -> bool {
    let Some(end) = begin.checked_add(3) else {
        return false;
    };
    if end > spec.len() {
        // Not enough room for an escape sequence.
        return false;
    }
    let (Some(a), Some(b)) = (spec.get(*begin + 1), spec.get(*begin + 2)) else {
        return false;
    };
    let (Ok(first), Ok(second)) = (u8::try_from(a.code()), u8::try_from(b.code())) else {
        // The digits are not ASCII.
        return false;
    };
    if !is_hex_char(first) || !is_hex_char(second) {
        return false;
    }
    *unescaped_value = ((hex_char_to_value(first) << 4) + hex_char_to_value(second)) as u8;
    *begin += 2;
    true
}

/// `StringToUint64WithBase`: parses the digits of `str` in `base`, stopping at
/// the first character that is not a digit of that base. The value wraps on
/// overflow, as the C++ `uint64_t` does.
pub fn string_to_uint64_with_base(str: &[u8], base: u8) -> u64 {
    let mut result: u64 = 0;
    for &digit in str {
        let value: i32 = if digit.is_ascii_digit() {
            i32::from(digit - b'0')
        } else if digit.is_ascii_uppercase() {
            i32::from(digit - b'A') + 10
        } else if digit.is_ascii_lowercase() {
            i32::from(digit - b'a') + 10
        } else {
            -1
        };
        if value < 0 || value >= i32::from(base) {
            break; // Invalid character for the given base.
        }
        result = result
            .wrapping_mul(u64::from(base))
            .wrapping_add(value as u64);
    }
    result
}

/// `AppendInvalidNarrowString`, for 8-bit text. It is for error handling: it
/// escapes spaces, control characters and non-ASCII, and writes the rest as it
/// is.
pub fn append_invalid_narrow_string(input: &[u8], output: &mut CanonOutput) {
    do_append_invalid_narrow_string(input, output);
}

/// `AppendInvalidNarrowString`, for UTF-16 text.
pub fn append_invalid_narrow_string_wide(input: &[u16], output: &mut CanonOutput) {
    do_append_invalid_narrow_string(input, output);
}

/// `DoAppendInvalidNarrowString`.
fn do_append_invalid_narrow_string<T: CanonChar>(input: &[T], output: &mut CanonOutput) {
    let end = input.len();
    let mut i = 0;
    while i < end {
        let Some(unit) = input.get(i) else {
            break;
        };
        let uch = unit.code();
        if uch >= 0x80 {
            // This call handles the error case by appending the invalid character.
            append_utf8_escaped_char(input, &mut i, output);
        } else if uch <= u32::from(b' ') || uch == 0x7f {
            // Escape control characters and spaces, but nothing else, since
            // there is no context for more specific rules.
            append_escaped_char(uch as u8, output);
        } else {
            output.push_back(uch as u8);
        }
        i += 1;
    }
}

// Misc canonicalization helpers ----------------------------------------------

/// `ConvertUtf16ToUtf8`: appends `input` as UTF-8. Returns false when the input
/// was not valid UTF-16, after writing replacement characters for the bad parts.
pub fn convert_utf16_to_utf8(input: &[u16], output: &mut CanonOutput) -> bool {
    let mut success = true;
    let mut i = 0;
    while i < input.len() {
        let mut code_point = 0;
        success &= read_utf_char_lossy(input, &mut i, &mut code_point);
        append_utf8_value(code_point, output);
        i += 1;
    }
    success
}

/// `ConvertUtf8ToUtf16`: appends `input` as UTF-16. Returns false when the
/// input was not valid UTF-8, after writing replacement characters.
pub fn convert_utf8_to_utf16(input: &[u8], output: &mut CanonOutputW) -> bool {
    let mut success = true;
    let mut i = 0;
    while i < input.len() {
        let mut code_point = 0;
        success &= read_utf_char_lossy(input, &mut i, &mut code_point);
        append_utf16_value(code_point, output);
        i += 1;
    }
    success
}

/// `DoOverrideComponent`: the source and component of one replacement, when it
/// is set. A replacement with no source does not override anything.
pub fn do_override_component(
    override_source: Option<&[u8]>,
    override_component: Component,
) -> Option<(&[u8], Component)> {
    override_source.map(|source| (source, override_component))
}

/// `SetupOverrideComponents`: applies the replacements `repl` to `overridden`,
/// which starts as the base URL. Each replacement that is set replaces that
/// component's text and position.
pub fn setup_override_components<'a>(
    repl: &Replacements<'a, u8>,
    overridden: &mut Replacements<'a, u8>,
) {
    let sources = repl.sources();
    let parsed = repl.components();
    if let Some((s, c)) = do_override_component(sources.scheme, parsed.scheme) {
        overridden.set_scheme(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.username, parsed.username) {
        overridden.set_username(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.password, parsed.password) {
        overridden.set_password(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.host, parsed.host) {
        overridden.set_host(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.port, parsed.port) {
        overridden.set_port(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.path, parsed.path) {
        overridden.set_path(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.query, parsed.query) {
        overridden.set_query(s, c);
    }
    if let Some((s, c)) = do_override_component(sources.r#ref, parsed.r#ref) {
        overridden.set_ref(s, c);
    }
}

/// `PrepareUtf16OverrideComponent`: converts one UTF-16 replacement to UTF-8 at
/// the end of `utf8_buffer`, and sets `dest_component` to where it went. A
/// replacement that is set to nothing gives an invalid component.
fn prepare_utf16_override_component(
    should_override: bool,
    override_source: Option<&[u16]>,
    utf8_buffer: &mut CanonOutput,
    dest_component: &mut Component,
) -> bool {
    let mut success = true;
    if should_override {
        match override_source {
            None => {
                // A component that is not valid means delete, so keep that.
                *dest_component = Component::default();
            }
            Some(source) => {
                dest_component.begin = offset_of(utf8_buffer.length());
                success = convert_utf16_to_utf8(source, utf8_buffer);
                dest_component.len =
                    offset_of(utf8_buffer.length()).wrapping_sub(dest_component.begin);
            }
        }
    }
    success
}

/// A length or offset as the `int` the C++ components use. Values that do not
/// fit are clamped to the largest value.
fn offset_of(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `SetupUtf16OverrideComponents`: like [`setup_override_components`], for UTF-16
/// replacements. Their text is converted to UTF-8 at the end of `utf8_buffer`,
/// which the overridden components then point into. The caller must not write
/// to `utf8_buffer` afterwards. Returns false when some text could not be
/// converted cleanly.
pub fn setup_utf16_override_components<'a>(
    repl: &Replacements<'_, u16>,
    utf8_buffer: &'a mut CanonOutput,
    overridden: &mut Replacements<'a, u8>,
) -> bool {
    let buffer = utf8_buffer;
    let mut success = true;
    let mut scheme = Component::default();
    let mut username = Component::default();
    let mut password = Component::default();
    let mut host = Component::default();
    let mut port = Component::default();
    let mut path = Component::default();
    let mut query = Component::default();
    let mut reference = Component::default();
    success &= prepare_utf16_override_component(
        repl.is_scheme_overridden(),
        repl.maybe_scheme(),
        buffer,
        &mut scheme,
    );
    success &= prepare_utf16_override_component(
        repl.is_username_overridden(),
        repl.maybe_username(),
        buffer,
        &mut username,
    );
    success &= prepare_utf16_override_component(
        repl.is_password_overridden(),
        repl.maybe_password(),
        buffer,
        &mut password,
    );
    success &= prepare_utf16_override_component(
        repl.is_host_overridden(),
        repl.maybe_host(),
        buffer,
        &mut host,
    );
    success &= prepare_utf16_override_component(
        repl.is_port_overridden(),
        repl.maybe_port(),
        buffer,
        &mut port,
    );
    success &= prepare_utf16_override_component(
        repl.is_path_overridden(),
        repl.maybe_path(),
        buffer,
        &mut path,
    );
    success &= prepare_utf16_override_component(
        repl.is_query_overridden(),
        repl.maybe_query(),
        buffer,
        &mut query,
    );
    success &= prepare_utf16_override_component(
        repl.is_ref_overridden(),
        repl.maybe_ref(),
        buffer,
        &mut reference,
    );

    // The buffer is final now, so the text of the overridden components can
    // point into it.
    let view: &'a [u8] = buffer.view();
    if repl.is_scheme_overridden() {
        overridden.set_scheme(view, scheme);
    }
    if repl.is_username_overridden() {
        overridden.set_username(view, username);
    }
    if repl.is_password_overridden() {
        overridden.set_password(view, password);
    }
    if repl.is_host_overridden() {
        overridden.set_host(view, host);
    }
    if repl.is_port_overridden() {
        overridden.set_port(view, port);
    }
    if repl.is_path_overridden() {
        overridden.set_path(view, path);
    }
    if repl.is_query_overridden() {
        overridden.set_query(view, query);
    }
    if repl.is_ref_overridden() {
        overridden.set_ref(view, reference);
    }
    success
}

/// `CanonicalizePartialPathInternal`: canonicalizes a path that is appended to
/// the output at `path_begin_in_output`. It is defined in `url_canon_path.cc`,
/// which is not ported yet, so the caller supplies it, as a relative URL
/// resolver does.
pub trait PartialPathCanonicalizer {
    /// Canonicalizes `path` for both the narrow and the wide overloads of the
    /// C++ function. Returns false when the path had invalid input.
    fn canonicalize_partial_path_internal<T: CanonChar>(
        &self,
        path: &[T],
        path_begin_in_output: usize,
        canon_mode: CanonMode,
        output: &mut CanonOutput,
    ) -> bool;
}

/// `FindWindowsDriveLetter`: the position of a bona fide Windows drive letter in
/// `path`, or `None` for no drive letter. `/c:/foo` and `/./c:/foo` have one, and
/// `/def/c:/foo` does not. The C++ function is defined in `url_canon_fileurl.cc`,
/// which is ported in the `url-s1` crate, and it canonicalizes the path with
/// `deps`. The C++ function takes no `deps`, so the caller supplies them here.
pub fn find_windows_drive_letter<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: Option<&[T]>,
) -> Option<usize> {
    url_s1::url_canon_fileurl::find_windows_drive_letter(deps, path)
}

/// `FindInitialQuerySafeString`: the length of the initial part of `source` that
/// is made of characters that are safe in a query, in whole 16-byte chunks. It
/// is the scalar form of the SSE2 scan in the C++ code, and it returns the same
/// value.
fn find_initial_query_safe_string(source: &[u8]) -> usize {
    let mut i = 0;
    for chunk in source.chunks_exact(16) {
        let all_safe = chunk
            .iter()
            .all(|&b| (0x24..=0x7e).contains(&b) && b != 0x27 && b != 0x3c && b != 0x3e);
        if !all_safe {
            return i;
        }
        i += 16;
    }
    i
}

/// `DoAppendStringOfType`: appends `source` from unit `start` on, escaping the
/// characters that do not have the flags in `ty`. Non-ASCII is written as escaped
/// UTF-8.
fn do_append_string_of_type<T: CanonChar>(
    source: &[T],
    ty: u8,
    output: &mut CanonOutput,
    start: usize,
) {
    let mut i = start;
    while i < source.len() {
        let Some(unit) = source.get(i) else {
            break;
        };
        let code = unit.code();
        if code >= 0x80 {
            // Invalid input gives the replacement character, which is what we want.
            let mut code_point = 0;
            read_utf_char_lossy(source, &mut i, &mut code_point);
            append_utf8_escaped_value(code_point, output);
        } else {
            // Just append the 7-bit character, possibly escaping it.
            let uch = code as u8;
            if is_char_of_type(uch, ty) {
                output.push_back(uch);
            } else {
                append_escaped_char(uch, output);
            }
        }
        i += 1;
    }
}

/// `AppendStringOfType` for narrow text. The leading part of a long query is
/// copied without checking each character, as the C++ fast path does.
pub fn append_string_of_type_narrow(source: &[u8], ty: u8, output: &mut CanonOutput) {
    let mut start = 0;
    if ty == CHAR_QUERY && source.len() >= MINIMUM_LENGTH_FOR_SIMD {
        start = find_initial_query_safe_string(source);
        output.append(source.get(..start).unwrap_or(&[]));
    }
    do_append_string_of_type(source, ty, output, start);
}

/// `AppendStringOfType` for UTF-16 text.
pub fn append_string_of_type_wide(source: &[u16], ty: u8, output: &mut CanonOutput) {
    do_append_string_of_type(source, ty, output, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_classes_match_the_table() {
        assert!(is_query_char(b'!'));
        assert!(!is_query_char(b'#'));
        assert!(!is_query_char(b'\''));
        assert!(is_hex_char(b'F'));
        assert!(!is_hex_char(b'g'));
        assert!(is_component_char(b'~'));
        assert!(is_ipv4_char(b'x'));
        assert!(!is_ipv4_char(b'y'));
        assert!(is_char_of_type(b'9', CHAR_DEC | CHAR_OCT));
        assert!(!is_char_of_type(0xff, CHAR_QUERY));
    }

    #[test]
    fn hex_digits_have_their_values() {
        assert_eq!(hex_char_to_value(b'0'), 0);
        assert_eq!(hex_char_to_value(b'9'), 9);
        assert_eq!(hex_char_to_value(b'A'), 10);
        assert_eq!(hex_char_to_value(b'f'), 15);
    }

    #[test]
    fn dots_are_recognised() {
        assert_eq!(is_dot(b"."), 1);
        assert_eq!(is_dot(b"%2e"), 3);
        assert_eq!(is_dot(b"%2E"), 3);
        assert_eq!(is_dot(b"%2"), 0);
        assert_eq!(is_dot(b"a."), 0);
        assert_eq!(is_dot::<u8>(b""), 0);
    }

    #[test]
    fn escapes_use_uppercase_hex() {
        let mut out = CanonOutput::new();
        append_escaped_char(b' ', &mut out);
        append_escaped_char(0xab, &mut out);
        assert_eq!(out.view(), b"%20%AB");
    }

    #[test]
    fn utf8_values_have_the_right_length() {
        let mut out = CanonOutput::new();
        append_utf8_value(0x41, &mut out);
        append_utf8_value(0xe9, &mut out);
        append_utf8_value(0x20ac, &mut out);
        append_utf8_value(0x1f600, &mut out);
        assert_eq!(out.view(), "A\u{e9}\u{20ac}\u{1f600}".as_bytes());
    }

    #[test]
    fn utf16_values_use_surrogate_pairs() {
        let mut out = CanonOutputW::new();
        append_utf16_value(0x41, &mut out);
        append_utf16_value(0x1f600, &mut out);
        let expected: Vec<u16> = "A\u{1f600}".encode_utf16().collect();
        assert_eq!(out.view(), expected.as_slice());
    }

    #[test]
    fn decode_escaped_reads_two_hex_digits() {
        let mut value = 0u8;
        let mut begin = 0usize;
        assert!(decode_escaped(b"%4a", &mut begin, &mut value));
        assert_eq!((value, begin), (0x4a, 2));

        let mut begin = 0usize;
        assert!(!decode_escaped(b"%4g", &mut begin, &mut value));
        assert_eq!(begin, 0);
        assert!(!decode_escaped(b"%4", &mut begin, &mut value));
    }

    #[test]
    fn uint64_stops_at_a_bad_digit() {
        assert_eq!(string_to_uint64_with_base(b"ff", 16), 255);
        assert_eq!(string_to_uint64_with_base(b"12z", 10), 12);
        assert_eq!(string_to_uint64_with_base(b"", 10), 0);
    }

    #[test]
    fn invalid_narrow_strings_escape_spaces_and_controls() {
        let mut out = CanonOutput::new();
        append_invalid_narrow_string(b"a b\x01c", &mut out);
        assert_eq!(out.view(), b"a%20b%01c");
    }

    #[test]
    fn query_fast_path_finds_safe_chunks() {
        let safe = [b'a'; 40];
        assert_eq!(find_initial_query_safe_string(&safe), 32);
        let mut unsafe_at_start = [b'a'; 32];
        unsafe_at_start[3] = b' ';
        assert_eq!(find_initial_query_safe_string(&unsafe_at_start), 0);
    }

    #[test]
    fn convert_round_trips_text() {
        let mut out = CanonOutputW::new();
        assert!(convert_utf8_to_utf16("h\u{e9}".as_bytes(), &mut out));
        let mut back = CanonOutput::new();
        assert!(convert_utf16_to_utf8(out.view(), &mut back));
        assert_eq!(back.view(), "h\u{e9}".as_bytes());
    }
}
