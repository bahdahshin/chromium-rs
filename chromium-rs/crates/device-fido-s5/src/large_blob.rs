// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/large_blob.h` and `device/fido/large_blob.cc`: the large blob
//! extension and the `authenticatorLargeBlobs` command. This covers the
//! requests and responses of the command, the encrypted large blob data, and
//! the chunked reading and writing of the large blob array.

use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{ArrayValue, MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes;
use crypto_s2::aead::{open, seal, AeadLibrary, Algorithm};
use device_fido_s1::fido_constants::{
    CtapRequestCommand, PinUvAuthProtocol, LARGE_BLOB_KEY_LENGTH,
};
use device_fido_s3::pin::{PinEnvironment, TokenResponse, PIN_UV_AUTH_TOKEN_SAFETY_PADDING};
use third_party_api::crypto::SecureRandom;

/// `LargeBlobsRequestKey`: the map keys of a `authenticatorLargeBlobs` request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LargeBlobsRequestKey {
    Get = 0x01,
    Set = 0x02,
    Offset = 0x03,
    Length = 0x04,
    PinUvAuthParam = 0x05,
    PinUvAuthProtocol = 0x06,
}

/// `LargeBlobsResponseKey`: the map keys of a `authenticatorLargeBlobs`
/// response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LargeBlobsResponseKey {
    Config = 0x01,
}

/// `LargeBlobDataKeys`: the map keys of the large-blob map structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LargeBlobDataKeys {
    Ciphertext = 0x01,
    Nonce = 0x02,
    OrigSize = 0x03,
}

/// `LargeBlobKey`: the 32-byte key that encrypts a large blob.
pub type LargeBlobKey = [u8; LARGE_BLOB_KEY_LENGTH];

/// `kLargeBlobDefaultMaxFragmentLength`.
pub const LARGE_BLOB_DEFAULT_MAX_FRAGMENT_LENGTH: usize = 960;
/// `kLargeBlobReadEncodingOverhead`.
pub const LARGE_BLOB_READ_ENCODING_OVERHEAD: usize = 64;
/// `kLargeBlobArrayNonceLength`.
pub const LARGE_BLOB_ARRAY_NONCE_LENGTH: usize = 12;
/// `kMinLargeBlobSize`.
pub const MIN_LARGE_BLOB_SIZE: usize = 1024;
/// `kLargeBlobPinPrefix`.
pub const LARGE_BLOB_PIN_PREFIX: [u8; 2] = [0x0c, 0x00];

/// The number of bytes the large blob validation hash is truncated to.
const TRUNCATED_HASH_BYTES: usize = 16;
/// `kLargeBlobADPrefix`.
const LARGE_BLOB_AD_PREFIX: [u8; 4] = *b"blob";
/// `kAssociatedDataLength`: the prefix and the 8-byte little-endian size.
const ASSOCIATED_DATA_LENGTH: usize = LARGE_BLOB_AD_PREFIX.len() + 8;

/// `GenerateLargeBlobAdditionalData`.
fn generate_large_blob_additional_data(size: u64) -> [u8; ASSOCIATED_DATA_LENGTH] {
    let mut additional_data = [0u8; ASSOCIATED_DATA_LENGTH];
    additional_data[..LARGE_BLOB_AD_PREFIX.len()].copy_from_slice(&LARGE_BLOB_AD_PREFIX);
    additional_data[LARGE_BLOB_AD_PREFIX.len()..].copy_from_slice(&size.to_le_bytes());
    additional_data
}

/// `device::LargeBlob`: a complete but still compressed large blob.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlob {
    /// The DEFLATEd large blob bytes.
    pub compressed_data: Vec<u8>,
    /// Uncompressed, original size of the large blob.
    pub original_size: u64,
}

impl LargeBlob {
    /// `LargeBlob(std::vector<uint8_t> compressed_data, uint64_t original_size)`.
    pub fn new(compressed_data: Vec<u8>, original_size: u64) -> Self {
        LargeBlob {
            compressed_data,
            original_size,
        }
    }
}

/// `device::LargeBlobArrayFragment`: a part of the serialized large blob array.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlobArrayFragment {
    pub bytes: Vec<u8>,
    pub offset: usize,
}

impl LargeBlobArrayFragment {
    /// `LargeBlobArrayFragment(std::vector<uint8_t> bytes, size_t offset)`.
    pub fn new(bytes: Vec<u8>, offset: usize) -> Self {
        LargeBlobArrayFragment { bytes, offset }
    }
}

