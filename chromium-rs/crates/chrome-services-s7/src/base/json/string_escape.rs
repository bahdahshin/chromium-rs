// Copyright 2006-2008 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/json/string_escape.{h,cc}`.
//!
//! The C++ overloads that take `std::string_view` and `std::u16string_view` are
//! named [`escape_json_string`] and [`escape_json_string_utf16`], and likewise
//! for [`get_quoted_json_string`]. Input bytes are not required to be UTF-8.
//!
//! The UTF-8 decoding follows `base::ReadUnicodeCharacter` with the ICU
//! `CBU8_NEXT` macro. An ill-formed sequence gives one U+FFFD. The lead byte
//! and the continuation bytes that are valid before the error are consumed,
//! and decoding goes on at the first byte that is not part of the sequence.
//!
//! `IsValidCodepoint` in C++ rejects surrogates and values above U+10FFFF. The
//! decoded values here are always valid, so only the replacement path is
//! needed for invalid input.

/// `kReplacementCodePoint`.
const REPLACEMENT_CODE_POINT: u32 = 0xFFFD;

/// `EscapeSpecialCodePoint(code_point, dest)`: appends the escape for the few
/// characters that have a short form. Returns `false` for any other value.
fn escape_special_code_point(code_point: i64, dest: &mut String) -> bool {
    let escape = match code_point {
        0x08 => "\\b",
        0x0C => "\\f",
        0x0A => "\\n",
        0x0D => "\\r",
        0x09 => "\\t",
        0x5C => "\\\\",
        0x22 => "\\\"",
        // Escape < to prevent script execution. Escaping > is not necessary.
        0x3C => "\\u003C",
        // The line and paragraph separators are treated like a new line.
        0x2028 => "\\u2028",
        0x2029 => "\\u2029",
        _ => return false,
    };
    dest.push_str(escape);
    true
}

/// `base::StringAppendF(dest, "\\u%04X", value)`.
fn append_u16_escape(value: u32, dest: &mut String) {
    dest.push_str(&format!("\\u{value:04X}"));
}

/// `ReadUnicodeCharacter(src, &i, &code_point)` for UTF-8 bytes, with the
/// index advanced to the last byte read. `Err(())` is the replacement case.
/// On `Err`, exactly one byte (the lead byte) is consumed.
fn read_utf8_character(src: &[u8], index: &mut usize) -> Result<u32, ()> {
    let start = *index;
    let Some(&lead) = src.get(start) else {
        return Err(());
    };
    let len = src.len();
    let is_trail = |b: u8| (0x80..=0xBF).contains(&b);
    let i = start + 1;
    let decoded: Option<(u32, usize)> = if lead < 0x80 {
        Some((u32::from(lead), 1))
    } else if (0xC2..=0xDF).contains(&lead) && i < len && is_trail(src[i]) {
        Some((
            (u32::from(lead) & 0x1F) << 6 | (u32::from(src[i]) & 0x3F),
            2,
        ))
    } else if (0xE0..=0xEF).contains(&lead) && i + 1 < len {
        let t1 = src[i];
        let t1_ok = match lead {
            0xE0 => (0xA0..=0xBF).contains(&t1),
            0xED => (0x80..=0x9F).contains(&t1),
            _ => is_trail(t1),
        };
        if t1_ok && is_trail(src[i + 1]) {
            Some((
                (u32::from(lead) & 0x0F) << 12
                    | (u32::from(t1) & 0x3F) << 6
                    | (u32::from(src[i + 1]) & 0x3F),
                3,
            ))
        } else {
            None
        }
    } else if (0xF0..=0xF4).contains(&lead) && i + 2 < len {
        let t1 = src[i];
        let t1_ok = match lead {
            0xF0 => (0x90..=0xBF).contains(&t1),
            0xF4 => (0x80..=0x8F).contains(&t1),
            _ => is_trail(t1),
        };
        if t1_ok && is_trail(src[i + 1]) && is_trail(src[i + 2]) {
            Some((
                (u32::from(lead) & 0x07) << 18
                    | (u32::from(t1) & 0x3F) << 12
                    | (u32::from(src[i + 1]) & 0x3F) << 6
                    | (u32::from(src[i + 2]) & 0x3F),
                4,
            ))
        } else {
            None
        }
    } else {
        None
    };
    match decoded {
        Some((code_point, consumed)) => {
            *index = start + consumed - 1;
            Ok(code_point)
        }
        None => {
            // ICU's `U8_NEXT` reports U_SENTINEL and has consumed the lead byte
            // and the valid continuation bytes before the error. The C++ moves
            // back one byte, and the loop then moves forward one byte, so the
            // next read starts at the first byte that was not consumed.
            *index = start + icu_consumed_on_error(src, start);
            Err(())
        }
    }
}

