// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `personal_context_fetcher`, ported from
//! `personal_context_fetcher_unittest.cc`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::personal_context::proto::context_memory_service as proto;
use chromium_proto::wire::{self, Message};
use components_lens_s1::context_memory_error::{ContextMemoryError, ExecutionError};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::net_error_list::{ERR_FAILED, OK};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_parse_s1::gurl;

use crate::personal_context_fetcher::{
    histograms, IdentityManager, LoadCompletion, MessageLite, PersonalContextFetcher,
    SharedUrlLoaderFactory, SimpleUrlLoader, Upload, UrlLoaderRequest,
};

const TEST_ENDPOINT_URL: &str = "https://contextmemoryservice-pa.googleapis.com/v1:fetchContext";
const TEST_PII_ENDPOINT_URL: &str =
    "https://contextmemoryservice-pa.googleapis.com/v1:fetchPiiEntities";
const TEST_MUTATE_ENDPOINT_URL: &str =
    "https://contextmemoryservice-pa.googleapis.com/v1:mutateContext";
const AMBIENT_AUTOFILL: proto::ContextMemoryFeature =
    proto::ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_AMBIENT_AUTOFILL;
const FETCH_HISTOGRAM: &str = "PersonalContext.FetchContext.ErrorStatus.AmbientAutofill";
const MUTATE_HISTOGRAM: &str = "PersonalContext.MutateContext.ErrorStatus.AmbientAutofill";
const HTTP_OK: i32 = 200;
const HTTP_TOO_MANY_REQUESTS: i32 = 429;
const HTTP_FORBIDDEN: i32 = 403;
const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

/// `base::test::TestMessage`: the request metadata of the tests. Its only field
/// is a string, number 1.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestMessage {
    test: String,
    unknown: Vec<u8>,
}

static TEST_MESSAGE_DEFAULT: TestMessage = TestMessage {
    test: String::new(),
    unknown: Vec::new(),
};

impl Message for TestMessage {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_plain::<wire::Str>(&mut self.test, 1, wire_type, r, &mut self.unknown),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_plain::<wire::Str>(w, 1, &self.test);
    }
    fn default_instance() -> &'static Self {
        &TEST_MESSAGE_DEFAULT
    }
}

impl MessageLite for TestMessage {
    fn type_name(&self) -> &str {
        "base.test.TestMessage"
    }
    fn serialize_to_string(&self) -> Vec<u8> {
        self.encode()
    }
}

/// The variation IDs that the fake factory puts into the `X-Client-Data`
/// header. The header value is the IDs joined by commas.
const FAKE_VARIATION_IDS: &str = "12,34";

/// The callback of an access token request.
type TokenCallback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

/// The identity manager of the tests. Each token request is stored until the
/// test answers it.
#[derive(Default)]
struct FakeIdentityManager {
    pending: RefCell<Option<TokenCallback>>,
}

