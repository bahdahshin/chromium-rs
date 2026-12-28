// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow.{h,cc}`: the
//! interface of the attestation flow, the server proxy interface, and
//! [`AttestationFlowLegacy`], which runs the enrollment and certificate
//! request as a chain of callbacks.
//!
//! The attestation daemon is reached through [`FlowAttestationClient`], which
//! has exactly the calls this flow makes. The proto messages are plain structs
//! in [`messages`], because `interface.proto` is not in the tree.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromeos_ash_s14::attestation_client::AttestationStatus as ProtoStatus;
use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile, AttestationKeyType, AttestationStatus, PrivacyCaType,
};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use components_user_manager_s1::account_id::AccountId;

/// The proto messages of `interface.proto` and `attestation_ca.proto` that the
/// flow reads and writes. Only the fields that the flow uses are here.
pub mod messages {
    use super::ProtoStatus;

    /// `::attestation::CertificateProfile`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CertificateProfile {
        EnterpriseMachine,
        EnterpriseUser,
        ContentProtection,
        EnterpriseEnrollment,
        SoftBind,
        DeviceSetup,
        DeviceTrustUser,
        BeamDevice,
    }

    /// `::attestation::KeyType`: the crypto type of the key.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum KeyType {
        Rsa,
        Ecc,
    }

    /// `::attestation::ACAType`: the Privacy CA server.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum AcaType {
        Default,
        Test,
    }

    /// `::attestation::DeviceSetupCertificateRequestMetadata`. Both fields are
    /// proto fields that hold binary data, so they are bytes.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct DeviceSetupCertificateRequestMetadata {
        pub id: Vec<u8>,
        pub content_binding: Vec<u8>,
    }

    /// `::attestation::GetStatusRequest`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetStatusRequest {
        pub extended_status: bool,
    }

    /// `::attestation::GetStatusReply`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetStatusReply {
        pub status: ProtoStatus,
        pub enrolled: bool,
        pub verified_boot: bool,
    }

    /// `::attestation::GetFeaturesReply`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetFeaturesReply {
        pub status: ProtoStatus,
        pub is_available: bool,
    }

    /// `::attestation::GetEnrollmentPreparationsRequest`. `aca_type` is unset
    /// when `None`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetEnrollmentPreparationsRequest {
        pub aca_type: Option<AcaType>,
    }

    /// `::attestation::GetEnrollmentPreparationsReply`. `enrollment_preparations`
    /// is the map from the ACA type to whether it is prepared.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetEnrollmentPreparationsReply {
        pub status: ProtoStatus,
        pub enrollment_preparations: Vec<(AcaType, bool)>,
    }

    /// `::attestation::CreateEnrollRequestRequest`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CreateEnrollRequestRequest {
        pub aca_type: AcaType,
    }

    /// `::attestation::CreateEnrollRequestReply`. `pca_request` is bytes.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct CreateEnrollRequestReply {
        pub status: ProtoStatus,
        pub pca_request: Vec<u8>,
    }

    /// `::attestation::FinishEnrollRequest`. `pca_response` is bytes.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct FinishEnrollRequest {
        pub pca_response: Vec<u8>,
        pub aca_type: AcaType,
    }

    /// `::attestation::FinishEnrollReply`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct FinishEnrollReply {
        pub status: ProtoStatus,
    }

    /// `::attestation::CreateCertificateRequestRequest`. `username` is set only
    /// for user keys.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CreateCertificateRequestRequest {
        pub username: Option<String>,
        pub certificate_profile: CertificateProfile,
        pub request_origin: String,
        pub key_type: KeyType,
        pub aca_type: AcaType,
        pub device_setup_certificate_request_metadata:
            Option<DeviceSetupCertificateRequestMetadata>,
    }

    /// `::attestation::CreateCertificateRequestReply`. `pca_request` is bytes.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct CreateCertificateRequestReply {
        pub status: ProtoStatus,
        pub pca_request: Vec<u8>,
    }

    /// `::attestation::GetKeyInfoRequest`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetKeyInfoRequest {
        pub username: Option<String>,
        pub key_label: String,
    }

    /// `::attestation::GetKeyInfoReply`. `certificate` is a PEM text.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetKeyInfoReply {
        pub status: ProtoStatus,
        pub certificate: String,
    }

    /// `::attestation::FinishCertificateRequestRequest`. `pca_response` is
    /// bytes.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct FinishCertificateRequestRequest {
        pub username: Option<String>,
        pub key_label: String,
        pub pca_response: Vec<u8>,
    }

    /// `::attestation::FinishCertificateRequestReply`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct FinishCertificateRequestReply {
        pub status: ProtoStatus,
        pub certificate: String,
    }

    /// `::attestation::GetCertificateRequest`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct GetCertificateRequest {
        pub aca_type: AcaType,
        pub certificate_profile: CertificateProfile,
        pub request_origin: String,
        pub username: Option<String>,
        pub key_type: KeyType,
        pub key_label: String,
        pub shall_trigger_enrollment: bool,
        pub forced: bool,
        pub device_setup_certificate_request_metadata:
            Option<DeviceSetupCertificateRequestMetadata>,
    }

    /// `::attestation::GetCertificateReply`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct GetCertificateReply {
        pub status: ProtoStatus,
        pub certificate: String,
    }
}

