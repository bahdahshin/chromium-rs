// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/custom_passphrase_bootstrap_token.h` and `.cc`.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use chromium_proto::wire::Message;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

/// A type-safe wrapper around the encryption bootstrap token: the raw Nigori
/// keys that are derived from a custom passphrase or a legacy implicit
/// passphrase. It holds the unencrypted token in memory, and serializes and
/// encrypts it for preferences.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomPassphraseBootstrapToken {
    proto: NigoriKey,
}

impl CustomPassphraseBootstrapToken {
    /// `FromEncryptedPref`: decodes, decrypts and parses a token that
    /// `to_encrypted_pref` wrote. Any failure gives an empty token.
    pub fn from_encrypted_pref(encrypted_pref: &str, encryptor: &Encryptor) -> Self {
        if encrypted_pref.is_empty() {
            return Self::default();
        }
        let Some(decoded_key) = base64_decode(encrypted_pref) else {
            return Self::default();
        };
        let mut decrypted_key = Vec::new();
        if !encryptor.decrypt_string(&decoded_key, &mut decrypted_key, None) {
            return Self::default();
        }
        match NigoriKey::decode(&decrypted_key) {
            Ok(key) => Self::from_proto(key),
            Err(_) => Self::default(),
        }
    }

    /// `FromProto`: wraps a key that was already parsed.
    pub fn from_proto(proto: NigoriKey) -> Self {
        Self { proto }
    }

    /// `CreateFakeForTesting`: a token with predictable keys for tests.
    pub fn create_fake_for_testing(index: i32) -> Self {
        Self::from_proto(NigoriKey {
            encryption_key: Some(format!("token_{index}").into_bytes()),
            mac_key: Some(format!("mac_{index}").into_bytes()),
            ..NigoriKey::default()
        })
    }

    /// `IsEmpty`: true when either key is missing.
    pub fn is_empty(&self) -> bool {
        self.proto.encryption_key().is_empty() || self.proto.mac_key().is_empty()
    }

    /// `ToEncryptedPref`: serializes and encrypts the token, and returns the
    /// base64 text for preferences. Returns an empty string if the token is
    /// empty or if encryption fails.
    pub fn to_encrypted_pref(&self, encryptor: &Encryptor) -> String {
        if self.is_empty() {
            return String::new();
        }
        let serialized_key = self.proto.encode();
        if serialized_key.is_empty() {
            return String::new();
        }
        match encryptor.encrypt_string(&serialized_key) {
            Some(encrypted_key) => base64_encode(&encrypted_key),
            None => String::new(),
        }
    }

    /// `ToProto`: the key.
    pub fn to_proto(&self) -> &NigoriKey {
        &self.proto
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
    use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Key, KeyRing};

    use super::*;

    /// A test-only stand-in for the AES cipher. It is NOT cryptography: it XORs
    /// with a keystream and checks a simple checksum, so that the encryptor logic
    /// can be tested. Production code takes a real cipher from the caller.
    struct TestOnlyCipher {
        counter: AtomicU64,
    }

    fn keystream_xor(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
        data.iter()
            .enumerate()
            .map(|(i, byte)| {
                let k = key.get(i % key.len().max(1)).copied().unwrap_or(0);
                let n = nonce.get(i % nonce.len().max(1)).copied().unwrap_or(0);
                byte ^ k ^ n ^ (i as u8)
            })
            .collect()
    }

    fn checksum(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
        let mut sum = 0u8;
        for byte in key.iter().chain(nonce).chain(data) {
            sum = sum.wrapping_mul(31).wrapping_add(*byte);
        }
        vec![sum; 16]
    }

    impl Cipher for TestOnlyCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            let mut out = keystream_xor(key, nonce, plaintext);
            out.extend(checksum(key, nonce, plaintext));
            out
        }

        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(16)?;
            let (body, tag) = ciphertext.split_at(split);
            let plaintext = keystream_xor(key, nonce, body);
            (checksum(key, nonce, &plaintext) == tag).then_some(plaintext)
        }

        fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
            keystream_xor(key, iv, plaintext)
        }

        fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            Some(keystream_xor(key, iv, ciphertext))
        }

        fn random_bytes(&self, out: &mut [u8]) {
            let seed = self.counter.fetch_add(1, Ordering::Relaxed);
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = (seed.wrapping_mul(0x9e37_79b9) >> (i % 8)) as u8 ^ (i as u8);
            }
        }
    }

    /// The test encryptor: one AES-256-GCM key under the provider "TEST".
    fn test_encryptor() -> Encryptor {
        let cipher: Arc<dyn Cipher> = Arc::new(TestOnlyCipher {
            counter: AtomicU64::new(0),
        });
        let mut keys = KeyRing::new();
        keys.insert(
            "TEST".to_owned(),
            Some(Key::new(&[7u8; 32], Algorithm::kAES256GCM)),
        );
        Encryptor::new(keys, "TEST", cipher)
    }

    #[test]
    fn should_be_empty_when_default_constructed() {
        let token = CustomPassphraseBootstrapToken::default();
        assert!(token.is_empty());
        assert_eq!("", token.to_encrypted_pref(&test_encryptor()));
    }

    #[test]
    fn should_preserve_fields_when_converted_to_and_from_proto() {
        let proto = NigoriKey {
            encryption_key: Some(b"enc_key".to_vec()),
            mac_key: Some(b"mac_key".to_vec()),
            ..NigoriKey::default()
        };
        let token = CustomPassphraseBootstrapToken::from_proto(proto);
        assert!(!token.is_empty());
        let exported = token.to_proto();
        assert_eq!(b"enc_key", exported.encryption_key());
        assert_eq!(b"mac_key", exported.mac_key());
    }

    #[test]
    fn should_successfully_encrypt_and_decrypt_pref() {
        let encryptor = test_encryptor();
        let token = CustomPassphraseBootstrapToken::create_fake_for_testing(3);
        let encrypted_pref = token.to_encrypted_pref(&encryptor);
        assert_ne!("", encrypted_pref);
        let decrypted =
            CustomPassphraseBootstrapToken::from_encrypted_pref(&encrypted_pref, &encryptor);
        assert_eq!(token, decrypted);
    }

    #[test]
    fn a_pref_that_does_not_decrypt_gives_an_empty_token() {
        let encryptor = test_encryptor();
        assert!(CustomPassphraseBootstrapToken::from_encrypted_pref("", &encryptor).is_empty());
        assert!(CustomPassphraseBootstrapToken::from_encrypted_pref("%%%", &encryptor).is_empty());
        assert!(CustomPassphraseBootstrapToken::from_encrypted_pref(
            &base64_encode(b"junk"),
            &encryptor
        )
        .is_empty());
    }

    #[test]
    fn should_support_equality_operator() {
        let make = |other: &str| {
            CustomPassphraseBootstrapToken::from_proto(NigoriKey {
                encryption_key: Some(other.as_bytes().to_vec()),
                mac_key: Some(b"mac_key".to_vec()),
                ..NigoriKey::default()
            })
        };
        assert_eq!(make("enc_key"), make("enc_key"));
        assert_ne!(make("enc_key"), make("other"));
    }
}
