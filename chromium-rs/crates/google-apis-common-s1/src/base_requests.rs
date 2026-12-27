// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/base_requests.{h,cc}`.
//!
//! The C++ class `UrlFetchRequestBase` has pure virtual methods that a
//! subclass implements. In Rust these are the trait [`UrlFetchRequestHooks`].
//! The subclass object is an `Rc<dyn UrlFetchRequestHooks>`, which the base
//! holds, so every hook takes `&self` and keeps its own state in cells. The
//! base never holds a borrow of its state while it calls a hook or a callback.
//!
//! [`RequestSender`] is `RequestSender` of `request_sender.h`, which is in no
//! crate. Only the methods that this file calls are here.
//!
//! The Rust object is a handle: [`UrlFetchRequestBase`] holds an `Rc` to the
//! shared state. Callbacks given to the URL loader hold a `Weak`, so once the
//! sender has dropped the request, a late callback does nothing, as a C++
//! `WeakPtr` does.

use crate::api_error_codes::ApiErrorCode;
use crate::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use crate::task_util::create_relay_callback;
use chromium_base::task::TaskQueue;
use chromium_base::value::{JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_NETWORK_CHANGED};
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_request_headers::USER_AGENT;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use std::cell::RefCell;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::thread::ThreadId;
use url_s2::gurl::GURL;

/// `PrepareCallback`: called with the result of `Prepare`.
pub type PrepareCallback = Box<dyn FnOnce(ApiErrorCode)>;

/// `ProgressCallback`: called with the bytes so far and the total.
pub type ProgressCallback = Rc<dyn Fn(i64, i64)>;

/// `GetContentCallback`: called with each part of the body. C++ passes a
/// `unique_ptr<std::string>`, which is always set, so this passes the bytes.
pub type GetContentCallback = Rc<dyn Fn(ApiErrorCode, Vec<u8>, bool)>;

/// `AuthenticatedRequestInterface::ReAuthenticateCallback`.
pub type ReAuthenticateCallback = Rc<dyn Fn(&dyn AuthenticatedRequestInterface)>;

/// `HttpRequestMethod`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HttpRequestMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// `kMaxReAuthenticateAttemptsPerRequest`.
const K_MAX_RE_AUTHENTICATE_ATTEMPTS_PER_REQUEST: i32 = 1;

/// `O_NOFOLLOW`: 0400000 in the generic Linux numbering, which x86, x86-64,
/// Arm and AArch64 use. On other systems no flag is passed here, so a symbolic
/// link at the output path is followed there.
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "x86",
        target_arch = "x86_64",
        target_arch = "arm",
        target_arch = "aarch64"
    )
))]
const O_NOFOLLOW: i32 = 0o400000;
#[cfg(not(all(
    target_os = "linux",
    any(
        target_arch = "x86",
        target_arch = "x86_64",
        target_arch = "arm",
        target_arch = "aarch64"
    )
)))]
const O_NOFOLLOW: i32 = 0;

/// The body kept in memory when the response is saved to a file: 1 MiB.
const K_MAX_STRING_SIZE: usize = 1024 * 1024;

/// The response headers are parsed without the time and content-type
/// helpers. [`UrlFetchRequestBase`] reads only the response code and the raw
/// header block, so those helpers return their empty results, and the
/// histogram of the response code is not recorded.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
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
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// The response code of a response head. A head without headers gives -1,
/// which is what a malformed header block gives.
fn response_code_of(head: &URLResponseHead) -> i32 {
    match head.headers.as_ref() {
        Some(headers) => HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers).response_code(),
        None => -1,
    }
}

/// `GetResponseHeadersAsString`: the raw header block, or a message when the
/// response code is not valid.
pub fn get_response_headers_as_string(response_head: &URLResponseHead) -> Vec<u8> {
    let Some(headers) = response_head.headers.as_ref() else {
        // A head without headers is treated like a malformed header block.
        return b"Response headers are malformed!!".to_vec();
    };
    let parsed = HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers);
    // Check that the response code shows the headers are valid (not malformed)
    // before the headers are read.
    if parsed.response_code() == -1 {
        return b"Response headers are malformed!!".to_vec();
    }
    parsed.raw_headers().to_vec()
}

