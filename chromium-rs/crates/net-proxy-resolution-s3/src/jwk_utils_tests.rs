// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `jwk_utils`, ported from
//! `net/device_bound_sessions/jwk_utils_unittest.cc`.
//!
//! The SubjectPublicKeyInfo values, the JSON and the thumbprints are the C++
//! values: the JSON and the P-256 key of the unit test, the RS256 key of
//! `net/device_bound_sessions/test_support.cc`, the P-384 key of
//! `crypto/test_support.cc`. [`TestKeyLibrary`] parses SubjectPublicKeyInfo and
//! does not check that an EC point is on its curve.

// The values of the C++ test files.
const ES256_SPKI: &[u8] = &[
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04, 0x85, 0xe5, 0x22, 0x74, 0x8c,
    0x74, 0x18, 0x2d, 0x65, 0x25, 0x6c, 0x44, 0x19, 0x29, 0x62, 0x03, 0x62, 0x7a, 0x35, 0x8e, 0x2e,
    0x52, 0xe6, 0x58, 0xe5, 0x06, 0x15, 0xbc, 0x1e, 0x41, 0x42, 0x15, 0x00, 0x77, 0x6d, 0x34, 0x5a,
    0x31, 0x7a, 0x6a, 0x14, 0x33, 0x6d, 0x25, 0x75, 0x31, 0x3b, 0xb9, 0xa4, 0x69, 0x82, 0xc8, 0x04,
    0x24, 0x32, 0xe3, 0x82, 0x46, 0x7f, 0x2f, 0xb4, 0x3b, 0x46, 0x7e,
];

const RFC7638_RSA_SPKI: &[u8] = &[
    0x30, 0x82, 0x01, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0f, 0x00, 0x30, 0x82, 0x01, 0x0a, 0x02, 0x82, 0x01, 0x01,
    0x00, 0xd2, 0xfc, 0x7b, 0x6a, 0x0a, 0x1e, 0x6c, 0x67, 0x10, 0x4a, 0xeb, 0x8f, 0x88, 0xb2, 0x57,
    0x66, 0x9b, 0x4d, 0xf6, 0x79, 0xdd, 0xad, 0x09, 0x9b, 0x5c, 0x4a, 0x6c, 0xd9, 0xa8, 0x80, 0x15,
    0xb5, 0xa1, 0x33, 0xbf, 0x0b, 0x85, 0x6c, 0x78, 0x71, 0xb6, 0xdf, 0x00, 0x0b, 0x55, 0x4f, 0xce,
    0xb3, 0xc2, 0xed, 0x51, 0x2b, 0xb6, 0x8f, 0x14, 0x5c, 0x6e, 0x84, 0x34, 0x75, 0x2f, 0xab, 0x52,
    0xa1, 0xcf, 0xc1, 0x24, 0x40, 0x8f, 0x79, 0xb5, 0x8a, 0x45, 0x78, 0xc1, 0x64, 0x28, 0x85, 0x57,
    0x89, 0xf7, 0xa2, 0x49, 0xe3, 0x84, 0xcb, 0x2d, 0x9f, 0xae, 0x2d, 0x67, 0xfd, 0x96, 0xfb, 0x92,
    0x6c, 0x19, 0x8e, 0x07, 0x73, 0x99, 0xfd, 0xc8, 0x15, 0xc0, 0xaf, 0x09, 0x7d, 0xde, 0x5a, 0xad,
    0xef, 0xf4, 0x4d, 0xe7, 0x0e, 0x82, 0x7f, 0x48, 0x78, 0x43, 0x24, 0x39, 0xbf, 0xee, 0xb9, 0x60,
    0x68, 0xd0, 0x47, 0x4f, 0xc5, 0x0d, 0x6d, 0x90, 0xbf, 0x3a, 0x98, 0xdf, 0xaf, 0x10, 0x40, 0xc8,
    0x9c, 0x02, 0xd6, 0x92, 0xab, 0x3b, 0x3c, 0x28, 0x96, 0x60, 0x9d, 0x86, 0xfd, 0x73, 0xb7, 0x74,
    0xce, 0x07, 0x40, 0x64, 0x7c, 0xee, 0xea, 0xa3, 0x10, 0xbd, 0x12, 0xf9, 0x85, 0xa8, 0xeb, 0x9f,
    0x59, 0xfd, 0xd4, 0x26, 0xce, 0xa5, 0xb2, 0x12, 0x0f, 0x4f, 0x2a, 0x34, 0xbc, 0xab, 0x76, 0x4b,
    0x7e, 0x6c, 0x54, 0xd6, 0x84, 0x02, 0x38, 0xbc, 0xc4, 0x05, 0x87, 0xa5, 0x9e, 0x66, 0xed, 0x1f,
    0x33, 0x89, 0x45, 0x77, 0x63, 0x5c, 0x47, 0x0a, 0xf7, 0x5c, 0xf9, 0x2c, 0x20, 0xd1, 0xda, 0x43,
    0xe1, 0xbf, 0xc4, 0x19, 0xe2, 0x22, 0xa6, 0xf0, 0xd0, 0xbb, 0x35, 0x8c, 0x5e, 0x38, 0xf9, 0xcb,
    0x05, 0x0a, 0xea, 0xfe, 0x90, 0x48, 0x14, 0xf1, 0xac, 0x1a, 0xa4, 0x9c, 0xca, 0x9e, 0xa0, 0xca,
    0x83, 0x02, 0x03, 0x01, 0x00, 0x01,
];

