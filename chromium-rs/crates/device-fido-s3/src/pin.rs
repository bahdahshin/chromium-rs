// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/pin.h` and `device/fido/pin.cc`: the PIN and user verification
//! requests and responses of the CTAP2 `authenticatorClientPIN` command.
//!
//! The C++ code takes the protocol implementations from `ProtocolVersion()`,
//! and the SHA-256 from `crypto::SHA256`. Here both come from a
//! [`PinEnvironment`] that the caller passes in. The keys are `K`, the key
//! type of [`crypto_s2::keypair`], and the key library is passed to the
//! functions that parse or marshal points.
//!
//! Strings: the C++ PIN and RP ID are `std::string`, which may hold any bytes.
//! Here a PIN is `&[u8]`, and an RP ID is a `String`, since a CBOR text string
//! is built from it.
//!
//! `base::Value` maps: `MapValue::insert` does not overwrite an existing key,
//! like `std::map::emplace`.

use chromium_base::strings::is_string_utf8;
use components_cbor_s1::values::{MapValue, Value};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;
use crypto_s2::keypair::{KeyLibrary, PublicKey};
use device_fido_s1::fido_constants::{
    CtapRequestCommand, PinUvAuthProtocol, MIN_PIN_LENGTH, P256_X962_LENGTH,
};

use crate::pin_internal::{ProtocolVersions, RequestKey, ResponseKey, Subcommand};

/// `AES_BLOCK_SIZE` of BoringSSL's `openssl/aes.h`. It is not in the source
/// tree, so it was not compared with it.
pub const AES_BLOCK_SIZE: usize = 16;

/// `SHA256_DIGEST_LENGTH` of BoringSSL's `openssl/sha.h`. It is not in the
/// source tree, so it was not compared with it.
pub const SHA256_DIGEST_LENGTH: usize = 32;

/// `pin::PINEntryReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinEntryReason {
    Set,
    Change,
    Challenge,
}

/// `pin::PINEntryError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinEntryError {
    NoError,
    InternalUvLocked,
    WrongPin,
    TooShort,
    InvalidCharacters,
    SameAsCurrentPin,
}

/// `pin::Permissions`: the bits of the permissions of a pinUvAuthToken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Permissions {
    MakeCredential = 0x01,
    GetAssertion = 0x02,
    CredentialManagement = 0x04,
    BioEnrollment = 0x08,
    LargeBlobWrite = 0x10,
}

/// `pin::kPinUvAuthTokenSafetyPadding`.
pub const PIN_UV_AUTH_TOKEN_SAFETY_PADDING: [u8; 32] = [0xff; 32];

/// `pin::kMinBytes`.
pub const MIN_BYTES: usize = 4;
/// `pin::kMaxBytes`: the longest PIN, in bytes.
pub const MAX_BYTES: usize = 63;

/// The environment that the requests need: the protocol implementations, and
/// SHA-256. C++ takes these from `ProtocolVersion()` and `crypto::SHA256()`.
pub trait PinEnvironment<K>: ProtocolVersions<K> {
    /// The primitives that compute SHA-256.
    fn primitives(&self) -> &dyn Primitives;
}

/// `pin::PinRetriesRequest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinRetriesRequest {
    pub protocol: PinUvAuthProtocol,
}

/// `pin::UvRetriesRequest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvRetriesRequest {
    pub protocol: PinUvAuthProtocol,
}

/// `pin::RetriesResponse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetriesResponse {
    pub retries: i32,
}

/// `pin::KeyAgreementRequest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyAgreementRequest {
    pub protocol: PinUvAuthProtocol,
}

/// `pin::KeyAgreementResponse`.
pub struct KeyAgreementResponse<K> {
    pub key: PublicKey<K>,
}

impl<K: Clone> Clone for KeyAgreementResponse<K> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
        }
    }
}

/// `pin::SetRequest`: sets the first PIN.
pub struct SetRequest<K> {
    protocol: PinUvAuthProtocol,
    peer_key: KeyAgreementResponse<K>,
    pin: [u8; MAX_BYTES + 1],
}

