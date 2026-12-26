// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only stand-ins for the cipher. This is NOT cryptography and must not be
//! used outside tests. The stand-in keeps the properties that the encryptor logic
//! relies on: a wrong key, nonce or tag fails to open; a changed byte fails;
//! random bytes differ between calls. It does not hide data, and it is not
//! secure. Production code takes a real [`Cipher`] from the caller.

use std::cell::Cell;
use std::sync::Arc;

use super::encryptor::Cipher;

const TAG_LENGTH: usize = 16;
const BLOCK_LENGTH: usize = 16;

/// FNV-1a over each part, with a separator after each one.
fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &byte in *part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// A stream of `len` bytes that depends on `key` and `nonce`.
fn keystream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
    let mut state = fnv1a(&[b"stream", key, nonce]) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A tag over the key, nonce and ciphertext.
fn tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> [u8; TAG_LENGTH] {
    let first = fnv1a(&[b"tag", key, nonce, ciphertext]).to_le_bytes();
    let second = fnv1a(&[b"tag2", ciphertext, key, nonce]).to_le_bytes();
    let mut out = [0u8; TAG_LENGTH];
    out[..8].copy_from_slice(&first);
    out[8..].copy_from_slice(&second);
    out
}

fn xor_with(data: &[u8], stream: &[u8]) -> Vec<u8> {
    data.iter().zip(stream).map(|(a, b)| a ^ b).collect()
}

thread_local! {
    static RANDOM_COUNTER: Cell<u64> = const { Cell::new(1) };
}

/// The stand-in cipher. See the module documentation.
pub(crate) struct TestCipher;

impl Cipher for TestCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let ciphertext = xor_with(plaintext, &keystream(key, nonce, plaintext.len()));
        let mut output = ciphertext.clone();
        output.extend_from_slice(&tag(key, nonce, &ciphertext));
        output
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let body_length = ciphertext.len().checked_sub(TAG_LENGTH)?;
        let (body, given_tag) = ciphertext.split_at(body_length);
        if tag(key, nonce, body) != given_tag {
            return None;
        }
        Some(xor_with(body, &keystream(key, nonce, body.len())))
    }

    fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
        // PKCS#7 padding: every pad byte holds the pad length.
        let pad_length = BLOCK_LENGTH - plaintext.len() % BLOCK_LENGTH;
        let mut padded = plaintext.to_vec();
        padded.extend(std::iter::repeat_n(pad_length as u8, pad_length));
        xor_with(&padded, &keystream(key, iv, padded.len()))
    }

    fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(BLOCK_LENGTH) {
            return None;
        }
        let padded = xor_with(ciphertext, &keystream(key, iv, ciphertext.len()));
        let pad_length = usize::from(*padded.last()?);
        if pad_length == 0 || pad_length > BLOCK_LENGTH || pad_length > padded.len() {
            return None;
        }
        let (body, pad) = padded.split_at(padded.len() - pad_length);
        if pad.iter().any(|&byte| usize::from(byte) != pad_length) {
            return None;
        }
        Some(body.to_vec())
    }

    fn random_bytes(&self, out: &mut [u8]) {
        let counter = RANDOM_COUNTER.with(|counter| {
            let value = counter.get();
            counter.set(value.wrapping_add(1));
            value
        });
        out.copy_from_slice(&keystream(b"random", &counter.to_le_bytes(), out.len()));
    }
}

/// A [`Cipher`] for tests.
pub(crate) fn test_cipher() -> Arc<dyn Cipher> {
    Arc::new(TestCipher)
}

/// A deterministic 32-byte key derived from `seed`. This stands in for HKDF in the
/// tests. It is not a key derivation function.
pub(crate) fn derive_aes256_key(seed: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&keystream(b"derive", seed, 32));
    out
}
