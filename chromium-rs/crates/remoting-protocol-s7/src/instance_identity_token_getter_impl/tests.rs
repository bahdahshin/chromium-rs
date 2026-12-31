// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/base/instance_identity_token_getter_impl_unittest.cc`.
//!
//! The C++ tests answer the requests with a `TestURLLoaderFactory`. Here the
//! client is a fake that counts the requests and answers them with a response
//! that the test sets. The getter's own logic is what the tests check: the
//! cache, the queue of callbacks, the expiration and the parsing of the token.
//!
//! `SingleRequestWithCustomMetadataServer` runs the real
//! `ComputeEngineServiceClient` over the URL loader fake in `tests/fake_network`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::strings::base64_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use net_base_s2::net_error_list::ERR_FAILED;
use net_http_s1::http_status_code::HttpStatusCode;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::instance_identity_token_getter::{
    InstanceIdentityTokenGetter, TokenCallback,
};
use remoting_base_s7::compute_engine_service_client::ResponseCallback;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s7::simple_url_loader::SimpleURLLoader;

use super::{ComputeEngineIdentityClient, InstanceIdentityTokenGetterImpl};
use fake_network::{FakeNetwork, TestEnvironment};

mod fake_network;

const K_TEST_AUDIENCE: &str = "audience_for_testing";

/// The host that `GCE_METADATA_HOST` gives in the custom server test.
const K_TEST_METADATA_SERVER_HOST: &str = "override.google.internal";

/// The identity token request that the custom server test expects.
const K_OVERRIDDEN_METADATA_REQUEST_URL: &str = "http://override.google.internal/computeMetadata/v1/instance/service-accounts/default/identity?audience=audience_for_testing&format=full";

/// `kHttpMetadataRequestUrl`: the audience that the requests use.
const K_JWT_WITHOUT_PADDING: &str = concat!(
    // Header
    "eyJhbGciOiJSUzI1NiIsImtpZCI6ImtpZC1zaWduYXR1cmUiLCJ0eXAiOiJKV1QifQ.",
    // Payload
    "eyJhdWQiOiJhdWRpZW5jZV9mb3JfdGVzdGluZyIsImF6cCI6IjEyMzQ1IiwiZXhwIjo1NzQw",
    "MTcsImdvb2dsZSI6eyJjb21wdXRlX2VuZ2luZSI6eyJpbnN0YW5jZV9pZCI6IjEyMzQ1Njc4",
    "OSIsImluc3RhbmNlX25hbWUiOiJteS1pbnN0YW5jZSIsInByb2plY3RfaWQiOiJteS1wcm9q",
    "ZWN0IiwicHJvamVjdF9udW1iZXIiOjU0MzIxLCJ6b25lIjoidXMtd2lsZC13ZXN0MS16In19",
    "LCJpYXQiOjU3MDQxNywiaXNzIjoiRzAwZ2xlIiwic3ViIjoiMTIzNDUifQ.",
    // Signature
    "SIGNATURE!!",
);

/// The `google` member of the payload of the test tokens.
const K_COMPUTE_ENGINE_GOOGLE: &str = concat!(
    r#"{"compute_engine":{"instance_id":"123456789","#,
    r#""instance_name":"my-instance","project_id":"my-project","#,
    r#""project_number":54321,"zone":"us-wild-west1-z"}}"#,
);

/// The JSON of the header of the test tokens, with the keys in order.
const K_JWT_HEADER_JSON: &str = r#"{"alg":"RS256","kid":"kid-signature","typ":"JWT"}"#;

/// The JSON of the payload of a test token that expires in 60 minutes, with
/// the `google` member `google`.
fn payload_json(now: Time, google: &str) -> String {
    let iat = now.to_time_t();
    let exp = (now + TimeDelta::from_minutes(60)).to_time_t();
    format!(
        r#"{{"aud":"{K_TEST_AUDIENCE}","azp":"12345","exp":{exp},"google":{google},"iat":{iat},"iss":"G00gle","sub":"12345"}}"#
    )
}

fn encode_payload(now: Time) -> String {
    base64_encode(payload_json(now, K_COMPUTE_ENGINE_GOOGLE).as_bytes())
}

