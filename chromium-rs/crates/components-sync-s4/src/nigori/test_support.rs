// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`KeyLibrary`] for the tests of this crate.
//!
//! It is not BoringSSL. An X25519 key is made from a counter, so two generated
//! keys differ, and its public part is a fixed transform of the private part.
//! Those values are not X25519 keys, so the tests here never check them against
//! X25519 results. Every other operation fails, as a library call that the tests
//! do not need would. The tests that need real X25519 or HPKE are not ported.

use std::sync::atomic::{AtomicU64, Ordering};

use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};

/// The counter that makes the private keys of [`FakeKeyLibrary`] differ.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// The key handle of [`FakeKeyLibrary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeKey {
    pub(crate) private: [u8; 32],
    pub(crate) public: [u8; 32],
}

/// The public part of a fake key: the private part with every bit inverted.
fn fake_public(private: &[u8; 32]) -> [u8; 32] {
    let mut public = *private;
    for byte in &mut public {
        *byte ^= 0xFF;
    }
    public
}

/// The library of the tests. See the module documentation.
#[derive(Debug, Default)]
pub(crate) struct FakeKeyLibrary;

impl KeyLibrary for FakeKeyLibrary {
    type Key = FakeKey;

    fn key_id(&self, _key: &FakeKey) -> KeyId {
        KeyId::X25519
    }

    fn ec_curve(&self, _key: &FakeKey) -> Option<Curve> {
        None
    }

    fn key_bits(&self, _key: &FakeKey) -> usize {
        256
    }

    fn key_size(&self, _key: &FakeKey) -> usize {
        32
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }

    fn generate_rsa(&self, _bits: usize) -> Option<FakeKey> {
        None
    }

    fn generate(&self, algorithm: Algorithm) -> Option<FakeKey> {
        if !matches!(algorithm, Algorithm::X25519) {
            return None;
        }
        let counter = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let mut private = [0u8; 32];
        private[..8].copy_from_slice(&counter.to_le_bytes());
        Some(FakeKey {
            private,
            public: fake_public(&private),
        })
    }

    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<FakeKey> {
        None
    }

    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<FakeKey> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<FakeKey> {
        None
    }

    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_private_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
        if !matches!(algorithm, Algorithm::X25519) {
            return None;
        }
        let private = <[u8; 32]>::try_from(raw).ok()?;
        Some(FakeKey {
            private,
            public: fake_public(&private),
        })
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_public_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
        None
    }

    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<FakeKey> {
        None
    }

    fn copy_public_key(&self, _key: &FakeKey) -> Option<FakeKey> {
        None
    }

    fn marshal_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_rsa_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_private_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        Some(key.private.to_vec())
    }

    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        Some(key.public.to_vec())
    }

    fn private_seed(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _key: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &FakeKey, _theirs: &FakeKey, _out: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &FakeKey, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _key: &FakeKey, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &FakeKey,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &FakeKey,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn ecdsa_sig_from_der(&self, _der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }

    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }
}
