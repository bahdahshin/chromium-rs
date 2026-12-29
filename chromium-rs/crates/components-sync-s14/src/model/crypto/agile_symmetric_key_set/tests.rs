// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `agile_symmetric_key_set_unittest.cc`.

use chromium_proto::components::sync::protocol::agile_encryption_keys::{
    AgileSymmetricKey as ProtoKey, AgileSymmetricKeySet as ProtoKeySet, AgileSymmetricKeySet_Key,
    AgileSymmetricKey_Aes256GcmKey, AgileSymmetricKey_Chacha20Poly1305Key,
    AgileSymmetricKey_KeyTypeOneof,
};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use components_sync_s3::model::crypto::nigori::{Nigori, NigoriPassKey};

use super::super::agile_symmetric_key::tests::Env;
use super::AgileSymmetricKeySet;

fn aes_key(id: u32, key: Vec<u8>) -> AgileSymmetricKeySet_Key {
    AgileSymmetricKeySet_Key {
        key_data: Some(ProtoKey {
            key_type: Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(
                AgileSymmetricKey_Aes256GcmKey {
                    key: Some(key),
                    unknown_fields: Vec::new(),
                },
            )),
            unknown_fields: Vec::new(),
        }),
        key_id: Some(id),
        unknown_fields: Vec::new(),
    }
}

fn chacha_key(id: u32, key: Vec<u8>) -> AgileSymmetricKeySet_Key {
    AgileSymmetricKeySet_Key {
        key_data: Some(ProtoKey {
            key_type: Some(AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(
                AgileSymmetricKey_Chacha20Poly1305Key {
                    key: Some(key),
                    unknown_fields: Vec::new(),
                },
            )),
            unknown_fields: Vec::new(),
        }),
        key_id: Some(id),
        unknown_fields: Vec::new(),
    }
}

fn keyset_proto(primary_key_id: Option<u32>, key: Vec<AgileSymmetricKeySet_Key>) -> ProtoKeySet {
    ProtoKeySet {
        primary_key_id,
        key,
        unknown_fields: Vec::new(),
    }
}

#[test]
fn should_create_empty() {
    let env = Env::new();
    let crypto = env.crypto();
    let keyset = AgileSymmetricKeySet::create_empty();
    assert_eq!(keyset.size(), 0);
    assert_eq!(keyset.primary_key_id(), 0);
    // Encryption and decryption return nothing on an empty keyset.
    assert_eq!(keyset.encrypt(&crypto, &[1, 2, 3]), None);
    assert_eq!(keyset.decrypt(&crypto, &EncryptedData::default()), None);
}