/// `ExtractReasonFromErrorDetails`: the reason of the first ErrorInfo detail.
fn extract_reason_from_error_details(details: &[Value]) -> Option<String> {
    const ERROR_DETAILS_TYPE_KEY: &str = "@type";
    const ERROR_DETAILS_TYPE_NAME: &str = "type.googleapis.com/google.rpc.ErrorInfo";
    const ERROR_DETAILS_REASON_KEY: &str = "reason";

    for detail in details {
        let Some(dict) = detail.as_dict() else {
            continue;
        };
        if let Some(type_name) = dict.get(ERROR_DETAILS_TYPE_KEY).and_then(Value::as_str) {
            if type_name != ERROR_DETAILS_TYPE_NAME {
                continue;
            }
            if let Some(reason) = dict.get(ERROR_DETAILS_REASON_KEY).and_then(Value::as_str) {
                return Some(reason.to_string());
            }
        }
    }
    None
}

/// `MapJsonErrorToReason`: the reason of the first error in a JSON error body,
/// or `None`. The error message and code are only logged in C++, so they are
/// not read here.
pub fn map_json_error_to_reason(error_body: &[u8]) -> Option<String> {
    const ERROR_KEY: &str = "error";
    const ERROR_ERRORS_KEY: &str = "errors";
    const ERROR_REASON_KEY: &str = "reason";
    const ERROR_DETAILS_KEY: &str = "details";

    let value = parse_json(error_body)?;
    let dictionary = value.as_dict()?;
    let error = dictionary.get(ERROR_KEY).and_then(Value::as_dict)?;

    // Returns the reason of the first error. An empty list gives no reason.
    if let Some(errors) = error.get(ERROR_ERRORS_KEY).and_then(Value::as_list) {
        if let Some(first_error) = errors.first().and_then(Value::as_dict) {
            if let Some(reason) = first_error.get(ERROR_REASON_KEY).and_then(Value::as_str) {
                return Some(reason.to_string());
            }
        }
    }

    // The reason can also be in "details", as https://google.aip.dev/193 says.
    if let Some(details) = error.get(ERROR_DETAILS_KEY).and_then(Value::as_list) {
        if let Some(reason) = extract_reason_from_error_details(details) {
            return Some(reason);
        }
    }
    None
}

/// `ParseJson`: the JSON value with the Chromium extensions (comments and
/// trailing commas), or `None` when the text is not valid. Text that is not
/// UTF-8 is not valid JSON.
pub fn parse_json(json: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(json).ok()?;
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
}

/// `HttpRequestMethodToString`: the method name, as the net constants have it.
pub fn http_request_method_to_string(method: HttpRequestMethod) -> &'static str {
    match method {
        HttpRequestMethod::Get => "GET",
        HttpRequestMethod::Post => "POST",
        HttpRequestMethod::Put => "PUT",
        HttpRequestMethod::Patch => "PATCH",
        HttpRequestMethod::Delete => "DELETE",
    }
}

/// `AuthenticatedRequestInterface`: a request that can be started with an
/// access token and that re-authenticates on a 401.
pub trait AuthenticatedRequestInterface {
    /// Starts the request with `access_token`. The User-Agent header is set to
    /// `custom_user_agent` when it is not empty.
    ///
    /// `callback` is called when re-authentication is needed, for a limited
    /// number of times. It retries by calling `start` again with a new token,
    /// or it calls `on_auth_failed` when no retry is wanted.
    fn start(&self, access_token: &str, custom_user_agent: &str, callback: ReAuthenticateCallback);

    /// Invoked when authentication failed with `code`.
    fn on_auth_failed(&self, code: ApiErrorCode);

    /// A weak pointer to this request. The request may be dropped when it is
    /// cancelled, so asynchronous tasks use this pointer.
    fn get_weak_ptr(&self) -> AuthenticatedRequestWeakPtr;

    /// Cancels the request. The completion callback runs with `ApiErrorCode::CANCELLED`.
    fn cancel(&self);
}

/// `base::WeakPtr<AuthenticatedRequestInterface>`.
#[derive(Clone, Default)]
pub struct AuthenticatedRequestWeakPtr {
    shared: Weak<Shared>,
}

impl AuthenticatedRequestWeakPtr {
    /// The request, if it is still alive.
    pub fn get(&self) -> Option<UrlFetchRequestBase> {
        self.shared
            .upgrade()
            .map(|shared| UrlFetchRequestBase { shared })
    }

