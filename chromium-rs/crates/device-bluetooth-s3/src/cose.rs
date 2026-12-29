// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `crypto/cose.h` and `crypto/cose.cc`: the COSE_Key encoding of a
//! public key.
//!
//! The BoringSSL calls are those of [`KeyLibrary`]. The CBOR encoder is
//! `components_cbor_s1::writer`.

use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s2::keypair::{KeyLibrary, PublicKey};

#[cfg(test)]
mod tests;

const EC_P256_FIELD_ELEMENT_LENGTH: usize = 32;
const EC_P384_FIELD_ELEMENT_LENGTH: usize = 48;

// `CoseKeyKey`. The C++ enum has repeated values (for example -1 for the RSA
// modulus, the elliptic curve and the AKP public key), so they are constants.
const COSE_KEY_KEY_ALG: i64 = 3;
const COSE_KEY_KEY_KTY: i64 = 1;
const COSE_KEY_KEY_RSA_MODULUS: i64 = -1;
const COSE_KEY_KEY_RSA_PUBLIC_EXPONENT: i64 = -2;
const COSE_KEY_KEY_ELLIPTIC_CURVE: i64 = -1;
const COSE_KEY_KEY_ELLIPTIC_X: i64 = -2;
const COSE_KEY_KEY_ELLIPTIC_Y: i64 = -3;
const COSE_KEY_KEY_AKP_PUBLIC_KEY: i64 = -1;

/// `CoseKeyTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum CoseKeyType {
    Okp = 1,
    Ec2 = 2,
    Rsa = 3,
    Akp = 7,
}

/// `CoseCurves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum CoseCurve {
    P256 = 1,
    P384 = 2,
    Ed25519 = 6,
}

/// `CoseAlgorithmIdentifier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum CoseAlgorithm {
    Es256 = -7,
    EdDsa = -8,
    Es384 = -35,
    MlDsa44 = -48,
    MlDsa65 = -49,
    MlDsa87 = -50,
    Rs256 = -257,
}

/// `cbor::Value::MapValue::emplace` with an integer key. An existing key is
/// kept, as `flat_map::emplace` does.
fn emplace(map: &mut MapValue, key: i64, value: Value) {
    map.insert(Value::Integer(key), value);
}

/// `cbor::Writer::Write(map)` with the default nesting limit.
///
/// # Panics
///
/// If the writer fails, which is `CHECK(cbor_bytes)` in C++.
fn write_map(map: &MapValue) -> Vec<u8> {
    match Writer::write(ValueView::Map(map), DEFAULT_MAX_NESTING_DEPTH) {
        Some(bytes) => bytes,
        None => panic!("CHECK(cbor_bytes) failed"),
    }
}

/// `RsaToCoseKey`.
///
/// # Panics
///
/// If `key` is not RSA, which is `CHECK(rsa_key)` in C++.
fn rsa_to_cose_key<L: KeyLibrary>(lib: &L, key: &PublicKey<L::Key>) -> Vec<u8> {
    // The modulus and the exponent without leading zeros, as `BN_bn2bin`
    // writes them.
    let n_bytes = key.get_rsa_modulus(lib);
    let e_bytes = key.get_rsa_exponent(lib);

    let mut map = MapValue::new();
    emplace(
        &mut map,
        COSE_KEY_KEY_ALG,
        Value::Integer(CoseAlgorithm::Rs256 as i64),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_KTY,
        Value::Integer(CoseKeyType::Rsa as i64),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_RSA_MODULUS,
        Value::ByteString(n_bytes),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_RSA_PUBLIC_EXPONENT,
        Value::ByteString(e_bytes),
    );
    write_map(&map)
}