#[test]
fn should_rotate_and_encrypt_decrypt_aead() {
    let env = Env::new();
    let crypto = env.crypto();
    let mut keyset = AgileSymmetricKeySet::create_empty();

    // Rotate to generate the primary key.
    let key_id1 = keyset.rotate_primary_to_newly_generated_random_key(&crypto);
    assert_ne!(key_id1, 0);
    assert_eq!(keyset.size(), 1);
    assert_eq!(keyset.primary_key_id(), key_id1);

    // Encrypt.
    let plaintext = vec![1, 2, 3, 4];
    let Some(encrypted) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    // The modern fields are set, and the legacy ones are not.
    assert!(encrypted.key_name.is_none());
    assert!(encrypted.blob.is_none());
    assert!(encrypted.blob_v2.is_some());
    assert_eq!(encrypted.key_id_v2, Some(key_id1));

    // Decrypt.
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext.clone()));

    // Rotate again.
    let key_id2 = keyset.rotate_primary_to_newly_generated_random_key(&crypto);
    assert_ne!(key_id2, 0);
    assert_ne!(key_id1, key_id2);
    assert_eq!(keyset.size(), 2);
    assert_eq!(keyset.primary_key_id(), key_id2);

    // Encrypt under the new key.
    let Some(encrypted2) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert_eq!(encrypted2.key_id_v2, Some(key_id2));
    assert_eq!(
        keyset.decrypt(&crypto, &encrypted2),
        Some(plaintext.clone())
    );

    // The payload from before the rotation still decrypts.
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn should_support_legacy_nigori_compatibility() {
    let env = Env::new();
    let crypto = env.crypto();
    let encryption_key = b"abcdefghijklmnop".to_vec();
    let mac_key = b"qrstuvwxyz123456".to_vec();

    // The raw legacy Nigori, to compare with.
    let Some(raw_nigori) =
        Nigori::create_by_import(NigoriPassKey::for_testing(), &encryption_key, &mac_key)
    else {
        panic!("the raw Nigori key is valid");
    };
    let expected_legacy_name = raw_nigori.get_key_name(&env.primitives);

    // 1. A proto with a legacy key, to check FromProto.
    let proto = keyset_proto(
        Some(42),
        vec![AgileSymmetricKeySet_Key {
            key_data: Some(ProtoKey {
                key_type: Some(AgileSymmetricKey_KeyTypeOneof::LegacyNigori(NigoriKey {
                    encryption_key: Some(encryption_key.clone()),
                    mac_key: Some(mac_key.clone()),
                    unknown_fields: Vec::new(),
                })),
                unknown_fields: Vec::new(),
            }),
            key_id: Some(42),
            unknown_fields: Vec::new(),
        }],
    );
    let Some(mut keyset) = AgileSymmetricKeySet::from_proto(&crypto, &proto) else {
        panic!("the keyset proto is valid");
    };
    assert_eq!(keyset.size(), 1);
    assert_eq!(keyset.primary_key_id(), 42);

    // 2. Encrypt under the legacy key: only the legacy fields are set.
    let plaintext = b"hello".to_vec();
    let Some(encrypted) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert_eq!(
        encrypted.key_name.as_deref(),
        Some(expected_legacy_name.as_str())
    );
    assert!(encrypted.blob.is_some());
    assert!(encrypted.blob_v2.is_none());
    assert!(encrypted.key_id_v2.is_none());
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext.clone()));

    // 3. A payload from an older non-agile client, with only the legacy fields.
    let raw_base64_ciphertext =
        raw_nigori.encrypt(&env.features, &env.primitives, &env.rng, b"hello");
    let legacy_only_encrypted = EncryptedData {
        key_name: Some(expected_legacy_name),
        blob: Some(raw_base64_ciphertext),
        ..EncryptedData::default()
    };
    // The keyset decrypts it with a lookup by name.
    assert_eq!(
        keyset.decrypt(&crypto, &legacy_only_encrypted),
        Some(plaintext.clone())
    );

    // 4. Rotate the keyset that has a legacy key to a new modern key.
    let modern_key_id = keyset.rotate_primary_to_newly_generated_random_key(&crypto);
    assert_ne!(modern_key_id, 42);
    assert_eq!(keyset.size(), 2);
    assert_eq!(keyset.primary_key_id(), modern_key_id);

    // Encrypt under the new key: only the modern fields are set.
    let Some(encrypted_modern) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert!(encrypted_modern.key_name.is_none());
    assert!(encrypted_modern.blob.is_none());
    assert!(encrypted_modern.blob_v2.is_some());
    assert_eq!(encrypted_modern.key_id_v2, Some(modern_key_id));
    assert_eq!(
        keyset.decrypt(&crypto, &encrypted_modern),
        Some(plaintext.clone())
    );

    // The old legacy payload still decrypts.
    assert_eq!(
        keyset.decrypt(&crypto, &legacy_only_encrypted),
        Some(plaintext)
    );
}

