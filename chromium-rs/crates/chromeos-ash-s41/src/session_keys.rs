// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/session_keys.h` and `.cc`.

use crypto_s1::hash::HashKind;
use crypto_s1::kdf::hkdf_array;
use crypto_s1::primitives::Primitives;

/// The salt used to compute the derived keys. SHA256 of "D2D".
const SALT: [u8; 32] = [
    0x82, 0xAA, 0x55, 0xA0, 0xD3, 0x97, 0xF8, 0x83, 0x46, 0xCA, 0x1C, 0xEE, 0x8D, 0x39, 0x09, 0xB9,
    0x5F, 0x13, 0xFA, 0x7D, 0xEB, 0x1D, 0x4A, 0xB3, 0x83, 0x76, 0xB8, 0x25, 0x6D, 0xA8, 0x55, 0x10,
];

/// The number of bytes in the derived keys.
const KEY_SIZE: usize = 32;

/// String used in the derivation of the initiator encoding key.
const INITIATOR_PURPOSE: &[u8] = b"initiator";

/// String used in the derivation of the responder encoding key.
const RESPONDER_PURPOSE: &[u8] = b"responder";

/// `secure_channel::SessionKeys`: the secure channel session keys. The
/// initiator encodes with [`SessionKeys::initiator_encode_key`] and the
/// responder with [`SessionKeys::responder_encode_key`]. Decryption is the
/// reverse.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionKeys {
    /// The initiator encoding key.
    initiator_encode_key: Vec<u8>,
    /// The responder encoding key.
    responder_encode_key: Vec<u8>,
}

impl SessionKeys {
    /// `SessionKeys(const std::string& session_symmetric_key)`: derives both
    /// keys from `session_symmetric_key` with HKDF-SHA256. The C++ uses
    /// `crypto::kdf`, which is the `primitives` here.
    pub fn new(primitives: &dyn Primitives, session_symmetric_key: &[u8]) -> Self {
        let initiator_encode_key = hkdf_array::<KEY_SIZE>(
            primitives,
            HashKind::Sha256,
            session_symmetric_key,
            &SALT,
            INITIATOR_PURPOSE,
        );
        let responder_encode_key = hkdf_array::<KEY_SIZE>(
            primitives,
            HashKind::Sha256,
            session_symmetric_key,
            &SALT,
            RESPONDER_PURPOSE,
        );
        Self {
            initiator_encode_key: initiator_encode_key.to_vec(),
            responder_encode_key: responder_encode_key.to_vec(),
        }
    }

    /// `initiator_encode_key()`.
    pub fn initiator_encode_key(&self) -> Vec<u8> {
        self.initiator_encode_key.clone()
    }

    /// `responder_encode_key()`.
    pub fn responder_encode_key(&self) -> Vec<u8> {
        self.responder_encode_key.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    /// Decodes a hex string of the test values.
    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap_or(0))
            .collect()
    }

    // Values generated using the Android implementation.
    const SESSION_KEY_HEX: &str =
        "f611126a04302551ac1e8ed512952ee287a1d2561e2a2c72e7bf1ebe4bdc74ce";
    const INITIATOR_KEY_HEX: &str =
        "787ec48783f0a1f9fb9c5bc0230c2e7f45b8783acf8c9bd1c63242df9da31999";
    const RESPONDER_KEY_HEX: &str =
        "a366ec1f9cf327b69c341211216545cc302379078229eae78b43d60c110a6fba";

    #[test]
    fn generate_keys() {
        let session_key = hex(SESSION_KEY_HEX);
        let session_keys = SessionKeys::new(&ReferencePrimitives, &session_key);
        assert_eq!(hex(INITIATOR_KEY_HEX), session_keys.initiator_encode_key());
        assert_eq!(hex(RESPONDER_KEY_HEX), session_keys.responder_encode_key());
    }

    #[test]
    fn default_has_empty_keys() {
        let session_keys = SessionKeys::default();
        assert!(session_keys.initiator_encode_key().is_empty());
        assert!(session_keys.responder_encode_key().is_empty());
    }
}