fn encode_header() -> String {
    base64_encode(K_JWT_HEADER_JSON.as_bytes())
}

/// `GenerateValidJwt(now)`.
fn generate_valid_jwt(now: Time) -> String {
    format!("{}.{}.signature", encode_header(), encode_payload(now))
}

/// The fake client. Each request is held, and answered with the response that
/// is set when the held requests are delivered, as the URL loader does later.
struct FakeClient {
    request_count: Cell<usize>,
    last_audience: RefCell<Option<String>>,
    response: RefCell<Option<HttpStatus>>,
    waiting: RefCell<Vec<ResponseCallback>>,
    queue: TaskQueue,
}

impl FakeClient {
    fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            request_count: Cell::new(0),
            last_audience: RefCell::new(None),
            response: RefCell::new(None),
            waiting: RefCell::new(Vec::new()),
            queue,
        })
    }

    /// Answers the held requests with the response that is set. The answers
    /// run as tasks of the queue.
    fn deliver(&self) {
        let response = self
            .response
            .borrow()
            .clone()
            .unwrap_or_else(|| HttpStatus::from_net_error(ERR_FAILED));
        for callback in self.waiting.borrow_mut().drain(..) {
            let response = response.clone();
            self.queue.post(move || callback(response));
        }
    }
}

/// The fake is shared between the test and the getter, which owns one `Rc`.
struct SharedFakeClient(Rc<FakeClient>);

impl ComputeEngineIdentityClient for SharedFakeClient {
    fn get_instance_identity_token(&self, audience: &str, callback: ResponseCallback) {
        self.0.request_count.set(self.0.request_count.get() + 1);
        *self.0.last_audience.borrow_mut() = Some(audience.to_string());
        self.0.waiting.borrow_mut().push(callback);
    }
}

struct Fixture {
    queue: TaskQueue,
    client: Rc<FakeClient>,
    getter: InstanceIdentityTokenGetterImpl<SharedFakeClient>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let client = FakeClient::new(queue.clone());
        let getter = InstanceIdentityTokenGetterImpl::with_client(
            K_TEST_AUDIENCE,
            SharedFakeClient(client.clone()),
            queue.clone(),
        );
        Self {
            queue,
            client,
            getter,
        }
    }

    fn set_response(&self, body: &str) {
        *self.client.response.borrow_mut() = Some(HttpStatus::from_http_status_code_with_body(
            HttpStatusCode(200),
            body,
        ));
    }

    fn set_error_response(&self, status: HttpStatusCode) {
        *self.client.response.borrow_mut() = Some(HttpStatus::from_http_status_code(status));
    }

    /// Delivers the held requests and runs the queue until it is idle.
    fn run_until_quit(&self) {
        self.client.deliver();
        self.queue.run_until_idle();
    }

    fn request_count(&self) -> usize {
        self.client.request_count.get()
    }

    fn retrieve(&mut self, tokens: &Rc<RefCell<Vec<String>>>) {
        self.getter.retrieve_token(record(tokens));
    }
}

/// A callback that records the tokens it gets.
fn record(tokens: &Rc<RefCell<Vec<String>>>) -> TokenCallback {
    let tokens = tokens.clone();
    Box::new(move |token: &str| tokens.borrow_mut().push(token.to_string()))
}

/// Checks that `tokens` has `count` entries and that each is `expected`.
fn assert_tokens(tokens: &Rc<RefCell<Vec<String>>>, count: usize, expected: &str) {
    let tokens = tokens.borrow();
    assert_eq!(tokens.len(), count);
    for token in tokens.iter() {
        assert_eq!(token, expected);
    }
}

#[test]
fn single_request() {
    let mut fixture = Fixture::new();
    let valid_jwt = generate_valid_jwt(fixture.queue.now());
    let tokens = Rc::new(RefCell::new(Vec::new()));
    fixture.set_response(&valid_jwt);

    fixture.retrieve(&tokens);
    fixture.run_until_quit();

    assert_tokens(&tokens, 1, &valid_jwt);
    assert_eq!(fixture.request_count(), 1);
    assert_eq!(
        fixture.client.last_audience.borrow().as_deref(),
        Some(K_TEST_AUDIENCE)
    );
}

