// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_insights/fcp_http_client.h` and `.cc`.
//!
//! The FCP library (`fcp::client::http::HttpClient` and its request, response
//! and callback interfaces) is not in the source tree. Its interfaces are the
//! traits [`HttpRequest`], [`HttpResponse`] and [`HttpRequestCallback`] in this
//! module, with the calls that the client makes. The network stack is the
//! trait [`UrlLoaderFactory`], which starts a request the way
//! `network::SimpleURLLoader::DownloadAsStream` does, and reports its events
//! through a [`RequestSink`].
//!
//! The C++ runs the network requests on the UI sequence and blocks the caller
//! on a `CountdownLatch`. Here the UI sequence is a
//! [`chromium_base::task::TaskQueue`], reached through a
//! [`RemotePoster`]. The requests and callbacks are `Send`, and the runners are
//! kept behind a `Mutex`. Every call that the C++ makes on the UI sequence runs
//! as a task of that queue, in the same order.

use crate::fcp_utils::{
    convert_net_error_to_fcp_status, convert_response_headers_to_fcp, get_method_string,
    process_fcp_request_headers, read_request_body, CountdownLatch, FcpHttpRequest, FcpMethod,
    HeaderList, Status, StatusCode,
};
use chromium_base::task::RemotePoster;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode, RedirectMode, RequestMode,
};
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::Error;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::source_stream_type::SourceStreamType;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;
use url_s2::gurl::GURL;

/// `kFcpHttpClientBatchSizeHistogram`.
pub const FCP_HTTP_CLIENT_BATCH_SIZE_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.BatchSize";
/// `kFcpHttpClientBytesReceivedHistogram`.
pub const FCP_HTTP_CLIENT_BYTES_RECEIVED_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.BytesReceived";
/// `kFcpHttpClientBytesSentHistogram`.
pub const FCP_HTTP_CLIENT_BYTES_SENT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.BytesSent";
/// `kFcpHttpClientHttpResponseCodeHistogram`.
pub const FCP_HTTP_CLIENT_HTTP_RESPONSE_CODE_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.HttpResponseCode";
/// `kFcpHttpClientNetErrorHistogram`.
pub const FCP_HTTP_CLIENT_NET_ERROR_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.NetError";
/// `kFcpHttpClientRequestDurationHistogram`.
pub const FCP_HTTP_CLIENT_REQUEST_DURATION_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.RequestDuration";
/// `kFcpHttpClientRunnerCountHistogram`.
pub const FCP_HTTP_CLIENT_RUNNER_COUNT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.FcpHttpClient.RunnerCount";

/// The histogram calls of this module. Samples are recorded as C++ records
/// them: the net error negated, durations in milliseconds, and counts as they
/// are.
pub trait HistogramRecorder: Send + Sync {
    /// Records `sample` in `histogram`.
    fn record(&self, histogram: &str, sample: i64);
}

/// `fcp::client::http::HttpRequest`: a request of FCP. The body is read with
/// [`FcpHttpRequest`].
pub trait HttpRequest: FcpHttpRequest + Send {
    /// `uri()`.
    fn uri(&self) -> &str;
    /// `method()`.
    fn method(&self) -> FcpMethod;
    /// `extra_headers()`.
    fn extra_headers(&self) -> &HeaderList;
}

/// `fcp::client::http::HttpResponse`: the status code and the headers of a
/// response.
pub trait HttpResponse: Send + Sync {
    /// `code()`: the HTTP status code, or 0 without headers.
    fn code(&self) -> i32;
    /// `headers()`.
    fn headers(&self) -> &HeaderList;
}

/// `fcp::client::http::HttpRequestCallback`: receives the events of a request.
/// The callback is called on the UI sequence, while the caller of
/// `PerformRequests` waits, except for the errors of a request that is not
/// started, which are reported on the calling sequence.
pub trait HttpRequestCallback: Send {
    /// `OnResponseStarted`. An error status aborts the request.
    fn on_response_started(
        &mut self,
        request: &dyn HttpRequest,
        response: &dyn HttpResponse,
    ) -> Status;
    /// `OnResponseError`: the request failed before a response.
    fn on_response_error(&mut self, request: &dyn HttpRequest, error: &Status);
    /// `OnResponseBody`. An error status aborts the request.
    fn on_response_body(
        &mut self,
        request: &dyn HttpRequest,
        response: &dyn HttpResponse,
        data: &[u8],
    ) -> Status;
    /// `OnResponseBodyError`: the request failed after the response started.
    fn on_response_body_error(
        &mut self,
        request: &dyn HttpRequest,
        response: &dyn HttpResponse,
        error: &Status,
    );
    /// `OnResponseCompleted`.
    fn on_response_completed(&mut self, request: &dyn HttpRequest, response: &dyn HttpResponse);
}

/// The response of a request, as FCP receives it: `FcpHttpResponse`.
#[derive(Clone, Debug)]
pub struct FcpHttpResponse {
    code: i32,
    headers: HeaderList,
}

impl FcpHttpResponse {
    /// `FcpHttpResponse(code, headers)`.
    pub fn new(code: i32, headers: HeaderList) -> Self {
        Self { code, headers }
    }
}

impl HttpResponse for FcpHttpResponse {
    fn code(&self) -> i32 {
        self.code
    }

    fn headers(&self) -> &HeaderList {
        &self.headers
    }
}

/// The response headers of a network response, `URLResponseHead::headers`.
#[derive(Clone, Debug, Default)]
pub struct ResponseHead {
    pub headers: Option<Arc<HttpResponseHeaders>>,
}

/// One upload body, with its content type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadBody {
    pub data: Vec<u8>,
    pub content_type: Vec<u8>,
}

/// The request that the runner gives to the network.
///
/// The runner sets the FCP settings: no-CORS mode, redirects followed, and no
/// credentials. It sets the cache flags in `load_flags`, and it always allows
/// HTTP error responses, so that their bodies can be read. The loader must send
/// the request with these settings.
#[derive(Clone, Debug)]
pub struct ResourceRequestSpec {
    pub url: GURL,
    pub method: &'static str,
    /// `mode`: `kNoCors`, as FCP requires.
    pub mode: RequestMode,
    /// `redirect_mode`: `kFollow`, as FCP requires.
    pub redirect_mode: RedirectMode,
    /// `credentials_mode`: `kOmit`, as FCP requires.
    pub credentials_mode: CredentialsMode,
    /// The headers that FCP gave, with the ones that the network adds left out.
    pub headers: HeaderList,
    /// `devtools_accepted_stream_types`. `Some` with no entries prevents the
    /// loader from decompressing the body: set when the request has an explicit
    /// Accept-Encoding header.
    pub devtools_accepted_stream_types: Option<Vec<SourceStreamType>>,
    pub load_flags: i32,
    pub allow_http_error_results: bool,
    pub upload: Option<UploadBody>,
    /// `kTrafficAnnotation`: the annotation of the request. Only its unique ID
    /// is kept: the C++ annotation text is not used by the port.
    pub traffic_annotation: NetworkTrafficAnnotationTag,
}

/// The traffic annotation of the FCP requests, with the unique ID of the C++
/// `DefineNetworkTrafficAnnotation("private_insights_fcp_http", ...)`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("private_insights_fcp_http"), "")
}

/// An event of a network request, in the order that the loader reports them.
#[derive(Debug)]
pub enum LoaderEvent {
    /// `OnResponseStarted`: the response head arrived.
    ResponseStarted { final_url: GURL, head: ResponseHead },
    /// `OnUploadProgress`.
    UploadProgress { position: u64, total: u64 },
    /// `OnDownloadProgress`: the number of bytes received so far.
    DownloadProgress { current: u64 },
    /// `OnDataReceived`. The loader resumes with the next chunk after the
    /// event has been handled.
    DataReceived(Vec<u8>),
    /// `OnComplete`: `success` is true when `net_error` is `OK`.
    Complete { success: bool, net_error: Error },
}