/// Number of continuation bytes after the lead byte at `start` that ICU's
/// `U8_NEXT` has consumed when it reports an ill-formed sequence. The lead
/// byte itself is not counted, so the caller sets the index to `start` plus
/// this value.
fn icu_consumed_on_error(src: &[u8], start: usize) -> usize {
    let len = src.len();
    let Some(&lead) = src.get(start) else {
        return 0;
    };
    let i = start + 1;
    let is_trail = |b: u8| (0x80..=0xBF).contains(&b);
    match lead {
        0xE0..=0xEF => {
            // The first continuation byte is consumed if it is valid for this lead.
            let t1_ok = i < len
                && match lead {
                    0xE0 => (0xA0..=0xBF).contains(&src[i]),
                    0xED => (0x80..=0x9F).contains(&src[i]),
                    _ => is_trail(src[i]),
                };
            if t1_ok {
                1
            } else {
                0
            }
        }
        0xF0..=0xF4 => {
            let t1_ok = i < len
                && match lead {
                    0xF0 => (0x90..=0xBF).contains(&src[i]),
                    0xF4 => (0x80..=0x8F).contains(&src[i]),
                    _ => is_trail(src[i]),
                };
            if !t1_ok {
                0
            } else if i + 1 < len && is_trail(src[i + 1]) {
                2
            } else {
                1
            }
        }
        // A lead byte of 0xC2..=0xDF has one trail byte, which is never consumed
        // before an error.
        _ => 0,
    }
}

/// `ReadUnicodeCharacter(src, &i, &code_point)` for UTF-16 code units.
/// `Err(())` is the replacement case, and the index is not changed.
fn read_utf16_character(src: &[u16], index: &mut usize) -> Result<u32, ()> {
    let start = *index;
    let Some(&unit) = src.get(start) else {
        return Err(());
    };
    if (0xD800..=0xDFFF).contains(&unit) {
        // An unpaired or misplaced surrogate is invalid.
        let is_lead = (0xD800..=0xDBFF).contains(&unit);
        let next = src.get(start + 1).copied();
        match next {
            Some(trail) if is_lead && (0xDC00..=0xDFFF).contains(&trail) => {
                let code_point =
                    0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(trail) - 0xDC00);
                *index = start + 1;
                Ok(code_point)
            }
            _ => Err(()),
        }
    } else {
        Ok(u32::from(unit))
    }
}

/// `EscapeJSONStringImpl` over UTF-8 bytes.
///
/// Returns `true` when no replacement was needed.
fn escape_json_string_impl_utf8(str: &[u8], put_in_quotes: bool, dest: &mut String) -> bool {
    escape_json_string_impl(
        str.len(),
        |i| read_utf8_character(str, i),
        put_in_quotes,
        dest,
    )
}

/// `EscapeJSONStringImpl` over UTF-16 code units.
fn escape_json_string_impl_utf16(str: &[u16], put_in_quotes: bool, dest: &mut String) -> bool {
    escape_json_string_impl(
        str.len(),
        |i| read_utf16_character(str, i),
        put_in_quotes,
        dest,
    )
}

