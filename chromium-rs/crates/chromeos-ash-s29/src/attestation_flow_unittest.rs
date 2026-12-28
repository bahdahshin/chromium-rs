// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `attestation_flow_unittest.cc`: the tests of [`AttestationFlowLegacy`].
//!
//! The C++ uses the fake attestation daemon and a mock server proxy. Here the
//! fake is [`FakeClient`], which answers on the task queue as the C++ fake does,
//! and [`FakeServerProxy`] records the calls of the server proxy. The C++ gmock
//! `Sequence`s become the call log of the proxy, which the tests compare.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromeos_ash_s14::attestation_client::AttestationStatus as ProtoStatus;
use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile as Profile, AttestationStatus, PrivacyCaType,
    ENTERPRISE_MACHINE_KEY, ENTERPRISE_USER_KEY,
};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_user_manager_s1::account_id::{empty_account_id, AccountId};

use crate::attestation_flow::messages::{
    AcaType, CertificateProfile, CreateCertificateRequestReply, CreateCertificateRequestRequest,
    CreateEnrollRequestReply, CreateEnrollRequestRequest, FinishCertificateRequestReply,
    FinishCertificateRequestRequest, FinishEnrollReply, FinishEnrollRequest, GetCertificateReply,
    GetCertificateRequest, GetEnrollmentPreparationsReply, GetEnrollmentPreparationsRequest,
    GetFeaturesReply, GetKeyInfoReply, GetKeyInfoRequest, GetStatusReply, GetStatusRequest,
    KeyType,
};
use crate::attestation_flow::{
    AttestationFlow, AttestationFlowLegacy, CertProfileSpecificData, CertificateCallback,
    DataCallback, FlowAttestationClient, FlowEnv, ProxyPresenceCallback, ServerProxy,
};

/// The fake's PCA messages. They are the same as in the C++ fake.
const FAKE_PCA_ENROLL_REQUEST: &[u8] = b"fake enroll request";
const FAKE_PCA_ENROLL_RESPONSE: &[u8] = b"fake enroll response";
const FAKE_PCA_CERT_REQUEST: &[u8] = b"fake cert request";
const FAKE_PCA_CERT_RESPONSE: &[u8] = b"fake cert response";
const FAKE_CERTIFICATE: &str = "fake certificate";

const FAKE_USER_EMAIL: &str = "fake@test.com";
const FAKE_KEY_NAME: &str = "fake_key_name";

/// A status that is not success. The C++ fake uses
/// `STATUS_UNEXPECTED_DEVICE_ERROR`, which is not in the tree. The flows only
/// compare statuses with success and with `STATUS_INVALID_PARAMETER`, so
/// `STATUS_DBUS_ERROR` gives the same flow.
const UNEXPECTED_ERROR: ProtoStatus = ProtoStatus::STATUS_DBUS_ERROR;

/// One call to the server proxy: the operation and the request bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ServerCall {
    Enroll(Vec<u8>),
    Certificate(Vec<u8>),
}

/// A fake server proxy. It answers at once, as the C++ `FakeServerProxy` does:
/// with `request + "_response"`, unless a response is set.
pub(crate) struct FakeServerProxy {
    result: bool,
    enroll_response: Vec<u8>,
    cert_response: Vec<u8>,
    pca: PrivacyCaType,
    calls: Rc<RefCell<Vec<ServerCall>>>,
}

impl FakeServerProxy {
    fn new(result: bool, calls: Rc<RefCell<Vec<ServerCall>>>) -> Self {
        Self {
            result,
            enroll_response: Vec::new(),
            cert_response: Vec::new(),
            pca: PrivacyCaType::DefaultPca,
            calls,
        }
    }

    fn answer(&self, request: &[u8], configured: &[u8], callback: DataCallback) {
        let data = if configured.is_empty() {
            [request, b"_response"].concat()
        } else {
            configured.to_vec()
        };
        callback(self.result, data);
    }
}