/// Delivers the events of one request to its runner. Each event is a task of
/// the UI sequence. The runner is held weakly: a request whose runner is gone
/// ignores its events, as a cancelled `SimpleURLLoader` does.
#[derive(Clone)]
pub struct RequestSink {
    poster: RemotePoster,
    runner: Weak<Mutex<FcpHttpRequestRunner>>,
}

impl RequestSink {
    /// Queues `event` on the UI sequence.
    pub fn send(&self, event: LoaderEvent) {
        let runner = self.runner.clone();
        // A queue that is gone drops the event, as a posted task is dropped in
        // C++ when its task runner is destroyed.
        let _ = self.poster.post(move || {
            FcpHttpRequestRunner::handle_event(&runner, event);
        });
    }
}

/// A network request in progress. Dropping it cancels the request.
pub trait SimpleUrlLoader: Send {}

/// Starts network requests. It is the `network::SharedURLLoaderFactory` of the
/// C++ code, as the client uses it.
pub trait UrlLoaderFactory: Send + Sync {
    /// Starts `request`, and reports its events to `sink` on the UI sequence.
    fn download_as_stream(
        &self,
        request: ResourceRequestSpec,
        sink: RequestSink,
    ) -> Box<dyn SimpleUrlLoader>;
}

/// The state of a request that the runner and the handle share: the request
/// itself, the response, and the byte counts.
pub struct HandleState {
    request: Mutex<Box<dyn HttpRequest>>,
    response: Mutex<Option<Arc<dyn HttpResponse>>>,
    was_performed: AtomicBool,
    was_canceled: AtomicBool,
    sent_bytes: AtomicI64,
    received_bytes: AtomicI64,
}

impl HandleState {
    /// `set_response`: keeps the response of the request.
    fn set_response(&self, response: Arc<dyn HttpResponse>) {
        *lock(&self.response) = Some(response);
    }
}

/// `fcp::client::http::HttpRequestHandle::SentReceivedBytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentReceivedBytes {
    pub sent_bytes: i64,
    pub received_bytes: i64,
}

/// `FcpHttpRequestHandle`: an enqueued request. The handle holds the manager,
/// not the client, so it does not depend on the client's lifetime.
pub struct FcpHttpRequestHandle {
    manager: Option<Arc<FcpHttpRequestManager>>,
    request_id: u64,
    state: Arc<HandleState>,
}

impl FcpHttpRequestHandle {
    /// `FcpHttpRequestHandle(manager, request_id, request)`. `manager` must be
    /// kept alive by the caller while the handle is used, as in C++; `None`
    /// makes [`FcpHttpRequestHandle::cancel`] only mark the handle.
    pub fn new(
        manager: Option<Arc<FcpHttpRequestManager>>,
        request_id: u64,
        request: Box<dyn HttpRequest>,
    ) -> Self {
        Self {
            manager,
            request_id,
            state: Arc::new(HandleState {
                request: Mutex::new(request),
                response: Mutex::new(None),
                was_performed: AtomicBool::new(false),
                was_canceled: AtomicBool::new(false),
                sent_bytes: AtomicI64::new(0),
                received_bytes: AtomicI64::new(0),
            }),
        }
    }

    /// `request_id()`.
    pub fn request_id(&self) -> u64 {
        self.request_id
    }

    /// `request()`: calls `f` with the request.
    pub fn with_request<R>(&self, f: impl FnOnce(&dyn HttpRequest) -> R) -> R {
        let request = lock(&self.state.request);
        f(&**request)
    }

    /// `set_response(response)`: the response of the request, for the handle
    /// to keep.
    pub fn set_response(&self, response: Arc<dyn HttpResponse>) {
        self.state.set_response(response);
    }

    /// `was_performed()`.
    pub fn was_performed(&self) -> bool {
        self.state.was_performed.load(Ordering::SeqCst)
    }

    /// `set_was_performed(bool)`.
    pub fn set_was_performed(&self, was_performed: bool) {
        self.state
            .was_performed
            .store(was_performed, Ordering::SeqCst);
    }

    /// `was_canceled()`.
    pub fn was_canceled(&self) -> bool {
        self.state.was_canceled.load(Ordering::SeqCst)
    }

    /// `sent_bytes()`.
    pub fn sent_bytes(&self) -> &AtomicI64 {
        &self.state.sent_bytes
    }

    /// `received_bytes()`.
    pub fn received_bytes(&self) -> &AtomicI64 {
        &self.state.received_bytes
    }

    /// `TotalSentReceivedBytes()`.
    pub fn total_sent_received_bytes(&self) -> SentReceivedBytes {
        SentReceivedBytes {
            sent_bytes: self.state.sent_bytes.load(Ordering::SeqCst),
            received_bytes: self.state.received_bytes.load(Ordering::SeqCst),
        }
    }

    /// `Cancel()`: cancels the request once. Later calls do nothing.
    pub fn cancel(&self) {
        if self.state.was_canceled.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(manager) = &self.manager {
            manager.cancel_request(self.request_id);
        }
    }
}

/// Manages the execution of one FCP HTTP request with a network loader: the
/// `FcpHttpRequestRunner` of the C++ code.
///
/// Every method runs on the UI sequence. The runner is kept behind a `Mutex`
/// and called through [`FcpHttpRequestRunner::handle_event`] and
/// [`FcpHttpRequestRunner::cancel`], which run the completion closure after
/// the lock is released.
pub struct FcpHttpRequestRunner {
    handle: Arc<HandleState>,
    callback: Arc<Mutex<dyn HttpRequestCallback>>,
    histograms: Arc<dyn HistogramRecorder>,
    /// `on_complete_callback_`: runs once, after the request has finished.
    on_complete: Option<Box<dyn FnOnce() + Send>>,
    has_explicit_accept_encoding: bool,
    /// The loader of the request. `None` once the request is finished, and
    /// dropping it cancels the request.
    loader: Option<Box<dyn SimpleUrlLoader>>,
    response: Option<Arc<dyn HttpResponse>>,
    start_time: Instant,
    /// `ClearReferences()` has run: no callback is called after this.
    finished: bool,
}

impl FcpHttpRequestRunner {
    /// `FcpHttpRequestRunner(url_loader_factory, handle, upload_body,
    /// callback)`: builds the network request from the handle and starts it.
    /// Its events come to the runner as tasks of `poster`.
    pub(crate) fn start(
        url_loader_factory: &dyn UrlLoaderFactory,
        handle: &Arc<HandleState>,
        upload_body: Vec<u8>,
        callback: Arc<Mutex<dyn HttpRequestCallback>>,
        histograms: Arc<dyn HistogramRecorder>,
        poster: RemotePoster,
    ) -> Arc<Mutex<Self>> {
        let (spec, has_explicit_accept_encoding) = {
            let request = lock(&handle.request);
            let url = url_parse_s1::gurl(request.uri());
            let processed = process_fcp_request_headers(request.extra_headers());
            let mut headers = Vec::new();
            for pair in processed.headers.get_header_vector() {
                headers.push((pair.key.clone(), pair.value.clone()));
            }
            let has_explicit = processed.has_explicit_accept_encoding;
            let spec = ResourceRequestSpec {
                url,
                method: get_method_string(request.method()),
                // FCP requires no-CORS mode, redirects followed, and no cookies.
                mode: RequestMode::kNoCors,
                redirect_mode: RedirectMode::kFollow,
                credentials_mode: CredentialsMode::kOmit,
                headers,
                // Prevents the loader from decompressing the body, when the
                // request has an explicit Accept-Encoding header.
                devtools_accepted_stream_types: has_explicit.then(Vec::new),
                load_flags: LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE,
                allow_http_error_results: true,
                upload: (!upload_body.is_empty()).then(|| UploadBody {
                    data: upload_body.clone(),
                    content_type: processed.upload_content_type.clone(),
                }),
                traffic_annotation: traffic_annotation(),
            };
            (spec, has_explicit)
        };

        let runner = Arc::new(Mutex::new(Self {
            handle: Arc::clone(handle),
            callback,
            histograms,
            on_complete: None,
            has_explicit_accept_encoding,
            loader: None,
            response: None,
            start_time: Instant::now(),
            finished: false,
        }));
        let sink = RequestSink {
            poster,
            runner: Arc::downgrade(&runner),
        };
        let loader = url_loader_factory.download_as_stream(spec, sink);
        lock(&runner).loader = Some(loader);
        runner
    }