/// The loop of `EscapeJSONStringImpl`, with the reader as a parameter.
fn escape_json_string_impl(
    length: usize,
    mut read: impl FnMut(&mut usize) -> Result<u32, ()>,
    put_in_quotes: bool,
    dest: &mut String,
) -> bool {
    let mut did_replacement = false;
    if put_in_quotes {
        dest.push('"');
    }
    let mut i = 0;
    while i < length {
        let code_point = match read(&mut i) {
            Ok(code_point) => code_point,
            Err(()) => {
                did_replacement = true;
                REPLACEMENT_CODE_POINT
            }
        };
        let code_point_i64 = i64::from(code_point);
        if !escape_special_code_point(code_point_i64, dest) {
            // Escape the non-printing characters.
            if code_point < 32 {
                append_u16_escape(code_point, dest);
            } else if let Some(c) = char::from_u32(code_point) {
                dest.push(c);
            }
        }
        i += 1;
    }
    if put_in_quotes {
        dest.push('"');
    }
    !did_replacement
}

/// `EscapeJSONString(std::string_view, put_in_quotes, dest)`.
///
/// Appends the escaped UTF-8 to `dest`. Returns `false` if a byte or code unit
/// was replaced with U+FFFD.
pub fn escape_json_string(str: &[u8], put_in_quotes: bool, dest: &mut String) -> bool {
    escape_json_string_impl_utf8(str, put_in_quotes, dest)
}

/// `EscapeJSONString(std::u16string_view, put_in_quotes, dest)`.
pub fn escape_json_string_utf16(str: &[u16], put_in_quotes: bool, dest: &mut String) -> bool {
    escape_json_string_impl_utf16(str, put_in_quotes, dest)
}

/// `GetQuotedJSONString(std::string_view)`: the escaped text in double quotes.
pub fn get_quoted_json_string(str: &[u8]) -> String {
    let mut dest = String::with_capacity(str.len() + 2);
    escape_json_string_impl_utf8(str, true, &mut dest);
    dest
}

/// `GetQuotedJSONString(std::u16string_view)`.
pub fn get_quoted_json_string_utf16(str: &[u16]) -> String {
    let mut dest = String::with_capacity(str.len() + 2);
    escape_json_string_impl_utf16(str, true, &mut dest);
    dest
}

