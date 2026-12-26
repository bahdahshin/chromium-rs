// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `crypto/encrypt_unittest.cc` that do not need BoringSSL's RSA.
//!
//! The C++ tests use the fixed RSA-2048 and RSA-4096 keys of `crypto/test_support`.
//! These tests make keys of the same sizes with [`FakeKeyLibrary`], whose
//! RSA-OAEP is a stand-in with the same sizes.

use super::*;
use crate::keypair::{KeyId, PrivateKey, PublicKey};
use crate::test_support::{FakeKey, FakeKeyLibrary};
use crypto_s1::subtle_passkey::SubtlePassKey;
use std::panic::catch_unwind;

#[test]
fn rsa_oaep_sha1() {
    let lib = FakeKeyLibrary;
    let private_key = PrivateKey::generate_rsa_2048(&lib);
    let public_key = PublicKey::from_private_key(&lib, &private_key);

    let plaintext = vec![1u8, 2, 3, 4, 5];

    let ciphertext = encrypt(&lib, EncryptionKind::RsaOaepSha1, &public_key, &plaintext);
    assert_ne!(plaintext, ciphertext);
    // RSA 2048 ciphertext size is 256 bytes.
    assert_eq!(ciphertext.len(), 256);

    let decrypted = decrypt(&lib, EncryptionKind::RsaOaepSha1, &private_key, &ciphertext);
    assert_eq!(decrypted.as_deref(), Some(&plaintext[..]));
}

#[test]
fn too_large_message() {
    let lib = FakeKeyLibrary;
    let private_key = PrivateKey::generate_rsa_2048(&lib);
    let public_key = PublicKey::from_private_key(&lib, &private_key);

    let max_plaintext_size =
        get_max_plaintext_size_public(&lib, EncryptionKind::RsaOaepSha1, &public_key);
    let too_large_plaintext = vec![0u8; max_plaintext_size + 1];

    // Encrypt should crash because the plaintext is too large.
    assert!(catch_unwind(|| encrypt(
        &lib,
        EncryptionKind::RsaOaepSha1,
        &public_key,
        &too_large_plaintext
    ))
    .is_err());

    let ciphertext_size = get_ciphertext_size_private(&lib, &private_key);
    let too_large_ciphertext = vec![0u8; ciphertext_size + 1];

    // Decrypt should return None because the ciphertext is too large.
    let decrypted = decrypt(
        &lib,
        EncryptionKind::RsaOaepSha1,
        &private_key,
        &too_large_ciphertext,
    );
    assert_eq!(decrypted, None);
}

#[test]
fn get_sizes() {
    let lib = FakeKeyLibrary;
    let private_key_2048 = PrivateKey::generate_rsa_2048(&lib);
    let public_key_2048 = PublicKey::from_private_key(&lib, &private_key_2048);

    assert_eq!(get_ciphertext_size_public(&lib, &public_key_2048), 256);
    assert_eq!(get_ciphertext_size_private(&lib, &private_key_2048), 256);
    assert_eq!(
        get_max_plaintext_size_public(&lib, EncryptionKind::RsaOaepSha1, &public_key_2048),
        214
    );
    assert_eq!(
        get_max_plaintext_size_private(&lib, EncryptionKind::RsaOaepSha1, &private_key_2048),
        214
    );

    let private_key_4096 = PrivateKey::from_evp_pkey(
        FakeKey {
            id: KeyId::Rsa,
            bits: 4096,
            private: true,
        },
        SubtlePassKey::for_testing(),
    );
    let public_key_4096 = PublicKey::from_private_key(&lib, &private_key_4096);

    assert_eq!(get_ciphertext_size_public(&lib, &public_key_4096), 512);
    assert_eq!(get_ciphertext_size_private(&lib, &private_key_4096), 512);
    assert_eq!(
        get_max_plaintext_size_public(&lib, EncryptionKind::RsaOaepSha1, &public_key_4096),
        470
    );
    assert_eq!(
        get_max_plaintext_size_private(&lib, EncryptionKind::RsaOaepSha1, &private_key_4096),
        470
    );
}

#[test]
fn invalid_key_type() {
    let lib = FakeKeyLibrary;
    // Generate an EC key pair, which should not work with RSA OAEP.
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let public_key = PublicKey::from_private_key(&lib, &private_key);

    let plaintext = [1u8, 2, 3, 4, 5];

    // Encrypt should crash because it's not an RSA key.
    assert!(
        catch_unwind(|| encrypt(&lib, EncryptionKind::RsaOaepSha1, &public_key, &plaintext))
            .is_err()
    );

    // Decrypt should also crash because it's not an RSA key.
    let dummy_ciphertext = vec![0u8; 256];
    assert!(catch_unwind(|| decrypt(
        &lib,
        EncryptionKind::RsaOaepSha1,
        &private_key,
        &dummy_ciphertext
    ))
    .is_err());
}