const RS256_SPKI: &[u8] = &[
    0x30, 0x82, 0x01, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0f, 0x00, 0x30, 0x82, 0x01, 0x0a, 0x02, 0x82, 0x01, 0x01,
    0x00, 0xb8, 0x72, 0x09, 0xea, 0xd7, 0x1d, 0x84, 0xd4, 0x9b, 0x22, 0xa1, 0xe8, 0x6a, 0x5f, 0xb1,
    0x6c, 0x03, 0x8b, 0x45, 0xda, 0xf7, 0xe5, 0xf9, 0x0e, 0x95, 0xf2, 0x43, 0xe6, 0x38, 0x19, 0x2b,
    0x23, 0x29, 0x22, 0xa7, 0xe6, 0xf6, 0xec, 0xb6, 0x43, 0x61, 0xfb, 0x5f, 0x4c, 0xea, 0xb8, 0x77,
    0x9e, 0x43, 0x18, 0x76, 0x2d, 0x16, 0x84, 0x44, 0xa1, 0x29, 0xa6, 0x93, 0xc3, 0x02, 0x1a, 0x11,
    0x1f, 0x2a, 0x3d, 0xdc, 0xe9, 0x44, 0xae, 0x61, 0x9f, 0xc1, 0xde, 0xdb, 0xea, 0x04, 0x01, 0xe5,
    0x2a, 0xab, 0x55, 0x67, 0xa6, 0x3d, 0xb3, 0x97, 0xa7, 0x15, 0x02, 0x7b, 0xca, 0x4c, 0x44, 0xa1,
    0x4d, 0x2b, 0xb9, 0xbe, 0xe3, 0x96, 0xc3, 0x17, 0x42, 0x4d, 0xca, 0x60, 0xa8, 0x30, 0xc5, 0xd0,
    0xc9, 0x64, 0xd8, 0x39, 0xb0, 0x91, 0xa8, 0x22, 0x94, 0xa0, 0x61, 0x6b, 0xe6, 0xf4, 0xd9, 0x64,
    0x82, 0x17, 0xb3, 0x27, 0xf6, 0xda, 0x3d, 0xef, 0xd8, 0x05, 0x87, 0x90, 0x1c, 0xe5, 0xb5, 0xb3,
    0xb5, 0x41, 0x0e, 0xfc, 0x45, 0xad, 0x64, 0xca, 0xb1, 0x39, 0x10, 0x63, 0x32, 0x67, 0x7e, 0x88,
    0x95, 0x0f, 0xfd, 0x8e, 0xce, 0x5a, 0xf7, 0x5b, 0x60, 0x85, 0xa3, 0xb0, 0x48, 0x26, 0x10, 0x19,
    0xda, 0x0a, 0xc5, 0xd3, 0x78, 0x6e, 0x0b, 0x86, 0x78, 0x55, 0xb4, 0xa8, 0xfd, 0x1c, 0x81, 0x8a,
    0x33, 0x18, 0x40, 0x1a, 0x5f, 0x75, 0x87, 0xd1, 0x05, 0x2b, 0x2b, 0x53, 0x1f, 0xad, 0x8e, 0x22,
    0xb3, 0xee, 0x1c, 0xa1, 0x03, 0x97, 0xf1, 0xe0, 0x88, 0x0f, 0x98, 0xaf, 0x05, 0x37, 0xb3, 0xc3,
    0x95, 0x1c, 0x34, 0xde, 0x39, 0xeb, 0x85, 0x12, 0xec, 0x3d, 0x77, 0x27, 0xa7, 0x5c, 0xea, 0x39,
    0x24, 0xd5, 0xe9, 0x49, 0xcf, 0x97, 0x88, 0x4a, 0xf4, 0x01, 0x4f, 0xa4, 0x7e, 0x77, 0x57, 0x7f,
    0x73, 0x02, 0x03, 0x01, 0x00, 0x01,
];

