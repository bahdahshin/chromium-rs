// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/attestation/attestation_client.h` and
//! `attestation_client.cc`.
//!
//! The class sends the protobuf messages of the `::attestation` package to the
//! attestation daemon over D-Bus. Neither the generated messages
//! (`interface.pb.h`) nor their `.proto` are in the source tree, and no crate has
//! them. So the messages are types of [`AttestationMessages`]. The caller
//! supplies them, with the wire encoding in [`ProtoRequest`] and [`ProtoReply`].
//! The D-Bus object proxy is a trait, [`AttestationProxy`], and the global
//! instance of C++ is replaced by [`AttestationClientSlot`].
//!
//! The method names and the service names are the D-Bus names of the daemon.
//! They are not compared with `interface.h`, which is not in the tree. See the
//! constants below.
//!
//! The C++ `base::WeakPtr` is replaced by `Weak`: a reply that arrives after the
//! client is dropped does not run its callback.

use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

/// The D-Bus service name of the attestation daemon. Not compared with the header.
pub const ATTESTATION_SERVICE_NAME: &str = "org.chromium.Attestation";
/// The D-Bus object path of the attestation daemon. Not compared with the header.
pub const ATTESTATION_SERVICE_PATH: &str = "/org/chromium/Attestation";
/// The D-Bus interface of the attestation daemon. Not compared with the header.
pub const ATTESTATION_INTERFACE: &str = "org.chromium.Attestation";

/// The command line switch that selects the Verified Access server. Compared with
/// `chromeos/dbus/constants/dbus_switches.cc`.
pub const ATTESTATION_SERVER_SWITCH: &str = "attestation-server";

/// The value of the switch for the default server.
const ATTESTATION_SERVER_DEFAULT: &str = "default";
/// The value of the switch for the test server.
const ATTESTATION_SERVER_TEST: &str = "test";

/// The timeout of `GetCertificate`: 80 seconds.
const GET_CERTIFICATE_TIMEOUT: TimeDelta = TimeDelta::from_secs(80);

/// The D-Bus method names. Not compared with `interface.h`.
pub mod method {
    /// `kGetKeyInfo`.
    pub const GET_KEY_INFO: &str = "GetKeyInfo";
    /// `kGetEndorsementInfo`.
    pub const GET_ENDORSEMENT_INFO: &str = "GetEndorsementInfo";
    /// `kGetAttestationKeyInfo`.
    pub const GET_ATTESTATION_KEY_INFO: &str = "GetAttestationKeyInfo";
    /// `kActivateAttestationKey`.
    pub const ACTIVATE_ATTESTATION_KEY: &str = "ActivateAttestationKey";
    /// `kCreateCertifiableKey`.
    pub const CREATE_CERTIFIABLE_KEY: &str = "CreateCertifiableKey";
    /// `kDecrypt`.
    pub const DECRYPT: &str = "Decrypt";
    /// `kSign`.
    pub const SIGN: &str = "Sign";
    /// `kRegisterKeyWithChapsToken`.
    pub const REGISTER_KEY_WITH_CHAPS_TOKEN: &str = "RegisterKeyWithChapsToken";
    /// `kGetEnrollmentPreparations`.
    pub const GET_ENROLLMENT_PREPARATIONS: &str = "GetEnrollmentPreparations";
    /// `kGetFeatures`.
    pub const GET_FEATURES: &str = "GetFeatures";
    /// `kGetStatus`.
    pub const GET_STATUS: &str = "GetStatus";
    /// `kVerify`.
    pub const VERIFY: &str = "Verify";
    /// `kCreateEnrollRequest`.
    pub const CREATE_ENROLL_REQUEST: &str = "CreateEnrollRequest";
    /// `kFinishEnroll`.
    pub const FINISH_ENROLL: &str = "FinishEnroll";
    /// `kCreateCertificateRequest`.
    pub const CREATE_CERTIFICATE_REQUEST: &str = "CreateCertificateRequest";
    /// `kFinishCertificateRequest`.
    pub const FINISH_CERTIFICATE_REQUEST: &str = "FinishCertificateRequest";
    /// `kEnroll`.
    pub const ENROLL: &str = "Enroll";
    /// `kGetCertificate`.
    pub const GET_CERTIFICATE: &str = "GetCertificate";
    /// `kSignEnterpriseChallenge`.
    pub const SIGN_ENTERPRISE_CHALLENGE: &str = "SignEnterpriseChallenge";
    /// `kSignSimpleChallenge`.
    pub const SIGN_SIMPLE_CHALLENGE: &str = "SignSimpleChallenge";
    /// `kSetKeyPayload`.
    pub const SET_KEY_PAYLOAD: &str = "SetKeyPayload";
    /// `kDeleteKeys`.
    pub const DELETE_KEYS: &str = "DeleteKeys";
    /// `kResetIdentity`.
    pub const RESET_IDENTITY: &str = "ResetIdentity";
    /// `kGetEnrollmentId`.
    pub const GET_ENROLLMENT_ID: &str = "GetEnrollmentId";
    /// `kGetCertifiedNvIndex`.
    pub const GET_CERTIFIED_NV_INDEX: &str = "GetCertifiedNvIndex";
}

