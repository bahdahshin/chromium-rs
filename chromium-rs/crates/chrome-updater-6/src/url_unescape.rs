// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::UnescapeURLComponent` that the tag parser uses.
//!
//! The parser asks for three rules: SPACES, PATH_SEPARATORS and
//! URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS. With those rules, every ASCII
//! code point from 0x20 up is unescaped, and control characters stay as `%XX`.
//! A non-ASCII code point is unescaped unless it is on the spoofing list below.
//! A `%XX` byte that is not part of valid UTF-8 is always unescaped, as in
//! base. The output is raw bytes, so it can be invalid UTF-8.

/// Returns the byte of `%XX` at `index`, if there is one. The check
/// `index + 2 < len` is the same as base's `(index + 2) >= size` test.
fn escaped_byte_at(bytes: &[u8], index: usize) -> Option<u8> {
    if index.checked_add(2)? >= bytes.len() {
        return None;
    }
    if bytes.get(index) != Some(&b'%') {
        return None;
    }
    let high = hex_value(*bytes.get(index + 1)?)?;
    let low = hex_value(*bytes.get(index + 2)?)?;
    Some(high * 16 + low)
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Returns true for code points that base refuses to unescape. Only
/// non-ASCII code points reach this check.
fn is_spoofing_code_point(cp: u32) -> bool {
    matches!(
        cp,
        // Bidi controls, RFC 3987 section 4.1 and TR9.
        0x200E | 0x200F | 0x202A..=0x202E | 0x061C | 0x2066..=0x2069
        // Lock emoji.
        | 0x1F50F | 0x1F510 | 0x1F512 | 0x1F513
        // Spaces, which could scroll text out of view.
        | 0x0085 | 0x00A0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029
        | 0x202F | 0x205F | 0x3000 | 0x2800
        // Default ignorable and format characters, crbug.com/824715.
        | 0x00AD | 0x034F | 0x0600..=0x0605 | 0x06DD | 0x070F | 0x08E2
        | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180E
        | 0x200B..=0x200D | 0x2060..=0x2065 | 0x206A..=0x206F | 0x3164
        | 0xFFF0..=0xFFF8 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB
        | 0x110BD | 0x110CD | 0x13430..=0x13438 | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF
    )
}

/// Same as base's `ShouldUnescapeCodePoint` for the rules the parser uses.
fn should_unescape(c: char) -> bool {
    let cp = u32::from(c);
    if cp < 0x80 {
        return cp >= 0x20;
    }
    !is_spoofing_code_point(cp)
}

/// Decodes the first UTF-8 character in `seq`. Returns its byte length and
/// the character. Returns `None` if the bytes are not valid UTF-8 at the start.
fn first_char(seq: &[u8]) -> Option<(usize, char)> {
    let first = *seq.first()?;
    let len = match first {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let head = seq.get(..len)?;
    let c = std::str::from_utf8(head).ok()?.chars().next()?;
    Some((len, c))
}

/// Unescapes `text` the way `base::UnescapeURLComponent` does with the rules
/// used by the tag parser.
pub fn unescape_url_component(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        let Some(first) = escaped_byte_at(bytes, i) else {
            out.push(c);
            i += 1;
            continue;
        };

        // A UTF-8 lead byte takes the following escaped trail bytes with it.
        let mut seq = [first, 0, 0, 0];
        let mut count = 1;
        if first & 0xC0 == 0xC0 {
            while count < seq.len() {
                match escaped_byte_at(bytes, i + 3 * count) {
                    Some(b) if b & 0xC0 == 0x80 => {
                        if let Some(slot) = seq.get_mut(count) {
                            *slot = b;
                        }
                        count += 1;
                    }
                    _ => break,
                }
            }
        }

        match first_char(seq.get(..count).unwrap_or_default()) {
            Some((len, ch)) => {
                let end = i + 3 * len;
                if should_unescape(ch) {
                    out.extend_from_slice(seq.get(..len).unwrap_or_default());
                } else {
                    // Keep the escapes exactly as written.
                    out.extend_from_slice(bytes.get(i..end).unwrap_or_default());
                }
                i = end;
            }
            None => {
                // Not valid UTF-8: base still unescapes the single byte.
                out.push(first);
                i += 3;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_spaces() {
        assert_eq!(b"a b".to_vec(), unescape_url_component("a%20b"));
        assert_eq!(b"a&b=c/d".to_vec(), unescape_url_component("a%26b%3Dc%2Fd"));
        assert_eq!(b"abc".to_vec(), unescape_url_component("abc"));
    }

    #[test]
    fn control_characters_stay_escaped() {
        assert_eq!(b"%0A".to_vec(), unescape_url_component("%0A"));
        assert_eq!(b"%1F%00".to_vec(), unescape_url_component("%1F%00"));
    }

    #[test]
    fn utf8_is_unescaped() {
        assert_eq!(
            "रहा".as_bytes().to_vec(),
            unescape_url_component("%E0%A4%B0%E0%A4%B9%E0%A4%BE")
        );
    }

    #[test]
    fn spoofing_code_points_stay_escaped() {
        // U+200E LEFT-TO-RIGHT MARK and U+3000 IDEOGRAPHIC SPACE.
        assert_eq!(
            b"%E2%80%8E%E3%80%80".to_vec(),
            unescape_url_component("%E2%80%8E%E3%80%80")
        );
    }

    #[test]
    fn invalid_utf8_byte_is_unescaped() {
        assert_eq!(vec![0xE0, b'x'], unescape_url_component("%E0x"));
        assert_eq!(vec![0x80], unescape_url_component("%80"));
    }

    #[test]
    fn incomplete_escape_is_kept() {
        assert_eq!(b"%2".to_vec(), unescape_url_component("%2"));
        assert_eq!(b"%zz".to_vec(), unescape_url_component("%zz"));
    }
}