/// `pin::ChangeRequest`: changes the PIN.
pub struct ChangeRequest<K> {
    protocol: PinUvAuthProtocol,
    peer_key: KeyAgreementResponse<K>,
    old_pin_hash: [u8; 16],
    new_pin: [u8; MAX_BYTES + 1],
}

/// `pin::EmptyResponse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyResponse;

/// `pin::ResetRequest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetRequest;

/// `pin::ResetResponse`.
pub type ResetResponse = EmptyResponse;

/// `pin::TokenRequest`: the parts that every pinUvAuthToken request has in
/// common. The C++ class has protected members, which the derived requests
/// use here as public fields of the same module.
pub struct TokenRequest<K> {
    pub(crate) protocol: PinUvAuthProtocol,
    pub(crate) shared_key: Vec<u8>,
    pub(crate) public_key: [u8; P256_X962_LENGTH],
    _key: std::marker::PhantomData<K>,
}

/// `pin::PinTokenRequest`.
pub struct PinTokenRequest<K> {
    pub(crate) base: TokenRequest<K>,
    pub(crate) pin_hash: [u8; 16],
}

/// `pin::PinTokenWithPermissionsRequest`.
pub struct PinTokenWithPermissionsRequest<K> {
    pub(crate) base: PinTokenRequest<K>,
    pub(crate) permissions: u8,
    pub(crate) rp_id: Option<String>,
}

/// `pin::UvTokenRequest`.
pub struct UvTokenRequest<K> {
    pub(crate) base: TokenRequest<K>,
    pub(crate) rp_id: Option<String>,
    pub(crate) permissions: u8,
}

/// `pin::HMACSecretRequest`: the `hmac-secret` extension's salts, encrypted.
pub struct HmacSecretRequest<K> {
    protocol: PinUvAuthProtocol,
    have_two_salts: bool,
    shared_key: Vec<u8>,
    _key: std::marker::PhantomData<K>,
    /// `public_key_x962`.
    pub public_key_x962: [u8; P256_X962_LENGTH],
    /// `encrypted_salts`.
    pub encrypted_salts: Vec<u8>,
    /// `salts_auth`.
    pub salts_auth: Vec<u8>,
}

/// `pin::TokenResponse`: a decrypted pinUvAuthToken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenResponse {
    protocol: PinUvAuthProtocol,
    token: Vec<u8>,
}

/// `pin::AsCTAPRequestValuePair()`: the overloads, as one trait. Each request
/// gives the command, and its CBOR map when it has one.
pub trait AsCtapRequestValuePair<K> {
    /// `AsCTAPRequestValuePair(request)`.
    fn as_ctap_request_value_pair(
        &self,
        env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>);
}

/// `pin::ValidatePIN()` for a PIN given as bytes. `current_pin` is the PIN
/// that is in use, if any.
pub fn validate_pin(pin: &[u8], min_pin_length: u32, current_pin: Option<&[u8]>) -> PinEntryError {
    if (pin.len() as u64) < u64::from(min_pin_length) {
        return PinEntryError::TooShort;
    }
    if pin.len() > MAX_BYTES || pin.last() == Some(&0) || !is_string_utf8(pin) {
        return PinEntryError::InvalidCharacters;
    }
    if !has_at_least_four_codepoints(pin) {
        return PinEntryError::TooShort;
    }
    if current_pin == Some(pin) {
        return PinEntryError::SameAsCurrentPin;
    }
    PinEntryError::NoError
}

/// `pin::ValidatePIN()` for a PIN given as UTF-16. A string that is not valid
/// UTF-16 is `InvalidCharacters`, as the C++ `UTF16ToUTF8` fails.
pub fn validate_pin_utf16(
    pin16: &[u16],
    min_pin_length: u32,
    current_pin: Option<&[u8]>,
) -> PinEntryError {
    match String::from_utf16(pin16) {
        Ok(pin) => validate_pin(pin.as_bytes(), min_pin_length, current_pin),
        Err(_) => PinEntryError::InvalidCharacters,
    }
}

/// `HasAtLeastFourCodepoints()`. The PIN is valid UTF-8 when this is called.
fn has_at_least_four_codepoints(pin: &[u8]) -> bool {
    std::str::from_utf8(pin).is_ok_and(|text| text.chars().count() >= 4)
}