/// `::attestation::AttestationStatus`.
///
/// The numbers are placeholders: `interface.proto`, which has them, is not in the tree.
/// The caller's protobuf code maps these values to the wire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttestationStatus(pub i32);

impl AttestationStatus {
    /// `::attestation::STATUS_SUCCESS`. A placeholder.
    pub const STATUS_SUCCESS: Self = Self(0);
    /// `::attestation::STATUS_INVALID_PARAMETER`. A placeholder.
    pub const STATUS_INVALID_PARAMETER: Self = Self(1);
    /// `::attestation::STATUS_DBUS_ERROR`. A placeholder.
    pub const STATUS_DBUS_ERROR: Self = Self(2);
}

/// `::attestation::VAType`: the Verified Access server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaType {
    /// `DEFAULT_VA`.
    DefaultVa,
    /// `TEST_VA`.
    TestVa,
}

/// A request message. The encoding is the caller's protobuf code.
pub trait ProtoRequest {
    /// `AppendProtoAsArrayOfBytes`: the wire encoding, or `None` if the message
    /// cannot be encoded.
    fn encode(&self) -> Option<Vec<u8>>;
}

/// A reply message. The decoding is the caller's protobuf code.
pub trait ProtoReply: Default {
    /// `ParseProto`: decodes the bytes, or returns `None` if they are not a valid
    /// message.
    fn decode(bytes: &[u8]) -> Option<Self>;

    /// `set_status`.
    fn set_status(&mut self, status: AttestationStatus);
}

/// The reply of `GetEnrollmentPreparations`, as `IsAttestationPrepared` reads it.
pub trait EnrollmentPreparationsReply {
    /// `status()`.
    fn status(&self) -> AttestationStatus;

    /// `enrollment_preparations()`: the map from the key to whether it is
    /// prepared.
    fn enrollment_preparations(&self) -> Vec<(String, bool)>;
}

