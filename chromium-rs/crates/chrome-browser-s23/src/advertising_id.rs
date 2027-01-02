// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/login/oobe_quick_start/connectivity/advertising_id.{h,cc}`:
//! the six random bytes that identify a device during Quick Start.
//!
//! ## Differences from the C++
//! - `crypto::RandBytes` is the [`SecureRandom`] that the caller passes to
//!   [`AdvertisingId::new_random`].
//! - `QS_LOG` messages are not logged.
//! - `operator<<` is the [`std::fmt::Display`] implementation.

use std::fmt;

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use third_party_api::crypto::SecureRandom;

/// The length in bytes. It is 6, to match the format that SmartSetup on
/// Android uses.
pub const ADVERTISING_ID_LENGTH: usize = 6;

/// `ash::quick_start::AdvertisingId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvertisingId {
    bytes: [u8; ADVERTISING_ID_LENGTH],
}

impl AdvertisingId {
    /// `AdvertisingId()`: random bytes from `rng`, as `crypto::RandBytes`.
    pub fn new_random(rng: &dyn SecureRandom) -> Self {
        let mut bytes = [0; ADVERTISING_ID_LENGTH];
        rng.fill(&mut bytes);
        Self { bytes }
    }

    /// `AdvertisingId(bytes)`: the given bytes.
    pub fn from_bytes(bytes: [u8; ADVERTISING_ID_LENGTH]) -> Self {
        Self { bytes }
    }

    /// `ParseFromBase64`: decodes the url-encoded text without padding.
    /// `None` if the text is not valid, or does not decode to 6 bytes.
    pub fn parse_from_base64(encoded_advertising_id: &str) -> Option<Self> {
        let decoded = base64url_decode(
            encoded_advertising_id,
            Base64UrlDecodePolicy::DisallowPadding,
        )?;
        let bytes: [u8; ADVERTISING_ID_LENGTH] = decoded.try_into().ok()?;
        Some(Self { bytes })
    }

    /// `AsBytes()`.
    pub fn as_bytes(&self) -> &[u8; ADVERTISING_ID_LENGTH] {
        &self.bytes
    }

    /// `GetDisplayCode()`: a 3-digit code from the first two bytes. It is
    /// appended to the EndpointInfo display name to help the user tell devices
    /// apart.
    pub fn get_display_code(&self) -> String {
        let high = u32::from(self.bytes[0]);
        let low = u32::from(self.bytes[1]);
        let x = (high << 8) + low;
        format!("{:03}", x % 1000)
    }
}

impl fmt::Display for AdvertisingId {
    /// `ToString()`: url-encoded without padding. 6 bytes become 8 characters.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base64url_encode(&self.bytes, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fills with the bytes 7, 8, 9, ... in order.
    struct CountingRandom;

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = 7 + i as u8;
            }
        }
    }

    #[test]
    fn to_string_is_url_encoded_without_padding() {
        let id = AdvertisingId::from_bytes([0, 1, 2, 3, 4, 5]);
        assert_eq!(id.to_string(), "AAECAwQF");
    }

    #[test]
    fn parse_round_trip() {
        let id = AdvertisingId::parse_from_base64("AAECAwQF");
        assert_eq!(id, Some(AdvertisingId::from_bytes([0, 1, 2, 3, 4, 5])));
    }

    #[test]
    fn parse_refuses_padding() {
        assert_eq!(AdvertisingId::parse_from_base64("AAECAwQ="), None);
    }

    #[test]
    fn parse_refuses_wrong_length() {
        // Three bytes.
        assert_eq!(AdvertisingId::parse_from_base64("AAEC"), None);
    }

    #[test]
    fn parse_refuses_standard_alphabet() {
        assert_eq!(AdvertisingId::parse_from_base64("+/+/+/+/"), None);
    }

    #[test]
    fn display_code_uses_the_first_two_bytes() {
        assert_eq!(
            AdvertisingId::from_bytes([1, 2, 0, 0, 0, 0]).get_display_code(),
            "258"
        );
        assert_eq!(
            AdvertisingId::from_bytes([0xFF, 0xFF, 0, 0, 0, 0]).get_display_code(),
            "535"
        );
        assert_eq!(
            AdvertisingId::from_bytes([0, 0, 0, 0, 0, 0]).get_display_code(),
            "000"
        );
    }

    #[test]
    fn random_uses_the_random_source() {
        let id = AdvertisingId::new_random(&CountingRandom);
        assert_eq!(id.as_bytes(), &[7, 8, 9, 10, 11, 12]);
    }
}
