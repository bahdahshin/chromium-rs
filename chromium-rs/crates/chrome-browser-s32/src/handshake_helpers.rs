// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/oobe_quick_start/connectivity/
//! handshake_helpers.h` and `.cc`.
//!
//! The C++ encrypts with `crypto::aead` (AES-256-GCM) and draws the nonce with
//! `crypto::RandBytes`. Those are the traits [`Aes256Gcm`] and
//! `third_party_api::crypto::SecureRandom`. The messages are those of
//! [`crate::aes_gcm_authentication_message`].
//!
//! The QS_LOG messages of the C++ are not written.

use chromeos_ash_s19::quick_start_metrics::HandshakeErrorCode;
use third_party_api::crypto::SecureRandom;

use crate::aes_gcm_authentication_message::{
    AesGcmAuthenticationMessage, AuthenticationPayload, V1Message, Version,
};

/// `crypto::aead` with `AES_256_GCM`: authenticated encryption with one key
/// per call. The C++ takes the key as a `base::span`, and the Rust takes the
/// same 32 bytes as an array.
pub trait Aes256Gcm {
    /// `crypto::aead::Seal`. Returns the ciphertext with its tag.
    fn seal(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Vec<u8>;

    /// `crypto::aead::Open`. `None` if the key, the nonce, the additional data
    /// or the ciphertext do not match what was sealed.
    fn open(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>>;
}

/// `handshake::DeviceRole`. The values come from the `DeviceRole` of the
/// `aes_gcm_authentication_message.proto` of Android.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DeviceRole {
    Target = 1,
    Source = 2,
}

/// `handshake::VerifyHandshakeMessageStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyHandshakeMessageStatus {
    Success,
    FailedToParse,
    FailedToDecryptAuthPayload,
    FailedToParseAuthPayload,
    UnexpectedAuthPayloadRole,
    UnexpectedAuthPayloadAuthToken,
}

/// The nonce length of the handshake, in bytes.
const NONCE_LEN: usize = 12;

/// `EncryptPayload`.
fn encrypt_payload(
    aes: &dyn Aes256Gcm,
    payload: &AuthenticationPayload,
    secret: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
) -> Vec<u8> {
    aes.seal(secret, nonce, &payload.serialize(), &[])
}

/// `DecryptPayload`.
fn decrypt_payload(
    aes: &dyn Aes256Gcm,
    payload: &[u8],
    secret: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
) -> Option<Vec<u8>> {
    aes.open(secret, nonce, payload, &[])
}

/// `ParseAuthMessage`: the v1 message of a handshake message, if it is well
/// formed.
fn parse_auth_message(auth_message_bytes: &[u8]) -> Option<V1Message> {
    let auth_message = AesGcmAuthenticationMessage::parse(auth_message_bytes).ok()?;
    if auth_message.version != Some(Version::V1) {
        return None;
    }
    let v1_message = auth_message.v1?;
    let nonce = v1_message.nonce.as_ref()?;
    if nonce.len() != NONCE_LEN {
        return None;
    }
    v1_message.payload.as_ref()?;
    Some(v1_message)
}

/// `ParseAuthPayload`: the payload, if it has a role and an auth string.
fn parse_auth_payload(bytes: &[u8]) -> Option<AuthenticationPayload> {
    let auth_payload = AuthenticationPayload::parse(bytes).ok()?;
    auth_payload.role?;
    auth_payload.auth_string.as_ref()?;
    Some(auth_payload)
}

/// `BuildHandshakeMessage`. If `nonce` is `None`, a new random nonce is drawn
/// from `rng`.
pub fn build_handshake_message(
    aes: &dyn Aes256Gcm,
    rng: &dyn SecureRandom,
    auth_token: &[u8],
    secret: &[u8; 32],
    nonce: Option<[u8; NONCE_LEN]>,
    role: DeviceRole,
) -> Vec<u8> {
    let nonce_bytes = nonce.unwrap_or_else(|| {
        let mut bytes = [0u8; NONCE_LEN];
        rng.fill(&mut bytes);
        bytes
    });

    let auth_payload = AuthenticationPayload {
        role: Some(role as i32),
        auth_string: Some(auth_token.to_vec()),
    };
    let encrypted_payload = encrypt_payload(aes, &auth_payload, secret, &nonce_bytes);

    let auth_message = AesGcmAuthenticationMessage {
        version: Some(Version::V1),
        v1: Some(V1Message {
            nonce: Some(nonce_bytes.to_vec()),
            payload: Some(encrypted_payload),
        }),
    };
    auth_message.serialize()
}

/// `VerifyHandshakeMessage`: decodes the message, decrypts its payload with
/// `secret`, and checks the role and the auth token. `Success` means that the
/// remote device is authenticated.
pub fn verify_handshake_message(
    aes: &dyn Aes256Gcm,
    auth_message_bytes: &[u8],
    auth_token: &[u8],
    secret: &[u8; 32],
    role: DeviceRole,
) -> VerifyHandshakeMessageStatus {
    let Some(v1_message) = parse_auth_message(auth_message_bytes) else {
        return VerifyHandshakeMessageStatus::FailedToParse;
    };
    // `parse_auth_message` has checked that both fields are set, and that the
    // nonce has 12 bytes.
    let (Some(payload), Some(nonce)) = (&v1_message.payload, &v1_message.nonce) else {
        return VerifyHandshakeMessageStatus::FailedToParse;
    };
    let Ok(nonce) = <&[u8; NONCE_LEN]>::try_from(nonce.as_slice()) else {
        return VerifyHandshakeMessageStatus::FailedToParse;
    };

    let Some(decrypted_bytes) = decrypt_payload(aes, payload, secret, nonce) else {
        return VerifyHandshakeMessageStatus::FailedToDecryptAuthPayload;
    };

    let Some(auth_payload) = parse_auth_payload(&decrypted_bytes) else {
        return VerifyHandshakeMessageStatus::FailedToParseAuthPayload;
    };

    if auth_payload.role != Some(role as i32) {
        return VerifyHandshakeMessageStatus::UnexpectedAuthPayloadRole;
    }

    if auth_payload.auth_string.as_deref() != Some(auth_token) {
        return VerifyHandshakeMessageStatus::UnexpectedAuthPayloadAuthToken;
    }
    VerifyHandshakeMessageStatus::Success
}

/// `MapHandshakeStatusToErrorCode`. `Success` gives
/// `InvalidHandshakeErrorCode`, as in the C++.
pub fn map_handshake_status_to_error_code(
    handshake_status: VerifyHandshakeMessageStatus,
) -> HandshakeErrorCode {
    match handshake_status {
        VerifyHandshakeMessageStatus::Success => HandshakeErrorCode::InvalidHandshakeErrorCode,
        VerifyHandshakeMessageStatus::FailedToParse => HandshakeErrorCode::FailedToParse,
        VerifyHandshakeMessageStatus::FailedToDecryptAuthPayload => {
            HandshakeErrorCode::FailedToDecryptAuthPayload
        }
        VerifyHandshakeMessageStatus::FailedToParseAuthPayload => {
            HandshakeErrorCode::FailedToParseAuthPayload
        }
        VerifyHandshakeMessageStatus::UnexpectedAuthPayloadRole => {
            HandshakeErrorCode::UnexpectedAuthPayloadRole
        }
        VerifyHandshakeMessageStatus::UnexpectedAuthPayloadAuthToken => {
            HandshakeErrorCode::UnexpectedAuthPayloadAuthToken
        }
    }
}
