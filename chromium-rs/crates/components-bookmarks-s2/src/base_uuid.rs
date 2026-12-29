// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `base::Uuid` from `base/uuid.h`. No crate has that class, so
//! this module has the parts of it that the bookmark code uses. It stores the
//! 16 bytes of the UUID, and the text form is lowercase, as in C++.
//!
//! The random value is passed in by the caller: `base::Uuid::GenerateRandomV4`
//! uses `base::RandomBytes`, which no crate has.

use std::fmt::Write as _;

/// `base::Uuid`. The default value is not valid, as in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uuid {
    bytes: [u8; 16],
    valid: bool,
}

impl Uuid {
    /// `base::Uuid::ParseLowercase`: parses the canonical lowercase form
    /// `8-4-4-4-12`. Anything else gives an invalid UUID.
    pub fn parse_lowercase(text: &str) -> Uuid {
        let invalid = Uuid::default();
        let b = text.as_bytes();
        if b.len() != 36 {
            return invalid;
        }
        let mut bytes = [0u8; 16];
        let mut out = 0usize;
        let mut i = 0usize;
        while i < b.len() {
            if matches!(i, 8 | 13 | 18 | 23) {
                if b[i] != b'-' {
                    return invalid;
                }
                i += 1;
                continue;
            }
            let hi = match hex_value(b[i]) {
                Some(v) => v,
                None => return invalid,
            };
            let lo = match b.get(i + 1).and_then(|&c| hex_value(c)) {
                Some(v) => v,
                None => return invalid,
            };
            match bytes.get_mut(out) {
                Some(slot) => *slot = (hi << 4) | lo,
                None => return invalid,
            }
            out += 1;
            i += 2;
        }
        Uuid { bytes, valid: true }
    }

    /// `base::Uuid::GenerateRandomV4`, with the 16 random bytes given by the
    /// caller. The version and variant bits are set as in RFC 4122.
    pub fn generate_random_v4(random: [u8; 16]) -> Uuid {
        let mut bytes = random;
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Uuid { bytes, valid: true }
    }

    /// `base::Uuid::is_valid`.
    pub fn is_valid(&self) -> bool {
        self.valid
    }

    /// `base::Uuid::AsLowercaseString`. An invalid UUID gives an empty string.
    pub fn as_lowercase_string(&self) -> String {
        if !self.valid {
            return String::new();
        }
        let mut out = String::with_capacity(36);
        for (i, byte) in self.bytes.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                out.push('-');
            }
            // Writing to a String cannot fail.
            let _ = write!(out, "{byte:02x}");
        }
        out
    }
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_lowercase_only() {
        let uuid = Uuid::parse_lowercase("2509a7dc-215d-52f7-a429-8d80431c6c75");
        assert!(uuid.is_valid());
        assert_eq!(
            uuid.as_lowercase_string(),
            "2509a7dc-215d-52f7-a429-8d80431c6c75"
        );
        assert!(!Uuid::parse_lowercase("2509A7DC-215D-52F7-A429-8D80431C6C75").is_valid());
        assert!(!Uuid::parse_lowercase("2509a7dc215d52f7a4298d80431c6c75").is_valid());
        assert!(!Uuid::parse_lowercase("").is_valid());
    }

    #[test]
    fn random_v4_sets_version_and_variant() {
        let uuid = Uuid::generate_random_v4([0xff; 16]);
        let text = uuid.as_lowercase_string();
        assert_eq!(text, "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert_eq!(text.as_bytes()[14], b'4');
    }
}
