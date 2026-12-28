// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/cryptohome_parameter_utils.{h,cc}`.
//!
//! The helpers build the cryptohome key definition of a [`UserContext`]. The
//! C++ `GenerateChallengeResponseKeyLabel` hashes the key with SHA-256, so
//! the cryptography is taken as the `Primitives` trait of `crypto-s1`, and the
//! caller gives it. Nothing is hashed here by hand.

use chromeos_ash_s12::cryptohome_parameters::{KeyDefinition, KeyType, PRIV_DEFAULT};
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s2::cryptohome_common_types::KeyLabel;
use chromeos_ash_s3::key_label_utils::generate_challenge_response_key_label;
use chromeos_ash_s6::key::KeyType as LoginKeyType;
use crypto_s1::primitives::Primitives;

/// `CreateKeyDefFromUserContext`: the key definition of the credentials in
/// `user_context`.
///
/// # Panics
///
/// Panics when the key is a plain text password, as the C++ `CHECK_NE` does:
/// a cryptohome is never mounted with a plain text password.
pub fn create_key_def_from_user_context(
    primitives: &dyn Primitives,
    user_context: &UserContext,
) -> KeyDefinition {
    let challenge_response_keys = user_context.get_challenge_response_keys();
    if !challenge_response_keys.is_empty() {
        // The case of challenge-response keys. No secret is passed, only
        // public-key information.
        let label = generate_challenge_response_key_label(primitives, challenge_response_keys)
            .unwrap_or_default();
        return KeyDefinition::create_for_challenge_response(
            challenge_response_keys,
            KeyLabel::new(label),
            PRIV_DEFAULT,
        );
    }

    // The case of a password or a PIN.
    let key = user_context.get_key();
    // If the key is a plain text password, crash rather than attempting to
    // mount the cryptohome with a plain text password.
    assert_ne!(
        key.get_key_type(),
        LoginKeyType::PasswordPlain,
        "a cryptohome is never mounted with a plain text password"
    );
    KeyDefinition::create_for_password(
        key.get_secret().as_bytes(),
        KeyLabel::new(key.get_label().to_string()),
        PRIV_DEFAULT,
    )
}

/// `CreateAuthorizationKeyDefFromUserContext`: like
/// [`create_key_def_from_user_context`], but the label of a password is
/// cleared, which is a wildcard for the authorization request.
///
/// The label is not cleared for a PIN, and for challenge-response and public
/// mount keys, as those do not match a wildcard label.
pub fn create_authorization_key_def_from_user_context(
    primitives: &dyn Primitives,
    user_context: &UserContext,
) -> KeyDefinition {
    let mut key_def = create_key_def_from_user_context(primitives, user_context);
    // Do not set the authorization's key label, which becomes an empty string:
    // it matches any key. Cryptohomes of Chrome OS M38 and older have a legacy
    // key with no label, and those of M39 and newer have one with the GAIA key
    // label.
    match key_def.key_type {
        KeyType::Password => {
            if !user_context.is_using_pin() {
                key_def.label = KeyLabel::new(String::new());
            }
        }
        KeyType::ChallengeResponse => {}
        KeyType::PublicMount => {}
    }
    key_def
}