/// The messages of the `::attestation` package that the client uses. A message
/// type is chosen by the caller. The types are `'static`, because the callbacks
/// own their replies.
pub trait AttestationMessages {
    /// `::attestation::GetKeyInfoRequest`.
    type GetKeyInfoRequest: ProtoRequest + 'static;
    /// `::attestation::GetKeyInfoReply`.
    type GetKeyInfoReply: ProtoReply + 'static;
    /// `::attestation::GetEndorsementInfoRequest`.
    type GetEndorsementInfoRequest: ProtoRequest + 'static;
    /// `::attestation::GetEndorsementInfoReply`.
    type GetEndorsementInfoReply: ProtoReply + 'static;
    /// `::attestation::GetAttestationKeyInfoRequest`.
    type GetAttestationKeyInfoRequest: ProtoRequest + 'static;
    /// `::attestation::GetAttestationKeyInfoReply`.
    type GetAttestationKeyInfoReply: ProtoReply + 'static;
    /// `::attestation::ActivateAttestationKeyRequest`.
    type ActivateAttestationKeyRequest: ProtoRequest + 'static;
    /// `::attestation::ActivateAttestationKeyReply`.
    type ActivateAttestationKeyReply: ProtoReply + 'static;
    /// `::attestation::CreateCertifiableKeyRequest`.
    type CreateCertifiableKeyRequest: ProtoRequest + 'static;
    /// `::attestation::CreateCertifiableKeyReply`.
    type CreateCertifiableKeyReply: ProtoReply + 'static;
    /// `::attestation::DecryptRequest`.
    type DecryptRequest: ProtoRequest + 'static;
    /// `::attestation::DecryptReply`.
    type DecryptReply: ProtoReply + 'static;
    /// `::attestation::SignRequest`.
    type SignRequest: ProtoRequest + 'static;
    /// `::attestation::SignReply`.
    type SignReply: ProtoReply + 'static;
    /// `::attestation::RegisterKeyWithChapsTokenRequest`.
    type RegisterKeyWithChapsTokenRequest: ProtoRequest + 'static;
    /// `::attestation::RegisterKeyWithChapsTokenReply`.
    type RegisterKeyWithChapsTokenReply: ProtoReply + 'static;
    /// `::attestation::GetEnrollmentPreparationsRequest`.
    type GetEnrollmentPreparationsRequest: ProtoRequest + 'static;
    /// `::attestation::GetEnrollmentPreparationsReply`.
    type GetEnrollmentPreparationsReply: ProtoReply + EnrollmentPreparationsReply + 'static;
    /// `::attestation::GetFeaturesRequest`.
    type GetFeaturesRequest: ProtoRequest + 'static;
    /// `::attestation::GetFeaturesReply`.
    type GetFeaturesReply: ProtoReply + 'static;
    /// `::attestation::GetStatusRequest`.
    type GetStatusRequest: ProtoRequest + 'static;
    /// `::attestation::GetStatusReply`.
    type GetStatusReply: ProtoReply + 'static;
    /// `::attestation::VerifyRequest`.
    type VerifyRequest: ProtoRequest + 'static;
    /// `::attestation::VerifyReply`.
    type VerifyReply: ProtoReply + 'static;
    /// `::attestation::CreateEnrollRequestRequest`.
    type CreateEnrollRequestRequest: ProtoRequest + 'static;
    /// `::attestation::CreateEnrollRequestReply`.
    type CreateEnrollRequestReply: ProtoReply + 'static;
    /// `::attestation::FinishEnrollRequest`.
    type FinishEnrollRequest: ProtoRequest + 'static;
    /// `::attestation::FinishEnrollReply`.
    type FinishEnrollReply: ProtoReply + 'static;
    /// `::attestation::CreateCertificateRequestRequest`.
    type CreateCertificateRequestRequest: ProtoRequest + 'static;
    /// `::attestation::CreateCertificateRequestReply`.
    type CreateCertificateRequestReply: ProtoReply + 'static;
    /// `::attestation::FinishCertificateRequestRequest`.
    type FinishCertificateRequestRequest: ProtoRequest + 'static;
    /// `::attestation::FinishCertificateRequestReply`.
    type FinishCertificateRequestReply: ProtoReply + 'static;
    /// `::attestation::EnrollRequest`.
    type EnrollRequest: ProtoRequest + 'static;
    /// `::attestation::EnrollReply`.
    type EnrollReply: ProtoReply + 'static;
    /// `::attestation::GetCertificateRequest`.
    type GetCertificateRequest: ProtoRequest + 'static;
    /// `::attestation::GetCertificateReply`.
    type GetCertificateReply: ProtoReply + 'static;
    /// `::attestation::SignEnterpriseChallengeRequest`.
    type SignEnterpriseChallengeRequest: ProtoRequest + 'static;
    /// `::attestation::SignEnterpriseChallengeReply`.
    type SignEnterpriseChallengeReply: ProtoReply + 'static;
    /// `::attestation::SignSimpleChallengeRequest`.
    type SignSimpleChallengeRequest: ProtoRequest + 'static;
    /// `::attestation::SignSimpleChallengeReply`.
    type SignSimpleChallengeReply: ProtoReply + 'static;
    /// `::attestation::SetKeyPayloadRequest`.
    type SetKeyPayloadRequest: ProtoRequest + 'static;
    /// `::attestation::SetKeyPayloadReply`.
    type SetKeyPayloadReply: ProtoReply + 'static;
    /// `::attestation::DeleteKeysRequest`.
    type DeleteKeysRequest: ProtoRequest + 'static;
    /// `::attestation::DeleteKeysReply`.
    type DeleteKeysReply: ProtoReply + 'static;
    /// `::attestation::ResetIdentityRequest`.
    type ResetIdentityRequest: ProtoRequest + 'static;
    /// `::attestation::ResetIdentityReply`.
    type ResetIdentityReply: ProtoReply + 'static;
    /// `::attestation::GetEnrollmentIdRequest`.
    type GetEnrollmentIdRequest: ProtoRequest + 'static;
    /// `::attestation::GetEnrollmentIdReply`.
    type GetEnrollmentIdReply: ProtoReply + 'static;
    /// `::attestation::GetCertifiedNvIndexRequest`.
    type GetCertifiedNvIndexRequest: ProtoRequest + 'static;
    /// `::attestation::GetCertifiedNvIndexReply`.
    type GetCertifiedNvIndexReply: ProtoReply + 'static;
    /// `::attestation::SignedData`, used by the test interface.
    type SignedData: 'static;
    /// `::attestation::ACAType`, used by the test interface.
    type AcaType: 'static;
    /// `::attestation::CertificateProfile`, used by the test interface.
    type CertificateProfile: 'static;
    /// `::attestation::KeyType`, used by the test interface.
    type KeyType: 'static;
}

/// The D-Bus object proxy of the attestation daemon, and the task runner that the
/// client posts to.
pub trait AttestationProxy {
    /// `ObjectProxy::CallMethod`. `reply` gets the bytes of the response, or `None`
    /// if the call failed. `timeout` is `None` for the default timeout.
    fn call_method(
        &self,
        method_name: &str,
        body: Vec<u8>,
        timeout: Option<TimeDelta>,
        reply: Box<dyn FnOnce(Option<Vec<u8>>)>,
    );

    /// `ObjectProxy::WaitForServiceToBeAvailable`.
    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>);

    /// `SingleThreadTaskRunner::PostTask`: runs `task` later, on the same thread.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

