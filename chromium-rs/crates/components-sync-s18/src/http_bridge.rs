// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/net/http_bridge.h` and `http_bridge.cc`.
//!
//! [`HttpBridge`] makes one synchronous HTTP POST for the sync engine. The
//! request is sent on the network thread, which runs the queue behind the
//! [`RemotePoster`] given to the bridge, and the calling thread blocks until
//! the request completes, is aborted or times out.
//!
//! The C++ pieces that no crate of this port provides are traits here, and the
//! tests supply fakes for them:
//!
//! - [`SharedURLLoaderFactory`] and [`PendingSharedURLLoaderFactory`]: the
//!   network service factory, with the clone and the loader creation that the
//!   bridge makes.
//! - `SimpleUrlLoader`: `network::SimpleURLLoader`, with the calls that the
//!   bridge makes.
//! - `GzipCodec`: `compression::GzipCompress`.
//! - `UmaSink`: the `UMA_HISTOGRAM` macros.
//!
//! The `DelayTimer` of the C++ is a [`DelayTimer`] thread that posts the timeout
//! to the network thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use chromium_base::task::RemotePoster;
use components_safe_browsing_s4::variations_http_headers::{InIncognito, SignedIn};
use components_sync_s4::engine::net::http_post_provider::HttpPostProvider;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_FAILED, ERR_TIMED_OUT, OK};
use net_http_s1::http_request_headers::{HttpRequestHeaders, USER_AGENT};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

/// `kMaxHttpRequestTime`. A request that makes no progress for this long is
/// cancelled and treated as a transient failure.
pub const MAX_HTTP_REQUEST_TIME: Duration = Duration::from_secs(5 * 60);

/// The annotation of `net::DefineNetworkTrafficAnnotation("sync_http_bridge")`.
pub const SYNC_HTTP_BRIDGE_ANNOTATION: &str = "sync_http_bridge";

/// `network::SimpleURLLoader`, with the calls that the bridge makes. It is used
/// only on the network thread.
pub trait SimpleUrlLoader: Send {
    /// `AttachStringForUpload`.
    fn attach_string_for_upload(&mut self, data: Vec<u8>, content_type: &str);

    /// `SetAllowHttpErrorResults`: HTTP error statuses are results, not errors.
    fn set_allow_http_error_results(&mut self, allow: bool);

