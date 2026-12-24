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

/// `base::TrimWhitespaceASCII(..., TRIM_ALL)`. Includes vertical tab, which
/// `str::trim_ascii` keeps.
pub fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C'])
}

#[cfg(test)]
mod tests {
    use super::*;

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