impl ServerProxy for FakeServerProxy {
    fn send_enroll_request(&self, request: &[u8], on_response: DataCallback) {
        self.calls
            .borrow_mut()
            .push(ServerCall::Enroll(request.to_vec()));
        self.answer(request, &self.enroll_response, on_response);
    }

    fn send_certificate_request(&self, request: &[u8], on_response: DataCallback) {
        self.calls
            .borrow_mut()
            .push(ServerCall::Certificate(request.to_vec()));
        self.answer(request, &self.cert_response, on_response);
    }

    fn get_type(&self) -> PrivacyCaType {
        self.pca
    }

    fn check_if_any_proxy_present(&self, callback: ProxyPresenceCallback) {
        callback(true);
    }
}

/// The state of the fake attestation daemon. The defaults are those of the C++
/// fake: enrolled, available, prepared, and every status a success.
pub(crate) struct FakeState {
    pub status_reply: GetStatusReply,
    pub features_reply: GetFeaturesReply,
    pub preparations_status: ProtoStatus,
    pub is_prepared: bool,
    pub preparation_sequence: VecDeque<bool>,
    pub aca_type_for_legacy_mode: AcaType,
    pub enroll_request_status: ProtoStatus,
    pub cert_request_status: ProtoStatus,
    /// `(username, origin, profile, key type)` of the allowed create requests.
    pub allowlisted_create_requests: Vec<(String, String, CertificateProfile, KeyType)>,
    pub allowlisted_requests: Vec<GetCertificateRequest>,
    pub certificate_indices: Vec<i64>,
    pub certificate_count: i64,
    /// The key info, keyed by `(username, label)`.
    pub key_info_database: BTreeMap<(String, String), GetKeyInfoReply>,
    pub key_info_dbus_error_count: i32,
}

/// The fake attestation daemon. Its replies are posted to the task queue.
pub(crate) struct FakeClient {
    queue: TaskQueue,
    state: RefCell<FakeState>,
}

impl FakeClient {
    pub(crate) fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            state: RefCell::new(FakeState {
                status_reply: GetStatusReply {
                    status: ProtoStatus::STATUS_SUCCESS,
                    enrolled: true,
                    verified_boot: false,
                },
                features_reply: GetFeaturesReply {
                    status: ProtoStatus::STATUS_SUCCESS,
                    is_available: true,
                },
                preparations_status: ProtoStatus::STATUS_SUCCESS,
                is_prepared: true,
                preparation_sequence: VecDeque::new(),
                aca_type_for_legacy_mode: AcaType::Default,
                enroll_request_status: ProtoStatus::STATUS_SUCCESS,
                cert_request_status: ProtoStatus::STATUS_SUCCESS,
                allowlisted_create_requests: Vec::new(),
                allowlisted_requests: Vec::new(),
                certificate_indices: Vec::new(),
                certificate_count: 0,
                key_info_database: BTreeMap::new(),
                key_info_dbus_error_count: 0,
            }),
        }
    }

    /// `mutable_status_reply()`.
    pub(crate) fn with_state<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    /// `GetMutableKeyInfoReply(username, label)`: creates the entry if needed.
    pub(crate) fn key_info_certificate(&self, username: &str, label: &str) -> String {
        self.state
            .borrow()
            .key_info_database
            .get(&(username.to_owned(), label.to_owned()))
            .map(|reply| reply.certificate.clone())
            .unwrap_or_default()
    }

    /// `GetMutableKeyInfoReply(username, label)->set_certificate(certificate)`.
    pub(crate) fn set_key_info_certificate(&self, username: &str, label: &str, certificate: &str) {
        self.state
            .borrow_mut()
            .key_info_database
            .entry((username.to_owned(), label.to_owned()))
            .or_default()
            .certificate = certificate.to_owned();
    }

    fn post<R: 'static>(&self, callback: Box<dyn FnOnce(R)>, reply: R) {
        self.queue.post(move || callback(reply));
    }

    /// `AllowlistLegacyCreateCertificateRequest`.
    pub(crate) fn allowlist_legacy_create_certificate_request(
        &self,
        username: &str,
        request_origin: &str,
        profile: CertificateProfile,
        key_type: KeyType,
    ) {
        self.state.borrow_mut().allowlisted_create_requests.push((
            username.to_owned(),
            request_origin.to_owned(),
            profile,
            key_type,
        ));
    }

    /// `AllowlistCertificateRequest`, for the integrated flow.
    pub(crate) fn allowlist_certificate_request(&self, request: &GetCertificateRequest) {
        let mut state = self.state.borrow_mut();
        if state
            .allowlisted_requests
            .iter()
            .any(|allowed| certificate_request_equal(allowed, request))
        {
            return;
        }
        state.allowlisted_requests.push(request.clone());
        state.certificate_indices.push(0);
    }
}

