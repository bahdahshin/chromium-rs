// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_streaming_client.{h,cc}`.
//!
//! [`TachyonStreamingClient`] sends a request whose reply is a stream. The data
//! of the stream goes to the parsing service, and the messages that the service
//! returns go to the message callback. The request ends with the end of the
//! stream, with an error, with the loss of the parsing service, or with a
//! timeout of one minute without data.
//!
//! The C++ class is also the stream consumer of its `SimpleURLLoader`. Here the
//! loader holds a [`ConsumerAdapter`] with a `Weak` reference to the state, so
//! that the client and the loader do not keep each other alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
use chromeos_ash_s14::tachyon_client::{
    handle_response, maybe_record_uma, AuthFailureCallback, TachyonClient, UrlLoaderResponse,
};
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_constants::OAUTH_HEADER_TEMPLATE;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::Remote;
use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
    BabelOrcaMessage, ParsingState, StreamStatus,
};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_http_s1::http_request_headers::POST_METHOD;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;

/// `kReceiveTimeout`: how long the stream may wait for data.
const RECEIVE_TIMEOUT: TimeDelta = TimeDelta::from_secs(60);

/// `kStreamEndReasonUma`.
const STREAM_END_REASON_UMA: &str = "Ash.Boca.Babelorca.StreamEndReason";

/// The content type of the body, which the C++ passes to `AttachStringForUpload`.
const PROTOBUF_CONTENT_TYPE: &[u8] = b"application/x-protobuf";

/// `TachyonStreamingClient::StreamEndReason`. The numbers are persisted to
/// logs, and they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StreamEndReason {
    EndedByClient = 0,
    ConnectionClosedSuccess = 1,
    ConnectionClosedError = 2,
    ParseError = 3,
    ParsingServiceDisconnected = 4,
    Timeout = 5,
}

/// `mojom::TachyonParsingService`: parses a segment of the stream. The stream
/// is binary, so it is passed as bytes. The generated trait of
/// `chromium-mojom` takes a `String`, which cannot hold them.
pub trait TachyonParsingService {
    /// `Parse(stream_data)`. Replies with the parsing state, the messages and
    /// the status of the stream.
    fn parse(&self, stream_data: Vec<u8>, callback: ParseCallback);
}

/// `ParsingServiceBinder`: makes the remote of a new parsing service.
pub type ParsingServiceBinder = Rc<dyn Fn() -> Remote<dyn TachyonParsingService>>;

/// `OnMessageCallback`: called for each message of the stream.
pub type OnMessageCallback = Rc<dyn Fn(BabelOrcaMessage)>;

/// The request as the client holds it.
type Request = Box<RequestDataWrapper<TachyonResponse>>;

/// The callback that the parsing service answers with.
pub type ParseCallback = Box<dyn FnOnce(ParsingState, Vec<BabelOrcaMessage>, Option<StreamStatus>)>;

/// The state of the client. The loader, the parsing service and the timer call
/// back through a `Weak` reference to it.
struct State {
    /// The queue of the client: the loader and the timer run on it.
    queue: TaskQueue,
    /// `url_loader_factory_`.
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    /// `binder_callback_`.
    binder_callback: ParsingServiceBinder,
    /// `on_message_callback_`.
    on_message_callback: OnMessageCallback,
    /// Where the UMA values are recorded. The C++ records them globally.
    histograms: Histograms,
    /// `request_data_`.
    request_data: Option<Request>,
    /// `auth_failure_cb_`.
    auth_failure_cb: Option<AuthFailureCallback>,
    /// `parsing_service_`.
    parsing_service: Option<Remote<dyn TachyonParsingService>>,
    /// `url_loader_`. Shared with [`LoaderResponse`] while its UMA is recorded.
    url_loader: Option<Rc<SimpleURLLoader>>,
    /// `timeout_timer_`: the task of the timer, when it runs.
    timeout_timer: Option<TaskId>,
}

/// `TachyonStreamingClient`.
pub struct TachyonStreamingClient {
    state: Rc<RefCell<State>>,
}