use messages::{
    AcaType, CertificateProfile, CreateCertificateRequestReply, CreateCertificateRequestRequest,
    CreateEnrollRequestReply, CreateEnrollRequestRequest, DeviceSetupCertificateRequestMetadata,
    FinishCertificateRequestReply, FinishCertificateRequestRequest, FinishEnrollReply,
    FinishEnrollRequest, GetCertificateReply, GetCertificateRequest,
    GetEnrollmentPreparationsReply, GetEnrollmentPreparationsRequest, GetFeaturesReply,
    GetKeyInfoReply, GetKeyInfoRequest, GetStatusReply, GetStatusRequest, KeyType,
};

/// `AttestationFlow::CertificateCallback`: the status and the PEM chain.
pub type CertificateCallback = Box<dyn FnOnce(AttestationStatus, String)>;

/// The callback of [`ServerProxy::send_enroll_request`] and
/// [`ServerProxy::send_certificate_request`]: success, and the response bytes.
pub type DataCallback = Box<dyn FnOnce(bool, Vec<u8>)>;

/// The callback of [`ServerProxy::check_if_any_proxy_present`].
pub type ProxyPresenceCallback = Box<dyn FnOnce(bool)>;

/// `AttestationFlow::CertProfileSpecificData`: the `std::variant` of the
/// profile specific request data. The only alternative is the device setup
/// metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CertProfileSpecificData {
    DeviceSetup(DeviceSetupCertificateRequestMetadata),
}

/// `ServerProxy`: the interface for access to the Privacy CA server.
pub trait ServerProxy {
    /// `SendEnrollRequest`: forwards the request as-is to the server.
    fn send_enroll_request(&self, request: &[u8], on_response: DataCallback);

    /// `SendCertificateRequest`: forwards the request as-is to the server.
    fn send_certificate_request(&self, request: &[u8], on_response: DataCallback);

    /// `GetType`. The default is the default Privacy CA.
    fn get_type(&self) -> PrivacyCaType {
        PrivacyCaType::DefaultPca
    }

    /// `CheckIfAnyProxyPresent`: looks ahead whether a request uses a proxy. In
    /// case of an error the implementation reports `true`, as the C++ comment
    /// says.
    fn check_if_any_proxy_present(&self, callback: ProxyPresenceCallback);
}

