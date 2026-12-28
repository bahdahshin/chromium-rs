// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_integrated.{h,cc}`:
//! the flow that checks the enrollment preparations and then asks the
//! attestation daemon for the certificate. It does not talk to the Privacy CA
//! itself.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromeos_ash_s14::attestation_client::AttestationStatus as ProtoStatus;
use chromeos_ash_s14::attestation_client::{get_verified_access_server_type, VaType};
use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile, AttestationKeyType, AttestationStatus,
};
use chromium_base::time::{TimeDelta, TimeTicks};
use components_user_manager_s1::account_id::AccountId;

use crate::attestation_flow::messages::{
    AcaType, GetCertificateReply, GetCertificateRequest, GetEnrollmentPreparationsReply,
    GetEnrollmentPreparationsRequest, GetFeaturesReply, KeyType,
};
use crate::attestation_flow::{
    bind, device_setup_metadata, get_key_type_for_profile, to_proto_profile, AttestationFlow,
    CertParams, CertProfileSpecificData, CertificateCallback, EnrollCallback, EnrollState, FlowEnv,
};

/// `kReadyTimeout`.
const READY_TIMEOUT_SECONDS: i64 = 60;

/// `kRetryDelay`.
const RETRY_DELAY_MILLISECONDS: i64 = 300;

/// `kGetCertificateStatusName`.
pub const GET_CERTIFICATE_STATUS_NAME: &str = "ChromeOS.Attestation.GetCertificateStatus";

/// `AttestationFlowIntegrated`: the flow that checks the enrollment preparations
/// and then sends the certificate request to the attestation daemon. This class
/// is not thread safe.
pub struct AttestationFlowIntegrated {
    inner: Rc<IntegratedInner>,
}

struct IntegratedInner {
    env: FlowEnv,
    aca_type: AcaType,
    ready_timeout: Cell<TimeDelta>,
    retry_delay: Cell<TimeDelta>,
}

/// Maps the value of the `attestation-server` switch to the ACA type. An empty
/// or unknown value gives the default server, as in the C++.
pub fn aca_type_from_switch_value(switch_value: &str) -> AcaType {
    match get_verified_access_server_type(switch_value) {
        VaType::DefaultVa => AcaType::Default,
        VaType::TestVa => AcaType::Test,
    }
}

impl AttestationFlowIntegrated {
    /// `AttestationFlowIntegrated()`. The C++ reads the `attestation-server`
    /// switch from the command line; here the caller passes its value, which is
    /// empty when the switch is not set.
    pub fn new(env: FlowEnv, server_switch_value: &str) -> Self {
        Self::with_aca_type(env, aca_type_from_switch_value(server_switch_value))
    }

    /// `AttestationFlowIntegrated(::attestation::ACAType)`.
    pub fn with_aca_type(env: FlowEnv, aca_type: AcaType) -> Self {
        Self {
            inner: Rc::new(IntegratedInner {
                env,
                aca_type,
                ready_timeout: Cell::new(TimeDelta::from_secs(READY_TIMEOUT_SECONDS)),
                retry_delay: Cell::new(TimeDelta::from_millis(RETRY_DELAY_MILLISECONDS)),
            }),
        }
    }

    /// `set_ready_timeout_for_testing`.
    pub fn set_ready_timeout_for_testing(&self, ready_timeout: TimeDelta) {
        self.inner.ready_timeout.set(ready_timeout);
    }

    /// `set_retry_delay_for_testing`.
    pub fn set_retry_delay_for_testing(&self, retry_delay: TimeDelta) {
        self.inner.retry_delay.set(retry_delay);
    }
}

impl AttestationFlow for AttestationFlowIntegrated {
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
        let params = CertParams {
            certificate_profile,
            account_id: account_id.clone(),
            request_origin: request_origin.to_owned(),
            key_crypto_type,
            key_name: key_name.to_owned(),
            profile_specific_data,
        };
        let start = bind(
            &Rc::downgrade(&self.inner),
            move |this: &Rc<IntegratedInner>, state: EnrollState| {
                this.start_certificate_request(params, force_new_key, callback, state);
            },
        );
        self.inner.get_features(start);
    }
}