/// `EncodePINCommand()`. `add_additional` adds the other keys of the map.
fn encode_pin_command(
    protocol_version: PinUvAuthProtocol,
    subcommand: Subcommand,
    add_additional: impl FnOnce(&mut MapValue),
) -> (CtapRequestCommand, Option<Value>) {
    let mut map = MapValue::new();
    map.insert(
        Value::Integer(RequestKey::Protocol as i64),
        Value::Integer(protocol_version as i64),
    );
    map.insert(
        Value::Integer(RequestKey::Subcommand as i64),
        Value::Integer(subcommand as i64),
    );
    add_additional(&mut map);
    (
        CtapRequestCommand::AuthenticatorClientPin,
        Some(Value::Map(map)),
    )
}

/// `PermissionsToByte()`: the bits of all the permissions.
fn permissions_to_byte(permissions: &[Permissions]) -> u8 {
    permissions
        .iter()
        .fold(0u8, |byte, flag| byte | (*flag as u8))
}

/// `ConcatSalts()`.
fn concat_salts(salt1: &[u8; 32], salt2: Option<&[u8; 32]>) -> Vec<u8> {
    match salt2 {
        None => salt1.to_vec(),
        Some(salt2) => {
            let mut salts = Vec::with_capacity(salt1.len() + salt2.len());
            salts.extend_from_slice(salt1);
            salts.extend_from_slice(salt2);
            salts
        }
    }
}

/// The map of a CBOR value, if it is a map.
fn as_map(cbor: Option<&Value>) -> Option<&MapValue> {
    match cbor? {
        Value::Map(map) => Some(map),
        _ => None,
    }
}

/// `pin::EncodeCOSEPublicKey()`: the COSE key of an uncompressed P-256 point.
pub fn encode_cose_public_key(x962: &[u8; P256_X962_LENGTH]) -> MapValue {
    let mut cose_key = MapValue::new();
    cose_key.insert(Value::Integer(1), Value::Integer(2));
    cose_key.insert(Value::Integer(3), Value::Integer(-25));
    cose_key.insert(Value::Integer(-1), Value::Integer(1));
    let [_, rest @ ..] = x962;
    let (x, y) = rest.split_at(32);
    cose_key.insert(Value::Integer(-2), Value::ByteString(x.to_vec()));
    cose_key.insert(Value::Integer(-3), Value::ByteString(y.to_vec()));
    cose_key
}

impl RetriesResponse {
    /// `RetriesResponse::ParsePinRetries()`.
    pub fn parse_pin_retries(cbor: Option<&Value>) -> Option<Self> {
        Self::parse(cbor, ResponseKey::Retries as i64)
    }

    /// `RetriesResponse::ParseUvRetries()`.
    pub fn parse_uv_retries(cbor: Option<&Value>) -> Option<Self> {
        Self::parse(cbor, ResponseKey::UvRetries as i64)
    }

    /// `RetriesResponse::Parse()`.
    fn parse(cbor: Option<&Value>, retries_key: i64) -> Option<Self> {
        let response_map = as_map(cbor)?;
        match response_map.get(&Value::Integer(retries_key)) {
            Some(Value::Integer(retries)) if *retries >= 0 => {
                // The C++ checks `retries > INT_MAX`.
                let retries = i32::try_from(*retries).ok()?;
                Some(Self { retries })
            }
            _ => None,
        }
    }
}

impl<K: Clone> KeyAgreementResponse<K> {
    /// `KeyAgreementResponse::KeyAgreementResponse()`, which is private.
    fn new(key: PublicKey<K>) -> Self {
        Self { key }
    }

    /// `KeyAgreementResponse::Parse()`.
    pub fn parse<L: KeyLibrary<Key = K>>(lib: &L, cbor: Option<&Value>) -> Option<Self> {
        let response_map = as_map(cbor)?;
        match response_map.get(&Value::Integer(ResponseKey::KeyAgreement as i64)) {
            Some(Value::Map(cose_key)) => Self::parse_from_cose(lib, cose_key),
            _ => None,
        }
    }

