// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `crypto/cose_unittest.cc`.
//!
//! The keys are the ones of `crypto/test_support.cc`. There is no BoringSSL
//! in this crate, so [`FakeLib`] reads the public keys from their DER
//! encoding, which is parsing and not cryptography. The COSE encodings that
//! the tests compare against are the C++ expected values.

use super::public_key_to_cose_key;
use crate::cose_test_data::{
    EC_P256_PUBLIC, EC_P256_PUBLIC_COSE, EC_P384_PUBLIC, EC_P384_PUBLIC_COSE, ED25519_PUBLIC,
    ED25519_PUBLIC_COSE, MLDSA44_PUBLIC, MLDSA44_PUBLIC_COSE, MLDSA65_PUBLIC, MLDSA65_PUBLIC_COSE,
    MLDSA87_PUBLIC, MLDSA87_PUBLIC_COSE, RSA2048_PUBLIC, RSA2048_PUBLIC_COSE,
};
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary, PrivateKey, PublicKey};

/// A key of the fake library: the fields that the public key functions read.
#[derive(Clone, Debug)]
struct FakeKey {
    id: KeyId,
    curve: Option<Curve>,
    bits: usize,
    /// RSA modulus without leading zeros.
    n: Vec<u8>,
    /// RSA public exponent without leading zeros.
    e: Vec<u8>,
    /// The uncompressed EC point, or the raw public key of the other types.
    point: Vec<u8>,
}

/// The fake library. It parses SubjectPublicKeyInfo; every other call that
/// the COSE code does not need returns nothing.
struct FakeLib;

/// `rsaEncryption`.
const RSA_OID: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
/// `id-ecPublicKey`.
const EC_OID: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
/// `prime256v1`.
const P256_OID: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
/// `secp384r1`.
const P384_OID: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
/// `id-Ed25519`.
const ED25519_OID: &[u8] = &[0x2b, 0x65, 0x70];
/// `id-ml-dsa-44`, `id-ml-dsa-65` and `id-ml-dsa-87`.
const MLDSA44_OID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x11];
const MLDSA65_OID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12];
const MLDSA87_OID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x13];

/// Reads one DER element. Returns its tag, its contents and the rest.
fn der_tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let len = rest[..count]
            .iter()
            .fold(0usize, |acc, &b| (acc << 8) | usize::from(b));
        (len, &rest[count..])
    };
    if rest.len() < len {
        return None;
    }
    Some((tag, &rest[..len], &rest[len..]))
}

/// The bits of a big-endian integer without leading zeros.
fn bit_length(stripped: &[u8]) -> usize {
    match stripped.split_first() {
        None => 0,
        Some((&first, _)) => (stripped.len() - 1) * 8 + (8 - first.leading_zeros() as usize),
    }
}

/// Removes the leading zeros of a DER INTEGER.
fn strip_zeros(integer: &[u8]) -> Vec<u8> {
    let start = integer
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(integer.len());
    integer[start..].to_vec()
}

/// Parses a SubjectPublicKeyInfo of one of the test keys.
fn parse_spki(input: &[u8]) -> Option<FakeKey> {
    let (tag, body, rest) = der_tlv(input)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (alg_tag, alg, rest) = der_tlv(body)?;
    if alg_tag != 0x30 {
        return None;
    }
    let (bits_tag, bits, rest) = der_tlv(rest)?;
    if bits_tag != 0x03 || !rest.is_empty() {
        return None;
    }
    // The first byte of a BIT STRING is the number of unused bits.
    let key = bits.get(1..)?;

    let (oid_tag, oid, params) = der_tlv(alg)?;
    if oid_tag != 0x06 {
        return None;
    }
    if oid == RSA_OID {
        let (seq_tag, seq, _) = der_tlv(key)?;
        if seq_tag != 0x30 {
            return None;
        }
        let (n_tag, n, rest) = der_tlv(seq)?;
        let (e_tag, e, _) = der_tlv(rest)?;
        if n_tag != 0x02 || e_tag != 0x02 {
            return None;
        }
        let n = strip_zeros(n);
        return Some(FakeKey {
            id: KeyId::Rsa,
            curve: None,
            bits: bit_length(&n),
            n,
            e: strip_zeros(e),
            point: Vec::new(),
        });
    }
    if oid == EC_OID {
        let (curve_tag, curve_oid, _) = der_tlv(params)?;
        if curve_tag != 0x06 {
            return None;
        }
        let curve = if curve_oid == P256_OID {
            Curve::P256
        } else if curve_oid == P384_OID {
            Curve::P384
        } else {
            return None;
        };
        return Some(FakeKey {
            id: KeyId::Ec,
            curve: Some(curve),
            bits: 0,
            n: Vec::new(),
            e: Vec::new(),
            point: key.to_vec(),
        });
    }
    let id = if oid == ED25519_OID {
        KeyId::Ed25519
    } else if oid == MLDSA44_OID {
        KeyId::MlDsa44
    } else if oid == MLDSA65_OID {
        KeyId::MlDsa65
    } else if oid == MLDSA87_OID {
        KeyId::MlDsa87
    } else {
        return None;
    };
    Some(FakeKey {
        id,
        curve: None,
        bits: 0,
        n: Vec::new(),
        e: Vec::new(),
        point: key.to_vec(),
    })
}