/// `VerifyLargeBlobArrayIntegrity`: true if the last 16 bytes of
/// `large_blob_array` are the first 16 bytes of the SHA-256 of the rest. An
/// array with no bytes before its 16-byte trailer fails.
pub fn verify_large_blob_array_integrity(
    primitives: &dyn Primitives,
    large_blob_array: &[u8],
) -> bool {
    if large_blob_array.len() <= TRUNCATED_HASH_BYTES {
        return false;
    }
    let trail_offset = large_blob_array.len() - TRUNCATED_HASH_BYTES;
    let large_blob_hash = sha256(primitives, &large_blob_array[..trail_offset]);
    let large_blob_trail = &large_blob_array[trail_offset..];
    large_blob_hash[..TRUNCATED_HASH_BYTES] == *large_blob_trail
}

/// `device::LargeBlobsRequest`: a `authenticatorLargeBlobs` request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlobsRequest {
    get: Option<i64>,
    set: Option<Vec<u8>>,
    offset: i64,
    length: Option<i64>,
    pin_uv_auth_param: Option<Vec<u8>>,
    pin_uv_auth_protocol: Option<PinUvAuthProtocol>,
}

impl LargeBlobsRequest {
    /// `LargeBlobsRequest::ForRead(bytes, offset)`.
    pub fn for_read(bytes: usize, offset: usize) -> Self {
        debug_assert!(bytes > 0, "DCHECK_GT(bytes, 0u)");
        LargeBlobsRequest {
            get: Some(bytes as i64),
            offset: offset as i64,
            ..LargeBlobsRequest::default()
        }
    }

    /// `LargeBlobsRequest::ForWrite(fragment, length)`. The length is sent
    /// only with the first fragment, at offset 0.
    pub fn for_write(fragment: LargeBlobArrayFragment, length: usize) -> Self {
        let mut request = LargeBlobsRequest::default();
        if fragment.offset == 0 {
            request.length = Some(length as i64);
        }
        request.offset = fragment.offset as i64;
        request.set = Some(fragment.bytes);
        request
    }

    /// `LargeBlobsRequest::SetPinParam`: signs the write request with the PIN
    /// token. The signed data is the safety padding, the prefix, the offset as
    /// 32-bit little-endian, and the SHA-256 of the data being written.
    ///
    /// # Panics
    ///
    /// Panics if the request is not a write request.
    pub fn set_pin_param<K>(
        &mut self,
        env: &dyn PinEnvironment<K>,
        pin_uv_auth_token: &TokenResponse,
    ) {
        let Some(set) = self.set.as_deref() else {
            panic!("SetPinParam should only be used for write requests");
        };
        let mut pin_auth = Vec::with_capacity(
            PIN_UV_AUTH_TOKEN_SAFETY_PADDING.len() + LARGE_BLOB_PIN_PREFIX.len() + 4 + 32,
        );
        pin_auth.extend_from_slice(&PIN_UV_AUTH_TOKEN_SAFETY_PADDING);
        pin_auth.extend_from_slice(&LARGE_BLOB_PIN_PREFIX);
        // The C++ offset is an int64_t, narrowed to the uint32_t of
        // U32ToLittleEndian.
        pin_auth.extend_from_slice(&(self.offset as u32).to_le_bytes());
        let set_hash = sha256(env.primitives(), set);
        pin_auth.extend_from_slice(&set_hash);
        let (protocol, param) = pin_uv_auth_token.pin_auth(env, &pin_auth);
        self.pin_uv_auth_protocol = Some(protocol);
        self.pin_uv_auth_param = Some(param);
    }
}

/// `AsCTAPRequestValuePair`: the command and the CBOR map of a large blob
/// request.
pub fn as_ctap_request_value_pair(
    request: &LargeBlobsRequest,
) -> (CtapRequestCommand, Option<Value>) {
    let mut map = MapValue::new();
    if let Some(get) = request.get {
        map.insert(
            Value::from(LargeBlobsRequestKey::Get as i32),
            Value::from(get),
        );
    }
    if let Some(set) = &request.set {
        map.insert(
            Value::from(LargeBlobsRequestKey::Set as i32),
            Value::from(set.as_slice()),
        );
    }
    map.insert(
        Value::from(LargeBlobsRequestKey::Offset as i32),
        Value::from(request.offset),
    );
    if let Some(length) = request.length {
        map.insert(
            Value::from(LargeBlobsRequestKey::Length as i32),
            Value::from(length),
        );
    }
    if let Some(param) = &request.pin_uv_auth_param {
        map.insert(
            Value::from(LargeBlobsRequestKey::PinUvAuthParam as i32),
            Value::from(param.as_slice()),
        );
    }
    if let Some(protocol) = request.pin_uv_auth_protocol {
        map.insert(
            Value::from(LargeBlobsRequestKey::PinUvAuthProtocol as i32),
            Value::from(protocol as i64),
        );
    }
    (
        CtapRequestCommand::AuthenticatorLargeBlobs,
        Some(Value::Map(map)),
    )
}

