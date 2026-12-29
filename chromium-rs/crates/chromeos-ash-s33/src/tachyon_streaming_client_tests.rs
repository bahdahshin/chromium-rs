// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `tachyon_streaming_client.rs`, ported from
//! `tachyon_streaming_client_unittest.cc`. Each test that is parameterized in
//! C++ runs twice: once with the client kept, and once with the client
//! destroyed by the response callback.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
use chromeos_ash_s14::tachyon_client::TachyonClient;
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
    BabelOrcaMessage, ParsingState, StreamStatus, TranscriptPart,
};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;

use crate::tachyon_streaming_client::{
    OnMessageCallback, ParseCallback, ParsingServiceBinder, StreamEndReason, TachyonParsingService,
    TachyonStreamingClient,
};
use crate::test_support::{new_harness, RecordedRequest, Responder};

const OAUTH_TOKEN: &str = "oauth-token";
const URL: &str = "https://test.com";
const UMA_NAME: &str = "TestStreaming";
const RESPONSE_UMA: &str = "Ash.Boca.Babelorca.TestStreaming.HttpResponseCodeOrNetError";
const STREAM_END_REASON_UMA: &str = "Ash.Boca.Babelorca.StreamEndReason";

/// `FakeTachonParsingService`: it keeps the callback of each `Parse` call, and
/// the test answers it.
#[derive(Default)]
struct FakeParsingService {
    callback: RefCell<Option<ParseCallback>>,
    parse_calls: Cell<i32>,
    /// The data of the last `Parse` call.
    stream_data: RefCell<Vec<u8>>,
}

impl TachyonParsingService for FakeParsingService {
    fn parse(&self, stream_data: Vec<u8>, callback: ParseCallback) {
        *self.stream_data.borrow_mut() = stream_data;
        self.parse_calls.set(self.parse_calls.get() + 1);
        *self.callback.borrow_mut() = Some(callback);
    }
}

/// The parsing service of the test and the receiver that binds it. Dropping
/// the receiver disconnects the client's remote.
type ServiceSlot =
    Rc<RefCell<Option<(Rc<FakeParsingService>, Receiver<dyn TachyonParsingService>)>>>;

/// A loader and its client, which the silent server keeps alive.
type PendingLoader = (Remote<dyn URLLoaderClient>, Receiver<dyn URLLoader>);

/// A URL loader factory that never answers. The client is kept alive, as the
/// C++ `TestURLLoaderFactory` keeps it when no response is added.
#[derive(Default)]
struct SilentServer {
    pending: RefCell<Vec<PendingLoader>>,
}

impl URLLoaderFactory for SilentServer {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        _request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.pending
            .borrow_mut()
            .push((client.bind(), loader.bind(Rc::new(SilentLoader))));
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        drop(factory);
    }
}

/// The loader of a silent request. It has no calls to make.
struct SilentLoader;

impl URLLoader for SilentLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
    }

    fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
}

/// The state of one test.
struct Fixture {
    queue: TaskQueue,
    factory: Rc<dyn URLLoaderFactory>,
    histograms: Histograms,
    services: ServiceSlot,
    client: Rc<RefCell<Option<TachyonStreamingClient>>>,
    result: Rc<RefCell<Option<TachyonResponse>>>,
    auth_failure: Rc<RefCell<Option<Box<RequestDataWrapper<TachyonResponse>>>>>,
    messages: Rc<RefCell<Vec<BabelOrcaMessage>>>,
    resumes: Rc<Cell<u32>>,
}