impl TachyonStreamingClient {
    /// The constructor of the C++ class. `queue` is the sequence of the client,
    /// which the C++ takes from the current sequence, and `histograms` is where
    /// the UMA values go.
    pub fn new(
        url_loader_factory: Rc<dyn URLLoaderFactory>,
        binder_callback: ParsingServiceBinder,
        on_message_callback: OnMessageCallback,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                url_loader_factory,
                binder_callback,
                on_message_callback,
                histograms,
                request_data: None,
                auth_failure_cb: None,
                parsing_service: None,
                url_loader: None,
                timeout_timer: None,
            })),
        }
    }
}

impl Drop for TachyonStreamingClient {
    /// `~TachyonStreamingClient`: a stream that is still open ends by the client.
    fn drop(&mut self) {
        if let Ok(state) = self.state.try_borrow() {
            if state.url_loader.is_some() {
                record_end_reason(&state.histograms, StreamEndReason::EndedByClient);
            }
        }
    }
}

impl TachyonClient for TachyonStreamingClient {
    /// `StartRequest`.
    fn start_request(
        &self,
        request_data: Request,
        oauth_token: String,
        auth_failure_cb: AuthFailureCallback,
    ) {
        start_request(&self.state, request_data, oauth_token, auth_failure_cb);
    }
}

impl SimpleURLLoaderStreamConsumer for TachyonStreamingClient {
    /// `OnDataReceived`.
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        data_received(&self.state, data, resume);
    }

    /// `OnComplete`.
    fn on_complete(&mut self, success: bool) {
        complete(&self.state, success);
    }

    /// `OnRetry`.
    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>) {
        retry(&self.state, start_retry);
    }
}

/// The stream consumer that the loader holds. It calls the client through a
/// `Weak` reference, and it does nothing once the client is gone.
struct ConsumerAdapter {
    state: Weak<RefCell<State>>,
}

impl SimpleURLLoaderStreamConsumer for ConsumerAdapter {
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        if let Some(state) = self.state.upgrade() {
            data_received(&state, data, resume);
        }
    }

    fn on_complete(&mut self, success: bool) {
        if let Some(state) = self.state.upgrade() {
            complete(&state, success);
        }
    }

    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>) {
        if let Some(state) = self.state.upgrade() {
            retry(&state, start_retry);
        }
    }
}

/// The response of the loader as `HandleResponse` and `MaybeRecordUma` read
/// it. It owns the loader, as the C++ `unique_ptr` does.
struct LoaderResponse(Rc<SimpleURLLoader>);

impl UrlLoaderResponse for LoaderResponse {
    fn net_error(&self) -> i32 {
        self.0.net_error()
    }

    fn http_status_code(&self) -> Option<i32> {
        self.0.with_response_info(|head| {
            let raw = head?.headers.as_ref()?;
            Some(HttpResponseHeaders::new(&HeaderDeps, &raw.headers).response_code())
        })
    }
}

/// The parts of the response-header parser that the status line needs. The
/// dates and content types of the headers are not read here, so their
/// callbacks give no value.
struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `RecordStreamEndReason`: `UmaHistogramEnumeration(kStreamEndReasonUma, ...)`.
fn record_end_reason(histograms: &Histograms, reason: StreamEndReason) {
    histograms.record(STREAM_END_REASON_UMA, reason as i64);
}

