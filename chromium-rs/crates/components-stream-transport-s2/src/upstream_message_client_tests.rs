// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/upstream_message_client/upstream_message_client_unittest.cc`.
//!
//! The C++ fixture uses `signin::IdentityTestEnvironment`, `TestURLLoaderFactory`
//! and `TaskEnvironment`. Here the identity manager is [`FakeIdentity`], the
//! URL loader factory is [`FakeUrlLoaderFactory`], and the posted tasks run on
//! the [`TaskQueue`] of the fixture, which [`Fixture::pump`] drains.
//!
//! The `ControlCommand` and `TransportProbe` messages of the C++ tests are
//! generated classes that the crate does not have. [`TestCommand`] and
//! [`TestProbe`] stand in for them with the same fields and wire format.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use chromium_mojom::services::network::public::mojom::fetch_api::RedirectMode;
use components_page_content_annotations_s1::stream_transport_common::PayloadType;
use components_page_content_annotations_s1::stream_transport_features::{
    BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT, MAX_PENDING_UPSTREAM_REQUESTS,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::net_error_list::{ERR_CONNECTION_RESET, ERR_TIMED_OUT, OK as NET_OK};
use net_http_s1::http_response_headers::{Builder, HttpResponseHeaders};
use net_http_s1::http_version::HttpVersion;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use crate::browser_actuator_messages::{
    ActuatorUpstreamMessage, ActuatorUpstreamTypedPayload, AnyProto, BrowserActuatorCapabilities,
    MessageLite, SendSessionMessageRequest, ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND,
    ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE, ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS,
};
use crate::test_support::FakeIdentity;
use crate::upstream_message_client::{
    BrowserVersion, SendCompleteCallback, UpstreamMessageClient, UpstreamMessageClientDeps,
};
use crate::url_loader::{UploadRequest, UploadResult, UpstreamUrlLoaderFactory};

const ENDPOINT: &str = "https://example.com/v1/send";
const PRIMARY_EMAIL: &str = "test@example.com";

/// The version that the capabilities of the envelope carry.
fn test_version() -> BrowserVersion {
    BrowserVersion {
        major_version_number: 123,
        version_number: "123.0.0.0".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Messages.
// ---------------------------------------------------------------------------

/// Stand-in for `browser_actuator.ControlCommand` with the fields that the tests
/// use: `close_channel`, or `upstream_unavailable` with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TestCommand {
    CloseChannel,
    UpstreamUnavailable { reason: i32 },
}

fn put_len_field(out: &mut Vec<u8>, field: u8, body: &[u8]) {
    out.push((field << 3) | 2);
    out.push(u8::try_from(body.len()).expect("test messages are short"));
    out.extend_from_slice(body);
}

impl TestCommand {
    fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            TestCommand::CloseChannel => put_len_field(&mut out, 1, &[]),
            TestCommand::UpstreamUnavailable { reason } => {
                let mut inner = Vec::new();
                if *reason != 0 {
                    inner.push(0x08);
                    inner.push(u8::try_from(*reason).expect("reasons are small"));
                }
                put_len_field(&mut out, 6, &inner);
            }
        }
        out
    }

    /// Reads a `ControlCommand` that holds one of the two fields of the tests.
    fn parse(data: &[u8]) -> Option<TestCommand> {
        let (&tag, rest) = data.split_first()?;
        let (&length, rest) = rest.split_first()?;
        let body = rest.get(..usize::from(length))?;
        match tag >> 3 {
            1 => Some(TestCommand::CloseChannel),
            6 => {
                let reason = match body {
                    [] => 0,
                    [0x08, reason, ..] => i32::from(*reason),
                    _ => return None,
                };
                Some(TestCommand::UpstreamUnavailable { reason })
            }
            _ => None,
        }
    }
}

impl MessageLite for TestCommand {
    fn type_name(&self) -> &str {
        "browser_actuator.ControlCommand"
    }

    fn serialize_as_string(&self) -> Vec<u8> {
        self.serialize()
    }
}

/// Stand-in for `browser_actuator.TransportProbe` with a response.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TestProbe {
    probe_id: String,
}

impl MessageLite for TestProbe {
    fn type_name(&self) -> &str {
        "browser_actuator.TransportProbe"
    }

