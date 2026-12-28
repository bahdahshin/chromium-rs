// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `agile_symmetric_key_unittest.cc`.
//!
//! The C++ tests use BoringSSL's AES-GCM and ChaCha20-Poly1305. [`FakeAead`]
//! stands in for them: it is not a cipher, but it keeps the properties that these
//! tests look at. The golden-vector tests for those two algorithms are not ported,
//! since their bytes come from the real ciphers.

use std::cell::Cell;

use chromium_base::feature::FeatureList;
use chromium_base::strings::hex_decode;
use chromium_proto::components::sync::protocol::agile_encryption_keys::{
    AgileSymmetricKey as ProtoKey, AgileSymmetricKey_Aes256GcmKey,
    AgileSymmetricKey_Chacha20Poly1305Key, AgileSymmetricKey_KeyTypeOneof,
};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use components_sync_s3::model::crypto::nigori::{Nigori, NigoriPassKey};
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::aead::{AeadLibrary, Algorithm};
use third_party_api::crypto::SecureRandom;

use super::super::agile_symmetric_key::AgileCrypto;
use super::AgileSymmetricKey;

/// An AEAD library that is not a cipher. The tag is a keyed mix of the key, the
/// nonce, the associated data and the ciphertext, so a wrong key, nonce or data
/// fails to open.
pub(crate) struct FakeAead;

const TAG_LEN: usize = 16;

fn mix(key: &[u8], nonce: &[u8], aad: &[u8], data: &[u8]) -> [u8; TAG_LEN] {
    let mut state = [0u8; TAG_LEN];
    let mut position = 0usize;
    for part in [key, nonce, aad, data] {
        for &byte in part {
            let slot = position % TAG_LEN;
            state[slot] = state[slot].wrapping_mul(31).wrapping_add(byte) ^ 0x5a;
            position += 1;
        }
        position += 7;
    }
    state
}

fn xor_stream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    data.iter()
        .enumerate()
        .map(|(index, &byte)| {
            let k = key[index % key.len()];
            let n = nonce[index % nonce.len()];
            byte ^ k ^ n ^ (index as u8)
        })
        .collect()
}

impl AeadLibrary for FakeAead {
    type Context = Vec<u8>;

    fn key_length(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128CtrHmacSha256 => 32,
            Algorithm::Aes128Gcm => 16,
            _ => 32,
        }
    }

    fn nonce_length(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128CtrHmacSha256 => 16,
            _ => 12,
        }
    }

    fn max_overhead(&self, _algorithm: Algorithm) -> usize {
        TAG_LEN
    }

    fn init(&self, _algorithm: Algorithm, key: &[u8]) -> Option<Vec<u8>> {
        Some(key.to_vec())
    }

    fn seal(&self, ctx: &Vec<u8>, nonce: &[u8], plaintext: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
        let mut out = xor_stream(ctx, nonce, plaintext);
        let tag = mix(ctx, nonce, aad, &out);
        out.extend_from_slice(&tag);
        Some(out)
    }

    fn open(&self, ctx: &Vec<u8>, nonce: &[u8], ciphertext: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
        let (data, tag) = ciphertext.split_at_checked(ciphertext.len().checked_sub(TAG_LEN)?)?;
        if mix(ctx, nonce, aad, data) != tag {
            return None;
        }
        Some(xor_stream(ctx, nonce, data))
    }
}

/// A random source that gives different bytes on each call.
pub(crate) struct CountingRandom(Cell<u64>);

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        for byte in out {
            let next = self
                .0
                .get()
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            self.0.set(next);
            *byte = (next >> 33) as u8;
        }
    }
}

/// The libraries of a test: the fake AEAD, the reference primitives, a random
/// source and the default features.
pub(crate) struct Env {
    pub(crate) aead: FakeAead,
    pub(crate) primitives: ReferencePrimitives,
    pub(crate) rng: CountingRandom,
    pub(crate) features: FeatureList,
}

impl Env {
    pub(crate) fn new() -> Self {
        Self {
            aead: FakeAead,
            primitives: ReferencePrimitives,
            rng: CountingRandom(Cell::new(1)),
            features: FeatureList::default(),
        }
    }

    pub(crate) fn crypto(&self) -> AgileCrypto<'_, FakeAead> {
        AgileCrypto {
            aead: &self.aead,
            primitives: &self.primitives,
            rng: &self.rng,
            features: &self.features,
        }
    }
}

