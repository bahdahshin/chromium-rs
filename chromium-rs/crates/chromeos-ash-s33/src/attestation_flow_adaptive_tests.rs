// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_adaptive_unittest.cc`.
//!
//! The C++ tests use gmock objects for the decider, the factory and the flows.
//! Here each of them is a small fake that records its calls. The fakes answer
//! at once, as the C++ mocks do.

#![allow(clippy::expect_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s2::attestation_constants::{AttestationCertificateProfile, AttestationStatus};
use chromeos_ash_s24::attestation_flow_status_reporter::AttestationFlowStatusReporter;
use chromeos_ash_s29::attestation_flow::messages::{
    DeviceSetupCertificateRequestMetadata, KeyType,
};
use chromeos_ash_s29::attestation_flow::{
    AttestationFlow, CertProfileSpecificData, CertificateCallback, DataCallback,
    ProxyPresenceCallback, ServerProxy,
};
use chromium_base::metrics::Histograms;
use components_user_manager_s1::account_id::AccountId;

use crate::attestation_flow_adaptive::{
    AttestationFlowAdaptive, AttestationFlowFactoryInterface, AttestationFlowTypeDeciderInterface,
};
use crate::attestation_flow_type_decider::AttestationFlowTypeCheckCallback;

const FAKE_PROFILE: AttestationCertificateProfile =
    AttestationCertificateProfile::ProfileEnterpriseEnrollmentCertificate;
const FAKE_USER_EMAIL: &str = "fake@gmail.com";
const FAKE_ORIGIN: &str = "fake origin";
const FAKE_KEY_NAME: &str = "fake key name";
const FAKE_CERT: &str = "fake cert";
/// The name of the histogram of the status reporter.
const STATUS_HISTOGRAM: &str = "ChromeOS.Attestation.AttestationFlowStatus";

/// The server proxy of the tests. The decider is faked, so no call reaches the
/// proxy, as the C++ `StrictMock` requires.
struct FakeServerProxy;

impl ServerProxy for FakeServerProxy {
    fn send_enroll_request(&self, _request: &[u8], _on_response: DataCallback) {
        unreachable!("the proxy is not used by these tests");
    }

    fn send_certificate_request(&self, _request: &[u8], _on_response: DataCallback) {
        unreachable!("the proxy is not used by these tests");
    }

    fn check_if_any_proxy_present(&self, _callback: ProxyPresenceCallback) {
        unreachable!("the proxy is not used by these tests");
    }
}

/// `FakeAttestationFlowTypeDecider`: reports the proxy and the system proxy
/// as the test sets them, then answers with the validity of the default flow.
struct FakeDecider {
    is_valid: bool,
    has_proxy: bool,
    calls: Cell<usize>,
}

impl AttestationFlowTypeDeciderInterface for Rc<FakeDecider> {
    fn check_type(
        &self,
        server_proxy: &dyn ServerProxy,
        reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
        callback: AttestationFlowTypeCheckCallback,
    ) {
        // The C++ checks `EXPECT_TRUE(server_proxy)`; the proxy is always given.
        let _ = server_proxy;
        self.calls.set(self.calls.get() + 1);
        {
            let mut reporter = reporter.borrow_mut();
            reporter.on_has_proxy(self.has_proxy);
            // The system proxy is not detected at runtime, see the decider.
            reporter.on_is_system_proxy_available(false);
        }
        callback(self.is_valid);
    }
}

/// One call that a flow received.
#[derive(Clone, Debug, PartialEq)]
struct FlowCall {
    certificate_profile: AttestationCertificateProfile,
    account_email: String,
    request_origin: String,
    force_new_key: bool,
    key_crypto_type: KeyType,
    key_name: String,
    profile_specific_data: Option<CertProfileSpecificData>,
}

/// A flow that records its calls and answers each with `status` and the
/// certificate of a success.
struct FakeFlow {
    status: AttestationStatus,
    calls: RefCell<Vec<FlowCall>>,
    /// When set, the flow keeps the callback until [`FakeFlow::answer`].
    defer: bool,
    pending: RefCell<Option<CertificateCallback>>,
}

impl FakeFlow {
    fn new(status: AttestationStatus) -> Rc<Self> {
        Rc::new(Self {
            status,
            calls: RefCell::new(Vec::new()),
            defer: false,
            pending: RefCell::new(None),
        })
    }

    /// A flow that answers only when [`FakeFlow::answer`] is called.
    fn deferred(status: AttestationStatus) -> Rc<Self> {
        Rc::new(Self {
            status,
            calls: RefCell::new(Vec::new()),
            defer: true,
            pending: RefCell::new(None),
        })
    }

    /// Answers the pending call, if any, with the status of the flow.
    fn answer(&self) {
        let callback = self.pending.borrow_mut().take();
        if let Some(callback) = callback {
            let cert = if self.status == AttestationStatus::Success {
                FAKE_CERT.to_owned()
            } else {
                String::new()
            };
            callback(self.status, cert);
        }
    }
}

