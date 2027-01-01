// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`KeyLibrary`] and [`SignLibrary`] for the tests of `jwt_signer`.
//!
//! It is not BoringSSL, and it is not a signature scheme. A key has a public
//! part of the size of its real public key, and a private flag. A signature is
//! SHA-256 over the kind of the signature, the public part and the data, spread
//! to the length of the signature. So a signature is accepted for one key and
//! one message, and for no other. ECDSA signatures are DER-encoded `r` and `s`
//! with minimal integers, as the library writes them.
//!
//! RSA keys use the exponent 65537 only. The raw accessors and the operations
//! that the tests of this module never call return the failure value of their
//! C++ function (`None`, `false` or an empty result).

use crate::jwt_signer::SignLibrary;
use crypto_obsolete_s1::sign::SignatureKind;
use crypto_s1::reference::{digest, Alg};
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use std::sync::atomic::{AtomicU64, Ordering};

/// The public exponent 65537 in big-endian bytes.
const RSA_EXPONENT: [u8; 3] = [0x01, 0x00, 0x01];
/// The prefix of the fake SubjectPublicKeyInfo, before the algorithm tag.
const SPKI_PREFIX: &[u8] = b"FAKE-SPKI";
/// The length of the fake signatures that are not ECDSA or RSA.
const SIGNATURE_LEN: usize = 64;
/// The length of the fake RSA-2048 signature.
const RSA_SIGNATURE_LEN: usize = 256;

/// Counts the generated keys, so that each one has its own public part.
static KEY_COUNT: AtomicU64 = AtomicU64::new(1);

/// The key handle of [`FakeLibrary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeKey {
    algorithm: Algorithm,
    bits: usize,
    private: bool,
    public: Vec<u8>,
}

/// The key library of the tests.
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

/// The public part of a new key: the key of the algorithm, from a seed.
fn new_public_part(algorithm: Algorithm, seed: &[u8]) -> Option<(usize, Vec<u8>)> {
    let point = |curve_len: usize, bits: usize| {
        let mut point = vec![0x04];
        point.extend(expand(seed, "ec", 2 * curve_len));
        Some((bits, point))
    };
    match algorithm {
        Algorithm::EcP256 => point(32, 256),
        Algorithm::EcP384 => point(48, 384),
        Algorithm::EcP521 => point(66, 521),
        Algorithm::Ed25519 => Some((256, expand(seed, "ed25519", 32))),
        Algorithm::MlDsa44 => Some((0, expand(seed, "mldsa44", 1312))),
        Algorithm::MlDsa65 => Some((0, expand(seed, "mldsa65", 1952))),
        Algorithm::MlDsa87 => Some((0, expand(seed, "mldsa87", 2592))),
        Algorithm::Rsa | Algorithm::X25519 | Algorithm::MlKem768 => None,
    }
}

/// A key of `algorithm` from its public part, if the part has the size and form
/// of that algorithm.
fn key_from_public(algorithm: Algorithm, public: &[u8]) -> Option<FakeKey> {
    let (bits, valid) = match algorithm {
        Algorithm::EcP256 => (256, public.len() == 65 && public.first() == Some(&0x04)),
        Algorithm::EcP384 => (384, public.len() == 97 && public.first() == Some(&0x04)),
        Algorithm::EcP521 => (521, public.len() == 133 && public.first() == Some(&0x04)),
        Algorithm::Ed25519 => (256, public.len() == 32),
        Algorithm::MlDsa44 => (0, public.len() == 1312),
        Algorithm::MlDsa65 => (0, public.len() == 1952),
        Algorithm::MlDsa87 => (0, public.len() == 2592),
        Algorithm::Rsa => (
            public.len() * 8,
            !public.is_empty() && public.first() != Some(&0),
        ),
        Algorithm::X25519 | Algorithm::MlKem768 => return None,
    };
    valid.then(|| FakeKey {
        algorithm,
        bits,
        private: false,
        public: public.to_vec(),
    })
}

/// The tag of `algorithm` in the fake SubjectPublicKeyInfo.
fn tag_of(algorithm: Algorithm) -> u8 {
    match algorithm {
        Algorithm::Rsa => 1,
        Algorithm::EcP256 => 2,
        Algorithm::EcP384 => 3,
        Algorithm::EcP521 => 4,
        Algorithm::Ed25519 => 5,
        Algorithm::MlDsa44 => 6,
        Algorithm::MlDsa65 => 7,
        Algorithm::MlDsa87 => 8,
        Algorithm::X25519 => 9,
        Algorithm::MlKem768 => 10,
    }
}