fn aes_256_gcm_proto(key: Vec<u8>) -> ProtoKey {
    ProtoKey {
        key_type: Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(
            AgileSymmetricKey_Aes256GcmKey {
                key: Some(key),
                unknown_fields: Vec::new(),
            },
        )),
        unknown_fields: Vec::new(),
    }
}

fn chacha_proto(key: Vec<u8>) -> ProtoKey {
    ProtoKey {
        key_type: Some(AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(
            AgileSymmetricKey_Chacha20Poly1305Key {
                key: Some(key),
                unknown_fields: Vec::new(),
            },
        )),
        unknown_fields: Vec::new(),
    }
}

fn hex(text: &str) -> Vec<u8> {
    let Some(bytes) = hex_decode(text) else {
        panic!("the test data is valid hex");
    };
    bytes
}

fn key_of(proto: &ProtoKey) -> Vec<u8> {
    match &proto.key_type {
        Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(aes)) => aes.key.clone().unwrap_or_default(),
        Some(AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(chacha)) => {
            chacha.key.clone().unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

#[test]
fn from_proto_should_reject_incorrect_key_sizes() {
    let env = Env::new();
    let crypto = env.crypto();
    let short_key = aes_256_gcm_proto(vec![1; 31]);
    assert!(AgileSymmetricKey::from_proto(&crypto, &short_key).is_none());
    let long_key = aes_256_gcm_proto(vec![1; 33]);
    assert!(AgileSymmetricKey::from_proto(&crypto, &long_key).is_none());
}

#[test]
fn from_proto_should_accept_keys_of_exact_size() {
    let env = Env::new();
    let crypto = env.crypto();
    let valid_key = aes_256_gcm_proto(vec![1; 32]);
    assert!(AgileSymmetricKey::from_proto(&crypto, &valid_key).is_some());
}

#[test]
fn should_create_random() {
    let env = Env::new();
    let crypto = env.crypto();
    let Some(key1) = AgileSymmetricKey::create_random(&crypto) else {
        panic!("a random key is made");
    };
    let proto1 = key1.to_proto();
    assert!(matches!(
        proto1.key_type,
        Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(_))
    ));
    assert_eq!(key_of(&proto1).len(), 32);
    let Some(key2) = AgileSymmetricKey::create_random(&crypto) else {
        panic!("a random key is made");
    };
    assert_ne!(key_of(&proto1), key_of(&key2.to_proto()));
}

#[test]
fn should_encrypt_and_decrypt() {
    let env = Env::new();
    let crypto = env.crypto();
    let Some(key) = AgileSymmetricKey::create_random(&crypto) else {
        panic!("a random key is made");
    };
    let plaintext = vec![1, 2, 3, 4];
    let encrypted = key.encrypt(&crypto, &plaintext);
    // The encrypted data is not the plaintext.
    assert_ne!(plaintext, encrypted);
    assert_eq!(key.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn should_fail_to_decrypt_with_wrong_key() {
    let env = Env::new();
    let crypto = env.crypto();
    let (Some(key1), Some(key2)) = (
        AgileSymmetricKey::create_random(&crypto),
        AgileSymmetricKey::create_random(&crypto),
    ) else {
        panic!("random keys are made");
    };
    let plaintext = vec![1, 2, 3, 4];
    let encrypted = key1.encrypt(&crypto, &plaintext);
    assert_eq!(key2.decrypt(&crypto, &encrypted), None);
}

#[test]
fn should_fail_to_decrypt_corrupted_data() {
    let env = Env::new();
    let crypto = env.crypto();
    let Some(key) = AgileSymmetricKey::create_random(&crypto) else {
        panic!("a random key is made");
    };
    let plaintext = vec![1, 2, 3, 4];
    let encrypted = key.encrypt(&crypto, &plaintext);

    // Truncated payload.
    let mut truncated = encrypted.clone();
    truncated.pop();
    assert_eq!(key.decrypt(&crypto, &truncated), None);

    // Modified ciphertext or tag.
    let mut modified_tag = encrypted.clone();
    let Some(last) = modified_tag.last_mut() else {
        panic!("the ciphertext is not empty");
    };
    *last ^= 1;
    assert_eq!(key.decrypt(&crypto, &modified_tag), None);

    // Corrupted nonce.
    let mut wrong_header = encrypted;
    wrong_header[0] ^= 1;
    assert_eq!(key.decrypt(&crypto, &wrong_header), None);
}

#[test]
fn should_round_trip_proto_aes_256_gcm() {
    let env = Env::new();
    let crypto = env.crypto();
    let Some(original_key) = AgileSymmetricKey::create_random(&crypto) else {
        panic!("a random key is made");
    };
    let proto = original_key.to_proto();
    assert!(matches!(
        proto.key_type,
        Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(_))
    ));
    assert_eq!(key_of(&proto).len(), 32);
    let Some(restored_key) = AgileSymmetricKey::from_proto(&crypto, &proto) else {
        panic!("the proto is a valid key");
    };
    assert!(matches!(
        restored_key.to_proto().key_type,
        Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(_))
    ));
    // The restored key decrypts what the original encrypted.
    let plaintext = vec![1, 2, 3, 4];
    let encrypted = original_key.encrypt(&crypto, &plaintext);
    assert_eq!(restored_key.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn should_support_chacha20_poly1305() {
    let env = Env::new();
    let crypto = env.crypto();
    let proto = chacha_proto(vec![1; 32]);
    let Some(key) = AgileSymmetricKey::from_proto(&crypto, &proto) else {
        panic!("a ChaCha20 key of 32 bytes is valid");
    };
    assert!(matches!(
        key.to_proto().key_type,
        Some(AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(_))
    ));
    let plaintext = vec![1, 2, 3, 4];
    let encrypted = key.encrypt(&crypto, &plaintext);
    assert_eq!(key.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn should_support_legacy_nigori() {
    let env = Env::new();
    let crypto = env.crypto();
    let encryption_key = b"abcdefghijklmnop".to_vec();
    let mac_key = b"qrstuvwxyz123456".to_vec();
    let nigori_key_proto = NigoriKey {
        encryption_key: Some(encryption_key.clone()),
        mac_key: Some(mac_key.clone()),
        unknown_fields: Vec::new(),
    };
    let Some(key) = AgileSymmetricKey::from_legacy_nigori_proto(&nigori_key_proto) else {
        panic!("the legacy key is valid");
    };

    // Encryption and decryption.
    let plaintext = b"hello".to_vec();
    let encrypted = key.encrypt(&crypto, &plaintext);
    assert_eq!(key.decrypt(&crypto, &encrypted), Some(plaintext.clone()));

    // Two-way compatibility with the raw Nigori class.
    let Some(test_nigori) =
        Nigori::create_by_import(NigoriPassKey::for_testing(), &encryption_key, &mac_key)
    else {
        panic!("the raw Nigori key is valid");
    };
    assert_eq!(
        test_nigori.decrypt_from_bytes(&env.primitives, &encrypted),
        Some(plaintext.clone())
    );
    let expected_decrypted = b"hello agile".to_vec();
    let raw_encrypted = test_nigori.encrypt_to_bytes(
        &env.features,
        &env.primitives,
        &env.rng,
        &expected_decrypted,
    );
    assert_eq!(
        key.decrypt(&crypto, &raw_encrypted),
        Some(expected_decrypted)
    );

    // Proto round trip.
    let proto = key.to_proto();
    let Some(AgileSymmetricKey_KeyTypeOneof::LegacyNigori(legacy)) = &proto.key_type else {
        panic!("the proto has the legacy Nigori key");
    };
    assert_eq!(
        legacy.encryption_key.as_deref(),
        Some(encryption_key.as_slice())
    );
    assert_eq!(legacy.mac_key.as_deref(), Some(mac_key.as_slice()));
    let Some(restored) = AgileSymmetricKey::from_proto(&crypto, &proto) else {
        panic!("the restored key is valid");
    };
    assert_eq!(restored.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn should_decrypt_golden_legacy_nigori() {
    let env = Env::new();
    let crypto = env.crypto();
    let encryption_key = hex("4596bf346572497d92b2a0e2146d93c1");
    let mac_key = hex("2292ad9db96fe590b22a58db50f6f545");
    let golden_encrypted_blob = hex(
        "03A49A4C4771DBCB974F55CAC38416492B3B643D2273F35424DA7FF80CCCE9AFB58C46\
         F4975F1EE64A9C82840BB9F8A60CA6470A22ED57320F5F3E50297581C9",
    );
    let proto = NigoriKey {
        encryption_key: Some(encryption_key),
        mac_key: Some(mac_key),
        unknown_fields: Vec::new(),
    };
    let Some(key) = AgileSymmetricKey::from_legacy_nigori_proto(&proto) else {
        panic!("the legacy key is valid");
    };
    assert_eq!(
        key.decrypt(&crypto, &golden_encrypted_blob),
        Some(b"Hello, World!".to_vec())
    );
}