/// `EcToCoseKey`.
///
/// # Panics
///
/// If the key is neither P-256 nor P-384, which is `NOTREACHED` in C++, or if
/// the uncompressed point does not have the length of the curve, which is
/// `CHECK_EQ` in C++.
fn ec_to_cose_key<L: KeyLibrary>(lib: &L, key: &PublicKey<L::Key>) -> Vec<u8> {
    let (field_element_length, alg, curve) = if key.is_ec_p256(lib) {
        (
            EC_P256_FIELD_ELEMENT_LENGTH,
            CoseAlgorithm::Es256,
            CoseCurve::P256,
        )
    } else if key.is_ec_p384(lib) {
        (
            EC_P384_FIELD_ELEMENT_LENGTH,
            CoseAlgorithm::Es384,
            CoseCurve::P384,
        )
    } else {
        panic!("NOTREACHED: EC key that is neither P-256 nor P-384");
    };

    // COSE's non-standard public key encoding is the x and y halves of the
    // standard X9.62 uncompressed encoding: 04 || x || y.
    let uncompressed = key.to_uncompressed_x962_point(lib);
    assert!(
        uncompressed.len() == 1 + 2 * field_element_length,
        "CHECK_EQ(uncompressed.size(), 1 + 2 * field_element_length) failed"
    );
    let (x, y) = uncompressed[1..].split_at(field_element_length);

    let mut map = MapValue::new();
    emplace(
        &mut map,
        COSE_KEY_KEY_KTY,
        Value::Integer(CoseKeyType::Ec2 as i64),
    );
    emplace(&mut map, COSE_KEY_KEY_ALG, Value::Integer(alg as i64));
    emplace(
        &mut map,
        COSE_KEY_KEY_ELLIPTIC_CURVE,
        Value::Integer(curve as i64),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_ELLIPTIC_X,
        Value::ByteString(x.to_vec()),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_ELLIPTIC_Y,
        Value::ByteString(y.to_vec()),
    );
    write_map(&map)
}

/// `Ed25519ToCoseKey`.
///
/// # Panics
///
/// If `key` is not Ed25519. The check is that of `PublicKey::to_ed25519_public_key`,
/// which the C++ header requires its callers to respect.
fn ed25519_to_cose_key<L: KeyLibrary>(lib: &L, key: &PublicKey<L::Key>) -> Vec<u8> {
    let pub_bytes = key.to_ed25519_public_key(lib);

    let mut map = MapValue::new();
    emplace(
        &mut map,
        COSE_KEY_KEY_KTY,
        Value::Integer(CoseKeyType::Okp as i64),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_ALG,
        Value::Integer(CoseAlgorithm::EdDsa as i64),
    );
    emplace(
        &mut map,
        COSE_KEY_KEY_ELLIPTIC_CURVE,
        Value::Integer(CoseCurve::Ed25519 as i64),
    );
    // The COSE RFC says that "This contains the x-coordinate for the EC point".
    // The RFC authors do not appear to understand what's going on because it
    // actually just contains the Ed25519 public key, which you would expect, and
    // which also encodes the y-coordinate as a sign bit.
    emplace(
        &mut map,
        COSE_KEY_KEY_ELLIPTIC_X,
        Value::ByteString(pub_bytes.to_vec()),
    );
    write_map(&map)
}

/// `MldsaToCoseKey`.
fn mldsa_to_cose_key(pub_bytes: Vec<u8>, alg: CoseAlgorithm) -> Vec<u8> {
    let mut map = MapValue::new();
    emplace(
        &mut map,
        COSE_KEY_KEY_KTY,
        Value::Integer(CoseKeyType::Akp as i64),
    );
    emplace(&mut map, COSE_KEY_KEY_ALG, Value::Integer(alg as i64));
    emplace(
        &mut map,
        COSE_KEY_KEY_AKP_PUBLIC_KEY,
        Value::ByteString(pub_bytes),
    );
    write_map(&map)
}

/// `PublicKeyToCoseKey`: the serialized CBOR bytes of the COSE_Key of `key`.
/// Supported key types: RSA, EC (P-256 and P-384), Ed25519, and ML-DSA.
///
/// # Panics
///
/// For any other key type, which is `NOTREACHED` in C++, and on the checks of
/// the encoders.
pub fn public_key_to_cose_key<L: KeyLibrary>(lib: &L, key: &PublicKey<L::Key>) -> Vec<u8> {
    if key.is_rsa(lib) {
        rsa_to_cose_key(lib, key)
    } else if key.is_ec(lib) {
        ec_to_cose_key(lib, key)
    } else if key.is_ed25519(lib) {
        ed25519_to_cose_key(lib, key)
    } else if key.is_mldsa44(lib) {
        mldsa_to_cose_key(key.to_mldsa44_public_key(lib), CoseAlgorithm::MlDsa44)
    } else if key.is_mldsa65(lib) {
        mldsa_to_cose_key(key.to_mldsa65_public_key(lib), CoseAlgorithm::MlDsa65)
    } else if key.is_mldsa87(lib) {
        mldsa_to_cose_key(key.to_mldsa87_public_key(lib), CoseAlgorithm::MlDsa87)
    } else {
        panic!("NOTREACHED: unsupported key type for COSE");
    }
}
