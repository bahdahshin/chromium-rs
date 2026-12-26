// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/challenge_response/key_label_utils.h`
//! and `.cc`.

use chromium_base::strings::hex_encode;
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash_string;

use crate::challenge_response_key::ChallengeResponseKey;

/// The prefix of the cryptohome key labels of challenge-response keys. The
/// prefix avoids clashes between different keys, since labels identify the
/// needed key in requests to cryptohomed.
const KEY_LABEL_PREFIX: &str = "challenge-response-";

/// `GenerateLabelSpkiPart`: the hashed representation of a DER-encoded Subject
/// Public Key Info that is suitable for a cryptohome key label. The label is
/// practically unique, short of a SHA-256 collision.
fn generate_label_spki_part(primitives: &dyn Primitives, public_key_spki_der: &[u8]) -> String {
    debug_assert!(!public_key_spki_der.is_empty());
    hex_encode(&sha256_hash_string(primitives, public_key_spki_der))
}

/// `GenerateChallengeResponseKeyLabel(challenge_response_keys)`.
///
/// Only a single challenge-response key is supported. The C++
/// `DCHECK_EQ(size, 1)` is a debug assertion here. The first key is used, as
/// in C++. For an empty list this returns `None`.
pub fn generate_challenge_response_key_label(
    primitives: &dyn Primitives,
    challenge_response_keys: &[ChallengeResponseKey],
) -> Option<String> {
    debug_assert_eq!(challenge_response_keys.len(), 1);
    let key = challenge_response_keys.first()?;
    Some(format!(
        "{}{}",
        KEY_LABEL_PREFIX,
        generate_label_spki_part(primitives, &key.public_key_spki_der)
    ))
}
