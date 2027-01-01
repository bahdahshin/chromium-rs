// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/continuous_search/common/title_validator.cc`.
//!
//! The functions replace control characters with whitespace, trim the ends,
//! collapse runs of whitespace into one space and cap the output length.

/// Based on frame.mojom `kMaxTitleChars`.
const MAX_LENGTH: usize = 4096;

/// `base::IsUnicodeWhitespace` for one UTF-16 code unit.
fn is_unicode_whitespace(c: u32) -> bool {
    matches!(
        c,
        0x0009..=0x000D
            | 0x0020
            | 0x0085
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// A unicode control character is any character in the set
/// `{[U0000, U0020), U007F}`. U000B LINE TABULATION is permitted, as in the
/// implementation of `blink::Document`'s canonicalized title.
fn is_unicode_whitespace_or_control(c: u32) -> bool {
    (c < 0x0020 || c == 0x007F || is_unicode_whitespace(c)) && c != 0x000B
}

/// The shared algorithm of `ValidateTitleT`. `is_space` tells whether a code
/// unit is whitespace or a control character, and `space` is the unit that a
/// run of such characters becomes.
fn validate_title_t<T: Copy>(input: &[T], is_space: impl Fn(T) -> bool, space: T) -> Vec<T> {
    let Some(first) = input.iter().position(|&c| !is_space(c)) else {
        return Vec::new();
    };
    // The index after the last character that is not whitespace or control.
    let last = input
        .iter()
        .rposition(|&c| !is_space(c))
        .map_or(first, |i| i + 1);
    let mut output = Vec::with_capacity((last - first).min(MAX_LENGTH));
    let mut in_whitespace = false;
    for &c in &input[first..last] {
        if is_space(c) {
            if !in_whitespace {
                in_whitespace = true;
                output.push(space);
            }
        } else {
            in_whitespace = false;
            output.push(c);
        }
        if output.len() == MAX_LENGTH {
            break;
        }
    }
    output
}

/// `continuous_search::ValidateTitleAscii`. Each byte is one character. The
/// C++ reads a `char` as a signed `wchar_t`, so the bytes 0x80 to 0xFF are
/// negative, and count as control characters. Each of them is replaced by a
/// space, as the other controls are.
pub fn validate_title_ascii(title: &[u8]) -> Vec<u8> {
    validate_title_t(
        title,
        |b| b >= 0x80 || is_unicode_whitespace_or_control(u32::from(b)),
        b' ',
    )
}

/// `continuous_search::ValidateTitle`, on UTF-16 code units.
pub fn validate_title(title: &[u16]) -> Vec<u16> {
    validate_title_t(
        title,
        |c| is_unicode_whitespace_or_control(u32::from(c)),
        0x0020,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii(input: &[u8]) -> Vec<u8> {
        validate_title_ascii(input)
    }

    fn wide(input: &[u16]) -> Vec<u16> {
        validate_title(input)
    }

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn trim() {
        assert_eq!(ascii(b"NULL"), b"NULL");
        assert_eq!(ascii(b" a "), b"a");
        assert_eq!(ascii(b" b"), b"b");
        assert_eq!(ascii(b"c "), b"c");
        assert_eq!(ascii(b"     "), b"");
        assert_eq!(ascii(b""), b"");
        assert_eq!(ascii(b"\0"), b"");
        assert_eq!(ascii(b" \x0B "), b"\x0B");
        // Tests all control characters.
        let input: Vec<u8> = [
            &b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F"[..],
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b" FOO ",
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F",
        ]
        .concat();
        assert_eq!(ascii(&input), b"FOO");
        // Tests all whitespace characters.
        assert_eq!(wide(&u16s("\u{A0}\u{3000}\t\r\u{c}\nBar")), u16s("Bar"));
    }

    #[test]
    fn collapse() {
        let input: Vec<u8> = [
            &b"a\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F"[..],
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b" ",
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F b",
        ]
        .concat();
        assert_eq!(ascii(&input), b"a b");
        // Collapse whitespace.
        assert_eq!(
            wide(&u16s("Foo\u{A0}\u{3000}\t\r\u{c}\nBar")),
            u16s("Foo Bar")
        );
    }

    #[test]
    fn collapse_and_trim() {
        let input: Vec<u8> = [
            &b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F"[..],
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b" a ",
            b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x7F\x0C\x0D\x0E\x0F b",
        ]
        .concat();
        assert_eq!(ascii(&input), b"a b");
        assert_eq!(
            wide(&u16s("\nFoo\u{A0}\u{3000}\t\r\u{c}\nBar\n")),
            u16s("Foo Bar")
        );
    }

    #[test]
    fn max_length_exceeded() {
        assert_eq!(ascii(&vec![b'a'; 4098]), vec![b'a'; 4096]);
        assert_eq!(
            wide(&vec![u16::from(b'b'); 5012]),
            vec![u16::from(b'b'); 4096]
        );
        // With collapse.
        let input: Vec<u8> = [vec![b'a'; 1000], vec![b' '; 500], vec![b'b'; 4000]].concat();
        let expected: Vec<u8> = [vec![b'a'; 1000], b" ".to_vec(), vec![b'b'; 3095]].concat();
        assert_eq!(ascii(&input), expected);
        // With trim.
        let input: Vec<u8> = [
            vec![b' '; 10],
            vec![b'a'; 2049],
            vec![b'b'; 3000],
            vec![b' '; 30],
        ]
        .concat();
        let expected: Vec<u8> = [vec![b'a'; 2049], vec![b'b'; 2047]].concat();
        assert_eq!(ascii(&input), expected);
        // With collapse and trim.
        let input: Vec<u8> = [
            vec![b' '; 10],
            vec![b'a'; 2049],
            vec![b' '; 1000],
            vec![b'b'; 3000],
            vec![b' '; 30],
        ]
        .concat();
        let expected: Vec<u8> = [vec![b'a'; 2049], b" ".to_vec(), vec![b'b'; 2046]].concat();
        assert_eq!(ascii(&input), expected);
    }

    #[test]
    fn max_length_avoided() {
        // With collapse.
        let input: Vec<u8> = [vec![b'a'; 1000], vec![b' '; 5000], vec![b'b'; 1000]].concat();
        let expected: Vec<u8> = [vec![b'a'; 1000], b" ".to_vec(), vec![b'b'; 1000]].concat();
        assert_eq!(ascii(&input), expected);
        // With trim.
        let input: Vec<u8> = [
            vec![b' '; 5000],
            vec![b'a'; 1024],
            vec![b'b'; 1024],
            vec![b' '; 5000],
        ]
        .concat();
        let expected: Vec<u8> = [vec![b'a'; 1024], vec![b'b'; 1024]].concat();
        assert_eq!(ascii(&input), expected);
        // With collapse and trim.
        let input: Vec<u16> = [
            vec![u16::from(b' '); 5000],
            vec![u16::from(b'a'); 2000],
            vec![u16::from(b' '); 1000],
            vec![u16::from(b'b'); 2000],
            vec![u16::from(b' '); 5000],
        ]
        .concat();
        let expected: Vec<u16> = [
            vec![u16::from(b'a'); 2000],
            vec![u16::from(b' ')],
            vec![u16::from(b'b'); 2000],
        ]
        .concat();
        assert_eq!(wide(&input), expected);
    }

    #[test]
    fn high_bytes_are_controls() {
        // Bytes from 0x80 are negative as `char`, so they become spaces.
        assert_eq!(ascii(b"a\xC3\xA9b"), b"a b");
    }
}
