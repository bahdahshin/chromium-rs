// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`KeyLibrary`] for the unit tests of this crate.
//!
//! It is not BoringSSL. It understands only uncompressed P-256 and P-384 points:
//! a key is its curve and its point, and the point is given back unchanged. It
//! checks the leading 0x04 byte, the length of the point and that it is not all
//! zero, but not that the point lies on the curve. It reads the short-form DER
//! of an ECDSA signature, without checking its values. Its public key encoding
//! is a stand-in that starts with the text `FAKE-SPKI`, not a
//! SubjectPublicKeyInfo, so no test compares the DER bytes with real values.
//! The methods that give back what the key holds are `key_id`, `ec_curve`,
//! `key_bits`, `key_size`, `copy_public_key` and `marshal_ec_uncompressed_point`,
//! and `ec_order_bits` always returns 256. Every other method returns a failure
//! value (`None`, `false`, or an empty result), so a test that reaches one of
//! them does not get the result it expects.

use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};

/// The key handle of [`PointKeyLibrary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PointKey {
    id: KeyId,
    curve: Option<Curve>,
    point: Vec<u8>,
}

/// The library of [`PointKey`]s.
#[derive(Debug, Default)]
pub(crate) struct PointKeyLibrary;

/// The prefix of the stand-in public key encoding.
const FAKE_SPKI_PREFIX: &[u8] = b"FAKE-SPKI";

/// The size of one coordinate of `curve`.
fn field_len(curve: Curve) -> usize {
    match curve {
        Curve::P256 => 32,
        Curve::P384 => 48,
        Curve::P521 => 66,
    }
}

/// Reads one DER INTEGER with a short-form length, and returns its bytes and
/// the rest of the input.
fn read_der_integer(input: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let (&tag, rest) = input.split_first()?;
    if tag != 0x02 {
        return None;
    }
    let (&len, rest) = rest.split_first()?;
    if len == 0 || len >= 0x80 {
        return None;
    }
    let value = rest.get(..usize::from(len))?;
    let rest = rest.get(usize::from(len)..)?;
    Some((value.to_vec(), rest))
}

impl KeyLibrary for PointKeyLibrary {
    type Key = PointKey;

    fn key_id(&self, key: &PointKey) -> KeyId {
        key.id
    }

    fn ec_curve(&self, key: &PointKey) -> Option<Curve> {
        key.curve
    }

    fn key_bits(&self, key: &PointKey) -> usize {
        key.curve.map_or(0, |curve| 8 * field_len(curve))
    }

    fn key_size(&self, key: &PointKey) -> usize {
        key.point.len()
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        256
    }

    fn generate_rsa(&self, _: usize) -> Option<PointKey> {
        None
    }

    fn generate(&self, _: Algorithm) -> Option<PointKey> {
        None
    }

    fn private_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<PointKey> {
        None
    }

    fn subject_public_key_info_from_bytes(&self, _: &[u8], _: &[Algorithm]) -> Option<PointKey> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _: &[u8]) -> Option<PointKey> {
        None
    }

    fn parse_ec_p256_private_key(&self, _: &mut &[u8]) -> Option<PointKey> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _: Curve, _: &[u8]) -> Option<PointKey> {
        None
    }

    fn raw_private_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<PointKey> {
        None
    }

    fn private_seed_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<PointKey> {
        None
    }

    fn raw_public_key_from_bytes(&self, _: Algorithm, _: &[u8]) -> Option<PointKey> {
        None
    }

    /// Accepts `0x04 || X || Y` for P-256 and P-384, with the field length of
    /// the curve. Any other point, including a compressed one, is rejected. The
    /// all-zero point is rejected, because it is not on the curve. Other points
    /// that are not on the curve are accepted.
    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<PointKey> {
        if point.len() != 1 + 2 * field_len(curve) || point.first() != Some(&0x04) {
            return None;
        }
        if point[1..].iter().all(|&byte| byte == 0) {
            return None;
        }
        Some(PointKey {
            id: KeyId::Ec,
            curve: Some(curve),
            point: point.to_vec(),
        })
    }

    fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<PointKey> {
        None
    }

    fn rsa_public_key_from_components(&self, _: &[u8], _: &[u8]) -> Option<PointKey> {
        None
    }

    fn copy_public_key(&self, key: &PointKey) -> Option<PointKey> {
        Some(key.clone())
    }

    fn marshal_private_key(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    /// The stand-in public key encoding: the prefix, then the point.
    fn marshal_public_key(&self, key: &PointKey) -> Option<Vec<u8>> {
        if key.id != KeyId::Ec {
            return None;
        }
        let mut out = FAKE_SPKI_PREFIX.to_vec();
        out.extend_from_slice(&key.point);
        Some(out)
    }

    fn marshal_rsa_private_key(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, key: &PointKey) -> Option<Vec<u8>> {
        if key.id != KeyId::Ec {
            return None;
        }
        Some(key.point.clone())
    }

    fn raw_private_key(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn private_seed(&self, _: &PointKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _: &PointKey) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _: &PointKey) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _: &PointKey, _: &PointKey, _: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _: &PointKey, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _: &PointKey, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _: Kem) -> usize {
        0
    }

    fn kem_decapsulate(&self, _: Kem, _: &PointKey, _: &[u8], _: &mut [u8]) -> bool {
        false
    }

    fn kem_encapsulate(&self, _: Kem, _: &PointKey, _: &mut [u8], _: &mut [u8]) -> bool {
        false
    }

    /// Accepts only a SEQUENCE of two INTEGER elements, which use short-form
    /// lengths and fill the input. It does not check the sign or the range of the
    /// values.
    fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let (&tag, rest) = der.split_first()?;
        if tag != 0x30 {
            return None;
        }
        let (&len, body) = rest.split_first()?;
        if len >= 0x80 || usize::from(len) != body.len() {
            return None;
        }
        let (r, body) = read_der_integer(body)?;
        let (s, body) = read_der_integer(body)?;
        if !body.is_empty() {
            return None;
        }
        Some((r, s))
    }

    fn ecdsa_sig_to_der(&self, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}