    fn serialize_as_string(&self) -> Vec<u8> {
        let mut inner = Vec::new();
        put_len_field(&mut inner, 1, self.probe_id.as_bytes());
        let mut out = Vec::new();
        put_len_field(&mut out, 2, &inner);
        out
    }
}

// ---------------------------------------------------------------------------
// Fake URL loader factory.
// ---------------------------------------------------------------------------

/// One upload that the client started.
struct CapturedRequest {
    request: ResourceRequest,
    body: Vec<u8>,
}

/// A canned response: the status code of the headers, or no headers, and the
/// network error.
#[derive(Clone, Copy)]
struct CannedResponse {
    status_code: Option<i32>,
    net_error: i32,
}

/// An upload that waits for the test to answer it.
struct PendingUpload {
    url: Vec<u8>,
    on_complete: Box<dyn FnOnce(UploadResult)>,
}

#[derive(Default)]
struct FakeLoaderState {
    requests: Vec<CapturedRequest>,
    canned: BTreeMap<Vec<u8>, CannedResponse>,
    pending: VecDeque<PendingUpload>,
}

/// The URL loader factory of the tests. A canned response is kept for every
/// request to its URL, and is delivered in a posted task. Without one, the
/// upload waits for [`FakeUrlLoaderFactory::simulate_response_for_pending_request`].
struct FakeUrlLoaderFactory {
    state: RefCell<FakeLoaderState>,
    task_queue: Rc<TaskQueue>,
}

impl FakeUrlLoaderFactory {
    fn new(task_queue: Rc<TaskQueue>) -> Self {
        Self {
            state: RefCell::new(FakeLoaderState::default()),
            task_queue,
        }
    }

    /// `AddResponse()` with an HTTP status code.
    fn add_response(&self, url: &str, status_code: i32) {
        self.add_canned(
            url,
            CannedResponse {
                status_code: Some(status_code),
                net_error: NET_OK,
            },
        );
    }

    fn add_canned(&self, url: &str, response: CannedResponse) {
        self.state
            .borrow_mut()
            .canned
            .insert(url.as_bytes().to_vec(), response);
    }

    /// `SimulateResponseForPendingRequest()`: answers the oldest upload to `url`.
    /// The body of the response is not kept: the client reads only the headers.
    fn simulate_response_for_pending_request(&self, url: &str, status_code: i32) {
        let pending = {
            let mut state = self.state.borrow_mut();
            let index = state
                .pending
                .iter()
                .position(|upload| upload.url == url.as_bytes())
                .expect("an upload to the URL is pending");
            state.pending.remove(index)
        };
        let pending = pending.expect("the index is valid");
        (pending.on_complete)(UploadResult {
            net_error: NET_OK,
            headers: Some(response_headers(status_code)),
        });
    }

    fn request_count(&self) -> usize {
        self.state.borrow().requests.len()
    }

    fn with_request<R>(&self, index: usize, f: impl FnOnce(&CapturedRequest) -> R) -> R {
        let state = self.state.borrow();
        f(&state.requests[index])
    }
}

/// The headers of a response with `status_code`.
fn response_headers(status_code: i32) -> Arc<HttpResponseHeaders> {
    Builder::new(
        HttpVersion::new(1, 1),
        format!("{status_code} Status").as_bytes(),
    )
    .build()
}

impl UpstreamUrlLoaderFactory for FakeUrlLoaderFactory {
    fn download_headers_only(
        &self,
        upload: UploadRequest,
        on_complete: Box<dyn FnOnce(UploadResult)>,
    ) {
        let url = upload.request.url.spec().to_vec();
        let canned = {
            let mut state = self.state.borrow_mut();
            let canned = state.canned.get(&url).copied();
            state.requests.push(CapturedRequest {
                request: upload.request,
                body: upload.upload_body,
            });
            canned
        };
        match canned {
            Some(response) => {
                self.task_queue.post(move || {
                    on_complete(UploadResult {
                        net_error: response.net_error,
                        headers: response.status_code.map(response_headers),
                    });
                });
            }
            None => self
                .state
                .borrow_mut()
                .pending
                .push_back(PendingUpload { url, on_complete }),
        }
    }
}