impl<T: AttestationProxy + ?Sized> AttestationProxy for Rc<T> {
    fn call_method(
        &self,
        method_name: &str,
        body: Vec<u8>,
        timeout: Option<TimeDelta>,
        reply: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        (**self).call_method(method_name, body, timeout, reply);
    }

    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>) {
        (**self).wait_for_service_to_be_available(callback);
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        (**self).post_task(task);
    }
}

/// `TestInterface`: the test hooks of the client. The fake client implements it.
/// The implementation of the real client has none.
pub trait TestInterface<M: AttestationMessages> {
    /// `ConfigureEnrollmentPreparations`.
    fn configure_enrollment_preparations(&mut self, is_prepared: bool);
    /// `ConfigureEnrollmentPreparationsSequence`.
    fn configure_enrollment_preparations_sequence(
        &mut self,
        sequence: std::collections::VecDeque<bool>,
    );
    /// `ConfigureEnrollmentPreparationsStatus`.
    fn configure_enrollment_preparations_status(&mut self, status: AttestationStatus);
    /// `mutable_features_reply`.
    fn mutable_features_reply(&mut self) -> &mut M::GetFeaturesReply;
    /// `mutable_status_reply`.
    fn mutable_status_reply(&mut self) -> &mut M::GetStatusReply;
    /// `AllowlistCertificateRequest`.
    fn allowlist_certificate_request(&mut self, request: &M::GetCertificateRequest);
    /// `delete_keys_history`.
    fn delete_keys_history(&self) -> &[M::DeleteKeysRequest];
    /// `ClearDeleteKeysHistory`.
    fn clear_delete_keys_history(&mut self);
    /// `set_enrollment_id_ignore_cache`.
    fn set_enrollment_id_ignore_cache(&mut self, id: &str);
    /// `set_cached_enrollment_id`.
    fn set_cached_enrollment_id(&mut self, id: &str);
    /// `set_enrollment_id_dbus_error_count`.
    fn set_enrollment_id_dbus_error_count(&mut self, count: i32);
    /// `GetMutableKeyInfoReply`.
    fn get_mutable_key_info_reply(
        &mut self,
        username: &str,
        label: &str,
    ) -> &mut M::GetKeyInfoReply;
    /// `set_key_info_dbus_error_count`.
    fn set_key_info_dbus_error_count(&mut self, count: i32);
    /// `key_info_dbus_error_count`.
    fn key_info_dbus_error_count(&self) -> i32;
    /// `VerifySimpleChallengeResponse`.
    fn verify_simple_challenge_response(
        &mut self,
        challenge: &str,
        signed_data: &M::SignedData,
    ) -> bool;
    /// `set_sign_simple_challenge_status`.
    fn set_sign_simple_challenge_status(&mut self, status: AttestationStatus);
    /// `AllowlistSignSimpleChallengeKey`.
    fn allowlist_sign_simple_challenge_key(&mut self, username: &str, label: &str);
    /// `set_sign_status`.
    fn set_sign_status(&mut self, status: AttestationStatus);
    /// `set_register_key_status`.
    fn set_register_key_status(&mut self, status: AttestationStatus);
    /// `AllowlistRegisterKey`.
    fn allowlist_register_key(&mut self, username: &str, label: &str);
    /// `set_sign_enterprise_challenge_status`.
    fn set_sign_enterprise_challenge_status(&mut self, status: AttestationStatus);
    /// `AllowlistSignEnterpriseChallengeKey`.
    fn allowlist_sign_enterprise_challenge_key(
        &mut self,
        request: &M::SignEnterpriseChallengeRequest,
    );
    /// `GetEnterpriseChallengeFakeSignature`.
    fn get_enterprise_challenge_fake_signature(
        &self,
        challenge: &str,
        include_spkac: bool,
    ) -> String;
    /// `set_sign_enterprise_challenge_delay`.
    fn set_sign_enterprise_challenge_delay(&mut self, delay: TimeDelta);
    /// `set_aca_type_for_legacy_flow`.
    fn set_aca_type_for_legacy_flow(&mut self, aca_type: M::AcaType);
    /// `set_enroll_request_status`.
    fn set_enroll_request_status(&mut self, status: AttestationStatus);
    /// `GetFakePcaEnrollRequest`.
    fn get_fake_pca_enroll_request(&self) -> String;
    /// `GetFakePcaEnrollResponse`.
    fn get_fake_pca_enroll_response(&self) -> String;
    /// `AllowlistLegacyCreateCertificateRequest`.
    fn allowlist_legacy_create_certificate_request(
        &mut self,
        username: &str,
        request_origin: &str,
        profile: M::CertificateProfile,
        key_type: M::KeyType,
    );
    /// `set_cert_request_status`.
    fn set_cert_request_status(&mut self, status: AttestationStatus);
    /// `GetFakePcaCertRequest`.
    fn get_fake_pca_cert_request(&self) -> String;
    /// `GetFakePcaCertResponse`.
    fn get_fake_pca_cert_response(&self) -> String;
    /// `GetFakeCertificate`.
    fn get_fake_certificate(&self) -> String;
    /// `set_delete_keys_status`.
    fn set_delete_keys_status(&mut self, status: AttestationStatus);
}

