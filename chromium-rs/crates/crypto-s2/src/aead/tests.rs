// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `crypto/aead_unittest.cc`.
//!
//! The C++ tests use BoringSSL's ciphers. These tests use [`FakeAead`], a
//! stand-in that is not a cipher. It only checks what this crate does: that the
//! key and nonce reach the library, that the ciphertext is longer than the
//! plaintext, and that a wrong key or nonce fails. The sizes come from the same
//! table that the fake uses.

use super::*;
use std::panic::catch_unwind;

/// The tag length of [`FakeAead`].
const TAG_LEN: usize = 16;

/// An AEAD library that is not a cipher. The context holds the algorithm and
/// the key, and the tag is a keyed mix of the key, nonce, associated data and
/// ciphertext.
#[derive(Debug, Default)]
struct FakeAead;

const ALL_ALGORITHMS: [Algorithm; 5] = [
    Algorithm::Aes128CtrHmacSha256,
    Algorithm::Aes128Gcm,
    Algorithm::Aes256Gcm,
    Algorithm::Aes256GcmSiv,
    Algorithm::ChaCha20Poly1305,
];

/// The key sizes of BoringSSL's AEADs.
fn fake_key_length(algorithm: Algorithm) -> usize {
    match algorithm {
        Algorithm::Aes128CtrHmacSha256 => 32,
        Algorithm::Aes128Gcm => 16,
        Algorithm::Aes256Gcm | Algorithm::Aes256GcmSiv | Algorithm::ChaCha20Poly1305 => 32,
    }
}

/// The nonce sizes of BoringSSL's AEADs.
fn fake_nonce_length(algorithm: Algorithm) -> usize {
    match algorithm {
        Algorithm::Aes128CtrHmacSha256 => 16,
        _ => 12,
    }
}

/// Mixes `bytes` into a 16-byte state. Not a secure MAC.
fn mix(key: &[u8], parts: &[&[u8]]) -> [u8; TAG_LEN] {
    let mut state = [0u8; TAG_LEN];
    let mut position = 0usize;
    for part in parts {
        for &byte in *part {
            let slot = position % TAG_LEN;
            state[slot] = state[slot].wrapping_mul(31).wrapping_add(byte) ^ 0x5a;
            position += 1;
        }
        position += 7;
    }
    for (index, &byte) in key.iter().enumerate() {
        let slot = index % TAG_LEN;
        state[slot] = state[slot].rotate_left(3) ^ byte;
    }
    state
}

/// XORs `data` with a key and nonce stream. Not a secure stream cipher.
fn xor_stream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    data.iter()
        .enumerate()
        .map(|(index, &byte)| {
            let k = key.get(index % key.len().max(1)).copied().unwrap_or(0);
            let n = nonce.get(index % nonce.len().max(1)).copied().unwrap_or(0);
            byte ^ k ^ n ^ (index as u8)
        })
        .collect()
}

impl AeadLibrary for FakeAead {
    type Context = (Algorithm, Vec<u8>);

    fn key_length(&self, algorithm: Algorithm) -> usize {
        fake_key_length(algorithm)
    }

    fn nonce_length(&self, algorithm: Algorithm) -> usize {
        fake_nonce_length(algorithm)
    }

    fn max_overhead(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128CtrHmacSha256 => 32,
            _ => TAG_LEN,
        }
    }

    fn init(&self, algorithm: Algorithm, key: &[u8]) -> Option<Self::Context> {
        (key.len() == fake_key_length(algorithm)).then(|| (algorithm, key.to_vec()))
    }

    fn seal(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        let (algorithm, key) = ctx;
        if nonce.len() != fake_nonce_length(*algorithm) {
            return None;
        }
        let body = xor_stream(key, nonce, plaintext);
        let tag = mix(key, &[nonce, additional_data, &body]);
        let mut out = body;
        out.extend_from_slice(&tag);
        Some(out)
    }

    fn open(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        let (algorithm, key) = ctx;
        if nonce.len() != fake_nonce_length(*algorithm) || ciphertext.len() < TAG_LEN {
            return None;
        }
        let (body, tag) = ciphertext.split_at(ciphertext.len() - TAG_LEN);
        if mix(key, &[nonce, additional_data, body]) != tag {
            return None;
        }
        Some(xor_stream(key, nonce, body))
    }
}

fn fixed_key(algorithm: Algorithm, fill: u8) -> Vec<u8> {
    vec![fill; fake_key_length(algorithm)]
}

fn fixed_nonce(algorithm: Algorithm, fill: u8) -> Vec<u8> {
    vec![fill; fake_nonce_length(algorithm)]
}

#[test]
fn seal_open_string() {
    for alg in ALL_ALGORITHMS {
        let lib = FakeAead;
        let aead = Aead::new(&lib, alg, &fixed_key(alg, 0));
        let nonce = fixed_nonce(alg, 0);
        let plaintext = b"this is the plaintext";
        let ad = b"this is the additional data";
        let ciphertext = aead.seal_legacy(plaintext, &nonce, ad);
        let ciphertext = ciphertext.expect("seal");
        assert!(ciphertext.len() > plaintext.len());

        let decrypted = aead.open_legacy(&ciphertext, &nonce, ad);
        assert_eq!(decrypted.as_deref(), Some(&plaintext[..]));
    }
}