    /// `KeyAgreementResponse::ParseFromCOSE()`.
    pub fn parse_from_cose<L: KeyLibrary<Key = K>>(lib: &L, cose_key: &MapValue) -> Option<Self> {
        for (key, expected) in [(1, 2), (3, -25), (-1, 1)] {
            match cose_key.get(&Value::Integer(key)) {
                Some(Value::Integer(value)) if *value == expected => {}
                _ => return None,
            }
        }
        let x = match cose_key.get(&Value::Integer(-2)) {
            Some(Value::ByteString(x)) => x,
            _ => return None,
        };
        let y = match cose_key.get(&Value::Integer(-3)) {
            Some(Value::ByteString(y)) => y,
            _ => return None,
        };
        // `base::SpanWriter` writes all of a part or nothing of it.
        let mut x962 = [0u8; P256_X962_LENGTH];
        let mut written = 0;
        x962[0] = 0x04;
        written += 1;
        for part in [x, y] {
            if part.len() <= P256_X962_LENGTH - written {
                x962[written..written + part.len()].copy_from_slice(part);
                written += part.len();
            }
        }
        if written != P256_X962_LENGTH {
            return None;
        }
        PublicKey::from_ec_p256_point(lib, &x962).map(Self::new)
    }

    /// `KeyAgreementResponse::X962()`. Panics if the library cannot marshal
    /// the point to the 65 bytes of an uncompressed point, as the C++ `copy_from`
    /// CHECKs the size.
    pub fn x962<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; P256_X962_LENGTH] {
        let point = self.key.to_uncompressed_x962_point(lib);
        let mut out = [0u8; P256_X962_LENGTH];
        out.copy_from_slice(&point);
        out
    }
}

impl<K> AsCtapRequestValuePair<K> for PinRetriesRequest {
    fn as_ctap_request_value_pair(
        &self,
        _env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        encode_pin_command(self.protocol, Subcommand::GetRetries, |_| {})
    }
}

impl<K> AsCtapRequestValuePair<K> for UvRetriesRequest {
    fn as_ctap_request_value_pair(
        &self,
        _env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        encode_pin_command(self.protocol, Subcommand::GetUvRetries, |_| {})
    }
}

impl<K> AsCtapRequestValuePair<K> for KeyAgreementRequest {
    fn as_ctap_request_value_pair(
        &self,
        _env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        encode_pin_command(self.protocol, Subcommand::GetKeyAgreement, |_| {})
    }
}

impl<K> AsCtapRequestValuePair<K> for ResetRequest {
    fn as_ctap_request_value_pair(
        &self,
        _env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        (CtapRequestCommand::AuthenticatorReset, None)
    }
}

impl<K: Clone> SetRequest<K> {
    /// `SetRequest::SetRequest()`. The PIN must be valid, as the C++ DCHECKs.
    ///
    /// # Panics
    ///
    /// Panics if the PIN is longer than `MAX_BYTES`.
    pub fn new(protocol: PinUvAuthProtocol, pin: &[u8], peer_key: KeyAgreementResponse<K>) -> Self {
        debug_assert_eq!(
            validate_pin(pin, MIN_PIN_LENGTH, None),
            PinEntryError::NoError
        );
        let mut pin_buf = [0u8; MAX_BYTES + 1];
        pin_buf[..pin.len()].copy_from_slice(pin);
        Self {
            protocol,
            peer_key,
            pin: pin_buf,
        }
    }
}

impl<K: Clone> AsCtapRequestValuePair<K> for SetRequest<K> {
    fn as_ctap_request_value_pair(
        &self,
        env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        let mut shared_key = Vec::new();
        let pin_protocol = env.protocol_version(self.protocol);
        let cose_key =
            encode_cose_public_key(&pin_protocol.encapsulate(&self.peer_key, &mut shared_key));
        let encrypted_pin = pin_protocol.encrypt(&shared_key, &self.pin);
        let pin_auth = pin_protocol.authenticate(&shared_key, &encrypted_pin);
        encode_pin_command(self.protocol, Subcommand::SetPin, |map| {
            map.insert(
                Value::Integer(RequestKey::KeyAgreement as i64),
                Value::Map(cose_key),
            );
            map.insert(
                Value::Integer(RequestKey::NewPinEnc as i64),
                Value::ByteString(encrypted_pin),
            );
            map.insert(
                Value::Integer(RequestKey::PinAuth as i64),
                Value::ByteString(pin_auth),
            );
        })
    }
}