const P384_SPKI: &[u8] = &[
    0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
    0x81, 0x04, 0x00, 0x22, 0x03, 0x62, 0x00, 0x04, 0xb2, 0x0c, 0x15, 0x35, 0x90, 0x74, 0xd4, 0x91,
    0xa1, 0xe9, 0x92, 0x89, 0x7e, 0xd4, 0x09, 0xc1, 0xb0, 0x00, 0xfe, 0x35, 0x01, 0xee, 0xa2, 0xcd,
    0x51, 0x98, 0x88, 0x7a, 0x27, 0x2f, 0xd8, 0x53, 0x83, 0x79, 0xfa, 0x6c, 0xbd, 0x39, 0x8f, 0x9f,
    0xe1, 0x72, 0xa4, 0xa9, 0x73, 0x82, 0xfa, 0xd9, 0x24, 0x5b, 0x80, 0x25, 0x0e, 0x9c, 0x72, 0xbe,
    0x89, 0x3e, 0x17, 0xa5, 0x68, 0x5b, 0x44, 0x03, 0xb0, 0xcc, 0x09, 0xcb, 0xba, 0xe4, 0x41, 0x41,
    0x81, 0xda, 0x64, 0x7e, 0xc1, 0x95, 0x6a, 0xc3, 0x0e, 0xfe, 0xfa, 0x18, 0xd6, 0xfb, 0x69, 0x9d,
    0xba, 0x63, 0xc1, 0x48, 0xa6, 0x4e, 0x21, 0xcc,
];

const RS256_MODULUS_B64: &str = "uHIJ6tcdhNSbIqHoal-xbAOLRdr35fkOlfJD5jgZKyMpIqfm9uy2Q2H7X0zquHeeQxh2LRaERKEpppPDAhoRHyo93OlErmGfwd7b6gQB5SqrVWemPbOXpxUCe8pMRKFNK7m-45bDF0JNymCoMMXQyWTYObCRqCKUoGFr5vTZZIIXsyf22j3v2AWHkBzltbO1QQ78Ra1kyrE5EGMyZ36IlQ_9js5a91tghaOwSCYQGdoKxdN4bguGeFW0qP0cgYozGEAaX3WH0QUrK1MfrY4is-4coQOX8eCID5ivBTezw5UcNN4564US7D13J6dc6jkk1elJz5eISvQBT6R-d1d_cw";

const JWK_ES256: &str = r#"{
    "kty": "EC",
    "crv": "P-256",
    "x": "heUidIx0GC1lJWxEGSliA2J6NY4uUuZY5QYVvB5BQhU",
    "y": "AHdtNFoxemoUM20ldTE7uaRpgsgEJDLjgkZ_L7Q7Rn4"}"#;
const JWK_ES384: &str = r#"{
    "kty": "EC",
    "crv": "P-384",
    "x": "sgwVNZB01JGh6ZKJftQJwbAA_jUB7qLNUZiIeicv2FODefpsvTmPn-FypKlzgvrZ",
    "y": "JFuAJQ6ccr6JPhelaFtEA7DMCcu65EFBgdpkfsGVasMO_voY1vtpnbpjwUimTiHM"}"#;
const JWK_RFC7638_RSA: &str = r#"{
      "kty": "RSA",
      "n": "0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw",
      "e": "AQAB"
  }"#;

use std::cell::Cell;

use chromium_base::time::Time;
use chromium_base::value::{JsonOptions, Value};
use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::AttestationStatement;
use components_prefs_s1::background_task_priority::BackgroundTaskPriority;
use components_prefs_s1::service_error::{ServiceError, ServiceErrorOr};
use components_prefs_s1::unexportable_key_id::{
    UnexportableAttestationKeyId, UnexportableSigningKeyId,
};
use components_prefs_s1::unexportable_key_service::UnexportableKeyService;
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary, PrivateKey, PublicKey};
use third_party_api::crypto::SignatureKind;

