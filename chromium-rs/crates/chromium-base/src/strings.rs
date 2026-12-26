// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! String helpers whose behaviour differs from the Rust standard library.

/// `base::StringToInt` and similar. One leading `+` is accepted. Whitespace,
/// empty input and overflow give `None`; C++ also returns a partial number then.
pub fn string_to_int<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.parse().ok()
}

/// `base::HexEncode`: upper case.
pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// `base::HexStringToBytes`: either case, even length, not empty.
pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect();
    let digits = digits?;
    if digits.is_empty() || !digits.len().is_multiple_of(2) {
        return None;
    }
    let pairs = digits.chunks_exact(2);
    Some(pairs.map(|p| p.iter().fold(0, |n, d| n << 4 | d)).collect())
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `base::Base64Encode`: standard alphabet, padded.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = (0..3).fold(0u32, |n, i| {
            n << 8 | u32::from(chunk.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            let digit = (word >> (18 - 6 * i)) & 63;
            match BASE64.get(digit as usize) {
                Some(&c) if i <= chunk.len() => out.push(char::from(c)),
                _ => out.push('='),
            }
        }
    }
    out
}

/// `base::Base64Decode` in its default strict mode: padding is required, and
/// whitespace and non-zero spare bits are errors.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let body = bytes
        .strip_suffix(b"==")
        .or_else(|| bytes.strip_suffix(b"="))
        .unwrap_or(bytes);
    let mut out = Vec::new();
    let (mut word, mut bits) = (0u32, 0);
    for byte in body {
        let digit = BASE64.iter().position(|c| c == byte)?;
        word = word << 6 | u32::try_from(digit).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from(word >> bits).ok()?);
            word &= (1 << bits) - 1;
        }
    }
    (word == 0).then_some(out)
}

/// `base::Base64Decode` with `Base64DecodePolicy::kForgiving`, as the web
/// platform does it: whitespace is removed, padding may be left out, and spare
/// bits are ignored.
pub fn base64_decode_forgiving(text: &str) -> Option<Vec<u8>> {
    let mut text = text.replace([' ', '\t', '\n', '\r', '\x0C'], "");
    if text.len().is_multiple_of(4) {
        for _ in 0..2 {
            text.truncate(text.strip_suffix('=').unwrap_or(&text).len());
        }
    }
    // Without its spare bits, the last digit is one that strict decoding takes.
    let spare = match text.len() % 4 {
        0 => 1,
        2 => 16,
        3 => 4,
        _ => return None,
    };
    if spare > 1 {
        let digit = BASE64
            .iter()
            .position(|c| text.as_bytes().last() == Some(c))?;
        text.pop();
        text.push(char::from(*BASE64.get(digit - digit % spare)?));
        text.push_str(if spare == 16 { "==" } else { "=" });
    }
    base64_decode(&text)
}

/// `base::Base64UrlEncode` with `INCLUDE_PADDING` or `OMIT_PADDING`.
pub fn base64url_encode(bytes: &[u8], include_padding: bool) -> String {
    let mut out = base64_encode(bytes).replace('+', "-").replace('/', "_");
    if !include_padding {
        out.truncate(out.trim_end_matches('=').len());
    }
    out
}

/// `base::Base64UrlDecodePolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base64UrlDecodePolicy {
    RequirePadding,
    IgnorePadding,
    DisallowPadding,
}

/// `base::Base64UrlDecode`.
pub fn base64url_decode(text: &str, policy: Base64UrlDecodePolicy) -> Option<Vec<u8>> {
    let missing = (4 - text.len() % 4) % 4;
    let refused = match policy {
        Base64UrlDecodePolicy::RequirePadding => missing > 0,
        Base64UrlDecodePolicy::IgnorePadding => false,
        Base64UrlDecodePolicy::DisallowPadding => text.contains('='),
    };
    if refused || text.contains(['+', '/']) {
        return None;
    }
    let text = text.replace('-', "+").replace('_', "/") + &"=".repeat(missing);
    base64_decode(&text)
}