impl FakeIdentityManager {
    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`.
    fn respond_with_token(&self, token: &str) {
        let callback = self
            .pending
            .borrow_mut()
            .take()
            .expect("an access token request is pending");
        callback(
            GoogleServiceAuthError::default(),
            AccessTokenInfo::new(
                token.to_owned(),
                Time::from_origin(TimeDelta::from_hours(1)),
                String::new(),
            ),
        );
    }
    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
        let callback = self
            .pending
            .borrow_mut()
            .take()
            .expect("an access token request is pending");
        callback(error, AccessTokenInfo::default());
    }
}

impl IdentityManager for FakeIdentityManager {
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        consent_level == ConsentLevel::Signin
    }
    fn fetch_primary_account_access_token(
        &self,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
    ) {
        assert_eq!(oauth_consumer_id, OAuthConsumerId::ContextMemoryService);
        assert!(
            self.pending.borrow().is_none(),
            "only one token request at a time"
        );
        *self.pending.borrow_mut() = Some(callback);
    }
}

struct PendingRequest {
    request: UrlLoaderRequest,
    upload: Option<Upload>,
    on_complete: Option<Box<dyn FnOnce(LoadCompletion)>>,
}

/// The URL loader factory of the tests. It keeps every request until the test
/// answers it, like `network::TestURLLoaderFactory`.
#[derive(Default)]
struct FakeUrlLoaderFactory {
    pending: RefCell<Vec<PendingRequest>>,
}

impl FakeUrlLoaderFactory {
    fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }
    /// `GetPendingRequest(index)`: the request and its upload, as sent.
    fn pending_request(&self, index: usize) -> (UrlLoaderRequest, Option<Upload>) {
        let pending = self.pending.borrow();
        let entry = &pending[index];
        (entry.request.clone(), entry.upload.clone())
    }
    /// `SimulateResponseForPendingRequest(url, body, status)`. Returns whether
    /// a request for `url` was pending.
    fn simulate_response(&self, url: &str, body: &[u8], response_code: i32) -> bool {
        self.complete(
            url,
            LoadCompletion {
                net_error: OK,
                response_code: Some(response_code),
                body: Some(body.to_vec()),
            },
        )
    }
    /// `SimulateResponseForPendingRequest(url, URLLoaderCompletionStatus(error),
    /// URLResponseHead::New(), body)`: a request that fails with `net_error`,
    /// and whose response has no headers.
    fn simulate_net_error(&self, url: &str, net_error: i32, body: &[u8]) -> bool {
        self.complete(
            url,
            LoadCompletion {
                net_error,
                response_code: None,
                body: Some(body.to_vec()),
            },
        )
    }
    fn complete(&self, url: &str, completion: LoadCompletion) -> bool {
        let callback = {
            let mut pending = self.pending.borrow_mut();
            let Some(index) = pending
                .iter()
                .position(|entry| entry.request.url.spec() == url.as_bytes())
            else {
                return false;
            };
            pending.remove(index).on_complete
        };
        if let Some(callback) = callback {
            callback(completion);
        }
        true
    }
}

impl SharedUrlLoaderFactory for FakeUrlLoaderFactory {
    fn create_simple_url_loader_with_variations_header(
        &self,
        mut request: UrlLoaderRequest,
        _annotation: NetworkTrafficAnnotationTag,
    ) -> SimpleUrlLoader {
        request
            .cors_exempt_headers
            .set_header("X-Client-Data", FAKE_VARIATION_IDS);
        SimpleUrlLoader::new(request)
    }
    fn start_request(
        &self,
        request: UrlLoaderRequest,
        upload: Option<Upload>,
        _timeout: Option<TimeDelta>,
        on_complete: Box<dyn FnOnce(LoadCompletion)>,
    ) {
        self.pending.borrow_mut().push(PendingRequest {
            request,
            upload,
            on_complete: Some(on_complete),
        });
    }
}

/// A future that records the callback's value.
type Slot<T> = Rc<RefCell<Option<Result<T, ContextMemoryError>>>>;

/// A callback that stores its value in a `Slot`.
type ResultCallback<T> = Box<dyn FnOnce(Result<T, ContextMemoryError>)>;

fn slot<T: 'static>() -> (Slot<T>, ResultCallback<T>) {
    let slot: Slot<T> = Rc::new(RefCell::new(None));
    let writer = slot.clone();
    (
        slot,
        Box::new(move |value| {
            *writer.borrow_mut() = Some(value);
        }),
    )
}

/// The value of a slot that has been filled. Panics when the callback has not
/// run, which is what a `TestFuture::Get` wait would report.
fn value<T: Clone>(slot: &Slot<T>) -> Result<T, ContextMemoryError> {
    slot.borrow().clone().expect("the callback ran")
}

fn is_filled<T>(slot: &Slot<T>) -> bool {
    slot.borrow().is_some()
}

struct Fixture {
    identity: Rc<FakeIdentityManager>,
    factory: Rc<FakeUrlLoaderFactory>,
    fetcher: Option<PersonalContextFetcher>,
}

