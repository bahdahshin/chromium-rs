// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers from `url/url_canon_internal.h` and `url_canon_internal.cc`.
//!
//! Those files are not part of this crate, but the ported files need them.
//! They are written here once, for the crate only. Each one follows the C++
//! it copies.

use url_4::url_parse_internal::UrlUnit;

use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::Replacements;

/// U+FFFD, the character that stands in for bad input.
pub(crate) const REPLACEMENT_CHARACTER: u32 = 0xfffd;

/// Bits of `SharedCharTypes` in `url_canon_internal.h` that the ported code
/// tests for.
pub(crate) const CHAR_QUERY: u8 = 1;
pub(crate) const CHAR_USERINFO: u8 = 2;

/// `kSharedCharTypeTable` from `url_canon_internal.h`, one entry per byte.
#[rustfmt::skip]
pub(crate) const SHARED_CHAR_TYPE_TABLE: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 67, 0, 0, 3, 3, 3, 0, 67, 67, 67, 3, 3, 67, 71, 1,
    127, 127, 127, 127, 127, 127, 127, 127, 95, 95, 1, 1, 0, 1, 0, 1,
    1, 79, 79, 79, 79, 79, 79, 67, 67, 67, 67, 67, 67, 67, 67, 67,
    67, 67, 67, 67, 67, 67, 67, 67, 71, 67, 67, 1, 1, 1, 1, 67,
    1, 79, 79, 79, 79, 79, 79, 67, 67, 67, 67, 67, 67, 67, 67, 67,
    67, 67, 67, 67, 67, 67, 67, 67, 71, 67, 67, 1, 1, 1, 67, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// True when byte `c` has the character type `ty` (one of the `CHAR_*`
/// bits above).
pub(crate) fn is_char_of_type(c: u8, ty: u8) -> bool {
    SHARED_CHAR_TYPE_TABLE
        .get(usize::from(c))
        .is_some_and(|flags| flags & ty != 0)
}

/// True for bytes that may stay unescaped in a query.
pub(crate) fn is_query_char(c: u8) -> bool {
    is_char_of_type(c, CHAR_QUERY)
}

/// Text of either type, see [`CanonChar::units`].
#[derive(Clone, Copy, Debug)]
pub enum Units<'a> {
    Utf8(&'a [u8]),
    Utf16(&'a [u16]),
}

/// Replacements of either type, see [`CanonChar::replacement_units`].
pub enum ReplacementUnits<'r, 'a> {
    Utf8(&'r Replacements<'a, u8>),
    Utf16(&'r Replacements<'a, u16>),
}

/// The UTF-16 or UTF-8 unit type that the canonicalizers take as input.
///
/// The C++ code is a template over `char` and `char16_t`. Here both are
/// handled through this trait.
pub trait CanonChar: UrlUnit + Default {
    /// Which of the two types this is, for code that needs more of the type than
    /// this trait says.
    fn units(spec: &[Self]) -> Units<'_>;

    /// The same for a set of replacements.
    fn replacement_units<'r, 'a>(
        replacements: &'r Replacements<'a, Self>,
    ) -> ReplacementUnits<'r, 'a>;

    /// Reads one code point, as `ReadUtfCharLossy` does. `begin` is moved to
    /// the last unit used. Returns the code point, and false when the input was
    /// not valid, in which case the code point is U+FFFD.
    fn read_utf_char_lossy(spec: &[Self], begin: &mut usize) -> (u32, bool);

    /// The text as UTF-16, as the charset converters take it. UTF-8 is converted
    /// with `convert_utf8_to_utf16`, and UTF-16 is used as it is.
    fn to_utf16_units(spec: &[Self]) -> std::borrow::Cow<'_, [u16]>;

    /// The text as a `String`, with bad input replaced. Only used to compare
    /// against ASCII names, where a replaced character can never match.
    fn to_text_lossy(spec: &[Self]) -> String {
        String::from_utf16_lossy(&Self::to_utf16_units(spec))
    }
}

impl CanonChar for u8 {
    fn units(spec: &[u8]) -> Units<'_> {
        Units::Utf8(spec)
    }
    fn replacement_units<'r, 'a>(
        replacements: &'r Replacements<'a, u8>,
    ) -> ReplacementUnits<'r, 'a> {
        ReplacementUnits::Utf8(replacements)
    }

    fn read_utf_char_lossy(spec: &[u8], begin: &mut usize) -> (u32, bool) {
        read_utf8_lossy(spec, begin)
    }

    fn to_utf16_units(spec: &[u8]) -> std::borrow::Cow<'_, [u16]> {
        let mut out = CanonOutputT::new();
        convert_utf8_to_utf16(spec, &mut out);
        std::borrow::Cow::Owned(out.view().to_vec())
    }
}