/// The calls of the attestation daemon that the flows make. This is the
/// `AttestationClient` of the C++, with only the methods that the flows use.
pub trait FlowAttestationClient {
    /// `GetStatus`.
    fn get_status(&self, request: GetStatusRequest, callback: Box<dyn FnOnce(GetStatusReply)>);
    /// `GetFeatures`.
    fn get_features(&self, callback: Box<dyn FnOnce(GetFeaturesReply)>);
    /// `GetEnrollmentPreparations`.
    fn get_enrollment_preparations(
        &self,
        request: GetEnrollmentPreparationsRequest,
        callback: Box<dyn FnOnce(GetEnrollmentPreparationsReply)>,
    );
    /// `CreateEnrollRequest`.
    fn create_enroll_request(
        &self,
        request: CreateEnrollRequestRequest,
        callback: Box<dyn FnOnce(CreateEnrollRequestReply)>,
    );
    /// `FinishEnroll`.
    fn finish_enroll(
        &self,
        request: FinishEnrollRequest,
        callback: Box<dyn FnOnce(FinishEnrollReply)>,
    );
    /// `CreateCertificateRequest`.
    fn create_certificate_request(
        &self,
        request: CreateCertificateRequestRequest,
        callback: Box<dyn FnOnce(CreateCertificateRequestReply)>,
    );
    /// `FinishCertificateRequest`.
    fn finish_certificate_request(
        &self,
        request: FinishCertificateRequestRequest,
        callback: Box<dyn FnOnce(FinishCertificateRequestReply)>,
    );
    /// `GetKeyInfo`.
    fn get_key_info(&self, request: GetKeyInfoRequest, callback: Box<dyn FnOnce(GetKeyInfoReply)>);
    /// `GetCertificate`, which the integrated flow uses.
    fn get_certificate(
        &self,
        request: GetCertificateRequest,
        callback: Box<dyn FnOnce(GetCertificateReply)>,
    );
}

/// Everything a flow needs from its environment. The clones share the client,
/// the task queue, the clock and the histograms.
#[derive(Clone)]
pub struct FlowEnv {
    /// The attestation daemon. The C++ reads `AttestationClient::Get()`.
    pub client: Rc<dyn FlowAttestationClient>,
    /// Runs the retries that the C++ posts to the current task runner.
    pub queue: TaskQueue,
    /// `base::TimeTicks::Now()`.
    pub clock: Rc<dyn Clock>,
    /// The histograms that the integrated flow records into.
    pub histograms: Histograms,
    /// `cryptohome::Identification(account_id).id()`, which is `GetCryptohomeId()`.
    pub cryptohome_id: Rc<dyn Fn(&AccountId) -> String>,
}

/// `AttestationFlow::EnrollState` (protected in the C++).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnrollState {
    /// Attestation is not available on this device.
    NotAvailable,
    /// Attestation enrollment failed.
    Error,
    /// Attestation is enrolled.
    Enrolled,
}

/// The callback of the enrollment phase.
pub(crate) type EnrollCallback = Box<dyn FnOnce(EnrollState)>;

/// `AttestationFlow`: the interface of the message flow for attestation tasks.
pub trait AttestationFlow {
    /// `GetCertificate`. Gets an attestation certificate for a hardware-protected
    /// key. The callback gets the status and the PEM chain.
    ///
    /// `key_name` must not be empty (`DCHECK`).
    #[allow(clippy::too_many_arguments)]
    fn get_certificate(
        &self,
        certificate_profile: AttestationCertificateProfile,
        account_id: &AccountId,
        request_origin: &str,
        force_new_key: bool,
        key_crypto_type: KeyType,
        key_name: &str,
        profile_specific_data: Option<CertProfileSpecificData>,
        callback: CertificateCallback,
    );
}

/// `AttestationFlow::GetKeyTypeForProfile`: the attestation key type for a
/// certificate profile.
pub fn get_key_type_for_profile(
    certificate_profile: AttestationCertificateProfile,
) -> AttestationKeyType {
    match certificate_profile {
        AttestationCertificateProfile::ProfileEnterpriseMachineCertificate
        | AttestationCertificateProfile::ProfileEnterpriseEnrollmentCertificate
        | AttestationCertificateProfile::ProfileDeviceSetupCertificate
        | AttestationCertificateProfile::ProfileDeviceTrustUserCertificate
        | AttestationCertificateProfile::ProfileBeamDeviceCertificate => {
            AttestationKeyType::KeyDevice
        }
        AttestationCertificateProfile::ProfileEnterpriseUserCertificate
        | AttestationCertificateProfile::ProfileContentProtectionCertificate
        | AttestationCertificateProfile::ProfileSoftBindCertificate => AttestationKeyType::KeyUser,
    }
}

