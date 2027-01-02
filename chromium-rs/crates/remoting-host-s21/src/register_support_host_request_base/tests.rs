// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `remoting/host/register_support_host_request_base_unittest.cc`.
//!
//! The C++ tests load a fixed RSA key. The test key library cannot parse it, so
//! the tests generate a key and check the host against its public key.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_host_s12::signal_strategy::State;
use remoting_host_s20::register_support_host_request::RegisterSupportHostRequest;
use remoting_protocol_s3::remote_support_service::RemoteSupportHostStruct;
use remoting_signaling_4::signaling_address::SignalingAddress;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;

use super::{
    HostEnvironment, RegisterHostBackend, RegisterHostCallback, RegisterSupportHostRequestBase,
};
use crate::test_support::{FakeKeyLibrary, FakeSignalStrategy, SUPPORT_ID_LIFETIME};

const SUPPORT_ID: &str = "123321456654";
const FTL_ID: &str = "fake_user@domain.com/chromoting_ftl_abc123";
const TEST_AUTHORIZED_HELPER: &str = "helpful_dude@chromoting.com";

/// The `register_host` of the tests.
type RegisterHostFn = Box<
    dyn FnMut(&RemoteSupportHostStruct, Option<&ChromeOsEnterpriseParams>, RegisterHostCallback),
>;

/// The backend of the tests. `RegisterHost` is a closure that the test sets, and
/// the cancels are counted.
struct TestBackend {
    register_host: RegisterHostFn,
    cancel_calls: Rc<Cell<usize>>,
}

impl RegisterHostBackend for TestBackend {
    fn register_host(
        &mut self,
        host: &RemoteSupportHostStruct,
        enterprise_params: Option<&ChromeOsEnterpriseParams>,
        callback: RegisterHostCallback,
    ) {
        (self.register_host)(host, enterprise_params, callback);
    }

    fn cancel_pending_requests(&mut self) {
        self.cancel_calls.set(self.cancel_calls.get() + 1);
    }
}

type TestRequest = RegisterSupportHostRequestBase<FakeSignalStrategy, FakeKeyLibrary, TestBackend>;

/// The result that the register callback of the tests saw.
#[derive(Debug, Clone, PartialEq)]
struct Registered {
    support_id: String,
    lifetime: TimeDelta,
    error_code: ErrorCode,
}

fn environment() -> HostEnvironment {
    HostEnvironment {
        version: "1.2.3.4".to_string(),
        is_chromeos: false,
        linux_distro: "Ubuntu 22.04".to_string(),
    }
}

/// `ValidateRegisterHost`: checks the fields that every registration has.
fn validate_register_host(host: &RemoteSupportHostStruct, expected_public_key: &str) {
    assert!(!host.version.is_empty());
    assert!(!host.operating_system_info.name.is_empty());
    assert!(!host.operating_system_info.version.is_empty());
    let address = SignalingAddress::create_ftl_signaling_address(
        &host.tachyon_account_info.account_id,
        &host.tachyon_account_info.registration_id,
    );
    assert_eq!(address.id(), FTL_ID);
    assert_eq!(host.public_key, expected_public_key);
}

/// Responds with the support ID of the tests.
fn respond_ok(callback: RegisterHostCallback) {
    callback(HttpStatus::ok_instance(), SUPPORT_ID, SUPPORT_ID_LIFETIME);
}

struct RegisterSupportHostRequestBaseTest {
    register_host_request: Option<TestRequest>,
    signal_strategy: Rc<RefCell<FakeSignalStrategy>>,
    key_pair: Rc<RsaKeyPair<FakeKeyLibrary>>,
    authorized_helper: String,
    cancel_calls: Rc<Cell<usize>>,
    registered: Rc<RefCell<Vec<Registered>>>,
}