impl CanonChar for u16 {
    fn units(spec: &[u16]) -> Units<'_> {
        Units::Utf16(spec)
    }
    fn replacement_units<'r, 'a>(
        replacements: &'r Replacements<'a, u16>,
    ) -> ReplacementUnits<'r, 'a> {
        ReplacementUnits::Utf16(replacements)
    }

    fn read_utf_char_lossy(spec: &[u16], begin: &mut usize) -> (u32, bool) {
        read_utf16_lossy(spec, begin)
    }

    fn to_utf16_units(spec: &[u16]) -> std::borrow::Cow<'_, [u16]> {
        std::borrow::Cow::Borrowed(spec)
    }
}

/// Reads one UTF-8 code point at `*begin`, like `base::ReadUnicodeCharacter`
/// on bytes followed by the lossy replacement of `ReadUtfCharLossy`.
///
/// On success `*begin` is the index of the last byte of the character. On
/// failure, `*begin` is the last byte of the bad sequence, as ICU's
/// `U8_NEXT` leaves it. When `*begin` is past the end, nothing changes.
fn read_utf8_lossy(spec: &[u8], begin: &mut usize) -> (u32, bool) {
    let start = *begin;
    let Some(window) = spec.get(start..) else {
        return (REPLACEMENT_CHARACTER, false);
    };
    if window.is_empty() {
        return (REPLACEMENT_CHARACTER, false);
    }
    // The longest UTF-8 sequence is four bytes, so a four-byte window is enough.
    let window = window.get(..window.len().min(4)).unwrap_or(window);
    match std::str::from_utf8(window) {
        Ok(text) => match text.chars().next() {
            Some(c) => {
                *begin = start + c.len_utf8() - 1;
                (u32::from(c), true)
            }
            None => (REPLACEMENT_CHARACTER, false),
        },
        Err(e) => {
            let valid = e.valid_up_to();
            if valid > 0 {
                if let Some(c) = window
                    .get(..valid)
                    .and_then(|prefix| std::str::from_utf8(prefix).ok())
                    .and_then(|prefix| prefix.chars().next())
                {
                    *begin = start + c.len_utf8() - 1;
                    return (u32::from(c), true);
                }
            }
            // The first sequence is bad: consume the maximal subpart, the way
            // ICU does. A truncated sequence at the end is consumed whole.
            let consumed = e.error_len().unwrap_or(window.len()).max(1);
            *begin = start + consumed - 1;
            (REPLACEMENT_CHARACTER, false)
        }
    }
}

/// Reads one UTF-16 code point at `*begin`, like `base::ReadUnicodeCharacter`
/// on UTF-16. A lone or misordered surrogate fails and leaves `*begin` alone.
fn read_utf16_lossy(spec: &[u16], begin: &mut usize) -> (u32, bool) {
    let start = *begin;
    let Some(&unit) = spec.get(start) else {
        return (REPLACEMENT_CHARACTER, false);
    };
    if !(0xd800..=0xdfff).contains(&unit) {
        return (u32::from(unit), true);
    }
    let next = spec.get(start + 1).copied();
    match next {
        Some(trail) if (0xd800..=0xdbff).contains(&unit) && (0xdc00..=0xdfff).contains(&trail) => {
            let code_point =
                0x10000 + ((u32::from(unit) - 0xd800) << 10) + (u32::from(trail) - 0xdc00);
            *begin = start + 1;
            (code_point, true)
        }
        _ => (REPLACEMENT_CHARACTER, false),
    }
}

/// Appends `c` as `%XX`, with uppercase hex digits, like `AppendEscapedChar`.
pub(crate) fn append_escaped_char(c: u8, output: &mut CanonOutput) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    output.push_back(b'%');
    output.push_back(HEX.get(usize::from(c >> 4)).copied().unwrap_or(b'0'));
    output.push_back(HEX.get(usize::from(c & 0x0f)).copied().unwrap_or(b'0'));
}

/// The UTF-8 bytes of `code_point` (the same bytes as `DoAppendUtf8`), and how
/// many of the four are used.
fn utf8_bytes(code_point: u32) -> ([u8; 4], usize) {
    if code_point <= 0x7f {
        ([code_point as u8, 0, 0, 0], 1)
    } else if code_point <= 0x7ff {
        (
            [
                (0xc0 | (code_point >> 6)) as u8,
                (0x80 | (code_point & 0x3f)) as u8,
                0,
                0,
            ],
            2,
        )
    } else if code_point <= 0xffff {
        (
            [
                (0xe0 | (code_point >> 12)) as u8,
                (0x80 | ((code_point >> 6) & 0x3f)) as u8,
                (0x80 | (code_point & 0x3f)) as u8,
                0,
            ],
            3,
        )
    } else {
        (
            [
                (0xf0 | (code_point >> 18)) as u8,
                (0x80 | ((code_point >> 12) & 0x3f)) as u8,
                (0x80 | ((code_point >> 6) & 0x3f)) as u8,
                (0x80 | (code_point & 0x3f)) as u8,
            ],
            4,
        )
    }
}