impl<K: Clone> ChangeRequest<K> {
    /// `ChangeRequest::ChangeRequest()`. The new PIN must be valid, as the C++
    /// DCHECKs.
    ///
    /// # Panics
    ///
    /// Panics if the new PIN is longer than `MAX_BYTES`.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        old_pin: &[u8],
        new_pin: &[u8],
        peer_key: KeyAgreementResponse<K>,
    ) -> Self {
        let digest = sha256_hash(env.primitives(), old_pin);
        let mut old_pin_hash = [0u8; 16];
        old_pin_hash.copy_from_slice(&digest[..16]);
        debug_assert_eq!(
            validate_pin(new_pin, MIN_PIN_LENGTH, None),
            PinEntryError::NoError
        );
        let mut new_pin_buf = [0u8; MAX_BYTES + 1];
        new_pin_buf[..new_pin.len()].copy_from_slice(new_pin);
        Self {
            protocol,
            peer_key,
            old_pin_hash,
            new_pin: new_pin_buf,
        }
    }
}

impl<K: Clone> AsCtapRequestValuePair<K> for ChangeRequest<K> {
    fn as_ctap_request_value_pair(
        &self,
        env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        let mut shared_key = Vec::new();
        let pin_protocol = env.protocol_version(self.protocol);
        let cose_key =
            encode_cose_public_key(&pin_protocol.encapsulate(&self.peer_key, &mut shared_key));
        let encrypted_pin = pin_protocol.encrypt(&shared_key, &self.new_pin);
        let old_pin_hash_enc = pin_protocol.encrypt(&shared_key, &self.old_pin_hash);
        let mut ciphertexts_concat =
            Vec::with_capacity(encrypted_pin.len() + old_pin_hash_enc.len());
        ciphertexts_concat.extend_from_slice(&encrypted_pin);
        ciphertexts_concat.extend_from_slice(&old_pin_hash_enc);
        let pin_auth = pin_protocol.authenticate(&shared_key, &ciphertexts_concat);
        encode_pin_command(self.protocol, Subcommand::ChangePin, |map| {
            map.insert(
                Value::Integer(RequestKey::KeyAgreement as i64),
                Value::Map(cose_key),
            );
            map.insert(
                Value::Integer(RequestKey::PinHashEnc as i64),
                Value::ByteString(old_pin_hash_enc),
            );
            map.insert(
                Value::Integer(RequestKey::NewPinEnc as i64),
                Value::ByteString(encrypted_pin),
            );
            map.insert(
                Value::Integer(RequestKey::PinAuth as i64),
                Value::ByteString(pin_auth),
            );
        })
    }
}

impl EmptyResponse {
    /// `EmptyResponse::Parse()`. Accepts no response, or an empty map.
    pub fn parse(cbor: Option<&Value>) -> Option<Self> {
        match cbor {
            None => Some(Self),
            Some(Value::Map(map)) if map.is_empty() => Some(Self),
            Some(_) => None,
        }
    }
}

impl<K: Clone> TokenRequest<K> {
    /// `TokenRequest::TokenRequest()`: runs the key agreement with the peer.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        peer_key: &KeyAgreementResponse<K>,
    ) -> Self {
        let mut shared_key = Vec::new();
        let public_key = env
            .protocol_version(protocol)
            .encapsulate(peer_key, &mut shared_key);
        Self {
            protocol,
            shared_key,
            public_key,
            _key: std::marker::PhantomData,
        }
    }

    /// `TokenRequest::shared_key()`.
    pub fn shared_key(&self) -> &[u8] {
        &self.shared_key
    }
}