impl KeyLibrary for FakeLib {
    type Key = FakeKey;

    fn key_id(&self, key: &FakeKey) -> KeyId {
        key.id
    }

    fn ec_curve(&self, key: &FakeKey) -> Option<Curve> {
        key.curve
    }

    fn key_bits(&self, key: &FakeKey) -> usize {
        key.bits
    }

    fn key_size(&self, key: &FakeKey) -> usize {
        key.point.len()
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
        match algorithm {
            Algorithm::X25519 => Some(FakeKey {
                id: KeyId::X25519,
                curve: None,
                bits: 0,
                n: Vec::new(),
                e: Vec::new(),
                point: vec![0; 32],
            }),
            _ => None,
        }
    }

    fn private_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
        None
    }

    fn subject_public_key_info_from_bytes(&self, input: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
        parse_spki(input)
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

    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
        let id = match algorithm {
            Algorithm::X25519 => KeyId::X25519,
            Algorithm::Ed25519 => KeyId::Ed25519,
            _ => return None,
        };
        Some(FakeKey {
            id,
            curve: None,
            bits: 0,
            n: Vec::new(),
            e: Vec::new(),
            point: raw.to_vec(),
        })
    }

    fn ec_uncompressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn rsa_public_key_from_components(&self, _: &[u8], _: &[u8]) -> Option<FakeKey> {
        None
    }

    fn copy_public_key(&self, key: &FakeKey) -> Option<FakeKey> {
        Some(key.clone())
    }

    fn marshal_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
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
            KeyId::Ec => Some(key.point.clone()),
            _ => None,
        }
    }

    fn raw_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        match key.id {
            KeyId::Ec | KeyId::Rsa => None,
            _ => Some(key.point.clone()),
        }
    }

    fn private_seed(&self, _: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, key: &FakeKey) -> Vec<u8> {
        key.e.clone()
    }

    fn rsa_modulus(&self, key: &FakeKey) -> Vec<u8> {
        key.n.clone()
    }

    fn ecdh(&self, _: &FakeKey, _: &FakeKey, _: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _: Kem) -> usize {
        0
    }

    fn kem_decapsulate(&self, _: Kem, _: &FakeKey, _: &[u8], _: &mut [u8]) -> bool {
        false
    }

    fn kem_encapsulate(&self, _: Kem, _: &FakeKey, _: &mut [u8], _: &mut [u8]) -> bool {
        false
    }

    fn ecdsa_sig_from_der(&self, _: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }

    fn ecdsa_sig_to_der(&self, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// `FromSubjectPublicKeyInfo` of a test key, then `PublicKeyToCoseKey`.
fn cose_of(spki: &[u8]) -> Vec<u8> {
    let lib = FakeLib;
    let key = match PublicKey::from_subject_public_key_info(&lib, spki) {
        Some(key) => key,
        None => panic!("the test key does not parse"),
    };
    public_key_to_cose_key(&lib, &key)
}

#[test]
fn rsa() {
    assert_eq!(cose_of(RSA2048_PUBLIC), RSA2048_PUBLIC_COSE);
}

#[test]
fn ec_p256() {
    assert_eq!(cose_of(EC_P256_PUBLIC), EC_P256_PUBLIC_COSE);
}

#[test]
fn ed25519() {
    assert_eq!(cose_of(ED25519_PUBLIC), ED25519_PUBLIC_COSE);
}

#[test]
fn mldsa44() {
    assert_eq!(cose_of(MLDSA44_PUBLIC), MLDSA44_PUBLIC_COSE);
}

#[test]
fn mldsa65() {
    assert_eq!(cose_of(MLDSA65_PUBLIC), MLDSA65_PUBLIC_COSE);
}

#[test]
fn mldsa87() {
    assert_eq!(cose_of(MLDSA87_PUBLIC), MLDSA87_PUBLIC_COSE);
}

#[test]
fn ec_p384() {
    assert_eq!(cose_of(EC_P384_PUBLIC), EC_P384_PUBLIC_COSE);
}

#[test]
#[should_panic(expected = "NOTREACHED")]
fn x25519() {
    let lib = FakeLib;
    let private_key = PrivateKey::generate_x25519(&lib);
    let key = PublicKey::from_private_key(&lib, &private_key);
    public_key_to_cose_key(&lib, &key);
}
