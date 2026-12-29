// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`KeyLibrary`] for the unit tests of this crate.
//!
//! It is not BoringSSL. A key is a key type, a size in bits and a flag for the
//! private part, so the tests can check what this crate asks of the library: the
//! key type, the size checks and the order of the calls. RSA-OAEP here is a
//! stand-in that is not a cipher. It has the size of real RSA-OAEP: the
//! ciphertext is the modulus size, and the plaintext limit is the modulus size
//! minus 2 + 2 * SHA-1 digest size.
//!
//! The raw key accessors return constant bytes of the real sizes, which only let
//! the export code of this crate run. They are not keys. The methods that the
//! tests of this crate never call return the failure value of their C++ function
//! (`None`, `false`, or an empty result). They do not stand in for real behaviour.

use crate::kem::Kem;
use crate::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use std::sync::atomic::{AtomicU64, Ordering};

/// The key handle of [`FakeKeyLibrary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeKey {
    pub(crate) id: KeyId,
    pub(crate) bits: usize,
    pub(crate) private: bool,
}

/// A key library that makes keys of any RSA size and P-256 EC keys.
#[derive(Debug, Default)]
pub(crate) struct FakeKeyLibrary;

/// The SHA-1 digest size, which OAEP uses twice.
const SHA1_LEN: usize = 20;
/// The mask that the stand-in OAEP and KEM apply to every byte.
const MASK: u8 = 0xa5;
/// The ML-KEM-768 secret size.
const KEM_SECRET_LEN: usize = 32;
/// The ML-KEM-768 ciphertext size.
const KEM_CIPHERTEXT_LEN: usize = 1088;
/// The ML-KEM-768 public key size.
const KEM_PUBLIC_LEN: usize = 1184;
/// The byte that fills every stand-in private key.
const FAKE_PRIVATE_BYTE: u8 = 0x11;
/// The byte that fills every stand-in public key.
const FAKE_PUBLIC_BYTE: u8 = 0x22;
/// Counts the encapsulations, so that each one gives a new secret.
static ENCAPSULATIONS: AtomicU64 = AtomicU64::new(0);

/// The stand-in uncompressed point of an EC key of `bits` bits: 0x04, then the
/// X and Y coordinates, each the field size of the curve. Every stand-in EC key
/// has this one point, so only this encoding is accepted on import.
fn fake_ec_point(bits: usize) -> Option<Vec<u8>> {
    let field = match bits {
        256 => 32,
        384 => 48,
        521 => 66,
        _ => return None,
    };
    let mut point = vec![0x04];
    point.extend(vec![FAKE_PUBLIC_BYTE; 2 * field]);
    Some(point)
}

/// The key size in bits of a curve, as [`fake_ec_point`] reads it.
fn curve_bits(curve: Curve) -> usize {
    match curve {
        Curve::P256 => 256,
        Curve::P384 => 384,
        Curve::P521 => 521,
    }
}

impl KeyLibrary for FakeKeyLibrary {
    type Key = FakeKey;

    fn key_id(&self, key: &FakeKey) -> KeyId {
        key.id
    }

    fn ec_curve(&self, key: &FakeKey) -> Option<Curve> {
        match key.id {
            KeyId::Ec => match key.bits {
                256 => Some(Curve::P256),
                384 => Some(Curve::P384),
                521 => Some(Curve::P521),
                _ => None,
            },
            _ => None,
        }
    }

    fn key_bits(&self, key: &FakeKey) -> usize {
        key.bits
    }

    fn key_size(&self, key: &FakeKey) -> usize {
        key.bits / 8
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        256
    }

    fn generate_rsa(&self, bits: usize) -> Option<FakeKey> {
        Some(FakeKey {
            id: KeyId::Rsa,
            bits,
            private: true,
        })
    }

    fn generate(&self, algorithm: Algorithm) -> Option<FakeKey> {
        let (id, bits) = match algorithm {
            Algorithm::Rsa => (KeyId::Rsa, 2048),
            Algorithm::EcP256 => (KeyId::Ec, 256),
            Algorithm::EcP384 => (KeyId::Ec, 384),
            Algorithm::EcP521 => (KeyId::Ec, 521),
            Algorithm::Ed25519 => (KeyId::Ed25519, 256),
            Algorithm::X25519 => (KeyId::X25519, 256),
            Algorithm::MlDsa44 => (KeyId::MlDsa44, 0),
            Algorithm::MlDsa65 => (KeyId::MlDsa65, 0),
            Algorithm::MlDsa87 => (KeyId::MlDsa87, 0),
            Algorithm::MlKem768 => (KeyId::MlKem768, 0),
        };
        Some(FakeKey {
            id,
            bits,
            private: true,
        })
    }

