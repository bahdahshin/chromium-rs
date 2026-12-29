// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/simple_url_loader.{h,cc}`.
//!
//! [`SimpleURLLoader`] wraps a URLLoader and runs it to completion. The C++
//! class is abstract, with one implementation, `SimpleURLLoaderImpl`. Here the
//! two are one struct, since there is only one implementation.
//!
//! Ownership: the loader is an `Rc` to its state. The URLLoaderClient receiver
//! holds only a `Weak` to that state. Dropping the [`SimpleURLLoader`] drops the
//! URLLoader pipe, which cancels the request, as the C++ destructor does.
//!
//! Callbacks are taken out of the state before they run, so that the state is
//! not borrowed while user code runs.
//!
//! The parts that the network stack supplies are in [`environment`].

pub mod body_reader;
pub mod environment;

mod body;
#[cfg(test)]
mod destroy_tests;
#[cfg(test)]
mod event_tests;
mod file_errors;
#[cfg(test)]
mod matrix_tests;
#[cfg(test)]
mod mock_loader;
#[cfg(test)]
mod progress_tests;
#[cfg(test)]
mod retry_tests;
#[cfg(test)]
mod scripted_server;
#[cfg(test)]
mod stream_tests;
mod string_upload;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timeout_tests;
#[cfg(test)]
mod upload_tests;

use std::cell::{Cell, RefCell};
use std::panic::Location;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::{
    kURLLoadOptionReadAndDiscardBody, URLLoaderFactory,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{
    Error, ERR_FAILED, ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_IO_PENDING, ERR_NAME_NOT_RESOLVED,
    ERR_NETWORK_CHANGED, ERR_TIMED_OUT, ERR_UNEXPECTED, OK,
};
use net_base_s2::request_priority::RequestPriority;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_response_headers::ResponseHeadersDeps;
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s3::record_ontransfersizeupdate_utils::{
    record_on_transfer_size_updated_uma, OnTransferSizeUpdatedFrom,
};
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use self::body::BodyHandler;
pub use self::environment::SimpleUrlLoaderEnvironment;
use self::string_upload::StringUploadDataPipeGetter;

thread_local! {
    static FILE_UPLOAD_EVENT_CALLBACKS: RefCell<FileUploadEventCallbacks> =
        RefCell::new(FileUploadEventCallbacks::default());
    static ENVIRONMENT: RefCell<Option<Rc<dyn SimpleUrlLoaderEnvironment>>> =
        const { RefCell::new(None) };
    /// The `kSimpleURLLoaderUseReadAndDiscardBodyOption` feature. Disabled by
    /// default, as in C++. The caller sets it, since the feature list is not
    /// ported here.
    static READ_AND_DISCARD_BODY_ENABLED: Cell<bool> = const { Cell::new(false) };
    /// `timeout_tick_clock_`, set by `SetTimeoutTickClockForTest`. `None` means
    /// the timer uses the clock of the queue, as C++ uses `Now()`.
    static TIMEOUT_TICK_CLOCK: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
}

/// The delay of a timeout timer started now. Without a test clock it is
/// `duration`. With one, the deadline is `duration` after that clock's time,
/// and the delay is the time left on the queue's clock until then.
fn timeout_delay(queue: &TaskQueue, duration: TimeDelta) -> TimeDelta {
    TIMEOUT_TICK_CLOCK.with(|c| match c.borrow().as_ref() {
        None => duration,
        Some(clock) => (clock.now_ticks() + duration) - queue.now_ticks(),
    })
}

/// Value of `received_body_size` before it is known.
const RECEIVED_BODY_SIZE_UNKNOWN: i64 = -1;

/// The DCHECK of C++ `AttachStringForUpload` and `AttachFileForUpload`: a body
/// is not attached to a GET or HEAD request.
fn upload_method_allowed(method: &[u8]) -> bool {
    method != b"GET" && method != b"HEAD"
}

/// The dependencies of `HttpResponseHeaders` that the loader does not use. It
/// reads only the response code, which is parsed from the status line. The
/// date and content-type parsers, the cache-control feature, and the
/// `Net.HttpResponseCode2` histogram are not needed for it, so they do nothing
/// here.
struct StatusLineOnlyDeps;

impl ResponseHeadersDeps for StatusLineOnlyDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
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

/// Called with the owner token and the path of a file to upload.
pub type RegisterFileCallback = Rc<dyn Fn(&UnguessableToken, &PathBuf)>;

/// Called with the owner token of a loader that was dropped.
pub type RevokeFileCallback = Rc<dyn Fn(&UnguessableToken)>;

/// `SimpleURLLoader::FileUploadEventCallbacks`. They are set once per thread.
#[derive(Default)]
pub struct FileUploadEventCallbacks {
    /// Called when a file is attached to a request. `owner_token` is revoked by
    /// `revoke_callback` when the loader is dropped.
    pub register_callback: Option<RegisterFileCallback>,
    /// Called when the loader is dropped, to revoke the file access registered
    /// with `owner_token`.
    pub revoke_callback: Option<RevokeFileCallback>,
}

/// `SimpleURLLoader::BodyAsStringCallback`. The body is `None` on failure.
pub type BodyAsStringCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// `SimpleURLLoader::HeadersOnlyCallback`. Gets the response headers, or `None`
/// if none were received.
pub type HeadersOnlyCallback = Box<dyn FnOnce(Option<HttpResponseHeaders>)>;

/// `SimpleURLLoader::DownloadToFileCompleteCallback`. The path is empty on
/// failure.
pub type DownloadToFileCompleteCallback = Box<dyn FnOnce(PathBuf)>;

/// `SimpleURLLoader::OnResponseStartedCallback`.
pub type OnResponseStartedCallback = Box<dyn FnOnce(&GURL, &URLResponseHead)>;

/// `SimpleURLLoader::UploadProgressCallback`.
pub type UploadProgressCallback = Rc<dyn Fn(u64, u64)>;

/// `SimpleURLLoader::DownloadProgressCallback`.
pub type DownloadProgressCallback = Rc<dyn Fn(u64)>;

/// `SimpleURLLoader::OnRedirectCallback` without the redirect info: the URL
/// before the redirect, the response head, and the headers to remove. Set with
/// [`SimpleURLLoader::set_on_redirect_callback`], which ignores the redirect
/// info. Use [`RedirectCallback`] to get it.
pub type OnRedirectCallback = Rc<dyn Fn(&GURL, &URLResponseHead, &mut Vec<String>)>;

/// `SimpleURLLoader::OnRedirectCallback` of C++: the URL before the redirect,
/// the `net::RedirectInfo` of the redirect, the response head, and the headers
/// to remove from the redirected request.
pub type RedirectCallback = Rc<dyn Fn(&GURL, &RedirectInfo, &URLResponseHead, &mut Vec<String>)>;

/// The state of one attempt at a request. A new one is made for each retry.
#[derive(Default)]
pub(crate) struct RequestState {
    pub(crate) request_completed: bool,
    pub(crate) body_started: bool,
    pub(crate) body_completed: bool,
    /// Final size of the body. Set once the body pipe is closed, or to
    /// `RECEIVED_BODY_SIZE_UNKNOWN` if no body was read.
    pub(crate) received_body_size: i64,
    /// Set by `finish_with_result`. Then the consumer is told of completion, and
    /// both pipes are closed.
    pub(crate) finished: bool,
    /// Result of the request.
    pub(crate) net_error: Error,
    pub(crate) loaded_from_cache: bool,
    pub(crate) response_info: Option<URLResponseHead>,
    pub(crate) completion_status: Option<URLLoaderCompletionStatus>,
}

impl RequestState {
    fn new() -> Self {
        Self {
            net_error: ERR_IO_PENDING,
            received_body_size: 0,
            ..Self::default()
        }
    }
}

/// `base::TaskPriority`: the priority of a task, as `GetTaskPriority()` chooses
/// it from the request priority. C++ runs the file work of a download to a file
/// on a sequence of this priority. Here that work runs on the loader's queue,
/// so the value has no effect on the download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    /// `base::TaskPriority::BEST_EFFORT`.
    BestEffort,
    /// `base::TaskPriority::USER_VISIBLE`.
    UserVisible,
    /// `base::TaskPriority::USER_BLOCKING`.
    UserBlocking,
}

