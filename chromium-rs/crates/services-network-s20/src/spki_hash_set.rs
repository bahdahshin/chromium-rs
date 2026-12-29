// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/spki_hash_set.{h,cc}`.

use std::collections::BTreeSet;

use net_base_s2::hash_value::{HashValue, HashValueTag};

/// `network::SPKIHashSet`: a `base::flat_set` of SHA-256 hashes, as a sorted set.
pub type SPKIHashSet = BTreeSet<[u8; 32]>;

/// `CreateSPKIHashSet`. Each fingerprint is the base64 of a SHA-256 hash of a
/// public key. A fingerprint that is not valid is skipped. The C++ logs an
/// error for it; this function does not log.
pub fn create_spki_hash_set(fingerprints: &[String]) -> SPKIHashSet {
    let mut spki_hash_list = SPKIHashSet::new();
    for fingerprint in fingerprints {
        let Some(hash) = HashValue::from_string(&format!("sha256/{fingerprint}")) else {
            continue;
        };
        if hash.tag() != HashValueTag::HashValueSha256 {
            continue;
        }
        spki_hash_list.insert(*hash.sha256hashvalue());
    }
    spki_hash_list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_set_and_skips_invalid() {
        let valid = HashValue::new(HashValueTag::HashValueSha256, &[7u8; 32])
            .expect("a SHA-256 hash has 32 bytes")
            .to_string_form();
        let fingerprint = valid.trim_start_matches("sha256/").to_owned();
        let set =
            create_spki_hash_set(&[fingerprint.clone(), "not base64!".to_owned(), fingerprint]);
        assert_eq!(set.len(), 1);
        assert!(set.contains(&[7u8; 32]));
        assert!(create_spki_hash_set(&[]).is_empty());
    }
}