impl<K: Clone> PinTokenRequest<K> {
    /// `PinTokenRequest::PinTokenRequest()`.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        pin: &[u8],
        peer_key: &KeyAgreementResponse<K>,
    ) -> Self {
        let base = TokenRequest::new(env, protocol, peer_key);
        let digest = sha256_hash(env.primitives(), pin);
        let mut pin_hash = [0u8; 16];
        pin_hash.copy_from_slice(&digest[..16]);
        Self { base, pin_hash }
    }
}

impl<K: Clone> AsCtapRequestValuePair<K> for PinTokenRequest<K> {
    fn as_ctap_request_value_pair(
        &self,
        env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        let encrypted_pin = env
            .protocol_version(self.base.protocol)
            .encrypt(&self.base.shared_key, &self.pin_hash);
        encode_pin_command(self.base.protocol, Subcommand::GetPinToken, |map| {
            map.insert(
                Value::Integer(RequestKey::KeyAgreement as i64),
                Value::Map(encode_cose_public_key(&self.base.public_key)),
            );
            map.insert(
                Value::Integer(RequestKey::PinHashEnc as i64),
                Value::ByteString(encrypted_pin),
            );
        })
    }
}

impl<K: Clone> PinTokenWithPermissionsRequest<K> {
    /// `PinTokenWithPermissionsRequest::PinTokenWithPermissionsRequest()`.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        pin: &[u8],
        peer_key: &KeyAgreementResponse<K>,
        permissions: &[Permissions],
        rp_id: Option<String>,
    ) -> Self {
        Self {
            base: PinTokenRequest::new(env, protocol, pin, peer_key),
            permissions: permissions_to_byte(permissions),
            rp_id,
        }
    }
}

impl<K: Clone> AsCtapRequestValuePair<K> for PinTokenWithPermissionsRequest<K> {
    fn as_ctap_request_value_pair(
        &self,
        env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        let encrypted_pin = env
            .protocol_version(self.base.base.protocol)
            .encrypt(&self.base.base.shared_key, &self.base.pin_hash);
        encode_pin_command(
            self.base.base.protocol,
            Subcommand::GetPinUvAuthTokenUsingPinWithPermissions,
            |map| {
                map.insert(
                    Value::Integer(RequestKey::KeyAgreement as i64),
                    Value::Map(encode_cose_public_key(&self.base.base.public_key)),
                );
                map.insert(
                    Value::Integer(RequestKey::PinHashEnc as i64),
                    Value::ByteString(encrypted_pin),
                );
                map.insert(
                    Value::Integer(RequestKey::Permissions as i64),
                    Value::Integer(i64::from(self.permissions)),
                );
                if let Some(rp_id) = &self.rp_id {
                    map.insert(
                        Value::Integer(RequestKey::PermissionsRpId as i64),
                        Value::String(rp_id.clone()),
                    );
                }
            },
        )
    }
}

impl<K: Clone> UvTokenRequest<K> {
    /// `UvTokenRequest::UvTokenRequest()`.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        peer_key: &KeyAgreementResponse<K>,
        rp_id: Option<String>,
        permissions: &[Permissions],
    ) -> Self {
        Self {
            base: TokenRequest::new(env, protocol, peer_key),
            rp_id,
            permissions: permissions_to_byte(permissions),
        }
    }
}

impl<K: Clone> AsCtapRequestValuePair<K> for UvTokenRequest<K> {
    fn as_ctap_request_value_pair(
        &self,
        _env: &dyn PinEnvironment<K>,
    ) -> (CtapRequestCommand, Option<Value>) {
        encode_pin_command(self.base.protocol, Subcommand::GetUvToken, |map| {
            map.insert(
                Value::Integer(RequestKey::KeyAgreement as i64),
                Value::Map(encode_cose_public_key(&self.base.public_key)),
            );
            map.insert(
                Value::Integer(RequestKey::Permissions as i64),
                Value::Integer(i64::from(self.permissions)),
            );
            if let Some(rp_id) = &self.rp_id {
                map.insert(
                    Value::Integer(RequestKey::PermissionsRpId as i64),
                    Value::String(rp_id.clone()),
                );
            }
        })
    }
}

