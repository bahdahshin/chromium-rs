// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/device_trust/core/attestation/crypto_utility.cc`.
//!
//! The RSA keys and RSA-OAEP encryption come from `crypto::keypair` and
//! `crypto::encrypt` in C++. The `EncryptedData` message comes from the
//! device trust attestation proto, which is not in `chromium-proto`. Both
//! are taken as traits here.

use chromium_base::strings::hex_decode;

/// The RSA public exponent used by every device trust key (65537, 0x010001).
const WELL_KNOWN_EXPONENT: [u8; 3] = [0x01, 0x00, 0x01];

/// The public key operations of `crypto::keypair::PublicKey` and
/// `crypto::encrypt` that `WrapKeyOAEP` uses.
pub trait WrappingKey {
    /// `PublicKey::IsRsa()`.
    fn is_rsa(&self) -> bool;
    /// `crypto::encrypt::GetMaxPlaintextSize(RSA_OAEP_SHA1, key)`.
    fn max_plaintext_size_rsa_oaep_sha1(&self) -> usize;
    /// `crypto::encrypt::Encrypt(RSA_OAEP_SHA1, key, plaintext)`.
    fn encrypt_rsa_oaep_sha1(&self, plaintext: &[u8]) -> Vec<u8>;
}

/// `crypto::keypair::PublicKey::FromRsaPublicKeyComponents` with the
/// well-known exponent.
pub trait RsaKeyImporter {
    /// The public key type.
    type PublicKey: WrappingKey;
    /// Imports an RSA public key from its modulus and exponent bytes.
    fn import_rsa_public_key(&self, modulus: &[u8], exponent: &[u8]) -> Option<Self::PublicKey>;
}

/// The fields of the `EncryptedData` message that `WrapKeyOAEP` sets.
pub trait EncryptedDataOutput {
    /// `set_wrapped_key`.
    fn set_wrapped_key(&mut self, wrapped_key: &[u8]);
    /// `set_wrapping_key_id`.
    fn set_wrapping_key_id(&mut self, wrapping_key_id: &str);
}

/// `GetRSA`: decodes the modulus from hex and imports it with the well-known
/// exponent. Returns `None` if the hex is invalid or the key is rejected.
pub fn get_rsa<I: RsaKeyImporter>(
    importer: &I,
    public_key_modulus_hex: &str,
) -> Option<I::PublicKey> {
    let Some(n_bytes) = hex_decode(public_key_modulus_hex) else {
        // LOG(ERROR) << "GetRSA: Failed to decode modulus hex."
        return None;
    };
    let Some(key) = importer.import_rsa_public_key(&n_bytes, &WELL_KNOWN_EXPONENT) else {
        // LOG(ERROR) << "GetRSA: Failed to import RSA public key."
        return None;
    };
    Some(key)
}

/// `WrapKeyOAEP`: encrypts `key` with an RSA-OAEP (SHA-1) wrapping key and
/// stores the result and the wrapping key id in `output`.
pub fn wrap_key_oaep<K: WrappingKey, O: EncryptedDataOutput>(
    key: &[u8],
    wrapping_key: &K,
    wrapping_key_id: &str,
    output: &mut O,
) -> bool {
    if !wrapping_key.is_rsa() || key.len() > wrapping_key.max_plaintext_size_rsa_oaep_sha1() {
        // LOG(ERROR) << "Invalid wrapping key or key too large for RSA-OAEP."
        return false;
    }
    let encrypted_key = wrapping_key.encrypt_rsa_oaep_sha1(key);
    output.set_wrapped_key(&encrypted_key);
    output.set_wrapping_key_id(wrapping_key_id);
    true
}
