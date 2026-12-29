// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/ecdsa_utils.h` and `crypto/ecdsa_utils.cc`: conversion between the
//! DER and the fixed-width (IEEE P1363) form of ECDSA signatures.

use crate::keypair::{Curve, KeyLibrary, PublicKey};

/// Pads a big-endian integer to `len` bytes, as `BN_bn2bin_padded` does. Returns
/// `None` if the integer is longer than `len`.
fn bn_bytes_padded(value: &[u8], len: usize) -> Option<Vec<u8>> {
    if value.len() > len {
        return None;
    }
    let mut out = vec![0; len - value.len()];
    out.extend_from_slice(value);
    Some(out)
}

/// `ConvertEcdsaDerSignatureToRaw` for a curve. `None` for a missing group.
pub fn convert_ecdsa_der_signature_to_raw_with_group<L: KeyLibrary>(
    lib: &L,
    group: Option<Curve>,
    der_signature: &[u8],
) -> Option<Vec<u8>> {
    let group = group?;
    // Verify that `der_signature` is a valid ECDSA signature.
    let (r, s) = lib.ecdsa_sig_from_der(der_signature)?;
    let order_size_bytes = lib.ec_order_bits(group).div_ceil(8);
    // Produce r || s output from the ECDSA signature.
    let mut raw_signature = bn_bytes_padded(&r, order_size_bytes)?;
    raw_signature.extend(bn_bytes_padded(&s, order_size_bytes)?);
    Some(raw_signature)
}

/// `ConvertEcdsaDerSignatureToRaw` for the curve of a public key. `None` if the
/// key is not an EC key.
pub fn convert_ecdsa_der_signature_to_raw<L: KeyLibrary>(
    lib: &L,
    public_key: &PublicKey<L::Key>,
    der_signature: &[u8],
) -> Option<Vec<u8>> {
    let group = lib.ec_curve(public_key.key());
    convert_ecdsa_der_signature_to_raw_with_group(lib, group, der_signature)
}

/// `ConvertEcdsaRawSignatureToDer` for a curve. `None` for a missing group, or
/// if the signature does not have two equal parts of the order's size.
pub fn convert_ecdsa_raw_signature_to_der_with_group<L: KeyLibrary>(
    lib: &L,
    group: Option<Curve>,
    raw_signature: &[u8],
) -> Option<Vec<u8>> {
    let group = group?;
    let order_size_bytes = lib.ec_order_bits(group).div_ceil(8);
    if raw_signature.len() != 2 * order_size_bytes {
        return None;
    }
    let (r, s) = raw_signature.split_at(order_size_bytes);
    convert_ecdsa_raw_components_to_der(lib, r, s)
}

/// `ConvertEcdsaRawSignatureToDer` for the curve of a public key. `None` if the
/// key is not an EC key.
pub fn convert_ecdsa_raw_signature_to_der<L: KeyLibrary>(
    lib: &L,
    public_key: &PublicKey<L::Key>,
    raw_signature: &[u8],
) -> Option<Vec<u8>> {
    let group = lib.ec_curve(public_key.key());
    convert_ecdsa_raw_signature_to_der_with_group(lib, group, raw_signature)
}

/// `ConvertEcdsaRawComponentsToDer`. `r` and `s` are big-endian.
pub fn convert_ecdsa_raw_components_to_der<L: KeyLibrary>(
    lib: &L,
    r: &[u8],
    s: &[u8],
) -> Option<Vec<u8>> {
    lib.ecdsa_sig_to_der(r, s)
}

#[cfg(test)]
mod tests {
    //! The inputs and expected values of `crypto/ecdsa_utils_unittest.cc`.
    //!
    //! The library here is a fake. It has one P-256 key and one RSA key, and it
    //! parses and writes the DER `ECDSA-Sig-Value` structure, which is all that
    //! these conversions need from BoringSSL. The keys in C++ come from
    //! `crypto/test_support.h`; the fake gives each one a kind instead.

    use super::*;
    use crate::kem::Kem;
    use crate::keypair::{Algorithm, KeyId};
    use crypto_s1::subtle_passkey::SubtlePassKey;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FakeKey {
        EcP256,
        Rsa2048,
    }

    struct FakeLibrary;

    fn unused<T>() -> T {
        panic!("not used by the ECDSA tests")
    }

    /// Reads a DER length in short form, which is all these tests use.
    fn short_length(input: &[u8]) -> Option<(usize, &[u8])> {
        let (&len, rest) = input.split_first()?;
        if len >= 0x80 {
            return None;
        }
        Some((usize::from(len), rest))
    }