/// `GetCertificateRequestEqual`: the requests are equal in every field except
/// `forced` and `shall_trigger_enrollment`.
fn certificate_request_equal(a: &GetCertificateRequest, b: &GetCertificateRequest) -> bool {
    a.aca_type == b.aca_type
        && a.certificate_profile == b.certificate_profile
        && a.request_origin == b.request_origin
        && a.username == b.username
        && a.key_type == b.key_type
        && a.key_label == b.key_label
        && a.device_setup_certificate_request_metadata
            == b.device_setup_certificate_request_metadata
}

impl FlowAttestationClient for FakeClient {
    fn get_status(&self, _request: GetStatusRequest, callback: Box<dyn FnOnce(GetStatusReply)>) {
        let reply = self.state.borrow().status_reply.clone();
        self.post(callback, reply);
    }

    fn get_features(&self, callback: Box<dyn FnOnce(GetFeaturesReply)>) {
        let reply = self.state.borrow().features_reply.clone();
        self.post(callback, reply);
    }

    fn get_enrollment_preparations(
        &self,
        request: GetEnrollmentPreparationsRequest,
        callback: Box<dyn FnOnce(GetEnrollmentPreparationsReply)>,
    ) {
        let mut state = self.state.borrow_mut();
        let mut reply = GetEnrollmentPreparationsReply {
            status: state.preparations_status,
            enrollment_preparations: Vec::new(),
        };
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            let mut is_prepared = state.is_prepared;
            // A customized sequence overrides the state.
            if let Some(next) = state.preparation_sequence.pop_front() {
                is_prepared = next;
            }
            if is_prepared {
                // As in the attestation service, without an ACA type the
                // statuses of all the ACA types are returned.
                let types = match request.aca_type {
                    Some(aca_type) => vec![aca_type],
                    None => vec![AcaType::Default, AcaType::Test],
                };
                for aca_type in types {
                    reply.enrollment_preparations.push((aca_type, true));
                }
            }
        }
        drop(state);
        self.post(callback, reply);
    }

    fn create_enroll_request(
        &self,
        request: CreateEnrollRequestRequest,
        callback: Box<dyn FnOnce(CreateEnrollRequestReply)>,
    ) {
        let state = self.state.borrow();
        let mut reply = CreateEnrollRequestReply {
            status: state.enroll_request_status,
            pca_request: Vec::new(),
        };
        if state.aca_type_for_legacy_mode != request.aca_type {
            reply.status = UNEXPECTED_ERROR;
        }
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            reply.pca_request = FAKE_PCA_ENROLL_REQUEST.to_vec();
        }
        drop(state);
        self.post(callback, reply);
    }

    fn finish_enroll(
        &self,
        request: FinishEnrollRequest,
        callback: Box<dyn FnOnce(FinishEnrollReply)>,
    ) {
        let state = self.state.borrow();
        let mut reply = FinishEnrollReply {
            status: if request.pca_response == FAKE_PCA_ENROLL_RESPONSE {
                ProtoStatus::STATUS_SUCCESS
            } else {
                UNEXPECTED_ERROR
            },
        };
        if state.aca_type_for_legacy_mode != request.aca_type {
            reply.status = UNEXPECTED_ERROR;
        }
        drop(state);
        self.post(callback, reply);
    }

    fn create_certificate_request(
        &self,
        request: CreateCertificateRequestRequest,
        callback: Box<dyn FnOnce(CreateCertificateRequestReply)>,
    ) {
        let state = self.state.borrow();
        let mut reply = CreateCertificateRequestReply {
            status: state.cert_request_status,
            pca_request: Vec::new(),
        };
        if state.aca_type_for_legacy_mode != request.aca_type {
            reply.status = UNEXPECTED_ERROR;
        }
        if reply.status != ProtoStatus::STATUS_SUCCESS {
            drop(state);
            self.post(callback, reply);
            return;
        }
        let username = request.username.clone().unwrap_or_default();
        let allowed = state
            .allowlisted_create_requests
            .iter()
            .any(|(u, origin, profile, key)| {
                *u == username
                    && *origin == request.request_origin
                    && *profile == request.certificate_profile
                    && *key == request.key_type
            });
        if allowed {
            reply.pca_request = FAKE_PCA_CERT_REQUEST.to_vec();
        } else {
            reply.status = UNEXPECTED_ERROR;
        }
        drop(state);
        self.post(callback, reply);
    }

    fn finish_certificate_request(
        &self,
        request: FinishCertificateRequestRequest,
        callback: Box<dyn FnOnce(FinishCertificateRequestReply)>,
    ) {
        let mut reply = FinishCertificateRequestReply::default();
        if request.pca_response != FAKE_PCA_CERT_RESPONSE {
            reply.status = UNEXPECTED_ERROR;
        }
        if reply.status == ProtoStatus::STATUS_SUCCESS {
            reply.certificate = FAKE_CERTIFICATE.to_owned();
            // Also insert the certificate into the fake database.
            self.set_key_info_certificate(
                &request.username.clone().unwrap_or_default(),
                &request.key_label,
                FAKE_CERTIFICATE,
            );
        }
        self.post(callback, reply);
    }

    fn get_key_info(&self, request: GetKeyInfoRequest, callback: Box<dyn FnOnce(GetKeyInfoReply)>) {
        let mut state = self.state.borrow_mut();
        let reply = if state.key_info_dbus_error_count > 0 {
            state.key_info_dbus_error_count -= 1;
            GetKeyInfoReply {
                status: UNEXPECTED_ERROR,
                certificate: String::new(),
            }
        } else {
            let key = (request.username.unwrap_or_default(), request.key_label);
            match state.key_info_database.get(&key) {
                Some(found) => found.clone(),
                None => GetKeyInfoReply {
                    status: ProtoStatus::STATUS_INVALID_PARAMETER,
                    certificate: String::new(),
                },
            }
        };
        drop(state);
        self.post(callback, reply);
    }

    fn get_certificate(
        &self,
        request: GetCertificateRequest,
        callback: Box<dyn FnOnce(GetCertificateReply)>,
    ) {
        let mut state = self.state.borrow_mut();
        let mut reply = GetCertificateReply {
            status: UNEXPECTED_ERROR,
            certificate: String::new(),
        };
        if request.shall_trigger_enrollment {
            state.status_reply.enrolled = true;
        }
        if state.status_reply.enrolled {
            for i in 0..state.allowlisted_requests.len() {
                if certificate_request_equal(&state.allowlisted_requests[i], &request) {
                    if request.forced || state.certificate_indices[i] == 0 {
                        state.certificate_count += 1;
                        state.certificate_indices[i] = state.certificate_count;
                    }
                    reply.status = ProtoStatus::STATUS_SUCCESS;
                    reply.certificate = format!("fake cert{}", state.certificate_indices[i]);
                    break;
                }
            }
        }
        drop(state);
        self.post(callback, reply);
    }
}

