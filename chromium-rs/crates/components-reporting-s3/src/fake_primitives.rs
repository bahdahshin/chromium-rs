// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only stand-in for the cryptography of `components/reporting/encryption`.
//!
//! The C++ tests use BoringSSL through `testing_primitives.cc`. This module
//! builds the same calls from SHA-256 and HMAC-SHA-256 of the test reference
//! implementation, and keeps the shape of each result:
//!
//! - The X25519 exchange is symmetric: the shared secret is the digest of the
//!   two public values in sorted order, so both peers compute the same secret.
//!   A public value is the digest of the private key. The exchange always
//!   succeeds.
//! - HKDF is the real HKDF-SHA-256 with an empty salt and info.
//! - ChaCha20-Poly1305 is replaced by a keystream of SHA-256 blocks with an
//!   HMAC-SHA-256 tag of 16 bytes. Opening checks the tag, so a wrong key or
//!   changed data is refused.
//! - An Ed25519 signature is the digest of the key and the message, and it
//!   verifies only for that key and that message.
//!
//! None of this is secure. It lets the tests check the logic of the port.

use crate::rand_util::random_bytes;
use crate::testing_primitives::KeyPrimitives;
use components_services_s5::primitives::{Primitives, KEY_SIZE, NONCE_SIZE, SIGNATURE_SIZE};
use crypto_s1::reference::{digest, hkdf, hmac, Alg};

/// The length of the ChaCha20-Poly1305 tag.
const TAG_SIZE: usize = 16;

/// The fake primitives. It holds no state.
#[derive(Debug, Default, Clone, Copy)]
pub struct FakePrimitives;

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let joined: Vec<u8> = parts.concat();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest(Alg::Sha256, &joined));
    out
}

fn keystream_xor(key: &[u8; KEY_SIZE], nonce: &[u8; NONCE_SIZE], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (index, chunk) in data.chunks(32).enumerate() {
        let block = sha256(&[b"ks", key, nonce, &(index as u64).to_le_bytes()]);
        out.extend(chunk.iter().zip(block.iter()).map(|(a, b)| a ^ b));
    }
    out
}

fn tag_of(key: &[u8; KEY_SIZE], nonce: &[u8; NONCE_SIZE], ciphertext: &[u8]) -> [u8; TAG_SIZE] {
    let mut message = nonce.to_vec();
    message.extend_from_slice(ciphertext);
    let full = hmac(Alg::Sha256, key, &message);
    let mut tag = [0u8; TAG_SIZE];
    tag.copy_from_slice(&full[..TAG_SIZE]);
    tag
}

/// The signature that the fake verifier accepts for `key` and `message`.
pub fn fake_sign(key: &[u8; KEY_SIZE], message: &[u8]) -> [u8; SIGNATURE_SIZE] {
    let first = sha256(&[b"sig", key, message]);
    let second = sha256(&[b"sig2", key, message]);
    let mut signature = [0u8; SIGNATURE_SIZE];
    signature[..32].copy_from_slice(&first);
    signature[32..].copy_from_slice(&second);
    signature
}

/// The public key of the fake Ed25519 key pair with the private key `private`.
pub fn fake_ed25519_public(private: &[u8; KEY_SIZE]) -> [u8; KEY_SIZE] {
    sha256(&[b"ed-pub", private])
}

/// The signature of `message` by the fake Ed25519 key pair with the private key `private`.
pub fn fake_ed25519_sign(private: &[u8; KEY_SIZE], message: &[u8]) -> [u8; SIGNATURE_SIZE] {
    fake_sign(&fake_ed25519_public(private), message)
}

impl Primitives for FakePrimitives {
    type X25519PrivateKey = [u8; KEY_SIZE];

    fn generate_x25519_private_key(&self) -> [u8; KEY_SIZE] {
        let mut key = [0u8; KEY_SIZE];
        random_bytes(&mut key);
        key
    }

    fn x25519_public_value(&self, key: &[u8; KEY_SIZE]) -> [u8; KEY_SIZE] {
        sha256(&[b"pub", key])
    }

    fn x25519(
        &self,
        peer_public_value: &[u8; KEY_SIZE],
        key: &[u8; KEY_SIZE],
        shared_secret: &mut [u8; KEY_SIZE],
    ) -> bool {
        let own = self.x25519_public_value(key);
        let (low, high) = if own <= *peer_public_value {
            (own, *peer_public_value)
        } else {
            (*peer_public_value, own)
        };
        *shared_secret = sha256(&[b"dh", &low, &high]);
        true
    }

    fn hkdf_sha256_empty_salt_and_info(
        &self,
        shared_secret: &[u8; KEY_SIZE],
        symmetric_key: &mut [u8; KEY_SIZE],
    ) {
        symmetric_key.copy_from_slice(&hkdf(Alg::Sha256, shared_secret, &[], &[], KEY_SIZE));
    }

    fn chacha20_poly1305_seal(
        &self,
        key: &[u8; KEY_SIZE],
        nonce: &[u8; NONCE_SIZE],
        input: &[u8],
    ) -> Vec<u8> {
        let mut output = keystream_xor(key, nonce, input);
        let tag = tag_of(key, nonce, &output);
        output.extend_from_slice(&tag);
        output
    }

    fn ed25519_verify(
        &self,
        verification_key: &[u8; KEY_SIZE],
        message: &[u8],
        signature: &[u8; SIGNATURE_SIZE],
    ) -> bool {
        *signature == fake_sign(verification_key, message)
    }
}

impl KeyPrimitives for FakePrimitives {
    fn x25519_private_key_from_bytes(&self, bytes: &[u8; KEY_SIZE]) -> [u8; KEY_SIZE] {
        *bytes
    }

    fn x25519_private_key_to_bytes(&self, key: &[u8; KEY_SIZE]) -> [u8; KEY_SIZE] {
        *key
    }

    fn chacha20_poly1305_open(
        &self,
        key: &[u8; KEY_SIZE],
        nonce: &[u8; NONCE_SIZE],
        input: &[u8],
    ) -> Option<Vec<u8>> {
        if input.len() < TAG_SIZE {
            return None;
        }
        let (ciphertext, tag) = input.split_at(input.len() - TAG_SIZE);
        if tag != tag_of(key, nonce, ciphertext) {
            return None;
        }
        Some(keystream_xor(key, nonce, ciphertext))
    }
}