/// Appends the UTF-8 bytes of `code_point`, like `AppendUtf8Value`.
pub(crate) fn append_utf8_value(code_point: u32, output: &mut CanonOutput) {
    let (bytes, len) = utf8_bytes(code_point);
    for &byte in bytes.iter().take(len) {
        output.push_back(byte);
    }
}

/// Appends the UTF-8 bytes of `code_point`, each one escaped, like
/// `AppendUtf8EscapedValue`.
pub(crate) fn append_utf8_escaped_value(code_point: u32, output: &mut CanonOutput) {
    let (bytes, len) = utf8_bytes(code_point);
    for &byte in bytes.iter().take(len) {
        append_escaped_char(byte, output);
    }
}

/// Appends `code_point` as one or two UTF-16 units, like `AppendUtf16Value`.
pub(crate) fn append_utf16_value(code_point: u32, output: &mut CanonOutputT<u16>) {
    if code_point > 0xffff {
        output.push_back(((code_point >> 10) + 0xd7c0) as u16);
        output.push_back(((code_point & 0x3ff) | 0xdc00) as u16);
    } else {
        output.push_back(code_point as u16);
    }
}

/// Reads one code point at `*begin` and appends it escaped as UTF-8. Returns
/// false when the input was not valid. Like `AppendUtf8EscapedChar`.
pub(crate) fn append_utf8_escaped_char<T: CanonChar>(
    spec: &[T],
    begin: &mut usize,
    output: &mut CanonOutput,
) -> bool {
    let (code_point, ok) = T::read_utf_char_lossy(spec, begin);
    append_utf8_escaped_value(code_point, output);
    ok
}

/// Appends `source` as UTF-8 with each character that is not of `ty` escaped,
/// like `AppendStringOfType`.
pub(crate) fn append_string_of_type<T: CanonChar>(source: &[T], ty: u8, output: &mut CanonOutput) {
    let mut i = 0;
    while i < source.len() {
        let code = source.get(i).map_or(0, |unit| unit.code());
        if code >= 0x80 {
            let (code_point, _) = T::read_utf_char_lossy(source, &mut i);
            append_utf8_escaped_value(code_point, output);
        } else {
            let uch = code as u8;
            if !is_char_of_type(uch, ty) {
                append_escaped_char(uch, output);
            } else {
                output.push_back(uch);
            }
        }
        i += 1;
    }
}

/// Appends `input` for an error message: non-ASCII and control characters and
/// spaces are escaped, like `AppendInvalidNarrowString`.
pub(crate) fn append_invalid_narrow_string<T: CanonChar>(input: &[T], output: &mut CanonOutput) {
    let mut i = 0;
    while i < input.len() {
        let uch = input.get(i).map_or(0, |unit| unit.code());
        if uch >= 0x80 {
            append_utf8_escaped_char(input, &mut i, output);
        } else if uch <= u32::from(b' ') || uch == 0x7f {
            append_escaped_char(uch as u8, output);
        } else {
            output.push_back(uch as u8);
        }
        i += 1;
    }
}

/// Converts UTF-16 to UTF-8, replacing bad input with U+FFFD. Returns false when
/// some input was bad. Like `ConvertUtf16ToUtf8`.
pub(crate) fn convert_utf16_to_utf8(input: &[u16], output: &mut CanonOutput) -> bool {
    let mut success = true;
    let mut i = 0;
    while i < input.len() {
        let (code_point, ok) = read_utf16_lossy(input, &mut i);
        success &= ok;
        append_utf8_value(code_point, output);
        i += 1;
    }
    success
}

/// Converts UTF-8 to UTF-16, replacing bad input with U+FFFD. Returns false when
/// some input was bad. Like `ConvertUtf8ToUtf16`.
pub(crate) fn convert_utf8_to_utf16(input: &[u8], output: &mut CanonOutputT<u16>) -> bool {
    let mut success = true;
    let mut i = 0;
    while i < input.len() {
        let (code_point, ok) = read_utf8_lossy(input, &mut i);
        success &= ok;
        append_utf16_value(code_point, output);
        i += 1;
    }
    success
}