// ---------------------------------------------------------------------------
// Fixture.
// ---------------------------------------------------------------------------

struct Fixture {
    task_queue: Rc<TaskQueue>,
    histograms: Histograms,
    identity: Rc<FakeIdentity>,
    factory: Rc<FakeUrlLoaderFactory>,
    primary_account_id: CoreAccountId,
}

impl Fixture {
    /// The fixture with a signed-in primary account that gets its tokens
    /// automatically, as `IdentityTestEnvironment` does.
    fn new() -> Self {
        let task_queue = Rc::new(TaskQueue::default());
        let identity = Rc::new(FakeIdentity::new(Rc::clone(&task_queue)));
        let primary_account_id = identity.make_primary_account_available(PRIMARY_EMAIL);
        identity.set_automatic_issue_of_access_tokens(true);
        let factory = Rc::new(FakeUrlLoaderFactory::new(Rc::clone(&task_queue)));
        Self {
            task_queue,
            histograms: Histograms::default(),
            identity,
            factory,
            primary_account_id,
        }
    }

    /// Runs the posted tasks until none is left.
    fn pump(&self) {
        self.task_queue.run_until_idle();
    }

    fn client(&self, features: FeatureList) -> UpstreamMessageClient<FakeIdentity> {
        self.client_with_identity(Rc::clone(&self.identity), features)
    }

    fn client_with_identity(
        &self,
        identity: Rc<FakeIdentity>,
        features: FeatureList,
    ) -> UpstreamMessageClient<FakeIdentity> {
        let mut next_request = 0;
        UpstreamMessageClient::new(UpstreamMessageClientDeps {
            url_loader_factory: Some(Rc::clone(&self.factory) as Rc<dyn UpstreamUrlLoaderFactory>),
            identity_manager: identity,
            endpoint: endpoint(),
            traffic_annotation: test_traffic_annotation(),
            task_queue: Rc::clone(&self.task_queue),
            histograms: self.histograms.clone(),
            clock: Rc::clone(&self.task_queue) as Rc<dyn Clock>,
            features,
            version: test_version(),
            request_id_generator: Box::new(move || {
                next_request += 1;
                format!("request-{next_request}")
            }),
            endpoint_is_trustworthy: Box::new(|url: &GURL| url.spec().starts_with(b"https://")),
        })
    }

    /// `ExpectUniqueSample()` with a count of one.
    fn expect_unique_sample(&self, name: &str, value: i64) {
        assert_eq!(
            self.histograms.samples(name),
            vec![value],
            "histogram {name}"
        );
    }

    /// `ExpectTotalCount()`.
    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(self.histograms.total(name), count, "histogram {name}");
    }
}

/// The traffic annotation of the requests, in place of `TRAFFIC_ANNOTATION_FOR_TESTS`.
fn test_traffic_annotation() -> net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag
{
    net_log_s1::network_traffic_annotation::define_network_traffic_annotation(
        net_log_s1::network_traffic_annotation::StringLiteralToHash::new(
            "upstream_message_client_test",
        ),
        "",
    )
}

fn endpoint() -> GURL {
    url_parse_s1::gurl(ENDPOINT)
}

/// The callback of a request, and the status that it received.
#[derive(Clone, Default)]
struct Completion(Rc<RefCell<Vec<i32>>>);

impl Completion {
    fn callback(&self) -> SendCompleteCallback {
        let statuses = Rc::clone(&self.0);
        Box::new(move |status| statuses.borrow_mut().push(status))
    }

    fn is_ready(&self) -> bool {
        !self.0.borrow().is_empty()
    }

    /// The status, once the callback has run.
    fn get(&self) -> i32 {
        let statuses = self.0.borrow();
        assert_eq!(statuses.len(), 1, "the callback runs once");
        statuses[0]
    }
}

/// The envelope of `SendUpstreamMessage` or `ResendUpstreamMessage`, read back
/// from the body of the upload.
fn sent_envelope(body: &[u8]) -> (String, ActuatorUpstreamMessage) {
    let request = SendSessionMessageRequest::parse(body).expect("the body parses");
    (
        request.request_id,
        request
            .actuator_upstream_message
            .expect("the envelope is set"),
    )
}