/// `AttestationClient`: the calls to the attestation daemon.
pub trait AttestationClient<M: AttestationMessages> {
    /// `GetKeyInfo`.
    fn get_key_info(
        &self,
        request: &M::GetKeyInfoRequest,
        callback: Box<dyn FnOnce(M::GetKeyInfoReply)>,
    );
    /// `GetEndorsementInfo`.
    fn get_endorsement_info(
        &self,
        request: &M::GetEndorsementInfoRequest,
        callback: Box<dyn FnOnce(M::GetEndorsementInfoReply)>,
    );
    /// `GetAttestationKeyInfo`.
    fn get_attestation_key_info(
        &self,
        request: &M::GetAttestationKeyInfoRequest,
        callback: Box<dyn FnOnce(M::GetAttestationKeyInfoReply)>,
    );
    /// `ActivateAttestationKey`.
    fn activate_attestation_key(
        &self,
        request: &M::ActivateAttestationKeyRequest,
        callback: Box<dyn FnOnce(M::ActivateAttestationKeyReply)>,
    );
    /// `CreateCertifiableKey`.
    fn create_certifiable_key(
        &self,
        request: &M::CreateCertifiableKeyRequest,
        callback: Box<dyn FnOnce(M::CreateCertifiableKeyReply)>,
    );
    /// `Decrypt`.
    fn decrypt(&self, request: &M::DecryptRequest, callback: Box<dyn FnOnce(M::DecryptReply)>);
    /// `Sign`.
    fn sign(&self, request: &M::SignRequest, callback: Box<dyn FnOnce(M::SignReply)>);
    /// `RegisterKeyWithChapsToken`.
    fn register_key_with_chaps_token(
        &self,
        request: &M::RegisterKeyWithChapsTokenRequest,
        callback: Box<dyn FnOnce(M::RegisterKeyWithChapsTokenReply)>,
    );
    /// `GetEnrollmentPreparations`.
    fn get_enrollment_preparations(
        &self,
        request: &M::GetEnrollmentPreparationsRequest,
        callback: Box<dyn FnOnce(M::GetEnrollmentPreparationsReply)>,
    );
    /// `GetFeatures`.
    fn get_features(
        &self,
        request: &M::GetFeaturesRequest,
        callback: Box<dyn FnOnce(M::GetFeaturesReply)>,
    );
    /// `GetStatus`.
    fn get_status(
        &self,
        request: &M::GetStatusRequest,
        callback: Box<dyn FnOnce(M::GetStatusReply)>,
    );
    /// `Verify`.
    fn verify(&self, request: &M::VerifyRequest, callback: Box<dyn FnOnce(M::VerifyReply)>);
    /// `CreateEnrollRequest`.
    fn create_enroll_request(
        &self,
        request: &M::CreateEnrollRequestRequest,
        callback: Box<dyn FnOnce(M::CreateEnrollRequestReply)>,
    );
    /// `FinishEnroll`.
    fn finish_enroll(
        &self,
        request: &M::FinishEnrollRequest,
        callback: Box<dyn FnOnce(M::FinishEnrollReply)>,
    );
    /// `CreateCertificateRequest`.
    fn create_certificate_request(
        &self,
        request: &M::CreateCertificateRequestRequest,
        callback: Box<dyn FnOnce(M::CreateCertificateRequestReply)>,
    );
    /// `FinishCertificateRequest`.
    fn finish_certificate_request(
        &self,
        request: &M::FinishCertificateRequestRequest,
        callback: Box<dyn FnOnce(M::FinishCertificateRequestReply)>,
    );
    /// `Enroll`.
    fn enroll(&self, request: &M::EnrollRequest, callback: Box<dyn FnOnce(M::EnrollReply)>);
    /// `GetCertificate`. Waits up to 80 seconds.
    fn get_certificate(
        &self,
        request: &M::GetCertificateRequest,
        callback: Box<dyn FnOnce(M::GetCertificateReply)>,
    );
    /// `SignEnterpriseChallenge`.
    fn sign_enterprise_challenge(
        &self,
        request: &M::SignEnterpriseChallengeRequest,
        callback: Box<dyn FnOnce(M::SignEnterpriseChallengeReply)>,
    );
    /// `SignSimpleChallenge`.
    fn sign_simple_challenge(
        &self,
        request: &M::SignSimpleChallengeRequest,
        callback: Box<dyn FnOnce(M::SignSimpleChallengeReply)>,
    );
    /// `SetKeyPayload`.
    fn set_key_payload(
        &self,
        request: &M::SetKeyPayloadRequest,
        callback: Box<dyn FnOnce(M::SetKeyPayloadReply)>,
    );
    /// `DeleteKeys`.
    fn delete_keys(
        &self,
        request: &M::DeleteKeysRequest,
        callback: Box<dyn FnOnce(M::DeleteKeysReply)>,
    );
    /// `ResetIdentity`.
    fn reset_identity(
        &self,
        request: &M::ResetIdentityRequest,
        callback: Box<dyn FnOnce(M::ResetIdentityReply)>,
    );
    /// `GetEnrollmentId`.
    fn get_enrollment_id(
        &self,
        request: &M::GetEnrollmentIdRequest,
        callback: Box<dyn FnOnce(M::GetEnrollmentIdReply)>,
    );
    /// `GetCertifiedNvIndex`.
    fn get_certified_nv_index(
        &self,
        request: &M::GetCertifiedNvIndexRequest,
        callback: Box<dyn FnOnce(M::GetCertifiedNvIndexReply)>,
    );
    /// `WaitForServiceToBeAvailable`.
    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>);
    /// `GetTestInterface`. The real client has none, so it returns `None`.
    fn get_test_interface(&mut self) -> Option<&mut dyn TestInterface<M>>;
}

