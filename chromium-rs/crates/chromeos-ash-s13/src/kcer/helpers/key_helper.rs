// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/helpers/key_helper.h` and `.cc`.
//!
//! The functions use BoringSSL (`EC_KEY`, `EVP_PKEY`, `BN`, `CBB`) and NSS
//! (`PK11_MakeIDFromPubKey`). Those libraries are not in this tree, so the key
//! objects are the traits [`EcKey`] and [`PKey`], and the SHA-1 is taken from
//! `crypto-obsolete-s1`. Their methods return the values that the C++ reads from
//! the library, and the logic around them is ported here.
//!
//! `MakeIdFromPubKeyNss` (NSS) is not ported here. The PKCS#12 reader takes it
//! through its library trait.

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};

/// `EVP_PKEY_RSA`. The NID of `rsaEncryption`. Not compared with the BoringSSL
/// header, which is not in this tree.
pub const EVP_PKEY_RSA: i32 = 6;
/// `EVP_PKEY_EC`. The NID of `id-ecPublicKey`. Not compared with the BoringSSL
/// header, which is not in this tree.
pub const EVP_PKEY_EC: i32 = 408;

/// The parts of `EC_KEY` and its group that this file uses.
pub trait EcKey {
    /// `EC_POINT_point2oct` of the public point in the uncompressed form. `None`
    /// if the key has no public point or group, or the conversion fails.
    fn public_point_uncompressed(&self) -> Option<Vec<u8>>;

    /// `EC_GROUP_order_bits` of the group. `None` if the key has no group.
    fn group_order_bits(&self) -> Option<usize>;

    /// The private key as a `BIGNUM` in big-endian form, without leading zeros
    /// (`BN_bn2bin` writes `BN_num_bytes` bytes). `None` if there is no private key.
    fn private_key_bytes(&self) -> Option<Vec<u8>>;

    /// `EC_KEY_marshal_curve_name` into a `CBB`, which gives the DER bytes. `None`
    /// if the curve name cannot be written.
    fn marshal_curve_name(&self) -> Option<Vec<u8>>;
}

/// The parts of `EVP_PKEY` that this file uses.
pub trait PKey {
    /// `EVP_PKEY_base_id`.
    fn base_id(&self) -> i32;
}

/// `Sha1ForPkcs11Id`: the SHA-1 digest of `data`, as bytes.
fn sha1_for_pkcs11_id(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> Vec<u8> {
    Sha1::hash(primitives, data).to_vec()
}

/// `SECItemToBytes`. Takes the bytes of a `SECItem`, `None` if it is null.
/// Returns an empty vector for a null or empty item.
pub fn secitem_to_bytes(id: Option<&[u8]>) -> Vec<u8> {
    match id {
        Some(bytes) if !bytes.is_empty() => bytes.to_vec(),
        _ => Vec::new(),
    }
}

/// `MakePkcs11IdForEcKey`. A key of at most `SHA1_SIZE` bytes is its own id,
/// a longer key gives the SHA-1 of the key.
pub fn make_pkcs11_id_for_ec_key(primitives: &dyn ObsoletePrimitives, key_data: &[u8]) -> Vec<u8> {
    if key_data.len() <= SHA1_SIZE {
        return key_data.to_vec();
    }
    sha1_for_pkcs11_id(primitives, key_data)
}

/// `GetEcPublicKeyBytes`. The uncompressed public point of `ec_key`, or empty.
pub fn get_ec_public_key_bytes(ec_key: Option<&dyn EcKey>) -> Vec<u8> {
    match ec_key {
        Some(key) => key.public_point_uncompressed().unwrap_or_default(),
        None => Vec::new(),
    }
}

/// `DerEncodeAsn1OctetString`. The DER encoding of an OCTET STRING with the
/// bytes `octets`, or empty if `octets` is empty.
pub fn der_encode_asn1_octet_string(octets: &[u8]) -> Vec<u8> {
    if octets.is_empty() {
        return Vec::new();
    }
    let mut result = vec![0x04];
    der_push_length(&mut result, octets.len());
    result.extend_from_slice(octets);
    result
}

/// Appends the DER length `len`, in the short or the long form.
fn der_push_length(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
        return;
    }
    let bytes = len.to_be_bytes();
    let first = bytes
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(bytes.len() - 1);
    let significant = bytes.get(first..).unwrap_or(&[]);
    out.push(0x80 | significant.len() as u8);
    out.extend_from_slice(significant);
}

