// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/encrypted_messages/message_encrypter.h` and `.cc`: encrypts a
//! serialized message to a server public key, and decrypts it for tests.
//!
//! The C++ calls BoringSSL through `crypto::keypair`, `crypto::kex`,
//! `crypto::kdf`, `crypto::aead`. Here those are the `crypto_s2` functions,
//! which take the [`KeyLibrary`] and [`AeadLibrary`] of the caller, and the
//! `crypto_s1` HKDF, which takes the [`Primitives`] of the caller.

use crypto_s1::hash::HashKind;
use crypto_s1::kdf;
use crypto_s1::primitives::Primitives;
use crypto_s2::aead::{self, AeadLibrary, Algorithm as AeadAlgorithm};
use crypto_s2::kex;
use crypto_s2::keypair::{KeyLibrary, PrivateKey, PublicKey};

use chromium_proto::components::encrypted_messages::encrypted_message::{
    EncryptedMessage, EncryptedMessage_Algorithm,
};

/// `kAeadAlgorithm`.
const AEAD_ALGORITHM: AeadAlgorithm = AeadAlgorithm::Aes128CtrHmacSha256;

/// `GetHkdfSubkeySecret`. Computes the X25519 shared secret of `ours` and
/// `theirs`, then derives `subkey_length` bytes from it with HKDF-SHA256, an
/// empty salt and `hkdf_label` as the info. Returns `None` where the C++ returns
/// false, which is when X25519 fails.
fn get_hkdf_subkey_secret<L: KeyLibrary>(
    lib: &L,
    primitives: &dyn Primitives,
    subkey_length: usize,
    ours: &PrivateKey<L::Key>,
    theirs: &PublicKey<L::Key>,
    hkdf_label: &[u8],
) -> Option<Vec<u8>> {
    let mut shared_secret = [0u8; 32];
    if !kex::x25519(lib, theirs, ours, &mut shared_secret) {
        return None;
    }

    let mut secret = vec![0u8; subkey_length];
    kdf::hkdf(
        primitives,
        HashKind::Sha256,
        &shared_secret,
        &[],
        hkdf_label,
        &mut secret,
    );
    Some(secret)
}

/// `EncryptSerializedMessage`. Encrypts `message` to `server_public_key`, with
/// a fresh ephemeral X25519 key pair. On success, sets the fields of
/// `encrypted_message`: the ciphertext with its tag, the server key version, the
/// ephemeral public key and the algorithm. Returns false where the C++ does.
/// `encrypted_message` is not changed on failure.
///
/// The C++ `std::string_view` label is `hkdf_label`, and the C++
/// `const std::string&` message is `message`: both are bytes.
pub fn encrypt_serialized_message<L: KeyLibrary + AeadLibrary>(
    lib: &L,
    primitives: &dyn Primitives,
    server_public_key: &[u8; 32],
    server_public_key_version: u32,
    hkdf_label: &[u8],
    message: &[u8],
    encrypted_message: &mut EncryptedMessage,
) -> bool {
    // Generate an ephemeral key pair to generate a shared secret.
    let private_key = PrivateKey::generate_x25519(lib);
    let public_key = private_key.to_x25519_public_key(lib);

    let Some(key) = get_hkdf_subkey_secret(
        lib,
        primitives,
        aead::key_size_for(lib, AEAD_ALGORITHM),
        &private_key,
        &PublicKey::from_x25519_public_key(lib, server_public_key),
        hkdf_label,
    ) else {
        return false;
    };

    // Use an all-zero nonce because the key is random per-message.
    let nonce = vec![0u8; aead::nonce_size_for(lib, AEAD_ALGORITHM)];

    let ciphertext = aead::seal(lib, AEAD_ALGORITHM, &key, message, &nonce, &[]);

    encrypted_message.encrypted_message = Some(ciphertext);
    encrypted_message.server_public_key_version = Some(server_public_key_version);
    encrypted_message.client_public_key = Some(public_key.to_vec());
    encrypted_message.algorithm =
        Some(EncryptedMessage_Algorithm::AEAD_ECDH_AES_128_CTR_HMAC_SHA256);
    true
}

/// `DecryptMessageForTesting`. Decrypts a message that
/// [`encrypt_serialized_message`] made. Used only by tests. Sets
/// `decrypted_serialized_message` on success, and leaves it unchanged where the
/// C++ returns false.
pub fn decrypt_message_for_testing<L: KeyLibrary + AeadLibrary>(
    lib: &L,
    primitives: &dyn Primitives,
    server_private_key: &[u8; 32],
    hkdf_label: &[u8],
    encrypted_message: &EncryptedMessage,
    decrypted_serialized_message: &mut Vec<u8>,
) -> bool {
    let client_public_key_span = encrypted_message.client_public_key();
    let Ok(client_public_key) = <&[u8; 32]>::try_from(client_public_key_span) else {
        return false;
    };

    let Some(key) = get_hkdf_subkey_secret(
        lib,
        primitives,
        aead::key_size_for(lib, AEAD_ALGORITHM),
        &PrivateKey::from_x25519_private_key(lib, server_private_key),
        &PublicKey::from_x25519_public_key(lib, client_public_key),
        hkdf_label,
    ) else {
        return false;
    };

    // Use an all-zero nonce because the key is random per-message.
    let nonce = vec![0u8; aead::nonce_size_for(lib, AEAD_ALGORITHM)];

    let Some(plaintext) = aead::open(
        lib,
        AEAD_ALGORITHM,
        &key,
        encrypted_message.encrypted_message(),
        &nonce,
        &[],
    ) else {
        return false;
    };

    *decrypted_serialized_message = plaintext;
    true
}

#[cfg(test)]
mod tests;