/// The proto `CertificateProfile` of a profile.
pub(crate) fn to_proto_profile(profile: AttestationCertificateProfile) -> CertificateProfile {
    match profile {
        AttestationCertificateProfile::ProfileEnterpriseMachineCertificate => {
            CertificateProfile::EnterpriseMachine
        }
        AttestationCertificateProfile::ProfileEnterpriseUserCertificate => {
            CertificateProfile::EnterpriseUser
        }
        AttestationCertificateProfile::ProfileContentProtectionCertificate => {
            CertificateProfile::ContentProtection
        }
        AttestationCertificateProfile::ProfileEnterpriseEnrollmentCertificate => {
            CertificateProfile::EnterpriseEnrollment
        }
        AttestationCertificateProfile::ProfileSoftBindCertificate => CertificateProfile::SoftBind,
        AttestationCertificateProfile::ProfileDeviceSetupCertificate => {
            CertificateProfile::DeviceSetup
        }
        AttestationCertificateProfile::ProfileDeviceTrustUserCertificate => {
            CertificateProfile::DeviceTrustUser
        }
        AttestationCertificateProfile::ProfileBeamDeviceCertificate => {
            CertificateProfile::BeamDevice
        }
    }
}

/// `ToAcaType`: the ACA type of a Privacy CA type.
pub(crate) fn to_aca_type(pca: PrivacyCaType) -> AcaType {
    match pca {
        PrivacyCaType::DefaultPca => AcaType::Default,
        PrivacyCaType::TestPca => AcaType::Test,
    }
}

/// `AttestationClient::IsAttestationPrepared` for the reply of
/// `GetEnrollmentPreparations`: success, and one of the keys is prepared.
pub(crate) fn is_attestation_prepared(reply: &GetEnrollmentPreparationsReply) -> bool {
    reply.status == ProtoStatus::STATUS_SUCCESS
        && reply
            .enrollment_preparations
            .iter()
            .any(|(_, prepared)| *prepared)
}

/// The metadata of a request. For `DEVICE_SETUP_CERTIFICATE` it must be given
/// (`DCHECK` in the C++, `debug_assert` here). Without it, this returns `Err`,
/// and the caller reports a failure.
pub(crate) fn device_setup_metadata(
    profile: CertificateProfile,
    data: Option<&CertProfileSpecificData>,
) -> Result<Option<DeviceSetupCertificateRequestMetadata>, ()> {
    if profile != CertificateProfile::DeviceSetup {
        return Ok(None);
    }
    match data {
        Some(CertProfileSpecificData::DeviceSetup(metadata)) => Ok(Some(metadata.clone())),
        None => {
            debug_assert!(
                false,
                "profile_specific_data must be provided for DEVICE_SETUP_CERTIFICATE"
            );
            Err(())
        }
    }
}

/// Binds a callback to a flow object the way a `base::WeakPtr` binds it: when
/// the object is gone, the callback is dropped and does not run.
pub(crate) fn bind<S: 'static, T: 'static>(
    weak: &Weak<S>,
    f: impl FnOnce(&Rc<S>, T) + 'static,
) -> Box<dyn FnOnce(T)> {
    let weak = weak.clone();
    Box::new(move |value| {
        if let Some(strong) = weak.upgrade() {
            f(&strong, value);
        }
    })
}

/// [`bind`] for a callback with two arguments.
pub(crate) fn bind2<S: 'static, A: 'static, B: 'static>(
    weak: &Weak<S>,
    f: impl FnOnce(&Rc<S>, A, B) + 'static,
) -> Box<dyn FnOnce(A, B)> {
    let weak = weak.clone();
    Box::new(move |a, b| {
        if let Some(strong) = weak.upgrade() {
            f(&strong, a, b);
        }
    })
}

/// The arguments of one `GetCertificate` call, kept together for the callbacks.
#[derive(Clone)]
pub(crate) struct CertParams {
    pub certificate_profile: AttestationCertificateProfile,
    pub account_id: AccountId,
    pub request_origin: String,
    pub key_crypto_type: KeyType,
    pub key_name: String,
    pub profile_specific_data: Option<CertProfileSpecificData>,
}

/// `kReadyTimeoutInSeconds`.
const READY_TIMEOUT_IN_SECONDS: i64 = 60;

/// `kRetryDelayInMilliseconds`.
const RETRY_DELAY_IN_MILLISECONDS: i64 = 300;

/// `AttestationFlowLegacy`: implements the message flow for attestation tasks.
/// It coordinates messages between the attestation daemon and the Privacy CA
/// server. This class is not thread safe.
pub struct AttestationFlowLegacy {
    inner: Rc<LegacyInner>,
}