/// `AttestationClient::IsAttestationPrepared`: true if the status is success and
/// one of the keys is prepared.
pub fn is_attestation_prepared<R: EnrollmentPreparationsReply>(reply: &R) -> bool {
    if reply.status() != AttestationStatus::STATUS_SUCCESS {
        return false;
    }
    reply
        .enrollment_preparations()
        .iter()
        .any(|(_, prepared)| *prepared)
}

/// `AttestationClient::GetVerifiedAccessServerType`. `switch_value` is the value of
/// the `attestation-server` switch, which is empty if the switch is not set. The
/// caller reads the command line. An unknown value gives the default server; the C++
/// logs a warning for it, which this crate does not do.
pub fn get_verified_access_server_type(switch_value: &str) -> VaType {
    if switch_value.is_empty() || switch_value == ATTESTATION_SERVER_DEFAULT {
        return VaType::DefaultVa;
    }
    if switch_value == ATTESTATION_SERVER_TEST {
        return VaType::TestVa;
    }
    VaType::DefaultVa
}

/// `ParseProto`: the reply decoded from the response, or `None` if there was no
/// response or it is not a valid message.
pub fn parse_proto<R: ProtoReply>(response: Option<Vec<u8>>) -> Option<R> {
    R::decode(&response?)
}

/// The process-wide client of the C++ (`g_instance`). Here the owner holds the
/// client in this slot, and no static is used.
///
/// `Initialize`, `InitializeFake`, `Shutdown` and `Get` of the C++ are these
/// methods. The constructor of the C++ class sets the instance, and the
/// destructor clears it. The CHECKs of the C++ are `assert!`s, see below.
#[derive(Debug)]
pub struct AttestationClientSlot<C> {
    instance: Option<C>,
}

impl<C> Default for AttestationClientSlot<C> {
    fn default() -> Self {
        Self { instance: None }
    }
}

impl<C> AttestationClientSlot<C> {
    /// Creates an empty slot.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AttestationClient::Initialize`, and `AttestationClient::InitializeFake` with
    /// the fake client passed in.
    ///
    /// # Panics
    ///
    /// Panics if the slot already holds a client. The C++ CHECKs this.
    pub fn initialize(&mut self, client: C) {
        assert!(
            self.instance.is_none(),
            "an attestation client is already set"
        );
        self.instance = Some(client);
    }

    /// `AttestationClient::InitializeFake`: the same as [`Self::initialize`], with
    /// the fake client that the caller creates.
    ///
    /// # Panics
    ///
    /// Panics if the slot already holds a client.
    pub fn initialize_fake(&mut self, fake: C) {
        self.initialize(fake);
    }

    /// `AttestationClient::Get`.
    pub fn get(&self) -> Option<&C> {
        self.instance.as_ref()
    }

    /// `AttestationClient::Get`, for the client's `&mut` methods.
    pub fn get_mut(&mut self) -> Option<&mut C> {
        self.instance.as_mut()
    }

    /// `AttestationClient::Shutdown`: removes the client.
    ///
    /// # Panics
    ///
    /// Panics if the slot is empty. The C++ CHECKs this.
    pub fn shutdown(&mut self) {
        assert!(
            self.instance.is_some(),
            "no attestation client to shut down"
        );
        self.instance = None;
    }
}

/// `AttestationClientImpl`: the client that talks to the daemon through the
/// proxy.
pub struct AttestationClientImpl<M, P> {
    state: Rc<State<P>>,
    messages: PhantomData<M>,
}