impl AttestationFlow for FakeFlow {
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
        self.calls.borrow_mut().push(FlowCall {
            certificate_profile,
            account_email: account_id.get_user_email().to_owned(),
            request_origin: request_origin.to_owned(),
            force_new_key,
            key_crypto_type,
            key_name: key_name.to_owned(),
            profile_specific_data,
        });
        if self.defer {
            *self.pending.borrow_mut() = Some(callback);
            return;
        }
        let cert = if self.status == AttestationStatus::Success {
            FAKE_CERT.to_owned()
        } else {
            String::new()
        };
        callback(self.status, cert);
    }
}

/// `TestAttestationFlowFactory`: the default flow and the fallback flow.
struct FakeFactory {
    default: Rc<FakeFlow>,
    fallback: Rc<FakeFlow>,
    initialize_calls: Rc<Cell<usize>>,
}

impl AttestationFlowFactoryInterface for FakeFactory {
    fn initialize(&mut self, server_proxy: Box<dyn ServerProxy>) {
        // The C++ checks `ASSERT_TRUE(server_proxy.get())`.
        let _ = server_proxy;
        self.initialize_calls.set(self.initialize_calls.get() + 1);
    }

    fn get_default(&mut self) -> &dyn AttestationFlow {
        &*self.default
    }

    fn get_fallback(&mut self) -> Option<&dyn AttestationFlow> {
        Some(&*self.fallback)
    }
}

/// The objects of one test. The test keeps the handles that the flow owns.
struct Setup {
    flow: AttestationFlowAdaptive,
    decider: Rc<FakeDecider>,
    default: Rc<FakeFlow>,
    fallback: Rc<FakeFlow>,
    histograms: Histograms,
    initialize_calls: Rc<Cell<usize>>,
}

fn setup(
    is_default_valid: bool,
    has_proxy: bool,
    default_status: AttestationStatus,
    fallback_status: AttestationStatus,
) -> Setup {
    let decider = Rc::new(FakeDecider {
        is_valid: is_default_valid,
        has_proxy,
        calls: Cell::new(0),
    });
    let default = FakeFlow::new(default_status);
    let fallback = FakeFlow::new(fallback_status);
    let initialize_calls = Rc::new(Cell::new(0));
    let factory = FakeFactory {
        default: Rc::clone(&default),
        fallback: Rc::clone(&fallback),
        initialize_calls: Rc::clone(&initialize_calls),
    };
    let histograms = Histograms::default();
    let flow = AttestationFlowAdaptive::with_parts(
        Box::new(FakeServerProxy),
        histograms.clone(),
        Box::new(Rc::clone(&decider)),
        Box::new(factory),
    );
    Setup {
        flow,
        decider,
        default,
        fallback,
        histograms,
        initialize_calls,
    }
}

/// `GetCertificate` of the test, with the account and origin of the C++ test.
/// The result is the status and the certificate of the callback.
fn get_certificate(
    flow: &AttestationFlowAdaptive,
    profile: AttestationCertificateProfile,
    key_type: KeyType,
    profile_specific_data: Option<CertProfileSpecificData>,
) -> (AttestationStatus, String) {
    let result: Rc<RefCell<Option<(AttestationStatus, String)>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    flow.get_certificate(
        profile,
        &AccountId::from_user_email(FAKE_USER_EMAIL),
        FAKE_ORIGIN,
        true,
        key_type,
        FAKE_KEY_NAME,
        profile_specific_data,
        Box::new(move |status, cert| *sink.borrow_mut() = Some((status, cert))),
    );
    let answer = result.borrow_mut().take();
    answer.expect("the callback ran")
}

/// `ExpectReport`: the histogram has `count` samples of `value`.
fn expect_report(histograms: &Histograms, value: i64, count: usize) {
    assert_eq!(histograms.samples(STATUS_HISTOGRAM), vec![value; count]);
}

/// The one call that a flow received, with the arguments of the C++ mock
/// expectation.
fn expect_one_call(flow: &FakeFlow, expected: FlowCall) {
    let calls = flow.calls.borrow();
    assert_eq!(calls.len(), 1, "the flow is called once");
    assert_eq!(calls[0], expected);
}

fn rsa_call(profile_specific_data: Option<CertProfileSpecificData>) -> FlowCall {
    FlowCall {
        certificate_profile: FAKE_PROFILE,
        account_email: FAKE_USER_EMAIL.to_owned(),
        request_origin: FAKE_ORIGIN.to_owned(),
        force_new_key: true,
        key_crypto_type: KeyType::Rsa,
        key_name: FAKE_KEY_NAME.to_owned(),
        profile_specific_data,
    }
}

/// `DefaultFlowSuccess`.
#[test]
fn default_flow_success() {
    let s = setup(
        true,
        false,
        AttestationStatus::Success,
        AttestationStatus::UnspecifiedFailure,
    );
    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Rsa, None);

    assert_eq!(1, s.decider.calls.get());
    expect_one_call(&s.default, rsa_call(None));
    assert!(s.fallback.calls.borrow().is_empty());
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);
    // No proxy, run default flow, and default flow works.
    expect_report(&s.histograms, 0b001100, 1);
}

