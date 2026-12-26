// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parsing and marshalling of DER keys, such as `EVP_PKEY` in BoringSSL.

/// Parses and writes keys. The key type is `EVP_PKEY` in C++.
pub trait KeyCodec {
    type Key;
    /// Parses a public key from the front of `input` and moves `input` past it,
    /// as `EVP_parse_public_key` does with a `CBS`. Returns `None` on error.
    fn parse_public_key(&self, input: &mut &[u8]) -> Option<Self::Key>;
    /// As [`KeyCodec::parse_public_key`], for a private key.
    fn parse_private_key(&self, input: &mut &[u8]) -> Option<Self::Key>;
    /// `EVP_marshal_public_key`. Returns `None` on error.
    fn marshal_public_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_marshal_private_key`. Returns `None` on error.
    fn marshal_private_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
}

/// `crypto::evp::PublicKeyFromBytes`. Returns `None` if the bytes are not exactly
/// one public key.
#[must_use]
pub fn public_key_from_bytes<C: KeyCodec>(codec: &C, bytes: &[u8]) -> Option<C::Key> {
    let mut cbs = bytes;
    let key = codec.parse_public_key(&mut cbs);
    if !cbs.is_empty() {
        return None;
    }
    key
}

/// `crypto::evp::PrivateKeyFromBytes`. Returns `None` if the bytes are not exactly
/// one private key.
#[must_use]
pub fn private_key_from_bytes<C: KeyCodec>(codec: &C, bytes: &[u8]) -> Option<C::Key> {
    let mut cbs = bytes;
    let key = codec.parse_private_key(&mut cbs);
    if !cbs.is_empty() {
        return None;
    }
    key
}

/// `crypto::evp::PublicKeyToBytes`.
///
/// # Panics
///
/// Panics if the key cannot be written.
#[must_use]
pub fn public_key_to_bytes<C: KeyCodec>(codec: &C, key: &C::Key) -> Vec<u8> {
    let Some(bytes) = codec.marshal_public_key(key) else {
        panic!("EVP_marshal_public_key failed");
    };
    bytes
}

/// `crypto::evp::PrivateKeyToBytes`.
///
/// # Panics
///
/// Panics if the key cannot be written.
#[must_use]
pub fn private_key_to_bytes<C: KeyCodec>(codec: &C, key: &C::Key) -> Vec<u8> {
    let Some(bytes) = codec.marshal_private_key(key) else {
        panic!("EVP_marshal_private_key failed");
    };
    bytes
}