/// The fixture of the legacy tests: a fake daemon, a task queue and the result
/// log of the certificate callback.
pub(crate) struct Fixture {
    pub queue: TaskQueue,
    pub client: Rc<FakeClient>,
    pub env: FlowEnv,
    pub calls: Rc<RefCell<Vec<ServerCall>>>,
    pub results: Rc<RefCell<Vec<(AttestationStatus, String)>>>,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let queue = TaskQueue::default();
        let client = Rc::new(FakeClient::new(queue.clone()));
        let env = FlowEnv {
            client: client.clone(),
            queue: queue.clone(),
            clock: Rc::new(queue.clone()),
            histograms: Histograms::default(),
            cryptohome_id: Rc::new(|account_id: &AccountId| account_id.get_user_email().to_owned()),
        };
        Self {
            queue,
            client,
            env,
            calls: Rc::new(RefCell::new(Vec::new())),
            results: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// A server proxy that answers with `result`.
    pub(crate) fn proxy(&self, result: bool) -> FakeServerProxy {
        let mut proxy = FakeServerProxy::new(result, self.calls.clone());
        // The tests set these on the fake, so the default is the fake's PCA responses.
        proxy.enroll_response = FAKE_PCA_ENROLL_RESPONSE.to_vec();
        proxy.cert_response = FAKE_PCA_CERT_RESPONSE.to_vec();
        proxy
    }

    /// The certificate callback, which records its result.
    pub(crate) fn callback(&self) -> CertificateCallback {
        let results = self.results.clone();
        Box::new(move |status, cert| results.borrow_mut().push((status, cert)))
    }

    /// `RunUntilIdle`: runs the tasks that are due.
    pub(crate) fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `Run()` until the callback has run. Virtual time moves in 1 ms steps, so
    /// the retries run in the order of their delays.
    pub(crate) fn run_until_result(&self) {
        for _ in 0..100_000 {
            self.queue.run_until_idle();
            if !self.results.borrow().is_empty() {
                return;
            }
            self.queue.fast_forward_by(TimeDelta::from_millis(1));
        }
        panic!("the certificate callback did not run");
    }

    /// Runs until `count` results have arrived.
    pub(crate) fn run_until_result_count(&self, count: usize) {
        for _ in 0..100_000 {
            self.queue.run_until_idle();
            if self.results.borrow().len() >= count {
                return;
            }
            self.queue.fast_forward_by(TimeDelta::from_millis(1));
        }
        panic!("the certificate callbacks did not run");
    }

    /// The results so far.
    pub(crate) fn result_list(&self) -> Vec<(AttestationStatus, String)> {
        self.results.borrow().clone()
    }

    /// The server calls so far.
    pub(crate) fn server_calls(&self) -> Vec<ServerCall> {
        self.calls.borrow().clone()
    }

    /// The expected enroll call, which the C++ tests name with
    /// `GetFakePcaEnrollRequest()`.
    pub(crate) fn enroll_call() -> ServerCall {
        ServerCall::Enroll(FAKE_PCA_ENROLL_REQUEST.to_vec())
    }

    /// The expected certificate call, which the C++ tests name with
    /// `GetFakePcaCertRequest()`.
    pub(crate) fn cert_call() -> ServerCall {
        ServerCall::Certificate(FAKE_PCA_CERT_REQUEST.to_vec())
    }
}

pub(crate) fn pca_cert_response() -> Vec<u8> {
    FAKE_PCA_CERT_RESPONSE.to_vec()
}

pub(crate) fn fake_certificate() -> &'static str {
    FAKE_CERTIFICATE
}