    /// Reads one non-negative DER INTEGER. Returns its value without leading zero
    /// bytes, and the rest of the input.
    fn der_integer(input: &[u8]) -> Option<(Vec<u8>, &[u8])> {
        let (&tag, rest) = input.split_first()?;
        if tag != 0x02 {
            return None;
        }
        let (len, rest) = short_length(rest)?;
        if len == 0 || rest.len() < len {
            return None;
        }
        let (value, rest) = rest.split_at(len);
        if value[0] & 0x80 != 0 {
            // A negative integer.
            return None;
        }
        let start = value.iter().position(|&b| b != 0).unwrap_or(value.len());
        Some((value[start..].to_vec(), rest))
    }

    /// Writes a DER INTEGER for a big-endian non-negative value.
    fn der_integer_bytes(value: &[u8]) -> Vec<u8> {
        let start = value.iter().position(|&b| b != 0).unwrap_or(value.len());
        let value = &value[start..];
        let mut content = Vec::new();
        if value.is_empty() {
            content.push(0);
        } else {
            if value[0] & 0x80 != 0 {
                content.push(0);
            }
            content.extend_from_slice(value);
        }
        let mut out = vec![0x02, content.len() as u8];
        out.extend_from_slice(&content);
        out
    }

    impl KeyLibrary for FakeLibrary {
        type Key = FakeKey;

        fn key_id(&self, _key: &FakeKey) -> KeyId {
            unused()
        }
        fn ec_curve(&self, key: &FakeKey) -> Option<Curve> {
            match key {
                FakeKey::EcP256 => Some(Curve::P256),
                FakeKey::Rsa2048 => None,
            }
        }
        fn key_bits(&self, _key: &FakeKey) -> usize {
            unused()
        }
        fn key_size(&self, _key: &FakeKey) -> usize {
            unused()
        }
        fn ec_order_bits(&self, curve: Curve) -> usize {
            match curve {
                Curve::P256 => 256,
                Curve::P384 => 384,
                Curve::P521 => 521,
            }
        }
        fn generate_rsa(&self, _bits: usize) -> Option<FakeKey> {
            unused()
        }
        fn generate(&self, _algorithm: Algorithm) -> Option<FakeKey> {
            unused()
        }
        fn private_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
            unused()
        }
        fn subject_public_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<FakeKey> {
            unused()
        }
        fn rsa_private_key_from_bytes(&self, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn parse_ec_p256_private_key(&self, _: &mut &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn ec_private_scalar_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn raw_private_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn private_seed_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn raw_public_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn ec_uncompressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn rsa_public_key_from_components(&self, _: &[u8], _: &[u8]) -> Option<FakeKey> {
            unused()
        }
        fn copy_public_key(&self, _: &FakeKey) -> Option<FakeKey> {
            unused()
        }
        fn marshal_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn marshal_public_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn marshal_rsa_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn marshal_ec_p256_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn marshal_ec_private_scalar(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn marshal_ec_uncompressed_point(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn raw_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn raw_public_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn private_seed(&self, _: &FakeKey) -> Option<Vec<u8>> {
            unused()
        }
        fn rsa_exponent(&self, _: &FakeKey) -> Vec<u8> {
            unused()
        }
        fn rsa_modulus(&self, _: &FakeKey) -> Vec<u8> {
            unused()
        }
        fn ecdh(&self, _: &FakeKey, _: &FakeKey, _: &mut [u8]) -> bool {
            unused()
        }
        fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
            unused()
        }
        fn rsa_oaep_sha1_encrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
            unused()
        }
        fn rsa_oaep_sha1_decrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
            unused()
        }
        fn kem_secret_len(&self, _: Kem) -> usize {
            unused()
        }
        fn kem_ciphertext_len(&self, _: Kem) -> usize {
            unused()
        }
        fn kem_decapsulate(&self, _: Kem, _: &FakeKey, _: &[u8], _: &mut [u8]) -> bool {
            unused()
        }
        fn kem_encapsulate(&self, _: Kem, _: &FakeKey, _: &mut [u8], _: &mut [u8]) -> bool {
            unused()
        }

        fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            let (&tag, rest) = der.split_first()?;
            if tag != 0x30 {
                return None;
            }
            let (len, rest) = short_length(rest)?;
            if rest.len() != len {
                return None;
            }
            let (r, rest) = der_integer(rest)?;
            let (s, rest) = der_integer(rest)?;
            if !rest.is_empty() {
                return None;
            }
            Some((r, s))
        }

