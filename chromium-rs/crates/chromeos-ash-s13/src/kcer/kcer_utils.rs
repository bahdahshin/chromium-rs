// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer_utils.h` and `.cc`.

use super::{Error, KeyType, SigningScheme};

/// `kcer::GetSupportedSigningSchemes`.
///
/// RSA keys get the PKCS#1 schemes, and the PSS schemes if `supports_pss`. The
/// key length is not checked, see the comment in the C++.
pub fn get_supported_signing_schemes(supports_pss: bool, key_type: KeyType) -> Vec<SigningScheme> {
    let mut result = Vec::new();
    match key_type {
        KeyType::Rsa => {
            result.extend([
                SigningScheme::RsaPkcs1Sha1,
                SigningScheme::RsaPkcs1Sha256,
                SigningScheme::RsaPkcs1Sha384,
                SigningScheme::RsaPkcs1Sha512,
            ]);
            if supports_pss {
                result.extend([
                    SigningScheme::RsaPssRsaeSha256,
                    SigningScheme::RsaPssRsaeSha384,
                    SigningScheme::RsaPssRsaeSha512,
                ]);
            }
        }
        KeyType::Ecc => {
            result.extend([
                SigningScheme::EcdsaSecp256r1Sha256,
                SigningScheme::EcdsaSecp384r1Sha384,
                SigningScheme::EcdsaSecp521r1Sha512,
            ]);
        }
    }
    result
}

/// `kcer::ReencodeEcSignatureAsAsn1`.
///
/// Converts a raw ECDSA signature `r || s`, with equal halves, to the DER
/// encoding of `ECDSA-Sig-Value ::= SEQUENCE { r INTEGER, s INTEGER }`.
///
/// The C++ uses `BN_bin2bn` and `i2d_ECDSA_SIG`. Their DER output is the minimal
/// two's complement INTEGER, which is written here directly. `BN_bin2bn` cannot
/// fail, so the `kFailedToDerEncode` paths are not reachable.
pub fn reencode_ec_signature_as_asn1(signature: &[u8]) -> Result<Vec<u8>, Error> {
    if !signature.len().is_multiple_of(2) {
        return Err(Error::FailedToSignBadSignatureLength);
    }
    let order_size_bytes = signature.len() / 2;
    let (r_bytes, s_bytes) = signature.split_at(order_size_bytes);

    let mut body = der_integer(r_bytes);
    body.extend(der_integer(s_bytes));

    let mut result = vec![0x30];
    der_push_length(&mut result, body.len());
    result.extend(body);
    Ok(result)
}

/// The DER encoding of the INTEGER with the big-endian value `bytes`. Leading
/// zeros are dropped, and a zero byte is added if the top bit is set.
fn der_integer(bytes: &[u8]) -> Vec<u8> {
    let first_nonzero = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    let magnitude = bytes.get(first_nonzero..).unwrap_or(&[]);
    let mut content = Vec::with_capacity(magnitude.len() + 1);
    match magnitude.first() {
        None => content.push(0),
        Some(&top) => {
            if top & 0x80 != 0 {
                content.push(0);
            }
            content.extend_from_slice(magnitude);
        }
    }
    let mut result = vec![0x02];
    der_push_length(&mut result, content.len());
    result.extend(content);
    result
}

/// Appends a DER length of `len`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_signing_schemes_rsa_without_pss() {
        assert_eq!(
            get_supported_signing_schemes(false, KeyType::Rsa),
            vec![
                SigningScheme::RsaPkcs1Sha1,
                SigningScheme::RsaPkcs1Sha256,
                SigningScheme::RsaPkcs1Sha384,
                SigningScheme::RsaPkcs1Sha512,
            ]
        );
    }

    #[test]
    fn supported_signing_schemes_rsa_with_pss() {
        let schemes = get_supported_signing_schemes(true, KeyType::Rsa);
        assert_eq!(schemes.len(), 7);
        assert_eq!(schemes.last(), Some(&SigningScheme::RsaPssRsaeSha512));
    }

    #[test]
    fn supported_signing_schemes_ecc() {
        assert_eq!(
            get_supported_signing_schemes(true, KeyType::Ecc),
            vec![
                SigningScheme::EcdsaSecp256r1Sha256,
                SigningScheme::EcdsaSecp384r1Sha384,
                SigningScheme::EcdsaSecp521r1Sha512,
            ]
        );
    }

    #[test]
    fn reencode_odd_length_fails() {
        assert_eq!(
            reencode_ec_signature_as_asn1(&[1, 2, 3]),
            Err(Error::FailedToSignBadSignatureLength)
        );
    }

    #[test]
    fn reencode_strips_zeros_and_pads_high_bit() {
        // r = 0x00 0x80, s = 0x01: r has its top bit set after the zero is dropped.
        let signature = [0x00, 0x80, 0x00, 0x01];
        assert_eq!(
            reencode_ec_signature_as_asn1(&signature),
            Ok(vec![0x30, 0x07, 0x02, 0x02, 0x00, 0x80, 0x02, 0x01, 0x01])
        );
    }

    #[test]
    fn reencode_zero_values() {
        assert_eq!(
            reencode_ec_signature_as_asn1(&[0, 0, 0, 0]),
            Ok(vec![0x30, 0x06, 0x02, 0x01, 0x00, 0x02, 0x01, 0x00])
        );
    }

    #[test]
    fn reencode_empty_signature() {
        assert_eq!(
            reencode_ec_signature_as_asn1(&[]),
            Ok(vec![0x30, 0x06, 0x02, 0x01, 0x00, 0x02, 0x01, 0x00])
        );
    }
}