/// `EmptyAccountId()`.
pub(crate) fn empty_account() -> AccountId {
    empty_account_id().clone()
}

pub(crate) fn user_account() -> AccountId {
    AccountId::from_user_email(FAKE_USER_EMAIL)
}

/// `AttestationFlowLegacy` over `proxy`, with the fixture's environment.
pub(crate) fn legacy_flow(f: &Fixture, proxy: FakeServerProxy) -> AttestationFlowLegacy {
    AttestationFlowLegacy::new(f.env.clone(), Box::new(proxy))
}

/// The full enrollment and certificate request, which most tests start with: not
/// enrolled, prepared, and allowlisted for the given request.
fn enroll_and_request_setup(
    f: &Fixture,
    username: &str,
    origin: &str,
    profile: CertificateProfile,
) {
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.is_prepared = true;
    });
    f.client
        .allowlist_legacy_create_certificate_request(username, origin, profile, KeyType::Rsa);
}

#[test]
fn get_certificate() {
    let f = Fixture::new();
    enroll_and_request_setup(
        &f,
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
    );
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(
        f.server_calls(),
        vec![Fixture::enroll_call(), Fixture::cert_call()]
    );
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client
            .key_info_certificate(FAKE_USER_EMAIL, FAKE_KEY_NAME),
        fake_certificate()
    );
}

