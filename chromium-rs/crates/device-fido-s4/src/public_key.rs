// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public_key.h` and `device/fido/public_key.cc`: a credential
//! public key, parsed from a COSE_Key or from a DER SubjectPublicKeyInfo.
//!
//! The C++ code calls BoringSSL and the `crypto::keypair` functions. Here
//! those calls go through the [`KeyLibrary`] that the caller supplies, and the
//! keys are the `crypto_s2::keypair::PublicKey` values of that library.

use components_cbor_s1::values::{MapValue, Value};
use crypto_s2::keypair::{KeyLibrary, PublicKey as KeyPair};
use device_bluetooth_s3::cose::public_key_to_cose_key;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, CoseCurves, CoseKeyKey, CoseKeyTypes,
};

/// The length of an uncompressed X9.62 point for P-256, `0x04 || X || Y`.
const P256_X962_POINT_LENGTH: usize = 65;

/// `PublicKey`. A credential public key, with its COSE algorithm identifier.
///
/// `der_bytes` is `None` for keys whose algorithm the library cannot express
/// as a SubjectPublicKeyInfo, such as an unknown curve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey {
    /// The COSE algorithm identifier of this public key.
    pub algorithm: i32,
    /// The credential public key as a COSE_Key map, as defined in Section 7 of
    /// <https://tools.ietf.org/html/rfc8152>.
    pub cose_key_bytes: Vec<u8>,
    /// An ASN.1, DER, SubjectPublicKeyInfo describing this public key, if
    /// possible.
    pub der_bytes: Option<Vec<u8>>,
}

/// The CBOR map key of a COSE_Key entry, as an integer value.
pub(crate) fn cose_key_key(key: CoseKeyKey) -> Value {
    Value::Integer(i64::from(key.0))
}

/// The COSE algorithm identifier as the `i32` that the keys store.
fn algorithm_value(algorithm: CoseAlgorithmIdentifier) -> i32 {
    algorithm as i32
}

/// Returns the byte string of `value`, if it is one.
fn byte_string(value: Option<&Value>) -> Option<&[u8]> {
    match value {
        Some(Value::ByteString(bytes)) => Some(bytes.as_slice()),
        _ => None,
    }
}

/// Parses an EC2 COSE_Key, for P-256 or P-384.
fn parse_ec2_cose_key<L: KeyLibrary>(
    lib: &L,
    algorithm: i32,
    cbor_bytes: &[u8],
    map: &MapValue,
) -> Option<PublicKey> {
    let curve = map.get(&cose_key_key(CoseKeyKey::ELLIPTIC_CURVE))?;
    if !curve.is_integer() {
        return None;
    }
    let curve = curve.get_integer();
    let coordinate_size = if curve == CoseCurves::P256 as i64 {
        32
    } else if curve == CoseCurves::P384 as i64 {
        48
    } else {
        // Unknown or unsupported curve.
        return Some(PublicKey::new(algorithm, cbor_bytes, None));
    };
    let x = map.get(&cose_key_key(CoseKeyKey::ELLIPTIC_X))?;
    if !x.is_bytestring() || x.get_bytestring().len() != coordinate_size {
        return None;
    }
    let y = map.get(&cose_key_key(CoseKeyKey::ELLIPTIC_Y))?;
    if !y.is_bytestring() || y.get_bytestring().len() != coordinate_size {
        return None;
    }
    let mut uncompressed_point = Vec::with_capacity(1 + 2 * coordinate_size);
    uncompressed_point.push(0x04);
    uncompressed_point.extend_from_slice(x.get_bytestring());
    uncompressed_point.extend_from_slice(y.get_bytestring());
    let key = if curve == CoseCurves::P256 as i64 {
        KeyPair::from_ec_p256_point(lib, &uncompressed_point)?
    } else {
        KeyPair::from_ec_p384_point(lib, &uncompressed_point)?
    };
    Some(PublicKey::new(
        algorithm,
        cbor_bytes,
        Some(key.to_subject_public_key_info(lib)),
    ))
}