impl<K: Clone> HmacSecretRequest<K> {
    /// `HMACSecretRequest::HMACSecretRequest()`.
    pub fn new(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        peer_key: &KeyAgreementResponse<K>,
        salt1: &[u8; 32],
        salt2: Option<&[u8; 32]>,
    ) -> Self {
        let pin_protocol = env.protocol_version(protocol);
        let mut shared_key = Vec::new();
        let public_key_x962 = pin_protocol.encapsulate(peer_key, &mut shared_key);
        let encrypted_salts = pin_protocol.encrypt(&shared_key, &concat_salts(salt1, salt2));
        let salts_auth = pin_protocol.authenticate(&shared_key, &encrypted_salts);
        Self {
            protocol,
            have_two_salts: salt2.is_some(),
            shared_key,
            _key: std::marker::PhantomData,
            public_key_x962,
            encrypted_salts,
            salts_auth,
        }
    }

    /// `HMACSecretRequest::Decrypt()`. Returns `None` if the plaintext does not
    /// have 32 bytes per salt that was sent.
    pub fn decrypt(&self, env: &dyn PinEnvironment<K>, ciphertext: &[u8]) -> Option<Vec<u8>> {
        let plaintext = env
            .protocol_version(self.protocol)
            .decrypt(&self.shared_key, ciphertext);
        let num_salts = if self.have_two_salts { 2 } else { 1 };
        if plaintext.len() != 32 * num_salts {
            return None;
        }
        Some(plaintext)
    }
}

impl TokenResponse {
    /// `TokenResponse::Parse()`.
    pub fn parse<K>(
        env: &dyn PinEnvironment<K>,
        protocol: PinUvAuthProtocol,
        shared_key: &[u8],
        cbor: Option<&Value>,
    ) -> Option<Self> {
        let response_map = as_map(cbor)?;
        let encrypted_token = match response_map.get(&Value::Integer(ResponseKey::PinToken as i64))
        {
            Some(Value::ByteString(token)) => token,
            _ => return None,
        };
        if encrypted_token.len() % AES_BLOCK_SIZE != 0 {
            return None;
        }
        let token = env
            .protocol_version(protocol)
            .decrypt(shared_key, encrypted_token);
        match protocol {
            PinUvAuthProtocol::V1 => {
                if token.is_empty() || token.len() % AES_BLOCK_SIZE != 0 {
                    return None;
                }
            }
            PinUvAuthProtocol::V2 => {
                if token.len() != 32 {
                    return None;
                }
            }
        }
        Some(Self { protocol, token })
    }

    /// `TokenResponse::PinAuth()`: the protocol and the signature of the
    /// client data hash, made with the token.
    pub fn pin_auth<K>(
        &self,
        env: &dyn PinEnvironment<K>,
        client_data_hash: &[u8],
    ) -> (PinUvAuthProtocol, Vec<u8>) {
        (
            self.protocol,
            env.protocol_version(self.protocol)
                .authenticate(&self.token, client_data_hash),
        )
    }

    /// `TokenResponse::protocol()`.
    pub fn protocol(&self) -> PinUvAuthProtocol {
        self.protocol
    }

