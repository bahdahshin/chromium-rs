// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/authenticator_supported_options.h` and `.cc`: the options that
//! an authenticator reports in its `authenticatorGetInfo` response.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{
    CredProtect, ALWAYS_UV_KEY, BIO_ENROLLMENT_MAP_KEY, BIO_ENROLLMENT_PREVIEW_MAP_KEY,
    CLEAN_UP_ALLOWED_MAP_KEY, CLIENT_PIN_MAP_KEY, CREDENTIAL_MANAGEMENT_MAP_KEY,
    CREDENTIAL_MANAGEMENT_PREVIEW_MAP_KEY, DEFAULT_CRED_PROTECT_KEY, ENTERPRISE_ATTESTATION_KEY,
    EXTENSION_MIN_PIN_LENGTH, LARGE_BLOBS_KEY, MAKE_CRED_UV_NOT_RQD_KEY, PIN_UV_TOKEN_MAP_KEY,
    PLATFORM_DEVICE_MAP_KEY, RESIDENT_KEY_MAP_KEY, USER_PRESENCE_MAP_KEY,
    USER_VERIFICATION_MAP_KEY,
};
use device_fido_s1::fido_types::LargeBlobSupportType;

/// `AuthenticatorSupportedOptions::UserVerificationAvailability`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserVerificationAvailability {
    /// e.g. Authenticator with finger print sensor and user's fingerprint is
    /// registered to the device.
    SupportedAndConfigured,
    /// e.g. Authenticator with fingerprint sensor without user's fingerprint
    /// registered.
    SupportedButNotConfigured,
    #[default]
    NotSupported,
}

/// `AuthenticatorSupportedOptions::ClientPinAvailability`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientPinAvailability {
    SupportedAndPinSet,
    SupportedButPinNotSet,
    #[default]
    NotSupported,
}

/// `AuthenticatorSupportedOptions::BioEnrollmentAvailability`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BioEnrollmentAvailability {
    SupportedAndProvisioned,
    SupportedButUnprovisioned,
    #[default]
    NotSupported,
}

/// `AuthenticatorSupportedOptions::PlatformDevice`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformDevice {
    #[default]
    No,
    Yes,
    /// Authenticators may forward requests to both types of device.
    Both,
}

/// `device::AuthenticatorSupportedOptions`.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthenticatorSupportedOptions {
    /// Indicates that the authenticator is attached to the client and
    /// therefore can't be removed and used on another client. If `Both` then
    /// the authenticator handles both types of requests (e.g. Windows Hello).
    pub is_platform_device: PlatformDevice,
    /// Indicates that the authenticator is capable of storing keys on the
    /// authenticator itself and therefore can satisfy the authenticatorGetAssertion
    /// request with allowList parameter not specified or empty.
    pub supports_resident_key: bool,
    /// Indicates whether the authenticator is capable of verifying the user on
    /// its own.
    pub user_verification_availability: UserVerificationAvailability,
    /// Whether the authenticator can assert user presence. E.g. a touch for a
    /// USB device, or being placed in the reader field for an NFC device.
    pub supports_user_presence: bool,
    /// Indicates whether the authenticator supports the CTAP2
    /// authenticatorCredentialManagement command.
    pub supports_credential_management: bool,
    /// Indicates whether the authenticator supports the vendor-specific preview
    /// of the CTAP2 authenticatorCredentialManagement command.
    pub supports_credential_management_preview: bool,
    /// Indicates whether the authenticator supports the CTAP 2.1
    /// authenticatorBioEnrollment command.
    pub bio_enrollment_availability: BioEnrollmentAvailability,
    /// Indicates whether the authenticator supports the CTAP 2.1 vendor-specific
    /// authenticatorBioEnrollment command.
    pub bio_enrollment_availability_preview: BioEnrollmentAvailability,
    /// True if the authenticator supports the `credProtect` extension.
    pub supports_cred_protect: bool,
    /// The default credProtect level applied by this authenticator.
    pub default_cred_protect: CredProtect,
    /// Whether client pin is set and stored in authenticator.
    pub client_pin_availability: ClientPinAvailability,
    /// Indicates whether the authenticator supports CTAP 2.1 pinUvAuthToken
    /// for establishing user verification via client PIN or a built-in sensor.
    pub supports_pin_uv_auth_token: bool,
    /// True iff enterprise attestation is supported and enabled.
    pub enterprise_attestation: bool,
    /// Whether the authenticator supports large blobs, and, if so, the method
    /// of that support.
    pub large_blob_type: Option<LargeBlobSupportType>,
    /// Indicates whether user verification must be used for make credential,
    /// final (i.e. not pre-flight) get assertion requests, and writing large
    /// blobs. An `always_uv` value of true will make uv=0 get assertion
    /// requests return invalid signatures, which is okay for pre-flighting.
    pub always_uv: bool,
    /// If true, indicates that the authenticator permits creation of
    /// non-resident credentials without UV.
    pub make_cred_uv_not_required: bool,
    /// If true, indicates that the authenticator supports the minPinLength
    /// extension.
    pub supports_min_pin_length_extension: bool,
    /// If true, indicates that the authenticator supports the hmac_secret
    /// extension.
    pub supports_hmac_secret: bool,
    /// If true, indicates that the authenticator supports the hmac_secret_mc
    /// extension.
    pub supports_hmac_secret_mc: bool,
    /// If true, indicates that the authenticator supports the PRF extension.
    /// This is preferred to the hmac-secret extension if supported.
    pub supports_prf: bool,
    /// If true, indicates that the authenticator supports the cmtgKeys
    /// extension.
    pub supports_cmtg_key: bool,
    /// If true, indicates that the authenticator supports the
    /// replacedCredentials extension.
    pub supports_replaced_credentials: bool,
    /// If true, indicates that the authenticator supports backing up and
    /// restoring overridden credentials and accepts the `cleanUpAllowed`
    /// option on `authenticatorGetAssertion`.
    pub supports_restoring_credentials: bool,
    /// The longest credBlob value that this authenticator can store. `None`
    /// indicates no support for credBlob.
    pub max_cred_blob_length: Option<u16>,
}