impl Fixture {
    fn new() -> Self {
        let identity = Rc::new(FakeIdentityManager::default());
        let factory = Rc::new(FakeUrlLoaderFactory::default());
        let fetcher = PersonalContextFetcher::new(
            AMBIENT_AUTOFILL,
            Some(identity.clone()),
            factory.clone(),
            gurl("https://contextmemoryservice-pa.googleapis.com/v1"),
        );
        Self {
            identity,
            factory,
            fetcher: Some(fetcher),
        }
    }
    fn fetcher(&self) -> &PersonalContextFetcher {
        self.fetcher.as_ref().expect("the fetcher exists")
    }
    fn destroy_fetcher(&mut self) {
        self.fetcher = None;
    }
    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`, then the
    /// check that exactly one request is pending.
    fn answer_token_and_expect_one_request(&self) {
        self.identity.respond_with_token("access_token");
        assert_eq!(self.factory.num_pending(), 1);
    }
}

fn context_metadata() -> TestMessage {
    TestMessage::default()
}

#[test]
fn fetch_appends_variations_header() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .fetch_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_ENDPOINT_URL.as_bytes());

    // The variations header is appended to the CORS exempt headers. The fake
    // writes the IDs of the fake provider into it.
    let header = request
        .cors_exempt_headers
        .get_header("X-Client-Data")
        .expect("the variations header is set");
    let ids: BTreeSet<u32> = header
        .split(',')
        .map(|id| id.parse().expect("a number"))
        .collect();
    assert!(ids.contains(&12));
    assert!(ids.contains(&34));
    assert!(!is_filled(&future));
    // The answer completes the request.
    assert!(fixture
        .factory
        .simulate_response(TEST_ENDPOINT_URL, b"", HTTP_OK));
}

#[test]
fn fetch_success() {
    let metadata = TestMessage {
        test: "test_metadata_value".to_owned(),
        ..Default::default()
    };
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_context(&metadata, None, callback);
    fixture.answer_token_and_expect_one_request();
    let (request, upload) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_ENDPOINT_URL.as_bytes());
    assert_eq!(request.method, "POST");
    assert!(request.credentials_omit);
    assert_eq!(
        request.headers.get_header("Authorization").as_deref(),
        Some("Bearer access_token")
    );

    let upload = upload.expect("the request has a body");
    assert_eq!(upload.content_type, "application/x-protobuf");
    let request_body = proto::FetchContextRequest::decode(&upload.data).expect("parses");
    assert_eq!(request_body.feature, AMBIENT_AUTOFILL);
    assert_eq!(
        request_body.request_metadata().type_url,
        "type.googleapis.com/base.test.TestMessage"
    );
    let parsed_metadata =
        TestMessage::decode(&request_body.request_metadata().value).expect("parses");
    assert_eq!(parsed_metadata.test, "test_metadata_value");

    let fetch_response = proto::FetchContextResponse::default();
    assert!(fixture.factory.simulate_response(
        TEST_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    assert!(value(&future).is_ok());
    assert_eq!(histograms().total(FETCH_HISTOGRAM), 0);
}

#[test]
fn fetch_with_timeout() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_context(
        &context_metadata(),
        Some(TimeDelta::from_secs(30)),
        callback,
    );
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_ENDPOINT_URL.as_bytes());
    assert_eq!(
        request.headers.get_header("X-Server-Timeout").as_deref(),
        Some("30")
    );

    let fetch_response = proto::FetchContextResponse {
        server_request_id: "test_timeout_request_id".to_owned(),
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    let response = value(&future).expect("the request succeeded");
    assert_eq!(response.server_request_id, "test_timeout_request_id");
}

#[test]
fn fetch_failure() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .fetch_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_ENDPOINT_URL.as_bytes());
    assert!(fixture
        .factory
        .simulate_response(TEST_ENDPOINT_URL, b"", HTTP_INTERNAL_SERVER_ERROR));
    let error = value(&future).expect_err("the request failed");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
    assert_eq!(
        histograms().samples(FETCH_HISTOGRAM),
        vec![ExecutionError::GenericFailure as i64]
    );
}

#[test]
fn destruct_while_fetch_in_progress() {
    let mut fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .fetch_context(&context_metadata(), None, callback);
    // Destruct the fetcher.
    fixture.destroy_fetcher();
    let error = value(&future).expect_err("the request was cancelled");
    assert_eq!(error.error(), ExecutionError::Cancelled);
    assert_eq!(
        histograms().samples(FETCH_HISTOGRAM),
        vec![ExecutionError::Cancelled as i64]
    );
}

#[test]
fn fetch_invalid_response_body() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .fetch_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    // Simulate an invalid response data.
    assert!(fixture.factory.simulate_response(
        TEST_ENDPOINT_URL,
        b"invalid_payload_bytes",
        HTTP_OK
    ));
    let error = value(&future).expect_err("the body does not parse");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
    assert_eq!(
        histograms().samples(FETCH_HISTOGRAM),
        vec![ExecutionError::GenericFailure as i64]
    );
}

#[test]
fn fetch_pii_success() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    let pii_request = proto::FetchPiiEntitiesRequest::default();
    fixture
        .fetcher()
        .fetch_pii_entities(&pii_request, None, callback);
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_PII_ENDPOINT_URL.as_bytes());
    assert_eq!(request.method, "POST");

    let fetch_response = proto::FetchPiiEntitiesResponse {
        entities: vec![Default::default()],
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_PII_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    assert_eq!(value(&future).expect("succeeded").entities.len(), 1);
}

#[test]
fn fetch_pii_server_error() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_pii_entities(
        &proto::FetchPiiEntitiesRequest::default(),
        None,
        callback,
    );
    fixture.answer_token_and_expect_one_request();
    assert!(fixture.factory.simulate_response(
        TEST_PII_ENDPOINT_URL,
        b"",
        HTTP_INTERNAL_SERVER_ERROR
    ));
    let error = value(&future).expect_err("the server failed");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
}

#[test]
fn fetch_pii_destruction_cancellation() {
    let mut fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_pii_entities(
        &proto::FetchPiiEntitiesRequest::default(),
        None,
        callback,
    );
    fixture.destroy_fetcher();
    let error = value(&future).expect_err("the request was cancelled");
    assert_eq!(error.error(), ExecutionError::Cancelled);
}

#[test]
fn fetch_pii_with_custom_timeout() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_pii_entities(
        &proto::FetchPiiEntitiesRequest::default(),
        Some(TimeDelta::from_secs(45)),
        callback,
    );
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_PII_ENDPOINT_URL.as_bytes());
    assert_eq!(
        request.headers.get_header("X-Server-Timeout").as_deref(),
        Some("45")
    );
    let fetch_response = proto::FetchPiiEntitiesResponse {
        entities: vec![Default::default()],
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_PII_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    assert_eq!(value(&future).expect("succeeded").entities.len(), 1);
}

#[test]
fn fetch_pii_oauth_token_failure() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().fetch_pii_entities(
        &proto::FetchPiiEntitiesRequest::default(),
        None,
        callback,
    );
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));
    assert_eq!(fixture.factory.num_pending(), 0);
    let error = value(&future).expect_err("no token");
    assert_eq!(error.error(), ExecutionError::PermissionDenied);
}

#[test]
fn fetch_pii_concurrent_request_rejection() {
    let fixture = Fixture::new();
    let (future1, callback1) = slot();
    let (future2, callback2) = slot();
    let pii_request = proto::FetchPiiEntitiesRequest::default();
    fixture
        .fetcher()
        .fetch_pii_entities(&pii_request, None, callback1);
    fixture
        .fetcher()
        .fetch_pii_entities(&pii_request, None, callback2);
    let error = value(&future2).expect_err("the second request is rejected");
    assert_eq!(error.error(), ExecutionError::GenericFailure);

    fixture.answer_token_and_expect_one_request();
    let fetch_response = proto::FetchPiiEntitiesResponse {
        entities: vec![Default::default()],
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_PII_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    assert_eq!(value(&future1).expect("succeeded").entities.len(), 1);
}

#[test]
fn fetch_after_completed_request_is_rejected() {
    let fixture = Fixture::new();
    let (future1, callback1) = slot();
    let (future2, callback2) = slot();
    let pii_request = proto::FetchPiiEntitiesRequest::default();
    fixture
        .fetcher()
        .fetch_pii_entities(&pii_request, None, callback1);
    fixture.answer_token_and_expect_one_request();
    let fetch_response = proto::FetchPiiEntitiesResponse::default();
    assert!(fixture.factory.simulate_response(
        TEST_PII_ENDPOINT_URL,
        &fetch_response.encode(),
        HTTP_OK
    ));
    value(&future1).expect("succeeded");

    // The C++ callback variant keeps its alternative after the callback has
    // run, so a later fetch is still rejected at once.
    fixture
        .fetcher()
        .fetch_pii_entities(&pii_request, None, callback2);
    let error = value(&future2).expect_err("the later request is rejected");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
}

#[test]
fn mutate_success() {
    let metadata = TestMessage {
        test: "mutate_metadata_value".to_owned(),
        ..Default::default()
    };
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().mutate_context(&metadata, None, callback);
    fixture.answer_token_and_expect_one_request();
    let (request, upload) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_MUTATE_ENDPOINT_URL.as_bytes());
    assert_eq!(request.method, "POST");
    let upload = upload.expect("the request has a body");
    let request_body = proto::MutateContextRequest::decode(&upload.data).expect("parses");
    assert_eq!(request_body.feature, AMBIENT_AUTOFILL);
    assert_eq!(
        request_body.request_metadata().type_url,
        "type.googleapis.com/base.test.TestMessage"
    );
    let parsed_metadata =
        TestMessage::decode(&request_body.request_metadata().value).expect("parses");
    assert_eq!(parsed_metadata.test, "mutate_metadata_value");

    let mutate_response = proto::MutateContextResponse {
        server_request_id: "mutate_request_id".to_owned(),
        response: Some(
            proto::MutateContextResponse_ResponseOneof::ResponseMetadata(proto::Any {
                type_url: "type.googleapis.com/base.test.TestMessage".to_owned(),
                value: b"response_payload".to_vec(),
                unknown_fields: Vec::new(),
            }),
        ),
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_MUTATE_ENDPOINT_URL,
        &mutate_response.encode(),
        HTTP_OK
    ));
    assert_eq!(value(&future), Ok(mutate_response));
    assert_eq!(histograms().total(MUTATE_HISTOGRAM), 0);
}

#[test]
fn mutate_empty_response_body_succeeds() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    assert!(fixture
        .factory
        .simulate_response(TEST_MUTATE_ENDPOINT_URL, b"", HTTP_OK));
    assert_eq!(value(&future), Ok(proto::MutateContextResponse::default()));
    assert_eq!(histograms().total(MUTATE_HISTOGRAM), 0);
}

#[test]
fn mutate_with_timeout() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture.fetcher().mutate_context(
        &context_metadata(),
        Some(TimeDelta::from_secs(20)),
        callback,
    );
    fixture.answer_token_and_expect_one_request();
    let (request, _) = fixture.factory.pending_request(0);
    assert_eq!(request.url.spec(), TEST_MUTATE_ENDPOINT_URL.as_bytes());
    assert_eq!(
        request.headers.get_header("X-Server-Timeout").as_deref(),
        Some("20")
    );
    let mutate_response = proto::MutateContextResponse {
        server_request_id: "mutate_timeout_request_id".to_owned(),
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_MUTATE_ENDPOINT_URL,
        &mutate_response.encode(),
        HTTP_OK
    ));
    let response = value(&future).expect("succeeded");
    assert_eq!(response.server_request_id, "mutate_timeout_request_id");
}

#[test]
fn mutate_server_error() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    assert!(fixture.factory.simulate_response(
        TEST_MUTATE_ENDPOINT_URL,
        b"",
        HTTP_TOO_MANY_REQUESTS
    ));
    let error = value(&future).expect_err("throttled");
    assert_eq!(error.error(), ExecutionError::RequestThrottled);
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::RequestThrottled as i64]
    );
}

#[test]
fn mutate_network_error() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    assert!(fixture
        .factory
        .simulate_net_error(TEST_MUTATE_ENDPOINT_URL, ERR_FAILED, b""));
    let error = value(&future).expect_err("network error");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::GenericFailure as i64]
    );
}

#[test]
fn mutate_forbidden_error() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    assert!(fixture
        .factory
        .simulate_response(TEST_MUTATE_ENDPOINT_URL, b"", HTTP_FORBIDDEN));
    let error = value(&future).expect_err("forbidden");
    assert_eq!(error.error(), ExecutionError::PermissionDenied);
    assert!(!error.transient());
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::PermissionDenied as i64]
    );
}

#[test]
fn mutate_invalid_response_body() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.answer_token_and_expect_one_request();
    assert!(fixture.factory.simulate_response(
        TEST_MUTATE_ENDPOINT_URL,
        b"invalid_payload_bytes",
        HTTP_OK
    ));
    let error = value(&future).expect_err("the body does not parse");
    assert_eq!(error.error(), ExecutionError::ResponseParseError);
    assert!(!error.transient());
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::ResponseParseError as i64]
    );
}

#[test]
fn mutate_destruction_cancellation() {
    let mut fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture.destroy_fetcher();
    let error = value(&future).expect_err("cancelled");
    assert_eq!(error.error(), ExecutionError::Cancelled);
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::Cancelled as i64]
    );
}

#[test]
fn mutate_oauth_token_failure() {
    let fixture = Fixture::new();
    let (future, callback) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback);
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));
    assert_eq!(fixture.factory.num_pending(), 0);
    let error = value(&future).expect_err("no token");
    assert_eq!(error.error(), ExecutionError::PermissionDenied);
    assert_eq!(
        histograms().samples(MUTATE_HISTOGRAM),
        vec![ExecutionError::PermissionDenied as i64]
    );
}

#[test]
fn mutate_concurrent_request_rejection() {
    let fixture = Fixture::new();
    let (future1, callback1) = slot();
    let (future2, callback2) = slot();
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback1);
    fixture
        .fetcher()
        .mutate_context(&context_metadata(), None, callback2);
    let error = value(&future2).expect_err("the second request is rejected");
    assert_eq!(error.error(), ExecutionError::GenericFailure);
    // The rejection is not recorded in the histogram.
    assert_eq!(histograms().total(MUTATE_HISTOGRAM), 0);

    fixture.answer_token_and_expect_one_request();
    let mutate_response = proto::MutateContextResponse {
        server_request_id: "req_1".to_owned(),
        ..Default::default()
    };
    assert!(fixture.factory.simulate_response(
        TEST_MUTATE_ENDPOINT_URL,
        &mutate_response.encode(),
        HTTP_OK
    ));
    let response1 = value(&future1).expect("succeeded");
    assert_eq!(response1.server_request_id, "req_1");
}