use crate::jwk_utils::{create_jwk, create_jwk_thumbprint, get_jwk_thumbprint};

/// A key of [`TestKeyLibrary`]. RSA keys keep the big-endian `n` and `e` without
/// leading zero bytes. EC keys keep the X9.62 uncompressed point.
#[derive(Clone, Debug, PartialEq)]
enum TestKey {
    Rsa { n: Vec<u8>, e: Vec<u8> },
    Ec { curve: Curve, point: Vec<u8> },
    Ed25519,
}

/// A DER tag-length-value element: the tag, the content and the bytes after it.
/// Returns `None` if the element is truncated, or if its length is indefinite.
fn read_tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let length_bytes = rest.get(..count)?;
        let len = length_bytes
            .iter()
            .fold(0usize, |acc, &byte| (acc << 8) | usize::from(byte));
        (len, rest.get(count..)?)
    };
    if rest.len() < len {
        return None;
    }
    Some((tag, &rest[..len], &rest[len..]))
}

/// The big-endian integer with its leading zero bytes removed, as `BN_bn2bin`
/// writes it.
fn strip_leading_zeros(bytes: &[u8]) -> Vec<u8> {
    let first = bytes
        .iter()
        .position(|&byte| byte != 0)
        .unwrap_or(bytes.len());
    bytes[first..].to_vec()
}

const TAG_INTEGER: u8 = 0x02;
const TAG_BIT_STRING: u8 = 0x03;
const TAG_NULL: u8 = 0x05;
const TAG_OID: u8 = 0x06;
const TAG_SEQUENCE: u8 = 0x30;

/// `1.2.840.10045.2.1`, ecPublicKey.
const OID_EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
/// `1.2.840.10045.3.1.7`, prime256v1.
const OID_P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
/// `1.3.132.0.34`, secp384r1.
const OID_P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
/// `1.2.840.113549.1.1.1`, rsaEncryption.
const OID_RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];

/// Parses a SubjectPublicKeyInfo of a P-256, P-384 or RSA key, whose algorithm
/// is in `algorithms`. Fails on trailing data. It does not check that an EC
/// point is on its curve.
fn parse_spki(input: &[u8], algorithms: &[Algorithm]) -> Option<TestKey> {
    let (tag, body, rest) = read_tlv(input)?;
    if tag != TAG_SEQUENCE || !rest.is_empty() {
        return None;
    }
    let (tag, algorithm, rest) = read_tlv(body)?;
    if tag != TAG_SEQUENCE {
        return None;
    }
    let (tag, bits, rest) = read_tlv(rest)?;
    if tag != TAG_BIT_STRING || !rest.is_empty() {
        return None;
    }
    let (&unused_bits, key_bytes) = bits.split_first()?;
    if unused_bits != 0 {
        return None;
    }

    let (tag, oid, params) = read_tlv(algorithm)?;
    if tag != TAG_OID {
        return None;
    }
    if oid == OID_EC_PUBLIC_KEY {
        let (tag, curve_oid, after) = read_tlv(params)?;
        if tag != TAG_OID || !after.is_empty() {
            return None;
        }
        let (curve, kind, field_len) = if curve_oid == OID_P256 {
            (Curve::P256, Algorithm::EcP256, 32)
        } else if curve_oid == OID_P384 {
            (Curve::P384, Algorithm::EcP384, 48)
        } else {
            return None;
        };
        if !algorithms.contains(&kind) {
            return None;
        }
        if key_bytes.len() != 1 + 2 * field_len || key_bytes.first() != Some(&0x04) {
            return None;
        }
        return Some(TestKey::Ec {
            curve,
            point: key_bytes.to_vec(),
        });
    }
    if oid == OID_RSA_ENCRYPTION {
        let (tag, null, after) = read_tlv(params)?;
        if tag != TAG_NULL || !null.is_empty() || !after.is_empty() {
            return None;
        }
        if !algorithms.contains(&Algorithm::Rsa) {
            return None;
        }
        let (tag, pair, after) = read_tlv(key_bytes)?;
        if tag != TAG_SEQUENCE || !after.is_empty() {
            return None;
        }
        let (tag, n, pair) = read_tlv(pair)?;
        if tag != TAG_INTEGER {
            return None;
        }
        let (tag, e, pair) = read_tlv(pair)?;
        if tag != TAG_INTEGER || !pair.is_empty() {
            return None;
        }
        return Some(TestKey::Rsa {
            n: strip_leading_zeros(n),
            e: strip_leading_zeros(e),
        });
    }
    None
}