    /// Whether the request is still alive.
    pub fn is_alive(&self) -> bool {
        self.shared.strong_count() > 0
    }
}

/// `RequestSender`, as `request_sender.h` declares it. Only the methods that
/// [`UrlFetchRequestBase`] calls are here.
pub trait RequestSender {
    /// The annotation of the traffic that the sender makes.
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag;

    /// The factory that makes the URL loaders, if there is one.
    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>>;

    /// The task queue of the sender's sequence. `Start` and the replies of
    /// callbacks run on it.
    fn task_runner(&self) -> TaskQueue;

    /// The task queue for blocking work, such as file access.
    fn blocking_task_runner(&self) -> TaskQueue;

    /// Called when the request is finished. C++ deletes the request here; this
    /// drops the sender's reference to it.
    fn request_finished(&self, request: &UrlFetchRequestBase);
}

/// The virtual methods of `UrlFetchRequestBase`: a subclass implements these.
pub trait UrlFetchRequestHooks {
    /// `Prepare`: does the asynchronous set-up before the request starts. The
    /// default calls `callback` with `ApiErrorCode::HTTP_SUCCESS`.
    fn prepare(&self, _base: &UrlFetchRequestBase, callback: PrepareCallback) {
        callback(ApiErrorCode::HTTP_SUCCESS);
    }

    /// `GetURL`: the URL of the request.
    fn get_url(&self) -> GURL;

    /// `MapReasonToError`: the error for `code` and the JSON error `reason`.
    fn map_reason_to_error(&self, code: ApiErrorCode, reason: &str) -> ApiErrorCode;

    /// `IsSuccessfulErrorCode`: whether `error` is a success for this API.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool;

    /// `GetRequestType`: the method. The default is GET.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Get
    }

    /// `GetExtraRequestHeaders`: extra headers, as `Name: value` lines.
    fn get_extra_request_headers(&self) -> Vec<String> {
        Vec::new()
    }

    /// `GetExtraCorsExemptRequestHeaders`: extra CORS-exempt headers, as
    /// `Name: value` lines.
    fn get_extra_cors_exempt_request_headers(&self) -> Vec<String> {
        Vec::new()
    }

    /// `GetContentData`: the upload content and its content type. Returns
    /// `true` when both were set.
    fn get_content_data(
        &self,
        _upload_content_type: &mut Vec<u8>,
        _upload_content: &mut Vec<u8>,
    ) -> bool {
        false
    }

    /// `GetContentFile`: a file, or a part of one, to upload. Returns `true`
    /// when all the outputs were set.
    fn get_content_file(
        &self,
        _local_file_path: &mut PathBuf,
        _range_offset: &mut i64,
        _range_length: &mut i64,
        _upload_content_type: &mut Vec<u8>,
    ) -> bool {
        false
    }

    /// `GetOutputFilePath`: the file that the body is saved to, and the
    /// callback for each part of the body. The defaults set nothing.
    fn get_output_file_path(
        &self,
        _local_file_path: &mut PathBuf,
        _get_content_callback: &mut Option<GetContentCallback>,
    ) {
    }

    /// `ProcessURLFetchResults`: called when the request completed without an
    /// authentication error. `response_head` is `None` when the load failed;
    /// then [`UrlFetchRequestBase::get_error_code`] tells why. `response_file`
    /// is the output file, and `response_body` is the body, which is cut to
    /// 1 MiB when the response is saved to a file.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        response_head: Option<&URLResponseHead>,
        response_file: PathBuf,
        response_body: Vec<u8>,
    );

    /// `RunCallbackOnPrematureFailure`: called when the request fails before
    /// the response is processed, with `code`.
    fn run_callback_on_premature_failure(&self, base: &UrlFetchRequestBase, code: ApiErrorCode);
}

/// The file of a download, and the part of the body that is kept in memory.
struct DownloadData {
    output_file: Option<File>,
    output_file_path: PathBuf,
    get_content_callback: Option<GetContentCallback>,
    response_body: Vec<u8>,
    blocking_task_runner: TaskQueue,
}

impl DownloadData {
    fn new(blocking_task_runner: TaskQueue) -> Self {
        Self {
            output_file: None,
            output_file_path: PathBuf::new(),
            get_content_callback: None,
            response_body: Vec::new(),
            blocking_task_runner,
        }
    }
}