    /// `set_on_complete_callback`.
    pub(crate) fn set_on_complete_callback(
        runner: &Arc<Mutex<Self>>,
        callback: Box<dyn FnOnce() + Send>,
    ) {
        lock(runner.as_ref()).on_complete = Some(callback);
    }

    /// Delivers one loader event to the runner. Runs the completion closure if
    /// the request finished.
    pub(crate) fn handle_event(runner: &Weak<Mutex<Self>>, event: LoaderEvent) {
        let Some(runner) = runner.upgrade() else {
            return;
        };
        Self::update(&runner, |runner| runner.on_event(event));
    }

    /// `Cancel()`: cancels the request if it is still running.
    pub(crate) fn cancel(runner: &Arc<Mutex<Self>>) {
        Self::update(runner, |runner| runner.cancel_internal());
    }

    /// Runs `f` on the runner, then the completion closure, if the request has
    /// finished. The lock is released before the closure runs, because the
    /// closure removes the runner from its manager.
    fn update(runner: &Arc<Mutex<Self>>, f: impl FnOnce(&mut Self)) {
        let completion = {
            let mut guard = lock(runner.as_ref());
            f(&mut guard);
            if guard.finished {
                guard.on_complete.take()
            } else {
                None
            }
        };
        if let Some(complete) = completion {
            complete();
        }
    }

    /// `OnRetry`. The C++ calls `NOTREACHED()`: retries are not enabled, so the
    /// loader never asks for one, and the event has no variant for it.
    pub fn on_retry(&mut self) {
        unreachable!("retries are not enabled for FCP requests");
    }

    fn on_event(&mut self, event: LoaderEvent) {
        // No event is handled after the loader is gone, as in C++ after
        // `loader_.reset()`.
        if self.loader.is_none() {
            return;
        }
        match event {
            LoaderEvent::ResponseStarted { final_url: _, head } => {
                self.on_response_started(&head);
            }
            LoaderEvent::UploadProgress { position, total: _ } => {
                self.handle
                    .sent_bytes
                    .store(position as i64, Ordering::SeqCst);
            }
            LoaderEvent::DownloadProgress { current } => {
                self.handle
                    .received_bytes
                    .store(current as i64, Ordering::SeqCst);
            }
            LoaderEvent::DataReceived(data) => self.on_data_received(&data),
            LoaderEvent::Complete { success, net_error } => self.on_complete(success, net_error),
        }
    }

    fn on_data_received(&mut self, data: &[u8]) {
        let Some(response) = self.response.clone() else {
            return;
        };
        let status = {
            let request = lock(&self.handle.request);
            let mut callback = lock(self.callback.as_ref());
            callback.on_response_body(&**request, &*response, data)
        };
        if status.code() != StatusCode::Ok {
            self.abort_internal();
        }
    }

    fn on_complete(&mut self, success: bool, net_error: Error) {
        // `loader_.reset()` after `NetError()`.
        self.loader = None;

        self.histograms
            .record(FCP_HTTP_CLIENT_NET_ERROR_HISTOGRAM, -i64::from(net_error));
        self.histograms.record(
            FCP_HTTP_CLIENT_REQUEST_DURATION_HISTOGRAM,
            self.start_time.elapsed().as_millis() as i64,
        );
        self.histograms.record(
            FCP_HTTP_CLIENT_BYTES_SENT_HISTOGRAM,
            self.handle.sent_bytes.load(Ordering::SeqCst),
        );
        self.histograms.record(
            FCP_HTTP_CLIENT_BYTES_RECEIVED_HISTOGRAM,
            self.handle.received_bytes.load(Ordering::SeqCst),
        );

        let response = self.response.clone();
        {
            let request = lock(&self.handle.request);
            let mut callback = lock(self.callback.as_ref());
            if success {
                match &response {
                    Some(response) => {
                        callback.on_response_completed(&**request, &**response);
                    }
                    None => callback.on_response_error(
                        &**request,
                        &Status::new(StatusCode::Internal, "No response headers received"),
                    ),
                }
            } else {
                let status = convert_net_error_to_fcp_status(net_error);
                match &response {
                    Some(response) => {
                        callback.on_response_body_error(&**request, &**response, &status);
                    }
                    None => callback.on_response_error(&**request, &status),
                }
            }
        }
        self.clear_references();
    }

    /// `Cancel()`: the loader is dropped, and the callback gets the error.
    fn cancel_internal(&mut self) {
        if self.loader.take().is_none() {
            return;
        }
        let error = Status::new(StatusCode::Cancelled, "Request canceled");
        let response = self.response.clone();
        {
            let request = lock(&self.handle.request);
            let mut callback = lock(self.callback.as_ref());
            match &response {
                Some(response) => {
                    callback.on_response_body_error(&**request, &**response, &error);
                }
                None => callback.on_response_error(&**request, &error),
            }
        }
        self.clear_references();
    }

    /// `AbortInternal()`: the loader is dropped, without a callback.
    fn abort_internal(&mut self) {
        if self.loader.take().is_some() {
            self.clear_references();
        }
    }

    /// `ClearReferences()`.
    fn clear_references(&mut self) {
        self.response = None;
        self.finished = true;
    }

    fn on_response_started(&mut self, head: &ResponseHead) {
        let (code, headers) = match &head.headers {
            Some(headers) => (
                headers.response_code(),
                convert_response_headers_to_fcp(Some(headers), self.has_explicit_accept_encoding),
            ),
            None => (0, HeaderList::new()),
        };
        self.histograms.record(
            FCP_HTTP_CLIENT_HTTP_RESPONSE_CODE_HISTOGRAM,
            i64::from(code),
        );
        let response: Arc<dyn HttpResponse> = Arc::new(FcpHttpResponse::new(code, headers));
        self.response = Some(Arc::clone(&response));
        self.handle.set_response(Arc::clone(&response));

        let status = {
            let request = lock(&self.handle.request);
            let mut callback = lock(self.callback.as_ref());
            callback.on_response_started(&**request, &*response)
        };
        if status.code() != StatusCode::Ok {
            self.abort_internal();
        }
    }
}

/// Locks `mutex`. A lock that a panicking thread left poisoned is used anyway,
/// as the data of these mutexes stays consistent between calls.
fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Manages and routes asynchronous FCP HTTP requests between the worker threads
/// and the UI sequence.
pub struct FcpHttpRequestManager {
    ui_task_runner: RemotePoster,
    url_loader_factory: Arc<dyn UrlLoaderFactory>,
    histograms: Arc<dyn HistogramRecorder>,
    next_request_id: AtomicU64,
    runners: Mutex<BTreeMap<u64, Arc<Mutex<FcpHttpRequestRunner>>>>,
}

impl FcpHttpRequestManager {
    /// `FcpHttpRequestManager(url_loader_factory, ui_task_runner)`.
    pub fn new(
        url_loader_factory: Arc<dyn UrlLoaderFactory>,
        ui_task_runner: RemotePoster,
        histograms: Arc<dyn HistogramRecorder>,
    ) -> Arc<Self> {
        Arc::new(Self {
            ui_task_runner,
            url_loader_factory,
            histograms,
            next_request_id: AtomicU64::new(1),
            runners: Mutex::new(BTreeMap::new()),
        })
    }

    /// `GetNextRequestId()`.
    pub fn get_next_request_id(&self) -> u64 {
        self.next_request_id.fetch_add(1, Ordering::SeqCst)
    }

