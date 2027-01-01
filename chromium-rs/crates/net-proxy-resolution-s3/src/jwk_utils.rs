// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/jwk_utils.h` and
//! `net/device_bound_sessions/jwk_utils.cc`.
//!
//! The key operations of `crypto::keypair` are generic over a
//! [`KeyLibrary`], and the SHA-256 of `crypto::hash` takes the
//! [`Primitives`] of `crypto-s1`, as the rest of those crates do.

use chromium_base::strings::base64url_encode;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::unexportable_key_id::UnexportableSigningKeyId;
use components_prefs_s1::unexportable_key_service::UnexportableKeyService;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::{KeyLibrary, PublicKey};
use printing_backend_s1::json_writer::{write_json, ABSOLUTE_MAX_DEPTH};

const KEY_TYPE_PARAM: &str = "kty";
const EC_KEY_TYPE: &str = "EC";
const EC_CURVE: &str = "crv";
const EC_COORDINATE_X: &str = "x";
const EC_COORDINATE_Y: &str = "y";
const RSA_KEY_TYPE: &str = "RSA";
const RSA_MODULUS: &str = "n";
const RSA_EXPONENT: &str = "e";

/// The first byte of an X9.62 uncompressed point.
const X962_UNCOMPRESSED_PREFIX: u8 = 0x04;

/// `GetEcCurveName`: the JWK name of a P-256 or P-384 key. Other curves have no
/// name here.
fn get_ec_curve_name<K: Clone, L: KeyLibrary<Key = K>>(
    lib: &L,
    key: &PublicKey<K>,
) -> Option<&'static str> {
    if key.is_ec_p256(lib) {
        return Some("P-256");
    }
    if key.is_ec_p384(lib) {
        return Some("P-384");
    }
    None
}

/// `Base64UrlEncode(input, OMIT_PADDING)`.
fn base64url_no_padding(input: &[u8]) -> String {
    base64url_encode(input, false)
}

/// Builds a dictionary value from its members, in the order given. `Dict` keeps
/// its keys sorted, as `base::DictValue` does.
fn dict_of(members: Vec<(&str, Value)>) -> Value {
    let mut dict = Dict::new();
    for (key, value) in members {
        dict.insert(key.to_string(), value);
    }
    Value::Dict(dict)
}

/// `CreateJwk`: the JSON Web Key of an EC P-256, EC P-384 or RSA public key.
/// Returns `None` for other keys.
///
/// # Panics
///
/// Panics if the uncompressed point of an EC key is not in X9.62 form, as the
/// C++ `CHECK_EQ`s do.
pub fn create_jwk<K: Clone, L: KeyLibrary<Key = K>>(lib: &L, key: &PublicKey<K>) -> Option<Value> {
    if let Some(curve) = get_ec_curve_name(lib, key) {
        let point = key.to_uncompressed_x962_point(lib);
        assert_eq!(point.len() % 2, 1);
        assert_eq!(point.first(), Some(&X962_UNCOMPRESSED_PREFIX));
        let half = point.len() / 2;
        let body = point.get(1..).unwrap_or_default();
        let x = body.get(..half).unwrap_or_default();
        let y = body.get(half..).unwrap_or_default();
        return Some(dict_of(vec![
            (KEY_TYPE_PARAM, Value::String(EC_KEY_TYPE.to_string())),
            (EC_CURVE, Value::String(curve.to_string())),
            (EC_COORDINATE_X, Value::String(base64url_no_padding(x))),
            (EC_COORDINATE_Y, Value::String(base64url_no_padding(y))),
        ]));
    }

    if key.is_rsa(lib) {
        return Some(dict_of(vec![
            (KEY_TYPE_PARAM, Value::String(RSA_KEY_TYPE.to_string())),
            (
                RSA_MODULUS,
                Value::String(base64url_no_padding(&key.get_rsa_modulus(lib))),
            ),
            (
                RSA_EXPONENT,
                Value::String(base64url_no_padding(&key.get_rsa_exponent(lib))),
            ),
        ]));
    }

    None
}

/// `CreateJwkThumbprint`: the RFC 7638 thumbprint of a key, in base64url without
/// padding. Returns `None` for keys that [`create_jwk`] does not support.
///
/// `create_jwk` populates only the required members of RFC 7638 section 3.2.
/// `Dict` keeps its keys in lexicographic order, and `write_json` writes compact
/// JSON with no whitespace, which is the canonical form of RFC 7638 section 3.1.
pub fn create_jwk_thumbprint<K: Clone, L: KeyLibrary<Key = K>>(
    primitives: &dyn Primitives,
    lib: &L,
    key: &PublicKey<K>,
) -> Option<String> {
    let jwk = create_jwk(lib, key)?;
    let canonical_jwk = write_json(&jwk, ABSOLUTE_MAX_DEPTH)?;
    let digest = sha256(primitives, canonical_jwk.as_bytes());
    Some(base64url_no_padding(&digest))
}

/// `GetJwkThumbprint`: the thumbprint of the public key of `key_id`, read from
/// `key_service`. Returns `None` if the service fails or the key is not a valid
/// SubjectPublicKeyInfo.
pub fn get_jwk_thumbprint<K: Clone, L: KeyLibrary<Key = K>>(
    primitives: &dyn Primitives,
    lib: &L,
    key_service: &dyn UnexportableKeyService,
    key_id: &UnexportableSigningKeyId,
) -> Option<String> {
    let spki = key_service.get_subject_public_key_info(key_id).ok()?;
    let key = PublicKey::from_subject_public_key_info(lib, &spki)?;
    create_jwk_thumbprint(primitives, lib, &key)
}