fn features_with_max_pending(max_pending: i32) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT, true);
    features.set_param(
        MAX_PENDING_UPSTREAM_REQUESTS.feature,
        MAX_PENDING_UPSTREAM_REQUESTS.name,
        &max_pending.to_string(),
    );
    features
}

const UPLOAD_LATENCY_CONTROL: &str = "StreamTransport.Upstream.UploadLatency.Control";
const PAYLOAD_SIZE_CONTROL: &str = "StreamTransport.Upstream.PayloadSize.Control";
const HTTP_STATUS: &str = "StreamTransport.Upstream.HttpStatus";

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[test]
fn send_message_success() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    let returned = client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &command,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 200);
    assert_eq!(f.factory.request_count(), 1);
    f.factory.with_request(0, |captured| {
        assert_eq!(captured.request.url.spec(), ENDPOINT.as_bytes());
        assert_eq!(captured.request.method, b"POST");
        assert_eq!(captured.request.redirect_mode, RedirectMode::kError);
        assert!(!captured.request.headers.has_header(b"X-Developer-Key"));
    });

    let (request_id, upstream) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    assert!(!request_id.is_empty());
    assert_eq!(upstream.session_id, "session_1");
    assert_eq!(upstream.client_sequence_number, 1);
    assert_eq!(upstream.responding_to_sequence_number, None);
    let capabilities = upstream.capabilities.clone().expect("capabilities are set");
    assert_eq!(capabilities.chrome_major_version_number, 123);
    assert_eq!(capabilities.chrome_version, "123.0.0.0");
    assert!(capabilities.supported_features.is_empty());
    assert_eq!(returned.serialize(), upstream.serialize());

    assert_eq!(upstream.typed_payloads.len(), 1);
    let typed_payload = &upstream.typed_payloads[0];
    assert_eq!(
        typed_payload.payload_type,
        ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND
    );
    let proto_payload = typed_payload.proto_payload.clone().expect("payload is set");
    assert_eq!(
        proto_payload.type_url,
        "type.googleapis.com/browser_actuator.ControlCommand"
    );
    assert_eq!(proto_payload.value, command.serialize());

    f.expect_unique_sample(PAYLOAD_SIZE_CONTROL, command.serialize().len() as i64);
    f.expect_total_count(UPLOAD_LATENCY_CONTROL, 1);
    f.expect_unique_sample(HTTP_STATUS, 200);
}

#[test]
fn send_message_experimental_triggering_success() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::ExperimentalTriggering,
        &command,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 200);
    f.expect_unique_sample(
        "StreamTransport.Upstream.PayloadSize.ExperimentalTriggering",
        command.serialize().len() as i64,
    );
    f.expect_total_count(
        "StreamTransport.Upstream.UploadLatency.ExperimentalTriggering",
        1,
    );
    f.expect_unique_sample(HTTP_STATUS, 200);
}

#[test]
fn send_message_probe_success() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    let probe = TestProbe {
        probe_id: "probe_1".to_owned(),
    };
    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Probe,
        &probe,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 200);
    assert_eq!(f.factory.request_count(), 1);
    let (_, upstream) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    assert_eq!(upstream.typed_payloads.len(), 1);
    let typed_payload = &upstream.typed_payloads[0];
    assert_eq!(
        typed_payload.payload_type,
        ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE
    );
    let proto_payload = typed_payload.proto_payload.clone().expect("payload is set");
    assert_eq!(
        proto_payload.type_url,
        "type.googleapis.com/browser_actuator.TransportProbe"
    );
    assert_eq!(proto_payload.value, probe.serialize_as_string());

    f.expect_unique_sample(
        "StreamTransport.Upstream.PayloadSize.Probe",
        probe.byte_size_long() as i64,
    );
    f.expect_total_count("StreamTransport.Upstream.UploadLatency.Probe", 1);
    f.expect_unique_sample(HTTP_STATUS, 200);
}