        fn ecdsa_sig_to_der(&self, r: &[u8], s: &[u8]) -> Option<Vec<u8>> {
            let mut content = der_integer_bytes(r);
            content.extend(der_integer_bytes(s));
            let mut out = vec![0x30, content.len() as u8];
            out.extend(content);
            Some(out)
        }
    }

    impl Default for FakeLibrary {
        fn default() -> Self {
            Self
        }
    }

    /// `test::FixedEcP256PublicKeyForTesting`.
    fn fixed_ec_p256_public_key() -> PublicKey<FakeKey> {
        PublicKey::from_evp_pkey(FakeKey::EcP256, SubtlePassKey::for_testing())
    }

    /// `test::FixedRsa2048PublicKeyForTesting`.
    fn fixed_rsa2048_public_key() -> PublicKey<FakeKey> {
        PublicKey::from_evp_pkey(FakeKey::Rsa2048, SubtlePassKey::for_testing())
    }

    const VALID_DER_SIGNATURE: [u8; 71] = [
        0x30, 0x45, 0x02, 0x20, 0x74, 0xa0, 0x6f, 0x6b, 0x2b, 0x0e, 0x82, 0x0e, 0x03, 0x3b, 0x6e,
        0x98, 0xfc, 0x89, 0x9c, 0xf3, 0x30, 0xb5, 0x56, 0xd3, 0x29, 0x89, 0xb5, 0x82, 0x33, 0x5f,
        0x9d, 0x97, 0xfb, 0x65, 0x64, 0x90, 0x02, 0x21, 0x00, 0xbc, 0xb5, 0xee, 0x42, 0xe2, 0x5a,
        0x87, 0xae, 0x21, 0x18, 0xda, 0x7e, 0x68, 0x65, 0x30, 0xbe, 0xe5, 0x69, 0x3d, 0xc5, 0x5f,
        0xd5, 0x62, 0x45, 0x3e, 0x8d, 0x0b, 0x05, 0x1a, 0x33, 0x79, 0x8d,
    ];

    const VALID_RAW_SIGNATURE: [u8; 64] = [
        0x74, 0xa0, 0x6f, 0x6b, 0x2b, 0x0e, 0x82, 0x0e, 0x03, 0x3b, 0x6e, 0x98, 0xfc, 0x89, 0x9c,
        0xf3, 0x30, 0xb5, 0x56, 0xd3, 0x29, 0x89, 0xb5, 0x82, 0x33, 0x5f, 0x9d, 0x97, 0xfb, 0x65,
        0x64, 0x90, 0xbc, 0xb5, 0xee, 0x42, 0xe2, 0x5a, 0x87, 0xae, 0x21, 0x18, 0xda, 0x7e, 0x68,
        0x65, 0x30, 0xbe, 0xe5, 0x69, 0x3d, 0xc5, 0x5f, 0xd5, 0x62, 0x45, 0x3e, 0x8d, 0x0b, 0x05,
        0x1a, 0x33, 0x79, 0x8d,
    ];

    const INVALID_DER_SIGNATURE: [u8; 3] = [1, 2, 3];

    #[test]
    fn convert_ecdsa_der_signature_to_raw_success() {
        let raw_signature = convert_ecdsa_der_signature_to_raw(
            &FakeLibrary,
            &fixed_ec_p256_public_key(),
            &VALID_DER_SIGNATURE,
        );
        assert_eq!(raw_signature.as_deref(), Some(&VALID_RAW_SIGNATURE[..]));
    }

    #[test]
    fn convert_ecdsa_der_signature_to_raw_invalid_key() {
        let raw_signature = convert_ecdsa_der_signature_to_raw(
            &FakeLibrary,
            &fixed_rsa2048_public_key(),
            &VALID_DER_SIGNATURE,
        );
        assert_eq!(raw_signature, None);
    }

    #[test]
    fn convert_ecdsa_der_signature_to_raw_invalid_signature() {
        let raw_signature = convert_ecdsa_der_signature_to_raw(
            &FakeLibrary,
            &fixed_ec_p256_public_key(),
            &INVALID_DER_SIGNATURE,
        );
        assert_eq!(raw_signature, None);
    }

    #[test]
    fn convert_ecdsa_raw_signature_to_der_success() {
        let der = convert_ecdsa_raw_signature_to_der(
            &FakeLibrary,
            &fixed_ec_p256_public_key(),
            &VALID_RAW_SIGNATURE,
        );
        assert_eq!(der.as_deref(), Some(&VALID_DER_SIGNATURE[..]));
    }

    #[test]
    fn convert_ecdsa_raw_components_to_der_success() {
        let (r, s) = VALID_RAW_SIGNATURE.split_at(32);
        let der = convert_ecdsa_raw_components_to_der(&FakeLibrary, r, s);
        assert_eq!(der.as_deref(), Some(&VALID_DER_SIGNATURE[..]));
    }

    #[test]
    fn convert_ecdsa_raw_signature_to_der_invalid_sizes() {
        // P-256 signature must be exactly 64 bytes.
        let der = convert_ecdsa_raw_signature_to_der(
            &FakeLibrary,
            &fixed_ec_p256_public_key(),
            &[1, 2, 3],
        );
        assert_eq!(der, None);
    }
}
