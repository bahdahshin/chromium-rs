// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `tachyon_authed_client_impl`, ported from
//! `tachyon_authed_client_impl_unittest.cc`.
//!
//! The fakes are those of `fakes/fake_token_manager` and
//! `fakes/fake_tachyon_client`. The C++ `RunLoop` waits are not needed: the
//! fakes keep what they are given, and the test checks it at once. The proto
//! is a [`TestingMessage`] with one integer field, which is enough for the
//! serialization.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
use chromeos_ash_s14::tachyon_client::{AuthFailureCallback, TachyonClient};
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_authed_client::{MessageLite, TachyonAuthedClient};
use chromeos_ash_s6::token_manager::TokenManager;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

use crate::tachyon_authed_client_impl::TachyonAuthedClientImpl;

const OAUTH_TOKEN_1: &str = "oauth-token1";
const OAUTH_TOKEN_2: &str = "oauth-token2";
const MAX_RETRIES: i32 = 2;
const URL: &str = "https:://test.com";
const PROTO_CONTENT_TYPE: &str = "application/x-protobuf";
const JSON_CONTENT_TYPE: &str = "application/json";

/// A message with one integer field, as the `TestingMessage` of the C++ test.
struct TestingMessage {
    int_field: i32,
}

impl MessageLite for TestingMessage {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.int_field.to_le_bytes().to_vec()
    }
}

fn annotation() -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 1,
    }
}

/// The fake `TokenManager`. Its state is shared with the test.
#[derive(Default)]
struct FakeTokenManagerState {
    token_string: Option<String>,
    fetched_version: i32,
    success_callback: Option<Box<dyn FnOnce(bool)>>,
}

struct FakeTokenManager {
    state: Rc<RefCell<FakeTokenManagerState>>,
}

impl TokenManager for FakeTokenManager {
    fn get_token_string(&mut self) -> Option<String> {
        self.state.borrow().token_string.clone()
    }

    fn get_fetched_version(&mut self) -> i32 {
        self.state.borrow().fetched_version
    }

    fn force_fetch_token(&mut self, success_callback: Box<dyn FnOnce(bool)>) {
        self.state.borrow_mut().success_callback = Some(success_callback);
    }
}

/// The fake `TachyonClient`. It keeps the last request it was given.
#[derive(Default)]
struct FakeClientState {
    request_data: Option<Box<RequestDataWrapper<TachyonResponse>>>,
    oauth_token: String,
    auth_failure_cb: Option<AuthFailureCallback>,
}

struct FakeTachyonClient {
    state: Rc<RefCell<FakeClientState>>,
}

impl TachyonClient for FakeTachyonClient {
    fn start_request(
        &self,
        request_data: Box<RequestDataWrapper<TachyonResponse>>,
        oauth_token: String,
        auth_failure_cb: AuthFailureCallback,
    ) {
        let mut state = self.state.borrow_mut();
        state.request_data = Some(request_data);
        state.oauth_token = oauth_token;
        state.auth_failure_cb = Some(auth_failure_cb);
    }
}

/// The fields of the last request that the tests compare.
#[derive(Debug, PartialEq)]
struct RequestSnapshot {
    max_retries: i32,
    oauth_retry_num: i32,
    oauth_version: i32,
    url: String,
    content_data: Vec<u8>,
    content_type: String,
}

/// The objects of one test.
struct Fixture {
    client_state: Rc<RefCell<FakeClientState>>,
    token_state: Rc<RefCell<FakeTokenManagerState>>,
    token_manager: Rc<RefCell<dyn TokenManager>>,
    /// The statuses of the responses, as `TestFuture` receives them.
    results: Rc<RefCell<Vec<Status>>>,
}