#[test]
fn should_round_trip_proto() {
    let env = Env::new();
    let crypto = env.crypto();
    let mut original = AgileSymmetricKeySet::create_empty();
    let key_id = original.rotate_primary_to_newly_generated_random_key(&crypto);

    let proto = original.to_proto();
    assert_eq!(proto.primary_key_id, Some(key_id));
    assert_eq!(proto.key.len(), 1);
    assert_eq!(proto.key[0].key_id, Some(key_id));
    assert!(matches!(
        proto.key[0]
            .key_data
            .as_ref()
            .and_then(|k| k.key_type.as_ref()),
        Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(_))
    ));

    let Some(restored) = AgileSymmetricKeySet::from_proto(&crypto, &proto) else {
        panic!("the proto of a keyset is valid");
    };
    assert_eq!(restored.size(), 1);
    assert_eq!(restored.primary_key_id(), key_id);

    let plaintext = vec![1, 2, 3, 4];
    let Some(encrypted) = original.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert_eq!(restored.decrypt(&crypto, &encrypted), Some(plaintext));
}

#[test]
fn from_proto_should_reject_invalid_invariants() {
    let env = Env::new();
    let crypto = env.crypto();

    // 1. The primary key ID is set, but the keyset is empty.
    let proto = keyset_proto(Some(42), Vec::new());
    assert!(AgileSymmetricKeySet::from_proto(&crypto, &proto).is_none());

    // 2. The keyset has keys, but no primary key ID.
    let mut proto = keyset_proto(None, vec![aes_key(42, vec![b'1'; 32])]);
    assert!(AgileSymmetricKeySet::from_proto(&crypto, &proto).is_none());

    // 3. The primary key ID matches no key in the set.
    proto.primary_key_id = Some(43);
    assert!(AgileSymmetricKeySet::from_proto(&crypto, &proto).is_none());

    // 4. Duplicate key IDs.
    proto.primary_key_id = Some(42);
    proto.key.push(chacha_key(42, vec![b'2'; 32]));
    assert!(AgileSymmetricKeySet::from_proto(&crypto, &proto).is_none());
}

#[test]
fn from_proto_should_tolerate_malformed_non_primary_keys() {
    let env = Env::new();
    let crypto = env.crypto();
    let mut proto = keyset_proto(
        Some(42),
        vec![
            // The primary key: a valid AES-256-GCM key.
            aes_key(42, vec![b'1'; 32]),
            // A malformed key that is not primary: the size is wrong.
            aes_key(43, vec![b'2'; 15]),
        ],
    );

    // 1. FromProto works, and ignores the malformed key.
    let Some(keyset) = AgileSymmetricKeySet::from_proto(&crypto, &proto) else {
        panic!("the malformed key is not primary, so it is skipped");
    };
    assert_eq!(keyset.size(), 1);
    let plaintext = vec![9, 9, 9];
    let Some(encrypted) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert_eq!(encrypted.key_id_v2, Some(42));
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext));

    // 2. If the malformed key is primary, FromProto fails.
    proto.primary_key_id = Some(43);
    assert!(AgileSymmetricKeySet::from_proto(&crypto, &proto).is_none());
}

#[test]
fn should_decrypt_modern_blob_without_key_id() {
    let env = Env::new();
    let crypto = env.crypto();
    let mut keyset = AgileSymmetricKeySet::create_empty();
    let key_id1 = keyset.rotate_primary_to_newly_generated_random_key(&crypto);
    let plaintext = vec![1, 2, 3, 4];

    // Encrypt under key 1, the primary key.
    let Some(mut encrypted) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    assert_eq!(encrypted.key_id_v2, Some(key_id1));

    // Without the key ID, the primary key is tried first.
    encrypted.key_id_v2 = None;
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext.clone()));

    // Rotate, so that key 1 is no longer primary.
    let key_id2 = keyset.rotate_primary_to_newly_generated_random_key(&crypto);
    assert_ne!(key_id1, key_id2);

    let Some(mut encrypted2) = keyset.encrypt(&crypto, &plaintext) else {
        panic!("the keyset has a primary key");
    };
    encrypted2.key_id_v2 = None;
    assert_eq!(
        keyset.decrypt(&crypto, &encrypted2),
        Some(plaintext.clone())
    );

    // The payload under key 1 still decrypts, through the other keys.
    encrypted.key_id_v2 = None;
    assert_eq!(keyset.decrypt(&crypto, &encrypted), Some(plaintext));
}
