// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/types.h` and `.cc`.
//!
//! The C++ callbacks are `base::OnceCallback`. Here they are boxed `FnOnce`
//! closures. A callback that may be missing is an `Option`, as a default
//! constructed C++ `OnceCallback` is null.

use chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics;
use crypto_s1::hash::SHA256_SIZE;
use device_fido_s1::fido_constants::P256_X962_LENGTH;
use url_s2::gurl::GURL;

/// `device::enclave::EnclaveIdentity`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnclaveIdentity {
    /// `url`.
    pub url: GURL,
    /// `public_key`: the P-256 point in X9.62 form.
    pub public_key: [u8; P256_X962_LENGTH],
}

impl Default for EnclaveIdentity {
    /// The C++ default constructor leaves the array zeroed.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            public_key: [0; P256_X962_LENGTH],
        }
    }
}

/// `device::enclave::ClientKeyType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientKeyType {
    /// `kSoftware` ("sw"): kept in software.
    #[default]
    Software,
    /// `kHardware` ("hw"): hardware-bound, and can be used silently.
    Hardware,
    /// `kUserVerified` ("uv"): hardware-bound, and can only sign after the
    /// user has performed an explicit action, such as a biometric or a PIN.
    UserVerified,
    /// `kSoftwareUserVerified`: not hardware-bound, but user verification is
    /// performed before the key signs.
    SoftwareUserVerified,
}

/// `device::enclave::PINValidationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinValidationResult {
    /// `kSuccess`.
    Success,
    /// `kIncorrect`.
    Incorrect,
    /// `kLocked`.
    Locked,
}

/// `device::enclave::ClientSignature`.
///
/// The C++ default constructor leaves `key_type` uninitialized. Here it is
/// [`ClientKeyType::Software`], the first enumerator.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientSignature {
    /// `device_id`.
    pub device_id: Vec<u8>,
    /// `signature`.
    pub signature: Vec<u8>,
    /// `key_type`.
    pub key_type: ClientKeyType,
}

/// `device::enclave::SignedMessage`: two SHA-256 digests.
pub type SignedMessage = [u8; 2 * SHA256_SIZE];

/// `device::enclave::SigningCallback`.
pub type SigningCallback = Box<dyn FnOnce(SignedMessage, Box<dyn FnOnce(Option<ClientSignature>)>)>;

/// `device::enclave::UVKeyCreationCallback`.
pub type UvKeyCreationCallback = Box<dyn FnOnce(Box<dyn FnOnce(&[u8])>)>;

/// `device::enclave::PINResultCallback`.
pub type PinResultCallback = Box<dyn FnOnce(PinValidationResult)>;

/// `device::enclave::SavePasskeyCallback`.
pub type SavePasskeyCallback = Box<dyn FnOnce(WebauthnCredentialSpecifics)>;

/// `device::enclave::ClaimedPIN`. Not copyable or movable in C++; here it is
/// only owned through its box in [`CredentialRequest`].
#[derive(Debug, PartialEq, Eq)]
pub struct ClaimedPin {
    /// `pin_claim`: the hashed PIN, encrypted to the claim key.
    pub pin_claim: Vec<u8>,
    /// `wrapped_pin`: the true PIN hash, encrypted to the security domain
    /// secret.
    pub wrapped_pin: Vec<u8>,
}

impl ClaimedPin {
    /// `ClaimedPIN(pin_claim, wrapped_pin)`.
    pub fn new(pin_claim: Vec<u8>, wrapped_pin: Vec<u8>) -> Self {
        Self {
            pin_claim,
            wrapped_pin,
        }
    }
}

/// `device::enclave::UserPresentAndVerifiedBits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserPresentAndVerifiedBits {
    /// `kNeither`: up=0, uv=0. Only allowed for MakeCredential, with
    /// mediation "conditional".
    Neither,
    /// `kPresentOnly`: up=1, uv=0.
    PresentOnly,
    /// `kPresentAndVerified`: up=1, uv=1.
    PresentAndVerified,
}

/// `device::enclave::CredentialRequest`. Move-only in C++; here it is moved
/// by value.
pub struct CredentialRequest {
    /// `signing_callback`.
    pub signing_callback: Option<SigningCallback>,
    /// `pin_result_callback`: called when the enclave accepts or rejects the
    /// claimed PIN.
    pub pin_result_callback: Option<PinResultCallback>,
    /// `save_passkey_callback`: stores a newly created passkey.
    pub save_passkey_callback: Option<SavePasskeyCallback>,
    /// `uv_key_creation_callback`: deferred creation of a UV key.
    pub uv_key_creation_callback: Option<UvKeyCreationCallback>,
    /// `unregister_callback`: called on an error that is fatal to the device's
    /// enclave registration, which then has to be reset.
    pub unregister_callback: Option<Box<dyn FnOnce()>>,
    /// `access_token`: an OAuth2 token for access to the enclave at the
    /// account level.
    pub access_token: String,
    /// `wrapped_secret`: the security domain secret, wrapped by the enclave.
    pub wrapped_secret: Option<Vec<u8>>,
    /// `secret`: the security domain secret itself. Possession of it is
    /// enough to show user verification.
    pub secret: Option<Vec<u8>>,
    /// `key_version`: the version or epoch of `wrapped_secret`, for create()
    /// requests.
    pub key_version: Option<i32>,
    /// `entity`: an optional passkey Sync entity. Omitted for create()
    /// requests.
    pub entity: Option<Box<WebauthnCredentialSpecifics>>,
    /// `existing_cred_ids`: the credential IDs in the current RP ID. Only
    /// set for create() requests.
    pub existing_cred_ids: Vec<Vec<u8>>,
    /// `claimed_pin`: the PIN entered by the user, and the correct PIN. Optional.
    pub claimed_pin: Option<Box<ClaimedPin>>,
    /// `up_and_uv_bits`. Only considered for MakeCredential.
    pub up_and_uv_bits: UserPresentAndVerifiedBits,
    /// `cmtg_device_keys`: the CMTG device keys from Cryptauth. `None` means
    /// the keys are not requested.
    pub cmtg_device_keys: Option<Vec<Vec<u8>>>,
}

impl Default for CredentialRequest {
    /// `CredentialRequest()`: the in-class initializers.
    fn default() -> Self {
        Self {
            signing_callback: None,
            pin_result_callback: None,
            save_passkey_callback: None,
            uv_key_creation_callback: None,
            unregister_callback: None,
            access_token: String::new(),
            wrapped_secret: None,
            secret: None,
            key_version: None,
            entity: None,
            existing_cred_ids: Vec::new(),
            claimed_pin: None,
            up_and_uv_bits: UserPresentAndVerifiedBits::PresentOnly,
            cmtg_device_keys: None,
        }
    }
}