// This is pretty much identical to `get_certificate` but for
// `DEVICE_SETUP_CERTIFICATE`.
#[test]
fn get_certificate_device_setup_certificate() {
    let f = Fixture::new();
    // `DEVICE_SETUP_CERTIFICATE` is associated with the device, not a username.
    enroll_and_request_setup(&f, "", "fake_origin", CertificateProfile::DeviceSetup);
    let flow = legacy_flow(&f, f.proxy(true));
    let metadata = crate::attestation_flow::messages::DeviceSetupCertificateRequestMetadata {
        id: b"random_id".to_vec(),
        content_binding: b"content_binding".to_vec(),
    };
    flow.get_certificate(
        Profile::ProfileDeviceSetupCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        Some(CertProfileSpecificData::DeviceSetup(metadata)),
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client.key_info_certificate("", FAKE_KEY_NAME),
        fake_certificate()
    );
}

// The same as `get_certificate`, with the flow made by the factory, to check
// that the factory makes the intended type.
#[test]
fn get_certificate_created_by_factory() {
    let f = Fixture::new();
    enroll_and_request_setup(
        &f,
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
    );
    let mut factory =
        crate::attestation_flow_factory::AttestationFlowFactory::new(f.env.clone(), "");
    factory.initialize(Box::new(f.proxy(true)));
    factory
        .get_fallback()
        .expect("a proxy was given")
        .get_certificate(
            Profile::ProfileEnterpriseUserCertificate,
            &user_account(),
            "fake_origin",
            true,
            KeyType::Rsa,
            FAKE_KEY_NAME,
            None,
            f.callback(),
        );
    f.run_until_idle();

    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client
            .key_info_certificate(FAKE_USER_EMAIL, FAKE_KEY_NAME),
        fake_certificate()
    );
}

#[test]
fn get_certificate_ecc() {
    let f = Fixture::new();
    f.client.with_state(|s| s.status_reply.enrolled = false);
    f.client.allowlist_legacy_create_certificate_request(
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
        KeyType::Ecc,
    );
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        "fake_origin",
        true,
        KeyType::Ecc,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client
            .key_info_certificate(FAKE_USER_EMAIL, FAKE_KEY_NAME),
        fake_certificate()
    );
}

#[test]
fn get_certificate_test_aca() {
    let f = Fixture::new();
    enroll_and_request_setup(
        &f,
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
    );
    // The ACA type is the test ACA, so the enroll and the certificate request
    // must carry it.
    f.client
        .with_state(|s| s.aca_type_for_legacy_mode = AcaType::Test);
    let proxy = f.proxy(true);
    let flow = AttestationFlowLegacy::new(f.env.clone(), Box::new(TestPcaProxy(proxy)));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(
        f.server_calls(),
        vec![Fixture::enroll_call(), Fixture::cert_call()]
    );
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
}

