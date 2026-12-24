// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Byte-level helpers that `url/url_canon_internal.h` defines inline or in
//! `url_canon_internal.cc`.
//!
//! `url_util.cc` needs a few of them. That header is not part of this crate,
//! so the pieces needed here are written out again. Each one follows the C++
//! it copies, including the character table for component characters.

/// U+FFFD, the replacement character used for bad UTF-8.
pub(crate) const REPLACEMENT_CHARACTER: u32 = 0xFFFD;

/// True for characters that stay unescaped in encodeURIComponent output.
/// These are the `CHAR_COMPONENT` entries in `kSharedCharTypeTable`: ASCII
/// letters and digits, plus `! ( ) * - . _ ~`. The apostrophe is not in the
/// set, so it is escaped.
pub(crate) fn is_component_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'!' | b'(' | b')' | b'*' | b'-' | b'.' | b'_' | b'~')
}

pub(crate) fn is_hex_char(c: u8) -> bool {
    c.is_ascii_hexdigit()
}

/// The value of a hex digit. Callers check `is_hex_char` first.
pub(crate) fn hex_char_to_value(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// Decodes the `%XX` escape that starts at `*begin`.
///
/// On success the byte goes to `unescaped` and `*begin` moves to the last hex
/// digit, which is `begin + 2`. On failure `*begin` does not change. Failure
/// means there are not three characters left, or a digit is not hex.
pub(crate) fn decode_escaped(spec: &[u8], begin: &mut usize, unescaped: &mut u8) -> bool {
    let start = *begin;
    if start.saturating_add(3) > spec.len() {
        return false; // Not enough room for an escape.
    }
    let (Some(&first), Some(&second)) = (spec.get(start + 1), spec.get(start + 2)) else {
        return false;
    };
    if !is_hex_char(first) || !is_hex_char(second) {
        return false;
    }
    *unescaped = (hex_char_to_value(first) << 4) + hex_char_to_value(second);
    *begin += 2;
    true
}

/// Appends `c` as `%XX`, with uppercase hex digits.
pub(crate) fn append_escaped_char(c: u8, output: &mut String) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    output.push('%');
    output.push(char::from(HEX[usize::from(c >> 4)]));
    output.push(char::from(HEX[usize::from(c & 0x0f)]));
}

/// Reads one UTF-8 character from `bytes`, starting at `begin`, the way
/// `base::ReadUnicodeCharacter` with `ReadUtfCharLossy` does.
///
/// Returns `(code_point, last, ok)`. `last` is the index of the last byte
/// used, which is the value the C++ code leaves in its index. When the bytes
/// are not valid UTF-8, `ok` is false, the code point is U+FFFD, and the
/// bytes of one maximal invalid sequence are used. That is the same
/// consumption ICU's `U8_NEXT` does.
pub(crate) fn read_utf8_char_lossy(bytes: &[u8], begin: usize) -> (u32, usize, bool) {
    let window = bytes.get(begin..).unwrap_or(&[]);
    // The longest UTF-8 sequence is four bytes, so a four-byte window is enough.
    let window = window.get(..window.len().min(4)).unwrap_or(&[]);
    if window.is_empty() {
        return (REPLACEMENT_CHARACTER, begin, false);
    }
    let valid_len = match std::str::from_utf8(window) {
        Ok(_) => window.len(),
        Err(e) => e.valid_up_to(),
    };
    if valid_len > 0 {
        let first = window
            .get(..valid_len)
            .and_then(|prefix| std::str::from_utf8(prefix).ok())
            .and_then(|text| text.chars().next());
        if let Some(c) = first {
            return (u32::from(c), begin + c.len_utf8() - 1, true);
        }
    }
    let consumed = match std::str::from_utf8(window) {
        Err(e) => e.error_len().unwrap_or(window.len()),
        Ok(_) => window.len(),
    };
    (REPLACEMENT_CHARACTER, begin + consumed.max(1) - 1, false)
}

/// Appends a code point as one or two UTF-16 units, like `AppendUtf16Value`.
pub(crate) fn append_utf16_value(code_point: u32, output: &mut Vec<u16>) {
    if code_point > 0xffff {
        // A surrogate pair. The high unit is (cp >> 10) + 0xD7C0.
        output.push(((code_point >> 10) + 0xd7c0) as u16);
        output.push(((code_point & 0x3ff) | 0xdc00) as u16);
    } else {
        output.push(code_point as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_chars_match_the_table() {
        assert!(is_component_char(b'a'));
        assert!(is_component_char(b'Z'));
        assert!(is_component_char(b'~'));
        assert!(!is_component_char(b'\''));
        assert!(!is_component_char(b' '));
        assert!(!is_component_char(0x7f));
    }

    #[test]
    fn decode_escaped_needs_two_hex_digits() {
        let mut at = 0;
        let mut value = 0;
        assert!(decode_escaped(b"%7f", &mut at, &mut value));
        assert_eq!((2, 0x7f), (at, value));
        let mut at = 0;
        assert!(!decode_escaped(b"%7", &mut at, &mut value));
        assert_eq!(0, at);
        let mut at = 0;
        assert!(!decode_escaped(b"%g0", &mut at, &mut value));
    }

    #[test]
    fn append_escaped_uses_uppercase() {
        let mut out = String::new();
        append_escaped_char(0x7f, &mut out);
        assert_eq!("%7F", out);
    }

    #[test]
    fn utf8_reads_valid_and_invalid_sequences() {
        // U+597D, three bytes.
        assert_eq!((0x597d, 2, true), read_utf8_char_lossy(b"\xe5\xa5\xbd", 0));
        // E4 A0 is a bad prefix for E5, so the first two bytes are one error.
        assert_eq!(
            (0xfffd, 1, false),
            read_utf8_char_lossy(b"\xe4\xa0\xe5\xbd", 0)
        );
        // A truncated sequence at the end is one error.
        assert_eq!(
            (0xfffd, 3, false),
            read_utf8_char_lossy(b"\xe4\xa0\xe5\xbd", 2)
        );
    }

    #[test]
    fn utf16_surrogate_pair() {
        let mut out = Vec::new();
        append_utf16_value(0x1f600, &mut out);
        assert_eq!("\u{1f600}".encode_utf16().collect::<Vec<_>>(), out);
    }
}