impl Fixture {
    fn new() -> Fixture {
        let token_state = Rc::new(RefCell::new(FakeTokenManagerState::default()));
        let token_manager: Rc<RefCell<dyn TokenManager>> =
            Rc::new(RefCell::new(FakeTokenManager {
                state: token_state.clone(),
            }));
        Fixture {
            client_state: Rc::new(RefCell::new(FakeClientState::default())),
            token_state,
            token_manager,
            results: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn authed_client(&self) -> TachyonAuthedClientImpl {
        TachyonAuthedClientImpl::new(
            Box::new(FakeTachyonClient {
                state: self.client_state.clone(),
            }),
            self.token_manager.clone(),
        )
    }

    fn set_token_string(&self, token: Option<&str>) {
        self.token_state.borrow_mut().token_string = token.map(str::to_owned);
    }

    fn set_fetched_version(&self, version: i32) {
        self.token_state.borrow_mut().fetched_version = version;
    }

    /// `WaitForForceFetchRequest`: the fetch must be pending.
    fn wait_for_force_fetch_request(&self) {
        assert!(
            self.token_state.borrow().success_callback.is_some(),
            "no token fetch is pending"
        );
    }

    /// `ExecuteFetchCallback`.
    fn execute_fetch_callback(&self, success: bool) {
        let callback = self.token_state.borrow_mut().success_callback.take();
        let callback = callback.expect("no token fetch is pending");
        callback(success);
    }

    /// `WaitForRequest`: a request must have been started.
    fn wait_for_request(&self) {
        assert!(
            self.client_state.borrow().request_data.is_some(),
            "no request was started"
        );
    }

    fn oauth_token(&self) -> String {
        self.client_state.borrow().oauth_token.clone()
    }

    fn request_snapshot(&self) -> RequestSnapshot {
        let state = self.client_state.borrow();
        let request = state.request_data.as_ref().expect("no request was started");
        RequestSnapshot {
            max_retries: request.max_retries,
            oauth_retry_num: request.oauth_retry_num,
            oauth_version: request.oauth_version,
            url: request.url.clone(),
            content_data: request.content_data.clone(),
            content_type: request.content_type.clone(),
        }
    }

    /// `ExecuteAuthFailCb`: the client passes its request back as rejected.
    fn execute_auth_fail_cb(&self) {
        let (request, callback) = {
            let mut state = self.client_state.borrow_mut();
            (state.request_data.take(), state.auth_failure_cb.take())
        };
        let callback = callback.expect("no auth failure callback is set");
        let request = request.expect("no request is pending");
        callback(request);
    }

    /// `request_data_wrapper`: a request whose response goes to `results`.
    fn request_data_wrapper(&self, content_type: &str) -> Box<RequestDataWrapper<TachyonResponse>> {
        let results = self.results.clone();
        Box::new(RequestDataWrapper::with_content_type(
            annotation(),
            URL,
            MAX_RETRIES,
            Box::new(move |response: TachyonResponse| {
                results.borrow_mut().push(response.status());
            }),
            content_type,
        ))
    }

    /// The status of the only response, as `TestFuture::Get` gives it.
    fn only_status(&self) -> Status {
        let results = self.results.borrow();
        assert_eq!(results.len(), 1, "the response must come exactly once");
        results[0]
    }
}

fn proto_message() -> Box<dyn MessageLite> {
    Box::new(TestingMessage { int_field: 1234 })
}

fn request_string() -> Vec<u8> {
    TestingMessage { int_field: 1234 }.serialize_as_string()
}

#[test]
fn initially_authed() {
    let fixture = Fixture::new();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    let mut client = fixture.authed_client();

    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_request();
    assert_eq!(fixture.oauth_token(), OAUTH_TOKEN_1);
    assert_eq!(
        fixture.request_snapshot(),
        RequestSnapshot {
            max_retries: MAX_RETRIES,
            oauth_retry_num: 0,
            oauth_version: 1,
            url: URL.to_string(),
            content_data: request_string(),
            content_type: PROTO_CONTENT_TYPE.to_string(),
        }
    );
}

#[test]
fn initially_authed_request_string() {
    let fixture = Fixture::new();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    let mut client = fixture.authed_client();

    client.start_authed_request_string(
        fixture.request_data_wrapper(JSON_CONTENT_TYPE),
        request_string(),
    );

    fixture.wait_for_request();
    assert_eq!(fixture.oauth_token(), OAUTH_TOKEN_1);
    assert_eq!(
        fixture.request_snapshot(),
        RequestSnapshot {
            max_retries: MAX_RETRIES,
            oauth_retry_num: 0,
            oauth_version: 1,
            url: URL.to_string(),
            content_data: request_string(),
            content_type: JSON_CONTENT_TYPE.to_string(),
        }
    );
}

#[test]
fn not_initially_authed() {
    let fixture = Fixture::new();
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_force_fetch_request();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    fixture.execute_fetch_callback(true);

    fixture.wait_for_request();
    assert_eq!(fixture.oauth_token(), OAUTH_TOKEN_1);
    let snapshot = fixture.request_snapshot();
    assert_eq!(snapshot.max_retries, MAX_RETRIES);
    assert_eq!(snapshot.oauth_retry_num, 0);
    assert_eq!(snapshot.oauth_version, 1);
    assert_eq!(snapshot.url, URL);
    assert_eq!(snapshot.content_data, request_string());
}

#[test]
fn auth_fail_retry_new_fetch() {
    let fixture = Fixture::new();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_request();
    fixture.execute_auth_fail_cb();

    fixture.wait_for_force_fetch_request();
    fixture.set_token_string(Some(OAUTH_TOKEN_2));
    fixture.set_fetched_version(2);
    fixture.execute_fetch_callback(true);

    fixture.wait_for_request();
    assert_eq!(fixture.oauth_token(), OAUTH_TOKEN_2);
    let snapshot = fixture.request_snapshot();
    assert_eq!(snapshot.max_retries, MAX_RETRIES);
    assert_eq!(snapshot.oauth_retry_num, 1);
    assert_eq!(snapshot.oauth_version, 2);
    assert_eq!(snapshot.url, URL);
    assert_eq!(snapshot.content_data, request_string());
}

#[test]
fn auth_fail_retry_already_fetched() {
    let fixture = Fixture::new();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_request();
    // Simulate new token fetched before auth failure callback.
    fixture.set_token_string(Some(OAUTH_TOKEN_2));
    fixture.set_fetched_version(2);
    fixture.execute_auth_fail_cb();

    fixture.wait_for_request();
    assert_eq!(fixture.oauth_token(), OAUTH_TOKEN_2);
    let snapshot = fixture.request_snapshot();
    assert_eq!(snapshot.max_retries, MAX_RETRIES);
    assert_eq!(snapshot.oauth_retry_num, 1);
    assert_eq!(snapshot.oauth_version, 2);
    assert_eq!(snapshot.url, URL);
    assert_eq!(snapshot.content_data, request_string());
}

#[test]
fn auth_retry_failed() {
    let fixture = Fixture::new();
    fixture.set_token_string(Some(OAUTH_TOKEN_1));
    fixture.set_fetched_version(1);
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_request();
    // Simulate new token fetched before auth failure callback.
    fixture.set_token_string(Some(OAUTH_TOKEN_2));
    fixture.set_fetched_version(2);
    fixture.execute_auth_fail_cb();

    fixture.wait_for_request();
    fixture.execute_auth_fail_cb();

    assert_eq!(fixture.only_status(), Status::AuthError);
}

#[test]
fn token_fetch_failed() {
    let fixture = Fixture::new();
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_force_fetch_request();
    fixture.execute_fetch_callback(false);

    assert_eq!(fixture.only_status(), Status::AuthError);
}

#[test]
fn fetch_succeeded_null_token() {
    let fixture = Fixture::new();
    let mut client = fixture.authed_client();
    client.start_authed_request(
        fixture.request_data_wrapper(PROTO_CONTENT_TYPE),
        proto_message(),
    );

    fixture.wait_for_force_fetch_request();
    fixture.set_token_string(None);
    fixture.execute_fetch_callback(true);

    assert_eq!(fixture.only_status(), Status::AuthError);
}