/// `EscapeBytesAsInvalidJSONString(std::string_view, put_in_quotes)`.
///
/// Every byte that is not printable ASCII is escaped as `\uXXXX` with the byte's
/// value. The output is not valid JSON when the input has non-ASCII bytes.
pub fn escape_bytes_as_invalid_json_string(str: &[u8], put_in_quotes: bool) -> String {
    let mut dest = String::with_capacity(str.len() + if put_in_quotes { 2 } else { 0 });
    if put_in_quotes {
        dest.push('"');
    }
    for &byte in str {
        // `char` is compared as a value in 0..=255 here. The C++ signed `char`
        // gives negative values for bytes above 0x7F, which match no special code
        // point, so both give the same result.
        if escape_special_code_point(i64::from(byte), &mut dest) {
            continue;
        }
        if !(32..=126).contains(&byte) {
            append_u16_escape(u32::from(byte), &mut dest);
        } else {
            dest.push(char::from(byte));
        }
    }
    if put_in_quotes {
        dest.push('"');
    }
    dest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `IsStringUTF8AllowingNoncharacters`, for the output of the escapers.
    fn is_utf8(text: &str) -> bool {
        std::str::from_utf8(text.as_bytes()).is_ok()
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// Escapes `input` as UTF-8, and checks the three forms the C++ test checks.
    fn check_utf8(input: &[u8], escaped: &[u8]) {
        let escaped = std::str::from_utf8(escaped).expect("expected text is UTF-8");
        let mut out = String::new();
        escape_json_string(input, false, &mut out);
        assert_eq!(escaped, out);
        assert!(is_utf8(&out));
        assert_eq!(format!("\"{escaped}\""), get_quoted_json_string(input));
    }

    fn check_utf16(input: &[u16], escaped: &[u8]) {
        let escaped = std::str::from_utf8(escaped).expect("expected text is UTF-8");
        let mut out = String::new();
        escape_json_string_utf16(input, false, &mut out);
        assert_eq!(escaped, out);
        assert!(is_utf8(&out));
        assert_eq!(
            format!("\"{escaped}\""),
            get_quoted_json_string_utf16(input)
        );
    }

    #[test]
    fn escape_utf8() {
        let cases: &[(&[u8], &[u8])] = &[
            (b"\x08\x01aZ\"\\wee", b"\\b\\u0001aZ\\\"\\\\wee"),
            (
                b"a\x08\x0c\n\r\t\x0b\x01\\.\"z",
                b"a\\b\\f\\n\\r\\t\\u000B\\u0001\\\\.\\\"z",
            ),
            // \xf0\xff is not a valid UTF-8 unit.
            (
                b"b\x0f\x7f\xf0\xff!",
                "b\\u000F\x7F\u{FFFD}\u{FFFD}!".as_bytes(),
            ),
            (b"c<>d", b"c\\u003C>d"),
            ("Hello\u{2028}world".as_bytes(), b"Hello\\u2028world"),
            ("\u{2029}purple".as_bytes(), b"\\u2029purple"),
            // Unicode non-characters pass through.
            ("\u{FDD0}".as_bytes(), "\u{FDD0}".as_bytes()),
            ("\u{FDDF}".as_bytes(), "\u{FDDF}".as_bytes()),
            ("\u{FDEF}".as_bytes(), "\u{FDEF}".as_bytes()),
            ("\u{FFFE}".as_bytes(), "\u{FFFE}".as_bytes()),
            ("\u{FFFF}".as_bytes(), "\u{FFFF}".as_bytes()),
            ("\u{1FFFE}".as_bytes(), "\u{1FFFE}".as_bytes()),
            ("\u{10FFFF}".as_bytes(), "\u{10FFFF}".as_bytes()),
        ];
        for (input, escaped) in cases {
            check_utf8(input, escaped);
        }

        // Quoting: the output is the same, with quotes added.
        let input = cases[0].0;
        let mut out = String::new();
        escape_json_string(input, false, &mut out);
        let mut out_quoted = String::new();
        escape_json_string(input, true, &mut out_quoted);
        assert_eq!(out.len() + 2, out_quoted.len());
        assert_eq!(out_quoted.find(&out), Some(1));

        // A NUL byte in the input is escaped as \u0000.
        let mut with_null = b"test\0".to_vec();
        with_null.extend_from_slice(input);
        let mut out = String::new();
        escape_json_string(&with_null, false, &mut out);
        assert_eq!(format!("test\\u0000{}", "\\b\\u0001aZ\\\"\\\\wee"), out);
    }

    #[test]
    fn ill_formed_sequences_give_one_replacement_per_sequence() {
        // ICU consumes the lead byte and the valid continuation bytes before
        // an error, so the whole prefix becomes one U+FFFD.
        let cases: &[(&[u8], &str)] = &[
            (b"\xE3\x81A", "\u{FFFD}A"),
            (b"\xE3\x81", "\u{FFFD}"),
            (b"\xE3A", "\u{FFFD}A"),
            (b"\xF0\x9F\x98A", "\u{FFFD}A"),
            (b"\xF0\x9FA", "\u{FFFD}A"),
            (b"\xF0\x9F", "\u{FFFD}"),
            // E0 requires a second byte of A0..BF, so 80 is not consumed.
            (b"\xE0\x80A", "\u{FFFD}\u{FFFD}A"),
            // A lone trail byte is one replacement.
            (b"\x81A", "\u{FFFD}A"),
        ];
        for (input, expected) in cases {
            let mut out = String::new();
            let replaced = escape_json_string(input, false, &mut out);
            assert_eq!(out, *expected, "input {input:?}");
            assert!(!replaced, "input {input:?}");
        }
    }

    #[test]
    fn escape_utf16() {
        let cases: &[(&str, &[u8])] = &[
            ("b\u{ffb1}\u{ff}", "b\u{ffb1}\u{ff}".as_bytes()),
            ("\u{8}\u{1}aZ\"\\wee", b"\\b\\u0001aZ\\\"\\\\wee"),
            (
                "a\u{8}\u{c}\n\r\t\u{b}\u{1}\\.\"z",
                b"a\\b\\f\\n\\r\\t\\u000B\\u0001\\\\.\\\"z",
            ),
            (
                "b\u{0f}\u{7f}\u{f0}\u{ff}!",
                "b\\u000F\u{7f}\u{f0}\u{ff}!".as_bytes(),
            ),
            ("c<>d", b"c\\u003C>d"),
            ("Hello\u{2028}world", b"Hello\\u2028world"),
            ("\u{2029}purple", b"\\u2029purple"),
            ("\u{FDD0}", "\u{FDD0}".as_bytes()),
            ("\u{FFFE}", "\u{FFFE}".as_bytes()),
            ("\u{1FFFE}", "\u{1FFFE}".as_bytes()),
            ("\u{10FFFF}", "\u{10FFFF}".as_bytes()),
        ];
        for (input, escaped) in cases {
            check_utf16(&utf16(input), escaped);
        }

        // Quoting and a NUL code unit.
        let input = utf16(cases[1].0);
        let mut out = String::new();
        escape_json_string_utf16(&input, false, &mut out);
        let mut out_quoted = String::new();
        escape_json_string_utf16(&input, true, &mut out_quoted);
        assert_eq!(out.len() + 2, out_quoted.len());
        assert_eq!(out_quoted.find(&out), Some(1));
        let mut with_null = utf16("test");
        with_null.push(0);
        with_null.extend_from_slice(&input);
        let mut out = String::new();
        escape_json_string_utf16(&with_null, false, &mut out);
        assert_eq!(format!("test\\u0000{}", "\\b\\u0001aZ\\\"\\\\wee"), out);
    }

    #[test]
    fn escape_utf16_non_characters_in_every_plane() {
        // U+xFFFE and U+xFFFF in each of the 17 planes pass through unchanged.
        for plane in 0..=0x10u32 {
            for low in [0xFFFEu32, 0xFFFF] {
                let code_point = char::from_u32(plane << 16 | low).expect("valid scalar");
                let text = code_point.to_string();
                let mut out = String::new();
                assert!(escape_json_string_utf16(&utf16(&text), false, &mut out));
                assert_eq!(text, out);
                check_utf8(text.as_bytes(), text.as_bytes());
            }
        }
    }

    #[test]
    fn escape_utf16_outside_bmp() {
        // {a, U+10300, !}, SMP.
        let mut out = String::new();
        assert!(escape_json_string_utf16(
            &[u16::from(b'a'), 0xD800, 0xDF00, u16::from(b'!')],
            false,
            &mut out
        ));
        assert_eq!("a\u{10300}!", out);

        // {U+20021, U+2002B}, SIP.
        let mut out = String::new();
        assert!(escape_json_string_utf16(
            &[0xD840, 0xDC21, 0xD840, 0xDC2B],
            false,
            &mut out
        ));
        assert_eq!("\u{20021}\u{2002B}", out);

        // {?, U+D800, @}, a lone surrogate.
        let mut out = String::new();
        assert!(!escape_json_string_utf16(
            &[u16::from(b'?'), 0xD800, u16::from(b'@')],
            false,
            &mut out
        ));
        assert_eq!("?\u{FFFD}@", out);
    }

    #[test]
    fn escape_bytes() {
        let cases: &[(&[u8], &str)] = &[
            (b"b\x0f\x7f\xf0\xff!", "b\\u000F\\u007F\\u00F0\\u00FF!"),
            (
                b"\xe5\xc4\x4f\x05\xb6\xfd",
                "\\u00E5\\u00C4O\\u0005\\u00B6\\u00FD",
            ),
        ];
        for (input, escaped) in cases {
            assert!(std::str::from_utf8(input).is_err());
            assert_eq!(*escaped, escape_bytes_as_invalid_json_string(input, false));
            assert_eq!(
                format!("\"{escaped}\""),
                escape_bytes_as_invalid_json_string(input, true)
            );
        }
        // Bytes 0xAB and 0x9F are continuation bytes with no lead byte.
        let embed_null = [0xab, 0x39, 0x00, 0x9f, 0xab];
        assert_eq!(
            "\\u00AB9\\u0000\\u009F\\u00AB",
            escape_bytes_as_invalid_json_string(&embed_null, false)
        );
    }
}
