// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `remoting/host/remoting_register_support_host_request_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::remoting::v1::chrome_os_enterprise_options::ChromeOsEnterpriseOptions;
use chromium_proto::remoting::proto::remoting::v1::remote_support_host_messages::{
    RegisterSupportHostRequest as RegisterSupportHostRequestProto, RegisterSupportHostResponse,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_protocol_s3::remote_support_service::RemoteSupportHostStruct;
use remoting_signaling_4::signaling_address::SignalingAddress;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;

use super::{
    RegisterSupportHostClient, RegisterSupportHostResponseCallback,
    RemotingRegisterSupportHostRequest,
};
use crate::register_support_host_request_base::{HostEnvironment, RegisterHostCallback};
use crate::test_support::{
    FakeKeyLibrary, FakeOAuthTokenGetter, FakeSignalStrategy, SUPPORT_ID_LIFETIME,
};

const PUBLIC_KEY: &str = "fake_public_key";
const HOST_VERSION: &str = "1.2.3.4";
const HOST_OS_NAME: &str = "Linux";
const HOST_OS_VERSION: &str = "Ubuntu 22.04";
const SUPPORT_ID: &str = "123321456654";
const FTL_ID: &str = "fake_user@domain.com/chromoting_ftl_abc123";
const TEST_AUTHORIZED_HELPER: &str = "helpful_dude@chromoting.com";

type RequestHandler =
    Box<dyn FnMut(Box<RegisterSupportHostRequestProto>, RegisterSupportHostResponseCallback)>;

/// The client of the tests. Each request goes to `handler`, which answers it.
struct MockClient {
    handler: RequestHandler,
}

impl RegisterSupportHostClient for MockClient {
    fn register_support_host(
        &mut self,
        request: Box<RegisterSupportHostRequestProto>,
        callback: RegisterSupportHostResponseCallback,
    ) {
        (self.handler)(request, callback);
    }

    fn cancel_pending_requests(&mut self) {}
}

type TestRequest = RemotingRegisterSupportHostRequest<FakeSignalStrategy, FakeKeyLibrary>;

/// The result that the register callback of the tests saw.
#[derive(Debug, Clone, PartialEq)]
struct Registered {
    status: HttpStatus,
    support_id: String,
    lifetime: TimeDelta,
}

fn environment() -> HostEnvironment {
    HostEnvironment {
        version: HOST_VERSION.to_string(),
        is_chromeos: false,
        linux_distro: HOST_OS_VERSION.to_string(),
    }
}

/// `ValidateRegisterHost`: checks the fields that every registration has.
fn validate_register_host(request: &RegisterSupportHostRequestProto) {
    assert_eq!(request.public_key(), PUBLIC_KEY);
    assert_eq!(request.tachyon_id(), FTL_ID);
    assert_eq!(request.host_version(), HOST_VERSION);
    assert_eq!(request.host_os_name(), HOST_OS_NAME);
    assert_eq!(request.host_os_version(), HOST_OS_VERSION);
}

/// `DoValidateEnterpriseOptionsAndRespondOk`: checks that the enterprise options
/// of the request match `params`.
fn validate_enterprise_options(
    request: &RegisterSupportHostRequestProto,
    params: &ChromeOsEnterpriseParams,
) {
    validate_register_host(request);
    let options: &ChromeOsEnterpriseOptions = request
        .chrome_os_enterprise_options
        .as_ref()
        .expect("enterprise options are set");
    assert_eq!(
        options.allow_troubleshooting_tools,
        Some(params.allow_troubleshooting_tools)
    );
    assert_eq!(
        options.show_troubleshooting_tools,
        Some(params.show_troubleshooting_tools)
    );
    assert_eq!(
        options.allow_reconnections,
        Some(params.allow_reconnections)
    );
    assert_eq!(
        options.allow_file_transfer,
        Some(params.allow_file_transfer)
    );
    assert_eq!(
        options.connection_dialog_required,
        Some(params.connection_dialog_required)
    );
    assert_eq!(options.allow_remote_input, Some(params.allow_remote_input));
    assert_eq!(
        options.allow_clipboard_sync,
        Some(params.allow_clipboard_sync)
    );
    if params.connection_auto_accept_timeout == TimeDelta::ZERO {
        // `ASSERT_FALSE(options.has_connection_auto_accept_timeout())`: the
        // message itself is absent, not only its seconds.
        assert!(options.connection_auto_accept_timeout.is_none());
    } else {
        let timeout = options
            .connection_auto_accept_timeout
            .as_ref()
            .expect("the timeout is set");
        assert_eq!(
            timeout.seconds,
            Some(params.connection_auto_accept_timeout.in_secs())
        );
    }
}

/// The response of the tests: the support ID with its lifetime.
fn ok_response() -> Box<RegisterSupportHostResponse> {
    Box::new(RegisterSupportHostResponse {
        support_id: Some(SUPPORT_ID.to_string()),
        support_id_lifetime_seconds: Some(
            i32::try_from(SUPPORT_ID_LIFETIME.in_secs()).expect("lifetime fits"),
        ),
        ..Default::default()
    })
}

fn ok_status() -> HttpStatus {
    HttpStatus::ok_instance().clone()
}

struct RemotingRegisterSupportHostTest {
    register_host_request: TestRequest,
    simple_host: RemoteSupportHostStruct,
    registered: Rc<RefCell<Vec<Registered>>>,
}

impl RemotingRegisterSupportHostTest {
    /// A fixture whose client answers each request with `handler`.
    fn new(
        handler: impl FnMut(Box<RegisterSupportHostRequestProto>, RegisterSupportHostResponseCallback)
            + 'static,
    ) -> Self {
        let token_getter: Rc<RefCell<dyn remoting_base_s1::oauth_token_getter::OAuthTokenGetter>> =
            Rc::new(RefCell::new(FakeOAuthTokenGetter));
        let client = MockClient {
            handler: Box::new(handler),
        };
        let register_host_request =
            TestRequest::with_client(token_getter, Box::new(client), environment());

        let mut simple_host = RemoteSupportHostStruct {
            public_key: PUBLIC_KEY.to_string(),
            version: HOST_VERSION.to_string(),
            ..Default::default()
        };
        simple_host.operating_system_info.name = HOST_OS_NAME.to_string();
        simple_host.operating_system_info.version = HOST_OS_VERSION.to_string();
        let (account_id, registration_id) = SignalingAddress::from_id(FTL_ID)
            .get_ftl_info()
            .expect("FTL address");
        simple_host.tachyon_account_info.account_id = account_id;
        simple_host.tachyon_account_info.registration_id = registration_id;

        Self {
            register_host_request,
            simple_host,
            registered: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// The callback of `RegisterHost`, which records the result.
    fn register_callback(&self) -> RegisterHostCallback {
        let registered = Rc::clone(&self.registered);
        Box::new(
            move |status: &HttpStatus, support_id: &str, lifetime: TimeDelta| {
                registered.borrow_mut().push(Registered {
                    status: status.clone(),
                    support_id: support_id.to_string(),
                    lifetime,
                });
            },
        )
    }

    /// `RegisterHost`: calls the backend directly, as the C++ test does.
    fn register_host(
        &self,
        host: &RemoteSupportHostStruct,
        params: Option<ChromeOsEnterpriseParams>,
    ) {
        let callback = self.register_callback();
        self.register_host_request
            .with_backend(|backend| backend.register_host_with(host, params.as_ref(), callback));
    }

    fn registered(&self) -> Vec<Registered> {
        self.registered.borrow().clone()
    }
}

fn expected_ok() -> Registered {
    Registered {
        status: ok_status(),
        support_id: SUPPORT_ID.to_string(),
        lifetime: SUPPORT_ID_LIFETIME,
    }
}

#[test]
fn register_ftl() {
    let test = RemotingRegisterSupportHostTest::new(|request, callback| {
        validate_register_host(&request);
        callback(&ok_status(), Some(ok_response()));
    });
    test.register_host(&test.simple_host, None);
    assert_eq!(test.registered(), vec![expected_ok()]);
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
    let test = RemotingRegisterSupportHostTest::new(move |request, callback| {
        validate_enterprise_options(&request, &expected);
        callback(&ok_status(), Some(ok_response()));
    });
    test.register_host(&test.simple_host, Some(params));
    assert_eq!(test.registered(), vec![expected_ok()]);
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
    let test = RemotingRegisterSupportHostTest::new(move |request, callback| {
        validate_enterprise_options(&request, &expected);
        callback(&ok_status(), Some(ok_response()));
    });
    test.register_host(&test.simple_host, Some(params));
    assert_eq!(test.registered(), vec![expected_ok()]);
}

#[test]
fn register_with_authorized_helper() {
    let test = RemotingRegisterSupportHostTest::new(|request, callback| {
        validate_register_host(&request);
        assert_eq!(request.authorized_helper(), TEST_AUTHORIZED_HELPER);
        callback(&ok_status(), Some(ok_response()));
    });
    let mut host = test.simple_host.clone();
    host.authorized_helper_email = TEST_AUTHORIZED_HELPER.to_string();
    test.register_host(&host, None);
    assert_eq!(test.registered(), vec![expected_ok()]);
}

#[test]
fn failed_with_deadline_exceeded() {
    let deadline_exceeded =
        HttpStatus::new(Code::DEADLINE_EXCEEDED, "deadline exceeded".to_string());
    let status_for_client = deadline_exceeded.clone();
    let test = RemotingRegisterSupportHostTest::new(move |request, callback| {
        validate_register_host(&request);
        callback(&status_for_client, None);
    });
    test.register_host(&test.simple_host, None);
    assert_eq!(
        test.registered(),
        vec![Registered {
            status: deadline_exceeded,
            support_id: String::new(),
            lifetime: TimeDelta::ZERO,
        }]
    );
}