/// `device::LargeBlobsResponse`: the response to a `authenticatorLargeBlobs`
/// request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlobsResponse {
    config: Option<Vec<u8>>,
}

impl LargeBlobsResponse {
    /// `LargeBlobsResponse::ParseForRead`. The response must be a map with a
    /// byte string `config`, which may not be longer than `bytes_to_read`.
    pub fn parse_for_read(
        bytes_to_read: usize,
        cbor_response: Option<&Value>,
    ) -> Option<LargeBlobsResponse> {
        let Some(Value::Map(map)) = cbor_response else {
            return None;
        };
        let config = match map.get(&Value::from(LargeBlobsResponseKey::Config as i32)) {
            Some(Value::ByteString(config)) => config,
            _ => return None,
        };
        if config.len() > bytes_to_read {
            return None;
        }
        Some(LargeBlobsResponse {
            config: Some(config.clone()),
        })
    }

    /// `LargeBlobsResponse::ParseForWrite`. A write response has no content.
    pub fn parse_for_write(cbor_response: Option<&Value>) -> Option<LargeBlobsResponse> {
        // For writing, we expect an empty response.
        if cbor_response.is_some() {
            return None;
        }
        Some(LargeBlobsResponse::default())
    }

    /// `config()`: the config bytes, if the response had any.
    pub fn config(&self) -> Option<Vec<u8>> {
        self.config.clone()
    }
}

/// `device::LargeBlobData`: the encrypted form of a large blob, as stored in
/// the large blob array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LargeBlobData {
    ciphertext: Vec<u8>,
    nonce: [u8; LARGE_BLOB_ARRAY_NONCE_LENGTH],
    orig_size: i64,
}

impl LargeBlobData {
    /// `LargeBlobData::Parse`. The map needs a byte string `ciphertext`, a
    /// 12-byte byte string `nonce`, and an unsigned `origSize`.
    pub fn parse(value: &Value) -> Option<LargeBlobData> {
        let Value::Map(map) = value else {
            return None;
        };
        let Some(Value::ByteString(ciphertext)) =
            map.get(&Value::from(LargeBlobDataKeys::Ciphertext as i32))
        else {
            return None;
        };
        let Some(Value::ByteString(nonce)) = map.get(&Value::from(LargeBlobDataKeys::Nonce as i32))
        else {
            return None;
        };
        let nonce: [u8; LARGE_BLOB_ARRAY_NONCE_LENGTH] = nonce.as_slice().try_into().ok()?;
        let orig_size = map.get(&Value::from(LargeBlobDataKeys::OrigSize as i32))?;
        if !orig_size.is_unsigned() {
            return None;
        }
        Some(LargeBlobData {
            ciphertext: ciphertext.clone(),
            nonce,
            orig_size: orig_size.get_unsigned(),
        })
    }

    /// `LargeBlobData(LargeBlobKey key, LargeBlob large_blob)`: encrypts the
    /// compressed data with AES-256-GCM under a new random nonce. The original
    /// size is authenticated as associated data.
    pub fn encrypt<L: AeadLibrary>(
        aead: &L,
        rng: &dyn SecureRandom,
        key: LargeBlobKey,
        large_blob: LargeBlob,
    ) -> LargeBlobData {
        let mut nonce = [0u8; LARGE_BLOB_ARRAY_NONCE_LENGTH];
        rand_bytes(rng, &mut nonce);
        let orig_size = large_blob.original_size as i64;
        let ciphertext = seal(
            aead,
            Algorithm::Aes256Gcm,
            &key,
            &large_blob.compressed_data,
            &nonce,
            &generate_large_blob_additional_data(large_blob.original_size),
        );
        LargeBlobData {
            ciphertext,
            nonce,
            orig_size,
        }
    }