/// `TachyonStreamingClientTest` with an answering server. `answer` is the
/// status and the body of the response, or `None` for a server that never
/// answers.
fn fixture(answer: Option<(u16, &'static str)>) -> Fixture {
    let responder: Responder = Rc::new(move |_: &RecordedRequest| {
        let (status, body) = answer.unwrap_or((200, ""));
        (status, body.as_bytes().to_vec())
    });
    let harness = new_harness(responder);
    let factory: Rc<dyn URLLoaderFactory> = match answer {
        Some(_) => harness.server.clone(),
        None => Rc::new(SilentServer::default()),
    };
    Fixture {
        queue: harness.queue,
        factory,
        histograms: Histograms::default(),
        services: Rc::new(RefCell::new(None)),
        client: Rc::new(RefCell::new(None)),
        result: Rc::new(RefCell::new(None)),
        auth_failure: Rc::new(RefCell::new(None)),
        messages: Rc::new(RefCell::new(Vec::new())),
        resumes: Rc::new(Cell::new(0)),
    }
}

fn silent() -> Fixture {
    fixture(None)
}

/// `CreateStreamingClient`: each parsing service is a fake that the test can
/// reach through the slot.
fn create_client(fx: &Fixture) {
    let queue = fx.queue.clone();
    let slot = fx.services.clone();
    let binder: ParsingServiceBinder = Rc::new(move || {
        let (pending_remote, pending_receiver) = pipe::<dyn TachyonParsingService>(&queue);
        let fake = Rc::new(FakeParsingService::default());
        let receiver = pending_receiver.bind(fake.clone());
        *slot.borrow_mut() = Some((fake, receiver));
        pending_remote.bind()
    });
    let messages = fx.messages.clone();
    let on_message: OnMessageCallback = Rc::new(move |message| {
        messages.borrow_mut().push(message);
    });
    *fx.client.borrow_mut() = Some(TachyonStreamingClient::new(
        fx.factory.clone(),
        binder,
        on_message,
        fx.queue.clone(),
        fx.histograms.clone(),
    ));
}

/// `request_data(destroy_client_on_repsonse)`.
fn request(
    fx: &Fixture,
    destroy_client_on_response: bool,
) -> Box<RequestDataWrapper<TachyonResponse>> {
    let client = fx.client.clone();
    let result = fx.result.clone();
    let mut request = Box::new(RequestDataWrapper::new(
        NetworkTrafficAnnotationTag {
            unique_id_hash_code: 1,
        },
        URL,
        /*max_retries=*/ 1,
        Box::new(move |response: TachyonResponse| {
            if destroy_client_on_response {
                client.borrow_mut().take();
            }
            *result.borrow_mut() = Some(response);
        }),
    ));
    request.content_data = b"request-body".to_vec();
    request.uma_name = Some(UMA_NAME.to_string());
    request
}

/// `client_->StartRequest(request, kOAuthToken, auth_failure_future_.GetCallback())`.
fn start(fx: &Fixture, request: Box<RequestDataWrapper<TachyonResponse>>) {
    let auth_failure = fx.auth_failure.clone();
    let auth_failure_cb: chromeos_ash_s14::tachyon_client::AuthFailureCallback =
        Box::new(move |request_data| {
            *auth_failure.borrow_mut() = Some(request_data);
        });
    let client = fx.client.borrow();
    let client = client.as_ref().expect("client");
    client.start_request(request, OAUTH_TOKEN.to_string(), auth_failure_cb);
}

/// `client_->OnDataReceived(data, resume_future_.GetCallback())`.
fn on_data(fx: &Fixture, data: impl AsRef<[u8]>) {
    let resumes = fx.resumes.clone();
    let mut client = fx.client.borrow_mut();
    client.as_mut().expect("client").on_data_received(
        data.as_ref(),
        Box::new(move || resumes.set(resumes.get() + 1)),
    );
}

/// `client_->OnRetry(start_retry)`.
fn on_retry(fx: &Fixture, start_retry: Box<dyn FnOnce()>) {
    let mut client = fx.client.borrow_mut();
    client.as_mut().expect("client").on_retry(start_retry);
}

/// Lets the queue run until it is idle, as the C++ test waits for its futures.
fn settle(fx: &Fixture) {
    fx.queue.run_until_idle();
}

/// `result_future_.Take()`.
fn take_result(fx: &Fixture) -> TachyonResponse {
    settle(fx);
    fx.result
        .borrow_mut()
        .take()
        .expect("response callback ran")
}

/// `FastForwardBy`: advances the mock clock, which also runs the timer.
fn fast_forward(fx: &Fixture, delta: TimeDelta) {
    fx.queue.fast_forward_by(delta);
}

/// `RunParseCallback`: waits for the `Parse` call, then answers it.
fn run_parse(
    fx: &Fixture,
    state: ParsingState,
    messages: Vec<BabelOrcaMessage>,
    stream_status: Option<StreamStatus>,
) {
    let service = fx
        .services
        .borrow()
        .as_ref()
        .map(|(service, _)| service.clone())
        .expect("parsing service");
    for _ in 0..10 {
        if service.callback.borrow().is_some() {
            break;
        }
        settle(fx);
    }
    let callback = service
        .callback
        .borrow_mut()
        .take()
        .expect("Parse was called");
    callback(state, messages, stream_status);
}

fn parse_calls(fx: &Fixture) -> i32 {
    fx.services
        .borrow()
        .as_ref()
        .map(|(service, _)| service.parse_calls.get())
        .expect("parsing service")
}

fn count(fx: &Fixture, name: &str, sample: i64) -> usize {
    fx.histograms.count(name, sample)
}

fn stream_end(reason: StreamEndReason) -> i64 {
    reason as i64
}

/// `babel_orca_message_mojom()`.
fn babel_orca_message() -> BabelOrcaMessage {
    BabelOrcaMessage {
        session_id: "session id".to_string(),
        init_timestamp_ms: 1234566789,
        order: 3,
        current_transcript: TranscriptPart {
            transcript_id: 12,
            text_index: 5,
            text: "some text".to_string(),
            is_final: false,
            language: "en".to_string(),
        },
        ..BabelOrcaMessage::default()
    }
}

/// The `SuccessfulRequestNoDataStreamed` test, for each value of the parameter.
fn successful_request_no_data_streamed(destroy: bool) {
    let fx = fixture(Some((200, "")));
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    let result = take_result(&fx);
    // Advance time to verify timeout reset.
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert!(result.ok());
    assert!(fx.messages.borrow().is_empty());
    assert!(fx.auth_failure.borrow().is_none());
    assert_eq!(
        count(&fx, RESPONSE_UMA, HttpStatusCode::HTTP_OK.0 as i64),
        1
    );
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ConnectionClosedSuccess)
        ),
        1
    );
}

