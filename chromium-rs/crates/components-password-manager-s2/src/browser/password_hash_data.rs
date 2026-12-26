// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_hash_data.h` and
//! `.cc`: a salted hash of a password, which is kept to recognise the password
//! later without storing it.
//!
//! BoringSSL's scrypt and the random bytes come from the caller, through
//! [`crypto_s1::primitives::Primitives`] and
//! [`third_party_api::crypto::SecureRandom`].

use chromium_base::strings::trim_ascii_whitespace;
use crypto_s1::kdf::{scrypt, ScryptParams};
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes;
use crypto_s1::subtle_passkey::SubtlePassKey;
use google_apis_gaia_s1::gaia_auth_util::canonicalize_email;
use third_party_api::crypto::SecureRandom;

/// `kSyncPasswordSaltLength`.
const SALT_LENGTH: usize = 16;

/// `PasswordHashData`: the hash of one password and the username it belongs
/// to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordHashData {
    /// The username that the password belongs to.
    pub username: String,
    /// The length of the password, in UTF-16 code units.
    pub length: usize,
    /// The random salt that the hash was computed with.
    pub salt: Vec<u8>,
    /// 37 bits of the scrypt output.
    pub hash: u64,
    /// Whether the stored hash should be replaced when a new hash is saved.
    pub force_update: bool,
    /// Whether the password is a Gaia password.
    pub is_gaia_password: bool,
}

impl Default for PasswordHashData {
    /// `PasswordHashData()`.
    fn default() -> Self {
        Self {
            username: String::new(),
            length: 0,
            salt: Vec::new(),
            hash: 0,
            force_update: false,
            is_gaia_password: true,
        }
    }
}

impl PasswordHashData {
    /// `PasswordHashData(username, password, force_update, is_gaia_password)`:
    /// hashes `password` with a new random salt.
    pub fn new(
        username: String,
        password: &[u16],
        force_update: bool,
        is_gaia_password: bool,
        primitives: &dyn Primitives,
        rng: &dyn SecureRandom,
    ) -> Self {
        let salt = create_random_salt(rng);
        let hash = calculate_password_hash(primitives, password, &salt);
        Self {
            username,
            length: password.len(),
            salt,
            hash,
            force_update,
            is_gaia_password,
        }
    }

    /// `MatchesPassword(user, pass, is_gaia_pass)`: whether `*self` is the
    /// credential (`user`, `pass`), also with respect to whether it is a Gaia
    /// password.
    pub fn matches_password(
        &self,
        user: &str,
        pass: &[u16],
        is_gaia_pass: bool,
        primitives: &dyn Primitives,
    ) -> bool {
        if pass.len() != self.length
            || !are_usernames_same(user, is_gaia_pass, &self.username, self.is_gaia_password)
        {
            return false;
        }
        calculate_password_hash(primitives, pass, &self.salt) == self.hash
    }
}

/// `MakeCryptoPassKeyForPasswordHash()`: the pass key that allows the subtle
/// scrypt call below.
pub fn make_crypto_pass_key_for_password_hash() -> SubtlePassKey {
    SubtlePassKey::new()
}

/// `CalculatePasswordHash(text, salt)`: scrypt of the UTF-16 bytes of `text`,
/// keeping 37 bits of the output.
///
/// The text is hashed as the bytes of its code units in little-endian order,
/// which is what `base::as_byte_span` gives on the little-endian systems that
/// the port targets.
///
/// # Panics
///
/// Panics if the primitive fails, as `crypto::kdf::Scrypt` does.
pub fn calculate_password_hash(primitives: &dyn Primitives, text: &[u16], salt: &[u8]) -> u64 {
    let params = ScryptParams {
        cost: 32,
        block_size: 8,
        parallelization: 1,
        max_memory_bytes: 1024 * 1024,
    };
    let text_bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let mut result = [0u8; 8];
    scrypt(
        primitives,
        &params,
        &text_bytes,
        salt,
        &mut result,
        make_crypto_pass_key_for_password_hash(),
    );
    let val = u64::from_le_bytes(result);
    // Take 37 bits of the hash.
    val & 0x1F_FFFF_FFFF
}

/// `CanonicalizeUsername(username, is_gaia_account)`.
///
/// A username with an `@` is canonicalized as an email address. A Gaia
/// username without an `@` gets `@gmail.com` appended. Any other username is
/// returned as it is.
pub fn canonicalize_username(username: &str, is_gaia_account: bool) -> String {
    let parts: Vec<&str> = if username.is_empty() {
        Vec::new()
    } else {
        username.split('@').map(trim_ascii_whitespace).collect()
    };
    if parts.len() != 2 {
        if is_gaia_account && parts.len() == 1 {
            return canonicalize_email(&format!("{username}@gmail.com"));
        }
        return username.to_string();
    }
    canonicalize_email(username)
}

/// `AreUsernamesSame(username1, is_username1_gaia_account, username2,
/// is_username2_gaia_account)`.
pub fn are_usernames_same(
    username1: &str,
    is_username1_gaia_account: bool,
    username2: &str,
    is_username2_gaia_account: bool,
) -> bool {
    if is_username1_gaia_account != is_username2_gaia_account {
        return false;
    }
    canonicalize_username(username1, is_username1_gaia_account)
        == canonicalize_username(username2, is_username2_gaia_account)
}

/// `CreateRandomSalt()`: 16 random bytes.
pub fn create_random_salt(rng: &dyn SecureRandom) -> Vec<u8> {
    let mut buffer = [0u8; SALT_LENGTH];
    rand_bytes(rng, &mut buffer);
    buffer.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn calculate_password_hash_matches_cpp() {
        let plain_text = ["", "password", "password", "secret"];
        let salt = ["", "salt", "123", "456"];
        let expected: [u64; 4] = [0x1c610a7950, 0x1927dc525e, 0xf72f81aa6, 0x3645af77f];
        let primitives = ReferencePrimitives;
        for i in 0..plain_text.len() {
            let text = utf16(plain_text.get(i).copied().unwrap_or_default());
            let salt_bytes = salt.get(i).copied().unwrap_or_default();
            assert_eq!(
                expected.get(i).copied(),
                Some(calculate_password_hash(
                    &primitives,
                    &text,
                    salt_bytes.as_bytes()
                )),
                "case {i}"
            );
        }
    }
}