impl RegisterSupportHostRequestBaseTest {
    /// A fixture whose backend runs `register_host`, and which starts requests
    /// with `key_pair`.
    fn new(
        key_pair: Rc<RsaKeyPair<FakeKeyLibrary>>,
        register_host: impl FnMut(&RemoteSupportHostStruct, Option<&ChromeOsEnterpriseParams>, RegisterHostCallback)
            + 'static,
    ) -> Self {
        let cancel_calls = Rc::new(Cell::new(0));
        let backend = TestBackend {
            register_host: Box::new(register_host),
            cancel_calls: Rc::clone(&cancel_calls),
        };
        let signal_strategy = Rc::new(RefCell::new(FakeSignalStrategy::new(
            SignalingAddress::from_id(FTL_ID),
        )));
        // Start in disconnected state.
        FakeSignalStrategy::set_state(&signal_strategy, State::Disconnected);
        Self {
            register_host_request: Some(TestRequest::new(backend, environment())),
            signal_strategy,
            key_pair,
            authorized_helper: String::new(),
            cancel_calls,
            registered: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// The callback that the request is started with, which records the result.
    fn register_callback(&self) -> super::RegisterCallback {
        let registered = Rc::clone(&self.registered);
        Box::new(
            move |support_id: &str, lifetime: TimeDelta, error_code: ErrorCode| {
                registered.borrow_mut().push(Registered {
                    support_id: support_id.to_string(),
                    lifetime,
                    error_code,
                });
            },
        )
    }

    fn start_request(&mut self, params: Option<ChromeOsEnterpriseParams>) {
        let callback = self.register_callback();
        let authorized_helper = self.authorized_helper.clone();
        let key_pair = Rc::clone(&self.key_pair);
        let signal_strategy = Rc::clone(&self.signal_strategy);
        self.register_host_request
            .as_mut()
            .expect("request is alive")
            .start_request(
                signal_strategy,
                key_pair,
                &authorized_helper,
                params,
                callback,
            );
    }

    /// Connects the signaling, as the C++ test does with `Connect()`.
    fn connect(&self) {
        FakeSignalStrategy::set_state(&self.signal_strategy, State::Connected);
    }

    /// Disconnects the signaling, as the C++ test does with `Disconnect()`.
    fn disconnect(&self) {
        FakeSignalStrategy::set_state(&self.signal_strategy, State::Disconnected);
    }

    fn drop_request(&mut self) {
        self.register_host_request = None;
    }

    fn registered(&self) -> Vec<Registered> {
        self.registered.borrow().clone()
    }
}

impl Drop for RegisterSupportHostRequestBaseTest {
    fn drop(&mut self) {
        // `~RegisterSupportHostRequestBaseTest`: the request goes before the
        // signal strategy.
        self.register_host_request = None;
    }
}

fn expect_ok(support_id: &str) -> Registered {
    Registered {
        support_id: support_id.to_string(),
        lifetime: SUPPORT_ID_LIFETIME,
        error_code: ErrorCode::Ok,
    }
}

/// A key pair for the tests, and its public key.
fn generate_key_pair() -> (Rc<RsaKeyPair<FakeKeyLibrary>>, String) {
    let key_pair = RsaKeyPair::generate(Rc::new(FakeKeyLibrary));
    let public_key = key_pair.get_public_key();
    (key_pair, public_key)
}

#[test]
fn register_ftl() {
    let (key_pair, public_key) = generate_key_pair();
    let mut test =
        RegisterSupportHostRequestBaseTest::new(key_pair, move |host, params, callback| {
            assert!(params.is_none());
            validate_register_host(host, &public_key);
            respond_ok(callback);
        });
    test.start_request(None);
    test.connect();
    assert_eq!(test.cancel_calls.get(), 1);
    assert_eq!(test.registered(), vec![expect_ok(SUPPORT_ID)]);
}

#[test]
fn register_with_enterprise_options_disabled() {
    let params = ChromeOsEnterpriseParams {
        show_troubleshooting_tools: false,
        allow_troubleshooting_tools: false,
        allow_reconnections: false,
        allow_file_transfer: false,
        connection_dialog_required: false,
        allow_remote_input: false,
        allow_clipboard_sync: false,
        connection_auto_accept_timeout: TimeDelta::ZERO,
        ..ChromeOsEnterpriseParams::default()
    };
    let expected = params.clone();
    let (key_pair, public_key) = generate_key_pair();
    let mut test =
        RegisterSupportHostRequestBaseTest::new(key_pair, move |host, received, callback| {
            assert_eq!(received, Some(&expected));
            validate_register_host(host, &public_key);
            respond_ok(callback);
        });
    test.start_request(Some(params));
    test.connect();
    assert_eq!(test.cancel_calls.get(), 1);
    assert_eq!(test.registered(), vec![expect_ok(SUPPORT_ID)]);
}

#[test]
fn register_with_enterprise_options_enabled() {
    let params = ChromeOsEnterpriseParams {
        show_troubleshooting_tools: true,
        allow_troubleshooting_tools: true,
        allow_reconnections: true,
        allow_file_transfer: true,
        connection_dialog_required: true,
        allow_remote_input: true,
        allow_clipboard_sync: true,
        connection_auto_accept_timeout: TimeDelta::from_secs(30),
        ..ChromeOsEnterpriseParams::default()
    };
    let expected = params.clone();
    let (key_pair, public_key) = generate_key_pair();
    let mut test =
        RegisterSupportHostRequestBaseTest::new(key_pair, move |host, received, callback| {
            assert_eq!(received, Some(&expected));
            validate_register_host(host, &public_key);
            respond_ok(callback);
        });
    test.start_request(Some(params));
    test.connect();
    assert_eq!(test.cancel_calls.get(), 1);
    assert_eq!(test.registered(), vec![expect_ok(SUPPORT_ID)]);
}

#[test]
fn register_with_authorized_helper() {
    let (key_pair, public_key) = generate_key_pair();
    let mut test =
        RegisterSupportHostRequestBaseTest::new(key_pair, move |host, _params, callback| {
            assert!(!host.authorized_helper_email.is_empty());
            assert_eq!(host.authorized_helper_email, TEST_AUTHORIZED_HELPER);
            validate_register_host(host, &public_key);
            respond_ok(callback);
        });
    test.authorized_helper = TEST_AUTHORIZED_HELPER.to_string();
    test.start_request(None);
    test.connect();
    assert_eq!(test.cancel_calls.get(), 1);
    assert_eq!(test.registered(), vec![expect_ok(SUPPORT_ID)]);
}

#[test]
fn failed_with_deadline_exceeded() {
    let (key_pair, _public_key) = generate_key_pair();
    let mut test = RegisterSupportHostRequestBaseTest::new(key_pair, |_host, _params, callback| {
        callback(
            &HttpStatus::new(Code::DEADLINE_EXCEEDED, "deadline exceeded".to_string()),
            "",
            TimeDelta::ZERO,
        );
    });
    test.start_request(None);
    test.connect();
    assert_eq!(test.cancel_calls.get(), 1);
    let registered = test.registered();
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0].error_code, ErrorCode::OperationTimeout);
}

#[test]
fn signaling_disconnected_before_registration_succeeds() {
    let pending: Rc<RefCell<Option<RegisterHostCallback>>> = Rc::new(RefCell::new(None));
    let pending_in_backend = Rc::clone(&pending);
    let (key_pair, _public_key) = generate_key_pair();
    let mut test =
        RegisterSupportHostRequestBaseTest::new(key_pair, move |_host, _params, callback| {
            *pending_in_backend.borrow_mut() = Some(callback);
        });
    test.start_request(None);
    test.connect();
    test.disconnect();
    // The disconnect has cancelled the request and run the callback with the
    // signaling error.
    assert_eq!(test.cancel_calls.get(), 1);
    let registered = test.registered();
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0].error_code, ErrorCode::SignalingError);
    // The registration that was pending answers now. The callback has run
    // already, so nothing is run again.
    let callback = pending
        .borrow_mut()
        .take()
        .expect("register_host was called");
    respond_ok(callback);
    assert_eq!(test.cancel_calls.get(), 1);
    assert_eq!(test.registered().len(), 1);
    test.drop_request();
}
