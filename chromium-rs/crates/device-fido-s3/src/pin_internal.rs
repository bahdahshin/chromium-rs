// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/pin_internal.h`: the subcommands and keys of the CTAP PIN/UV
//! auth protocol, and the interface of the protocol implementations.
//!
//! The C++ `ProtocolVersion()` returns the implementation of a protocol, which
//! `pin_internal.cc` builds on BoringSSL. That implementation is not in this
//! slice, so it is the trait [`Protocol`], which the caller supplies through
//! [`ProtocolVersions`] (usually as part of [`crate::pin::PinEnvironment`]).

use crypto_s2::keypair::{PrivateKey, PublicKey};
use device_fido_s1::fido_constants::PinUvAuthProtocol;

use crate::pin::KeyAgreementResponse;

/// `pin::Subcommand`: the subcommands of `authenticatorClientPIN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Subcommand {
    GetRetries = 0x01,
    GetKeyAgreement = 0x02,
    SetPin = 0x03,
    ChangePin = 0x04,
    GetPinToken = 0x05,
    GetUvToken = 0x06,
    GetUvRetries = 0x07,
    SetMinPinLength = 0x08,
    GetPinUvAuthTokenUsingPinWithPermissions = 0x09,
}

/// `pin::RequestKey`: the keys of the request map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestKey {
    Protocol = 0x01,
    Subcommand = 0x02,
    KeyAgreement = 0x03,
    PinAuth = 0x04,
    NewPinEnc = 0x05,
    PinHashEnc = 0x06,
    MinPinLength = 0x07,
    MinPinLengthRpIds = 0x08,
    Permissions = 0x09,
    PermissionsRpId = 0x0A,
}

/// `pin::ResponseKey`: the keys of the response map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ResponseKey {
    KeyAgreement = 1,
    PinToken = 2,
    Retries = 3,
    UvRetries = 5,
}

/// `pin::Protocol`: the operations of one PIN/UV auth protocol version. The
/// C++ class is abstract, and BoringSSL implements it. Each method states the
/// C++ method it stands for.
pub trait Protocol<K> {
    /// `Protocol::Encapsulate()`. Derives the shared secret, which it writes to
    /// `out_shared_key`, and returns the platform's public key as an
    /// uncompressed X9.62 point.
    fn encapsulate(
        &self,
        peers_key: &KeyAgreementResponse<K>,
        out_shared_key: &mut Vec<u8>,
    ) -> [u8; device_fido_s1::fido_constants::P256_X962_LENGTH];

    /// `Protocol::Encrypt()`. `plaintext` must be a multiple of the AES block
    /// size, and `shared_key` a secret from [`Protocol::encapsulate`].
    fn encrypt(&self, shared_key: &[u8], plaintext: &[u8]) -> Vec<u8>;

    /// `Protocol::Decrypt()`. `ciphertext` must be non-empty and a multiple of
    /// the AES block size.
    fn decrypt(&self, shared_key: &[u8], ciphertext: &[u8]) -> Vec<u8>;

    /// `Protocol::Authenticate()`. `key` is a shared secret from
    /// [`Protocol::encapsulate`] or a valid pinUvAuthToken of this protocol.
    fn authenticate(&self, key: &[u8], data: &[u8]) -> Vec<u8>;

    /// `Protocol::Verify()`: checks a signature from [`Protocol::authenticate`].
    fn verify(&self, key: &[u8], data: &[u8], signature: &[u8]) -> bool;

    /// `Protocol::CalculateSharedKey()`: the CTAP2 shared key between our
    /// private key and the peer's public key.
    fn calculate_shared_key(&self, ours: PrivateKey<K>, theirs: PublicKey<K>) -> Vec<u8>;
}

/// The protocol implementations, which is `pin::ProtocolVersion()`.
pub trait ProtocolVersions<K> {
    /// `ProtocolVersion(protocol)`.
    fn protocol_version(&self, protocol: PinUvAuthProtocol) -> &dyn Protocol<K>;
}
