// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `device/fido/fido_authenticator.h` and
//! `device/fido/fido_authenticator.cc`: the `FidoAuthenticator` interface from
//! the WebAuthn authenticator model, with the default implementations of its
//! non-pure virtual functions.
//!
//! The C++ class has pure virtual functions and virtual functions with a
//! default. The Rust trait has the same split: a method without a body is a
//! pure virtual function, and a method with a body is the default. A default
//! that the C++ marks `NOTREACHED()` panics, since `NOTREACHED()` is fatal.

use std::sync::Weak;

use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::{AuthenticatorType, ProtocolVersion};
use device_fido_s3::pin::{EmptyResponse, Permissions, RetriesResponse, TokenResponse};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::authenticator_supported_options::AuthenticatorSupportedOptions;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s6::ctap_get_assertion_request::{
    CtapGetAssertionOptions, CtapGetAssertionRequest,
};

use crate::bio_enrollment::BioEnrollmentResponse;
use crate::credential_management::{
    AggregatedEnumerateCredentialsResponse, CredentialsMetadataResponse, DeleteCredentialResponse,
    UpdateUserInformationResponse,
};
use crate::ctap_make_credential_request::{CtapMakeCredentialRequest, MakeCredentialOptions};
use crate::discoverable_credential_metadata::DiscoverableCredentialMetadata;
use crate::fido_request_handler_base::{Observer, RecognizedCredential};
use crate::fido_tunnel_device::FidoTunnelDevice;

/// `GetAssertionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetAssertionStatus {
    Success,
    AuthenticatorResponseInvalid,
    UserConsentButCredentialNotRecognized,
    UserConsentDenied,
    AuthenticatorRemovedDuringPinEntry,
    SoftPinBlock,
    HardPinBlock,
    AuthenticatorMissingResidentKeys,
    /// The C++ comment notes that this can also be returned when the
    /// authenticator supports user verification, but has no UI for a PIN.
    AuthenticatorMissingUserVerification,
    WinNotAllowedError,
    HybridTransportError,
    ICloudKeychainNoCredentials,
    EnclaveError,
    EnclaveCancel,
    CrossDeviceFallback,
}

/// `MakeCredentialStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MakeCredentialStatus {
    Success,
    AuthenticatorResponseInvalid,
    UserConsentButCredentialExcluded,
    UserConsentDenied,
    AuthenticatorRemovedDuringPinEntry,
    SoftPinBlock,
    HardPinBlock,
    AuthenticatorMissingResidentKeys,
    /// The C++ comment notes that this can also be returned when the
    /// authenticator supports user verification, but has no UI for a PIN.
    AuthenticatorMissingUserVerification,
    AuthenticatorMissingLargeBlob,
    NoCommonAlgorithms,
    StorageFull,
    WinInvalidStateError,
    WinNotAllowedError,
    HybridTransportError,
    EnclaveError,
    EnclaveCancel,
}

/// `FidoAuthenticator::PINUVDisposition`: how user verification is obtained
/// to serve a CTAP2 request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinUvDisposition {
    /// The authenticator does not support user verification, which is fine
    /// because the request does not require it.
    UvNotSupportedNorRequired,
    /// No UV (neither clientPIN nor internal) is needed to make this
    /// credential.
    NoUvRequired,
    /// A PIN/UV Auth Token should be used. It is obtained through clientPIN
    /// or internal UV, depending on the modality that the device supports.
    GetToken,
    /// The request should be sent with the `uv` bit set, to perform internal
    /// user verification without a PIN/UV Auth Token.
    NoTokenInternalUv,
    /// As `NoTokenInternalUv`, but a PIN can be used as a fallback.
    NoTokenInternalUvPinFallback,
    /// The request cannot be satisfied by this authenticator.
    Unsatisfiable,
}

/// `FidoAuthenticator::MakeCredentialCallback`.
pub type MakeCredentialCallback =
    Box<dyn FnOnce(MakeCredentialStatus, Option<AuthenticatorMakeCredentialResponse>)>;
/// `FidoAuthenticator::GetAssertionCallback`.
pub type GetAssertionCallback =
    Box<dyn FnOnce(GetAssertionStatus, Vec<AuthenticatorGetAssertionResponse>)>;
/// `FidoAuthenticator::GetPlatformCredentialInfoForRequestCallback`.
pub type GetPlatformCredentialInfoForRequestCallback =
    Box<dyn FnOnce(Vec<DiscoverableCredentialMetadata>, RecognizedCredential)>;
