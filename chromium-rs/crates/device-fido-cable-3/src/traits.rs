// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the handshake that come from outside this slice. The caller
//! supplies them as traits, and tests supply fakes. Nothing here implements
//! cryptography or CBOR.

use std::collections::BTreeMap;

/// Hashes, ciphers and P-256 operations, from BoringSSL and `crypto::aead` in
/// the C++. The implementation must match those functions exactly.
pub trait Crypto {
    /// An `EC_KEY` on P-256: a private key with its public point.
    type Key;
    /// An `EC_POINT` on P-256.
    type Point;

    /// `SHA256`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
    /// `HMAC(EVP_sha256(), ...)`.
    fn hmac_sha256(&self, key: &[u8], data: &[u8]) -> [u8; 32];
    /// `HKDF(out, out.len(), EVP_sha256(), secret, salt, info)`. Fills `out`.
    fn hkdf_sha256(&self, out: &mut [u8], secret: &[u8], salt: &[u8], info: &[u8]);
    /// `AES_encrypt` with a 256-bit key, on one block.
    fn aes256_encrypt_block(&self, key: &[u8; 32], block: &[u8; 16]) -> [u8; 16];
    /// `AES_decrypt` with a 256-bit key, on one block.
    fn aes256_decrypt_block(&self, key: &[u8; 32], block: &[u8; 16]) -> [u8; 16];
    /// `crypto::aead::Seal(AES_256_GCM, key, plaintext, nonce, {})`, with no
    /// additional data.
    fn aes256_gcm_seal(&self, key: &[u8; 32], nonce: &[u8; 12], plaintext: &[u8]) -> Vec<u8>;
    /// `crypto::aead::Open(AES_256_GCM, key, ciphertext, nonce, {})`. `None`
    /// if authentication fails.
    fn aes256_gcm_open(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        ciphertext: &[u8],
    ) -> Option<Vec<u8>>;
    /// `ECKeyFromSeed`: `EC_KEY_derive_from_secret` on P-256. `None` on failure.
    fn p256_key_from_seed(&self, seed: &[u8; 32]) -> Option<Self::Key>;
    /// `EC_KEY_generate_key` on P-256. `None` on failure.
    fn p256_generate_key(&self) -> Option<Self::Key>;
    /// The uncompressed X9.62 public key of `key`.
    fn p256_public_uncompressed(&self, key: &Self::Key) -> [u8; 65];
    /// The compressed X9.62 public key of `key`.
    fn p256_public_compressed(&self, key: &Self::Key) -> [u8; 33];
    /// `EC_POINT_oct2point`. Accepts a 33-byte compressed or a 65-byte
    /// uncompressed point. `None` if the bytes are not a point on the curve.
    fn p256_point_from_x962(&self, bytes: &[u8]) -> Option<Self::Point>;
    /// `EC_POINT_point2oct` with the uncompressed form.
    fn p256_point_to_uncompressed(&self, point: &Self::Point) -> [u8; 65];
    /// `ECDH_compute_key`, with a 32-byte result. `None` on failure.
    fn p256_ecdh(&self, peer: &Self::Point, key: &Self::Key) -> Option<[u8; 32]>;
}

/// The three Noise patterns that the handshake uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseHandshakeType {
    /// `kKNpsk0`.
    KNpsk0,
    /// `kNKpsk0`.
    NKpsk0,
    /// `kNK`.
    NK,
}

/// The `Noise` class from `noise.h`, which is not in this slice. Methods
/// follow the Noise specification, as the C++ does. `MixHashPoint` is
/// `mix_hash` of the uncompressed point, and the handshake makes that call.
pub trait NoiseState {
    /// The default constructor.
    fn new() -> Self;
    /// `Init`. Must be called before the other methods.
    fn init(&mut self, handshake: NoiseHandshakeType);
    fn mix_hash(&mut self, data: &[u8]);
    fn mix_key(&mut self, ikm: &[u8]);
    fn mix_key_and_hash(&mut self, ikm: &[u8]);
    /// `EncryptAndHash`. The C++ cannot fail here, so this cannot either.
    fn encrypt_and_hash(&mut self, plaintext: &[u8]) -> Vec<u8>;
    /// `DecryptAndHash`. `None` if authentication fails.
    fn decrypt_and_hash(&mut self, ciphertext: &[u8]) -> Option<Vec<u8>>;
    fn handshake_hash(&self) -> [u8; 32];
    /// `traffic_keys()`, in the order the C++ returns them.
    fn traffic_keys(&self) -> ([u8; 32], [u8; 32]);
}

/// A CBOR data item, as far as this slice reads and writes it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CborValue {
    Integer(i64),
    ByteString(Vec<u8>),
    TextString(String),
    Bool(bool),
    Map(MapValue),
}

/// `cbor::Value::MapValue`.
pub type MapValue = BTreeMap<CborValue, CborValue>;

impl CborValue {
    pub fn is_map(&self) -> bool {
        matches!(self, CborValue::Map(_))
    }
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            CborValue::Integer(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            CborValue::Bool(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_byte_string(&self) -> Option<&[u8]> {
        match self {
            CborValue::ByteString(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_text(&self) -> Option<&str> {
        match self {
            CborValue::TextString(v) => Some(v),
            _ => None,
        }
    }
}

/// `cbor::Reader::Read` and `cbor::Writer::Write`. `read` must reject trailing
/// bytes and duplicate map keys, as `components/cbor` does.
pub trait CborCodec {
    fn read(&self, bytes: &[u8]) -> Option<CborValue>;
    fn write(&self, value: &CborValue) -> Option<Vec<u8>>;
}