/// `StartRequest`: builds the request and starts the stream, then the timer.
fn start_request(
    this: &Rc<RefCell<State>>,
    request_data: Request,
    oauth_token: String,
    auth_failure_cb: AuthFailureCallback,
) {
    let mut resource_request = Box::new(ResourceRequest::default());
    resource_request.url = gurl(&request_data.url);
    resource_request.load_flags = LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE;
    resource_request.credentials_mode = CredentialsMode::kOmit;
    resource_request.method = POST_METHOD.to_vec();
    let authorization = OAUTH_HEADER_TEMPLATE.replacen("%s", &oauth_token, 1);
    resource_request
        .headers
        .add_header_from_string(authorization.as_bytes());

    let annotation = MutableNetworkTrafficAnnotationTag {
        // The hash code is copied bit for bit, as the C++ conversion does.
        unique_id_hash_code: request_data.annotation_tag.unique_id_hash_code as u32,
    };
    let (queue, factory) = {
        let state = this.borrow();
        (state.queue.clone(), state.url_loader_factory.clone())
    };
    let loader = Rc::new(SimpleURLLoader::create(queue, resource_request, annotation));
    if request_data.max_retries > 0 {
        let retry_mode = SimpleURLLoader::RETRY_ON_5XX | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE;
        loader.set_retry_options(request_data.max_retries, retry_mode);
    }
    loader.attach_string_for_upload(
        request_data.content_data.clone(),
        Some(PROTOBUF_CONTENT_TYPE),
    );

    {
        let mut state = this.borrow_mut();
        state.request_data = Some(request_data);
        state.auth_failure_cb = Some(auth_failure_cb);
        state.url_loader = Some(loader.clone());
    }
    let consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>> =
        Rc::new(RefCell::new(ConsumerAdapter {
            state: Rc::downgrade(this),
        }));
    loader.download_as_stream(Some(factory), consumer);
    start_timeout(this);
}

/// `OnDataReceived`: passes the data to the parsing service, which calls
/// `resume` with the messages it has parsed.
fn data_received(this: &Rc<RefCell<State>>, data: &[u8], resume: Box<dyn FnOnce()>) {
    let has_service = this.borrow().parsing_service.is_some();
    if !has_service {
        let binder = this.borrow().binder_callback.clone();
        let remote = binder();
        let weak = Rc::downgrade(this);
        remote.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                parsing_service_disconnected(&state);
            }
        });
        this.borrow_mut().parsing_service = Some(remote);
    }

    let stream_data = data.to_vec();
    let weak = Rc::downgrade(this);
    let callback: ParseCallback = Box::new(move |parsing_state, messages, stream_status| {
        if let Some(state) = weak.upgrade() {
            parsed(&state, resume, parsing_state, messages, stream_status);
        }
    });
    if let Some(remote) = this.borrow().parsing_service.as_ref() {
        remote.call(move |service| service.parse(stream_data, callback));
    }
    start_timeout(this);
}

/// `OnComplete`: the loader has finished. A success is the end of the stream,
/// and an error goes to `HandleResponse`.
fn complete(this: &Rc<RefCell<State>>, success: bool) {
    let service = {
        let mut state = this.borrow_mut();
        stop_timeout(&mut state);
        state.parsing_service.take()
    };
    drop(service);

    // The loader calls back only while the client holds it.
    let Some(loader) = this.borrow_mut().url_loader.take() else {
        return;
    };
    let loader = LoaderResponse(loader);
    let (uma_name, histograms) = {
        let state = this.borrow();
        (
            state
                .request_data
                .as_ref()
                .and_then(|request| request.uma_name.clone()),
            state.histograms.clone(),
        )
    };
    maybe_record_uma(&loader, uma_name.as_deref(), &histograms);

    if success {
        record_end_reason(&histograms, StreamEndReason::ConnectionClosedSuccess);
        drop(loader);
        respond(this, TachyonResponse::from_status(Status::Ok));
        return;
    }
    record_end_reason(&histograms, StreamEndReason::ConnectionClosedError);
    let request = this.borrow_mut().request_data.take();
    let auth_failure_cb = this.borrow_mut().auth_failure_cb.take();
    let (Some(request), Some(auth_failure_cb)) = (request, auth_failure_cb) else {
        return;
    };
    handle_response(loader, request, auth_failure_cb, None);
}

/// `OnRetry`: the parsing service is dropped, the retry starts, and the timer
/// starts again.
fn retry(this: &Rc<RefCell<State>>, start_retry: Box<dyn FnOnce()>) {
    let service = this.borrow_mut().parsing_service.take();
    drop(service);
    start_retry();
    start_timeout(this);
}