/// `base::TrimWhitespaceASCII(..., TRIM_ALL)`. Includes vertical tab, which
/// `str::trim_ascii` keeps.
pub fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C'])
}

/// `base::IsStringUTF8`: valid UTF-8 with no noncharacter, which are U+FDD0 to
/// U+FDEF and the last two code points of each plane.
///
/// `base::IsStringUTF8AllowingNoncharacters` is `std::str::from_utf8`.
#[must_use]
pub fn is_string_utf8(bytes: impl AsRef<[u8]>) -> bool {
    std::str::from_utf8(bytes.as_ref()).is_ok_and(|text| {
        !text.chars().any(|c| {
            let code = u32::from(c);
            (0xFDD0..=0xFDEF).contains(&code) || code & 0xFFFE == 0xFFFE
        })
    })
}

/// `base::MatchPattern` (base/strings/pattern.h). `*` matches any run of
/// characters, and `?` matches zero or one character. A backslash escapes the
/// character after it. The match is case sensitive.
///
/// Both arguments are UTF-8. An invalid sequence in `string` is one character
/// that only a wildcard matches, and one in `pattern` matches nothing.
#[must_use]
pub fn match_pattern(string: impl AsRef<[u8]>, pattern: impl AsRef<[u8]>) -> bool {
    let string = pattern_chars(string.as_ref());
    let pattern = pattern_chars(pattern.as_ref());
    let (mut string, mut pattern) = (string.as_slice(), pattern.as_slice());
    loop {
        // `EatWildcards`: the most characters that the wildcards can skip, or
        // `None` when there is a `*`, which skips any number.
        let literal = pattern
            .iter()
            .position(|&c| !is_wildcard(c))
            .unwrap_or(pattern.len());
        let (wildcards, rest) = pattern.split_at(literal);
        let max_distance = (!wildcards.contains(&Some('*'))).then_some(literal);
        match search_for_chars(rest, string, max_distance) {
            Some(([], _)) => return true,
            Some(next) => (pattern, string) = next,
            None => return false,
        }
    }
}

/// The characters of a UTF-8 string, with `None` for an invalid sequence.
fn pattern_chars(bytes: &[u8]) -> Vec<Option<char>> {
    let mut chars = Vec::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        chars.extend(chunk.valid().chars().map(Some));
        if !chunk.invalid().is_empty() {
            chars.push(None);
        }
    }
    chars
}

fn is_wildcard(c: Option<char>) -> bool {
    matches!(c, Some('*' | '?'))
}

/// Characters, with `None` for an invalid UTF-8 sequence.
type PatternChars = [Option<char>];

