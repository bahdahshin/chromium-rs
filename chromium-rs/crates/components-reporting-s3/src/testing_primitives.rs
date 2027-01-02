// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/testing_primitives.{h,cc}`.
//!
//! The C++ file calls BoringSSL directly. Here the calls go through
//! [`KeyPrimitives`], which extends `components_services_s5::primitives::Primitives`
//! with the operations that the test code needs: the raw bytes of a private
//! key, and the AEAD open.

use components_services_s5::primitives::{Primitives, KEY_SIZE, NONCE_SIZE};

/// The primitives of the test code. The private key is kept as bytes in
/// the tests, so the key type must convert to and from bytes, and the AEAD must
/// open what it seals.
pub trait KeyPrimitives: Primitives {
    /// `crypto::keypair::PrivateKey::FromX25519PrivateKey`.
    fn x25519_private_key_from_bytes(&self, bytes: &[u8; KEY_SIZE]) -> Self::X25519PrivateKey;

    /// `PrivateKey::ToX25519PrivateKey`.
    fn x25519_private_key_to_bytes(&self, key: &Self::X25519PrivateKey) -> [u8; KEY_SIZE];

    /// `crypto::aead::Open(CHACHA20_POLY1305, key, input, nonce, {})`. `input`
    /// is the ciphertext with its tag. Returns `None` if the tag does not match.
    fn chacha20_poly1305_open(
        &self,
        key: &[u8; KEY_SIZE],
        nonce: &[u8; NONCE_SIZE],
        input: &[u8],
    ) -> Option<Vec<u8>>;
}

/// `test::GenerateEncryptionKeyPair`: a new X25519 private key and its public value.
pub fn generate_encryption_key_pair<P: KeyPrimitives + ?Sized>(
    primitives: &P,
    private_key: &mut [u8; KEY_SIZE],
    public_value: &mut [u8; KEY_SIZE],
) {
    let key = primitives.generate_x25519_private_key();
    *private_key = primitives.x25519_private_key_to_bytes(&key);
    *public_value = primitives.x25519_public_value(&key);
}

/// `test::RestoreSharedSecret`: the X25519 exchange of `private_key` with
/// `peer_public_value`. Returns whether the exchange succeeded. The C++ helper
/// asserts that it did; the caller decides what to do instead.
pub fn restore_shared_secret<P: KeyPrimitives + ?Sized>(
    primitives: &P,
    private_key: &[u8; KEY_SIZE],
    peer_public_value: &[u8; KEY_SIZE],
    shared_secret: &mut [u8; KEY_SIZE],
) -> bool {
    let key = primitives.x25519_private_key_from_bytes(private_key);
    primitives.x25519(peer_public_value, &key, shared_secret)
}

/// `test::PerformSymmetricDecryption`: opens `input_data`, whose first
/// `NONCE_SIZE` bytes are the nonce. Returns `None` if the input is too short
/// or the tag does not match. The C++ helper asserts that the open succeeded.
pub fn perform_symmetric_decryption<P: KeyPrimitives + ?Sized>(
    primitives: &P,
    key: &[u8; KEY_SIZE],
    input_data: &[u8],
) -> Option<Vec<u8>> {
    if input_data.len() < NONCE_SIZE {
        return None;
    }
    let (nonce, ciphertext) = input_data.split_at(NONCE_SIZE);
    let nonce: &[u8; NONCE_SIZE] = nonce.try_into().ok()?;
    primitives.chacha20_poly1305_open(key, nonce, ciphertext)
}