/// The `HttpErrorNoDataStreamed` test.
fn http_error_no_data_streamed(destroy: bool) {
    let fx = fixture(Some((
        HttpStatusCode::HTTP_PRECONDITION_FAILED.0 as u16,
        "error",
    )));
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    let result = take_result(&fx);
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert_eq!(result.status(), Status::HttpError);
    assert!(fx.messages.borrow().is_empty());
    assert!(fx.auth_failure.borrow().is_none());
    assert_eq!(
        count(
            &fx,
            RESPONSE_UMA,
            HttpStatusCode::HTTP_PRECONDITION_FAILED.0 as i64
        ),
        1
    );
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ConnectionClosedError)
        ),
        1
    );
}

/// The `AuthErrorNoDataStreamed` test.
fn auth_error_no_data_streamed(destroy: bool) {
    let fx = fixture(Some((HttpStatusCode::HTTP_UNAUTHORIZED.0 as u16, "error")));
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    settle(&fx);
    let auth_request_data = fx.auth_failure.borrow_mut().take();
    // Advance time to verify timeout reset.
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert!(auth_request_data.is_some());
    assert!(fx.messages.borrow().is_empty());
    assert_eq!(
        count(
            &fx,
            RESPONSE_UMA,
            HttpStatusCode::HTTP_UNAUTHORIZED.0 as i64
        ),
        1
    );
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ConnectionClosedError)
        ),
        1
    );
}

/// The `TimeoutAfterStartRequest` test.
fn timeout_after_start_request(destroy: bool) {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    fast_forward(&fx, TimeDelta::from_secs(60));

    let result = take_result(&fx);
    assert_eq!(result.status(), Status::Timeout);
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::Timeout)
        ),
        1
    );
}