/// `SearchForChars`: finds the part of `pattern` before its next wildcard in
/// `string`, at most `max_distance` characters from the start. Returns what is
/// left of both. The end of the pattern matches only the end of the string.
fn search_for_chars<'p, 's>(
    pattern: &'p PatternChars,
    string: &'s PatternChars,
    max_distance: Option<usize>,
) -> Option<(&'p PatternChars, &'s PatternChars)> {
    let starts = max_distance.map_or(string.len(), |max| max.min(string.len()));
    'start: for start in 0..=starts {
        let (mut p, mut s) = (pattern, string.get(start..)?);
        let mut escape = false;
        while let Some((&c, p_next)) = p.split_first() {
            if !escape && is_wildcard(c) {
                return Some((p, s));
            }
            if !escape && c == Some('\\') {
                escape = true;
                p = p_next;
                continue;
            }
            escape = false;
            // At the end of the string a later start cannot match either.
            let (&found, s_next) = s.split_first()?;
            if c.is_none() || found != c {
                continue 'start;
            }
            (p, s) = (p_next, s_next);
        }
        if s.is_empty() {
            return Some((p, s));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_forgiving() {
        for (text, expected) in [
            ("", Some(&b""[..])),
            ("YQ==", Some(b"a")),
            ("YQ", Some(b"a")),
            ("Y Q\n=\x0C=", Some(b"a")),
            ("YR==", Some(b"a")),
            ("YWI", Some(b"ab")),
            ("YWJ=", Some(b"ab")),
            ("YWJj", Some(b"abc")),
            ("YQ=", None),
            ("Y", None),
            ("YWJjY", None),
            ("YWJj====", None),
            ("Y===", None),
            ("====", None),
            ("YQ\x0B", None),
            ("Y-==", None),
        ] {
            let expected = expected.map(<[u8]>::to_vec);
            assert_eq!(expected, base64_decode_forgiving(text), "{text}");
        }
    }

    /// The cases of `base64url_unittest.cc`.
    #[test]
    fn base64url() {
        use Base64UrlDecodePolicy::*;
        assert_eq!("", base64url_encode(b"", true));
        assert_eq!("aGVsbG8_d29ybGQ=", base64url_encode(b"hello?world", true));
        assert_eq!("aGVsbG8_d29ybGQ", base64url_encode(b"hello?world", false));
        assert_eq!("fn5-", base64url_encode(b"~~~", true));
        let world = Some(b"hello?world".to_vec());
        for (text, policy, expected) in [
            ("aGVsbG8_d29ybGQ=", RequirePadding, &world),
            ("aGVsbG8_d29ybGQ", RequirePadding, &None),
            ("aGVsbG8_d29ybGQ=", IgnorePadding, &world),
            ("aGVsbG8_d29ybGQ", IgnorePadding, &world),
            ("aGVsbG8_d29ybGQ=", DisallowPadding, &None),
            ("aGVsbG8_d29ybGQ", DisallowPadding, &world),
            ("aGVsbG8/d29ybGQ=", IgnorePadding, &None),
            ("//==", IgnorePadding, &None),
        ] {
            assert_eq!(expected, &base64url_decode(text, policy), "{text}");
        }
    }

    #[test]
    fn integers() {
        assert_eq!(Some(-12), string_to_int::<i32>("-12"));
        assert_eq!(Some(7), string_to_int::<i32>("+7"));
        for bad in ["", " 1", "1 ", "++1", "+-1", "1x", "99999999999"] {
            assert_eq!(None, string_to_int::<i32>(bad), "{bad}");
        }
        assert_eq!(None, string_to_int::<u32>("-1"));
    }

    #[test]
    fn hex() {
        assert_eq!("0AFF", hex_encode(&[10, 255]));
        assert_eq!(Some(vec![10, 255]), hex_decode("0aFF"));
        assert_eq!(
            (None, None, None),
            (hex_decode(""), hex_decode("1"), hex_decode("0x"))
        );
    }

    #[test]
    fn base64() {
        for (plain, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(encoded, base64_encode(plain.as_bytes()));
            assert_eq!(Some(plain.as_bytes().to_vec()), base64_decode(encoded));
        }
        for bad in ["Zg", "Zg=", "Zh==", "Z===", "====", "Zm9v\n", "Zm=v"] {
            assert_eq!(None, base64_decode(bad), "{bad}");
        }
    }

    // StringUtilTest.MatchPatternTest of base/strings/pattern_unittest.cc.
    #[test]
    fn match_pattern_test() {
        assert!(match_pattern(b"www.google.com", b"*.com"));
        assert!(match_pattern(b"www.google.com", b"*"));
        assert!(!match_pattern(b"www.google.com", b"www*.g*.org"));
        assert!(match_pattern(b"Hello", b"H?l?o"));
        assert!(!match_pattern(b"www.google.com", b"http://*)"));
        assert!(!match_pattern(b"www.msn.com", b"*.COM"));
        assert!(match_pattern(b"Hello*1234", b"He??o\\*1*"));
        assert!(!match_pattern(b"", b"*.*"));
        assert!(match_pattern(b"", b"*"));
        assert!(match_pattern(b"", b"?"));
        assert!(match_pattern(b"", b""));
        assert!(!match_pattern(b"Hello", b""));
        assert!(match_pattern(b"Hello*", b"Hello*"));
        assert!(match_pattern(b"abcd", b"*???"));
        assert!(!match_pattern(b"abcd", b"???"));
        assert!(match_pattern(b"abcb", b"a*b"));
        assert!(!match_pattern(b"abcb", b"a?b"));
        assert!(match_pattern(b"heart: \xe2\x99\xa0", b"*\xe2\x99\xa0"));
        assert!(match_pattern(b"heart: \xe2\x99\xa0.", b"heart: ?."));
        assert!(match_pattern(b"hearts: \xe2\x99\xa0\xe2\x99\xa0", b"*"));
        assert!(match_pattern(b"invalid: \xef\xbf\xbe", b"invalid: ?"));
        assert!(!match_pattern(b"\xf4\x90\x80\x80", b"\xf4\x90\x80\x80"));
        assert!(match_pattern(b"www.google.com", b"*.com"));
        assert!(match_pattern(b"Hello*1234", b"He??o\\*1*"));
        assert!(match_pattern(
            b"Hello",
            b"He********************************o"
        ));
        assert!(match_pattern(b"123456789012345678", b"?????????????????*"));
        assert!(match_pattern(b"aaaaaaaaaaab", b"a*a*a*a*a*a*a*a*a*a*a*b"));
    }

    // StringUtilTest.IsStringUTF8 and
    // StringUtilTest.IsStringUTF8AllowingNoncharacters of
    // base/strings/string_util_unittest.cc.
    #[test]
    fn is_string_utf8_test() {
        let valid: &[&[u8]] = &[
            b"abc",
            b"\xC2\x81",
            b"\xE1\x80\xBF",
            b"\xF1\x80\xA0\xBF",
            b"a\xC2\x81\xE1\x80\xBF\xF1\x80\xA0\xBF",
            b"\xEF\xBB\xBFabc",
            b"embedded\0null",
        ];
        for text in valid {
            assert!(is_string_utf8(text), "{text:x?}");
            assert!(std::str::from_utf8(text).is_ok(), "{text:x?}");
        }
        let invalid: &[&[u8]] = &[
            b"\xF0\x8F\xBF\xBE",
            b"\xED\xA0\x80\xED\xBF\xBF",
            b"\xED\xA0\x8F",
            b"\xED\xBF\xBF",
            b"\xC0\x80",
            b"\xC1\x80\xC1\x81",
            b"\xE0\x80\x80",
            b"\xE0\x82\x80",
            b"\xE0\x9F\xBF",
            b"\xF0\x80\x80\x8D",
            b"\xF0\x80\x82\x91",
            b"\xF0\x80\xA0\x80",
            b"\xF0\x8F\xBB\xBF",
            b"\xF8\x80\x80\x80\xBF",
            b"\xFC\x80\x80\x80\xA0\xA5",
            b"\xF4\x90\x80\x80",
            b"\xF8\xA0\xBF\x80\xBF",
            b"\xFC\x9C\xBF\x80\xBF\x80",
            b"\xFE\xFF",
            b"\xFF\xFE",
            b"caf\xE9",
            b"\xB0\xA1\xB0\xA2",
            b"\xA7\x41\xA6\x6E",
            b"\x93abc\x94",
            b"\xD9\xEE\xE4\xEE",
            b"\xE3\xE5\xE9\xDC",
            b"\x00\x00\xFE\xFF",
            b"\xFF\xFE\x00\x00",
        ];
        for text in invalid {
            assert!(!is_string_utf8(text), "{text:x?}");
            assert!(std::str::from_utf8(text).is_err(), "{text:x?}");
        }
        let last_two = (0..=0x10u32).flat_map(|plane| [plane << 16 | 0xFFFE, plane << 16 | 0xFFFF]);
        for code in [0xFDD0, 0xFDDF, 0xFDEF].into_iter().chain(last_two) {
            let text = char::from_u32(code).map(String::from).unwrap_or_default();
            assert!(!text.is_empty(), "U+{code:X}");
            assert!(!is_string_utf8(&text), "U+{code:X}");
            assert!(std::str::from_utf8(text.as_bytes()).is_ok());
        }
    }
}