    /// `StartRequest`: starts the request on the UI sequence. `latch` counts
    /// down when the request is finished. It must stay valid until then.
    fn start_request(
        self: &Arc<Self>,
        handle: &FcpHttpRequestHandle,
        upload_body: Vec<u8>,
        callback: Arc<Mutex<dyn HttpRequestCallback>>,
        latch: Arc<CountdownLatch>,
    ) {
        let manager = Arc::clone(self);
        let request_id = handle.request_id;
        let state = Arc::clone(&handle.state);
        // A queue that is gone drops the task; the latch then never counts
        // down, as in C++.
        let _ = self.ui_task_runner.post(move || {
            manager.start_request_on_ui(request_id, &state, upload_body, callback, latch);
        });
    }

    /// `CancelRequest`: cancels the request on the UI sequence.
    fn cancel_request(self: &Arc<Self>, request_id: u64) {
        let manager = Arc::clone(self);
        let _ = self.ui_task_runner.post(move || {
            let runner = lock(&manager.runners).get(&request_id).cloned();
            if let Some(runner) = runner {
                FcpHttpRequestRunner::cancel(&runner);
            }
        });
    }

    fn start_request_on_ui(
        self: &Arc<Self>,
        request_id: u64,
        state: &Arc<HandleState>,
        upload_body: Vec<u8>,
        callback: Arc<Mutex<dyn HttpRequestCallback>>,
        latch: Arc<CountdownLatch>,
    ) {
        let runner = FcpHttpRequestRunner::start(
            self.url_loader_factory.as_ref(),
            state,
            upload_body,
            callback,
            Arc::clone(&self.histograms),
            self.ui_task_runner.clone(),
        );
        let manager = Arc::downgrade(self);
        FcpHttpRequestRunner::set_on_complete_callback(
            &runner,
            Box::new(move || match manager.upgrade() {
                Some(manager) => manager.on_request_complete(request_id, &latch),
                None => latch.count_down(),
            }),
        );
        let count = {
            let mut runners = lock(&self.runners);
            runners.insert(request_id, runner);
            runners.len()
        };
        self.histograms
            .record(FCP_HTTP_CLIENT_RUNNER_COUNT_HISTOGRAM, count as i64);
    }

    /// `OnRequestComplete`: removes the runner, and releases the caller.
    fn on_request_complete(&self, request_id: u64, latch: &CountdownLatch) {
        // The runner is dropped outside the lock. It is not in use any more,
        // as C++ deletes it later with `DeleteSoon`.
        let removed = lock(&self.runners).remove(&request_id);
        drop(removed);
        latch.count_down();
    }
}

/// `FcpHttpClient`: the HTTP client of FCP. It enqueues requests and performs
/// them on the UI sequence, and it waits until they are all finished.
pub struct FcpHttpClient {
    request_manager: Arc<FcpHttpRequestManager>,
}

impl FcpHttpClient {
    /// `FcpHttpClient(request_manager)`.
    pub fn new(request_manager: Arc<FcpHttpRequestManager>) -> Self {
        Self { request_manager }
    }

    /// `EnqueueRequest`. Can be called from any thread.
    pub fn enqueue_request(&self, request: Box<dyn HttpRequest>) -> FcpHttpRequestHandle {
        FcpHttpRequestHandle::new(
            Some(Arc::clone(&self.request_manager)),
            self.request_manager.get_next_request_id(),
            request,
        )
    }

