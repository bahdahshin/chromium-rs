// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/key.h` and `.cc`.
//!
//! The hashes come from the `Primitives` of `crypto-s1`. They are not written
//! here. `Transform` takes the primitives as an argument.

use chromium_base::strings::base64_encode;
use crypto_s1::kdf::{pbkdf2_hmac_sha1, Pbkdf2HmacSha1Params};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;
use crypto_s1::subtle_passkey::SubtlePassKey;

/// `ash::Key::KeyType`. `KEY_TYPE_COUNT` is not a variant: it is
/// [`KEY_TYPE_COUNT`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyType {
    /// Plain text password. Used in the early stages of the auth process.
    #[default]
    PasswordPlain = 0,
    /// The first half of SHA256 of salt + password, lower-case hex encoded.
    /// Used for the user password.
    SaltedSha256TopHalf = 1,
    /// PBKDF2 with 256 bit AES and 1234 iterations, base64 encoded. Used for
    /// user PINs.
    SaltedPbkdf2Aes2561234 = 2,
    /// SHA256 of salt + password, base64 encoded. Not used at the moment.
    SaltedSha256 = 3,
}

/// `ash::Key::KEY_TYPE_COUNT`: the number of key types.
pub const KEY_TYPE_COUNT: i32 = 4;

impl KeyType {
    /// The number of the type, as in C++.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// `base::HexEncodeLower`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `ash::Key`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    /// `key_type_`.
    key_type: KeyType,
    /// `salt_`.
    salt: String,
    /// `secret_`.
    secret: String,
    /// `label_`.
    label: String,
}

impl Key {
    /// `Key()`: an empty plain text password.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Key(const std::string& plain_text_password)`.
    pub fn from_plain_text_password(plain_text_password: &str) -> Self {
        Self {
            key_type: KeyType::PasswordPlain,
            salt: String::new(),
            secret: plain_text_password.to_string(),
            label: String::new(),
        }
    }

    /// `Key(KeyType, salt, secret)`.
    pub fn new_with(key_type: KeyType, salt: &str, secret: &str) -> Self {
        Self {
            key_type,
            salt: salt.to_string(),
            secret: secret.to_string(),
            label: String::new(),
        }
    }

    /// `GetKeyType()`.
    pub fn get_key_type(&self) -> KeyType {
        self.key_type
    }

    /// `GetSecret()`.
    pub fn get_secret(&self) -> &str {
        &self.secret
    }

    /// `GetLabel()`.
    pub fn get_label(&self) -> &str {
        &self.label
    }

    /// `SetLabel()`.
    pub fn set_label(&mut self, label: &str) {
        self.label = label.to_string();
    }

    /// `ClearSecret()`: the key type stays as it is.
    pub fn clear_secret(&mut self) {
        self.secret.clear();
    }

    /// `Transform(target_key_type, salt)`: hashes the plain text password.
    ///
    /// # Panics
    ///
    /// Panics if the key is not a plain text password, or if `target_key_type`
    /// is `PasswordPlain`, as C++ `NOTREACHED()` does. Panics if `salt` is
    /// empty for `SaltedSha256TopHalf`, as C++ `CHECK` does.
    pub fn transform(&mut self, primitives: &dyn Primitives, target_key_type: KeyType, salt: &str) {
        assert!(
            self.key_type == KeyType::PasswordPlain,
            "Transform is only for a plain text password"
        );
        let mut salted_secret = String::with_capacity(salt.len() + self.secret.len());
        salted_secret.push_str(salt);
        salted_secret.push_str(&self.secret);
        match target_key_type {
            KeyType::SaltedSha256TopHalf => {
                // The C++ code does not handle an empty salt yet.
                assert!(!salt.is_empty(), "the salt must not be empty");
                let hash = sha256_hash(primitives, salted_secret.as_bytes());
                // Keep only the first half of the hash.
                self.secret = hex_encode_lower(&hash[..hash.len() / 2]);
            }
            KeyType::SaltedPbkdf2Aes2561234 => {
                let mut derived = [0u8; 32];
                pbkdf2_hmac_sha1(
                    primitives,
                    &Pbkdf2HmacSha1Params { iterations: 1234 },
                    self.secret.as_bytes(),
                    salt.as_bytes(),
                    &mut derived,
                    SubtlePassKey::new(),
                );
                self.secret = base64_encode(&derived);
            }
            KeyType::SaltedSha256 => {
                let hash = sha256_hash(primitives, salted_secret.as_bytes());
                self.secret = base64_encode(&hash);
            }
            KeyType::PasswordPlain => {
                // The resulting key is sent to cryptohome, so it must be hashed.
                panic!("Transform needs a hashing key type");
            }
        }
        self.key_type = target_key_type;
        self.salt = salt.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    const PASSWORD: &str = "password";
    const LABEL: &str = "label";
    const SALT: &str = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef";

    #[test]
    fn clear_secret() {
        let mut key = Key::from_plain_text_password(PASSWORD);
        key.set_label(LABEL);
        assert_eq!(key.get_key_type(), KeyType::PasswordPlain);
        assert_eq!(key.get_secret(), PASSWORD);
        assert_eq!(key.get_label(), LABEL);
        key.clear_secret();
        assert_eq!(key.get_key_type(), KeyType::PasswordPlain);
        assert!(key.get_secret().is_empty());
        assert_eq!(key.get_label(), LABEL);
    }

    #[test]
    fn transform_to_salted_sha256_top_half() {
        let mut key = Key::from_plain_text_password(PASSWORD);
        key.transform(&ReferencePrimitives, KeyType::SaltedSha256TopHalf, SALT);
        assert_eq!(key.get_key_type(), KeyType::SaltedSha256TopHalf);
        assert_eq!(key.get_secret(), "5b01941771e47fa408380aa675703f4f");
    }

    #[test]
    fn transform_to_salted_aes256_1234() {
        let mut key = Key::from_plain_text_password(PASSWORD);
        key.transform(&ReferencePrimitives, KeyType::SaltedPbkdf2Aes2561234, SALT);
        assert_eq!(key.get_key_type(), KeyType::SaltedPbkdf2Aes2561234);
        assert_eq!(
            key.get_secret(),
            "GUkNnvqoULf/cXbZscVUnANmLBB0ovjGZsj1sKzP5BE="
        );
    }

    #[test]
    fn transform_to_salted_sha256() {
        let mut key = Key::from_plain_text_password(PASSWORD);
        key.transform(&ReferencePrimitives, KeyType::SaltedSha256, SALT);
        assert_eq!(key.get_key_type(), KeyType::SaltedSha256);
        assert_eq!(
            key.get_secret(),
            "WwGUF3Hkf6QIOAqmdXA/TyScTFDo4d+ow5xfof0zGdo="
        );
    }

    #[test]
    fn key_type_stable() {
        assert_eq!(KeyType::PasswordPlain.as_i32(), 0);
        assert_eq!(KeyType::SaltedSha256TopHalf.as_i32(), 1);
        assert_eq!(KeyType::SaltedPbkdf2Aes2561234.as_i32(), 2);
        assert_eq!(KeyType::SaltedSha256.as_i32(), 3);
        // The sentinel does not have to remain stable.
        assert_eq!(KEY_TYPE_COUNT, 4);
    }
}