/// The fake proxy with the test PCA type. `GetType()` returns `TEST_PCA`.
pub(crate) struct TestPcaProxy(FakeServerProxy);

impl ServerProxy for TestPcaProxy {
    fn send_enroll_request(&self, request: &[u8], on_response: DataCallback) {
        self.0.send_enroll_request(request, on_response);
    }
    fn send_certificate_request(&self, request: &[u8], on_response: DataCallback) {
        self.0.send_certificate_request(request, on_response);
    }
    fn get_type(&self) -> PrivacyCaType {
        PrivacyCaType::TestPca
    }
    fn check_if_any_proxy_present(&self, callback: ProxyPresenceCallback) {
        self.0.check_if_any_proxy_present(callback);
    }
}

#[test]
fn get_certificate_attestation_not_prepared() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.preparation_sequence = VecDeque::from([false, true]);
    });
    f.client.allowlist_legacy_create_certificate_request(
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    flow.set_retry_delay(TimeDelta::from_millis(30));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        ENTERPRISE_USER_KEY,
        None,
        f.callback(),
    );
    f.run_until_result();

    assert_eq!(
        f.server_calls(),
        vec![Fixture::enroll_call(), Fixture::cert_call()]
    );
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client
            .key_info_certificate(FAKE_USER_EMAIL, ENTERPRISE_USER_KEY),
        fake_certificate()
    );
}

#[test]
fn get_certificate_attestation_never_prepared() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.is_prepared = false;
    });
    let flow = legacy_flow(&f, f.proxy(true));
    flow.set_ready_timeout(TimeDelta::from_millis(20));
    flow.set_retry_delay(TimeDelta::from_millis(6));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_result();

    // No server call is expected.
    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_attestation_not_available() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.features_reply.is_available = false;
    });
    let flow = legacy_flow(&f, f.proxy(true));
    flow.set_ready_timeout(TimeDelta::from_millis(20));
    flow.set_retry_delay(TimeDelta::from_millis(6));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_result();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::NotAvailable, String::new())]
    );
}

#[test]
fn get_certificate_attestation_never_confirm_prepared() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        // A preparation status that is not success.
        s.preparations_status = UNEXPECTED_ERROR;
    });
    let flow = legacy_flow(&f, f.proxy(true));
    flow.set_ready_timeout(TimeDelta::from_millis(20));
    flow.set_retry_delay(TimeDelta::from_millis(6));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_result();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_attestation_not_verified() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.status_reply.verified_boot = false;
        s.is_prepared = true;
    });
    let flow = legacy_flow(&f, f.proxy(true));
    flow.set_ready_timeout(TimeDelta::from_millis(20));
    flow.set_retry_delay(TimeDelta::from_millis(6));
    flow.get_certificate(
        Profile::ProfileSoftBindCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_result();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_no_ek() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.enroll_request_status = UNEXPECTED_ERROR;
        s.status_reply.enrolled = false;
        s.is_prepared = true;
    });
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_ek_rejected() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.is_prepared = true;
    });
    // The server proxy reports that the request failed.
    let flow = legacy_flow(&f, f.proxy(false));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::enroll_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_fail_enroll() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.status_reply.enrolled = false;
        s.is_prepared = true;
    });
    let mut proxy = f.proxy(true);
    proxy.enroll_response = [b"bad ".as_slice(), FAKE_PCA_ENROLL_RESPONSE].concat();
    let flow = legacy_flow(&f, proxy);
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::enroll_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_machine_certificate_already_enrolled() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseMachine,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    flow.get_certificate(
        Profile::ProfileEnterpriseMachineCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client.key_info_certificate("", FAKE_KEY_NAME),
        fake_certificate()
    );
}

// A username is removed for a device key, although it is not valid input.
#[test]
fn get_machine_certificate_with_username() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseMachine,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    flow.get_certificate(
        Profile::ProfileEnterpriseMachineCertificate,
        &user_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    // The certificate is stored as a machine key, not as a user key.
    assert_eq!(
        f.client.key_info_certificate("", FAKE_KEY_NAME),
        fake_certificate()
    );
}