struct State<P> {
    proxy: P,
}

impl<M: AttestationMessages, P: AttestationProxy + 'static> AttestationClientImpl<M, P> {
    /// `AttestationClientImpl::Init`: creates the client on `proxy`.
    pub fn new(proxy: P) -> Self {
        Self {
            state: Rc::new(State { proxy }),
            messages: PhantomData,
        }
    }

    /// `CallProtoMethodWithTimeout`.
    fn call_proto_method_with_timeout<Req, Rep>(
        state: &Rc<State<P>>,
        method_name: &str,
        timeout: Option<TimeDelta>,
        request: &Req,
        callback: Box<dyn FnOnce(Rep)>,
    ) where
        Req: ProtoRequest,
        Rep: ProtoReply + 'static,
    {
        let Some(body) = request.encode() else {
            // The reply is posted, as the C++ posts it, and it has no weak reference.
            let mut reply = Rep::default();
            reply.set_status(AttestationStatus::STATUS_INVALID_PARAMETER);
            state.proxy.post_task(Box::new(move || callback(reply)));
            return;
        };
        let weak: Weak<State<P>> = Rc::downgrade(state);
        state.proxy.call_method(
            method_name,
            body,
            timeout,
            Box::new(move |response| {
                if weak.upgrade().is_some() {
                    handle_response(callback, response);
                }
            }),
        );
    }

    /// `CallProtoMethod`: with the default timeout.
    fn call_proto_method<Req, Rep>(
        state: &Rc<State<P>>,
        method_name: &str,
        request: &Req,
        callback: Box<dyn FnOnce(Rep)>,
    ) where
        Req: ProtoRequest,
        Rep: ProtoReply + 'static,
    {
        Self::call_proto_method_with_timeout(state, method_name, None, request, callback);
    }
}

/// `HandleResponse`. A response that does not parse gives an empty reply with
/// `STATUS_DBUS_ERROR`. The C++ keeps the fields that were parsed before the error,
/// which this port does not, see the module documentation.
fn handle_response<Rep: ProtoReply>(callback: Box<dyn FnOnce(Rep)>, response: Option<Vec<u8>>) {
    let reply = match parse_proto::<Rep>(response) {
        Some(reply) => reply,
        None => {
            let mut reply = Rep::default();
            reply.set_status(AttestationStatus::STATUS_DBUS_ERROR);
            reply
        }
    };
    callback(reply);
}