#[test]
fn send_message_task_ingress_success() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    // `ControlCommand` is used as a schema-agnostic `MessageLite` stand-in here,
    // as in the C++ test.
    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::TaskIngress,
        &command,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 200);
    assert_eq!(f.factory.request_count(), 1);
    let (_, upstream) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    assert_eq!(upstream.typed_payloads.len(), 1);
    let typed_payload = &upstream.typed_payloads[0];
    assert_eq!(
        typed_payload.payload_type,
        ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS
    );
    let proto_payload = typed_payload.proto_payload.clone().expect("payload is set");
    assert_eq!(
        proto_payload.type_url,
        "type.googleapis.com/browser_actuator.ControlCommand"
    );
    assert_eq!(proto_payload.value, command.serialize());

    f.expect_unique_sample(
        "StreamTransport.Upstream.PayloadSize.TaskIngress",
        command.serialize().len() as i64,
    );
    f.expect_total_count("StreamTransport.Upstream.UploadLatency.TaskIngress", 1);
    f.expect_unique_sample(HTTP_STATUS, 200);
}

#[test]
fn send_message_with_responding_to_sequence_number() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    let returned = client.send_upstream_message(
        "session_1",
        2,
        Some(42),
        PayloadType::Control,
        &command,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 200);
    assert_eq!(f.factory.request_count(), 1);
    let (_, upstream) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    assert_eq!(upstream.session_id, "session_1");
    assert_eq!(upstream.client_sequence_number, 2);
    assert_eq!(upstream.responding_to_sequence_number, Some(42));
    assert_eq!(returned.serialize(), upstream.serialize());

    f.expect_unique_sample(PAYLOAD_SIZE_CONTROL, command.serialize().len() as i64);
    f.expect_total_count(UPLOAD_LATENCY_CONTROL, 1);
    f.expect_unique_sample(HTTP_STATUS, 200);
}

#[test]
fn send_message_http_error() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 500);

    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &command,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), 500);
    f.expect_unique_sample(PAYLOAD_SIZE_CONTROL, command.serialize().len() as i64);
    f.expect_total_count(UPLOAD_LATENCY_CONTROL, 1);
    f.expect_unique_sample(HTTP_STATUS, 500);
}

#[test]
fn fails_when_network_error_occurs_after_receiving_http_ok_headers() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_canned(
        ENDPOINT,
        CannedResponse {
            status_code: Some(200),
            net_error: ERR_CONNECTION_RESET,
        },
    );

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), -1);
}

#[test]
fn destruction_cancels_in_flight_request() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());

    let command = TestCommand::CloseChannel;
    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &command,
        completion.callback(),
    );
    f.pump();
    assert_eq!(f.factory.request_count(), 1);

    // Payload size is logged as soon as the request is sent.
    f.expect_unique_sample(PAYLOAD_SIZE_CONTROL, command.serialize().len() as i64);

    // Destroying the client while the request is pending cancels it cleanly.
    drop(client);
    f.pump();
    assert!(!completion.is_ready());

    // Latency and HTTP status are not logged for cancelled requests.
    f.expect_total_count(UPLOAD_LATENCY_CONTROL, 0);
    f.expect_total_count(HTTP_STATUS, 0);
}

#[test]
fn cancel_pending_requests_clears_in_flight_requests_without_running_callbacks() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    assert_eq!(client.pending_requests_count_for_testing(), 0);

    let command = TestCommand::CloseChannel;
    let first = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &command,
        first.callback(),
    );
    let second = Completion::default();
    client.send_upstream_message(
        "session_2",
        1,
        None,
        PayloadType::Control,
        &command,
        second.callback(),
    );
    assert_eq!(client.pending_requests_count_for_testing(), 2);

    f.pump();
    assert_eq!(f.factory.request_count(), 2);

    client.cancel_pending_requests();
    assert_eq!(client.pending_requests_count_for_testing(), 0);
    assert!(!first.is_ready());
    assert!(!second.is_ready());

    // Latency and HTTP status are not logged for cancelled requests.
    f.expect_total_count(UPLOAD_LATENCY_CONTROL, 0);
    f.expect_total_count(HTTP_STATUS, 0);
}