#[test]
fn jwt_without_padding() {
    let mut fixture = Fixture::new();
    let tokens = Rc::new(RefCell::new(Vec::new()));
    // Base64 decoding fails if the padding is strict.
    fixture.set_response(K_JWT_WITHOUT_PADDING);

    fixture.retrieve(&tokens);
    fixture.run_until_quit();

    assert_tokens(&tokens, 1, K_JWT_WITHOUT_PADDING);
    assert_eq!(fixture.request_count(), 1);
}

#[test]
fn multiple_requests() {
    const K_QUEUED_CALLBACK_COUNT: usize = 10;

    let mut fixture = Fixture::new();
    let valid_jwt = generate_valid_jwt(fixture.queue.now());
    let tokens = Rc::new(RefCell::new(Vec::new()));
    for _ in 0..K_QUEUED_CALLBACK_COUNT {
        fixture.retrieve(&tokens);
    }
    fixture.set_response(&valid_jwt);
    fixture.run_until_quit();

    assert_tokens(&tokens, K_QUEUED_CALLBACK_COUNT, &valid_jwt);
    assert_eq!(fixture.request_count(), 1);
}

#[test]
fn cached_token_returned() {
    let mut fixture = Fixture::new();
    let valid_jwt = generate_valid_jwt(fixture.queue.now());
    let first = Rc::new(RefCell::new(Vec::new()));
    fixture.retrieve(&first);
    fixture.set_response(&valid_jwt);
    fixture.run_until_quit();
    assert_tokens(&first, 1, &valid_jwt);

    // The second call gets the token without a request to the service.
    fixture.set_response("");
    let second = Rc::new(RefCell::new(Vec::new()));
    fixture.retrieve(&second);
    fixture.run_until_quit();

    assert_tokens(&second, 1, &valid_jwt);
    assert_eq!(fixture.request_count(), 1);
}

#[test]
fn cached_token_ignored() {
    let mut fixture = Fixture::new();
    let first_jwt_response = generate_valid_jwt(fixture.queue.now());
    let first = Rc::new(RefCell::new(Vec::new()));
    fixture.retrieve(&first);
    fixture.set_response(&first_jwt_response);
    fixture.run_until_quit();
    assert_tokens(&first, 1, &first_jwt_response);

    // An hour later the token is about to expire, so a new one is requested.
    fixture.queue.fast_forward_by(TimeDelta::from_hours(1));
    let second_jwt_response = generate_valid_jwt(fixture.queue.now());
    fixture.set_response(&second_jwt_response);
    let second = Rc::new(RefCell::new(Vec::new()));
    fixture.retrieve(&second);
    fixture.run_until_quit();

    assert_tokens(&second, 1, &second_jwt_response);
    assert_eq!(fixture.request_count(), 2);
}

#[test]
fn service_failure_returns_empty_string() {
    let mut fixture = Fixture::new();
    let tokens = Rc::new(RefCell::new(Vec::new()));
    fixture.retrieve(&tokens);
    fixture.set_error_response(HttpStatusCode(400));
    fixture.run_until_quit();

    assert_tokens(&tokens, 1, "");
}

#[test]
fn unsigned_jwt_returns_empty_token() {
    let mut fixture = Fixture::new();
    let tokens = Rc::new(RefCell::new(Vec::new()));
    // The token has no signature.
    let body = format!(
        "{}.{}",
        encode_header(),
        encode_payload(fixture.queue.now())
    );
    fixture.set_response(&body);

    fixture.retrieve(&tokens);
    fixture.run_until_quit();

    assert_tokens(&tokens, 1, "");
}

/// The payload of a test token with the `google` member `google`.
fn payload_with_google(now: Time, google: &str) -> String {
    payload_json(now, google)
}