/// A weak reference to a [`SimpleURLLoader`]: `WeakPtr<const SimpleURLLoader>`
/// of `GetWeakPtr()`. The loader is a value that its owner holds, not an `Rc`,
/// so the reference can only say whether the loader is still alive. It gives no
/// access to the loader. Calls on the loader go through its owner, which can
/// check the reference first.
#[derive(Clone, Debug, Default)]
pub struct SimpleURLLoaderWeakPtr {
    alive: Weak<()>,
}

impl SimpleURLLoaderWeakPtr {
    /// True while the loader that gave this reference is alive. A default
    /// reference, which no loader gave, is never alive.
    pub fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }
}

/// Everything that one loader holds.
pub(crate) struct Inner {
    queue: TaskQueue,

    /// `created_from_`: the place that called `Create`, as `Location::caller()`.
    created_from: &'static Location<'static>,

    on_redirect_callback: Option<RedirectCallback>,
    on_response_started_callback: Option<OnResponseStartedCallback>,
    on_upload_progress_callback: Option<UploadProgressCallback>,
    on_download_progress_callback: Option<DownloadProgressCallback>,
    allow_partial_results: bool,
    allow_http_error_results: bool,

    // Information related to retrying.
    remaining_retries: i32,
    retry_mode: i32,
    url_loader_factory_options: u32,
    request_id: i32,
    num_retries: i32,

    // What restarts the request. Set in the constructor, and cleared once no
    // retry is possible.
    resource_request: Option<Box<ResourceRequest>>,
    annotation_tag: Option<MutableNetworkTrafficAnnotationTag>,
    url_loader_client_endpoints: Option<URLLoaderClientEndpoints>,
    // The URLLoaderFactory, kept for retries. C++ clones the factory pipe, and
    // here the same `Rc` is shared.
    url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    string_upload_data_pipe_getter: Option<Rc<StringUploadDataPipeGetter>>,

    body_handler: Option<Rc<BodyHandler>>,
    client_receiver: Option<Receiver<dyn URLLoaderClient>>,
    url_loader: Option<Remote<dyn URLLoader>>,

    request_state: RequestState,
    final_url: GURL,

    // The timeout is a posted task, and it is cancelled to stop it.
    timeout_timer: Option<TaskId>,
    timeout_duration: TimeDelta,

    owner_token: Option<UnguessableToken>,

    /// Upgrades only while the [`SimpleURLLoader`] that owns this state is alive.
    /// It is checked after each user callback, as the C++ checks its WeakPtr.
    alive: Weak<()>,
}

/// A shared handle to the state of one loader.
#[derive(Clone)]
pub(crate) struct Handle(pub(crate) Rc<RefCell<Inner>>);

/// The URLLoaderClient of a loader. It keeps only a `Weak` to the loader, since
/// the loader owns the receiver.
struct ClientTarget {
    loader: Weak<RefCell<Inner>>,
}

/// Wraps a URLLoader and runs it to completion. See the module documentation.
pub struct SimpleURLLoader {
    handle: Handle,
    /// The owner token. Dropping the loader drops it, which the state sees
    /// through its `alive` Weak.
    alive: Rc<()>,
}

impl Inner {
    fn new(queue: TaskQueue, created_from: &'static Location<'static>) -> Self {
        Self {
            queue,
            created_from,
            on_redirect_callback: None,
            on_response_started_callback: None,
            on_upload_progress_callback: None,
            on_download_progress_callback: None,
            allow_partial_results: false,
            allow_http_error_results: false,
            remaining_retries: 0,
            retry_mode: SimpleURLLoader::RETRY_NEVER,
            url_loader_factory_options: 0,
            request_id: 0,
            num_retries: 0,
            resource_request: None,
            annotation_tag: None,
            url_loader_client_endpoints: None,
            url_loader_factory: None,
            string_upload_data_pipe_getter: None,
            body_handler: None,
            client_receiver: None,
            url_loader: None,
            request_state: RequestState::new(),
            final_url: GURL::default(),
            timeout_timer: None,
            timeout_duration: TimeDelta::ZERO,
            owner_token: None,
            alive: Weak::new(),
        }
    }

    /// The environment of this thread. See [`environment`].
    fn environment(&self) -> Option<Rc<dyn SimpleUrlLoaderEnvironment>> {
        ENVIRONMENT.with(|e| e.borrow().clone())
    }