#[test]
fn get_enrollment_certificate_already_enrolled() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseEnrollment,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    flow.get_certificate(
        Profile::ProfileEnterpriseEnrollmentCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client.key_info_certificate("", FAKE_KEY_NAME),
        fake_certificate()
    );
}

#[test]
fn get_certificate_fail_create_cert_request() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        FAKE_USER_EMAIL,
        "fake_origin",
        CertificateProfile::EnterpriseUser,
        KeyType::Rsa,
    );
    // The origin does not match the allowlisted request, so the daemon fails.
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_cert_request_rejected() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseUser,
        KeyType::Rsa,
    );
    // The server proxy reports that the request failed.
    let flow = legacy_flow(&f, f.proxy(false));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_cert_request_bad_request() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseUser,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    // A suffix makes the daemon fail to finish the certificate.
    proxy.cert_response = [b"bad ".as_slice(), FAKE_PCA_CERT_RESPONSE].concat();
    let flow = legacy_flow(&f, proxy);
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::ServerBadRequestFailure, String::new())]
    );
}

#[test]
fn get_certificate_fail_is_enrolled() {
    let f = Fixture::new();
    f.client
        .with_state(|s| s.status_reply.status = ProtoStatus::STATUS_DBUS_ERROR);
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::UnspecifiedFailure, String::new())]
    );
}

#[test]
fn get_certificate_check_existing() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "",
        CertificateProfile::EnterpriseUser,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    // Without a forced new key, the existing key is looked up first. There is
    // none, so a new certificate request is made.
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        false,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert_eq!(f.server_calls(), vec![Fixture::cert_call()]);
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, fake_certificate().to_owned())]
    );
    assert_eq!(
        f.client.key_info_certificate("", FAKE_KEY_NAME),
        fake_certificate()
    );
}

#[test]
fn get_certificate_already_exists() {
    let f = Fixture::new();
    f.client
        .set_key_info_certificate("", ENTERPRISE_USER_KEY, "fake_cert");
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &empty_account(),
        "",
        false,
        KeyType::Rsa,
        ENTERPRISE_USER_KEY,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, "fake_cert".to_owned())]
    );
}

// A username is removed for a device key, although it is not valid input.
#[test]
fn get_certificate_lookup_machine_key_with_account_id() {
    let f = Fixture::new();
    f.client
        .set_key_info_certificate("", ENTERPRISE_MACHINE_KEY, "fake_cert");
    let flow = legacy_flow(&f, f.proxy(true));
    flow.get_certificate(
        Profile::ProfileEnterpriseMachineCertificate,
        &user_account(),
        "",
        false,
        KeyType::Rsa,
        ENTERPRISE_MACHINE_KEY,
        None,
        f.callback(),
    );
    f.run_until_idle();

    assert!(f.server_calls().is_empty());
    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::Success, "fake_cert".to_owned())]
    );
}

// C++ `EXPECT_DCHECK_DEATH`: the DCHECK for the missing profile data ends the
// process in a debug build.
#[test]
#[should_panic(expected = "profile_specific_data must be provided")]
fn get_certificate_device_setup_certificate_with_incorrect_params() {
    let f = Fixture::new();
    f.client.allowlist_legacy_create_certificate_request(
        "",
        "fake_origin",
        CertificateProfile::DeviceSetup,
        KeyType::Rsa,
    );
    let mut proxy = f.proxy(true);
    proxy.cert_response = pca_cert_response();
    let flow = legacy_flow(&f, proxy);
    // No `profile_specific_data`.
    flow.get_certificate(
        Profile::ProfileDeviceSetupCertificate,
        &empty_account(),
        "fake_origin",
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        Box::new(|_, _| {}),
    );
    f.run_until_idle();
}