/// The algorithm with the tag `tag`.
fn algorithm_of_tag(tag: u8) -> Option<Algorithm> {
    [
        Algorithm::Rsa,
        Algorithm::EcP256,
        Algorithm::EcP384,
        Algorithm::EcP521,
        Algorithm::Ed25519,
        Algorithm::MlDsa44,
        Algorithm::MlDsa65,
        Algorithm::MlDsa87,
    ]
    .into_iter()
    .find(|&algorithm| tag_of(algorithm) == tag)
}

/// Whether a key of `algorithm` may make a signature of `kind`.
fn kind_matches(kind: SignatureKind, algorithm: Algorithm) -> bool {
    match kind {
        SignatureKind::RsaPkcs1Sha256 => algorithm == Algorithm::Rsa,
        SignatureKind::EcdsaSha256 => matches!(
            algorithm,
            Algorithm::EcP256 | Algorithm::EcP384 | Algorithm::EcP521
        ),
        SignatureKind::Ed25519 => algorithm == Algorithm::Ed25519,
        SignatureKind::MlDsa44 => algorithm == Algorithm::MlDsa44,
        SignatureKind::MlDsa65 => algorithm == Algorithm::MlDsa65,
        SignatureKind::MlDsa87 => algorithm == Algorithm::MlDsa87,
        _ => false,
    }
}

/// The length of the signature of `kind`.
fn signature_len(kind: SignatureKind) -> usize {
    match kind {
        SignatureKind::RsaPkcs1Sha256 => RSA_SIGNATURE_LEN,
        _ => SIGNATURE_LEN,
    }
}

/// The bytes that a signature of `kind` by a key with `public` is made of,
/// before the ECDSA encoding. They depend on the kind, the key and the data.
fn signature_body(kind: SignatureKind, public: &[u8], data: &[u8]) -> Vec<u8> {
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
    expand(&sha256(&input), "signature", signature_len(kind))
}

/// A DER INTEGER with the minimal encoding of the unsigned `value`.
fn der_integer(value: &[u8]) -> Vec<u8> {
    let start = value
        .iter()
        .position(|&byte| byte != 0)
        .unwrap_or(value.len());
    let trimmed = value.get(start..).unwrap_or(&[]);
    let mut content = Vec::new();
    match trimmed.first() {
        None => content.push(0),
        Some(first) => {
            if first & 0x80 != 0 {
                content.push(0);
            }
            content.extend_from_slice(trimmed);
        }
    }
    let mut out = vec![0x02, u8::try_from(content.len()).unwrap_or(u8::MAX)];
    out.extend(content);
    out
}

/// The DER ECDSA-Sig-Value of `r` and `s`.
fn der_signature(r: &[u8], s: &[u8]) -> Vec<u8> {
    let mut body = der_integer(r);
    body.extend(der_integer(s));
    let mut out = vec![0x30, u8::try_from(body.len()).unwrap_or(u8::MAX)];
    out.extend(body);
    out
}

/// One positive DER INTEGER at the start of `input`, and the rest of `input`.
fn parse_integer(input: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let [0x02, len, rest @ ..] = input else {
        return None;
    };
    let len = usize::from(*len);
    if len == 0 {
        return None;
    }
    let (value, tail) = rest.split_at_checked(len)?;
    // A negative integer is not a valid ECDSA value.
    if value.first()? & 0x80 != 0 {
        return None;
    }
    let stripped: Vec<u8> = value
        .iter()
        .copied()
        .skip_while(|&byte| byte == 0)
        .collect();
    Some((stripped, tail))
}

/// The `r` and `s` of a DER ECDSA-Sig-Value, without leading zero bytes.
fn parse_der_signature(der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let [0x30, len, rest @ ..] = der else {
        return None;
    };
    if usize::from(*len) != rest.len() {
        return None;
    }
    let (r, rest) = parse_integer(rest)?;
    let (s, rest) = parse_integer(rest)?;
    rest.is_empty().then_some((r, s))
}

impl FakeLibrary {
    /// A new key of `algorithm`, with a fresh public part.
    fn new_key(&self, algorithm: Algorithm) -> Option<FakeKey> {
        let count = KEY_COUNT.fetch_add(1, Ordering::Relaxed);
        let seed = count.to_be_bytes();
        let (bits, public) = new_public_part(algorithm, &seed)?;
        Some(FakeKey {
            algorithm,
            bits,
            private: true,
            public,
        })
    }
}

impl KeyLibrary for FakeLibrary {
    type Key = FakeKey;

