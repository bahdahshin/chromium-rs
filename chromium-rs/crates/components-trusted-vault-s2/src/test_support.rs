// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A fake [`SecureBoxCrypto`] for the tests of this crate.
//!
//! This is not cryptography. Its keys are the scalars themselves, its ECDH is
//! an XOR (which is symmetric, so both sides agree), its "AEAD" is an XOR with
//! a keystream and a 16-byte keyed checksum, and its "HKDF" and HMAC are simple
//! mixing functions. It is enough to test the logic of the SecureBox format:
//! the framing, the versions and offsets, the order of the inputs, the
//! authentication failures and the error results. It cannot check the output of
//! SecureBox against the known-answer vectors of the C++ tests, because those
//! need the real primitives.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::securebox::{AeadAlgorithm, SecureBoxCrypto};

/// The length of a fake tag, as the AES-GCM tag.
const TAG_LENGTH: usize = 16;

/// The counter that drives the fake random bytes. It is process-wide, so that
/// values differ between calls on any thread.
static RANDOM_COUNTER: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);

/// A splitmix64 step, which is enough for distinct fake random values.
fn splitmix64(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The byte `i` of `data`, cycling through it. An empty `data` gives zero.
fn cyclic_byte(data: &[u8], i: usize) -> u8 {
    if data.is_empty() {
        0
    } else {
        data[i % data.len()]
    }
}

/// A keyed mixing of `parts` into `out.len()` bytes. Each part is preceded by
/// its length, so that the boundaries between parts matter.
fn mix_into(out: &mut [u8], parts: &[&[u8]]) {
    for slot in out.iter_mut() {
        *slot = 0x5a;
    }
    let mut index = 0usize;
    for part in parts {
        for byte in (part.len() as u64).to_le_bytes().iter().chain(part.iter()) {
            let len = out.len();
            if len == 0 {
                return;
            }
            let slot = &mut out[index % len];
            *slot = slot.rotate_left(3) ^ byte.wrapping_add(index as u8).wrapping_mul(31);
            index += 1;
        }
    }
}

/// The fake crypto. Each function is an associated function, as the trait
/// requires.
pub struct FakeCrypto;

impl SecureBoxCrypto for FakeCrypto {
    type PrivateKey = [u8; 32];
    type PublicKey = [u8; 32];

    fn generate_ec_p256() -> Self::PrivateKey {
        let mut key = [0u8; 32];
        for chunk in key.chunks_mut(8) {
            let value = splitmix64(RANDOM_COUNTER.fetch_add(1, Ordering::Relaxed));
            let bytes = value.to_le_bytes();
            let len = chunk.len();
            chunk.copy_from_slice(&bytes[..len]);
        }
        // A zero scalar is not a valid key. Keep the fake consistent with that.
        if key.iter().all(|&byte| byte == 0) {
            key[0] = 1;
        }
        key
    }

    fn private_key_from_ec_p256_scalar(scalar: &[u8]) -> Option<Self::PrivateKey> {
        let key: [u8; 32] = scalar.try_into().ok()?;
        if key.iter().all(|&byte| byte == 0) {
            return None;
        }
        Some(key)
    }

    fn private_key_is_ec_p256(_key: &Self::PrivateKey) -> bool {
        true
    }

    fn private_key_to_ec_p256_scalar(key: &Self::PrivateKey) -> [u8; 32] {
        *key
    }

    fn public_key_from_private_key(key: &Self::PrivateKey) -> Self::PublicKey {
        *key
    }

    fn public_key_from_ec_p256_point(point: &[u8]) -> Option<Self::PublicKey> {
        // The X9.62 uncompressed form: 0x04, x, y. The fake point has x = y.
        if point.len() != 65 || point.first() != Some(&0x04) {
            return None;
        }
        let x = point.get(1..33)?;
        let y = point.get(33..65)?;
        if x != y {
            return None;
        }
        let key: [u8; 32] = x.try_into().ok()?;
        if key.iter().all(|&byte| byte == 0) {
            return None;
        }
        Some(key)
    }

    fn public_key_is_ec_p256(_key: &Self::PublicKey) -> bool {
        true
    }

    fn public_key_to_uncompressed_x962_point(key: &Self::PublicKey) -> Vec<u8> {
        let mut point = Vec::with_capacity(65);
        point.push(0x04);
        point.extend_from_slice(key);
        point.extend_from_slice(key);
        point
    }

    fn ecdh_p256(public_key: &Self::PublicKey, private_key: &Self::PrivateKey) -> [u8; 32] {
        let mut secret = [0u8; 32];
        for (out, (a, b)) in secret.iter_mut().zip(public_key.iter().zip(private_key)) {
            *out = a ^ b;
        }
        secret
    }

    fn hkdf_sha256_aes128_key(key_material: &[u8], salt: &[u8], info: &[u8]) -> [u8; 16] {
        let mut out = [0u8; 16];
        mix_into(&mut out, &[key_material, salt, info]);
        out
    }

    fn random_bytes(length: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(length);
        while out.len() < length {
            let value = splitmix64(RANDOM_COUNTER.fetch_add(1, Ordering::Relaxed));
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.truncate(length);
        out
    }

    fn aead_seal(
        algorithm: AeadAlgorithm,
        key: &[u8],
        plaintext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Vec<u8> {
        // The key length is checked by the caller, as with the real AEAD.
        debug_assert_eq!(key.len(), algorithm.key_size());
        let mut ciphertext: Vec<u8> = plaintext
            .iter()
            .enumerate()
            .map(|(i, &byte)| byte ^ cyclic_byte(key, i) ^ cyclic_byte(nonce, i).wrapping_mul(7))
            .collect();
        let mut tag = [0u8; TAG_LENGTH];
        mix_into(&mut tag, &[key, nonce, additional_data, &ciphertext]);
        ciphertext.extend_from_slice(&tag);
        ciphertext
    }

    fn aead_open(
        algorithm: AeadAlgorithm,
        key: &[u8],
        ciphertext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        debug_assert_eq!(key.len(), algorithm.key_size());
        let body_length = ciphertext.len().checked_sub(TAG_LENGTH)?;
        let (body, tag) = ciphertext.split_at(body_length);
        let mut expected = [0u8; TAG_LENGTH];
        mix_into(&mut expected, &[key, nonce, additional_data, body]);
        if expected.as_slice() != tag {
            return None;
        }
        Some(
            body.iter()
                .enumerate()
                .map(|(i, &byte)| {
                    byte ^ cyclic_byte(key, i) ^ cyclic_byte(nonce, i).wrapping_mul(7)
                })
                .collect(),
        )
    }

    fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
        let mut mac = [0u8; 32];
        mix_into(&mut mac, &[key, data]);
        mac
    }

    fn hmac_sha256_verify(key: &[u8], data: &[u8], mac: &[u8; 32]) -> bool {
        Self::hmac_sha256(key, data) == *mac
    }
}