/// The `DataStreamedSuccessClosed` test.
fn data_streamed_success_closed(destroy: bool) {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    on_data(&fx, "123");
    let stream_status = StreamStatus {
        code: 0,
        message: "success".to_string(),
    };
    run_parse(
        &fx,
        ParsingState::kClosed,
        vec![babel_orca_message()],
        Some(stream_status),
    );
    let result = take_result(&fx);
    // Advance time to verify timeout reset.
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert!(result.ok());
    assert!(fx.auth_failure.borrow().is_none());
    assert_eq!(fx.resumes.get(), 0);
    assert_eq!(fx.messages.borrow().len(), 1);
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ConnectionClosedSuccess)
        ),
        1
    );
}

/// The `DataStreamedParsingError` test.
fn data_streamed_parsing_error(destroy: bool) {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    on_data(&fx, "123");
    let stream_status = StreamStatus {
        code: 0,
        message: "success".to_string(),
    };
    run_parse(
        &fx,
        ParsingState::kError,
        vec![babel_orca_message()],
        Some(stream_status),
    );

    let result = take_result(&fx);
    // Advance time to verify timeout reset.
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert_eq!(result.status(), Status::InternalError);
    assert!(fx.auth_failure.borrow().is_none());
    assert_eq!(fx.resumes.get(), 0);
    assert_eq!(fx.messages.borrow().len(), 1);
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ParseError)
        ),
        1
    );
}

/// The `DataStreamedAuthErrorClosed` test.
fn data_streamed_auth_error_closed(destroy: bool) {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    on_data(&fx, "123");
    let stream_status = StreamStatus {
        code: 16,
        message: "auth error".to_string(),
    };
    run_parse(&fx, ParsingState::kClosed, Vec::new(), Some(stream_status));
    settle(&fx);

    assert!(fx.auth_failure.borrow().is_some());
    assert!(fx.result.borrow().is_none());
    assert_eq!(fx.resumes.get(), 0);
    assert!(fx.messages.borrow().is_empty());
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ConnectionClosedError)
        ),
        1
    );
}

/// The `ParsingServiceDisconnected` test.
fn parsing_service_disconnected(destroy: bool) {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, destroy));
    on_data(&fx, "123");
    run_parse(&fx, ParsingState::kOk, Vec::new(), None);
    settle(&fx);
    assert_eq!(fx.resumes.get(), 1);
    // Destroy the parsing service.
    fx.services.borrow_mut().take();

    let result = take_result(&fx);
    // Advance time to verify timeout reset.
    fast_forward(&fx, TimeDelta::from_secs(60));

    assert_eq!(result.status(), Status::InternalError);
    assert_eq!(
        count(
            &fx,
            STREAM_END_REASON_UMA,
            stream_end(StreamEndReason::ParsingServiceDisconnected)
        ),
        1
    );
}

macro_rules! for_both_params {
    ($body:ident, $keep:ident, $destroy:ident) => {
        #[test]
        fn $keep() {
            $body(false);
        }

        #[test]
        fn $destroy() {
            $body(true);
        }
    };
}

for_both_params!(
    successful_request_no_data_streamed,
    successful_request_no_data_streamed_keep_client,
    successful_request_no_data_streamed_destroy_client
);
for_both_params!(
    http_error_no_data_streamed,
    http_error_no_data_streamed_keep_client,
    http_error_no_data_streamed_destroy_client
);
for_both_params!(
    auth_error_no_data_streamed,
    auth_error_no_data_streamed_keep_client,
    auth_error_no_data_streamed_destroy_client
);
for_both_params!(
    timeout_after_start_request,
    timeout_after_start_request_keep_client,
    timeout_after_start_request_destroy_client
);
for_both_params!(
    data_streamed_success_closed,
    data_streamed_success_closed_keep_client,
    data_streamed_success_closed_destroy_client
);
for_both_params!(
    data_streamed_parsing_error,
    data_streamed_parsing_error_keep_client,
    data_streamed_parsing_error_destroy_client
);
for_both_params!(
    data_streamed_auth_error_closed,
    data_streamed_auth_error_closed_keep_client,
    data_streamed_auth_error_closed_destroy_client
);
for_both_params!(
    parsing_service_disconnected,
    parsing_service_disconnected_keep_client,
    parsing_service_disconnected_destroy_client
);