/// The cases of `InvalidJwtReturnsEmptyToken`: each has a header and a payload
/// that are not a valid token, and a name for the case.
fn invalid_jwt_cases(now: Time) -> Vec<(&'static str, String, String)> {
    let header = encode_header();
    let payload = encode_payload(now);
    let dict_empty = base64_encode(b"{}");
    let json_header = K_JWT_HEADER_JSON.to_string();
    let json_payload = payload_json(now, K_COMPUTE_ENGINE_GOOGLE);
    vec![
        ("EmptyHeaderAndPayload", String::new(), String::new()),
        ("ExtraTokenSegment", format!("a.{header}"), payload.clone()),
        (
            "ExtraPadding",
            format!("{header}===="),
            format!("{payload}===="),
        ),
        ("EmptyHeader", String::new(), payload.clone()),
        ("EmptyPayload", header.clone(), String::new()),
        ("HeaderIsAnEmptyDict", dict_empty.clone(), payload.clone()),
        ("PayloadIsAnEmptyDict", header.clone(), dict_empty.clone()),
        (
            "HeaderNotBase64Encoded",
            json_header.clone(),
            payload.clone(),
        ),
        (
            "PayloadNotBase64Encoded",
            header.clone(),
            json_payload.clone(),
        ),
        (
            "HeaderIsNotValidJson",
            base64_encode(b"I'm JSON!"),
            payload.clone(),
        ),
        (
            "PayloadIsNotValidJson",
            header.clone(),
            base64_encode(b"I'm JSON!"),
        ),
        (
            "HeaderIsMissingMembers",
            base64_encode(br#"{"alg":"RS256","typ":"JWT"}"#),
            payload.clone(),
        ),
        (
            "PayloadIsMissingMembers",
            header.clone(),
            base64_encode(br#"{"iss":"blergh"}"#),
        ),
        (
            "NoComputeEngineDict",
            header.clone(),
            base64_encode(payload_with_google(now, "{}").as_bytes()),
        ),
        (
            "EmptyComputeEngineDict",
            header.clone(),
            base64_encode(payload_with_google(now, r#"{"compute_engine":{}}"#).as_bytes()),
        ),
        (
            "ComputeEngineDictMissingValues",
            header,
            base64_encode(
                payload_with_google(
                    now,
                    r#"{"compute_engine":{"instance_id":"test-instance-id"}}"#,
                )
                .as_bytes(),
            ),
        ),
    ]
}

#[test]
fn invalid_jwt_returns_empty_token() {
    for (name, header, payload) in invalid_jwt_cases(Time::UNIX_EPOCH + TimeDelta::from_hours(1)) {
        let mut fixture = Fixture::new();
        let tokens = Rc::new(RefCell::new(Vec::new()));
        fixture.set_response(&format!("{header}.{payload}.signature"));

        fixture.retrieve(&tokens);
        fixture.run_until_quit();

        assert_eq!(tokens.borrow().len(), 1, "case {name}");
        assert_eq!(tokens.borrow()[0], "", "case {name}");
    }
}

#[test]
fn single_request_with_custom_metadata_server() {
    // The client reads GCE_METADATA_HOST when it is made, so the variable is set
    // for the time that the getter is made, as the C++ test recreates the getter.
    // No other test of this crate makes a real client.
    std::env::set_var("GCE_METADATA_HOST", K_TEST_METADATA_SERVER_HOST);
    let queue = TaskQueue::default();
    SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
        queue: queue.clone(),
    }));
    let network = Rc::new(FakeNetwork::default());
    let network_dyn: Rc<dyn SharedURLLoaderFactory> = network.clone();
    let mut getter =
        InstanceIdentityTokenGetterImpl::new(K_TEST_AUDIENCE, network_dyn, queue.clone());
    std::env::remove_var("GCE_METADATA_HOST");

    let valid_jwt = generate_valid_jwt(queue.now());
    let tokens = Rc::new(RefCell::new(Vec::new()));
    getter.retrieve_token(record(&tokens));
    queue.run_until_idle();

    assert_eq!(
        network.most_recent_url().as_deref(),
        Some(K_OVERRIDDEN_METADATA_REQUEST_URL)
    );
    network.answer_most_recent(200, valid_jwt.as_bytes());
    queue.run_until_idle();

    assert_tokens(&tokens, 1, &valid_jwt);
    assert_eq!(network.request_count(), 1);
}