struct LegacyInner {
    env: FlowEnv,
    server_proxy: Box<dyn ServerProxy>,
    ready_timeout: Cell<TimeDelta>,
    retry_delay: Cell<TimeDelta>,
}

impl AttestationFlowLegacy {
    /// `AttestationFlowLegacy(std::unique_ptr<ServerProxy>)`. The C++ takes the
    /// client from `AttestationClient::Get()`; here it comes from `env`.
    pub fn new(env: FlowEnv, server_proxy: Box<dyn ServerProxy>) -> Self {
        Self {
            inner: Rc::new(LegacyInner {
                env,
                server_proxy,
                ready_timeout: Cell::new(TimeDelta::from_secs(READY_TIMEOUT_IN_SECONDS)),
                retry_delay: Cell::new(TimeDelta::from_millis(RETRY_DELAY_IN_MILLISECONDS)),
            }),
        }
    }

    /// `set_ready_timeout`: the time to wait for attestation to be ready.
    pub fn set_ready_timeout(&self, ready_timeout: TimeDelta) {
        self.inner.ready_timeout.set(ready_timeout);
    }

    /// `ready_timeout`.
    pub fn ready_timeout(&self) -> TimeDelta {
        self.inner.ready_timeout.get()
    }

    /// `set_retry_delay`.
    pub fn set_retry_delay(&self, retry_delay: TimeDelta) {
        self.inner.retry_delay.set(retry_delay);
    }

    /// `retry_delay`.
    pub fn retry_delay(&self) -> TimeDelta {
        self.inner.retry_delay.get()
    }
}

impl AttestationFlow for AttestationFlowLegacy {
    fn get_certificate(
        &self,
        certificate_profile: AttestationCertificateProfile,
        account_id: &AccountId,
        request_origin: &str,
        force_new_key: bool,
        key_crypto_type: KeyType,
        key_name: &str,
        profile_specific_data: Option<CertProfileSpecificData>,
        callback: CertificateCallback,
    ) {
        debug_assert!(!key_name.is_empty());
        let params = CertParams {
            certificate_profile,
            account_id: account_id.clone(),
            request_origin: request_origin.to_owned(),
            key_crypto_type,
            key_name: key_name.to_owned(),
            profile_specific_data,
        };
        // If this device has not enrolled with the Privacy CA, enroll first.
        // Once enrolled, the certificate request can proceed.
        let start = bind(
            &Rc::downgrade(&self.inner),
            move |this: &Rc<LegacyInner>, state: EnrollState| {
                this.start_certificate_request(params, force_new_key, callback, state);
            },
        );
        let weak = Rc::downgrade(&self.inner);
        self.inner.env.client.get_status(
            GetStatusRequest {
                extended_status: true,
            },
            bind(
                &weak,
                move |this: &Rc<LegacyInner>, reply: GetStatusReply| {
                    this.on_enrollment_check_complete(certificate_profile, start, reply);
                },
            ),
        );
    }
}

impl LegacyInner {
    fn weak(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `OnEnrollmentCheckComplete`.
    fn on_enrollment_check_complete(
        self: &Rc<Self>,
        certificate_profile: AttestationCertificateProfile,
        callback: EnrollCallback,
        reply: GetStatusReply,
    ) {
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            callback(EnrollState::Error);
            return;
        }
        if reply.enrolled {
            callback(EnrollState::Enrolled);
            return;
        }
        // The verified boot state is required for soft bind certificates.
        if certificate_profile == AttestationCertificateProfile::ProfileSoftBindCertificate
            && !reply.verified_boot
        {
            callback(EnrollState::Error);
            return;
        }
        // The device is not enrolled; check if it supports attestation.
        self.get_features(callback);
    }

    /// `GetFeatures`.
    fn get_features(self: &Rc<Self>, callback: EnrollCallback) {
        self.env.client.get_features(bind(
            &self.weak(),
            move |this: &Rc<LegacyInner>, reply: GetFeaturesReply| {
                this.on_get_features_complete(callback, reply);
            },
        ));
    }