    /// `SetOnUploadProgressCallback`. The callback runs on the network thread.
    fn set_on_upload_progress_callback(&mut self, callback: Box<dyn Fn(u64, u64) + Send + Sync>);

    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`. Calls `on_complete`
    /// once, on the network thread, with the body. The body is `None` if the
    /// request got no body. The loader keeps running until it calls back, and
    /// it never calls back from inside this method, since the caller holds the
    /// fetch lock.
    fn download_to_string_of_unbounded_size_until_crash_and_die(
        &mut self,
        factory: &dyn SharedURLLoaderFactory,
        on_complete: Box<dyn FnOnce(Option<Vec<u8>>) + Send>,
    );

    /// `ResponseInfo()->headers`, if the response head arrived with headers.
    fn response_headers(&self) -> Option<Arc<HttpResponseHeaders>>;

    /// `NetError()`.
    fn net_error(&self) -> i32;

    /// `GetFinalURL()`.
    fn final_url(&self) -> GURL;
}

/// `network::SharedURLLoaderFactory`, with the calls that the bridge makes.
pub trait SharedURLLoaderFactory: Send {
    /// `Clone()`: a pending factory that can be turned into a factory on any
    /// thread.
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory>;

    /// `CreateSimpleURLLoaderWithVariationsHeader`. The variations header is
    /// added to the request. The C++ function takes no factory, so the trait
    /// offers it here, where the loader factory that the bridge holds is.
    fn create_simple_url_loader_with_variations_header(
        &self,
        request: ResourceRequest,
        in_incognito: InIncognito,
        signed_in: SignedIn,
        annotation: &str,
    ) -> Box<dyn SimpleUrlLoader>;
}

/// `network::PendingSharedURLLoaderFactory`.
pub trait PendingSharedURLLoaderFactory: Send {
    /// `SharedURLLoaderFactory::Create`: makes the factory from this pending one.
    fn create_factory(self: Box<Self>) -> Box<dyn SharedURLLoaderFactory>;
}

/// `compression::GzipCompress`.
pub trait GzipCodec: Send + Sync {
    /// The gzip stream of `input`. `None` if compression fails.
    fn gzip_compress(&self, input: &[u8]) -> Option<Vec<u8>>;
}

/// The `UMA_HISTOGRAM` macros that the bridge uses.
pub trait UmaSink: Send + Sync {
    /// `UMA_HISTOGRAM_BOOLEAN`.
    fn record_boolean(&self, name: &str, value: bool);

    /// `UmaHistogramSparse`.
    fn record_sparse(&self, name: &str, value: i32);
}

/// The services of the bridges that one factory makes.
pub struct HttpBridgeEnv {
    /// Compresses the request body.
    pub gzip: Arc<dyn GzipCodec>,
    /// Receives `Sync.URLFetchTimedOut` and `Sync.URLFetchResponse`.
    pub uma: Arc<dyn UmaSink>,
}

/// The state of one fetch, guarded by `fetch_state_lock_` in C++.
struct FetchState {
    /// The loader, used only on the network thread.
    url_loader: Option<Box<dyn SimpleUrlLoader>>,
    /// Set when the request is aborted.
    aborted: bool,
    /// Set when the request completed, with or without a response.
    request_completed: bool,
    request_succeeded: bool,
    http_status_code: i32,
    net_error_code: i32,
    response_content: Vec<u8>,
    response_headers: Option<Arc<HttpResponseHeaders>>,
    /// The timeout of the request. Reset on upload progress.
    timer: Option<DelayTimer>,
    /// The factory that makes the loader. It is kept alive until the request ends.
    url_loader_factory: Option<Box<dyn SharedURLLoaderFactory>>,
}

impl Default for FetchState {
    fn default() -> Self {
        FetchState {
            url_loader: None,
            aborted: false,
            request_completed: false,
            request_succeeded: false,
            http_status_code: -1,
            net_error_code: -1,
            response_content: Vec::new(),
            response_headers: None,
            timer: None,
            url_loader_factory: None,
        }
    }
}

/// `base::WaitableEvent` with `AUTOMATIC` reset. A signal stays until a wait
/// consumes it.
#[derive(Default)]
struct Event {
    signaled: Mutex<bool>,
    changed: Condvar,
}

impl Event {
    fn signal(&self) {
        *lock(&self.signaled) = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut signaled = lock(&self.signaled);
        while !*signaled {
            signaled = self
                .changed
                .wait(signaled)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *signaled = false;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The state that the sync thread and the network thread share.
struct Shared {
    env: Arc<HttpBridgeEnv>,
    /// `network_task_runner_`: where the network work runs.
    network: RemotePoster,
    /// `pending_url_loader_factory_`, taken on the network thread.
    pending: Mutex<Option<Box<dyn PendingSharedURLLoaderFactory>>>,
    /// `http_post_completed_`.
    completed: Event,
    fetch_state: Mutex<FetchState>,
}

impl Shared {
    fn fetch(&self) -> MutexGuard<'_, FetchState> {
        lock(&self.fetch_state)
    }
}

/// The request that the network thread sends. It is a copy of the settings of
/// the bridge, taken when the sync thread starts the post.
struct Request {
    url: GURL,
    user_agent: String,
    content_type: String,
    request_content: Vec<u8>,
    extra_headers: HttpRequestHeaders,
}

/// `base::DelayTimer` on the network thread. It posts `on_timed_out` to the
/// network thread once it has been idle for its delay. Dropping it stops it.
struct DelayTimer {
    control: Arc<(Mutex<TimerState>, Condvar)>,
}

struct TimerState {
    deadline: Instant,
    stopped: bool,
}

impl DelayTimer {
    /// Starts the timer. `None` if the thread could not be started; the request
    /// then has no timeout.
    fn start(network: RemotePoster, shared: Weak<Shared>, delay: Duration) -> Option<Self> {
        let control = Arc::new((
            Mutex::new(TimerState {
                deadline: Instant::now() + delay,
                stopped: false,
            }),
            Condvar::new(),
        ));
        let thread_control = Arc::clone(&control);
        thread::Builder::new()
            .name("sync-http-bridge-timer".to_string())
            .spawn(move || run_delay_timer(&thread_control, &network, &shared))
            .ok()
            .map(|_| DelayTimer { control })
    }

    /// `Reset()`: the timer fires `MAX_HTTP_REQUEST_TIME` from now.
    fn reset(&self) {
        let (state, changed) = &*self.control;
        lock(state).deadline = Instant::now() + MAX_HTTP_REQUEST_TIME;
        changed.notify_all();
    }
}

fn run_delay_timer(
    control: &(Mutex<TimerState>, Condvar),
    network: &RemotePoster,
    shared: &Weak<Shared>,
) {
    let (state, changed) = control;
    let mut timer = lock(state);
    loop {
        if timer.stopped {
            return;
        }
        let now = Instant::now();
        if now >= timer.deadline {
            break;
        }
        let left = timer.deadline - now;
        timer = changed
            .wait_timeout(timer, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    drop(timer);
    let shared = shared.clone();
    network.post(move || {
        if let Some(shared) = shared.upgrade() {
            on_url_load_timed_out(&shared);
        }
    });
}

impl Drop for DelayTimer {
    fn drop(&mut self) {
        let (state, changed) = &*self.control;
        lock(state).stopped = true;
        changed.notify_all();
    }
}

/// `HttpBridge`: sends one POST for the sync engine, and blocks the caller until
/// it completes. Use one bridge for one request.
pub struct HttpBridge {
    user_agent: String,
    shared: Arc<Shared>,
    /// `url_for_request_`.
    url_for_request: GURL,
    /// `content_type_`.
    content_type: String,
    /// `request_content_`.
    request_content: Vec<u8>,
    /// `extra_headers_`.
    extra_headers: HttpRequestHeaders,
    /// The response content, copied after the request completes.
    response_content: Vec<u8>,
    /// The response headers, copied after the request completes.
    response_headers: Option<Arc<HttpResponseHeaders>>,
}

impl HttpBridge {
    /// `HttpBridge(user_agent, network_task_runner, pending_url_loader_factory)`.
    /// `pending` is `None` when the C++ test passes a null factory.
    pub fn new(
        user_agent: &str,
        env: Arc<HttpBridgeEnv>,
        network: RemotePoster,
        pending: Option<Box<dyn PendingSharedURLLoaderFactory>>,
    ) -> Self {
        HttpBridge {
            user_agent: user_agent.to_string(),
            shared: Arc::new(Shared {
                env,
                network,
                pending: Mutex::new(pending),
                completed: Event::default(),
                fetch_state: Mutex::new(FetchState::default()),
            }),
            url_for_request: GURL::default(),
            content_type: String::new(),
            request_content: Vec::new(),
            extra_headers: HttpRequestHeaders::new(),
            response_content: Vec::new(),
            response_headers: None,
        }
    }

    /// A handle that other threads can use to abort the request, or to deliver
    /// the completion of the request. It is the C++ `Abort` and
    /// `OnURLLoadComplete` that a task posts to the network thread.
    pub fn handle(&self) -> HttpBridgeHandle {
        HttpBridgeHandle {
            shared: Arc::clone(&self.shared),
        }
    }
}

/// A handle to the state of an [`HttpBridge`], for other threads.
#[derive(Clone)]
pub struct HttpBridgeHandle {
    shared: Arc<Shared>,
}

impl HttpBridgeHandle {
    /// `Abort()`. Unblocks the caller of `make_synchronous_post`.
    pub fn abort(&self) {
        abort(&self.shared);
    }

    /// `OnURLLoadComplete(response_body)`. Called on the network thread.
    pub fn on_url_load_complete(&self, response_body: Option<Vec<u8>>) {
        on_url_load_complete(&self.shared, response_body);
    }

    /// `OnURLLoadUploadProgress(position, total)`. Called on the network thread.
    pub fn on_url_load_upload_progress(&self, _position: u64, _total: u64) {
        on_url_load_upload_progress(&self.shared);
    }
}

impl HttpPostProvider for HttpBridge {
    /// `SetExtraRequestHeaders`. C++ DCHECKs that it is called once.
    fn set_extra_request_headers(&mut self, headers: &HttpRequestHeaders) {
        debug_assert!(
            self.extra_headers.is_empty(),
            "HttpBridge::SetExtraRequestHeaders called twice."
        );
        self.extra_headers = copy_headers(headers);
    }

    /// `SetURL`. C++ DCHECKs that it is called once.
    fn set_url(&mut self, url: &GURL) {
        debug_assert!(
            !self.is_request_completed(),
            "HttpBridge::SetURL after the request completed."
        );
        debug_assert!(
            self.url_for_request.is_empty(),
            "HttpBridge::SetURL called more than once?!"
        );
        self.url_for_request = url.clone();
    }

    /// `SetPostPayload`. An empty payload is sent as a single space, because
    /// URLFetcher requires non-empty content for POSTs.
    fn set_post_payload(&mut self, content_type: &str, content: &[u8]) {
        debug_assert!(
            !self.is_request_completed(),
            "HttpBridge::SetPostPayload after the request completed."
        );
        debug_assert!(self.content_type.is_empty(), "Bridge payload already set.");
        self.content_type = content_type.to_string();
        self.request_content = if content.is_empty() {
            b" ".to_vec()
        } else {
            content.to_vec()
        };
    }

    /// `MakeSynchronousPost`. Returns false if the request could not be posted
    /// to the network thread, and when the request failed.
    fn make_synchronous_post(
        &mut self,
        net_error_code: &mut i32,
        http_status_code: &mut i32,
    ) -> bool {
        debug_assert!(
            !self.is_request_completed(),
            "HttpBridge::MakeSynchronousPost called after the request completed."
        );
        debug_assert!(self.url_for_request.is_valid(), "Invalid URL for request");
        debug_assert!(!self.content_type.is_empty(), "Payload not set");

        let request = Request {
            url: self.url_for_request.clone(),
            user_agent: self.user_agent.clone(),
            content_type: self.content_type.clone(),
            request_content: self.request_content.clone(),
            extra_headers: copy_headers(&self.extra_headers),
        };
        let shared = Arc::clone(&self.shared);
        let posted = self
            .shared
            .network
            .post(move || call_make_asynchronous_post(&shared, request));
        if !posted {
            // This usually happens when we're in a unit test.
            return false;
        }

        // Block until the network request completes or is aborted.
        self.shared.completed.wait();

        let state = self.shared.fetch();
        debug_assert!(state.request_completed || state.aborted);
        *net_error_code = state.net_error_code;
        *http_status_code = state.http_status_code;
        self.response_content = state.response_content.clone();
        self.response_headers = state.response_headers.clone();
        state.request_succeeded
    }

    /// `GetResponseContentLength`.
    fn get_response_content_length(&self) -> usize {
        self.response_content.len()
    }

    /// `GetResponseContent`. The bytes are not null terminated.
    fn get_response_content(&self) -> &[u8] {
        &self.response_content
    }

    /// `GetResponseHeaderValue`: the first value of the header, or the empty
    /// string if it is absent. The trait returns `String`, so a value that is
    /// not UTF-8 is converted with replacement characters.
    fn get_response_header_value(&self, name: &str) -> String {
        let Some(headers) = &self.response_headers else {
            return String::new();
        };
        headers
            .enumerate_header(None, name.as_bytes())
            .map(|value| String::from_utf8_lossy(value).into_owned())
            .unwrap_or_default()
    }

    /// `Abort`. Safe from any thread.
    fn abort(&self) {
        abort(&self.shared);
    }
}

impl HttpBridge {
    fn is_request_completed(&self) -> bool {
        self.shared.fetch().request_completed
    }
}

impl Drop for HttpBridge {
    /// The C++ destructor DCHECKs that the network resources were released
    /// before the bridge was destroyed.
    fn drop(&mut self) {
        let state = self.shared.fetch();
        debug_assert!(state.url_loader.is_none());
        debug_assert!(state.timer.is_none());
        debug_assert!(state.url_loader_factory.is_none());
    }
}

/// `HttpBridgeFactory`: makes one [`HttpBridge`] per request.
pub struct HttpBridgeFactory {
    /// The user agent to use in all requests.
    user_agent: String,
    env: Arc<HttpBridgeEnv>,
    network: RemotePoster,
    /// The URL loader factory used for making all requests. `None` if the
    /// factory was made with a null pending factory.
    url_loader_factory: Option<Box<dyn SharedURLLoaderFactory>>,
}

impl HttpBridgeFactory {
    /// `HttpBridgeFactory(user_agent, pending_url_loader_factory)`.
    pub fn new(
        user_agent: &str,
        env: Arc<HttpBridgeEnv>,
        network: RemotePoster,
        pending_url_loader_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>,
    ) -> Self {
        HttpBridgeFactory {
            user_agent: user_agent.to_string(),
            env,
            network,
            url_loader_factory: pending_url_loader_factory.map(|pending| pending.create_factory()),
        }
    }

    /// `Create()`. C++ DCHECKs that the loader factory is set.
    pub fn create(&self) -> HttpBridge {
        debug_assert!(self.url_loader_factory.is_some());
        let pending = self
            .url_loader_factory
            .as_ref()
            .map(|factory| factory.clone_pending());
        HttpBridge::new(
            &self.user_agent,
            Arc::clone(&self.env),
            self.network.clone(),
            pending,
        )
    }
}

/// `HttpBridge::CallMakeAsynchronousPost`: runs on the network thread.
fn call_make_asynchronous_post(shared: &Arc<Shared>, request: Request) {
    make_asynchronous_post(shared, request);
}

/// `HttpBridge::MakeAsynchronousPost`, on the network thread.
fn make_asynchronous_post(shared: &Arc<Shared>, request: Request) {
    let mut state = shared.fetch();
    debug_assert!(!state.request_completed);
    if state.aborted {
        return;
    }

    // Start the timer on the network thread, which is where the progress is
    // made.
    debug_assert!(state.timer.is_none());
    state.timer = DelayTimer::start(
        shared.network.clone(),
        Arc::downgrade(shared),
        MAX_HTTP_REQUEST_TIME,
    );

    let pending = lock(&shared.pending).take();
    let Some(pending) = pending else {
        // Without a factory the request cannot be sent, so it fails.
        finish_without_response(shared, &mut state, ERR_FAILED);
        return;
    };
    let factory = pending.create_factory();

    let mut resource_request = ResourceRequest {
        url: request.url,
        method: b"POST".to_vec(),
        load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
        credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
        ..ResourceRequest::default()
    };
    resource_request.headers.merge_from(&request.extra_headers);
    resource_request
        .headers
        .set_header(b"Content-Encoding", b"gzip");
    resource_request
        .headers
        .set_header(USER_AGENT, request.user_agent.as_bytes());

    // Sync is never active in Incognito/OTR profiles.
    let mut url_loader = factory.create_simple_url_loader_with_variations_header(
        resource_request,
        InIncognito::No,
        SignedIn::Yes,
        SYNC_HTTP_BRIDGE_ANNOTATION,
    );

    let request_to_send = shared
        .env
        .gzip
        .gzip_compress(&request.request_content)
        .unwrap_or_default();
    url_loader.attach_string_for_upload(request_to_send, &request.content_type);

    // Sync relies on HTTP errors being detectable (and distinct from
    // net/connection errors).
    url_loader.set_allow_http_error_results(true);

    // The loader keeps its callbacks, so they hold the bridge weakly.
    let progress_shared = Arc::downgrade(shared);
    url_loader.set_on_upload_progress_callback(Box::new(move |_position: u64, _total: u64| {
        if let Some(shared) = progress_shared.upgrade() {
            on_url_load_upload_progress(&shared);
        }
    }));
    let complete_shared = Arc::downgrade(shared);
    url_loader.download_to_string_of_unbounded_size_until_crash_and_die(
        factory.as_ref(),
        Box::new(move |response_body| {
            if let Some(shared) = complete_shared.upgrade() {
                on_url_load_complete(&shared, response_body);
            }
        }),
    );

    state.url_loader_factory = Some(factory);
    state.url_loader = Some(url_loader);
}

/// Completes the request with `net_error` and no response, while the lock is
/// held. Used when the request cannot be sent at all.
fn finish_without_response(shared: &Shared, state: &mut FetchState, net_error: i32) {
    state.timer = None;
    state.request_completed = true;
    state.request_succeeded = false;
    state.http_status_code = -1;
    state.net_error_code = net_error;
    state.url_loader = None;
    state.url_loader_factory = None;
    shared.completed.signal();
}

/// A copy of `headers`.
fn copy_headers(headers: &HttpRequestHeaders) -> HttpRequestHeaders {
    let mut copy = HttpRequestHeaders::new();
    copy.merge_from(headers);
    copy
}

/// `HttpBridge::Abort`. Safe from any thread.
fn abort(shared: &Arc<Shared>) {
    let mut state = shared.fetch();
    debug_assert!(!state.aborted);
    if state.aborted || state.request_completed {
        return;
    }
    state.aborted = true;

    // Schedule the deletion of the network resources on the network thread.
    // If the queue is gone, the closure is dropped here instead.
    let url_loader = state.url_loader.take();
    let timer = state.timer.take();
    let url_loader_factory = state.url_loader_factory.take();
    shared.network.post(move || {
        drop(url_loader);
        drop(timer);
        drop(url_loader_factory);
    });

    state.net_error_code = ERR_ABORTED;
    shared.completed.signal();
}

/// `HttpBridge::OnURLLoadComplete`, on the network thread.
fn on_url_load_complete(shared: &Arc<Shared>, response_body: Option<Vec<u8>>) {
    let mut state = shared.fetch();

    // If the fetch completes after Abort(), Abort has already reported the
    // result, so no extra work is needed.
    if state.aborted {
        return;
    }
    let (http_status_code, net_error_code, response_headers) = {
        let Some(url_loader) = state.url_loader.as_ref() else {
            return;
        };
        let response_headers = url_loader.response_headers();
        let http_status_code = response_headers
            .as_ref()
            .map_or(-1, |headers| headers.response_code());
        (http_status_code, url_loader.net_error(), response_headers)
    };
    state.response_headers = response_headers;

    on_url_load_complete_internal(
        shared,
        &mut state,
        http_status_code,
        net_error_code,
        response_body,
    );
}

/// `HttpBridge::OnURLLoadCompleteInternal`. The caller holds the lock.
fn on_url_load_complete_internal(
    shared: &Shared,
    state: &mut FetchState,
    http_status_code: i32,
    net_error_code: i32,
    response_body: Option<Vec<u8>>,
) {
    debug_assert!(!state.aborted);

    // Stop the request timer now that the request completed.
    state.timer = None;

    state.request_completed = true;
    state.request_succeeded = net_error_code == OK && http_status_code != -1;
    state.http_status_code = http_status_code;
    state.net_error_code = net_error_code;

    if state.request_succeeded {
        log_timeout(shared, false);
    }
    shared.env.uma.record_sparse(
        "Sync.URLFetchResponse",
        if state.request_succeeded {
            http_status_code
        } else {
            net_error_code
        },
    );

    if let Some(body) = response_body {
        state.response_content = body;
    }

    state.url_loader = None;
    state.url_loader_factory = None;

    // Wake the blocked syncer thread in MakeSynchronousPost.
    shared.completed.signal();
}

/// `HttpBridge::OnURLLoadUploadProgress`, on the network thread. It restarts the
/// timeout, since forward progress is made.
fn on_url_load_upload_progress(shared: &Shared) {
    let state = shared.fetch();
    if let Some(timer) = state.timer.as_ref() {
        timer.reset();
    }
}

/// `HttpBridge::OnURLLoadTimedOut`, on the network thread.
fn on_url_load_timed_out(shared: &Arc<Shared>) {
    let mut state = shared.fetch();
    if state.url_loader.is_none() {
        return;
    }

    log_timeout(shared, true);

    state.request_completed = true;
    state.request_succeeded = false;
    state.http_status_code = -1;
    state.net_error_code = ERR_TIMED_OUT;

    // This runs from the timer, not from the loader, so the loader can go here.
    state.url_loader = None;
    state.url_loader_factory = None;

    // The timer is stopped before it is released.
    state.timer = None;

    // Wake the blocked syncer thread in MakeSynchronousPost.
    shared.completed.signal();
}

/// `LogTimeout`: records `Sync.URLFetchTimedOut`.
fn log_timeout(shared: &Shared, timed_out: bool) {
    shared
        .env
        .uma
        .record_boolean("Sync.URLFetchTimedOut", timed_out);
}

#[cfg(test)]
mod tests;