/// `FidoAuthenticator::ExcludeAppIdCredentialsBeforeMakeCredential`'s
/// callback. The optional bool is an unused response value, as the code says.
pub type ExcludeAppIdCallback = Box<dyn FnOnce(CtapDeviceResponseCode, Option<bool>)>;
/// `FidoAuthenticator::GetRetriesCallback`.
pub type GetRetriesCallback = Box<dyn FnOnce(CtapDeviceResponseCode, Option<RetriesResponse>)>;
/// `FidoAuthenticator::GetTokenCallback`.
pub type GetTokenCallback = Box<dyn FnOnce(CtapDeviceResponseCode, Option<TokenResponse>)>;
/// `FidoAuthenticator::SetPINCallback`.
pub type SetPinCallback = Box<dyn FnOnce(CtapDeviceResponseCode, Option<EmptyResponse>)>;
/// `FidoAuthenticator::ResetCallback`.
pub type ResetCallback = Box<dyn FnOnce(CtapDeviceResponseCode, Option<EmptyResponse>)>;
/// `FidoAuthenticator::GetCredentialsMetadataCallback`.
pub type GetCredentialsMetadataCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<CredentialsMetadataResponse>)>;
/// `FidoAuthenticator::EnumerateCredentialsCallback`.
pub type EnumerateCredentialsCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<Vec<AggregatedEnumerateCredentialsResponse>>)>;
/// `FidoAuthenticator::DeleteCredentialCallback`.
pub type DeleteCredentialCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<DeleteCredentialResponse>)>;
/// `FidoAuthenticator::UpdateUserInformationCallback`.
pub type UpdateUserInformationCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<UpdateUserInformationResponse>)>;
/// `FidoAuthenticator::BioEnrollmentCallback`.
pub type BioEnrollmentCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<BioEnrollmentResponse>)>;

/// `FidoAuthenticator`: an authenticator from the WebAuthn authenticator model
/// (<https://www.w3.org/TR/webauthn/#sctn-authenticator-model>). It may be a
/// physical device, or a built-in (platform) authenticator.
///
/// `Key` is the key type of the COSE keys that the requests carry, which is
/// the `K` of [`CtapGetAssertionOptions`] and [`CtapMakeCredentialRequest`].
pub trait FidoAuthenticator {
    /// The key type of the PIN key agreement, see the trait documentation.
    type Key;

    /// Sends a GetInfo request to the connected authenticator. Once the
    /// response is received, `callback` runs. MakeCredential and GetAssertion
    /// may only be called after `callback` has run.
    fn initialize_authenticator(&mut self, callback: Box<dyn FnOnce()>);

    /// Probes a device for credential IDs from a request that used the
    /// appidExclude extension. This assumes that `make_credential` is called
    /// afterwards with the same request. This function may do nothing if it
    /// believes that it can handle the exclusion better during
    /// `make_credential`.
    fn exclude_app_id_credentials_before_make_credential(
        &mut self,
        _request: CtapMakeCredentialRequest<Self::Key>,
        _options: MakeCredentialOptions,
        callback: ExcludeAppIdCallback,
    ) {
        callback(CtapDeviceResponseCode::Success, None);
    }

    /// Makes a FIDO credential given `request` and `options`. This can take
    /// an arbitrary amount of time, since the authenticator may ask the user
    /// for presence. `callback` runs with a `Success` status and a valid
    /// response, or with any other status and no response.
    fn make_credential(
        &mut self,
        request: CtapMakeCredentialRequest<Self::Key>,
        options: MakeCredentialOptions,
        callback: MakeCredentialCallback,
    );

    /// Requests a FIDO assertion given `request` and `options`. This can take
    /// an arbitrary amount of time. `callback` runs with a `Success` status
    /// and at least one valid response, or with any other status and no
    /// responses.
    fn get_assertion(
        &mut self,
        request: CtapGetAssertionRequest,
        options: CtapGetAssertionOptions<Self::Key>,
        callback: GetAssertionCallback,
    );

