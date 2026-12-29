// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A `Cipher` for the tests of the encryptor users of this crate. It is NOT
//! cryptography. It has the properties that the encryptor relies on: a wrong
//! key, nonce or tag fails to open, and random bytes differ between calls. The
//! caller supplies the real AES-256-GCM in production.

use components_services_s1::os_crypt_async::common::encryptor::Cipher;
use crypto_s1::reference::{digest, hmac, Alg};
use crypto_s1::secure_util::secure_mem_equal;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const TAG_LEN: usize = 16;
pub(crate) const BLOCK_LEN: usize = 32;

/// A stand-in for AES-256-GCM, for the tests only. It is NOT cryptography:
/// a keystream from SHA-256 and a truncated HMAC-SHA-256 tag. It has the
/// properties that the encryptor relies on: a wrong key, nonce or tag fails
/// to open, and random bytes differ between calls.
pub(crate) struct FakeCipher;

static RANDOM_COUNTER: AtomicU64 = AtomicU64::new(1);

fn xor_keystream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (index, chunk) in data.chunks(BLOCK_LEN).enumerate() {
        let mut input = Vec::new();
        input.extend_from_slice(key);
        input.extend_from_slice(nonce);
        input.extend_from_slice(&(index as u64).to_le_bytes());
        let stream = digest(Alg::Sha256, &input);
        out.extend(chunk.iter().zip(stream.iter()).map(|(a, b)| a ^ b));
    }
    out
}

fn fake_tag(key: &[u8], nonce: &[u8], body: &[u8]) -> Vec<u8> {
    let mut input = Vec::new();
    input.extend_from_slice(nonce);
    input.extend_from_slice(body);
    hmac(Alg::Sha256, key, &input)[..TAG_LEN].to_vec()
}

impl Cipher for FakeCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let mut out = xor_keystream(key, nonce, plaintext);
        let tag = fake_tag(key, nonce, &out);
        out.extend_from_slice(&tag);
        out
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let split = ciphertext.len().checked_sub(TAG_LEN)?;
        let (body, tag) = ciphertext.split_at(split);
        if !secure_mem_equal(tag, &fake_tag(key, nonce, body)) {
            return None;
        }
        Some(xor_keystream(key, nonce, body))
    }

    fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        Vec::new()
    }

    fn aes_128_cbc_decrypt(&self, _key: &[u8], _iv: &[u8], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn random_bytes(&self, out: &mut [u8]) {
        for chunk in out.chunks_mut(BLOCK_LEN) {
            let n = RANDOM_COUNTER.fetch_add(1, Ordering::Relaxed);
            let block = digest(Alg::Sha256, &n.to_le_bytes());
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
    }
}