#[test]
fn rejects_untrustworthy_cleartext_endpoint() {
    let f = Fixture::new();
    let client = UpstreamMessageClient::new(UpstreamMessageClientDeps {
        url_loader_factory: Some(Rc::clone(&f.factory) as Rc<dyn UpstreamUrlLoaderFactory>),
        identity_manager: Rc::clone(&f.identity),
        endpoint: url_parse_s1::gurl("http://example.com/v1/send"),
        traffic_annotation: test_traffic_annotation(),
        task_queue: Rc::clone(&f.task_queue),
        histograms: f.histograms.clone(),
        clock: Rc::clone(&f.task_queue) as Rc<dyn Clock>,
        features: FeatureList::default(),
        version: test_version(),
        request_id_generator: Box::new(|| "request".to_owned()),
        endpoint_is_trustworthy: Box::new(|url: &GURL| url.spec().starts_with(b"https://")),
    });

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), -1);
    assert_eq!(f.factory.request_count(), 0);
}

#[test]
fn enforces_max_pending_upstream_requests() {
    let f = Fixture::new();
    let client = f.client(features_with_max_pending(2));

    let command = TestCommand::CloseChannel;
    let first = Completion::default();
    let second = Completion::default();
    let third = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &command,
        first.callback(),
    );
    client.send_upstream_message(
        "session_1",
        2,
        None,
        PayloadType::Control,
        &command,
        second.callback(),
    );
    client.send_upstream_message(
        "session_1",
        3,
        None,
        PayloadType::Control,
        &command,
        third.callback(),
    );
    f.pump();

    // The third request is over the limit, and fails locally.
    assert_eq!(third.get(), -1);
    assert_eq!(f.factory.request_count(), 2);

    // Completing one in-flight request frees capacity for a later send.
    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 200);
    assert_eq!(first.get(), 200);

    let fourth = Completion::default();
    client.send_upstream_message(
        "session_1",
        4,
        None,
        PayloadType::Control,
        &command,
        fourth.callback(),
    );
    f.pump();
    assert_eq!(f.factory.request_count(), 3);
}

#[test]
fn retries_once_on_http_unauthorized_with_refreshed_token() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let client = f.client(FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.identity.respond_with_token("stale_token");
    assert_eq!(f.factory.request_count(), 1);
    f.with_bearer(0, "Bearer stale_token");

    // Respond with HTTP 401 to the first attempt.
    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 401);
    assert_eq!(
        f.identity.removed_token_accounts(),
        vec![f.primary_account_id.clone()]
    );

    // The client fetches a fresh token once.
    f.identity.respond_with_token("fresh_token");
    assert_eq!(f.factory.request_count(), 2);
    f.with_bearer(1, "Bearer fresh_token");

    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 200);
    assert_eq!(completion.get(), 200);
}

#[test]
fn stops_after_single_retry_on_repeated_http_unauthorized() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let client = f.client(FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.identity.respond_with_token("first_token");
    assert_eq!(f.factory.request_count(), 1);
    f.with_bearer(0, "Bearer first_token");

    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 401);
    assert_eq!(f.identity.removed_token_accounts().len(), 1);

    f.identity.respond_with_token("second_token");
    assert_eq!(f.factory.request_count(), 2);
    f.with_bearer(1, "Bearer second_token");

    // The second 401 ends the request without another retry, and evicts the
    // second token.
    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 401);
    assert_eq!(completion.get(), 401);
    assert_eq!(f.factory.request_count(), 2);
    assert_eq!(f.identity.removed_token_accounts().len(), 2);
}

#[test]
fn fails_when_access_token_fetch_fails() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let client = f.client(features_with_max_pending(1));

    let first = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        first.callback(),
    );
    f.identity
        .respond_with_error(GoogleServiceAuthError::from_service_error(""));
    assert_eq!(first.get(), -1);
    assert_eq!(f.factory.request_count(), 0);

    // The failed request left `pending_requests`, so the one slot is free.
    f.factory.add_response(ENDPOINT, 200);
    let second = Completion::default();
    client.send_upstream_message(
        "session_1",
        2,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        second.callback(),
    );
    f.identity.respond_with_token("valid_token");
    f.pump();
    assert_eq!(second.get(), 200);
}