    /// Returns whether there are platform credentials for `request`, and if
    /// supported, the resident credential metadata for an empty allow list.
    /// Only valid for internal authenticators, or the Windows native
    /// authenticator.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_platform_credential_info_for_request(
        &mut self,
        _request: &CtapGetAssertionRequest,
        _options: &CtapGetAssertionOptions<Self::Key>,
        _callback: GetPlatformCredentialInfoForRequestCallback,
    ) {
        not_reached("FidoAuthenticator::GetPlatformCredentialInfoForRequest");
    }

    /// Causes an external authenticator to flash and wait for a touch. The
    /// default drops `callback` without running it.
    fn get_touch(&mut self, _callback: Box<dyn FnOnce()>) {}

    /// Gets the number of PIN attempts left before the authenticator locks.
    /// Only valid if [`FidoAuthenticator::options`] says that the
    /// authenticator supports PINs.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_pin_retries(&mut self, _callback: GetRetriesCallback) {
        not_reached("FidoAuthenticator::GetPinRetries");
    }

    /// Gets the number of internal user verification attempts left before
    /// internal user verification locks. Only valid if the authenticator
    /// supports user verification.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_uv_retries(&mut self, _callback: GetRetriesCallback) {
        not_reached("FidoAuthenticator::GetUvRetries");
    }

    /// Uses `pin` to request a PinUvAuthToken from the authenticator. Only
    /// valid if the authenticator supports PINs. `permissions` are the
    /// commands the token may be used for. `rp_id` binds the token to one
    /// relying party, and must be set if `permissions` includes MakeCredential
    /// or GetAssertion.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_pin_token(
        &mut self,
        _pin: String,
        _permissions: Vec<Permissions>,
        _rp_id: Option<String>,
        _callback: GetTokenCallback,
    ) {
        not_reached("FidoAuthenticator::GetPINToken");
    }

    /// Returns true if the authenticator supports `get_uv_token`.
    fn can_get_uv_token(&mut self) -> bool {
        false
    }

    /// Uses internal user verification to request a PinUvAuthToken. Only
    /// valid if [`FidoAuthenticator::can_get_uv_token`] returns true. `rp_id`
    /// must be set if the token is used for MakeCredential or GetAssertion.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_uv_token(
        &mut self,
        _permissions: Vec<Permissions>,
        _rp_id: Option<String>,
        _callback: GetTokenCallback,
    ) {
        not_reached("FidoAuthenticator::GetUvToken");
    }

    /// The minimum PIN length for the PIN that the authenticator has now.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn current_min_pin_length(&mut self) -> u32 {
        not_reached("FidoAuthenticator::CurrentMinPINLength")
    }

    /// The minimum PIN length that is required to set a new PIN.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn new_min_pin_length(&mut self) -> u32 {
        not_reached("FidoAuthenticator::NewMinPINLength")
    }

    /// Returns true if the PIN must be changed before a PIN token can be
    /// obtained.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn force_pin_change(&mut self) -> bool {
        not_reached("FidoAuthenticator::ForcePINChange")
    }

    /// Sets a new PIN on a device that does not have one. The length of `pin`
    /// must respect `pin::kMinLength` and `pin::kMaxLength`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn set_pin(&mut self, _pin: &str, _callback: SetPinCallback) {
        not_reached("FidoAuthenticator::SetPIN");
    }

    /// Changes the PIN on a device that already has one. The lengths of the
    /// PINs must respect `pin::kMinLength` and `pin::kMaxLength`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn change_pin(&mut self, _old_pin: &str, _new_pin: &str, _callback: SetPinCallback) {
        not_reached("FidoAuthenticator::ChangePIN");
    }

    /// Returns how user verification should be obtained to serve
    /// `request` on this authenticator, for MakeCredential. The default is
    /// `UvNotSupportedNorRequired`.
    fn pin_uv_disposition_for_make_credential(
        &mut self,
        _request: &CtapMakeCredentialRequest<Self::Key>,
        _observer: Option<&dyn Observer>,
    ) -> PinUvDisposition {
        PinUvDisposition::UvNotSupportedNorRequired
    }

    /// Returns how user verification should be obtained to serve
    /// `request` on this authenticator, for GetAssertion. The default is
    /// `UvNotSupportedNorRequired`.
    fn pin_uv_disposition_for_get_assertion(
        &mut self,
        _request: &CtapGetAssertionRequest,
        _observer: Option<&dyn Observer>,
    ) -> PinUvDisposition {
        PinUvDisposition::UvNotSupportedNorRequired
    }

    /// Gets the credentials metadata with `pin_token`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_credentials_metadata(
        &mut self,
        _pin_token: &TokenResponse,
        _callback: GetCredentialsMetadataCallback,
    ) {
        not_reached("FidoAuthenticator::GetCredentialsMetadata");
    }

    /// Enumerates the discoverable credentials with `pin_token`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn enumerate_credentials(
        &mut self,
        _pin_token: &TokenResponse,
        _callback: EnumerateCredentialsCallback,
    ) {
        not_reached("FidoAuthenticator::EnumerateCredentials");
    }

    /// Deletes a discoverable credential with `pin_token`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn delete_credential(
        &mut self,
        _pin_token: &TokenResponse,
        _credential_id: &PublicKeyCredentialDescriptor,
        _callback: DeleteCredentialCallback,
    ) {
        not_reached("FidoAuthenticator::DeleteCredential");
    }

    /// Returns true if the authenticator can update user information of a
    /// credential.
    fn supports_update_user_information(&self) -> bool {
        false
    }

    /// Updates the user information of a credential with `pin_token`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn update_user_information(
        &mut self,
        _pin_token: &TokenResponse,
        _credential_id: &PublicKeyCredentialDescriptor,
        _updated_user: &PublicKeyCredentialUserEntity,
        _callback: UpdateUserInformationCallback,
    ) {
        not_reached("FidoAuthenticator::UpdateUserInformation");
    }

    /// Biometric enrollment: the modality of the sensor.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_modality(&mut self, _callback: BioEnrollmentCallback) {
        not_reached("FidoAuthenticator::GetModality");
    }

    /// Biometric enrollment: the sensor information.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn get_sensor_info(&mut self, _callback: BioEnrollmentCallback) {
        not_reached("FidoAuthenticator::GetSensorInfo");
    }

    /// Biometric enrollment: a fingerprint, or `template_id` to continue one.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn bio_enroll_fingerprint(
        &mut self,
        _pin_token: &TokenResponse,
        _template_id: Option<Vec<u8>>,
        _callback: BioEnrollmentCallback,
    ) {
        not_reached("FidoAuthenticator::BioEnrollFingerprint");
    }

    /// Biometric enrollment: cancels the enrollment.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn bio_enroll_cancel(&mut self, _callback: BioEnrollmentCallback) {
        not_reached("FidoAuthenticator::BioEnrollCancel");
    }

    /// Biometric enrollment: lists the enrolled fingerprints.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn bio_enroll_enumerate(
        &mut self,
        _pin_token: &TokenResponse,
        _callback: BioEnrollmentCallback,
    ) {
        not_reached("FidoAuthenticator::BioEnrollEnumerate");
    }

    /// Biometric enrollment: renames a fingerprint.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn bio_enroll_rename(
        &mut self,
        _pin_token: &TokenResponse,
        _template_id: Vec<u8>,
        _name: String,
        _callback: BioEnrollmentCallback,
    ) {
        not_reached("FidoAuthenticator::BioEnrollRename");
    }

    /// Biometric enrollment: deletes a fingerprint.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn bio_enroll_delete(
        &mut self,
        _pin_token: &TokenResponse,
        _template_id: Vec<u8>,
        _callback: BioEnrollmentCallback,
    ) {
        not_reached("FidoAuthenticator::BioEnrollDelete");
    }

    /// Removes all stored large blobs that have the large blob CBOR structure
    /// but no discoverable credential.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` does.
    fn garbage_collect_large_blob(
        &mut self,
        _pin_uv_auth_token: &TokenResponse,
        _callback: Box<dyn FnOnce(CtapDeviceResponseCode)>,
    ) {
        not_reached("FidoAuthenticator::GarbageCollectLargeBlob");
    }

    /// The supported COSE algorithm identifiers, or `None` if this is not
    /// known, so that all requests should be tried.
    fn get_algorithms(&self) -> Option<&[i32]> {
        None
    }

    /// Returns true if creating a discoverable credential is likely to fail,
    /// because the storage of the authenticator is full.
    fn discoverable_credential_storage_full(&self) -> bool {
        false
    }

    /// Triggers a reset of the authenticator. This erases all resident keys
    /// and the PIN. The default runs `callback` with `Ctap1ErrInvalidCommand`.
    fn reset(&mut self, callback: ResetCallback) {
        callback(CtapDeviceResponseCode::Ctap1ErrInvalidCommand, None);
    }

    /// Cancels the operation in progress.
    fn cancel(&mut self);

    /// The type of the authenticator. The default is `Other`.
    fn get_type(&self) -> AuthenticatorType {
        AuthenticatorType::Other
    }

    /// Returns true if this is a virtual authenticator, from DevTools or
    /// WebDriver.
    fn is_virtual(&self) -> bool {
        false
    }

    /// Returns this object as a tunnel device, or `None` if it is not one.
    fn get_tunnel_device(&mut self) -> Option<&mut dyn FidoTunnelDevice> {
        None
    }

    /// A unique string for this device. It must differ from the IDs of all
    /// other devices that are discovered at the same time.
    fn get_id(&self) -> String;

    /// A string for a person to see, which need not be unique. The default is
    /// the ID.
    fn get_display_name(&self) -> String {
        self.get_id()
    }

    /// The CTAP protocol version of the authenticator. The default is
    /// `Unknown`.
    fn supported_protocol(&self) -> ProtocolVersion {
        ProtocolVersion::Unknown
    }

    /// The supported options of the authenticator.
    fn options(&self) -> &AuthenticatorSupportedOptions;

    /// The transport that the authenticator uses, if known.
    fn authenticator_transport(&self) -> Option<FidoTransportProtocol>;

    /// A weak reference to this object. The implementation holds the object in
    /// an `Rc`, and downgrades that `Rc`.
    fn get_weak_ptr(&mut self) -> Weak<dyn FidoAuthenticator<Key = Self::Key>>;
}

/// The C++ `NOTREACHED()`: a fatal error, which a Rust panic reports.
fn not_reached(function: &str) -> ! {
    panic!("NOTREACHED: {function} is not implemented by this authenticator")
}