/// `GetEcPrivateKeyBytes`. The private key of `ec_key`, padded with leading zeros
/// to the length of the group order. Empty if there is no key, group or private
/// key, or if the private key is longer than the order.
pub fn get_ec_private_key_bytes(ec_key: Option<&dyn EcKey>) -> Vec<u8> {
    let Some(key) = ec_key else {
        return Vec::new();
    };
    let (Some(order_bits), Some(priv_key)) = (key.group_order_bits(), key.private_key_bytes())
    else {
        return Vec::new();
    };
    let priv_key_bytes = order_bits.div_ceil(8);
    // `BN_bn2bin_padded` fails if the number does not fit.
    if priv_key.len() > priv_key_bytes {
        return Vec::new();
    }
    let mut buffer = vec![0u8; priv_key_bytes - priv_key.len()];
    buffer.extend_from_slice(&priv_key);
    buffer
}

/// `GetEcParamsDer`. The DER encoding of the curve name of `ec_key`, or empty.
pub fn get_ec_params_der(ec_key: Option<&dyn EcKey>) -> Vec<u8> {
    match ec_key {
        Some(key) => key.marshal_curve_name().unwrap_or_default(),
        None => Vec::new(),
    }
}

/// `IsKeyEcType`. True if `key` is an EC key. A null key is not an EC key.
pub fn is_key_ec_type(key: Option<&dyn PKey>) -> bool {
    key.is_some_and(|key| key.base_id() == EVP_PKEY_EC)
}