    /// `OnGetFeaturesComplete`.
    fn on_get_features_complete(
        self: &Rc<Self>,
        callback: EnrollCallback,
        reply: GetFeaturesReply,
    ) {
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            callback(EnrollState::Error);
            return;
        }
        if reply.is_available {
            // Check if the device is enrollment prepared.
            let end_time = self.env.clock.now_ticks() + self.ready_timeout.get();
            self.wait_for_attestation_prepared(end_time, callback);
        } else {
            callback(EnrollState::NotAvailable);
        }
    }

    /// `WaitForAttestationPrepared`.
    fn wait_for_attestation_prepared(
        self: &Rc<Self>,
        end_time: chromium_base::time::TimeTicks,
        callback: EnrollCallback,
    ) {
        self.env.client.get_enrollment_preparations(
            GetEnrollmentPreparationsRequest::default(),
            bind(
                &self.weak(),
                move |this: &Rc<LegacyInner>, reply: GetEnrollmentPreparationsReply| {
                    this.on_prepared_check_complete(end_time, callback, reply);
                },
            ),
        );
    }

    /// `OnPreparedCheckComplete`.
    fn on_prepared_check_complete(
        self: &Rc<Self>,
        end_time: chromium_base::time::TimeTicks,
        callback: EnrollCallback,
        reply: GetEnrollmentPreparationsReply,
    ) {
        if is_attestation_prepared(&reply) {
            // Get the attestation service to create a Privacy CA enrollment request.
            self.env.client.create_enroll_request(
                CreateEnrollRequestRequest {
                    aca_type: to_aca_type(self.server_proxy.get_type()),
                },
                bind(
                    &self.weak(),
                    move |this: &Rc<LegacyInner>, reply: CreateEnrollRequestReply| {
                        this.send_enroll_request_to_pca(callback, reply);
                    },
                ),
            );
            return;
        }

        if self.env.clock.now_ticks() < end_time {
            // Not prepared yet: check again after the retry delay.
            let weak = self.weak();
            let delay = self.retry_delay.get();
            let _task = self.env.queue.post_delayed(delay, move || {
                if let Some(this) = weak.upgrade() {
                    this.wait_for_attestation_prepared(end_time, callback);
                }
            });
            return;
        }

        callback(EnrollState::Error);
    }

    /// `SendEnrollRequestToPCA`.
    fn send_enroll_request_to_pca(
        self: &Rc<Self>,
        callback: EnrollCallback,
        reply: CreateEnrollRequestReply,
    ) {
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            callback(EnrollState::Error);
            return;
        }
        // Send the request to the Privacy CA.
        self.server_proxy.send_enroll_request(
            &reply.pca_request,
            bind2(
                &self.weak(),
                move |this: &Rc<LegacyInner>, success: bool, data: Vec<u8>| {
                    this.send_enroll_response_to_daemon(callback, success, data);
                },
            ),
        );
    }

    /// `SendEnrollResponseToDaemon`.
    fn send_enroll_response_to_daemon(
        self: &Rc<Self>,
        callback: EnrollCallback,
        success: bool,
        data: Vec<u8>,
    ) {
        if !success {
            callback(EnrollState::Error);
            return;
        }
        // Forward the response to the attestation service to complete enrollment.
        self.env.client.finish_enroll(
            FinishEnrollRequest {
                pca_response: data,
                aca_type: to_aca_type(self.server_proxy.get_type()),
            },
            bind(
                &self.weak(),
                move |this: &Rc<LegacyInner>, reply: FinishEnrollReply| {
                    this.on_enroll_complete(callback, reply);
                },
            ),
        );
    }

    /// `OnEnrollComplete`.
    fn on_enroll_complete(self: &Rc<Self>, callback: EnrollCallback, reply: FinishEnrollReply) {
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            callback(EnrollState::Error);
            return;
        }
        callback(EnrollState::Enrolled);
    }

    /// `StartCertificateRequest`.
    fn start_certificate_request(
        self: &Rc<Self>,
        params: CertParams,
        generate_new_key: bool,
        callback: CertificateCallback,
        enroll_state: EnrollState,
    ) {
        match enroll_state {
            EnrollState::Error => {
                callback(AttestationStatus::UnspecifiedFailure, String::new());
                return;
            }
            EnrollState::NotAvailable => {
                callback(AttestationStatus::NotAvailable, String::new());
                return;
            }
            EnrollState::Enrolled => {}
        }

        let key_type = get_key_type_for_profile(params.certificate_profile);
        let username = |account_id: &AccountId| (self.env.cryptohome_id)(account_id);
        if generate_new_key {
            // Get the attestation service to create a Privacy CA certificate request.
            let attestation_profile = to_proto_profile(params.certificate_profile);
            let Ok(metadata) =
                device_setup_metadata(attestation_profile, params.profile_specific_data.as_ref())
            else {
                callback(AttestationStatus::UnspecifiedFailure, String::new());
                return;
            };
            let request = CreateCertificateRequestRequest {
                username: (key_type == AttestationKeyType::KeyUser)
                    .then(|| username(&params.account_id)),
                certificate_profile: attestation_profile,
                request_origin: params.request_origin.clone(),
                key_type: params.key_crypto_type,
                aca_type: to_aca_type(self.server_proxy.get_type()),
                device_setup_certificate_request_metadata: metadata,
            };
            let key_name = params.key_name.clone();
            let account_id = params.account_id.clone();
            self.env.client.create_certificate_request(
                request,
                bind(
                    &self.weak(),
                    move |this: &Rc<LegacyInner>, reply: CreateCertificateRequestReply| {
                        this.send_certificate_request_to_pca(
                            key_type, account_id, key_name, callback, reply,
                        );
                    },
                ),
            );
            return;
        }

        let request = GetKeyInfoRequest {
            username: (key_type == AttestationKeyType::KeyUser)
                .then(|| username(&params.account_id)),
            key_label: params.key_name.clone(),
        };
        self.env.client.get_key_info(
            request,
            bind(
                &self.weak(),
                move |this: &Rc<LegacyInner>, reply: GetKeyInfoReply| {
                    this.on_get_key_info_complete(params, callback, reply);
                },
            ),
        );
    }

    /// `OnGetKeyInfoComplete`. An existing key gives its certificate. A key that
    /// does not exist gets a new certificate request.
    fn on_get_key_info_complete(
        self: &Rc<Self>,
        params: CertParams,
        callback: CertificateCallback,
        reply: GetKeyInfoReply,
    ) {
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            callback(AttestationStatus::Success, reply.certificate);
            return;
        }
        if reply.status == ProtoStatus::STATUS_INVALID_PARAMETER {
            self.start_certificate_request(params, true, callback, EnrollState::Enrolled);
            return;
        }
        callback(AttestationStatus::UnspecifiedFailure, String::new());
    }

    /// `SendCertificateRequestToPCA`.
    fn send_certificate_request_to_pca(
        self: &Rc<Self>,
        key_type: AttestationKeyType,
        account_id: AccountId,
        key_name: String,
        callback: CertificateCallback,
        reply: CreateCertificateRequestReply,
    ) {
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            callback(AttestationStatus::UnspecifiedFailure, String::new());
            return;
        }
        // Send the request to the Privacy CA.
        self.server_proxy.send_certificate_request(
            &reply.pca_request,
            bind2(
                &self.weak(),
                move |this: &Rc<LegacyInner>, success: bool, data: Vec<u8>| {
                    this.send_certificate_response_to_daemon(
                        key_type, account_id, key_name, callback, success, data,
                    );
                },
            ),
        );
    }

    /// `SendCertificateResponseToDaemon`.
    fn send_certificate_response_to_daemon(
        self: &Rc<Self>,
        key_type: AttestationKeyType,
        account_id: AccountId,
        key_name: String,
        callback: CertificateCallback,
        success: bool,
        data: Vec<u8>,
    ) {
        if !success {
            callback(AttestationStatus::UnspecifiedFailure, String::new());
            return;
        }
        let username = (key_type == AttestationKeyType::KeyUser)
            .then(|| (self.env.cryptohome_id)(&account_id));
        self.env.client.finish_certificate_request(
            FinishCertificateRequestRequest {
                username,
                key_label: key_name,
                pca_response: data,
            },
            bind(
                &self.weak(),
                move |this: &Rc<LegacyInner>, reply: FinishCertificateRequestReply| {
                    this.on_cert_request_finished(callback, reply);
                },
            ),
        );
    }

    /// `OnCertRequestFinished`.
    fn on_cert_request_finished(
        self: &Rc<Self>,
        callback: CertificateCallback,
        reply: FinishCertificateRequestReply,
    ) {
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            callback(AttestationStatus::Success, reply.certificate);
        } else {
            callback(AttestationStatus::ServerBadRequestFailure, String::new());
        }
    }
}