    /// `LargeBlobData::Decrypt`. Returns `None` if the key does not open the
    /// ciphertext.
    pub fn decrypt<L: AeadLibrary>(&self, aead: &L, key: LargeBlobKey) -> Option<LargeBlob> {
        let compressed_data = open(
            aead,
            Algorithm::Aes256Gcm,
            &key,
            &self.ciphertext,
            &self.nonce,
            &generate_large_blob_additional_data(self.orig_size as u64),
        )?;
        Some(LargeBlob::new(compressed_data, self.orig_size as u64))
    }

    /// `LargeBlobData::AsCBOR`.
    pub fn as_cbor(&self) -> Value {
        let mut map = MapValue::new();
        map.insert(
            Value::from(LargeBlobDataKeys::Ciphertext as i32),
            Value::from(self.ciphertext.as_slice()),
        );
        map.insert(
            Value::from(LargeBlobDataKeys::Nonce as i32),
            Value::from(self.nonce.as_slice()),
        );
        map.insert(
            Value::from(LargeBlobDataKeys::OrigSize as i32),
            Value::from(self.orig_size),
        );
        Value::Map(map)
    }
}

/// `device::LargeBlobArrayReader`: assembles the chunks of a large blob array
/// that is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlobArrayReader {
    bytes: Vec<u8>,
}

impl LargeBlobArrayReader {
    /// `LargeBlobArrayReader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Append`: adds a fragment to the large blob array.
    pub fn append(&mut self, fragment: &[u8]) {
        self.bytes.extend_from_slice(fragment);
    }

    /// `Materialize`: verifies the integrity of the array, then parses the CBOR
    /// array before the 16-byte trailer. Returns `None` if the integrity check
    /// fails, or if the content is not a CBOR array.
    pub fn materialize(&self, primitives: &dyn Primitives) -> Option<ArrayValue> {
        if !verify_large_blob_array_integrity(primitives, &self.bytes) {
            return None;
        }
        let cbor_bytes = &self.bytes[..self.bytes.len() - TRUNCATED_HASH_BYTES];
        let cbor = Reader::read(cbor_bytes, None, CBOR_MAX_DEPTH)?;
        let Value::Array(array) = cbor else {
            return None;
        };
        Some(array)
    }

    /// `size()`: the current size of the array fragments.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }
}

/// `device::LargeBlobArrayWriter`: divides a serialized large blob array into
/// chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LargeBlobArrayWriter {
    bytes: Vec<u8>,
    offset: usize,
}

impl LargeBlobArrayWriter {
    /// `LargeBlobArrayWriter(large_blob_array)`: serializes the array and
    /// appends the 16-byte truncated SHA-256 of the serialization.
    ///
    /// # Panics
    ///
    /// Panics if the array does not encode.
    pub fn new(primitives: &dyn Primitives, large_blob_array: &ArrayValue) -> Self {
        let mut bytes = Writer::write(ValueView::from(large_blob_array), DEFAULT_MAX_NESTING_DEPTH)
            .unwrap_or_else(|| panic!("the large blob array does not encode"));
        let large_blob_hash = sha256(primitives, &bytes);
        bytes.extend_from_slice(&large_blob_hash[..TRUNCATED_HASH_BYTES]);
        debug_assert!(verify_large_blob_array_integrity(primitives, &bytes));
        LargeBlobArrayWriter { bytes, offset: 0 }
    }

    /// `Pop(length)`: extracts a fragment of at most `length` bytes. Can only
    /// be called if `has_remaining_fragments()` is true.
    ///
    /// # Panics
    ///
    /// Panics if there are no remaining fragments (`CHECK` in C++).
    pub fn pop(&mut self, length: usize) -> LargeBlobArrayFragment {
        assert!(self.has_remaining_fragments());
        let length = length.min(self.bytes.len() - self.offset);
        let fragment = LargeBlobArrayFragment::new(
            self.bytes[self.offset..self.offset + length].to_vec(),
            self.offset,
        );
        self.offset += length;
        fragment
    }

    /// `size()`: the current size of the array fragments.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// `has_remaining_fragments()`: true if there are fragments still to be
    /// written.
    pub fn has_remaining_fragments(&self) -> bool {
        self.offset < self.size()
    }

    /// `set_bytes_for_testing`.
    pub fn set_bytes_for_testing(&mut self, bytes: Vec<u8>) {
        self.bytes = bytes;
    }
}