    /// `TokenResponse::token_for_testing()`.
    pub fn token_for_testing(&self) -> &[u8] {
        &self.token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_pin_length_and_characters() {
        assert_eq!(
            validate_pin(b"123", MIN_PIN_LENGTH, None),
            PinEntryError::TooShort
        );
        assert_eq!(
            validate_pin(b"1234", MIN_PIN_LENGTH, None),
            PinEntryError::NoError
        );
        assert_eq!(
            validate_pin(b"12\0\0", MIN_PIN_LENGTH, None),
            PinEntryError::InvalidCharacters
        );
        assert_eq!(
            validate_pin(&[0xff; 4], MIN_PIN_LENGTH, None),
            PinEntryError::InvalidCharacters
        );
        assert_eq!(
            validate_pin(&[b'a'; MAX_BYTES + 1], MIN_PIN_LENGTH, None),
            PinEntryError::InvalidCharacters
        );
        assert_eq!(
            validate_pin(&[b'a'; MAX_BYTES], MIN_PIN_LENGTH, None),
            PinEntryError::NoError
        );
    }

    #[test]
    fn validate_pin_rejects_noncharacters() {
        assert_eq!(
            validate_pin("12345\u{ffff}".as_bytes(), 4, None),
            PinEntryError::InvalidCharacters
        );
    }

    #[test]
    fn validate_pin_counts_codepoints_not_bytes() {
        // Three characters of two bytes each are six bytes, but only three
        // code points.
        assert_eq!(
            validate_pin("ééé".as_bytes(), 4, None),
            PinEntryError::TooShort
        );
        assert_eq!(
            validate_pin("éééé".as_bytes(), 4, None),
            PinEntryError::NoError
        );
    }

    #[test]
    fn validate_pin_same_as_current() {
        assert_eq!(
            validate_pin(b"1234", MIN_PIN_LENGTH, Some(b"1234")),
            PinEntryError::SameAsCurrentPin
        );
        assert_eq!(
            validate_pin(b"1234", MIN_PIN_LENGTH, Some(b"5678")),
            PinEntryError::NoError
        );
    }

    #[test]
    fn validate_pin_utf16_cases() {
        let pin: Vec<u16> = "1234".encode_utf16().collect();
        assert_eq!(
            validate_pin_utf16(&pin, MIN_PIN_LENGTH, None),
            PinEntryError::NoError
        );
        // An unpaired surrogate is not UTF-16, so the UTF-8 conversion fails.
        assert_eq!(
            validate_pin_utf16(&[0x31, 0xd800, 0x32, 0x33], MIN_PIN_LENGTH, None),
            PinEntryError::InvalidCharacters
        );
    }

    #[test]
    fn retries_response_parse() {
        let mut map = MapValue::new();
        map.insert(
            Value::Integer(ResponseKey::Retries as i64),
            Value::Integer(8),
        );
        let cbor = Value::Map(map);
        assert_eq!(
            Some(RetriesResponse { retries: 8 }),
            RetriesResponse::parse_pin_retries(Some(&cbor))
        );
        // UvRetries is a different key.
        assert_eq!(None, RetriesResponse::parse_uv_retries(Some(&cbor)));
        assert_eq!(None, RetriesResponse::parse_pin_retries(None));
    }

    #[test]
    fn retries_response_rejects_values_above_int_max() {
        let mut map = MapValue::new();
        map.insert(
            Value::Integer(ResponseKey::Retries as i64),
            Value::Integer(i64::from(i32::MAX) + 1),
        );
        let cbor = Value::Map(map);
        assert_eq!(None, RetriesResponse::parse_pin_retries(Some(&cbor)));
    }

    #[test]
    fn empty_response_parse() {
        assert_eq!(Some(EmptyResponse), EmptyResponse::parse(None));
        assert_eq!(
            Some(EmptyResponse),
            EmptyResponse::parse(Some(&Value::Map(MapValue::new())))
        );
        assert_eq!(None, EmptyResponse::parse(Some(&Value::Integer(1))));
    }

    #[test]
    fn permissions_are_or_ed() {
        assert_eq!(
            0x01 | 0x10,
            permissions_to_byte(&[Permissions::MakeCredential, Permissions::LargeBlobWrite])
        );
        assert_eq!(0, permissions_to_byte(&[]));
    }

    #[test]
    fn cose_public_key_layout() {
        let mut x962 = [0u8; P256_X962_LENGTH];
        x962[0] = 0x04;
        x962[1..33].fill(0xaa);
        x962[33..65].fill(0xbb);
        let cose = encode_cose_public_key(&x962);
        assert_eq!(
            Some(&Value::ByteString(vec![0xaa; 32])),
            cose.get(&Value::Integer(-2))
        );
        assert_eq!(
            Some(&Value::ByteString(vec![0xbb; 32])),
            cose.get(&Value::Integer(-3))
        );
        assert_eq!(Some(&Value::Integer(2)), cose.get(&Value::Integer(1)));
        assert_eq!(Some(&Value::Integer(-25)), cose.get(&Value::Integer(3)));
        assert_eq!(Some(&Value::Integer(1)), cose.get(&Value::Integer(-1)));
    }
}