    /// `GetTaskPriority()`: chooses the priority from the request priority of
    /// `resource_request_`. Without a request (an adopted one), it is best
    /// effort, as in C++.
    fn task_priority(&self) -> TaskPriority {
        let Some(request) = self.resource_request.as_ref() else {
            return TaskPriority::BestEffort;
        };
        if request.priority >= RequestPriority::Medium {
            TaskPriority::UserBlocking
        } else if request.priority >= RequestPriority::Low {
            TaskPriority::UserVisible
        } else {
            TaskPriority::BestEffort
        }
    }
}

impl SimpleURLLoader {
    /// `RETRY_NEVER`.
    pub const RETRY_NEVER: i32 = 0x0;
    /// `RETRY_ON_5XX`: retries whenever the server returns a 5xx response.
    pub const RETRY_ON_5XX: i32 = 0x1;
    /// `RETRY_ON_NETWORK_CHANGE`: retries on `ERR_NETWORK_CHANGED`.
    pub const RETRY_ON_NETWORK_CHANGE: i32 = 0x2;
    /// `RETRY_ON_NAME_NOT_RESOLVED`: retries on `ERR_NAME_NOT_RESOLVED`.
    pub const RETRY_ON_NAME_NOT_RESOLVED: i32 = 0x4;

    /// `kMaxBoundedStringDownloadSize`: the largest `max_body_size` that
    /// [`Self::download_to_string`] accepts.
    pub const K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize = 5 * 1024 * 1024;

    /// `kMaxUploadStringSizeToCopy`: an upload body up to this size is copied
    /// into the request. A larger one is streamed through a data pipe.
    pub const K_MAX_UPLOAD_STRING_SIZE_TO_COPY: usize = 256 * 1024;

    /// `SimpleURLLoader::Create(resource_request, annotation_tag)`. The request
    /// starts with one of the download methods, once.
    ///
    /// `queue` is the sequence of the loader, which C++ takes from the current
    /// sequence. The place that calls this is kept for [`Self::created_from`].
    #[track_caller]
    pub fn create(
        queue: TaskQueue,
        resource_request: Box<ResourceRequest>,
        annotation_tag: MutableNetworkTrafficAnnotationTag,
    ) -> Self {
        let mut inner = Inner::new(queue, Location::caller());
        inner.resource_request = Some(resource_request);
        inner.annotation_tag = Some(annotation_tag);
        let alive = Rc::new(());
        inner.alive = Rc::downgrade(&alive);
        Self {
            handle: Handle(Rc::new(RefCell::new(inner))),
            alive,
        }
    }

    /// `SimpleURLLoader::Create(original_url, url_loader_client_endpoints)`: a
    /// loader that adopts a request which is already in progress. The endpoints
    /// must not have been bound. Retries and upload bodies do not apply.
    #[track_caller]
    pub fn create_adopting(
        queue: TaskQueue,
        original_url: GURL,
        url_loader_client_endpoints: URLLoaderClientEndpoints,
    ) -> Self {
        let mut inner = Inner::new(queue, Location::caller());
        inner.final_url = original_url;
        inner.url_loader_client_endpoints = Some(url_loader_client_endpoints);
        let alive = Rc::new(());
        inner.alive = Rc::downgrade(&alive);
        Self {
            handle: Handle(Rc::new(RefCell::new(inner))),
            alive,
        }
    }

    /// `SetFileUploadEventCallbacks`: set once during startup, per thread.
    pub fn set_file_upload_event_callbacks(callbacks: FileUploadEventCallbacks) {
        FILE_UPLOAD_EVENT_CALLBACKS.with(|c| *c.borrow_mut() = callbacks);
    }

    /// Sets the environment used by the loaders of this thread. See
    /// [`environment`].
    pub fn set_environment(environment: Rc<dyn SimpleUrlLoaderEnvironment>) {
        ENVIRONMENT.with(|e| *e.borrow_mut() = Some(environment));
    }

    /// Sets the `kSimpleURLLoaderUseReadAndDiscardBodyOption` feature for this
    /// thread.
    pub fn set_read_and_discard_body_enabled(enabled: bool) {
        READ_AND_DISCARD_BODY_ENABLED.with(|e| e.set(enabled));
    }

    /// `SetTimeoutTickClockForTest`: the clock that the timeout timers of this
    /// thread measure with. `None` uses the clock of the queue, as C++ uses
    /// `base::TimeTicks::Now()` when no clock is set. A timer started while a
    /// clock is set fires when that clock has moved by its timeout, which is
    /// checked against the queue's clock: the delay is the time left on the
    /// queue.
    pub fn set_timeout_tick_clock_for_test(clock: Option<Rc<dyn Clock>>) {
        TIMEOUT_TICK_CLOCK.with(|c| *c.borrow_mut() = clock);
    }