impl IntegratedInner {
    fn weak(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `GetFeatures`.
    fn get_features(self: &Rc<Self>, callback: EnrollCallback) {
        self.env.client.get_features(bind(
            &self.weak(),
            move |this: &Rc<IntegratedInner>, reply: GetFeaturesReply| {
                this.on_get_features_complete(callback, reply);
            },
        ));
    }

    /// `OnGetFeaturesComplete`. Note that the C++ does not check the status here.
    fn on_get_features_complete(
        self: &Rc<Self>,
        callback: EnrollCallback,
        reply: GetFeaturesReply,
    ) {
        if reply.is_available {
            let end_time = self.env.clock.now_ticks() + self.ready_timeout.get();
            self.wait_for_attestation_prepared(end_time, callback);
        } else {
            callback(EnrollState::NotAvailable);
        }
    }

    /// `WaitForAttestationPrepared`.
    fn wait_for_attestation_prepared(
        self: &Rc<Self>,
        end_time: TimeTicks,
        callback: EnrollCallback,
    ) {
        self.env.client.get_enrollment_preparations(
            GetEnrollmentPreparationsRequest {
                aca_type: Some(self.aca_type),
            },
            bind(
                &self.weak(),
                move |this: &Rc<IntegratedInner>, reply: GetEnrollmentPreparationsReply| {
                    this.on_prepared_check_complete(end_time, callback, reply);
                },
            ),
        );
    }

    /// `OnPreparedCheckComplete`.
    fn on_prepared_check_complete(
        self: &Rc<Self>,
        end_time: TimeTicks,
        callback: EnrollCallback,
        reply: GetEnrollmentPreparationsReply,
    ) {
        if reply.status == ProtoStatus::STATUS_SUCCESS && is_prepared_with(&reply, self.aca_type) {
            callback(EnrollState::Enrolled);
            return;
        }

        if self.env.clock.now_ticks() < end_time {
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
                // C++: LOG(ERROR) << "Not prepared."
                callback(AttestationStatus::UnspecifiedFailure, String::new());
                return;
            }
            EnrollState::NotAvailable => {
                callback(AttestationStatus::NotAvailable, String::new());
                return;
            }
            EnrollState::Enrolled => {}
        }

        let attestation_profile = to_proto_profile(params.certificate_profile);
        let username = (get_key_type_for_profile(params.certificate_profile)
            == AttestationKeyType::KeyUser)
            .then(|| (self.env.cryptohome_id)(&params.account_id));
        let Ok(metadata) =
            device_setup_metadata(attestation_profile, params.profile_specific_data.as_ref())
        else {
            callback(AttestationStatus::UnspecifiedFailure, String::new());
            return;
        };

        let request = GetCertificateRequest {
            aca_type: self.aca_type,
            certificate_profile: attestation_profile,
            request_origin: params.request_origin.clone(),
            username,
            key_type: params.key_crypto_type,
            key_label: params.key_name.clone(),
            shall_trigger_enrollment: true,
            forced: generate_new_key,
            device_setup_certificate_request_metadata: metadata,
        };
        self.env.client.get_certificate(
            request,
            bind(
                &self.weak(),
                move |this: &Rc<IntegratedInner>, reply: GetCertificateReply| {
                    this.on_cert_request_finished(callback, reply);
                },
            ),
        );
    }

    /// `OnCertRequestFinished`. The status is recorded in the histogram.
    fn on_cert_request_finished(
        self: &Rc<Self>,
        callback: CertificateCallback,
        reply: GetCertificateReply,
    ) {
        // The C++ uses UmaHistogramExactLinear with the maximum
        // `AttestationStatus_MAX + 1`. That maximum is in interface.proto, which
        // is not in the tree, so the sample is recorded as it is.
        self.env
            .histograms
            .record(GET_CERTIFICATE_STATUS_NAME, i64::from(reply.status.0));
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            callback(AttestationStatus::Success, reply.certificate);
        } else {
            callback(AttestationStatus::UnspecifiedFailure, String::new());
        }
    }
}

/// `IsPreparedWith`: whether the preparation of `aca_type` is set.
fn is_prepared_with(reply: &GetEnrollmentPreparationsReply, aca_type: AcaType) -> bool {
    reply
        .enrollment_preparations
        .iter()
        .find(|(key, _)| *key == aca_type)
        .is_some_and(|(_, prepared)| *prepared)
}