/// A [`KeyLibrary`] that parses SubjectPublicKeyInfo for P-256, P-384 and RSA
/// keys, and makes Ed25519 keys. The other operations of the library are not
/// used by the `jwk_utils` tests: they panic if something calls them, so that
/// a call is never taken for a result.
struct TestKeyLibrary;

const UNUSED: &str = "not used by the jwk_utils tests";

impl KeyLibrary for TestKeyLibrary {
    type Key = TestKey;

    fn key_id(&self, key: &TestKey) -> KeyId {
        match key {
            TestKey::Rsa { .. } => KeyId::Rsa,
            TestKey::Ec { .. } => KeyId::Ec,
            TestKey::Ed25519 => KeyId::Ed25519,
        }
    }

    fn ec_curve(&self, key: &TestKey) -> Option<Curve> {
        match key {
            TestKey::Ec { curve, .. } => Some(*curve),
            _ => None,
        }
    }

    fn key_bits(&self, key: &TestKey) -> usize {
        match key {
            TestKey::Rsa { n, .. } => n.first().map_or(0, |&byte| {
                (n.len() - 1) * 8 + (8 - byte.leading_zeros() as usize)
            }),
            TestKey::Ec { curve, .. } => self.ec_order_bits(*curve),
            TestKey::Ed25519 => 256,
        }
    }

    fn key_size(&self, key: &TestKey) -> usize {
        self.key_bits(key).div_ceil(8)
    }

    fn ec_order_bits(&self, curve: Curve) -> usize {
        match curve {
            Curve::P256 => 256,
            Curve::P384 => 384,
            Curve::P521 => 521,
        }
    }

    fn generate_rsa(&self, _bits: usize) -> Option<TestKey> {
        None
    }

    fn generate(&self, algorithm: Algorithm) -> Option<TestKey> {
        match algorithm {
            Algorithm::Ed25519 => Some(TestKey::Ed25519),
            _ => None,
        }
    }