    /// `PerformRequests`: starts the requests and waits until all of them are
    /// finished. A request that was performed or canceled before is an error,
    /// and nothing is started then.
    pub fn perform_requests(
        &self,
        requests: &[(&FcpHttpRequestHandle, Arc<Mutex<dyn HttpRequestCallback>>)],
    ) -> Status {
        self.request_manager
            .histograms
            .record(FCP_HTTP_CLIENT_BATCH_SIZE_HISTOGRAM, requests.len() as i64);

        if requests.is_empty() {
            return Status::ok();
        }

        for (handle, _) in requests {
            if handle.was_performed() || handle.was_canceled() {
                return Status::new(
                    StatusCode::InvalidArgument,
                    "HttpRequestHandle was already performed or canceled",
                );
            }
        }

        let latch = Arc::new(CountdownLatch::new(requests.len()));

        for (handle, callback) in requests {
            handle.set_was_performed(true);

            let mut request = lock(&handle.state.request);
            match read_request_body(&mut **request) {
                Ok(upload_body) => {
                    drop(request);
                    self.request_manager.start_request(
                        handle,
                        upload_body,
                        Arc::clone(callback),
                        Arc::clone(&latch),
                    );
                }
                Err(status) => {
                    lock(callback.as_ref()).on_response_error(&**request, &status);
                    drop(request);
                    latch.count_down();
                }
            }
        }

        latch.wait();
        Status::ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fcp_utils::StatusCode;
    use chromium_base::task::TaskQueue;
    use net_base_s2::net_error_list::{ERR_CONNECTION_REFUSED, ERR_FAILED, OK};
    use net_http_s1::http_response_headers::ResponseHeadersDeps;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// The functions of `base` and `net/base` that the header parser calls. The
    /// tests do not read dates or content types, so they return nothing.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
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
            _sample: net_http_s1::http_status_code::HttpStatusCode,
            _boundary: net_http_s1::http_status_code::HttpStatusCode,
        ) {
        }
    }

    /// `net::HttpResponseHeaders(std::string)` from text with CR LF line ends.
    fn headers_from_text(text: &str) -> Arc<HttpResponseHeaders> {
        HttpResponseHeaders::try_to_create(&TestDeps, text.as_bytes())
            .expect("the test headers parse")
    }

    /// `net::HttpUtil::AssembleRawHeaders` followed by the constructor that takes
    /// the serialized block: every line ends with a NUL byte.
    fn raw_headers_from_lines(lines: &str) -> Arc<HttpResponseHeaders> {
        let raw: Vec<u8> = lines
            .bytes()
            .map(|b| if b == b'\n' { 0 } else { b })
            .collect();
        Arc::new(HttpResponseHeaders::new(&TestDeps, &raw))
    }

    fn head_with(headers: Option<Arc<HttpResponseHeaders>>) -> ResponseHead {
        ResponseHead { headers }
    }

    fn header_list(pairs: &[(&str, &str)]) -> HeaderList {
        pairs
            .iter()
            .map(|(name, value)| (name.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect()
    }

    /// Histogram samples, recorded by the code under test.
    #[derive(Clone, Default)]
    struct SharedHistograms(Arc<Mutex<Vec<(String, i64)>>>);

    impl SharedHistograms {
        fn samples(&self, histogram: &str) -> Vec<i64> {
            lock(&self.0)
                .iter()
                .filter(|(name, _)| name == histogram)
                .map(|(_, sample)| *sample)
                .collect()
        }

        /// `ExpectUniqueSample`: the histogram has `count` samples, all `sample`.
        fn expect_unique_sample(&self, histogram: &str, sample: i64, count: usize) {
            assert_eq!(self.samples(histogram), vec![sample; count], "{histogram}");
        }

        /// `ExpectTotalCount`.
        fn expect_total_count(&self, histogram: &str, count: usize) {
            assert_eq!(self.samples(histogram).len(), count, "{histogram}");
        }
    }

    impl HistogramRecorder for SharedHistograms {
        fn record(&self, histogram: &str, sample: i64) {
            lock(&self.0).push((histogram.to_string(), sample));
        }
    }

    /// A response that the fake network gives for a URL.
    #[derive(Clone)]
    struct FakeResponse {
        head: ResponseHead,
        body: Vec<u8>,
        /// `OK`, or the net error that completes the request.
        status: Error,
    }

    /// A request that has started and has no response yet.
    struct PendingRequest {
        url: Vec<u8>,
        upload_length: Option<usize>,
        /// The number of `devtools_accepted_stream_types`, if set.
        accepted_stream_types: Option<usize>,
        sink: RequestSink,
    }

    #[derive(Default)]
    struct FakeNetworkState {
        responses: BTreeMap<Vec<u8>, FakeResponse>,
        pending: BTreeMap<u64, PendingRequest>,
        next_id: u64,
        /// Every request that was started, in order.
        started: Vec<ResourceRequestSpec>,
    }

    /// `network::TestURLLoaderFactory`. A request is answered with the response
    /// of its URL, when there is one. Otherwise it stays pending until a response
    /// is added for its URL, or until it is dropped.
    #[derive(Default)]
    struct FakeUrlLoaderFactory {
        state: Arc<Mutex<FakeNetworkState>>,
    }

    /// The loader of a fake request. Dropping it cancels the request.
    struct FakeLoader {
        id: u64,
        state: Arc<Mutex<FakeNetworkState>>,
    }

    impl SimpleUrlLoader for FakeLoader {}

    impl Drop for FakeLoader {
        fn drop(&mut self) {
            lock(&self.state).pending.remove(&self.id);
        }
    }

    /// Sends the events of `response` to `sink`, as a loader does.
    fn deliver(
        sink: &RequestSink,
        url: &[u8],
        upload_length: Option<usize>,
        response: FakeResponse,
    ) {
        if let Some(length) = upload_length {
            sink.send(LoaderEvent::UploadProgress {
                position: length as u64,
                total: length as u64,
            });
        }
        if response.status != OK {
            sink.send(LoaderEvent::Complete {
                success: false,
                net_error: response.status,
            });
            return;
        }
        let final_url = url_parse_s1::gurl(&String::from_utf8_lossy(url));
        sink.send(LoaderEvent::ResponseStarted {
            final_url,
            head: response.head,
        });
        if !response.body.is_empty() {
            let length = response.body.len() as u64;
            sink.send(LoaderEvent::DataReceived(response.body));
            sink.send(LoaderEvent::DownloadProgress { current: length });
        }
        sink.send(LoaderEvent::Complete {
            success: true,
            net_error: OK,
        });
    }

    impl FakeUrlLoaderFactory {
        /// `AddResponse(url, head, body, status)`: answers the pending requests
        /// of `url`, and later requests of `url`.
        fn add_response(&self, url: &str, head: ResponseHead, body: &[u8], status: Error) {
            let key = url.as_bytes().to_vec();
            let response = FakeResponse {
                head,
                body: body.to_vec(),
                status,
            };
            let matching: Vec<PendingRequest> = {
                let mut state = lock(&self.state);
                state.responses.insert(key.clone(), response.clone());
                let ids: Vec<u64> = state
                    .pending
                    .iter()
                    .filter(|(_, pending)| pending.url == key)
                    .map(|(id, _)| *id)
                    .collect();
                ids.into_iter()
                    .filter_map(|id| state.pending.remove(&id))
                    .collect()
            };
            for pending in matching {
                deliver(
                    &pending.sink,
                    &pending.url,
                    pending.upload_length,
                    response.clone(),
                );
            }
        }

        /// `AddResponse(url, body)`: a 200 response.
        fn add_ok(&self, url: &str, body: &str) {
            let head = head_with(Some(headers_from_text("HTTP/1.1 200 OK\r\n\r\n")));
            self.add_response(url, head, body.as_bytes(), OK);
        }

        /// `AddResponse(url, body, http_code)`.
        fn add_with_code(&self, url: &str, body: &str, code: u16) {
            let text = format!("HTTP/1.1 {code} Reason\r\n\r\n");
            let head = head_with(Some(headers_from_text(&text)));
            self.add_response(url, head, body.as_bytes(), OK);
        }

        /// `NumPending()`.
        fn num_pending(&self) -> usize {
            lock(&self.state).pending.len()
        }

        /// `GetPendingRequest(index)`: the sink of the request, in order of start.
        fn pending_sink(&self, index: usize) -> RequestSink {
            let state = lock(&self.state);
            let (_, pending) = state
                .pending
                .iter()
                .nth(index)
                .expect("the pending request exists");
            pending.sink.clone()
        }

        /// `GetPendingRequest(index)->request.devtools_accepted_stream_types`.
        fn pending_accepted_stream_types(&self, index: usize) -> Option<usize> {
            let state = lock(&self.state);
            let (_, pending) = state
                .pending
                .iter()
                .nth(index)
                .expect("the pending request exists");
            pending.accepted_stream_types
        }
    }

    impl UrlLoaderFactory for FakeUrlLoaderFactory {
        fn download_as_stream(
            &self,
            request: ResourceRequestSpec,
            sink: RequestSink,
        ) -> Box<dyn SimpleUrlLoader> {
            let url = request.url.spec().to_vec();
            let upload_length = request.upload.as_ref().map(|upload| upload.data.len());
            let accepted_stream_types = request
                .devtools_accepted_stream_types
                .as_ref()
                .map(Vec::len);
            let (id, response) = {
                let mut state = lock(&self.state);
                state.started.push(request.clone());
                state.next_id += 1;
                let id = state.next_id;
                let response = state.responses.get(&url).cloned();
                if response.is_none() {
                    state.pending.insert(
                        id,
                        PendingRequest {
                            url: url.clone(),
                            upload_length,
                            accepted_stream_types,
                            sink: sink.clone(),
                        },
                    );
                }
                (id, response)
            };
            if let Some(response) = response {
                deliver(&sink, &url, upload_length, response);
            }
            Box::new(FakeLoader {
                id,
                state: Arc::clone(&self.state),
            })
        }
    }

    /// `InMemoryHttpRequest`: a request of FCP, from its test library. The
    /// compression flag of the C++ is not used here.
    struct InMemoryHttpRequest {
        uri: String,
        method: FcpMethod,
        extra_headers: HeaderList,
        body: Vec<u8>,
        read_position: usize,
    }

    impl InMemoryHttpRequest {
        fn create(
            uri: &str,
            method: FcpMethod,
            extra_headers: HeaderList,
            body: &str,
        ) -> Box<dyn HttpRequest> {
            Box::new(Self {
                uri: uri.to_string(),
                method,
                extra_headers,
                body: body.as_bytes().to_vec(),
                read_position: 0,
            })
        }
    }

    impl FcpHttpRequest for InMemoryHttpRequest {
        fn has_body(&self) -> bool {
            !self.body.is_empty()
        }

        fn read_body(&mut self, buffer: &mut [u8]) -> Result<usize, Status> {
            let remaining = self.body.len().saturating_sub(self.read_position);
            if remaining == 0 {
                return Err(Status::new(StatusCode::OutOfRange, "end of the body"));
            }
            let count = remaining.min(buffer.len());
            let chunk = self
                .body
                .get(self.read_position..self.read_position + count)
                .ok_or_else(|| Status::new(StatusCode::Internal, "body range"))?;
            buffer
                .get_mut(..count)
                .ok_or_else(|| Status::new(StatusCode::Internal, "buffer range"))?
                .copy_from_slice(chunk);
            self.read_position += count;
            Ok(count)
        }
    }

    impl HttpRequest for InMemoryHttpRequest {
        fn uri(&self) -> &str {
            &self.uri
        }

        fn method(&self) -> FcpMethod {
            self.method
        }

        fn extra_headers(&self) -> &HeaderList {
            &self.extra_headers
        }
    }

    /// A request whose body cannot be read.
    struct ErrorHttpRequest {
        extra_headers: HeaderList,
    }

    impl FcpHttpRequest for ErrorHttpRequest {
        fn has_body(&self) -> bool {
            true
        }

        fn read_body(&mut self, _buffer: &mut [u8]) -> Result<usize, Status> {
            Err(Status::new(StatusCode::Internal, "ReadBody failed"))
        }
    }

    impl HttpRequest for ErrorHttpRequest {
        fn uri(&self) -> &str {
            "https://example.com/error"
        }

        fn method(&self) -> FcpMethod {
            FcpMethod::Post
        }

        fn extra_headers(&self) -> &HeaderList {
            &self.extra_headers
        }
    }

    /// `TestHttpRequestCallback`.
    struct TestHttpRequestCallback {
        response_started_called: bool,
        response_error_called: bool,
        response_body_called: bool,
        response_body_error_called: bool,
        response_completed_called: bool,
        status_code: i32,
        body_received: Vec<u8>,
        error_status: Status,
        response_headers: HeaderList,
        on_response_started_status: Status,
        on_response_body_status: Status,
    }

    impl TestHttpRequestCallback {
        fn new() -> Self {
            Self {
                response_started_called: false,
                response_error_called: false,
                response_body_called: false,
                response_body_error_called: false,
                response_completed_called: false,
                status_code: 0,
                body_received: Vec::new(),
                error_status: Status::ok(),
                response_headers: HeaderList::new(),
                on_response_started_status: Status::ok(),
                on_response_body_status: Status::ok(),
            }
        }
    }

    impl HttpRequestCallback for TestHttpRequestCallback {
        fn on_response_started(
            &mut self,
            _request: &dyn HttpRequest,
            response: &dyn HttpResponse,
        ) -> Status {
            self.response_started_called = true;
            self.status_code = response.code();
            self.response_headers = response.headers().clone();
            self.on_response_started_status.clone()
        }

        fn on_response_error(&mut self, _request: &dyn HttpRequest, error: &Status) {
            self.response_error_called = true;
            self.error_status = error.clone();
        }

        fn on_response_body(
            &mut self,
            _request: &dyn HttpRequest,
            _response: &dyn HttpResponse,
            data: &[u8],
        ) -> Status {
            self.response_body_called = true;
            self.body_received.extend_from_slice(data);
            self.on_response_body_status.clone()
        }

        fn on_response_body_error(
            &mut self,
            _request: &dyn HttpRequest,
            _response: &dyn HttpResponse,
            error: &Status,
        ) {
            self.response_body_error_called = true;
            self.error_status = error.clone();
        }

        fn on_response_completed(
            &mut self,
            _request: &dyn HttpRequest,
            _response: &dyn HttpResponse,
        ) {
            self.response_completed_called = true;
        }
    }

    type SharedCallback = Arc<Mutex<TestHttpRequestCallback>>;

    /// An enqueued request and its callback, as the worker thread takes them.
    type HandleAndCallback = (
        Arc<FcpHttpRequestHandle>,
        Arc<Mutex<dyn HttpRequestCallback>>,
    );

    /// A request and its callback, borrowed as `PerformRequests` takes them.
    type BorrowedHandleAndCallback<'a> = (
        &'a FcpHttpRequestHandle,
        Arc<Mutex<dyn HttpRequestCallback>>,
    );

    fn shared_callback() -> SharedCallback {
        Arc::new(Mutex::new(TestHttpRequestCallback::new()))
    }

    /// The callback as the client takes it.
    fn as_dyn(callback: &SharedCallback) -> Arc<Mutex<dyn HttpRequestCallback>> {
        Arc::clone(callback) as Arc<Mutex<dyn HttpRequestCallback>>
    }

    fn with_callback<R>(
        callback: &SharedCallback,
        f: impl FnOnce(&TestHttpRequestCallback) -> R,
    ) -> R {
        f(&lock(callback))
    }

    /// Runs the tasks of `queue` until `predicate` holds, or for 10 seconds of
    /// real time. The predicate runs between tasks, so it may lock what a task
    /// uses.
    fn run_until(queue: &TaskQueue, mut predicate: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            queue.run_until_idle();
            if predicate() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            queue.run_until_remote_task(Duration::from_millis(10));
        }
    }

    /// The main thread of the tests, which runs the UI sequence, and the network
    /// fake. It is the `TaskEnvironment` of the C++ tests.
    struct Fixture {
        queue: TaskQueue,
        factory: Arc<FakeUrlLoaderFactory>,
        histograms: SharedHistograms,
        manager: Arc<FcpHttpRequestManager>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let factory = Arc::new(FakeUrlLoaderFactory::default());
            let histograms = SharedHistograms::default();
            let manager = FcpHttpRequestManager::new(
                Arc::clone(&factory) as Arc<dyn UrlLoaderFactory>,
                queue.remote_poster(),
                Arc::new(histograms.clone()),
            );
            Self {
                queue,
                factory,
                histograms,
                manager,
            }
        }

        /// Starts `PerformRequests` on a worker thread, as the C++ test posts it to
        /// the thread pool, and waits for its status on this thread.
        fn perform_and_wait(
            &self,
            client: Arc<FcpHttpClient>,
            requests: Vec<HandleAndCallback>,
        ) -> Status {
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let borrowed: Vec<BorrowedHandleAndCallback<'_>> = requests
                    .iter()
                    .map(|(handle, callback)| (handle.as_ref(), Arc::clone(callback)))
                    .collect();
                let status = client.perform_requests(&borrowed);
                let _ = sender.send(status);
            });
            self.wait_for(&receiver)
        }

        fn wait_for<T>(&self, receiver: &mpsc::Receiver<T>) -> T {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                self.queue.run_until_idle();
                match receiver.try_recv() {
                    Ok(value) => return value,
                    Err(mpsc::TryRecvError::Disconnected) => panic!("the worker thread ended"),
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                assert!(Instant::now() < deadline, "the request did not finish");
                self.queue.run_until_remote_task(Duration::from_millis(10));
            }
        }

        fn client(&self) -> Arc<FcpHttpClient> {
            Arc::new(FcpHttpClient::new(Arc::clone(&self.manager)))
        }
    }

    #[test]
    fn perform_requests_empty() {
        let fixture = Fixture::new();
        let client = FcpHttpClient::new(Arc::clone(&fixture.manager));
        assert!(client.perform_requests(&[]).code() == StatusCode::Ok);
    }

    #[test]
    fn perform_requests_canceled_request() {
        let fixture = Fixture::new();
        let client = FcpHttpClient::new(Arc::clone(&fixture.manager));
        let handle = client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        ));
        handle.cancel();
        let callback = shared_callback();

        let status = client.perform_requests(&[(&handle, as_dyn(&callback))]);

        assert_eq!(status.code(), StatusCode::InvalidArgument);
        assert_eq!(
            status.message(),
            "HttpRequestHandle was already performed or canceled"
        );
    }

    #[test]
    fn total_sent_received_bytes_initial() {
        let fixture = Fixture::new();
        let client = FcpHttpClient::new(Arc::clone(&fixture.manager));
        let handle = client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        ));

        let bytes = handle.total_sent_received_bytes();

        assert_eq!(bytes.sent_bytes, 0);
        assert_eq!(bytes.received_bytes, 0);
    }

    #[test]
    fn total_sent_received_bytes_update() {
        let fixture = Fixture::new();
        let client = FcpHttpClient::new(Arc::clone(&fixture.manager));
        let handle = client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com",
            FcpMethod::Post,
            HeaderList::new(),
            "test data",
        ));

        handle.sent_bytes().store(128, Ordering::SeqCst);
        handle.received_bytes().store(1024, Ordering::SeqCst);

        let bytes = handle.total_sent_received_bytes();
        assert_eq!(bytes.sent_bytes, 128);
        assert_eq!(bytes.received_bytes, 1024);
    }

    #[test]
    fn perform_requests_successful_single() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let handle = Arc::new(client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com/test",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        )));
        let callback = shared_callback();
        fixture
            .factory
            .add_ok("https://example.com/test", "response payload");

        let status = fixture.perform_and_wait(
            Arc::clone(&client),
            vec![(Arc::clone(&handle), as_dyn(&callback))],
        );

        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert_eq!(callback.status_code, 200);
            assert!(callback.response_body_called);
            assert_eq!(callback.body_received, b"response payload".to_vec());
            assert!(callback.response_completed_called);
        });
        fixture.histograms.expect_unique_sample(
            FCP_HTTP_CLIENT_HTTP_RESPONSE_CODE_HISTOGRAM,
            200,
            1,
        );
        fixture.histograms.expect_unique_sample(
            FCP_HTTP_CLIENT_NET_ERROR_HISTOGRAM,
            -i64::from(OK),
            1,
        );
        fixture
            .histograms
            .expect_total_count(FCP_HTTP_CLIENT_REQUEST_DURATION_HISTOGRAM, 1);
        fixture
            .histograms
            .expect_unique_sample(FCP_HTTP_CLIENT_BATCH_SIZE_HISTOGRAM, 1, 1);
        fixture
            .histograms
            .expect_total_count(FCP_HTTP_CLIENT_BYTES_RECEIVED_HISTOGRAM, 1);
        fixture
            .histograms
            .expect_total_count(FCP_HTTP_CLIENT_BYTES_SENT_HISTOGRAM, 1);
        fixture
            .histograms
            .expect_unique_sample(FCP_HTTP_CLIENT_RUNNER_COUNT_HISTOGRAM, 1, 1);
    }

    #[test]
    fn perform_requests_successful_batch() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let handle1 = Arc::new(client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com/req1",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        )));
        let handle2 = Arc::new(client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com/req2",
            FcpMethod::Post,
            HeaderList::new(),
            "post data",
        )));
        let callback1 = shared_callback();
        let callback2 = shared_callback();
        fixture.factory.add_ok("https://example.com/req1", "resp1");
        fixture.factory.add_ok("https://example.com/req2", "resp2");

        let status = fixture.perform_and_wait(
            Arc::clone(&client),
            vec![
                (Arc::clone(&handle1), as_dyn(&callback1)),
                (Arc::clone(&handle2), as_dyn(&callback2)),
            ],
        );

        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback1, |callback| {
            assert!(callback.response_completed_called);
            assert_eq!(callback.body_received, b"resp1".to_vec());
        });
        with_callback(&callback2, |callback| {
            assert!(callback.response_completed_called);
            assert_eq!(callback.body_received, b"resp2".to_vec());
        });
        fixture
            .histograms
            .expect_unique_sample(FCP_HTTP_CLIENT_BATCH_SIZE_HISTOGRAM, 2, 1);
        fixture
            .histograms
            .expect_total_count(FCP_HTTP_CLIENT_RUNNER_COUNT_HISTOGRAM, 2);
    }

    /// Regression test for the `DETACH_FROM_SEQUENCE()` of the C++ handle: the
    /// handle is created off the UI sequence, but its response is set on it. The
    /// other tests enqueue on the main thread, which hides this.
    #[test]
    fn enqueue_off_ui_sequence_then_respond_on_ui_sequence() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let callback = shared_callback();
        fixture
            .factory
            .add_ok("https://example.com/off-sequence", "off sequence payload");

        // The handle is enqueued and performed on a worker thread, and dropped
        // there before the result is returned, as FCP does.
        let (sender, receiver) = mpsc::channel();
        let worker_client = Arc::clone(&client);
        let worker_callback = as_dyn(&callback);
        std::thread::spawn(move || {
            let handle = worker_client.enqueue_request(InMemoryHttpRequest::create(
                "https://example.com/off-sequence",
                FcpMethod::Get,
                HeaderList::new(),
                "",
            ));
            let status = worker_client.perform_requests(&[(&handle, worker_callback)]);
            drop(handle);
            let _ = sender.send(status);
        });
        let status = fixture.wait_for(&receiver);

        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert_eq!(callback.status_code, 200);
            assert!(callback.response_body_called);
            assert_eq!(callback.body_received, b"off sequence payload".to_vec());
            assert!(callback.response_completed_called);
        });
    }

    #[test]
    fn perform_requests_net_error() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let handle = Arc::new(client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com/failed",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        )));
        let callback = shared_callback();
        fixture.factory.add_response(
            "https://example.com/failed",
            head_with(None),
            b"",
            ERR_FAILED,
        );

        let status = fixture.perform_and_wait(
            Arc::clone(&client),
            vec![(Arc::clone(&handle), as_dyn(&callback))],
        );

        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback, |callback| {
            assert!(callback.response_error_called);
        });
        fixture.histograms.expect_unique_sample(
            FCP_HTTP_CLIENT_NET_ERROR_HISTOGRAM,
            -i64::from(ERR_FAILED),
            1,
        );
    }

    #[test]
    fn perform_requests_read_body_error() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let handle = Arc::new(client.enqueue_request(Box::new(ErrorHttpRequest {
            extra_headers: HeaderList::new(),
        })));
        let callback = shared_callback();

        let status = fixture.perform_and_wait(
            Arc::clone(&client),
            vec![(Arc::clone(&handle), as_dyn(&callback))],
        );

        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback, |callback| {
            assert!(callback.response_error_called);
            assert_eq!(callback.error_status.code(), StatusCode::Internal);
            assert_eq!(callback.error_status.message(), "ReadBody failed");
        });
    }

    #[test]
    fn perform_requests_cancel_via_handle() {
        let fixture = Fixture::new();
        let client = fixture.client();
        let handle = Arc::new(client.enqueue_request(InMemoryHttpRequest::create(
            "https://example.com/pending",
            FcpMethod::Get,
            HeaderList::new(),
            "",
        )));
        let callback = shared_callback();

        let (sender, receiver) = mpsc::channel();
        let worker_client = Arc::clone(&client);
        let worker_handle = Arc::clone(&handle);
        let worker_callback = as_dyn(&callback);
        std::thread::spawn(move || {
            let status = worker_client.perform_requests(&[(&worker_handle, worker_callback)]);
            let _ = sender.send(status);
        });

        // Wait until the request is started and pending at the network.
        let factory = Arc::clone(&fixture.factory);
        assert!(run_until(&fixture.queue, || factory.num_pending() == 1));

        handle.cancel();

        let status = fixture.wait_for(&receiver);
        assert!(status.code() == StatusCode::Ok);
        with_callback(&callback, |callback| {
            assert!(callback.response_error_called);
            assert_eq!(callback.error_status.code(), StatusCode::Cancelled);
        });
    }

    /// Runs one runner directly, on this thread, as the C++ runner tests do.
    struct RunnerFixture {
        queue: TaskQueue,
        factory: FakeUrlLoaderFactory,
        histograms: SharedHistograms,
    }

    impl RunnerFixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                factory: FakeUrlLoaderFactory::default(),
                histograms: SharedHistograms::default(),
            }
        }

        /// `FcpHttpRequestRunner(&factory, &handle, upload_body, &callback)`,
        /// with `on_complete` set to set `complete_called`.
        fn start(
            &self,
            handle: &FcpHttpRequestHandle,
            upload_body: &str,
            callback: &SharedCallback,
        ) -> (Arc<Mutex<FcpHttpRequestRunner>>, Arc<AtomicBool>) {
            let runner = FcpHttpRequestRunner::start(
                &self.factory,
                &handle.state,
                upload_body.as_bytes().to_vec(),
                as_dyn(callback),
                Arc::new(self.histograms.clone()),
                self.queue.remote_poster(),
            );
            let complete_called = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&complete_called);
            FcpHttpRequestRunner::set_on_complete_callback(
                &runner,
                Box::new(move || flag.store(true, Ordering::SeqCst)),
            );
            (runner, complete_called)
        }

        fn handle(
            &self,
            url: &str,
            method: FcpMethod,
            headers: &[(&str, &str)],
            body: &str,
        ) -> FcpHttpRequestHandle {
            FcpHttpRequestHandle::new(
                None,
                1,
                InMemoryHttpRequest::create(url, method, header_list(headers), body),
            )
        }
    }

    #[test]
    fn runner_successful_get_request() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/test", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, complete_called) = fixture.start(&handle, "", &callback);
        fixture
            .factory
            .add_ok("https://example.com/test", "Hello World");
        assert!(run_until(&fixture.queue, || complete_called.load(Ordering::SeqCst)));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert_eq!(callback.status_code, 200);
            assert!(callback.response_body_called);
            assert_eq!(callback.body_received, b"Hello World".to_vec());
            assert!(callback.response_completed_called);
        });
        assert!(complete_called.load(Ordering::SeqCst));
        let bytes = handle.total_sent_received_bytes();
        assert_eq!(bytes.sent_bytes, 0);
        assert_eq!(bytes.received_bytes, 11);
        drop(runner);
    }

    #[test]
    fn runner_successful_post_request_with_upload_body() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle(
            "https://example.com/post",
            FcpMethod::Post,
            &[("Content-Type", "text/plain")],
            "upload payload",
        );
        let callback = shared_callback();

        let (runner, complete_called) = fixture.start(&handle, "upload payload", &callback);
        fixture.factory.add_ok("https://example.com/post", "ok");
        assert!(run_until(&fixture.queue, || complete_called.load(Ordering::SeqCst)));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert!(callback.response_body_called);
            assert_eq!(callback.body_received, b"ok".to_vec());
            assert!(callback.response_completed_called);
        });
        assert!(complete_called.load(Ordering::SeqCst));
        assert_eq!(handle.total_sent_received_bytes().received_bytes, 2);
        drop(runner);
    }

    #[test]
    fn runner_http_error_404_response() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/404", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);
        fixture
            .factory
            .add_with_code("https://example.com/404", "Not Found", 404);
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_completed_called
        }));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert_eq!(callback.status_code, 404);
            assert!(callback.response_body_called);
            assert_eq!(callback.body_received, b"Not Found".to_vec());
            assert!(callback.response_completed_called);
        });
        drop(runner);
    }

    #[test]
    fn runner_network_error_before_response_started() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/err", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);
        fixture.factory.add_response(
            "https://example.com/err",
            head_with(None),
            b"",
            ERR_CONNECTION_REFUSED,
        );
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_error_called
        }));

        with_callback(&callback, |callback| {
            assert!(!callback.response_started_called);
            assert!(callback.response_error_called);
            assert_eq!(callback.error_status.code(), StatusCode::Unavailable);
        });
        drop(runner);
    }

    #[test]
    fn runner_network_error_during_response_body() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/stream-err", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);
        // The loader reports a response head, then fails.
        let sink = fixture.factory.pending_sink(0);
        sink.send(LoaderEvent::ResponseStarted {
            final_url: url_parse_s1::gurl("https://example.com/stream-err"),
            head: head_with(Some(headers_from_text("HTTP/1.1 200 OK\r\n\r\n"))),
        });
        sink.send(LoaderEvent::Complete {
            success: false,
            net_error: ERR_FAILED,
        });
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_body_error_called
        }));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert!(callback.response_body_error_called);
            assert_eq!(callback.error_status.code(), StatusCode::Internal);
        });
        drop(runner);
    }

    #[test]
    fn runner_on_response_started_returns_error() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/test", FcpMethod::Get, &[], "");
        let callback = shared_callback();
        lock(&callback).on_response_started_status =
            Status::new(StatusCode::Internal, "error in started");

        let (runner, complete_called) = fixture.start(&handle, "", &callback);
        fixture.factory.add_ok("https://example.com/test", "hello");
        assert!(run_until(&fixture.queue, || complete_called.load(Ordering::SeqCst)));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert!(!callback.response_body_called);
            assert!(!callback.response_error_called);
            assert!(!callback.response_body_error_called);
            assert!(!callback.response_completed_called);
        });
        assert!(complete_called.load(Ordering::SeqCst));
        drop(runner);
    }

    #[test]
    fn runner_on_response_body_returns_error() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/test", FcpMethod::Get, &[], "");
        let callback = shared_callback();
        lock(&callback).on_response_body_status =
            Status::new(StatusCode::Internal, "error in body");

        let (runner, complete_called) = fixture.start(&handle, "", &callback);
        fixture.factory.add_ok("https://example.com/test", "hello");
        assert!(run_until(&fixture.queue, || complete_called.load(Ordering::SeqCst)));

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert!(callback.response_body_called);
            assert!(!callback.response_error_called);
            assert!(!callback.response_body_error_called);
            assert!(!callback.response_completed_called);
        });
        assert!(complete_called.load(Ordering::SeqCst));
        drop(runner);
    }

    #[test]
    fn runner_cancel_before_response_started() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/test", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, complete_called) = fixture.start(&handle, "", &callback);
        FcpHttpRequestRunner::cancel(&runner);

        with_callback(&callback, |callback| {
            assert!(!callback.response_started_called);
            assert!(callback.response_error_called);
            assert!(!callback.response_body_called);
            assert!(!callback.response_body_error_called);
            assert!(!callback.response_completed_called);
            assert_eq!(callback.error_status.code(), StatusCode::Cancelled);
        });
        assert!(complete_called.load(Ordering::SeqCst));
    }

    #[test]
    fn runner_cancel_after_response_started() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/pending", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, complete_called) = fixture.start(&handle, "", &callback);
        fixture
            .factory
            .pending_sink(0)
            .send(LoaderEvent::ResponseStarted {
                final_url: url_parse_s1::gurl("https://example.com/pending"),
                head: head_with(Some(headers_from_text("HTTP/1.1 200 OK\r\n\r\n"))),
            });
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_started_called
        }));

        // At this point response started has been called. Now cancel.
        FcpHttpRequestRunner::cancel(&runner);

        with_callback(&callback, |callback| {
            assert!(callback.response_started_called);
            assert!(!callback.response_error_called);
            assert!(!callback.response_body_called);
            assert!(callback.response_body_error_called);
            assert!(!callback.response_completed_called);
            assert_eq!(callback.error_status.code(), StatusCode::Cancelled);
        });
        assert!(complete_called.load(Ordering::SeqCst));
    }

    #[test]
    fn runner_explicit_accept_encoding_header() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle(
            "https://example.com/accept",
            FcpMethod::Get,
            &[("Accept-Encoding", "gzip")],
            "",
        );
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);

        assert_eq!(fixture.factory.num_pending(), 1);
        // `devtools_accepted_stream_types` is set, and empty.
        assert_eq!(fixture.factory.pending_accepted_stream_types(0), Some(0));

        fixture.factory.add_response(
            "https://example.com/accept",
            head_with(Some(raw_headers_from_lines(
                "HTTP/1.1 200 OK\n\
                 Content-Encoding: gzip\n\
                 Content-Length: 5\n\
                 Transfer-Encoding: chunked\n\
                 X-Custom-Header: test\n\n",
            ))),
            b"hello",
            OK,
        );
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_completed_called
        }));

        with_callback(&callback, |callback| {
            assert_eq!(
                callback.response_headers,
                header_list(&[
                    ("Content-Encoding", "gzip"),
                    ("Content-Length", "5"),
                    ("X-Custom-Header", "test"),
                ])
            );
        });
        drop(runner);
    }

    #[test]
    fn runner_sends_the_fcp_request_settings() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/settings", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);

        let started = lock(&fixture.factory.state).started.clone();
        assert_eq!(1, started.len());
        let spec = &started[0];
        assert_eq!(RequestMode::kNoCors, spec.mode);
        assert_eq!(RedirectMode::kFollow, spec.redirect_mode);
        assert_eq!(CredentialsMode::kOmit, spec.credentials_mode);
        assert_eq!(LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE, spec.load_flags);
        assert!(spec.allow_http_error_results);
        assert_eq!(
            None,
            spec.devtools_accepted_stream_types.as_ref().map(Vec::len)
        );
        assert_eq!(
            define_network_traffic_annotation(
                StringLiteralToHash::new("private_insights_fcp_http"),
                "",
            ),
            spec.traffic_annotation
        );
        drop(runner);
    }

    #[test]
    fn runner_implicit_accept_encoding_header_strips_headers() {
        let fixture = RunnerFixture::new();
        let handle = fixture.handle("https://example.com/no-accept", FcpMethod::Get, &[], "");
        let callback = shared_callback();

        let (runner, _complete_called) = fixture.start(&handle, "", &callback);
        fixture.factory.add_response(
            "https://example.com/no-accept",
            head_with(Some(raw_headers_from_lines(
                "HTTP/1.1 200 OK\n\
                 Content-Encoding: gzip\n\
                 Content-Length: 5\n\
                 Transfer-Encoding: chunked\n\
                 X-Custom-Header: test\n\n",
            ))),
            b"hello",
            OK,
        );
        assert!(run_until(&fixture.queue, || {
            lock(&callback).response_completed_called
        }));

        with_callback(&callback, |callback| {
            assert_eq!(
                callback.response_headers,
                header_list(&[("X-Custom-Header", "test")])
            );
        });
        drop(runner);
    }
}