#[test]
fn does_not_retry_http_unauthorized_after_primary_account_switch() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let initial_account_id = f.primary_account_id.clone();
    let client = f.client(FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.identity.respond_with_token("account1_token");
    assert_eq!(f.factory.request_count(), 1);

    // Switch the primary account while the first request is in flight.
    f.identity.clear_primary_account();
    let new_account = f
        .identity
        .make_primary_account_available("other@example.com");
    assert_ne!(initial_account_id, new_account);

    // The client evicts the token of the issuing account and completes at once,
    // without retrying under the new account.
    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 401);
    assert_eq!(completion.get(), 401);
    assert_eq!(f.factory.request_count(), 1);
    assert_eq!(
        f.identity.removed_token_accounts(),
        vec![initial_account_id]
    );
}

#[test]
fn does_not_retry_http_unauthorized_after_sign_out() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let initial_account_id = f.primary_account_id.clone();
    let client = f.client(FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.identity.respond_with_token("account1_token");
    assert_eq!(f.factory.request_count(), 1);

    // Sign out while the first request is in flight.
    f.identity.clear_primary_account();

    // The client evicts the token of the issuing account and completes at once.
    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 401);
    assert_eq!(completion.get(), 401);
    assert_eq!(f.factory.request_count(), 1);
    assert_eq!(
        f.identity.removed_token_accounts(),
        vec![initial_account_id]
    );
}

#[test]
fn send_complete_callback_receives_204_status_code() {
    assert_status_is_passed_on(204);
}

#[test]
fn send_complete_callback_receives_409_status_code() {
    assert_status_is_passed_on(409);
}

#[test]
fn send_complete_callback_receives_503_status_code() {
    assert_status_is_passed_on(503);
}

#[test]
fn send_complete_callback_receives_429_status_code() {
    assert_status_is_passed_on(429);
}

#[test]
fn send_complete_callback_receives_400_status_code() {
    assert_status_is_passed_on(400);
}

/// Sends one message to an endpoint that answers `status_code`, and checks
/// the status that the callback receives.
fn assert_status_is_passed_on(status_code: i32) {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, status_code);

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), status_code);
}

#[test]
fn send_complete_callback_receives_minus_one_on_network_error() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_canned(
        ENDPOINT,
        CannedResponse {
            status_code: None,
            net_error: ERR_CONNECTION_RESET,
        },
    );

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), -1);
}

#[test]
fn send_complete_callback_receives_minus_one_on_oauth_failure() {
    // An identity manager without a primary account.
    let f = Fixture::new();
    let identity = Rc::new(FakeIdentity::new(Rc::clone(&f.task_queue)));
    let client = f.client_with_identity(identity, FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.pump();

    assert_eq!(completion.get(), -1);
}

#[test]
fn send_complete_callback_receives_minus_one_on_transient_oauth_failure() {
    let f = Fixture::new();
    f.identity.set_automatic_issue_of_access_tokens(false);
    let client = f.client(FeatureList::default());

    let completion = Completion::default();
    client.send_upstream_message(
        "session_1",
        1,
        None,
        PayloadType::Control,
        &TestCommand::CloseChannel,
        completion.callback(),
    );
    f.identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_TIMED_OUT));
    f.pump();

    assert_eq!(completion.get(), -1);
    assert_eq!(f.factory.request_count(), 0);
}

#[test]
fn resend_upstream_message_preserves_envelope_and_uses_fresh_request_id() {
    let f = Fixture::new();
    let client = f.client(FeatureList::default());
    f.factory.add_response(ENDPOINT, 200);

    let mut envelope = ActuatorUpstreamMessage {
        session_id: "session_resend".to_owned(),
        client_sequence_number: 42,
        responding_to_sequence_number: Some(7),
        capabilities: Some(BrowserActuatorCapabilities {
            chrome_major_version_number: 123,
            supported_features: Vec::new(),
            chrome_version: "123.0.0.0".to_owned(),
        }),
        typed_payloads: vec![ActuatorUpstreamTypedPayload {
            proto_payload: Some(AnyProto {
                type_url: "type.googleapis.com/browser_actuator.TransportProbe".to_owned(),
                value: b"raw-bytes".to_vec(),
            }),
            payload_type: ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE,
        }],
        resend_attempt: 1,
    };

    let first = Completion::default();
    client.resend_upstream_message(&envelope, first.callback());
    f.pump();
    assert_eq!(first.get(), 200);

    envelope.resend_attempt = 2;
    let second = Completion::default();
    client.resend_upstream_message(&envelope, second.callback());
    f.pump();
    assert_eq!(second.get(), 200);

    assert_eq!(f.factory.request_count(), 2);
    let (id1, sent1) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    let (id2, sent2) = f
        .factory
        .with_request(1, |captured| sent_envelope(&captured.body));
    assert!(!id1.is_empty());
    assert!(!id2.is_empty());
    assert_ne!(id1, id2);

    // The capabilities are not rebuilt for the live Chrome version.
    assert_eq!(sent1.session_id, "session_resend");
    assert_eq!(sent1.client_sequence_number, 42);
    assert_eq!(sent1.responding_to_sequence_number, Some(7));
    assert_eq!(sent1.resend_attempt, 1);
    let capabilities = sent1.capabilities.clone().expect("capabilities are set");
    assert_eq!(capabilities.chrome_major_version_number, 123);
    assert_eq!(capabilities.chrome_version, "123.0.0.0");
    assert_eq!(sent1.typed_payloads.len(), 1);
    assert_eq!(
        sent1.typed_payloads[0]
            .proto_payload
            .as_ref()
            .map(|any| any.value.clone()),
        Some(b"raw-bytes".to_vec())
    );
    assert_eq!(sent2.resend_attempt, 2);
}

