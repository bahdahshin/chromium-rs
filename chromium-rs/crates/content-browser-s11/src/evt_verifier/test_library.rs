// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`KeyLibrary`], [`SignLibrary`] and [`EvtLibrary`] for the tests of
//! `evt_verifier`.
//!
//! It is not BoringSSL, and it is not a signature scheme. A key has a public
//! part of the size of its real public key. A signature is SHA-256 over the
//! kind of the signature, the public part and the data, spread to a fixed
//! length. So a signature is accepted for one key and one message, for the
//! kind that the key supports, and for no other. The hash is SHA-256 from
//! `crypto_s1::reference`.
//!
//! The methods that the tests never call return the failure value of their
//! C++ function (`None`, `false` or an empty result).

use crate::evt_verifier::EvtLibrary;
use content_browser_s8::jwt_signer::SignLibrary;
use crypto_obsolete_s1::sign::SignatureKind;
use crypto_s1::reference::{digest, Alg};
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use std::sync::atomic::{AtomicU64, Ordering};

/// The length of every fake signature.
const SIGNATURE_LEN: usize = 64;

/// Counts the generated keys, so that each one has its own public part.
static KEY_COUNT: AtomicU64 = AtomicU64::new(1);

/// The key handle of [`FakeLibrary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeKey {
    algorithm: Algorithm,
    private: bool,
    public: Vec<u8>,
}

/// The key and signature library of the tests.
#[derive(Debug, Default)]
pub(crate) struct FakeLibrary;

/// SHA-256 of `input`.
fn sha256(input: &[u8]) -> Vec<u8> {
    digest(Alg::Sha256, input)
}

/// `len` bytes derived from `seed` and `label`, by hashing a counter.
fn expand(seed: &[u8], label: &str, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut counter: u32 = 0;
    while out.len() < len {
        let mut input = seed.to_vec();
        input.extend_from_slice(label.as_bytes());
        input.extend_from_slice(&counter.to_be_bytes());
        out.extend(sha256(&input));
        counter += 1;
    }
    out.truncate(len);
    out
}

/// The size of the public part of a key of `algorithm`, or `None` for an
/// algorithm that the tests do not use.
fn public_len(algorithm: Algorithm) -> Option<usize> {
    match algorithm {
        Algorithm::Ed25519 => Some(32),
        Algorithm::MlDsa44 => Some(1312),
        Algorithm::MlDsa65 => Some(1952),
        Algorithm::MlDsa87 => Some(2592),
        Algorithm::EcP256
        | Algorithm::EcP384
        | Algorithm::EcP521
        | Algorithm::Rsa
        | Algorithm::X25519
        | Algorithm::MlKem768 => None,
    }
}

/// The key id of `algorithm`.
fn key_id_of(algorithm: Algorithm) -> KeyId {
    match algorithm {
        Algorithm::Rsa => KeyId::Rsa,
        Algorithm::EcP256 | Algorithm::EcP384 | Algorithm::EcP521 => KeyId::Ec,
        Algorithm::Ed25519 => KeyId::Ed25519,
        Algorithm::X25519 => KeyId::X25519,
        Algorithm::MlDsa44 => KeyId::MlDsa44,
        Algorithm::MlDsa65 => KeyId::MlDsa65,
        Algorithm::MlDsa87 => KeyId::MlDsa87,
        Algorithm::MlKem768 => KeyId::MlKem768,
    }
}

/// Whether a key of `algorithm` may make a signature of `kind`.
fn kind_matches(kind: SignatureKind, algorithm: Algorithm) -> bool {
    match kind {
        SignatureKind::Ed25519 => algorithm == Algorithm::Ed25519,
        SignatureKind::MlDsa44 => algorithm == Algorithm::MlDsa44,
        SignatureKind::MlDsa65 => algorithm == Algorithm::MlDsa65,
        SignatureKind::MlDsa87 => algorithm == Algorithm::MlDsa87,
        _ => false,
    }
}