impl Drop for DownloadData {
    fn drop(&mut self) {
        // The file is closed on the blocking task runner, as C++ does.
        if let Some(file) = self.output_file.take() {
            let _ = self.blocking_task_runner.post(move || drop(file));
        }
    }
}

/// Opens the output file for writing, creating or truncating it. It is
/// created with mode 0600, and a symbolic link at the path is not followed.
fn open_output_file(path: &std::path::Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(O_NOFOLLOW);
    }
    options.open(path)
}

/// `WriteFileData`: writes `file_data` to the output file, opening it first
/// when it is not open. The first 1 MiB of the body is also kept in memory.
/// Returns `false` when the file could not be opened or written.
fn write_file_data(file_data: Vec<u8>, download_data: &mut DownloadData) -> bool {
    if download_data.output_file.is_none() {
        match open_output_file(&download_data.output_file_path) {
            Ok(file) => download_data.output_file = Some(file),
            Err(_) => return false,
        }
    }
    let written = match download_data.output_file.as_mut() {
        Some(file) => file.write_all(&file_data).is_ok(),
        None => false,
    };
    if !written {
        download_data.output_file = None;
        return false;
    }

    // Even when the response is saved to a file, keep the first 1 MiB so that
    // error information can be read from it.
    if download_data.response_body.len() < K_MAX_STRING_SIZE {
        let room = K_MAX_STRING_SIZE - download_data.response_body.len();
        let bytes_to_copy = file_data.len().min(room);
        download_data
            .response_body
            .extend(file_data.iter().take(bytes_to_copy).copied());
    }
    true
}

/// The state that changes while the request runs.
struct State {
    re_authenticate_callback: Option<ReAuthenticateCallback>,
    re_authenticate_count: i32,
    url_loader: Option<Rc<SimpleURLLoader>>,
    error_code: Option<ApiErrorCode>,
    download_data: Option<Box<DownloadData>>,
    response_content_length: i64,
}

/// The data that the request and its callbacks share.
pub(crate) struct Shared {
    thread: ThreadId,
    sender: Rc<dyn RequestSender>,
    hooks: Rc<dyn UrlFetchRequestHooks>,
    upload_progress_callback: Option<ProgressCallback>,
    download_progress_callback: Option<ProgressCallback>,
    state: RefCell<State>,
}

/// `UrlFetchRequestBase`: a request to a Google API. The subclass gives the
/// details through [`UrlFetchRequestHooks`].
pub struct UrlFetchRequestBase {
    shared: Rc<Shared>,
}

/// The stream consumer of the URL loader. It forwards to the request while the
/// request is alive.
struct StreamConsumer {
    request: Weak<Shared>,
}

impl SimpleURLLoaderStreamConsumer for StreamConsumer {
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        match self.request.upgrade() {
            Some(shared) => UrlFetchRequestBase { shared }.on_data_received(data, resume),
            None => resume(),
        }
    }

    fn on_complete(&mut self, success: bool) {
        if let Some(shared) = self.request.upgrade() {
            UrlFetchRequestBase { shared }.on_complete(success);
        }
    }

    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>) {
        // The request never retries, so C++ NOTREACHED() is not reached. The
        // retry is dropped without running.
        debug_assert!(false, "OnRetry is not reached: the request does not retry");
        drop(start_retry);
    }
}