    fn private_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn subject_public_key_info_from_bytes(
        &self,
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<TestKey> {
        parse_spki(input, algorithms)
    }

    fn rsa_private_key_from_bytes(&self, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn parse_ec_p256_private_key(&self, _: &mut &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn ec_private_scalar_from_bytes(&self, _: Curve, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn raw_private_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn private_seed_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn raw_public_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn ec_uncompressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<TestKey> {
        panic!("{UNUSED}")
    }

    fn rsa_public_key_from_components(&self, n: &[u8], e: &[u8]) -> Option<TestKey> {
        Some(TestKey::Rsa {
            n: strip_leading_zeros(n),
            e: strip_leading_zeros(e),
        })
    }

    fn copy_public_key(&self, key: &TestKey) -> Option<TestKey> {
        Some(key.clone())
    }

    fn marshal_private_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn marshal_public_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn marshal_rsa_private_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn marshal_ec_p256_private_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn marshal_ec_private_scalar(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn marshal_ec_uncompressed_point(&self, key: &TestKey) -> Option<Vec<u8>> {
        match key {
            TestKey::Ec { point, .. } => Some(point.clone()),
            _ => None,
        }
    }

    fn raw_private_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn raw_public_key(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn private_seed(&self, _: &TestKey) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn rsa_exponent(&self, key: &TestKey) -> Vec<u8> {
        match key {
            TestKey::Rsa { e, .. } => e.clone(),
            _ => panic!("not an RSA key"),
        }
    }

    fn rsa_modulus(&self, key: &TestKey) -> Vec<u8> {
        match key {
            TestKey::Rsa { n, .. } => n.clone(),
            _ => panic!("not an RSA key"),
        }
    }

    fn ecdh(&self, _: &TestKey, _: &TestKey, _: &mut [u8]) -> bool {
        panic!("{UNUSED}")
    }

    fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
        panic!("{UNUSED}")
    }

    fn rsa_oaep_sha1_encrypt(&self, _: &TestKey, _: &[u8]) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn rsa_oaep_sha1_decrypt(&self, _: &TestKey, _: &[u8]) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn kem_secret_len(&self, _: Kem) -> usize {
        panic!("{UNUSED}")
    }

    fn kem_ciphertext_len(&self, _: Kem) -> usize {
        panic!("{UNUSED}")
    }

    fn kem_decapsulate(&self, _: Kem, _: &TestKey, _: &[u8], _: &mut [u8]) -> bool {
        panic!("{UNUSED}")
    }

    fn kem_encapsulate(&self, _: Kem, _: &TestKey, _: &mut [u8], _: &mut [u8]) -> bool {
        panic!("{UNUSED}")
    }

    fn ecdsa_sig_from_der(&self, _: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        panic!("{UNUSED}")
    }

    fn ecdsa_sig_to_der(&self, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
        panic!("{UNUSED}")
    }
}

/// An [`UnexportableKeyService`] whose `get_subject_public_key_info` returns the
/// result it was built with. Like the C++ mock with `EXPECT_CALL(..., key_id)`,
/// it accepts only the key id it was built with, and the tests check that it was
/// called once. The other operations are not used by these tests and panic.
struct FakeKeyService {
    expected_key_id: UnexportableSigningKeyId,
    result: ServiceErrorOr<Vec<u8>>,
    calls: Cell<usize>,
}

impl FakeKeyService {
    fn new(result: ServiceErrorOr<Vec<u8>>) -> Self {
        Self {
            expected_key_id: UnexportableSigningKeyId::default(),
            result,
            calls: Cell::new(0),
        }
    }

    fn key_id(&self) -> &UnexportableSigningKeyId {
        &self.expected_key_id
    }

    fn assert_called_once(&self) {
        assert_eq!(self.calls.get(), 1);
    }
}

impl UnexportableKeyService for FakeKeyService {
    fn generate_signing_key_slowly_async(
        &self,
        _: &[SignatureKind],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn from_wrapped_signing_key_slowly_async(
        &self,
        _: &[u8],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn generate_attestation_key_slowly_async(
        &self,
        _: &[SignatureKind],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn from_wrapped_attestation_key_slowly_async(
        &self,
        _: &[u8],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn get_all_keys_for_garbage_collection_slowly_async(
        &self,
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<Vec<UnexportableSigningKeyId>>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn sign_slowly_async(
        &self,
        _: UnexportableSigningKeyId,
        _: &[u8],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<Vec<u8>>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn certify_slowly_async(
        &self,
        _: UnexportableAttestationKeyId,
        _: UnexportableSigningKeyId,
        _: &[u8],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<AttestationStatement>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn delete_keys_slowly_async(
        &self,
        _: &[UnexportableSigningKeyId],
        _: BackgroundTaskPriority,
        _: Box<dyn FnOnce(ServiceErrorOr<usize>)>,
    ) {
        panic!("{UNUSED}")
    }

    fn delete_all_keys_slowly_async(&self, _: Box<dyn FnOnce(ServiceErrorOr<usize>)>) {
        panic!("{UNUSED}")
    }

    fn get_subject_public_key_info(
        &self,
        key_id: &UnexportableSigningKeyId,
    ) -> ServiceErrorOr<Vec<u8>> {
        assert_eq!(key_id, &self.expected_key_id);
        self.calls.set(self.calls.get() + 1);
        self.result.clone()
    }

    fn get_wrapped_key(&self, _: &UnexportableSigningKeyId) -> ServiceErrorOr<Vec<u8>> {
        panic!("{UNUSED}")
    }

    fn get_algorithm(&self, _: &UnexportableSigningKeyId) -> ServiceErrorOr<SignatureKind> {
        panic!("{UNUSED}")
    }

    fn get_key_tag(&self, _: &UnexportableSigningKeyId) -> ServiceErrorOr<String> {
        panic!("{UNUSED}")
    }

    fn get_creation_time(&self, _: &UnexportableSigningKeyId) -> ServiceErrorOr<Time> {
        panic!("{UNUSED}")
    }
}

/// Parses a JWK with the C++ extensions, as
/// `JSONReader::ReadDict(kJwk, JSON_PARSE_CHROMIUM_EXTENSIONS)` does.
fn parse_jwk(text: &str) -> Value {
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS).expect("valid JSON")
}

/// `GetRS256SpkiAndJwkForTesting`: the JWK of the RS256 key, with its modulus.
fn rs256_jwk() -> String {
    format!(
        "{{\n      \"kty\": \"RSA\",\n      \"n\": \"{RS256_MODULUS_B64}\",\n      \"e\": \"AQAB\"}}"
    )
}

fn public_key(spki: &[u8]) -> PublicKey<TestKey> {
    PublicKey::from_subject_public_key_info(&TestKeyLibrary, spki).expect("valid SPKI")
}

#[test]
fn create_jwk_rs256() {
    let key = public_key(RS256_SPKI);
    assert_eq!(
        create_jwk(&TestKeyLibrary, &key),
        Some(parse_jwk(&rs256_jwk()))
    );
}

#[test]
fn create_jwk_es256() {
    let key = public_key(ES256_SPKI);
    assert_eq!(
        create_jwk(&TestKeyLibrary, &key),
        Some(parse_jwk(JWK_ES256))
    );
}

#[test]
fn create_jwk_es384() {
    let key = public_key(P384_SPKI);
    assert_eq!(
        create_jwk(&TestKeyLibrary, &key),
        Some(parse_jwk(JWK_ES384))
    );
}

#[test]
fn create_jwk_unsupported_key() {
    let lib = TestKeyLibrary;
    let ed25519_key = PublicKey::from_private_key(&lib, &PrivateKey::generate_ed25519(&lib));
    assert_eq!(create_jwk(&lib, &ed25519_key), None);
}

#[test]
fn create_jwk_thumbprint_rs256() {
    // This is the RSA example from RFC 7638.
    let key = public_key(RFC7638_RSA_SPKI);
    assert_eq!(
        create_jwk(&TestKeyLibrary, &key),
        Some(parse_jwk(JWK_RFC7638_RSA))
    );
    let primitives = ReferencePrimitives;
    assert_eq!(
        create_jwk_thumbprint(&primitives, &TestKeyLibrary, &key),
        Some("NzbLsXh8uDCcd-6MNwXF4W_7noWXFZAfHkxZsRGC9Xs".to_string())
    );
}

#[test]
fn create_jwk_thumbprint_es256() {
    let key = public_key(ES256_SPKI);
    let primitives = ReferencePrimitives;
    assert_eq!(
        create_jwk_thumbprint(&primitives, &TestKeyLibrary, &key),
        Some("_ECzPdFweUQepHljFjcCo0Oy5mhyMgyP5_DqdNhevXk".to_string())
    );
}

#[test]
fn create_jwk_thumbprint_es384() {
    let key = public_key(P384_SPKI);
    let primitives = ReferencePrimitives;
    assert_eq!(
        create_jwk_thumbprint(&primitives, &TestKeyLibrary, &key),
        Some("j2ZcywBglI2VzPUv9VfUNVnREQecLKD1SzDHkc9VV3U".to_string())
    );
}

#[test]
fn create_jwk_thumbprint_unsupported_key() {
    let lib = TestKeyLibrary;
    let primitives = ReferencePrimitives;
    let ed25519_key = PublicKey::from_private_key(&lib, &PrivateKey::generate_ed25519(&lib));
    assert_eq!(create_jwk_thumbprint(&primitives, &lib, &ed25519_key), None);
}

#[test]
fn get_jwk_thumbprint_es256() {
    let service = FakeKeyService::new(Ok(ES256_SPKI.to_vec()));
    let primitives = ReferencePrimitives;
    assert_eq!(
        get_jwk_thumbprint(&primitives, &TestKeyLibrary, &service, service.key_id()),
        Some("_ECzPdFweUQepHljFjcCo0Oy5mhyMgyP5_DqdNhevXk".to_string())
    );
    service.assert_called_once();
}

#[test]
fn get_jwk_thumbprint_key_not_found() {
    let service = FakeKeyService::new(Err(ServiceError::kKeyNotFound));
    let primitives = ReferencePrimitives;
    assert_eq!(
        get_jwk_thumbprint(&primitives, &TestKeyLibrary, &service, service.key_id()),
        None
    );
    service.assert_called_once();
}

#[test]
fn get_jwk_thumbprint_invalid_spki() {
    let service = FakeKeyService::new(Ok(vec![0x30, 0x00]));
    let primitives = ReferencePrimitives;
    assert_eq!(
        get_jwk_thumbprint(&primitives, &TestKeyLibrary, &service, service.key_id()),
        None
    );
    service.assert_called_once();
}
