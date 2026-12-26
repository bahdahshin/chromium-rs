// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/cross_user_sharing_public_private_key_pair.h` and
//! `.cc`.
//!
//! The keys are X25519 keys of `crypto-s2`. The library that makes them is a
//! parameter of the functions that need it, as the C++ code uses the global
//! BoringSSL.

use crypto_s2::hpke::{auth_open, auth_seal, AeadType, HpkeLibrary, HpkeParams, KdfType, KemType};
use crypto_s2::keypair::{KeyLibrary, PrivateKey, PublicKey};

use super::cross_user_sharing_public_key::X25519_PUBLIC_VALUE_LEN;

/// The length of an X25519 private key in bytes (RFC 7748).
pub const X25519_PRIVATE_KEY_LEN: usize = 32;

/// The HPKE parameters of the cross user sharing messages.
const HPKE_PARAMS: HpkeParams = HpkeParams {
    kem: KemType::X25519HkdfSha256,
    kdf: KdfType::HkdfSha256,
    aead: AeadType::ChaCha20Poly1305,
};

/// An X25519 key pair of the user, with the key that the library holds.
///
/// The raw private key is kept beside the library key. It is exported once, when
/// the pair is made, so that it can be read without the library.
pub struct CrossUserSharingPublicPrivateKeyPair<K: Clone> {
    raw_private_key: [u8; X25519_PRIVATE_KEY_LEN],
    key: PrivateKey<K>,
}

impl<K: Clone> CrossUserSharingPublicPrivateKeyPair<K> {
    /// Generates a new key pair.
    pub fn generate_new_key_pair<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::from_key(PrivateKey::generate_x25519(lib), lib)
    }

    /// Makes the key pair of `private_key`.
    pub fn from_raw_private_key<L: KeyLibrary<Key = K>>(
        lib: &L,
        private_key: &[u8; X25519_PRIVATE_KEY_LEN],
    ) -> Self {
        Self {
            raw_private_key: *private_key,
            key: PrivateKey::from_x25519_private_key(lib, private_key),
        }
    }

    fn from_key<L: KeyLibrary<Key = K>>(key: PrivateKey<K>, lib: &L) -> Self {
        Self {
            raw_private_key: key.to_x25519_private_key(lib),
            key,
        }
    }

    pub fn get_raw_private_key(&self) -> [u8; X25519_PRIVATE_KEY_LEN] {
        self.raw_private_key
    }

    pub fn get_raw_public_key<L: KeyLibrary<Key = K>>(
        &self,
        lib: &L,
    ) -> [u8; X25519_PUBLIC_VALUE_LEN] {
        self.key.to_x25519_public_key(lib)
    }

    /// Encrypts `plaintext` for the holder of `recipient_public_key`. `None` if
    /// the key does not have the length of an X25519 public value, or if the
    /// library fails.
    pub fn hpke_auth_encrypt<H: HpkeLibrary<Key = K>>(
        &self,
        lib: &H,
        plaintext: &[u8],
        recipient_public_key: &[u8],
        authenticated_info: &[u8],
    ) -> Option<Vec<u8>> {
        let raw = <[u8; X25519_PUBLIC_VALUE_LEN]>::try_from(recipient_public_key).ok()?;
        let receiver_pub = PublicKey::from_x25519_public_key(lib, &raw);
        auth_seal(
            lib,
            &HPKE_PARAMS,
            &self.key,
            &receiver_pub,
            plaintext,
            authenticated_info,
            &[],
        )
    }

    /// Decrypts `encrypted_data` sent by the holder of `sender_public_key`. `None`
    /// if the key does not have the length of an X25519 public value, or if the
    /// message does not open.
    pub fn hpke_auth_decrypt<H: HpkeLibrary<Key = K>>(
        &self,
        lib: &H,
        encrypted_data: &[u8],
        sender_public_key: &[u8],
        authenticated_info: &[u8],
    ) -> Option<Vec<u8>> {
        let raw = <[u8; X25519_PUBLIC_VALUE_LEN]>::try_from(sender_public_key).ok()?;
        let sender_pub = PublicKey::from_x25519_public_key(lib, &raw);
        auth_open(
            lib,
            &HPKE_PARAMS,
            &self.key,
            &sender_pub,
            encrypted_data,
            authenticated_info,
            &[],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nigori::test_support::{FakeKey, FakeKeyLibrary};

    #[test]
    fn generate_new_key_pair_should_always_succeed() {
        let key: CrossUserSharingPublicPrivateKeyPair<FakeKey> =
            CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&FakeKeyLibrary);
        assert_eq!(X25519_PRIVATE_KEY_LEN, key.get_raw_private_key().len());
        assert_eq!(
            X25519_PUBLIC_VALUE_LEN,
            key.get_raw_public_key(&FakeKeyLibrary).len()
        );
    }

    #[test]
    fn generate_new_key_pair_should_generate_different_keys() {
        let key_1: CrossUserSharingPublicPrivateKeyPair<FakeKey> =
            CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&FakeKeyLibrary);
        let key_2: CrossUserSharingPublicPrivateKeyPair<FakeKey> =
            CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&FakeKeyLibrary);
        assert_ne!(key_1.get_raw_private_key(), key_2.get_raw_private_key());
        assert_ne!(
            key_1.get_raw_public_key(&FakeKeyLibrary),
            key_2.get_raw_public_key(&FakeKeyLibrary)
        );
    }

    #[test]
    fn create_by_import_should_succeed() {
        let private_key = [0xDE; X25519_PRIVATE_KEY_LEN];
        let key: CrossUserSharingPublicPrivateKeyPair<FakeKey> =
            CrossUserSharingPublicPrivateKeyPair::from_raw_private_key(
                &FakeKeyLibrary,
                &private_key,
            );
        assert_eq!(private_key, key.get_raw_private_key());
    }
}