impl UrlFetchRequestBase {
    /// The constructor: `sender` sends the request, and the progress callbacks
    /// are optional. `hooks` is the subclass.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        hooks: Rc<dyn UrlFetchRequestHooks>,
        upload_progress_callback: Option<ProgressCallback>,
        download_progress_callback: Option<ProgressCallback>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                thread: std::thread::current().id(),
                sender,
                hooks,
                upload_progress_callback,
                download_progress_callback,
                state: RefCell::new(State {
                    re_authenticate_callback: None,
                    re_authenticate_count: 0,
                    url_loader: None,
                    error_code: None,
                    download_data: None,
                    response_content_length: -1,
                }),
            }),
        }
    }

    /// A new handle to the same request.
    fn handle(&self) -> UrlFetchRequestBase {
        UrlFetchRequestBase {
            shared: self.shared.clone(),
        }
    }

    /// An identifier of the request, unique while the request is alive.
    pub fn id(&self) -> usize {
        Rc::as_ptr(&self.shared) as usize
    }

    /// Whether this is called on the thread where the request was made.
    pub fn called_on_valid_thread(&self) -> bool {
        std::thread::current().id() == self.shared.thread
    }

    /// The task queue for blocking work, from the sender.
    pub fn blocking_task_runner(&self) -> TaskQueue {
        self.shared.sender.blocking_task_runner()
    }

    /// Runs `work` on the blocking task queue, then `reply` with its result on
    /// the sender's task queue, as `PostTaskAndReplyWithResult` does.
    fn post_task_and_reply<R: 'static>(
        &self,
        work: impl FnOnce() -> R + 'static,
        reply: impl FnOnce(R) + 'static,
    ) {
        let reply_queue = self.shared.sender.task_runner();
        let _ = self.blocking_task_runner().post(move || {
            let result = work();
            run_task_with_task_runner_for(&reply_queue, move || reply(result));
        });
    }

    /// `Start`: starts the request with `access_token`.
    pub fn start(
        &self,
        access_token: &str,
        custom_user_agent: &str,
        callback: ReAuthenticateCallback,
    ) {
        debug_assert!(self.called_on_valid_thread());
        debug_assert!(!access_token.is_empty());
        debug_assert!(self
            .shared
            .state
            .borrow()
            .re_authenticate_callback
            .is_none());
        let weak = Rc::downgrade(&self.shared);
        let access_token = access_token.to_string();
        let custom_user_agent = custom_user_agent.to_string();
        self.shared.hooks.prepare(
            self,
            Box::new(move |code| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.start_after_prepare(
                        &access_token,
                        &custom_user_agent,
                        callback,
                        code,
                    );
                }
            }),
        );
    }

    /// `StartAfterPrepare`: continues `start` once `Prepare` has completed.
    fn start_after_prepare(
        &self,
        access_token: &str,
        custom_user_agent: &str,
        callback: ReAuthenticateCallback,
        code: ApiErrorCode,
    ) {
        debug_assert!(self.called_on_valid_thread());
        debug_assert!(!access_token.is_empty());
        debug_assert!(self
            .shared
            .state
            .borrow()
            .re_authenticate_callback
            .is_none());

        let url = self.shared.hooks.get_url();
        let error_code = if self.shared.hooks.is_successful_error_code(code) {
            code
        } else if url.is_empty() {
            ApiErrorCode::OTHER_ERROR
        } else {
            ApiErrorCode::HTTP_SUCCESS
        };

        if error_code != ApiErrorCode::HTTP_SUCCESS {
            // Send the error to the callback, but later: callers do not expect
            // the result callback to run synchronously.
            let weak = Rc::downgrade(&self.shared);
            let _ = self.shared.sender.task_runner().post(move || {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.complete_request_with_error(error_code);
                }
            });
            return;
        }

        self.shared.state.borrow_mut().re_authenticate_callback = Some(callback);

        let mut request = ResourceRequest {
            url,
            ..ResourceRequest::default()
        };
        request.method = http_request_method_to_string(self.shared.hooks.get_request_type())
            .as_bytes()
            .to_vec();
        request.load_flags = LOAD_DISABLE_CACHE;
        request.credentials_mode = get_omit_credentials_mode_for_gaia_requests();

        // SetHeader clears the header set and sets one header, so it is only
        // called for the User-Agent, and the other headers are added.
        if !custom_user_agent.is_empty() {
            request
                .headers
                .set_header(USER_AGENT, custom_user_agent.as_bytes());
        }
        request
            .headers
            .add_header_from_string(b"GData-Version: 3.0");
        // `%s` of the token stops at the first NUL, as in C.
        let token_bytes = access_token.as_bytes();
        let token_end = token_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(token_bytes.len());
        let mut authorization = b"Authorization: Bearer ".to_vec();
        authorization.extend_from_slice(token_bytes.get(..token_end).unwrap_or(token_bytes));
        request.headers.add_header_from_string(&authorization);
        for header in self.shared.hooks.get_extra_request_headers() {
            request.headers.add_header_from_string(header.as_bytes());
        }
        for header in self.shared.hooks.get_extra_cors_exempt_request_headers() {
            request
                .cors_exempt_headers
                .add_header_from_string(header.as_bytes());
        }

        let task_runner = self.shared.sender.task_runner();
        let loader = Rc::new(SimpleURLLoader::create(
            task_runner.clone(),
            Box::new(request),
            self.shared.sender.get_traffic_annotation_tag(),
        ));
        loader.set_allow_http_error_results(true);
        self.shared.state.borrow_mut().url_loader = Some(loader.clone());

        let mut download_data = Box::new(DownloadData::new(self.blocking_task_runner()));
        self.shared.hooks.get_output_file_path(
            &mut download_data.output_file_path,
            &mut download_data.get_content_callback,
        );
        if let Some(callback) = download_data.get_content_callback.take() {
            download_data.get_content_callback =
                Some(create_relay_callback(task_runner.clone(), callback));
        }
        self.shared.state.borrow_mut().download_data = Some(download_data);

        // Set upload data if available.
        let mut upload_content_type = Vec::new();
        let mut upload_content = Vec::new();
        if self
            .shared
            .hooks
            .get_content_data(&mut upload_content_type, &mut upload_content)
        {
            loader.attach_string_for_upload(upload_content, Some(upload_content_type.as_slice()));
        } else {
            let mut local_file_path = PathBuf::new();
            let mut range_offset: i64 = 0;
            let mut range_length: i64 = 0;
            if self.shared.hooks.get_content_file(
                &mut local_file_path,
                &mut range_offset,
                &mut range_length,
                &mut upload_content_type,
            ) {
                loader.attach_file_for_upload(
                    local_file_path,
                    Some(upload_content_type.as_slice()),
                    u64::try_from(range_offset).unwrap_or(0),
                    u64::try_from(range_length).unwrap_or(0),
                );
            }
        }

        if let Some(progress_callback) = self.shared.upload_progress_callback.clone() {
            let weak = Rc::downgrade(&self.shared);
            loader.set_on_upload_progress_callback(Rc::new(move |position: u64, total: u64| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.on_upload_progress(
                        &progress_callback,
                        position,
                        total,
                    );
                }
            }));
        }
        if let Some(progress_callback) = self.shared.download_progress_callback.clone() {
            let weak = Rc::downgrade(&self.shared);
            loader.set_on_download_progress_callback(Rc::new(move |current: u64| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }
                        .on_download_progress(&progress_callback, current);
                }
            }));
        }

        let weak = Rc::downgrade(&self.shared);
        loader.set_on_response_started_callback(Box::new(
            move |final_url: &GURL, response_head: &URLResponseHead| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.on_response_started(final_url, response_head);
                }
            },
        ));

        let weak = Rc::downgrade(&self.shared);
        loader.set_redirect_callback(Rc::new(
            move |url_before_redirect: &GURL,
                  redirect_info: &RedirectInfo,
                  response_head: &URLResponseHead,
                  to_be_removed_headers: &mut Vec<String>| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.on_redirect(
                        url_before_redirect,
                        redirect_info,
                        response_head,
                        to_be_removed_headers,
                    );
                }
            },
        ));

        let consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>> =
            Rc::new(RefCell::new(StreamConsumer {
                request: Rc::downgrade(&self.shared),
            }));
        loader.download_as_stream(self.shared.sender.url_loader_factory(), consumer);
    }

    /// `OnRedirect`: a redirect to another origin fails the request. The
    /// response of another origin must not be handled as an API response,
    /// since a URL from it would get the access token on the next request.
    fn on_redirect(
        &self,
        url_before_redirect: &GURL,
        redirect_info: &RedirectInfo,
        _response_head: &URLResponseHead,
        _to_be_removed_headers: &mut Vec<String>,
    ) {
        if url_s3::origin::is_same_origin_with(
            &url_parse_s1::Url::default(),
            url_before_redirect,
            &redirect_info.new_url,
        ) {
            return;
        }
        let loader = self.shared.state.borrow_mut().url_loader.take();
        drop(loader);
        self.complete_request_with_error(ApiErrorCode::OTHER_ERROR);
    }

    /// `OnDownloadProgress`: reports the bytes so far, with the length of the
    /// response.
    fn on_download_progress(&self, progress_callback: &ProgressCallback, current: u64) {
        let total = self.shared.state.borrow().response_content_length;
        progress_callback(current as i64, total);
    }

    /// `OnUploadProgress`: reports the bytes sent, with the length of the
    /// upload.
    fn on_upload_progress(&self, progress_callback: &ProgressCallback, position: u64, total: u64) {
        progress_callback(position as i64, total as i64);
    }

    /// `OnResponseStarted`: remembers the length of the response.
    fn on_response_started(&self, _final_url: &GURL, response_head: &URLResponseHead) {
        self.shared.state.borrow_mut().response_content_length = response_head.content_length;
    }

    /// `OnDataReceived`: passes a part of the body to the callback, and writes
    /// it to the output file when there is one. `resume` continues the loader
    /// and must run once the part is handled.
    fn on_data_received(&self, data: &[u8], resume: Box<dyn FnOnce()>) {
        let (content_callback, first_chunk, writes_file) = {
            let state = self.shared.state.borrow();
            match state.download_data.as_ref() {
                Some(download_data) => (
                    download_data.get_content_callback.clone(),
                    download_data.response_body.is_empty(),
                    !download_data.output_file_path.as_os_str().is_empty(),
                ),
                None => {
                    debug_assert!(false, "OnDataReceived without download data");
                    (None, false, false)
                }
            }
        };
        if self.shared.state.borrow().download_data.is_none() {
            resume();
            return;
        }

        if let Some(callback) = content_callback {
            callback(ApiErrorCode::HTTP_SUCCESS, data.to_vec(), first_chunk);
        }

        if writes_file {
            let Some(mut download_data) = self.shared.state.borrow_mut().download_data.take()
            else {
                resume();
                return;
            };
            let data = data.to_vec();
            let weak = Rc::downgrade(&self.shared);
            self.post_task_and_reply(
                move || {
                    let written = write_file_data(data, &mut download_data);
                    (download_data, written)
                },
                move |(download_data, written): (Box<DownloadData>, bool)| {
                    if let Some(shared) = weak.upgrade() {
                        UrlFetchRequestBase { shared }.on_write_complete(
                            download_data,
                            resume,
                            written,
                        );
                    }
                },
            );
            return;
        }

        if let Some(download_data) = self.shared.state.borrow_mut().download_data.as_mut() {
            download_data.response_body.extend_from_slice(data);
        }
        resume();
    }

    /// `OnWriteComplete`: takes back the download data after the write, and
    /// fails the request when the write failed.
    fn on_write_complete(
        &self,
        download_data: Box<DownloadData>,
        resume: Box<dyn FnOnce()>,
        write_success: bool,
    ) {
        self.shared.state.borrow_mut().download_data = Some(download_data);
        if !write_success {
            let loader = {
                let mut state = self.shared.state.borrow_mut();
                state.error_code = Some(ApiErrorCode::OTHER_ERROR);
                state.url_loader.take()
            };
            // Cancel the request: no loader is left to call OnComplete.
            drop(loader);
            self.on_complete(false);
            return;
        }
        resume();
    }

    /// `OnComplete`: closes the output file on the blocking task runner, then
    /// continues with `on_output_file_closed`.
    fn on_complete(&self, success: bool) {
        let file = self
            .shared
            .state
            .borrow_mut()
            .download_data
            .as_mut()
            .and_then(|download_data| download_data.output_file.take());
        debug_assert!(self.shared.state.borrow().download_data.is_some());
        let weak = Rc::downgrade(&self.shared);
        self.post_task_and_reply(
            move || drop(file),
            move |()| {
                if let Some(shared) = weak.upgrade() {
                    UrlFetchRequestBase { shared }.on_output_file_closed(success);
                }
            },
        );
    }

    /// `OnOutputFileClosed`: sets the error code from the response, and then
    /// processes the result, retries after a 401, or fails with the
    /// authentication error.
    fn on_output_file_closed(&self, _success: bool) {
        debug_assert!(self.shared.state.borrow().download_data.is_some());
        let loader = self.shared.state.borrow().url_loader.clone();

        let error_code = match loader.as_ref() {
            Some(loader) => {
                let response_code = loader.with_response_info(|head| head.map(response_code_of));
                let mut error_code = match response_code {
                    Some(code) => ApiErrorCode(code),
                    None => {
                        if self.net_error() == ERR_NETWORK_CHANGED {
                            ApiErrorCode::NO_CONNECTION
                        } else {
                            ApiErrorCode::OTHER_ERROR
                        }
                    }
                };
                let body = self
                    .shared
                    .state
                    .borrow()
                    .download_data
                    .as_ref()
                    .map(|download_data| download_data.response_body.clone())
                    .unwrap_or_default();
                if !body.is_empty() && !self.shared.hooks.is_successful_error_code(error_code) {
                    if let Some(reason) = map_json_error_to_reason(&body) {
                        error_code = self.shared.hooks.map_reason_to_error(error_code, &reason);
                    }
                }
                error_code
            }
            // The request was cancelled, so the error code is already set.
            None => {
                let code = self.shared.state.borrow().error_code;
                debug_assert!(code.is_some(), "a cancelled request has an error code");
                code.unwrap_or(ApiErrorCode::OTHER_ERROR)
            }
        };
        self.shared.state.borrow_mut().error_code = Some(error_code);

        if error_code == ApiErrorCode::HTTP_UNAUTHORIZED {
            let count = {
                let mut state = self.shared.state.borrow_mut();
                state.re_authenticate_count += 1;
                state.re_authenticate_count
            };
            if count <= K_MAX_RE_AUTHENTICATE_ATTEMPTS_PER_REQUEST {
                // Reset the callback, so that Start can be called again.
                let callback = self
                    .shared
                    .state
                    .borrow_mut()
                    .re_authenticate_callback
                    .take();
                if let Some(callback) = callback {
                    callback(&self.handle());
                }
                return;
            }
            self.on_auth_failed(self.get_error_code());
            return;
        }

        let (output_file_path, response_body) = {
            let mut state = self.shared.state.borrow_mut();
            match state.download_data.as_mut() {
                Some(download_data) => (
                    std::mem::take(&mut download_data.output_file_path),
                    std::mem::take(&mut download_data.response_body),
                ),
                None => (PathBuf::new(), Vec::new()),
            }
        };
        // The derived class processes the result. The loader is kept alive
        // while the response is read, because the loader is held here.
        match loader {
            Some(loader) => loader.with_response_info(|head| {
                self.shared.hooks.process_url_fetch_results(
                    self,
                    head,
                    output_file_path,
                    response_body,
                );
            }),
            None => self.shared.hooks.process_url_fetch_results(
                self,
                None,
                output_file_path,
                response_body,
            ),
        }
    }

    /// `GetErrorCode`: the error code of the finished request.
    pub fn get_error_code(&self) -> ApiErrorCode {
        let code = self.shared.state.borrow().error_code;
        debug_assert!(
            code.is_some(),
            "GetErrorCode is only valid after the load completes"
        );
        code.unwrap_or(ApiErrorCode::OTHER_ERROR)
    }

    /// `NetError`: the net error of the request. `ERR_FAILED` when the request
    /// was cancelled.
    pub fn net_error(&self) -> i32 {
        let loader = self.shared.state.borrow().url_loader.clone();
        match loader {
            Some(loader) => loader.net_error(),
            None => ERR_FAILED,
        }
    }

    /// `OnProcessURLFetchResultsComplete`: called by the subclass when its
    /// processing is done. The sender then finishes the request.
    pub fn on_process_url_fetch_results_complete(&self) {
        self.shared.sender.request_finished(self);
    }

    /// `CompleteRequestWithError`: runs the premature-failure callback, then
    /// the sender finishes the request.
    fn complete_request_with_error(&self, code: ApiErrorCode) {
        self.shared
            .hooks
            .run_callback_on_premature_failure(self, code);
        self.shared.sender.request_finished(self);
    }
}

/// `run_task_with_task_runner` for a closure, used by `post_task_and_reply`.
fn run_task_with_task_runner_for(task_runner: &TaskQueue, task: impl FnOnce() + 'static) {
    crate::task_util::run_task_with_task_runner(task_runner, task);
}

impl AuthenticatedRequestInterface for UrlFetchRequestBase {
    fn start(&self, access_token: &str, custom_user_agent: &str, callback: ReAuthenticateCallback) {
        UrlFetchRequestBase::start(self, access_token, custom_user_agent, callback);
    }

    fn on_auth_failed(&self, code: ApiErrorCode) {
        self.complete_request_with_error(code);
    }

    fn get_weak_ptr(&self) -> AuthenticatedRequestWeakPtr {
        AuthenticatedRequestWeakPtr {
            shared: Rc::downgrade(&self.shared),
        }
    }

    fn cancel(&self) {
        let loader = self.shared.state.borrow_mut().url_loader.take();
        drop(loader);
        self.complete_request_with_error(ApiErrorCode::CANCELLED);
    }
}

#[cfg(test)]
mod tests;