/// The signature of `kind` by a key with `public` over `data`.
fn signature_of(kind: SignatureKind, public: &[u8], data: &[u8]) -> Vec<u8> {
    let mut input = format!("{kind:?}").into_bytes();
    input.push(0);
    input.extend_from_slice(
        &u64::try_from(public.len())
            .unwrap_or(u64::MAX)
            .to_be_bytes(),
    );
    input.extend_from_slice(public);
    input.extend_from_slice(&u64::try_from(data.len()).unwrap_or(u64::MAX).to_be_bytes());
    input.extend_from_slice(data);
    expand(&sha256(&input), "signature", SIGNATURE_LEN)
}

impl FakeLibrary {
    /// A new key of `algorithm` with a fresh public part.
    fn new_key(&self, algorithm: Algorithm) -> Option<FakeKey> {
        let len = public_len(algorithm)?;
        let count = KEY_COUNT.fetch_add(1, Ordering::Relaxed);
        let public = expand(&count.to_be_bytes(), &format!("{algorithm:?}"), len);
        Some(FakeKey {
            algorithm,
            private: true,
            public,
        })
    }

    /// A key of `algorithm` from its public part, if the part has its size.
    fn key_from_public(&self, algorithm: Algorithm, public: &[u8]) -> Option<FakeKey> {
        (public_len(algorithm)? == public.len()).then(|| FakeKey {
            algorithm,
            private: false,
            public: public.to_vec(),
        })
    }
}

impl KeyLibrary for FakeLibrary {
    type Key = FakeKey;

    fn key_id(&self, key: &FakeKey) -> KeyId {
        key_id_of(key.algorithm)
    }

    fn ec_curve(&self, key: &FakeKey) -> Option<Curve> {
        match key.algorithm {
            Algorithm::EcP256 => Some(Curve::P256),
            Algorithm::EcP384 => Some(Curve::P384),
            Algorithm::EcP521 => Some(Curve::P521),
            _ => None,
        }
    }

    fn key_bits(&self, key: &FakeKey) -> usize {
        match key.algorithm {
            Algorithm::Ed25519 => 256,
            _ => 0,
        }
    }

    fn key_size(&self, _key: &FakeKey) -> usize {
        0
    }

    fn ec_order_bits(&self, curve: Curve) -> usize {
        match curve {
            Curve::P256 => 256,
            Curve::P384 => 384,
            Curve::P521 => 521,
        }
    }

    fn generate_rsa(&self, _bits: usize) -> Option<FakeKey> {
        None
    }

    fn generate(&self, algorithm: Algorithm) -> Option<FakeKey> {
        self.new_key(algorithm)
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

    fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<FakeKey> {
        None
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
        self.key_from_public(algorithm, raw)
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

    fn copy_public_key(&self, key: &FakeKey) -> Option<FakeKey> {
        Some(FakeKey {
            private: false,
            ..key.clone()
        })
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

    fn raw_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        public_len(key.algorithm).map(|_| key.public.clone())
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

impl SignLibrary for FakeLibrary {
    /// A signature that is empty if the key cannot make one of `kind`, so
    /// that it never verifies.
    fn sign(&self, kind: SignatureKind, key: &FakeKey, data: &[u8]) -> Vec<u8> {
        if !key.private || !kind_matches(kind, key.algorithm) {
            return Vec::new();
        }
        signature_of(kind, &key.public, data)
    }

    fn verify(&self, kind: SignatureKind, key: &FakeKey, data: &[u8], signature: &[u8]) -> bool {
        kind_matches(kind, key.algorithm)
            && signature == signature_of(kind, &key.public, data).as_slice()
    }
}

impl EvtLibrary for FakeLibrary {
    fn sha256(&self, data: &[u8]) -> [u8; 32] {
        sha256(data).try_into().expect("SHA-256 has 32 bytes")
    }
}