/// Parses an OKP COSE_Key. Only Ed25519 is supported.
fn parse_okp_cose_key<L: KeyLibrary>(
    lib: &L,
    algorithm: i32,
    cbor_bytes: &[u8],
    map: &MapValue,
) -> Option<PublicKey> {
    let curve = map.get(&cose_key_key(CoseKeyKey::ELLIPTIC_CURVE))?;
    if !curve.is_integer() {
        return None;
    }
    if curve.get_integer() != CoseCurves::Ed25519 as i64 {
        // Unknown or unsupported curve.
        return Some(PublicKey::new(algorithm, cbor_bytes, None));
    }
    let x = map.get(&cose_key_key(CoseKeyKey::ELLIPTIC_X))?;
    if !x.is_bytestring() {
        return None;
    }
    let x: &[u8; 32] = x.get_bytestring().try_into().ok()?;
    let key = KeyPair::from_ed25519_public_key(lib, x);
    Some(PublicKey::new(
        algorithm,
        cbor_bytes,
        Some(key.to_subject_public_key_info(lib)),
    ))
}

/// Parses an RSA COSE_Key.
fn parse_rsa_cose_key<L: KeyLibrary>(
    lib: &L,
    algorithm: i32,
    cbor_bytes: &[u8],
    map: &MapValue,
) -> Option<PublicKey> {
    let n = byte_string(map.get(&cose_key_key(CoseKeyKey::RSA_MODULUS)))?;
    let e = byte_string(map.get(&cose_key_key(CoseKeyKey::RSA_PUBLIC_EXPONENT)))?;
    let key = KeyPair::from_rsa_public_key_components(lib, n, e)?;
    Some(PublicKey::new(
        algorithm,
        cbor_bytes,
        Some(key.to_subject_public_key_info(lib)),
    ))
}

/// Parses an ML-DSA COSE_Key of the AKP key type.
fn parse_mldsa_cose_key<L: KeyLibrary>(
    lib: &L,
    algorithm: i32,
    cbor_bytes: &[u8],
    map: &MapValue,
) -> Option<PublicKey> {
    let public_key = byte_string(map.get(&cose_key_key(CoseKeyKey::AKP_PUBLIC_KEY)))?;
    let key = if algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa44) {
        KeyPair::from_mldsa44_public_key(lib, public_key)
    } else if algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa65) {
        KeyPair::from_mldsa65_public_key(lib, public_key)
    } else if algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa87) {
        KeyPair::from_mldsa87_public_key(lib, public_key)
    } else {
        // `NOTREACHED()` in C++, which leaves the key empty. The caller only
        // passes the three ML-DSA algorithms, so this is not reached.
        None
    }?;
    Some(PublicKey::new(
        algorithm,
        cbor_bytes,
        Some(key.to_subject_public_key_info(lib)),
    ))
}

impl PublicKey {
    /// `PublicKey::PublicKey`.
    pub fn new(algorithm: i32, cose_key_bytes: &[u8], der_bytes: Option<Vec<u8>>) -> Self {
        Self {
            algorithm,
            cose_key_bytes: cose_key_bytes.to_vec(),
            der_bytes,
        }
    }

