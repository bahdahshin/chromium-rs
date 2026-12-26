// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/hashing.{h,cc}`.
//!
//! `base::HashFieldTrialName` is SHA-1 based. SHA-1 is cryptography, so the
//! caller supplies it through [`ObsoletePrimitives`], as for `Sha1::Hash`.

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

/// Computes a uint32_t hash of a given string based on its SHA1 hash. Suitable
/// for uniquely identifying field trial names and group names.
pub fn hash_name(primitives: &dyn ObsoletePrimitives, name: &str) -> u32 {
    // `base::HashFieldTrialName` takes the first four bytes of the digest,
    // as a little-endian integer.
    let digest = Sha1::hash(primitives, name.as_bytes());
    let [b0, b1, b2, b3, ..] = digest;
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// Returns the hex string representation of [`hash_name`].
pub fn hash_name_as_hex_string(primitives: &dyn ObsoletePrimitives, name: &str) -> String {
    format!("{:x}", hash_name(primitives, name))
}

#[cfg(test)]
mod tests {
    use crate::test_support::KnownDigests;

    #[test]
    fn hash_name_is_stable() {
        // Checks that hashing is stable on all platforms.
        let known_hashes: [(&str, u32); 8] = [
            ("a", 937_752_454),
            ("1", 723_085_877),
            ("Trial Name", 2_713_117_220),
            ("Group Name", 3_201_815_843),
            ("My Favorite Experiment", 3_722_155_194),
            ("My Awesome Group Name", 4_109_503_236),
            ("abcdefghijklmonpqrstuvwxyz", 787_728_696),
            ("0123456789ABCDEF", 348_858_318),
        ];
        for (name, expected) in known_hashes {
            assert_eq!(expected, super::hash_name(&KnownDigests, name), "{name}");
        }
    }

    #[test]
    fn hash_name_as_hex_string_is_stable() {
        assert_eq!(
            "37e4f786",
            super::hash_name_as_hex_string(&KnownDigests, "a")
        );
    }
}