    fn key_id(&self, key: &FakeKey) -> KeyId {
        match key.algorithm {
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

    fn ec_curve(&self, key: &FakeKey) -> Option<Curve> {
        match key.algorithm {
            Algorithm::EcP256 => Some(Curve::P256),
            Algorithm::EcP384 => Some(Curve::P384),
            Algorithm::EcP521 => Some(Curve::P521),
            _ => None,
        }
    }

    fn key_bits(&self, key: &FakeKey) -> usize {
        key.bits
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

    fn generate_rsa(&self, bits: usize) -> Option<FakeKey> {
        let count = KEY_COUNT.fetch_add(1, Ordering::Relaxed);
        let mut public = expand(&count.to_be_bytes(), "rsa", bits / 8);
        // The top bit is set, so the modulus has the full size.
        let first = public.first_mut()?;
        *first |= 0x80;
        Some(FakeKey {
            algorithm: Algorithm::Rsa,
            bits,
            private: true,
            public,
        })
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
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<FakeKey> {
        let rest = input.strip_prefix(SPKI_PREFIX)?;
        let (tag, public) = rest.split_first()?;
        let algorithm = algorithm_of_tag(*tag)?;
        if !algorithms.contains(&algorithm) {
            return None;
        }
        key_from_public(algorithm, public)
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
        match algorithm {
            Algorithm::Ed25519 | Algorithm::MlDsa44 | Algorithm::MlDsa65 | Algorithm::MlDsa87 => {
                key_from_public(algorithm, raw)
            }
            _ => None,
        }
    }

    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<FakeKey> {
        let algorithm = match curve {
            Curve::P256 => Algorithm::EcP256,
            Curve::P384 => Algorithm::EcP384,
            Curve::P521 => Algorithm::EcP521,
        };
        key_from_public(algorithm, point)
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
        None
    }

    fn rsa_public_key_from_components(&self, n: &[u8], e: &[u8]) -> Option<FakeKey> {
        if e != RSA_EXPONENT {
            return None;
        }
        key_from_public(Algorithm::Rsa, n)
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

    fn marshal_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        let mut out = SPKI_PREFIX.to_vec();
        out.push(tag_of(key.algorithm));
        out.extend_from_slice(&key.public);
        Some(out)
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

    fn marshal_ec_uncompressed_point(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.algorithm {
            Algorithm::EcP256 | Algorithm::EcP384 | Algorithm::EcP521 => Some(key.public.clone()),
            _ => None,
        }
    }

    fn raw_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.algorithm {
            Algorithm::Ed25519 | Algorithm::MlDsa44 | Algorithm::MlDsa65 | Algorithm::MlDsa87 => {
                Some(key.public.clone())
            }
            _ => None,
        }
    }

    fn private_seed(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &FakeKey) -> Vec<u8> {
        RSA_EXPONENT.to_vec()
    }

    fn rsa_modulus(&self, key: &FakeKey) -> Vec<u8> {
        if key.algorithm == Algorithm::Rsa {
            key.public.clone()
        } else {
            Vec::new()
        }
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

    fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        parse_der_signature(der)
    }

    fn ecdsa_sig_to_der(&self, r: &[u8], s: &[u8]) -> Option<Vec<u8>> {
        Some(der_signature(r, s))
    }
}

impl SignLibrary for FakeLibrary {
    /// A DER ECDSA signature for an ECDSA kind, and the body otherwise.
    ///
    /// # Panics
    ///
    /// Panics if `key` is not a private key of a type that `kind` takes (a
    /// `CHECK` in C++).
    fn sign(&self, kind: SignatureKind, key: &FakeKey, data: &[u8]) -> Vec<u8> {
        assert!(key.private, "crypto::sign::Sign takes a private key");
        assert!(
            kind_matches(kind, key.algorithm),
            "kind does not match the key"
        );
        let body = signature_body(kind, &key.public, data);
        if kind == SignatureKind::EcdsaSha256 {
            let half = body.len() / 2;
            let (r, s) = body.split_at(half);
            return der_signature(r, s);
        }
        body
    }

    /// True for exactly the signature that [`SignLibrary::sign`] makes for the
    /// public part of `key` and `data`.
    ///
    /// # Panics
    ///
    /// Panics if `kind` does not match the key type (a `CHECK` in C++).
    fn verify(&self, kind: SignatureKind, key: &FakeKey, data: &[u8], signature: &[u8]) -> bool {
        assert!(
            kind_matches(kind, key.algorithm),
            "kind does not match the key"
        );
        let expected = self.sign(
            kind,
            &FakeKey {
                private: true,
                ..key.clone()
            },
            data,
        );
        expected == signature
    }
}