#[test]
fn resend_upstream_message_posts_tombstone_and_shares_pending_limit() {
    let f = Fixture::new();
    let client = f.client(features_with_max_pending(1));

    let unavailable = TestCommand::UpstreamUnavailable { reason: 1 };
    let tombstone = ActuatorUpstreamMessage {
        session_id: "session_tombstone".to_owned(),
        client_sequence_number: 5,
        resend_attempt: 1,
        typed_payloads: vec![ActuatorUpstreamTypedPayload {
            proto_payload: Some(AnyProto {
                type_url: "type.googleapis.com/browser_actuator.ControlCommand".to_owned(),
                value: unavailable.serialize(),
            }),
            payload_type: ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND,
        }],
        ..ActuatorUpstreamMessage::default()
    };

    let first = Completion::default();
    client.resend_upstream_message(&tombstone, first.callback());
    assert_eq!(client.pending_requests_count_for_testing(), 1);

    // A second request while at the limit fails locally.
    let second = Completion::default();
    client.resend_upstream_message(&tombstone, second.callback());
    f.pump();
    assert_eq!(second.get(), -1);

    f.factory
        .simulate_response_for_pending_request(ENDPOINT, 200);
    assert_eq!(first.get(), 200);

    assert_eq!(f.factory.request_count(), 1);
    let (_, sent) = f
        .factory
        .with_request(0, |captured| sent_envelope(&captured.body));
    assert_eq!(sent.client_sequence_number, 5);
    assert_eq!(sent.resend_attempt, 1);
    assert_eq!(sent.typed_payloads.len(), 1);
    assert_eq!(
        sent.typed_payloads[0].payload_type,
        ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND
    );
    let value = sent.typed_payloads[0]
        .proto_payload
        .as_ref()
        .map(|any| any.value.clone())
        .expect("payload is set");
    assert_eq!(TestCommand::parse(&value), Some(unavailable));
}

impl Fixture {
    /// Checks the `Authorization` header of the upload `index`.
    fn with_bearer(&self, index: usize, expected: &str) {
        self.factory.with_request(index, |captured| {
            assert_eq!(
                captured
                    .request
                    .headers
                    .get_header(b"Authorization")
                    .as_deref(),
                Some(expected.as_bytes())
            );
        });
    }
}

#[test]
fn test_command_round_trips() {
    for command in [
        TestCommand::CloseChannel,
        TestCommand::UpstreamUnavailable { reason: 1 },
        TestCommand::UpstreamUnavailable { reason: 0 },
    ] {
        assert_eq!(TestCommand::parse(&command.serialize()), Some(command));
    }
}

#[test]
fn test_probe_serializes_its_response() {
    let probe = TestProbe {
        probe_id: "probe_1".to_owned(),
    };
    // response (field 2) holding probe_id (field 1).
    assert_eq!(
        probe.serialize_as_string(),
        vec![0x12, 0x09, 0x0a, 0x07, b'p', b'r', b'o', b'b', b'e', b'_', b'1']
    );
}