impl<M: AttestationMessages, P: AttestationProxy + 'static> AttestationClient<M>
    for AttestationClientImpl<M, P>
{
    fn get_key_info(
        &self,
        request: &M::GetKeyInfoRequest,
        callback: Box<dyn FnOnce(M::GetKeyInfoReply)>,
    ) {
        Self::call_proto_method(&self.state, method::GET_KEY_INFO, request, callback);
    }

    fn get_endorsement_info(
        &self,
        request: &M::GetEndorsementInfoRequest,
        callback: Box<dyn FnOnce(M::GetEndorsementInfoReply)>,
    ) {
        Self::call_proto_method(&self.state, method::GET_ENDORSEMENT_INFO, request, callback);
    }

    fn get_attestation_key_info(
        &self,
        request: &M::GetAttestationKeyInfoRequest,
        callback: Box<dyn FnOnce(M::GetAttestationKeyInfoReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::GET_ATTESTATION_KEY_INFO,
            request,
            callback,
        );
    }

    fn activate_attestation_key(
        &self,
        request: &M::ActivateAttestationKeyRequest,
        callback: Box<dyn FnOnce(M::ActivateAttestationKeyReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::ACTIVATE_ATTESTATION_KEY,
            request,
            callback,
        );
    }

    fn create_certifiable_key(
        &self,
        request: &M::CreateCertifiableKeyRequest,
        callback: Box<dyn FnOnce(M::CreateCertifiableKeyReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::CREATE_CERTIFIABLE_KEY,
            request,
            callback,
        );
    }

    fn decrypt(&self, request: &M::DecryptRequest, callback: Box<dyn FnOnce(M::DecryptReply)>) {
        Self::call_proto_method(&self.state, method::DECRYPT, request, callback);
    }

    fn sign(&self, request: &M::SignRequest, callback: Box<dyn FnOnce(M::SignReply)>) {
        Self::call_proto_method(&self.state, method::SIGN, request, callback);
    }

    fn register_key_with_chaps_token(
        &self,
        request: &M::RegisterKeyWithChapsTokenRequest,
        callback: Box<dyn FnOnce(M::RegisterKeyWithChapsTokenReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::REGISTER_KEY_WITH_CHAPS_TOKEN,
            request,
            callback,
        );
    }

    fn get_enrollment_preparations(
        &self,
        request: &M::GetEnrollmentPreparationsRequest,
        callback: Box<dyn FnOnce(M::GetEnrollmentPreparationsReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::GET_ENROLLMENT_PREPARATIONS,
            request,
            callback,
        );
    }

    fn get_features(
        &self,
        request: &M::GetFeaturesRequest,
        callback: Box<dyn FnOnce(M::GetFeaturesReply)>,
    ) {
        Self::call_proto_method(&self.state, method::GET_FEATURES, request, callback);
    }

    fn get_status(
        &self,
        request: &M::GetStatusRequest,
        callback: Box<dyn FnOnce(M::GetStatusReply)>,
    ) {
        Self::call_proto_method(&self.state, method::GET_STATUS, request, callback);
    }

    fn verify(&self, request: &M::VerifyRequest, callback: Box<dyn FnOnce(M::VerifyReply)>) {
        Self::call_proto_method(&self.state, method::VERIFY, request, callback);
    }

    fn create_enroll_request(
        &self,
        request: &M::CreateEnrollRequestRequest,
        callback: Box<dyn FnOnce(M::CreateEnrollRequestReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::CREATE_ENROLL_REQUEST,
            request,
            callback,
        );
    }

    fn finish_enroll(
        &self,
        request: &M::FinishEnrollRequest,
        callback: Box<dyn FnOnce(M::FinishEnrollReply)>,
    ) {
        Self::call_proto_method(&self.state, method::FINISH_ENROLL, request, callback);
    }

    fn create_certificate_request(
        &self,
        request: &M::CreateCertificateRequestRequest,
        callback: Box<dyn FnOnce(M::CreateCertificateRequestReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::CREATE_CERTIFICATE_REQUEST,
            request,
            callback,
        );
    }

    fn finish_certificate_request(
        &self,
        request: &M::FinishCertificateRequestRequest,
        callback: Box<dyn FnOnce(M::FinishCertificateRequestReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::FINISH_CERTIFICATE_REQUEST,
            request,
            callback,
        );
    }

    fn enroll(&self, request: &M::EnrollRequest, callback: Box<dyn FnOnce(M::EnrollReply)>) {
        Self::call_proto_method(&self.state, method::ENROLL, request, callback);
    }

    fn get_certificate(
        &self,
        request: &M::GetCertificateRequest,
        callback: Box<dyn FnOnce(M::GetCertificateReply)>,
    ) {
        Self::call_proto_method_with_timeout(
            &self.state,
            method::GET_CERTIFICATE,
            Some(GET_CERTIFICATE_TIMEOUT),
            request,
            callback,
        );
    }

    fn sign_enterprise_challenge(
        &self,
        request: &M::SignEnterpriseChallengeRequest,
        callback: Box<dyn FnOnce(M::SignEnterpriseChallengeReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::SIGN_ENTERPRISE_CHALLENGE,
            request,
            callback,
        );
    }

    fn sign_simple_challenge(
        &self,
        request: &M::SignSimpleChallengeRequest,
        callback: Box<dyn FnOnce(M::SignSimpleChallengeReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::SIGN_SIMPLE_CHALLENGE,
            request,
            callback,
        );
    }

    fn set_key_payload(
        &self,
        request: &M::SetKeyPayloadRequest,
        callback: Box<dyn FnOnce(M::SetKeyPayloadReply)>,
    ) {
        Self::call_proto_method(&self.state, method::SET_KEY_PAYLOAD, request, callback);
    }

    fn delete_keys(
        &self,
        request: &M::DeleteKeysRequest,
        callback: Box<dyn FnOnce(M::DeleteKeysReply)>,
    ) {
        Self::call_proto_method(&self.state, method::DELETE_KEYS, request, callback);
    }

    fn reset_identity(
        &self,
        request: &M::ResetIdentityRequest,
        callback: Box<dyn FnOnce(M::ResetIdentityReply)>,
    ) {
        Self::call_proto_method(&self.state, method::RESET_IDENTITY, request, callback);
    }

    fn get_enrollment_id(
        &self,
        request: &M::GetEnrollmentIdRequest,
        callback: Box<dyn FnOnce(M::GetEnrollmentIdReply)>,
    ) {
        Self::call_proto_method(&self.state, method::GET_ENROLLMENT_ID, request, callback);
    }

    fn get_certified_nv_index(
        &self,
        request: &M::GetCertifiedNvIndexRequest,
        callback: Box<dyn FnOnce(M::GetCertifiedNvIndexReply)>,
    ) {
        Self::call_proto_method(
            &self.state,
            method::GET_CERTIFIED_NV_INDEX,
            request,
            callback,
        );
    }

    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>) {
        self.state.proxy.wait_for_service_to_be_available(callback);
    }

    fn get_test_interface(&mut self) -> Option<&mut dyn TestInterface<M>> {
        None
    }
}

#[cfg(test)]
#[path = "attestation_client_tests.rs"]
mod tests;