/// `IsKeyRsaType`. True if `key` is an RSA key. A null key is not an RSA key.
pub fn is_key_rsa_type(key: Option<&dyn PKey>) -> bool {
    key.is_some_and(|key| key.base_id() == EVP_PKEY_RSA)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};

    /// The SHA-1 primitive for the tests. It is not a real digest: it returns the
    /// first 20 input bytes, padded with 0xEE. The tests check that the input is
    /// hashed and how long the id is, not the digest value.
    struct TestPrimitives;

    impl ObsoletePrimitives for TestPrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(TestHash(Vec::new()))
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    #[derive(Clone)]
    struct TestHash(Vec<u8>);

    impl HashState for TestHash {
        fn update(&mut self, data: &[u8]) {
            self.0.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            let mut digest = vec![0xEE; SHA1_SIZE];
            for (slot, byte) in digest.iter_mut().zip(self.0.iter()) {
                *slot = *byte;
            }
            digest
        }

        fn digest_size(&self) -> usize {
            SHA1_SIZE
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// An EC key with the given fields. Stands in for BoringSSL's `EC_KEY`.
    #[derive(Default)]
    struct FakeEcKey {
        point: Option<Vec<u8>>,
        order_bits: Option<usize>,
        private_key: Option<Vec<u8>>,
        curve_der: Option<Vec<u8>>,
    }

    impl EcKey for FakeEcKey {
        fn public_point_uncompressed(&self) -> Option<Vec<u8>> {
            self.point.clone()
        }
        fn group_order_bits(&self) -> Option<usize> {
            self.order_bits
        }
        fn private_key_bytes(&self) -> Option<Vec<u8>> {
            self.private_key.clone()
        }
        fn marshal_curve_name(&self) -> Option<Vec<u8>> {
            self.curve_der.clone()
        }
    }

    struct FakePKey(i32);

    impl PKey for FakePKey {
        fn base_id(&self) -> i32 {
            self.0
        }
    }

    #[test]
    fn secitem_to_bytes_null_and_empty() {
        assert!(secitem_to_bytes(None).is_empty());
        assert!(secitem_to_bytes(Some(&[])).is_empty());
        assert_eq!(secitem_to_bytes(Some(&[1, 2])), vec![1, 2]);
    }

    #[test]
    fn pkcs11_id_short_key_is_copied() {
        let key = vec![7u8; SHA1_SIZE];
        assert_eq!(make_pkcs11_id_for_ec_key(&TestPrimitives, &key), key);
    }

    #[test]
    fn pkcs11_id_long_key_is_hashed() {
        let key = vec![9u8; SHA1_SIZE + 1];
        let id = make_pkcs11_id_for_ec_key(&TestPrimitives, &key);
        assert_eq!(id.len(), SHA1_SIZE);
        assert_eq!(id, vec![9u8; SHA1_SIZE]);
    }

    #[test]
    fn der_octet_string_empty_gives_empty() {
        assert!(der_encode_asn1_octet_string(&[]).is_empty());
    }

    #[test]
    fn der_octet_string_short_form() {
        assert_eq!(
            der_encode_asn1_octet_string(&[0xAB, 0xCD]),
            vec![0x04, 0x02, 0xAB, 0xCD]
        );
    }

    #[test]
    fn der_octet_string_long_form() {
        let octets = vec![0x11u8; 200];
        let der = der_encode_asn1_octet_string(&octets);
        assert_eq!(&der[..3], &[0x04, 0x81, 200]);
        assert_eq!(der.len(), 3 + 200);
    }

    #[test]
    fn no_ec_key_get_ec_private_key_bytes_returns_empty() {
        assert!(get_ec_private_key_bytes(None).is_empty());
    }

    #[test]
    fn get_ec_private_key_bytes_pads_to_order() {
        // The private key is 0xAA, the order is 256 bits. Leading zeros are kept.
        let key = FakeEcKey {
            order_bits: Some(256),
            private_key: Some(vec![0xAA]),
            ..FakeEcKey::default()
        };
        let result = get_ec_private_key_bytes(Some(&key));
        let mut expected = vec![0u8; 31];
        expected.push(170);
        assert_eq!(result.len(), 32);
        assert_eq!(result, expected);
    }

    #[test]
    fn get_ec_private_key_bytes_too_long_is_empty() {
        let key = FakeEcKey {
            order_bits: Some(8),
            private_key: Some(vec![1, 2]),
            ..FakeEcKey::default()
        };
        assert!(get_ec_private_key_bytes(Some(&key)).is_empty());
    }

    #[test]
    fn get_ec_private_key_bytes_without_group_is_empty() {
        let key = FakeEcKey {
            private_key: Some(vec![1]),
            ..FakeEcKey::default()
        };
        assert!(get_ec_private_key_bytes(Some(&key)).is_empty());
    }

    #[test]
    fn ec_public_key_bytes_and_params() {
        let key = FakeEcKey {
            point: Some(vec![4, 5, 6]),
            curve_der: Some(vec![0x06, 0x01, 0x2A]),
            ..FakeEcKey::default()
        };
        assert_eq!(get_ec_public_key_bytes(Some(&key)), vec![4, 5, 6]);
        assert_eq!(get_ec_params_der(Some(&key)), vec![0x06, 0x01, 0x2A]);
        assert!(get_ec_public_key_bytes(None).is_empty());
        assert!(get_ec_params_der(None).is_empty());
    }

    #[test]
    fn key_type_checks() {
        let ec = FakePKey(EVP_PKEY_EC);
        let rsa = FakePKey(EVP_PKEY_RSA);
        assert!(is_key_ec_type(Some(&ec)));
        assert!(!is_key_rsa_type(Some(&ec)));
        assert!(is_key_rsa_type(Some(&rsa)));
        assert!(!is_key_ec_type(Some(&rsa)));
        assert!(!is_key_ec_type(None));
        assert!(!is_key_rsa_type(None));
    }
}