    fn private_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
        None
    }

    fn subject_public_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn parse_ec_p256_private_key(&self, _: &mut &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_private_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn private_seed_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_public_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
        None
    }

    /// The stand-in accepts only the one point that the stand-in keys of the
    /// curve have. Any other encoding, such as one of another length, is rejected.
    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<FakeKey> {
        let bits = curve_bits(curve);
        if fake_ec_point(bits)? != point {
            return None;
        }
        Some(FakeKey {
            id: KeyId::Ec,
            bits,
            private: false,
        })
    }

    fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
        None
    }

    /// The stand-in RSA public key. Its size is the bit length of the modulus
    /// without leading zero bytes, as in BoringSSL. A modulus of zero is rejected.
    /// The exponent is not checked.
    fn rsa_public_key_from_components(&self, n: &[u8], _e: &[u8]) -> Option<FakeKey> {
        let first = n.iter().position(|&byte| byte != 0)?;
        let top = *n.get(first)?;
        let bits = (n.len() - first - 1) * 8 + usize::try_from(8 - top.leading_zeros()).ok()?;
        Some(FakeKey {
            id: KeyId::Rsa,
            bits,
            private: false,
        })
    }

    fn copy_public_key(&self, key: &FakeKey) -> Option<FakeKey> {
        Some(FakeKey {
            private: false,
            ..key.clone()
        })
    }

    fn marshal_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    /// The stand-in SubjectPublicKeyInfo of an EC key. It depends only on the
    /// curve, so two keys of one curve have the same bytes.
    fn marshal_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.id {
            KeyId::Ec => Some(format!("EC{}", key.bits).into_bytes()),
            _ => None,
        }
    }

    fn marshal_rsa_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.id {
            KeyId::Ec => fake_ec_point(key.bits),
            _ => None,
        }
    }

    /// The stand-in raw X25519 private key: 32 constant bytes. Only the private
    /// key of an X25519 or ML-KEM key has one.
    fn raw_private_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match (key.id, key.private) {
            (KeyId::X25519, true) => Some(vec![FAKE_PRIVATE_BYTE; 32]),
            _ => None,
        }
    }

    /// The stand-in raw public key: constant bytes of the real size. Not a key.
    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.id {
            KeyId::X25519 => Some(vec![FAKE_PUBLIC_BYTE; 32]),
            KeyId::MlKem768 => Some(vec![FAKE_PUBLIC_BYTE; KEM_PUBLIC_LEN]),
            _ => None,
        }
    }

    /// The stand-in ML-KEM seed: 64 constant bytes.
    fn private_seed(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match (key.id, key.private) {
            (KeyId::MlKem768, true) => Some(vec![FAKE_PRIVATE_BYTE; 64]),
            _ => None,
        }
    }

    fn rsa_exponent(&self, _: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _: &FakeKey, _: &FakeKey, _: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
        false
    }

    /// The stand-in OAEP. The ciphertext is the modulus size. The plaintext is
    /// masked, followed by zeros, and a two-byte big-endian length at the end.
    fn rsa_oaep_sha1_encrypt(&self, key: &FakeKey, plaintext: &[u8]) -> Option<Vec<u8>> {
        if key.id != KeyId::Rsa {
            return None;
        }
        let size = self.key_size(key);
        if plaintext.len() > size.checked_sub(2 + 2 * SHA1_LEN)? {
            return None;
        }
        let mut out = vec![0u8; size];
        for (slot, &byte) in out.iter_mut().zip(plaintext) {
            *slot = byte ^ MASK;
        }
        let len = u16::try_from(plaintext.len()).ok()?.to_be_bytes();
        out[size - 2..].copy_from_slice(&len);
        Some(out)
    }

    fn rsa_oaep_sha1_decrypt(&self, key: &FakeKey, ciphertext: &[u8]) -> Option<Vec<u8>> {
        if key.id != KeyId::Rsa || !key.private {
            return None;
        }
        let size = self.key_size(key);
        if ciphertext.len() != size {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([
            ciphertext[size - 2],
            ciphertext[size - 1],
        ]));
        if len > size.checked_sub(2 + 2 * SHA1_LEN)? {
            return None;
        }
        Some(ciphertext[..len].iter().map(|byte| byte ^ MASK).collect())
    }

    fn kem_secret_len(&self, _: Kem) -> usize {
        KEM_SECRET_LEN
    }

    fn kem_ciphertext_len(&self, _: Kem) -> usize {
        KEM_CIPHERTEXT_LEN
    }

    /// The stand-in KEM. The first 32 ciphertext bytes are the secret, masked.
    /// The secret of each encapsulation is different, from a counter.
    fn kem_decapsulate(&self, _: Kem, key: &FakeKey, ciphertext: &[u8], secret: &mut [u8]) -> bool {
        if key.id != KeyId::MlKem768 || ciphertext.len() != KEM_CIPHERTEXT_LEN {
            return false;
        }
        if secret.len() != KEM_SECRET_LEN {
            return false;
        }
        for (slot, &byte) in secret.iter_mut().zip(ciphertext) {
            *slot = byte ^ MASK;
        }
        true
    }

    fn kem_encapsulate(
        &self,
        _: Kem,
        key: &FakeKey,
        ciphertext: &mut [u8],
        secret: &mut [u8],
    ) -> bool {
        if key.id != KeyId::MlKem768
            || ciphertext.len() != KEM_CIPHERTEXT_LEN
            || secret.len() != KEM_SECRET_LEN
        {
            return false;
        }
        let counter = ENCAPSULATIONS.fetch_add(1, Ordering::Relaxed).to_be_bytes();
        for (index, slot) in secret.iter_mut().enumerate() {
            *slot = counter[index % counter.len()];
        }
        for (slot, &byte) in ciphertext.iter_mut().zip(secret.iter()) {
            *slot = byte ^ MASK;
        }
        true
    }

    fn ecdsa_sig_from_der(&self, _: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }

    fn ecdsa_sig_to_der(&self, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}
