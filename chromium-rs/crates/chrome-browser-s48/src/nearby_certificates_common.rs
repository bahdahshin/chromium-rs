// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for Nearby Share certificates, from
//! `chrome/browser/nearby_sharing/certificates/common.{h,cc}`.
//!
//! The C++ functions use the global crypto library. Here the primitives and the
//! random source are passed in as traits, so the caller chooses the
//! implementation.

use chrome_browser_s16::nearby_certificate_constants::{
    NUM_BYTES_AUTHENTICATION_TOKEN_HASH, PUBLIC_CERTIFICATE_VALIDITY_BOUND_OFFSET_TOLERANCE,
};
use chromium_base::time::{Time, TimeDelta};
use crypto_s1::hash::HashKind;
use crypto_s1::kdf::hkdf_array;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes_as_array;
use third_party_api::crypto::SecureRandom;

/// The tolerance that applies to the bounds of a certificate: the public
/// certificate tolerance when `use_public_certificate_tolerance` is set, else
/// zero.
fn tolerance(use_public_certificate_tolerance: bool) -> TimeDelta {
    if use_public_certificate_tolerance {
        PUBLIC_CERTIFICATE_VALIDITY_BOUND_OFFSET_TOLERANCE
    } else {
        TimeDelta::from_secs(0)
    }
}

/// `IsNearbyShareCertificateExpired`.
pub fn is_nearby_share_certificate_expired(
    current_time: Time,
    not_after: Time,
    use_public_certificate_tolerance: bool,
) -> bool {
    current_time >= not_after + tolerance(use_public_certificate_tolerance)
}

/// `IsNearbyShareCertificateWithinValidityPeriod`.
pub fn is_nearby_share_certificate_within_validity_period(
    current_time: Time,
    not_before: Time,
    not_after: Time,
    use_public_certificate_tolerance: bool,
) -> bool {
    current_time >= not_before - tolerance(use_public_certificate_tolerance)
        && !is_nearby_share_certificate_expired(
            current_time,
            not_after,
            use_public_certificate_tolerance,
        )
}

/// `ComputeAuthenticationTokenHash`: HKDF with SHA-256, the token as the key
/// material, the secret key as the salt and an empty info.
pub fn compute_authentication_token_hash(
    primitives: &dyn Primitives,
    authentication_token: &[u8],
    secret_key: &[u8],
) -> [u8; NUM_BYTES_AUTHENTICATION_TOKEN_HASH] {
    hkdf_array::<NUM_BYTES_AUTHENTICATION_TOKEN_HASH>(
        primitives,
        HashKind::Sha256,
        authentication_token,
        secret_key,
        &[],
    )
}

/// `DeriveNearbyShareKey`: HKDF with SHA-256 and no salt or info.
pub fn derive_nearby_share_key<const NEW_NUM_BYTES: usize>(
    primitives: &dyn Primitives,
    key: &[u8],
) -> [u8; NEW_NUM_BYTES] {
    hkdf_array::<NEW_NUM_BYTES>(primitives, HashKind::Sha256, key, &[], &[])
}

/// `GenerateRandomBytes`.
pub fn generate_random_bytes<const NUM_BYTES: usize>(rng: &dyn SecureRandom) -> [u8; NUM_BYTES] {
    rand_bytes_as_array::<NUM_BYTES>(rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    /// `GetNearbyShareTestSecretKey` from the C++ test utilities.
    const TEST_SECRET_KEY: [u8; 32] = [
        0x60, 0x3d, 0xeb, 0x10, 0x15, 0xca, 0x71, 0xbe, 0x2b, 0x73, 0xae, 0xf0, 0x85, 0x7d, 0x77,
        0x81, 0x1f, 0x35, 0x2c, 0x07, 0x3b, 0x61, 0x08, 0xd7, 0x2d, 0x98, 0x10, 0xa3, 0x09, 0x14,
        0xdf, 0xf4,
    ];

    /// `kTestPayloadToSign` from the C++ test utilities.
    const TEST_PAYLOAD_TO_SIGN: [u8; 6] = [0x73, 0x61, 0x6d, 0x70, 0x6c, 0x65];

    #[test]
    fn authentication_token_hash() {
        let primitives = ReferencePrimitives;
        assert_eq!(
            compute_authentication_token_hash(&primitives, &TEST_PAYLOAD_TO_SIGN, &TEST_SECRET_KEY),
            [0xE2, 0xCB, 0x90, 0x58, 0xDE, 0x3A]
        );
    }

    #[test]
    fn validity_bounds_without_tolerance() {
        let not_before = Time::from_time_t(1_000_000);
        let not_after = not_before + TimeDelta::from_hours(72);
        let one_ms = TimeDelta::from_millis(1);

        // Before the validity period.
        let now = not_before - one_ms;
        assert!(!is_nearby_share_certificate_expired(now, not_after, false));
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, false
        ));

        // At the inclusive lower bound.
        let now = not_before;
        assert!(!is_nearby_share_certificate_expired(now, not_after, false));
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, false
        ));

        // In the middle.
        let now = not_before + TimeDelta::from_micros((not_after - not_before).in_micros() / 2);
        assert!(!is_nearby_share_certificate_expired(now, not_after, false));
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, false
        ));

        // At the non-inclusive upper bound.
        let now = not_after;
        assert!(is_nearby_share_certificate_expired(now, not_after, false));
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, false
        ));

        // After the validity period.
        let now = not_after + one_ms;
        assert!(is_nearby_share_certificate_expired(now, not_after, false));
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, false
        ));
    }

    fn half(delta: TimeDelta) -> TimeDelta {
        TimeDelta::from_micros(delta.in_micros() / 2)
    }

    #[test]
    fn validity_bounds_with_public_tolerance() {
        let not_before = Time::from_time_t(1_000_000);
        let not_after = not_before + TimeDelta::from_hours(72);
        let tol = PUBLIC_CERTIFICATE_VALIDITY_BOUND_OFFSET_TOLERANCE;
        let one_ms = TimeDelta::from_millis(1);

        // Outside the tolerance before the period.
        let now = not_before - tol - one_ms;
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // At the inclusive bound with the tolerance.
        let now = not_before - tol;
        assert!(!is_nearby_share_certificate_expired(now, not_after, true));
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // Inside the tolerance before the period.
        let now = not_before - half(tol);
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // At the upper bound of the period.
        let now = not_after;
        assert!(!is_nearby_share_certificate_expired(now, not_after, true));
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // Inside the tolerance after the period.
        let now = not_after + half(tol);
        assert!(is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // At the non-inclusive tolerance bound after the period.
        let now = not_after + tol;
        assert!(is_nearby_share_certificate_expired(now, not_after, true));
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));

        // Outside the tolerance after the period.
        let now = not_after + tol + one_ms;
        assert!(is_nearby_share_certificate_expired(now, not_after, true));
        assert!(!is_nearby_share_certificate_within_validity_period(
            now, not_before, not_after, true
        ));
    }
}