    /// `PublicKey::FromCOSEKey`. Returns `None` if the key is invalid or
    /// corrupted. If the key type, curve or algorithm is unknown or unsupported,
    /// returns a key with `der_bytes` set to `None`.
    pub fn from_cose_key<L: KeyLibrary>(
        lib: &L,
        algorithm: i32,
        cbor_bytes: &[u8],
        map: &MapValue,
    ) -> Option<Self> {
        let kty = map.get(&cose_key_key(CoseKeyKey::KTY))?;
        if !kty.is_integer() {
            return None;
        }
        let kty = kty.get_integer();
        if kty == CoseKeyTypes::Ec2 as i64 {
            parse_ec2_cose_key(lib, algorithm, cbor_bytes, map)
        } else if kty == CoseKeyTypes::Okp as i64 {
            parse_okp_cose_key(lib, algorithm, cbor_bytes, map)
        } else if kty == CoseKeyTypes::Rsa as i64 {
            parse_rsa_cose_key(lib, algorithm, cbor_bytes, map)
        } else if kty == CoseKeyTypes::Akp as i64 {
            if algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa44)
                || algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa65)
                || algorithm == algorithm_value(CoseAlgorithmIdentifier::MlDsa87)
            {
                parse_mldsa_cose_key(lib, algorithm, cbor_bytes, map)
            } else {
                Some(PublicKey::new(algorithm, cbor_bytes, None))
            }
        } else {
            Some(PublicKey::new(algorithm, cbor_bytes, None))
        }
    }

    /// `PublicKey::FromSpkiDer`. Parses an ASN.1, DER, SubjectPublicKeyInfo, and
    /// infers the COSE algorithm identifier from it. RSA keys get RS256. Returns
    /// `None` if the key is invalid or unsupported.
    pub fn from_spki_der<L: KeyLibrary>(lib: &L, spki_der: &[u8]) -> Option<Self> {
        let key = KeyPair::from_subject_public_key_info(lib, spki_der)?;
        let algorithm = if key.is_ec_p256(lib) {
            CoseAlgorithmIdentifier::Es256
        } else if key.is_ec_p384(lib) {
            CoseAlgorithmIdentifier::Es384
        } else if key.is_rsa(lib) {
            CoseAlgorithmIdentifier::Rs256
        } else if key.is_ed25519(lib) {
            CoseAlgorithmIdentifier::EdDsa
        } else if key.is_mldsa44(lib) {
            CoseAlgorithmIdentifier::MlDsa44
        } else if key.is_mldsa65(lib) {
            CoseAlgorithmIdentifier::MlDsa65
        } else if key.is_mldsa87(lib) {
            CoseAlgorithmIdentifier::MlDsa87
        } else {
            return None;
        };
        Some(PublicKey::new(
            algorithm_value(algorithm),
            &public_key_to_cose_key(lib, &key),
            Some(spki_der.to_vec()),
        ))
    }

    /// `PublicKey::FromU2fRegistrationResponse`. The U2F registration response
    /// starts with a reserved byte, which is ignored, and then a 65-byte
    /// uncompressed X9.62 point.
    pub fn from_u2f_registration_response<L: KeyLibrary>(
        lib: &L,
        algorithm: i32,
        u2f_data: &[u8],
    ) -> Option<Self> {
        if u2f_data.len() < 1 + P256_X962_POINT_LENGTH {
            return None;
        }
        let point = u2f_data.get(1..1 + P256_X962_POINT_LENGTH)?;
        Self::from_raw_p256_uncompressed_point(lib, algorithm, point)
    }

    /// `PublicKey::FromRawP256UncompressedPoint`: parses `0x04 || X || Y`.
    pub fn from_raw_p256_uncompressed_point<L: KeyLibrary>(
        lib: &L,
        algorithm: i32,
        x962: &[u8],
    ) -> Option<Self> {
        let key = KeyPair::from_ec_p256_point(lib, x962)?;
        Some(PublicKey::new(
            algorithm,
            &public_key_to_cose_key(lib, &key),
            Some(key.to_subject_public_key_info(lib)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cose_key_keys_are_the_spec_values() {
        assert_eq!(cose_key_key(CoseKeyKey::ALG), Value::Integer(3));
        assert_eq!(cose_key_key(CoseKeyKey::KTY), Value::Integer(1));
        assert_eq!(cose_key_key(CoseKeyKey::ELLIPTIC_Y), Value::Integer(-3));
    }

    #[test]
    fn algorithm_values_are_cose_identifiers() {
        assert_eq!(algorithm_value(CoseAlgorithmIdentifier::Es256), -7);
        assert_eq!(algorithm_value(CoseAlgorithmIdentifier::Rs256), -257);
    }
}
