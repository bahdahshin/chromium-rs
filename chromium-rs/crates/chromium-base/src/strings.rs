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
}