/// `OnParsed`: the messages go to the callback. Then the stream either goes on,
/// or it ends with a parse error, with the status of the stream, or with an
/// auth error.
fn parsed(
    this: &Rc<RefCell<State>>,
    resume: Box<dyn FnOnce()>,
    parsing_state: ParsingState,
    messages: Vec<BabelOrcaMessage>,
    stream_status: Option<StreamStatus>,
) {
    let on_message = this.borrow().on_message_callback.clone();
    for message in messages {
        on_message(message);
    }
    if parsing_state == ParsingState::kOk {
        resume();
        return;
    }

    let (loader, service) = {
        let mut state = this.borrow_mut();
        let loader = state.url_loader.take();
        let service = state.parsing_service.take();
        stop_timeout(&mut state);
        (loader, service)
    };
    drop(loader);
    drop(service);

    // A parsing error, or a closed stream without a status, is an internal error.
    let Some(status) = stream_status.filter(|_| parsing_state != ParsingState::kError) else {
        let histograms = this.borrow().histograms.clone();
        record_end_reason(&histograms, StreamEndReason::ParseError);
        respond(this, TachyonResponse::from_status(Status::InternalError));
        return;
    };

    let response = TachyonResponse::from_rpc_code(status.code, &status.message);
    let histograms = this.borrow().histograms.clone();
    record_end_reason(
        &histograms,
        if response.ok() {
            StreamEndReason::ConnectionClosedSuccess
        } else {
            StreamEndReason::ConnectionClosedError
        },
    );
    if response.status() == Status::AuthError {
        let request = this.borrow_mut().request_data.take();
        let auth_failure_cb = this.borrow_mut().auth_failure_cb.take();
        if let (Some(request), Some(auth_failure_cb)) = (request, auth_failure_cb) {
            auth_failure_cb(request);
        }
        return;
    }
    respond(this, response);
}

/// `OnParsingServiceDisconnected`.
fn parsing_service_disconnected(this: &Rc<RefCell<State>>) {
    let histograms = this.borrow().histograms.clone();
    record_end_reason(&histograms, StreamEndReason::ParsingServiceDisconnected);
    let (loader, service) = {
        let mut state = this.borrow_mut();
        stop_timeout(&mut state);
        (state.url_loader.take(), state.parsing_service.take())
    };
    drop(loader);
    drop(service);
    respond(this, TachyonResponse::from_status(Status::InternalError));
}

/// `OnTimeout`: the stream has waited too long.
fn timed_out(this: &Rc<RefCell<State>>) {
    let histograms = this.borrow().histograms.clone();
    record_end_reason(&histograms, StreamEndReason::Timeout);
    let (loader, service) = {
        let mut state = this.borrow_mut();
        state.timeout_timer = None;
        (state.url_loader.take(), state.parsing_service.take())
    };
    drop(loader);
    drop(service);
    respond(this, TachyonResponse::from_status(Status::Timeout));
}

/// Runs the response callback of the request, if the request is still there.
/// The callback runs with no borrow of the state held, since it may drop the
/// client.
fn respond(this: &Rc<RefCell<State>>, response: TachyonResponse) {
    let request = this.borrow_mut().request_data.take();
    if let Some(request) = request {
        let RequestDataWrapper { response_cb, .. } = *request;
        response_cb(response);
    }
}

/// `timeout_timer_.Start(FROM_HERE, kReceiveTimeout, ...)`: restarts the timer.
fn start_timeout(this: &Rc<RefCell<State>>) {
    let weak = Rc::downgrade(this);
    let mut state = this.borrow_mut();
    stop_timeout(&mut state);
    let id = state.queue.post_delayed(RECEIVE_TIMEOUT, move || {
        if let Some(state) = weak.upgrade() {
            timed_out(&state);
        }
    });
    state.timeout_timer = Some(id);
}

/// `timeout_timer_.Stop()`.
fn stop_timeout(state: &mut State) {
    if let Some(id) = state.timeout_timer.take() {
        state.queue.cancel(id);
    }
}