#[test]
fn seal_open_span() {
    for alg in ALL_ALGORITHMS {
        let lib = FakeAead;
        let aead = Aead::new(&lib, alg, &fixed_key(alg, 0));
        assert_eq!(aead.key_length(), fake_key_length(alg));
        assert_eq!(aead.nonce_length(), fake_nonce_length(alg));
        let nonce = fixed_nonce(alg, 0);
        let plaintext = [0x01, 0x23, 0x45, 0x67];
        let ad = [0x89, 0xab, 0xcd, 0xef];
        let ciphertext = aead.seal(&plaintext, &nonce, &ad);
        assert!(ciphertext.len() > plaintext.len());

        let decrypted = aead.open(&ciphertext, &nonce, &ad);
        assert_eq!(decrypted.as_deref(), Some(&plaintext[..]));
    }
}

#[test]
fn seal_open_wrong_key() {
    for alg in ALL_ALGORITHMS {
        let lib = FakeAead;
        let aead = Aead::new(&lib, alg, &fixed_key(alg, 0));
        let aead_wrong_key = Aead::new(&lib, alg, &fixed_key(alg, 1));

        let nonce = fixed_nonce(alg, 0);
        let plaintext = [0x01, 0x23, 0x45, 0x67];
        let ad = [0x89, 0xab, 0xcd, 0xef];
        let ciphertext = aead.seal(&plaintext, &nonce, &ad);
        assert!(ciphertext.len() > plaintext.len());

        assert_eq!(aead_wrong_key.open(&ciphertext, &nonce, &ad), None);
    }
}

#[test]
fn wrong_key_size_dies() {
    let lib = FakeAead;
    for alg in ALL_ALGORITHMS {
        let key_size = fake_key_length(alg);
        let short_key = vec![0u8; key_size - 1];
        let long_key = vec![0u8; key_size + 1];
        let nonce = fixed_nonce(alg, 0);

        assert!(catch_unwind(|| Aead::new(&lib, alg, &[])).is_err());
        assert!(catch_unwind(|| Aead::new(&lib, alg, &short_key)).is_err());
        assert!(catch_unwind(|| Aead::new(&lib, alg, &long_key)).is_err());
        assert!(catch_unwind(|| seal(&lib, alg, &[], &[], &nonce, &[])).is_err());
        assert!(catch_unwind(|| seal(&lib, alg, &short_key, &[], &nonce, &[])).is_err());
        assert!(catch_unwind(|| seal(&lib, alg, &long_key, &[], &nonce, &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &[], &[], &nonce, &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &short_key, &[], &nonce, &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &long_key, &[], &nonce, &[])).is_err());
    }
}

#[test]
fn wrong_nonce_size_dies() {
    let lib = FakeAead;
    for alg in ALL_ALGORITHMS {
        let key = fixed_key(alg, 0);
        let aead = Aead::new(&lib, alg, &key);
        let nonce_size = fake_nonce_length(alg);
        let short_nonce = vec![0u8; nonce_size - 1];
        let long_nonce = vec![0u8; nonce_size + 1];

        assert!(catch_unwind(|| aead.seal(&[], &[], &[])).is_err());
        assert!(catch_unwind(|| aead.seal(&[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.seal(&[], &long_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.seal_legacy(&[], &[], &[])).is_err());
        assert!(catch_unwind(|| aead.seal_legacy(&[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.seal_legacy(&[], &long_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.open(&[], &[], &[])).is_err());
        assert!(catch_unwind(|| aead.open(&[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.open(&[], &long_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.open_legacy(&[], &[], &[])).is_err());
        assert!(catch_unwind(|| aead.open_legacy(&[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| aead.open_legacy(&[], &long_nonce, &[])).is_err());

        assert!(catch_unwind(|| seal(&lib, alg, &key, &[], &[], &[])).is_err());
        assert!(catch_unwind(|| seal(&lib, alg, &key, &[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| seal(&lib, alg, &key, &[], &long_nonce, &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &key, &[], &[], &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &key, &[], &short_nonce, &[])).is_err());
        assert!(catch_unwind(|| open(&lib, alg, &key, &[], &long_nonce, &[])).is_err());
    }
}

#[test]
fn one_shot_round_trips() {
    let lib = FakeAead;
    for alg in ALL_ALGORITHMS {
        let plaintext = [0x01, 0x23, 0x45, 0x67];
        let ad = [0x89, 0xab, 0xcd, 0xef];
        let key = vec![0u8; fake_key_length(alg)];
        let nonce = vec![0u8; fake_nonce_length(alg)];

        let ciphertext = seal(&lib, alg, &key, &plaintext, &nonce, &ad);
        let recovered = open(&lib, alg, &key, &ciphertext, &nonce, &ad);

        assert_eq!(recovered.as_deref(), Some(&plaintext[..]));
    }
}