    /// `DownloadToString`: accumulates the body in memory, up to `max_body_size`
    /// bytes. A larger body fails with `ERR_INSUFFICIENT_RESOURCES`.
    /// `max_body_size` must be at most [`Self::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE`].
    pub fn download_to_string(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_as_string_callback: BodyAsStringCallback,
        max_body_size: usize,
    ) {
        debug_assert!(max_body_size <= Self::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE);
        self.download_to_string_with_limit(
            url_loader_factory,
            body_as_string_callback,
            max_body_size as i64,
        );
    }

    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`: `download_to_string`
    /// with no size limit.
    pub fn download_to_string_of_unbounded_size(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_as_string_callback: BodyAsStringCallback,
    ) {
        self.download_to_string_with_limit(url_loader_factory, body_as_string_callback, i64::MAX);
    }

    fn download_to_string_with_limit(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_as_string_callback: BodyAsStringCallback,
        max_body_size: i64,
    ) {
        let progress = self
            .handle
            .0
            .borrow()
            .on_download_progress_callback
            .is_some();
        let queue = self.handle.0.borrow().queue.clone();
        let handler = BodyHandler::save_to_string(
            Rc::downgrade(&self.handle.0),
            queue,
            progress,
            body_as_string_callback,
            max_body_size,
        );
        self.handle.start(url_loader_factory, handler);
    }

    /// `DownloadHeadersOnly`: discards the body, and reports the headers.
    pub fn download_headers_only(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        headers_only_callback: HeadersOnlyCallback,
    ) {
        let queue = {
            let mut inner = self.handle.0.borrow_mut();
            inner.on_download_progress_callback = None;
            if READ_AND_DISCARD_BODY_ENABLED.with(|e| e.get()) {
                inner.url_loader_factory_options |= kURLLoadOptionReadAndDiscardBody;
            }
            inner.queue.clone()
        };
        let handler =
            BodyHandler::headers_only(Rc::downgrade(&self.handle.0), queue, headers_only_callback);
        self.handle.start(url_loader_factory, handler);
    }

    /// `DownloadToFile`: downloads the body to `file_path`, which must not be
    /// empty. The file is replaced.
    pub fn download_to_file(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        complete_callback: DownloadToFileCompleteCallback,
        file_path: PathBuf,
        max_body_size: i64,
    ) {
        debug_assert!(!file_path.as_os_str().is_empty());
        self.download_to_file_internal(
            url_loader_factory,
            complete_callback,
            Some(file_path),
            max_body_size,
        );
    }

    /// `DownloadToTempFile`: like [`Self::download_to_file`], to a new temporary
    /// file.
    pub fn download_to_temp_file(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        complete_callback: DownloadToFileCompleteCallback,
        max_body_size: i64,
    ) {
        self.download_to_file_internal(url_loader_factory, complete_callback, None, max_body_size);
    }

    fn download_to_file_internal(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        complete_callback: DownloadToFileCompleteCallback,
        file_path: Option<PathBuf>,
        max_body_size: i64,
    ) {
        let progress = self
            .handle
            .0
            .borrow()
            .on_download_progress_callback
            .is_some();
        let queue = self.handle.0.borrow().queue.clone();
        let handler = BodyHandler::save_to_file(
            Rc::downgrade(&self.handle.0),
            queue.clone(),
            progress,
            complete_callback,
            file_path,
            max_body_size,
        );
        self.handle.start(url_loader_factory, handler);
    }

    /// `DownloadAsStream`: passes the body to `stream_consumer` as it arrives.
    pub fn download_as_stream(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        stream_consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>>,
    ) {
        let progress = self
            .handle
            .0
            .borrow()
            .on_download_progress_callback
            .is_some();
        let queue = self.handle.0.borrow().queue.clone();
        let handler = BodyHandler::download_as_stream(
            Rc::downgrade(&self.handle.0),
            queue,
            progress,
            stream_consumer,
        );
        self.handle.start(url_loader_factory, handler);
    }

    /// `SetOnRedirectCallback`. Must be called before the request starts. The
    /// callback does not get the redirect info; use
    /// [`Self::set_redirect_callback`] for that.
    pub fn set_on_redirect_callback(&self, callback: OnRedirectCallback) {
        self.set_redirect_callback(Rc::new(
            move |url_before_redirect: &GURL,
                  _redirect_info: &RedirectInfo,
                  response_head: &URLResponseHead,
                  to_be_removed_headers: &mut Vec<String>| {
                callback(url_before_redirect, response_head, to_be_removed_headers);
            },
        ));
    }

    /// `SetOnRedirectCallback` with the redirect info, as C++ passes it. Must be
    /// called before the request starts.
    pub fn set_redirect_callback(&self, callback: RedirectCallback) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        inner.on_redirect_callback = Some(callback);
    }

    /// `SetOnResponseStartedCallback`. Must be called before the request starts.
    pub fn set_on_response_started_callback(&self, callback: OnResponseStartedCallback) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        inner.on_response_started_callback = Some(callback);
    }

    /// `SetOnUploadProgressCallback`. Only for a loader made from a request.
    pub fn set_on_upload_progress_callback(&self, callback: UploadProgressCallback) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.resource_request.is_some());
        debug_assert!(inner.body_handler.is_none());
        inner.on_upload_progress_callback = Some(callback);
    }

    /// `SetOnDownloadProgressCallback`. Must be called before the request starts.
    pub fn set_on_download_progress_callback(&self, callback: DownloadProgressCallback) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        inner.on_download_progress_callback = Some(callback);
    }

    /// `SetAllowPartialResults`. Must be called before the request starts.
    pub fn set_allow_partial_results(&self, allow_partial_results: bool) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        inner.allow_partial_results = allow_partial_results;
    }

    /// `SetAllowHttpErrorResults`. Must be called before the request starts.
    pub fn set_allow_http_error_results(&self, allow_http_error_results: bool) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        inner.allow_http_error_results = allow_http_error_results;
    }

    /// `AttachStringForUpload`. A short body is copied into the request, and a
    /// long one is streamed. `content_type` replaces the Content-Type header.
    pub fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: Option<&[u8]>) {
        self.handle
            .attach_string_for_upload(upload_data, content_type);
    }

    /// `AttachFileForUpload`: uploads `upload_file_path`, from `offset` for
    /// `length` bytes.
    pub fn attach_file_for_upload(
        &self,
        upload_file_path: PathBuf,
        content_type: Option<&[u8]>,
        offset: u64,
        length: u64,
    ) {
        self.handle
            .attach_file_for_upload(upload_file_path, content_type, offset, length);
    }

    /// `SetRetryOptions`. `retry_mode` combines the `RETRY_*` values. Must be
    /// called before the request starts.
    pub fn set_retry_options(&self, max_retries: i32, retry_mode: i32) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        debug_assert!(inner.resource_request.is_some());
        debug_assert!(max_retries >= 0);
        debug_assert!(max_retries > 0 || retry_mode == Self::RETRY_NEVER);
        inner.remaining_retries = max_retries;
        inner.retry_mode = retry_mode;
    }

    /// `SetURLLoaderFactoryOptions`. Must be called before the request starts.
    pub fn set_url_loader_factory_options(&self, options: u32) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        debug_assert!(inner.resource_request.is_some());
        inner.url_loader_factory_options = options;
    }

    /// `SetRequestID`. Must be called before the request starts.
    pub fn set_request_id(&self, request_id: i32) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.body_handler.is_none());
        debug_assert!(inner.resource_request.is_some());
        inner.request_id = request_id;
    }

    /// `SetTimeoutDuration`. A zero duration means no timeout.
    pub fn set_timeout_duration(&self, timeout_duration: TimeDelta) {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(!inner.request_state.body_started);
        debug_assert!(timeout_duration >= TimeDelta::ZERO);
        inner.timeout_duration = timeout_duration;
    }

    /// `NetError()`. Only once the loader has reported completion.
    pub fn net_error(&self) -> Error {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        debug_assert!(inner.request_state.net_error != ERR_IO_PENDING);
        inner.request_state.net_error
    }

    /// `ResponseInfo()`: runs `f` with the response head, or `None` if no
    /// response was received or it was taken. The head is not cloned, since
    /// the mojom type is not `Clone`.
    pub fn with_response_info<R>(&self, f: impl FnOnce(Option<&URLResponseHead>) -> R) -> R {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        f(inner.request_state.response_info.as_ref())
    }

    /// `TakeResponseInfo()`.
    pub fn take_response_info(&self) -> Option<URLResponseHead> {
        let mut inner = self.handle.0.borrow_mut();
        debug_assert!(inner.request_state.finished);
        inner.request_state.response_info.take()
    }

    /// `CompletionStatus()`: runs `f` with the status, or `None` if the response
    /// never completed.
    pub fn with_completion_status<R>(
        &self,
        f: impl FnOnce(Option<&URLLoaderCompletionStatus>) -> R,
    ) -> R {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        f(inner.request_state.completion_status.as_ref())
    }

    /// `GetFinalURL()`.
    pub fn get_final_url(&self) -> GURL {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        inner.final_url.clone()
    }

    /// `LoadedFromCache()`.
    pub fn loaded_from_cache(&self) -> bool {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        inner.request_state.loaded_from_cache
    }

    /// `GetContentSize()`: the decompressed size of the body.
    pub fn get_content_size(&self) -> i64 {
        let inner = self.handle.0.borrow();
        debug_assert!(inner.request_state.finished);
        inner.request_state.received_body_size
    }

    /// `GetNumRetries()`.
    pub fn get_num_retries(&self) -> i32 {
        self.handle.0.borrow().num_retries
    }

    /// `created_from()`: the place that created the loader, as `Create` took it
    /// with `base::Location::Current()` in C++.
    pub fn created_from(&self) -> &'static Location<'static> {
        self.handle.0.borrow().created_from
    }

    /// `GetWeakPtr()`: a weak reference that says whether this loader is alive.
    /// The owner of the loader checks it before it calls the loader.
    pub fn get_weak_ptr(&self) -> SimpleURLLoaderWeakPtr {
        SimpleURLLoaderWeakPtr {
            alive: Rc::downgrade(&self.alive),
        }
    }

    /// `GetTaskPriority()`: the priority of the file work for this loader, from
    /// its request. See [`TaskPriority`].
    pub fn get_task_priority(&self) -> TaskPriority {
        self.handle.0.borrow().task_priority()
    }
}

impl Drop for SimpleURLLoader {
    fn drop(&mut self) {
        // Only this loader holds the owner token, so the state sees it end here.
        debug_assert_eq!(Rc::strong_count(&self.alive), 1);

        // Revoke the file access that was registered for this loader.
        let owner_token = self.handle.0.borrow().owner_token;
        if let Some(token) = owner_token {
            let revoke = FILE_UPLOAD_EVENT_CALLBACKS.with(|c| c.borrow().revoke_callback.clone());
            if let Some(revoke) = revoke {
                revoke(&token);
            }
        }

        // Cancel the request, as the C++ destructor does: the pipes are closed
        // and the timeout is stopped. The state may live on while a callback
        // holds it, so it is cancelled here, not only when it is freed.
        let (receiver, remote, timer, queue) = {
            let mut inner = self.handle.0.borrow_mut();
            (
                inner.client_receiver.take(),
                inner.url_loader.take(),
                inner.timeout_timer.take(),
                inner.queue.clone(),
            )
        };
        if let Some(id) = timer {
            queue.cancel(id);
        }
        drop(remote);
        drop(receiver);
    }
}

impl Handle {
    /// True once the [`SimpleURLLoader`] that owns this state has been dropped.
    /// The state itself may still be alive, since a callback holds it, so the
    /// owner's token is checked instead.
    fn is_dropped(&self) -> bool {
        self.0.borrow().alive.upgrade().is_none()
    }

    /// `Start`: starts the request with `handler`, or adopts a request that is
    /// in progress.
    fn start(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        handler: Rc<BodyHandler>,
    ) {
        {
            let mut inner = self.0.borrow_mut();
            debug_assert!(!inner.request_state.finished);
            debug_assert!(inner.url_loader.is_none());
            debug_assert!(!inner.request_state.body_started);
            inner.body_handler = Some(handler);
        }
        if self.0.borrow().url_loader_client_endpoints.is_some() {
            debug_assert!(url_loader_factory.is_none());
            self.adopt_request();
            return;
        }
        let Some(factory) = url_loader_factory else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };
        {
            // The factory is kept for a retry.
            let mut inner = self.0.borrow_mut();
            if inner.remaining_retries > 0 {
                inner.url_loader_factory = Some(factory.clone());
            }
        }
        self.start_request(factory.as_ref());
    }

    /// `StartRequest`: makes the request on `url_loader_factory`.
    fn start_request(&self, url_loader_factory: &dyn URLLoaderFactory) {
        let (request, annotation, request_id, options, environment) = {
            let mut inner = self.0.borrow_mut();
            let Some(request) = inner.resource_request.take() else {
                drop(inner);
                self.finish_with_result(ERR_UNEXPECTED);
                return;
            };
            (
                request,
                inner.annotation_tag.clone(),
                inner.request_id,
                inner.url_loader_factory_options,
                inner.environment(),
            )
        };
        let mut request = request;
        self.0.borrow_mut().final_url = request.url.clone();

        let Some(environment) = environment else {
            self.finish_with_result(ERR_FAILED);
            return;
        };
        let Some(annotation) = annotation else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };

        if self.0.borrow().on_upload_progress_callback.is_some() {
            request.enable_upload_progress = true;
        }

        // A string that is streamed needs a new pipe for each try.
        let getter = self.0.borrow().string_upload_data_pipe_getter.clone();
        if let Some(getter) = getter {
            let mut body = ResourceRequestBody::default();
            body.append_data_pipe(getter.get_remote_for_new_upload());
            request.request_body = Some(Rc::new(body));
        }

        let Some(mojom_request) = environment.to_mojom_url_request(&request) else {
            self.finish_with_result(ERR_FAILED);
            return;
        };

        let queue = self.0.borrow().queue.clone();
        let (loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(&queue);
        let (client_remote, client_receiver) = bindings::pipe::<dyn URLLoaderClient>(&queue);
        url_loader_factory.create_loader_and_start(
            loader_receiver,
            request_id,
            options,
            mojom_request,
            client_remote,
            annotation,
        );
        self.set_pipes_and_start_timeout_timer(loader_remote, client_receiver);

        // With no retry left, the request is not needed any more.
        let mut inner = self.0.borrow_mut();
        if inner.remaining_retries == 0 {
            inner.url_loader_factory = None;
        } else {
            inner.resource_request = Some(request);
        }
    }

    /// `AdoptRequest`.
    fn adopt_request(&self) {
        let endpoints = self.0.borrow_mut().url_loader_client_endpoints.take();
        let Some(endpoints) = endpoints else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };
        self.set_pipes_and_start_timeout_timer(endpoints.url_loader, endpoints.url_loader_client);
    }

    /// `SetPipesAndStartTimeoutTimer`.
    fn set_pipes_and_start_timeout_timer(
        &self,
        url_loader: PendingRemote<dyn URLLoader>,
        url_loader_client: PendingReceiver<dyn URLLoaderClient>,
    ) {
        let target = Rc::new(ClientTarget {
            loader: Rc::downgrade(&self.0),
        });
        let receiver = url_loader_client.bind(target);
        let remote = url_loader.bind();
        let weak = Rc::downgrade(&self.0);
        receiver.set_disconnect_handler(move || {
            if let Some(inner) = weak.upgrade() {
                Handle(inner).on_mojo_disconnect();
            }
        });
        let mut inner = self.0.borrow_mut();
        inner.client_receiver = Some(receiver);
        inner.url_loader = Some(remote);
        // `Start()` of the C++ timer stops a timer that is still running. A
        // retry starts the timer again, so the timer of the failed attempt must
        // not fire. Dropping the cancelled task only drops a `Weak`.
        if let Some(stale) = inner.timeout_timer.take() {
            inner.queue.cancel(stale);
        }
        let duration = inner.timeout_duration;
        if duration != TimeDelta::ZERO {
            let weak = Rc::downgrade(&self.0);
            let delay = timeout_delay(&inner.queue, duration);
            let id = inner.queue.post_delayed(delay, move || {
                if let Some(inner) = weak.upgrade() {
                    Handle(inner).finish_with_result(ERR_TIMED_OUT);
                }
            });
            inner.timeout_timer = Some(id);
        }
    }

    /// `Retry()`: starts the request again, after the body handler is ready.
    fn retry(&self) {
        let handler = {
            let mut inner = self.0.borrow_mut();
            debug_assert!(inner.resource_request.is_some());
            debug_assert!(inner.url_loader_factory.is_some());
            debug_assert!(inner.remaining_retries > 0);
            inner.remaining_retries -= 1;
            inner.num_retries += 1;
            inner.client_receiver = None;
            inner.url_loader = None;
            inner.request_state = RequestState::new();
            inner.body_handler.clone()
        };
        let Some(handler) = handler else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };
        let retry_handle = self.clone();
        handler.prepare_to_retry(Box::new(move || {
            retry_handle.on_ready_to_start();
        }));
    }

    /// `OnReadyToStart`: starts the request again on the factory that was kept
    /// for the retry. C++ calls it when its factory clone is bound. Here the
    /// factory is shared, so `Retry` calls it through the body handler, once the
    /// handler is ready.
    fn on_ready_to_start(&self) {
        let factory = self.0.borrow().url_loader_factory.clone();
        let Some(factory) = factory else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };
        self.start_request(factory.as_ref());
    }

    /// `OnBodyHandlerDone`: called by the body handler. An error fails the
    /// request now. Otherwise the request waits for the URLLoader to complete.
    pub(crate) fn on_body_handler_done(&self, error: Error, received_body_size: i64) {
        {
            let inner = self.0.borrow();
            debug_assert!(inner.request_state.body_started);
            debug_assert!(!inner.request_state.body_completed);
        }
        if error != OK {
            {
                let mut inner = self.0.borrow_mut();
                // The completion status is not reliable when the body was not
                // completely read.
                inner.request_state.completion_status = None;
                // With partial results allowed, the size read so far is kept.
                if inner.allow_partial_results {
                    inner.request_state.received_body_size = received_body_size;
                }
            }
            self.finish_with_result(error);
            return;
        }
        {
            let mut inner = self.0.borrow_mut();
            inner.request_state.body_completed = true;
            inner.request_state.received_body_size = received_body_size;
        }
        self.maybe_complete();
    }

    /// `OnBodyHandlerProgress`: the progress is posted, as in C++, so that it
    /// is not reentrant.
    pub(crate) fn on_body_handler_progress(&self, progress: i64) {
        let (has_callback, queue) = {
            let inner = self.0.borrow();
            (
                inner.on_download_progress_callback.is_some(),
                inner.queue.clone(),
            )
        };
        if !has_callback {
            return;
        }
        let weak = Rc::downgrade(&self.0);
        queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                Handle(inner).dispatch_download_progress(progress);
            }
        });
    }

    /// `DispatchDownloadProgress`.
    fn dispatch_download_progress(&self, downloaded: i64) {
        let (callback, skip) = {
            let inner = self.0.borrow();
            let skip = !inner.request_state.body_started
                || inner.request_state.request_completed
                || inner.request_state.finished;
            (inner.on_download_progress_callback.clone(), skip)
        };
        if skip {
            return;
        }
        if let Some(callback) = callback {
            callback(downloaded as u64);
        }
    }

    /// `FinishWithResult`: completes the request with `net_error`, after the
    /// Mojo resources are freed.
    pub(crate) fn finish_with_result(&self, net_error: Error) {
        let (progress_callback, timer, queue) = {
            let mut inner = self.0.borrow_mut();
            debug_assert!(!inner.request_state.finished);
            inner.client_receiver = None;
            inner.url_loader = None;
            let timer = inner.timeout_timer.take();
            inner.request_state.finished = true;
            inner.request_state.net_error = net_error;
            (
                inner.on_download_progress_callback.clone(),
                timer,
                inner.queue.clone(),
            )
        };
        if let Some(id) = timer {
            queue.cancel(id);
        }

        // A final progress callback is made, as in C++.
        if let Some(callback) = progress_callback {
            let size = self.0.borrow().request_state.received_body_size;
            callback(size as u64);
            // If deleted by the callback, bail now.
            if self.is_dropped() {
                return;
            }
        }

        // A partial download or an error erases the body, unless partial
        // results are allowed.
        let (destroy_results, handler) = {
            let inner = self.0.borrow();
            (
                inner.request_state.net_error != OK && !inner.allow_partial_results,
                inner.body_handler.clone(),
            )
        };
        if let Some(handler) = handler {
            handler.notify_consumer_of_completion(destroy_results);
        }
    }

    /// `OnMojoDisconnect`: the URLLoader pipe closed before completion.
    fn on_mojo_disconnect(&self) {
        {
            let mut inner = self.0.borrow_mut();
            debug_assert!(!inner.request_state.finished);
            debug_assert!(!inner.request_state.request_completed);
            debug_assert_eq!(inner.request_state.net_error, ERR_IO_PENDING);
            inner.request_state.request_completed = true;
            inner.request_state.net_error = ERR_FAILED;
            inner.request_state.completion_status = None;
        }
        // Wait for any data that is still in the body pipe.
        self.maybe_complete();
    }

    /// `MaybeComplete`: completes the request once the URLLoader and the body
    /// are both done.
    fn maybe_complete(&self) {
        {
            let inner = self.0.borrow();
            debug_assert!(!inner.request_state.finished);
            // The URLLoader's pipe must be closed.
            if !inner.request_state.request_completed {
                return;
            }
            // The body pipe must be closed, or never have been opened. With
            // partial results, more data may still be read.
            if inner.request_state.body_started && !inner.request_state.body_completed {
                return;
            }
        }

        // DNS errors can be transient, so a retry may help.
        let (net_error, remaining, mode) = {
            let inner = self.0.borrow();
            (
                inner.request_state.net_error,
                inner.remaining_retries,
                inner.retry_mode,
            )
        };
        if net_error == ERR_NAME_NOT_RESOLVED
            && remaining > 0
            && (mode & SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED) != 0
        {
            self.retry();
            return;
        }

        // A network change is retried too. Waiting for the body to complete
        // leaves no reads pending.
        if net_error == ERR_NETWORK_CHANGED
            && remaining > 0
            && (mode & SimpleURLLoader::RETRY_ON_NETWORK_CHANGE) != 0
        {
            self.retry();
            return;
        }

        let decoded_body_length = self
            .0
            .borrow()
            .request_state
            .completion_status
            .as_ref()
            .map(|status| status.decoded_body_length.size as i64);

        // Without a data pipe (ReadAndDiscardBody), the size reported by the
        // URLLoader is the size of the body.
        {
            let mut inner = self.0.borrow_mut();
            if inner.request_state.received_body_size == RECEIVED_BODY_SIZE_UNKNOWN {
                inner.request_state.received_body_size = decoded_body_length.unwrap_or(0);
            }
        }

        // A success is still an error if the size is not the expected one.
        let received = self.0.borrow().request_state.received_body_size;
        if self.0.borrow().request_state.net_error == OK {
            if let Some(decoded) = decoded_body_length {
                if decoded != received {
                    let mut inner = self.0.borrow_mut();
                    if decoded > received {
                        // The body pipe was closed before the whole body arrived.
                        inner.request_state.net_error = ERR_FAILED;
                    } else {
                        // More data came through the pipe than the URLLoader
                        // reported, so the URLLoader broke the API contract.
                        inner.request_state.net_error = ERR_UNEXPECTED;
                    }
                    inner.request_state.completion_status = None;
                }
            }
        }

        let final_error = self.0.borrow().request_state.net_error;
        self.finish_with_result(final_error);
    }

    /// `AttachStringForUploadInternal`.
    fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: Option<&[u8]>) {
        let queue = self.0.borrow().queue.clone();
        let mut inner = self.0.borrow_mut();
        debug_assert!(inner.resource_request.is_some());
        if let Some(request) = inner.resource_request.as_ref() {
            debug_assert!(upload_method_allowed(&request.method));
        }
        if upload_data.len() > SimpleURLLoader::K_MAX_UPLOAD_STRING_SIZE_TO_COPY {
            // The body is not attached here. A new pipe is made for each try.
            let environment = inner.environment();
            inner.string_upload_data_pipe_getter = Some(StringUploadDataPipeGetter::new(
                upload_data,
                queue,
                environment,
            ));
        } else if let Some(request) = inner.resource_request.as_mut() {
            debug_assert!(request.request_body.is_none());
            let mut body = ResourceRequestBody::default();
            body.append_bytes(upload_data);
            request.request_body = Some(Rc::new(body));
        }
        if let (Some(content_type), Some(request)) = (content_type, inner.resource_request.as_mut())
        {
            request.headers.set_header(
                net_http_s1::http_request_headers::CONTENT_TYPE,
                content_type,
            );
        }
    }

    /// `AttachFileForUploadInternal`.
    fn attach_file_for_upload(
        &self,
        upload_file_path: PathBuf,
        content_type: Option<&[u8]>,
        offset: u64,
        length: u64,
    ) {
        debug_assert!(!upload_file_path.as_os_str().is_empty());
        let register = FILE_UPLOAD_EVENT_CALLBACKS.with(|c| c.borrow().register_callback.clone());
        {
            let mut inner = self.0.borrow_mut();
            let Some(request) = inner.resource_request.as_mut() else {
                return;
            };
            debug_assert!(upload_method_allowed(&request.method));
            debug_assert!(request.request_body.is_none());
            let mut body = ResourceRequestBody::default();
            body.append_file_range(upload_file_path.clone(), offset, length, Default::default());
            request.request_body = Some(Rc::new(body));
            if let Some(content_type) = content_type {
                request.headers.set_header(
                    net_http_s1::http_request_headers::CONTENT_TYPE,
                    content_type,
                );
            }
        }
        if let Some(register) = register {
            let token = {
                let mut inner = self.0.borrow_mut();
                match inner.owner_token {
                    Some(token) => token,
                    None => {
                        let token = UnguessableToken::create(&SystemRandom);
                        inner.owner_token = Some(token);
                        token
                    }
                }
            };
            register(&token, &upload_file_path);
        }
    }

    /// `OnReceiveResponse`.
    fn on_receive_response(&self, head: URLResponseHead, body: Option<DataPipeConsumer>) {
        if self.0.borrow().request_state.response_info.is_some() {
            // The final headers were already received, so the URLLoader broke
            // the API contract.
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        }

        // No headers means this was not an HTTP response, as for a file URL, and
        // then 200 is assumed. With headers, the code is read from the status line
        // of the serialized header block, as C++ `response_headers->response_code()`
        // gives it.
        let response_code = match head.headers.as_ref() {
            Some(headers) => net_http_s1::http_response_headers::HttpResponseHeaders::new(
                &StatusLineOnlyDeps,
                &headers.headers,
            )
            .response_code(),
            None => 200,
        };
        let environment = self.0.borrow().environment();

        // A 5xx response is retried when that is enabled.
        let (remaining, mode) = {
            let inner = self.0.borrow();
            (inner.remaining_retries, inner.retry_mode)
        };
        if response_code / 100 == 5 && remaining > 0 && (mode & SimpleURLLoader::RETRY_ON_5XX) != 0
        {
            self.retry();
            return;
        }

        let on_started = self.0.borrow_mut().on_response_started_callback.take();
        if let Some(on_started) = on_started {
            let final_url = self.0.borrow().final_url.clone();
            on_started(&final_url, &head);
            // The callback may have dropped the loader. Then nothing more runs.
            if self.is_dropped() {
                return;
            }
        }

        let allow_http_error = {
            let mut inner = self.0.borrow_mut();
            inner.request_state.response_info = Some(head);
            inner.allow_http_error_results
        };
        if !allow_http_error && response_code / 100 != 2 {
            self.finish_with_result(ERR_HTTP_RESPONSE_CODE_FAILURE);
            return;
        }

        let Some(body) = body else {
            let requires_body = self
                .0
                .borrow()
                .body_handler
                .as_ref()
                .map(|handler| handler.requires_body_data_pipe())
                .unwrap_or(true);
            if !requires_body {
                // The state is fixed up as if a body was read.
                let mut inner = self.0.borrow_mut();
                inner.request_state.body_started = true;
                inner.request_state.body_completed = true;
                inner.request_state.received_body_size = RECEIVED_BODY_SIZE_UNKNOWN;
            }
            return;
        };

        {
            let inner = self.0.borrow();
            if inner.request_state.body_started || inner.request_state.response_info.is_none() {
                // The body was already started, or the headers were not received.
                drop(inner);
                self.finish_with_result(ERR_UNEXPECTED);
                return;
            }
        }
        self.0.borrow_mut().request_state.body_started = true;
        let handler = self.0.borrow().body_handler.clone();
        let Some(handler) = handler else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };
        let watchers = environment.map(|e| e.watcher_factory());
        if let Err(error) = handler.on_start_loading_response_body(body, watchers) {
            self.finish_with_result(error);
        }
    }

    /// `OnReceiveRedirect`. The redirect follows by default: the URLLoader gets
    /// `FollowRedirect`, with the headers that the callback removes.
    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        if self.0.borrow().request_state.response_info.is_some() {
            // The headers were already received, so the URLLoader broke the
            // API contract.
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        }
        // The `net::RedirectInfo` travels as a native value. Without it the
        // message is a bad message, as in C++.
        let Some(info) = redirect_info.native.get::<RedirectInfo>().cloned() else {
            self.finish_with_result(ERR_UNEXPECTED);
            return;
        };

        let mut removed_headers = Vec::new();
        let callback = self.0.borrow().on_redirect_callback.clone();
        if let Some(callback) = callback {
            let url_before_redirect = self.0.borrow().final_url.clone();
            callback(&url_before_redirect, &info, &head, &mut removed_headers);
            // The callback may have dropped the loader. Then nothing more runs.
            if self.is_dropped() {
                return;
            }
        }

        let mut inner = self.0.borrow_mut();
        inner.final_url = info.new_url.clone();
        let params = HttpRequestHeadersUpdateParams {
            removed_headers,
            ..HttpRequestHeadersUpdateParams::default()
        };
        if let Some(url_loader) = inner.url_loader.as_ref() {
            url_loader.call(move |loader| loader.follow_redirect(params, None));
        }
    }

    /// `OnComplete`: the URLLoader reported completion.
    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        {
            let mut inner = self.0.borrow_mut();
            debug_assert!(!inner.request_state.finished);
            debug_assert!(!inner.request_state.request_completed);
            // The pipes are reset, so that a later close is ignored.
            inner.client_receiver = None;
            inner.url_loader = None;
            inner.request_state.request_completed = true;
            inner.request_state.net_error = status.error_code;
            inner.request_state.loaded_from_cache = status.exists_in_cache;
            inner.request_state.completion_status = Some(status);
            // A success without a body pipe breaks the API contract.
            if inner.request_state.net_error == OK && !inner.request_state.body_started {
                inner.request_state.net_error = ERR_UNEXPECTED;
                inner.request_state.completion_status = None;
            }
        }
        self.maybe_complete();
    }
}

impl URLLoaderClient for ClientTarget {
    fn on_receive_early_hints(&self, _early_hints: EarlyHints) {}

    fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
        if let Some(inner) = self.loader.upgrade() {
            Handle(inner).on_receive_response(head, body);
        }
    }

    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        if let Some(inner) = self.loader.upgrade() {
            Handle(inner).on_receive_redirect(redirect_info, head);
        }
    }

    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(inner) = self.loader.upgrade() {
            let progress = inner.borrow().on_upload_progress_callback.clone();
            if let Some(progress) = progress {
                progress(current_position as u64, total_size as u64);
            }
        }
        callback();
    }

    fn on_transfer_size_updated(&self, _transfer_size_diff: i32) {
        record_on_transfer_size_updated_uma(OnTransferSizeUpdatedFrom::kSimpleURLLoaderImpl);
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        if let Some(inner) = self.loader.upgrade() {
            Handle(inner).on_complete(status);
        }
    }
}