/// `DefaultFlowSuccessWithDeviceSetupCertificate`.
#[test]
fn default_flow_success_with_device_setup_certificate() {
    let s = setup(
        true,
        false,
        AttestationStatus::Success,
        AttestationStatus::UnspecifiedFailure,
    );
    let profile_specific_data =
        CertProfileSpecificData::DeviceSetup(DeviceSetupCertificateRequestMetadata {
            id: b"random_id".to_vec(),
            content_binding: b"content_binding".to_vec(),
        });
    let (status, cert) = get_certificate(
        &s.flow,
        AttestationCertificateProfile::ProfileDeviceSetupCertificate,
        KeyType::Rsa,
        Some(profile_specific_data.clone()),
    );

    assert_eq!(1, s.decider.calls.get());
    let calls = s.default.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].certificate_profile,
        AttestationCertificateProfile::ProfileDeviceSetupCertificate
    );
    assert_eq!(calls[0].profile_specific_data, Some(profile_specific_data));
    drop(calls);
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);
    expect_report(&s.histograms, 0b001100, 1);
}

/// `DefaultFlowSuccessWithECC`.
#[test]
fn default_flow_success_with_ecc() {
    let s = setup(
        true,
        false,
        AttestationStatus::Success,
        AttestationStatus::UnspecifiedFailure,
    );
    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Ecc, None);

    assert_eq!(1, s.decider.calls.get());
    expect_one_call(
        &s.default,
        FlowCall {
            key_crypto_type: KeyType::Ecc,
            ..rsa_call(None)
        },
    );
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);
    expect_report(&s.histograms, 0b001100, 1);
}

/// `DefaultFlowFailureAndFallback`.
#[test]
fn default_flow_failure_and_fallback() {
    let s = setup(
        true,
        false,
        AttestationStatus::UnspecifiedFailure,
        AttestationStatus::Success,
    );
    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Rsa, None);

    assert_eq!(1, s.decider.calls.get());
    expect_one_call(&s.default, rsa_call(None));
    expect_one_call(&s.fallback, rsa_call(None));
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);
    // No proxy, run default flow, and default flow fails, but the fallback works.
    expect_report(&s.histograms, 0b001011, 1);
}

/// `SkipDefaultFlow`: the proxy is there and the default flow is not valid, so
/// the fallback is used at once.
#[test]
fn skip_default_flow() {
    let s = setup(
        false,
        true,
        AttestationStatus::Success,
        AttestationStatus::Success,
    );
    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Rsa, None);

    assert_eq!(1, s.decider.calls.get());
    assert!(s.default.calls.borrow().is_empty());
    expect_one_call(&s.fallback, rsa_call(None));
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);
    // Has proxy, falls back directly, and the fallback works.
    expect_report(&s.histograms, 0b100011, 1);
}

/// `FallbackTwice`: the second request checks the decider again, and the
/// factory is initialized only once.
#[test]
fn fallback_twice() {
    let s = setup(
        false,
        true,
        AttestationStatus::Success,
        AttestationStatus::Success,
    );
    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Rsa, None);
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);

    let (status, cert) = get_certificate(&s.flow, FAKE_PROFILE, KeyType::Rsa, None);
    assert_eq!(status, AttestationStatus::Success);
    assert_eq!(cert, FAKE_CERT);

    assert_eq!(2, s.decider.calls.get());
    assert_eq!(2, s.fallback.calls.borrow().len());
    assert_eq!(1, s.initialize_calls.get());
    // Has proxy, falls back directly, and the fallback works twice.
    expect_report(&s.histograms, 0b100011, 2);
}

/// The fallback answers after the object is dropped. The C++ binds the
/// fallback callback with the WeakPtr too, so the caller's callback does not
/// run.
#[test]
fn fallback_answer_after_drop_does_not_run_callback() {
    let decider = Rc::new(FakeDecider {
        is_valid: false,
        has_proxy: false,
        calls: Cell::new(0),
    });
    let default = FakeFlow::new(AttestationStatus::Success);
    let fallback = FakeFlow::deferred(AttestationStatus::Success);
    let factory = FakeFactory {
        default: Rc::clone(&default),
        fallback: Rc::clone(&fallback),
        initialize_calls: Rc::new(Cell::new(0)),
    };
    let histograms = Histograms::default();
    let flow = AttestationFlowAdaptive::with_parts(
        Box::new(FakeServerProxy),
        histograms,
        Box::new(Rc::clone(&decider)),
        Box::new(factory),
    );
    let result: Rc<RefCell<Option<(AttestationStatus, String)>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    flow.get_certificate(
        FAKE_PROFILE,
        &AccountId::from_user_email(FAKE_USER_EMAIL),
        FAKE_ORIGIN,
        true,
        KeyType::Rsa,
        FAKE_KEY_NAME,
        None,
        Box::new(move |status, cert| *sink.borrow_mut() = Some((status, cert))),
    );
    assert_eq!(1, fallback.calls.borrow().len());
    drop(flow);
    fallback.answer();
    assert!(result.borrow().is_none());
}