impl Default for AuthenticatorSupportedOptions {
    /// `AuthenticatorSupportedOptions()`, with the default member values.
    fn default() -> Self {
        AuthenticatorSupportedOptions {
            is_platform_device: PlatformDevice::No,
            supports_resident_key: false,
            user_verification_availability: UserVerificationAvailability::NotSupported,
            supports_user_presence: true,
            supports_credential_management: false,
            supports_credential_management_preview: false,
            bio_enrollment_availability: BioEnrollmentAvailability::NotSupported,
            bio_enrollment_availability_preview: BioEnrollmentAvailability::NotSupported,
            supports_cred_protect: false,
            default_cred_protect: CredProtect::UvOptional,
            client_pin_availability: ClientPinAvailability::NotSupported,
            supports_pin_uv_auth_token: false,
            enterprise_attestation: false,
            large_blob_type: None,
            always_uv: false,
            make_cred_uv_not_required: false,
            supports_min_pin_length_extension: false,
            supports_hmac_secret: false,
            supports_hmac_secret_mc: false,
            supports_prf: false,
            supports_cmtg_key: false,
            supports_replaced_credentials: false,
            supports_restoring_credentials: false,
            max_cred_blob_length: None,
        }
    }
}

/// `AsCBOR(const AuthenticatorSupportedOptions&)`.
pub fn as_cbor(options: &AuthenticatorSupportedOptions) -> Value {
    let mut option_map = MapValue::new();
    let mut emplace = |key: &str, value: Value| {
        option_map.insert(Value::from(key), value);
    };
    emplace(
        RESIDENT_KEY_MAP_KEY,
        Value::from(options.supports_resident_key),
    );
    emplace(
        USER_PRESENCE_MAP_KEY,
        Value::from(options.supports_user_presence),
    );
    emplace(
        PLATFORM_DEVICE_MAP_KEY,
        Value::from(options.is_platform_device == PlatformDevice::Yes),
    );
    match options.user_verification_availability {
        UserVerificationAvailability::SupportedAndConfigured => {
            emplace(USER_VERIFICATION_MAP_KEY, Value::from(true));
        }
        UserVerificationAvailability::SupportedButNotConfigured => {
            emplace(USER_VERIFICATION_MAP_KEY, Value::from(false));
        }
        UserVerificationAvailability::NotSupported => {}
    }
    match options.client_pin_availability {
        ClientPinAvailability::SupportedAndPinSet => {
            emplace(CLIENT_PIN_MAP_KEY, Value::from(true));
        }
        ClientPinAvailability::SupportedButPinNotSet => {
            emplace(CLIENT_PIN_MAP_KEY, Value::from(false));
        }
        ClientPinAvailability::NotSupported => {}
    }
    if options.supports_credential_management {
        emplace(CREDENTIAL_MANAGEMENT_MAP_KEY, Value::from(true));
    }
    if options.supports_credential_management_preview {
        emplace(CREDENTIAL_MANAGEMENT_PREVIEW_MAP_KEY, Value::from(true));
    }
    match options.bio_enrollment_availability {
        BioEnrollmentAvailability::SupportedAndProvisioned => {
            emplace(BIO_ENROLLMENT_MAP_KEY, Value::from(true));
        }
        BioEnrollmentAvailability::SupportedButUnprovisioned => {
            emplace(BIO_ENROLLMENT_MAP_KEY, Value::from(false));
        }
        BioEnrollmentAvailability::NotSupported => {}
    }
    match options.bio_enrollment_availability_preview {
        BioEnrollmentAvailability::SupportedAndProvisioned => {
            emplace(BIO_ENROLLMENT_PREVIEW_MAP_KEY, Value::from(true));
        }
        BioEnrollmentAvailability::SupportedButUnprovisioned => {
            emplace(BIO_ENROLLMENT_PREVIEW_MAP_KEY, Value::from(false));
        }
        BioEnrollmentAvailability::NotSupported => {}
    }
    if options.supports_pin_uv_auth_token {
        emplace(PIN_UV_TOKEN_MAP_KEY, Value::from(true));
    }
    if options.default_cred_protect != CredProtect::UvOptional {
        emplace(
            DEFAULT_CRED_PROTECT_KEY,
            Value::from(options.default_cred_protect as i64),
        );
    }
    if options.enterprise_attestation {
        emplace(ENTERPRISE_ATTESTATION_KEY, Value::from(true));
    }
    if options.large_blob_type == Some(LargeBlobSupportType::Key) {
        emplace(LARGE_BLOBS_KEY, Value::from(true));
    }
    if options.always_uv {
        emplace(ALWAYS_UV_KEY, Value::from(true));
    }
    if options.make_cred_uv_not_required {
        emplace(MAKE_CRED_UV_NOT_RQD_KEY, Value::from(true));
    }
    if options.supports_min_pin_length_extension {
        emplace(EXTENSION_MIN_PIN_LENGTH, Value::from(true));
    }
    if options.supports_restoring_credentials {
        emplace(CLEAN_UP_ALLOWED_MAP_KEY, Value::from(true));
    }
    Value::Map(option_map)
}