#[test]
fn timeout_after_data_received() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_data(&fx, "123");
    run_parse(&fx, ParsingState::kOk, vec![babel_orca_message()], None);
    fast_forward(&fx, TimeDelta::from_secs(60));

    let result = take_result(&fx);
    assert_eq!(result.status(), Status::Timeout);
}

#[test]
fn timeout_after_retry() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_retry(&fx, Box::new(|| {}));
    // Timeout timer should reset on retry.
    fast_forward(&fx, TimeDelta::from_secs(60));

    settle(&fx);
    assert!(fx.result.borrow().is_some());
    let result = take_result(&fx);
    assert_eq!(result.status(), Status::Timeout);
}

#[test]
fn timeout_reset_after_retry() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    fast_forward(&fx, TimeDelta::from_secs(30));
    on_retry(&fx, Box::new(|| {}));
    // Timeout timer should reset on retry.
    fast_forward(&fx, TimeDelta::from_secs(30));

    settle(&fx);
    assert!(fx.result.borrow().is_none());
}

#[test]
fn timeout_reset_on_data_received() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    fast_forward(&fx, TimeDelta::from_secs(30));

    on_data(&fx, "123");
    run_parse(&fx, ParsingState::kOk, vec![babel_orca_message()], None);
    fast_forward(&fx, TimeDelta::from_secs(30));

    settle(&fx);
    assert!(fx.result.borrow().is_none());
}

#[test]
fn data_streamed_success() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_data(&fx, "123");
    run_parse(
        &fx,
        ParsingState::kOk,
        vec![babel_orca_message(), babel_orca_message()],
        None,
    );

    settle(&fx);
    assert_eq!(fx.resumes.get(), 1);
    assert_eq!(fx.messages.borrow().len(), 2);
    assert!(fx.result.borrow().is_none());
    assert!(fx.auth_failure.borrow().is_none());
}

/// A segment of the stream is binary, and reaches the parser unchanged.
#[test]
fn binary_data_reaches_the_parser_unchanged() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_data(&fx, b"\x0a\xff\x00\x80\xc3");
    settle(&fx);

    let services = fx.services.borrow();
    let (service, _) = services.as_ref().expect("the service is bound");
    assert_eq!(*service.stream_data.borrow(), b"\x0a\xff\x00\x80\xc3");
}

#[test]
fn use_single_parsing_service_per_connection() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_data(&fx, "123");
    run_parse(&fx, ParsingState::kOk, Vec::new(), None);
    settle(&fx);
    assert_eq!(fx.resumes.get(), 1);

    on_data(&fx, "456");
    run_parse(&fx, ParsingState::kOk, Vec::new(), None);
    settle(&fx);

    assert_eq!(fx.resumes.get(), 2);
    assert_eq!(parse_calls(&fx), 2);
}

#[test]
fn reset_parsing_service_on_retry() {
    let fx = silent();
    create_client(&fx);
    start(&fx, request(&fx, false));
    on_data(&fx, "123");
    run_parse(&fx, ParsingState::kOk, Vec::new(), None);
    settle(&fx);
    assert_eq!(fx.resumes.get(), 1);
    assert_eq!(parse_calls(&fx), 1);

    let retried = Rc::new(Cell::new(false));
    let retried_flag = retried.clone();
    on_retry(&fx, Box::new(move || retried_flag.set(true)));
    on_data(&fx, "456");
    run_parse(&fx, ParsingState::kOk, Vec::new(), None);
    settle(&fx);

    assert!(retried.get());
    assert_eq!(fx.resumes.get(), 2);
    assert_eq!(parse_calls(&fx), 1);
}
