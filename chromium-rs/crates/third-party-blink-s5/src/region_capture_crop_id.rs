// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/region_capture_crop_id.h` and `.cc`.
//!
//! `base::Uuid` is not in any crate. A UUID is taken and returned as its
//! canonical lowercase text, as `base::Uuid::AsLowercaseString` gives it. The
//! empty text is the empty (invalid) UUID. Text that is not a canonical UUID
//! is not checked, as the C++ does not check it either.

use chromium_base::token::Token;

/// `RegionCaptureCropId`: a strong alias of `base::Token`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionCaptureCropId(pub Token);

/// Converts a UUID in its lowercase text form to a `Token`. The empty text
/// (an invalid UUID) gives the empty token.
pub fn guid_to_token(guid: &str) -> Token {
    if guid.is_empty() {
        return Token::default();
    }
    let hex: String = guid.chars().filter(|&c| c != '-').collect();
    debug_assert_eq!(hex.len(), 32);
    let high = parse_hex_half(hex.get(0..16));
    let low = parse_hex_half(hex.get(16..32));
    Token { high, low }
}

fn parse_hex_half(text: Option<&str>) -> u64 {
    let parsed = text.and_then(|t| u64::from_str_radix(t, 16).ok());
    debug_assert!(parsed.is_some());
    parsed.unwrap_or(0)
}

/// Converts a `Token` to a UUID in its lowercase text form, 8-4-4-4-12 hex
/// digits.
pub fn token_to_guid(token: Token) -> String {
    let hex = format!("{:016x}{:016x}", token.high, token.low);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{SystemRandom, UnguessableToken};

    #[test]
    fn guid_to_token_test() {
        assert_eq!(
            guid_to_token("21abd97f-73e8-4b88-9389-a9fee6abda5e"),
            Token {
                high: 0x21ab_d97f_73e8_4b88,
                low: 0x9389_a9fe_e6ab_da5e,
            }
        );
        assert_eq!(
            guid_to_token("00000000-0000-0000-0000-000000000000"),
            Token { high: 0, low: 0 }
        );
        assert_eq!(
            guid_to_token("ffffffff-ffff-ffff-ffff-ffffffffffff"),
            Token {
                high: u64::MAX,
                low: u64::MAX,
            }
        );
        // The empty UUID is not of the expected format. Its token is empty.
        assert_eq!(guid_to_token(""), Token::default());
    }

    #[test]
    fn token_to_guid_test() {
        let token = Token {
            high: 0x21ab_d97f_73e8_4b88,
            low: 0x9389_a9fe_e6ab_da5e,
        };
        assert_eq!(token_to_guid(token), "21abd97f-73e8-4b88-9389-a9fee6abda5e");
        assert_eq!(
            token_to_guid(Token { high: 0, low: 0 }),
            "00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(
            token_to_guid(Token {
                high: u64::MAX,
                low: u64::MAX,
            }),
            "ffffffff-ffff-ffff-ffff-ffffffffffff"
        );
    }

    #[test]
    fn random_round_trip_conversion() {
        // Token -> GUID -> Token.
        let token = UnguessableToken::create(&SystemRandom).token();
        assert_eq!(token, guid_to_token(&token_to_guid(token)));

        // GUID -> Token -> GUID, for a random version 4 UUID: the version
        // nibble is 4 and the variant bits are 10xx.
        let random = UnguessableToken::create(&SystemRandom).token();
        let version_4 = Token {
            high: (random.high & !0xf000) | 0x4000,
            low: (random.low & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000,
        };
        let guid = token_to_guid(version_4);
        assert_eq!(guid, token_to_guid(guid_to_token(&guid)));
    }
}
