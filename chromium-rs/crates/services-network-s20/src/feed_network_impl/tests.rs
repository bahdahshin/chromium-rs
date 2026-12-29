// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`FeedNetworkImpl`], ported from
//! `components/feed/core/v2/feed_network_impl_unittest.cc`, in the same order.
//!
//! The C++ fixture uses the identity test environment, a test URL loader
//! factory, a histogram tester and a mock clock. Here each of them is a fake of
//! one trait of the module: the identity manager, the loader factory and its
//! loaders, the preferences, the metrics reporter and the gzip compressor. The
//! time is the mock clock of the [`TaskQueue`].

use super::*;

use std::cell::{Cell, Ref};
use std::collections::HashMap;

use chromium_base::strings::base64_decode;
use chromium_base::task::RunLoop;
use chromium_proto::components::feed::core::proto::v2::wire::client_info::{
    ClientInfo, ClientInfo_AppType,
};
use chromium_proto::components::feed::core::proto::v2::wire::consistency_token::ConsistencyToken;
use chromium_proto::components::feed::core::proto::v2::wire::feed_action::{
    FeedAction, FeedAction_ClientData,
};
use chromium_proto::components::feed::core::proto::v2::wire::feed_query::{
    FeedQuery, FeedQuery_RequestReason,
};
use chromium_proto::components::feed::core::proto::v2::wire::feed_request::FeedRequest;
use chromium_proto::components::feed::core::proto::v2::wire::request::Request_RequestVersion;
use chromium_proto::components::feed::core::proto::v2::wire::response::Response_ResponseVersion;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_request::UploadActionsRequest;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_response::UploadActionsResponse;
use chromium_proto::components::feed::core::proto::v2::wire::version::Version_BuildType;
use chromium_proto::wire::Message;
use components_feed_s1::feed_network::{
    ApiResult, QueryBackgroundFeedDiscoverApi, UploadActionsDiscoverApi,
};
use components_feed_s1::proto_util::SysInfo;
use components_feed_s1::types::RequestMetadata;
use components_signin_s6::types::DisplayMetrics;
use components_update_client_s1::version::Version;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::State as GaiaErrorState;
use http_util::http_util::assemble_raw_headers;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

const EMAIL: &str = "example@gmail.com";
const GAIA_ID: &str = "gaia-id";
const ACCESS_TOKEN: &str = "access_token";
const API_KEY: &str = "dummy_api_key";
const CLIENT_INFO_HEADER_NAME: &[u8] = b"search.now.clientinfo-bin";

const QUERY_URL: &str = "https://www.google.com/httpservice/retry/TrellisClankService/FeedQuery?reqpld=CAHCPgQSAggB&fmt=bin&hl=en";
const QUERY_URL_WITH_KEY: &str = "https://www.google.com/httpservice/retry/TrellisClankService/FeedQuery?reqpld=CAHCPgQSAggB&fmt=bin&hl=en&key=dummy_api_key";
const QUERY_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.ResponseStatus.FeedQuery";
const UPLOAD_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.ResponseStatus.UploadActions";
const TOKEN_FETCH_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.TokenFetchStatus";
const DURATION_HISTOGRAM_NAME: &str = "ContentSuggestions.Feed.Network.Duration";

/// `net::HTTP_OK` and `net::HTTP_FORBIDDEN`, as the tests use them.
const HTTP_OK_CODE: i32 = 200;
const HTTP_FORBIDDEN_CODE: i32 = 403;

/// `NetworkRequestType::kFeedQuery`'s UMA name, as the metrics reporter writes it.
fn uma_name(request_type: NetworkRequestType) -> &'static str {
    match request_type {
        NetworkRequestType::FeedQuery => "FeedQuery",
        NetworkRequestType::UploadActions => "UploadActions",
        // The tests send no other type to the metrics reporter.
        other => other.cpp_name(),
    }
}

fn spec(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

fn host(url: &GURL) -> String {
    String::from_utf8_lossy(url.host()).into_owned()
}

fn path(url: &GURL) -> String {
    String::from_utf8_lossy(url.path()).into_owned()
}

fn request_metadata() -> RequestMetadata {
    let mut metadata = RequestMetadata::default();
    metadata.chrome_info.version = Version::from_components(vec![1, 2, 3, 4]);
    metadata.chrome_info.channel = Channel::Stable;
    metadata.display_metrics = DisplayMetrics {
        density: 1.0,
        width_pixels: 2,
        height_pixels: 3,
    };
    metadata.language_tag = "en-US".to_owned();
    metadata.client_instance_id = "client_instance_id".to_owned();
    metadata
}

fn get_test_feed_request(reason: FeedQuery_RequestReason) -> Request {
    Request {
        request_version: Some(Request_RequestVersion::FEED_QUERY),
        feed_request: Some(FeedRequest {
            feed_query: Some(FeedQuery {
                reason: Some(reason),
                ..FeedQuery::default()
            }),
            ..FeedRequest::default()
        }),
        ..Request::default()
    }
}

fn get_test_feed_response() -> Response {
    Response {
        response_version: Some(Response_ResponseVersion::FEED_RESPONSE),
        ..Response::default()
    }
}

fn get_test_action_request() -> UploadActionsRequest {
    UploadActionsRequest {
        feed_actions: vec![FeedAction {
            client_data: Some(FeedAction_ClientData {
                duration_ms: Some(123),
                ..FeedAction_ClientData::default()
            }),
            ..FeedAction::default()
        }],
        ..UploadActionsRequest::default()
    }
}

fn get_test_action_response() -> UploadActionsResponse {
    UploadActionsResponse {
        consistency_token: Some(ConsistencyToken {
            token: Some(b"tok".to_vec()),
            ..ConsistencyToken::default()
        }),
        ..UploadActionsResponse::default()
    }
}

/// `net::AppendQueryParameter` in the response body: the varint length, then the body.
fn prepend_response_length(response: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut length = response.len() as u32;
    while length >= 0x80 {
        out.push(((length & 0x7f) as u8) | 0x80);
        length >>= 7;
    }
    out.push(length as u8);
    out.extend_from_slice(response);
    out
}

/// `net::HttpResponseHeaders` of a serialized header block, as the feed reads it.
struct NoResponseHeadersDeps;

impl ResponseHeadersDeps for NoResponseHeadersDeps {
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

/// The response head of a serialized header block.
fn response_head_from_raw(raw: &[u8]) -> ResponseHead {
    let headers = HttpResponseHeaders::new(&NoResponseHeadersDeps, raw);
    let mut header_lines = Vec::new();
    let mut iter = 0;
    while let Some(line) = headers.enumerate_header_lines(&mut iter) {
        header_lines.push(line);
    }
    ResponseHead {
        response_code: headers.response_code(),
        header_lines,
    }
}

/// `CRC-32` of the gzip trailer.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A gzip stream of one final stored block. It is the test stand-in for the
/// zlib compressor, and [`gunzip_stored`] reads it back.
fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len()).unwrap_or(u16::MAX);
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.push(1);
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&(!length).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// Reads a stream that [`gzip_stored`] wrote. Returns `None` for other streams.
fn gunzip_stored(data: &[u8]) -> Option<Vec<u8>> {
    if data.get(0..3)? != [0x1f, 0x8b, 8] || *data.get(10)? != 1 {
        return None;
    }
    let length = u16::from_le_bytes([*data.get(11)?, *data.get(12)?]);
    let inverse = u16::from_le_bytes([*data.get(13)?, *data.get(14)?]);
    if inverse != !length {
        return None;
    }
    let body_end = 15 + usize::from(length);
    let body = data.get(15..body_end)?;
    let trailer = data.get(body_end..body_end + 8)?;
    if u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]) != crc32(body) {
        return None;
    }
    Some(body.to_vec())
}

struct StoredGzip;

impl GzipCompressor for StoredGzip {
    fn gzip_compress(&self, data: &[u8]) -> Vec<u8> {
        gzip_stored(data)
    }
}

/// `feed::Delegate` of the test: English, the primary account and the offline state.
struct TestDelegate {
    identity: Rc<FakeIdentity>,
    offline: Cell<bool>,
}

impl Delegate for TestDelegate {
    fn get_language_tag(&self) -> String {
        "en".to_owned()
    }
    fn get_account_info(&self) -> AccountInfo {
        self.identity.primary_account_info()
    }
    fn is_offline(&self) -> bool {
        self.offline.get()
    }
}

#[derive(Default)]
struct IdentityState {
    primary: Option<AccountInfo>,
    refresh_token: bool,
    automatic_issue: bool,
}

/// The callback of an access token fetch.
type OnTokenDone = Box<dyn FnOnce(AccessTokenFetchResult)>;

/// The callback of a finished load.
type OnLoadComplete = Box<dyn FnOnce(LoaderOutcome)>;

/// One access token fetch of the feed. Dropping the `Rc` cancels the fetch.
struct TokenFetch {
    on_done: RefCell<Option<OnTokenDone>>,
    scheduled: Cell<bool>,
}

/// The identity manager of the test. A fetch completes in a posted task, as in C++.
struct FakeIdentity {
    queue: TaskQueue,
    state: RefCell<IdentityState>,
    fetches: RefCell<Vec<Weak<TokenFetch>>>,
}

impl FakeIdentity {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            state: RefCell::new(IdentityState::default()),
            fetches: RefCell::new(Vec::new()),
        }
    }

    fn primary_account_info(&self) -> AccountInfo {
        self.state.borrow().primary.clone().unwrap_or_default()
    }

    /// `MakePrimaryAccountAvailable`: the account has a refresh token.
    fn make_primary_account_available(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.primary = Some(AccountInfo::new(
                GaiaId::new(GAIA_ID.to_owned()),
                EMAIL.to_owned(),
            ));
            state.refresh_token = true;
        }
        self.issue_pending();
    }

    /// `ClearPrimaryAccount`.
    fn clear_primary_account(&self) {
        let mut state = self.state.borrow_mut();
        state.primary = None;
        state.refresh_token = false;
    }

    /// `RemoveRefreshTokenForPrimaryAccount`.
    fn remove_refresh_token(&self) {
        self.state.borrow_mut().refresh_token = false;
    }

    /// `SetRefreshTokenForPrimaryAccount`.
    fn set_refresh_token(&self) {
        self.state.borrow_mut().refresh_token = true;
        self.issue_pending();
    }

    /// `SetAutomaticIssueOfAccessTokens`.
    fn set_automatic_issue(&self, automatic: bool) {
        self.state.borrow_mut().automatic_issue = automatic;
        self.issue_pending();
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, error_state: GaiaErrorState) {
        self.complete_unscheduled(AccessTokenFetchResult {
            error_state: error_state as i32,
            token: String::new(),
        });
    }

    /// Issues a token to every waiting fetch, if tokens are issued automatically.
    fn issue_pending(&self) {
        let issue = {
            let state = self.state.borrow();
            state.automatic_issue && state.refresh_token && state.primary.is_some()
        };
        if issue {
            self.complete_unscheduled(AccessTokenFetchResult {
                error_state: GaiaErrorState::None as i32,
                token: ACCESS_TOKEN.to_owned(),
            });
        }
    }

    /// Completes, in posted tasks, every fetch that is still alive and not yet completed.
    fn complete_unscheduled(&self, result: AccessTokenFetchResult) {
        let fetches: Vec<Rc<TokenFetch>> = self
            .fetches
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|fetch| !fetch.scheduled.get())
            .collect();
        for fetch in fetches {
            fetch.scheduled.set(true);
            let weak = Rc::downgrade(&fetch);
            let result = result.clone();
            self.queue.post(move || {
                let Some(fetch) = weak.upgrade() else {
                    return;
                };
                let on_done = fetch.on_done.borrow_mut().take();
                if let Some(on_done) = on_done {
                    on_done(result);
                }
            });
        }
    }
}

impl FeedIdentityManager for FakeIdentity {
    fn primary_account_id(&self, _consent: ConsentLevel) -> String {
        if self.state.borrow().primary.is_some() {
            GAIA_ID.to_owned()
        } else {
            String::new()
        }
    }

    fn remove_access_token_from_cache(&self, _account_id: &str, _token: &str) {}

    fn fetch_primary_access_token(
        &self,
        _consent: ConsentLevel,
        on_done: Box<dyn FnOnce(AccessTokenFetchResult)>,
    ) -> Box<dyn Any> {
        let fetch = Rc::new(TokenFetch {
            on_done: RefCell::new(Some(on_done)),
            scheduled: Cell::new(false),
        });
        self.fetches.borrow_mut().push(Rc::downgrade(&fetch));
        self.issue_pending();
        Box::new(fetch)
    }
}

/// The preferences of the test profile.
#[derive(Default)]
struct FakePrefs {
    strings: RefCell<HashMap<String, String>>,
}

impl FakePrefs {
    /// `SetString`.
    fn set_string(&self, path: &str, value: &str) {
        self.strings
            .borrow_mut()
            .insert(path.to_owned(), value.to_owned());
    }
}

impl FeedPrefs for FakePrefs {
    fn get_string(&self, path: &str) -> String {
        self.strings.borrow().get(path).cloned().unwrap_or_default()
    }
}

struct FakeSysInfo;

impl SysInfo for FakeSysInfo {
    fn operating_system_architecture(&self) -> String {
        "x86_64".to_owned()
    }
    fn operating_system_version_numbers(&self) -> (i32, i32, i32) {
        (10, 0, 0)
    }
}

/// `MetricsReporter::NetworkRequestComplete`: the histograms that the feed
/// records for each completed request.
struct FakeMetrics {
    histograms: Histograms,
}

impl NetworkRequestMetrics for FakeMetrics {
    fn network_request_complete(
        &self,
        request_type: NetworkRequestType,
        response_info: &NetworkResponseInfo,
    ) {
        let name = uma_name(request_type);
        self.histograms.record(
            &format!("ContentSuggestions.Feed.Network.ResponseStatus.{name}"),
            i64::from(response_info.status_code),
        );
        self.histograms.record(
            &format!("ContentSuggestions.Feed.Network.Duration.{name}"),
            response_info.fetch_duration.in_millis(),
        );
        self.histograms.record(
            &format!("ContentSuggestions.Feed.Network.CompressedResponseSizeKB.{name}"),
            (response_info.encoded_size_bytes / 1024) as i64,
        );
    }
}

/// A loader of the test. It is started by `download_to_string_of_unbounded_size`.
pub struct FakeLoader {
    weak_self: Weak<FakeLoader>,
    queue: TaskQueue,
    /// The loaders that have been started, shared with the factory.
    started: Rc<RefCell<Vec<Weak<FakeLoader>>>>,
    request: FeedResourceRequest,
    upload: RefCell<Option<(Vec<u8>, String)>>,
    timeout: Cell<Option<TimeDelta>>,
    on_complete: RefCell<Option<OnLoadComplete>>,
    done: Cell<bool>,
}

impl FakeLoader {
    /// Completes the load once. Later completions, such as the timeout, do nothing.
    fn complete(&self, outcome: LoaderOutcome) {
        if self.done.replace(true) {
            return;
        }
        let on_complete = self.on_complete.borrow_mut().take();
        if let Some(on_complete) = on_complete {
            on_complete(outcome);
        }
    }
}

impl FeedSimpleLoader for FakeLoader {
    fn attach_string_for_upload(&self, body: Vec<u8>, content_type: &str) {
        *self.upload.borrow_mut() = Some((body, content_type.to_owned()));
    }

    /// The fake returns the HTTP error responses of the tests as they are, which
    /// is what `SetAllowHttpErrorResults(true)` does.
    fn set_allow_http_error_results(&self, _allow: bool) {}

    fn set_timeout_duration(&self, timeout: TimeDelta) {
        self.timeout.set(Some(timeout));
    }

    fn download_to_string_of_unbounded_size(&self, on_complete: Box<dyn FnOnce(LoaderOutcome)>) {
        *self.on_complete.borrow_mut() = Some(on_complete);
        self.started.borrow_mut().push(self.weak_self.clone());
        if let Some(timeout) = self.timeout.get() {
            let weak = self.weak_self.clone();
            self.queue.post_delayed(timeout, move || {
                if let Some(loader) = weak.upgrade() {
                    loader.complete(LoaderOutcome {
                        net_error: ERR_TIMED_OUT,
                        ..LoaderOutcome::default()
                    });
                }
            });
        }
    }
}

/// The loader factory of the test, and the list of the loads that are pending.
struct FakeLoaders {
    started: Rc<RefCell<Vec<Weak<FakeLoader>>>>,
    queue: TaskQueue,
}

impl FakeLoaders {
    fn new(queue: TaskQueue) -> Self {
        Self {
            started: Rc::new(RefCell::new(Vec::new())),
            queue,
        }
    }

    /// `PendingRequest`s: the started loads that have not completed, in order.
    fn pending(&self) -> Vec<Rc<FakeLoader>> {
        self.started
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|loader| !loader.done.get())
            .collect()
    }

    /// `GetPendingRequest(0)`, and the number of them: the first pending load.
    fn first_pending(&self) -> Option<Rc<FakeLoader>> {
        self.pending().into_iter().next()
    }
}

impl FeedLoaderFactory for FakeLoaders {
    fn create_loader(
        &self,
        request: FeedResourceRequest,
        _signed_in: bool,
    ) -> Rc<dyn FeedSimpleLoader> {
        Rc::new_cyclic(|weak| FakeLoader {
            weak_self: weak.clone(),
            queue: self.queue.clone(),
            started: self.started.clone(),
            request,
            upload: RefCell::new(None),
            timeout: Cell::new(None),
            on_complete: RefCell::new(None),
            done: Cell::new(false),
        })
    }
}

/// What the test sees of a request: its fields and the body that was uploaded.
#[derive(Clone)]
struct SentRequest {
    request: FeedResourceRequest,
    upload: Option<(Vec<u8>, String)>,
}

impl SentRequest {
    fn of(loader: &FakeLoader) -> Self {
        Self {
            request: loader.request.clone(),
            upload: loader.upload.borrow().clone(),
        }
    }
}

/// `CallbackReceiver<T>`: records the one result of a callback.
struct Receiver<T> {
    slot: Rc<RefCell<Option<T>>>,
}

impl<T: 'static> Receiver<T> {
    fn new() -> Self {
        Self {
            slot: Rc::new(RefCell::new(None)),
        }
    }

    fn bind(&self) -> Box<dyn FnOnce(T)> {
        let slot = self.slot.clone();
        Box::new(move |value| {
            *slot.borrow_mut() = Some(value);
        })
    }

    /// `GetResult()`.
    fn get(&self) -> Ref<'_, Option<T>> {
        self.slot.borrow()
    }
}

/// The fixture of `FeedNetworkTest`.
struct Fixture {
    queue: TaskQueue,
    identity: Rc<FakeIdentity>,
    delegate: Rc<TestDelegate>,
    loaders: Rc<FakeLoaders>,
    prefs: Rc<FakePrefs>,
    histograms: Histograms,
    /// The serialized header block of the next responses (`response_headers_`).
    response_headers: RefCell<Option<Vec<u8>>>,
    feed_network: FeedNetworkImpl,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let identity = Rc::new(FakeIdentity::new(queue.clone()));
        let delegate = Rc::new(TestDelegate {
            identity: identity.clone(),
            offline: Cell::new(false),
        });
        let loaders = Rc::new(FakeLoaders::new(queue.clone()));
        let prefs = Rc::new(FakePrefs::default());
        let histograms = Histograms::default();
        let services = FeedNetworkServices {
            prefs: prefs.clone(),
            command_line: Rc::new(CommandLine::default()),
            gzip: Rc::new(StoredGzip),
            clock: Rc::new(queue.clone()),
            sys_info: Rc::new(FakeSysInfo),
            task_queue: queue.clone(),
            histograms: histograms.clone(),
            metrics: Rc::new(FakeMetrics {
                histograms: histograms.clone(),
            }),
        };
        let feed_network = FeedNetworkImpl::new(
            delegate.clone(),
            identity.clone(),
            API_KEY,
            loaders.clone(),
            services,
        );
        let fixture = Self {
            queue,
            identity,
            delegate,
            loaders,
            prefs,
            histograms,
            response_headers: RefCell::new(None),
            feed_network,
        };
        fixture.sign_in();
        fixture
    }

    /// `SignIn()`.
    fn sign_in(&self) {
        self.identity.make_primary_account_available();
        self.identity.set_automatic_issue(true);
    }

    fn account_info(&self) -> AccountInfo {
        self.delegate.get_account_info()
    }

    fn histogram_count(&self, name: &str, sample: i64) -> usize {
        self.histograms.count(name, sample)
    }

    /// Lets the queue run the tasks that are due now.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `FastForwardUntilNoTasksRemain`.
    fn fast_forward_until_no_tasks_remain(&self) {
        RunLoop::default().run(&self.queue);
    }

    fn set_host_override(&self, host: &str) {
        self.prefs.set_string(HOST_OVERRIDE_HOST_PREF, host);
    }

    /// `GetPendingRequestURL()`: the URL of the first pending request, or an empty URL.
    fn pending_request_url(&self) -> GURL {
        self.run_until_idle();
        match self.loaders.first_pending() {
            Some(loader) => loader.request.url.clone(),
            None => GURL::default(),
        }
    }

    /// `Respond(url, response_string, code)`: completes the pending request for `url`.
    fn respond(&self, url: &GURL, body: Vec<u8>, code: i32) {
        let raw = self.response_headers.borrow().clone();
        let head = match raw {
            Some(raw) => response_head_from_raw(&raw),
            None => {
                response_head_from_raw(&assemble_raw_headers(format!("HTTP/1.1 {code}").as_bytes()))
            }
        };
        let loader = self
            .loaders
            .pending()
            .into_iter()
            .find(|loader| spec(&loader.request.url) == spec(url));
        if let Some(loader) = loader {
            loader.complete(LoaderOutcome {
                net_error: 0,
                response_head: Some(head),
                encoded_data_length: Some(0),
                body: Some(body),
            });
        }
    }

    /// `RespondToQueryRequest(string, code)`: the body gets its length in front.
    fn respond_to_query_request_bytes(&self, body: &[u8], code: i32) -> SentRequest {
        self.run_until_idle();
        let loader = self.loaders.first_pending().expect("a pending request");
        let sent = SentRequest::of(&loader);
        expect_no_client_info_header(&sent);
        self.respond(&loader.request.url, prepend_response_length(body), code);
        self.fast_forward_until_no_tasks_remain();
        sent
    }

    /// `RespondToQueryRequest(Response, code)`.
    fn respond_to_query_request(&self, response: &Response, code: i32) -> SentRequest {
        self.respond_to_query_request_bytes(&response.encode(), code)
    }

    /// `RespondToDiscoverRequest(string, code)`: the body is sent as it is.
    fn respond_to_discover_request(&self, body: &[u8], code: i32) -> SentRequest {
        self.run_until_idle();
        let loader = self.loaders.first_pending().expect("a pending request");
        let sent = SentRequest::of(&loader);
        self.respond(&loader.request.url, body.to_vec(), code);
        self.fast_forward_until_no_tasks_remain();
        sent
    }

    /// `RespondToActionRequest(UploadActionsResponse, code)`.
    fn respond_to_action_request(
        &self,
        response: &UploadActionsResponse,
        code: i32,
    ) -> SentRequest {
        let sent = self.respond_to_discover_request(&response.encode(), code);
        expect_has_client_info_header(&sent);
        sent
    }
}

/// `ExpectHasClientInfoHeader`: returns the decoded header.
fn expect_has_client_info_header(sent: &SentRequest) -> ClientInfo {
    let value = sent
        .request
        .headers
        .get_header(CLIENT_INFO_HEADER_NAME)
        .expect("the client info header");
    let text = String::from_utf8(value).expect("base64 text");
    let decoded = base64_decode(&text).expect("base64 client info");
    ClientInfo::decode(&decoded).expect("client info proto")
}

/// `ExpectNoClientInfoHeader`.
fn expect_no_client_info_header(sent: &SentRequest) {
    assert!(!sent.request.headers.has_header(CLIENT_INFO_HEADER_NAME));
}

/// Shorthand for the fixture's feed network.
impl Fixture {
    fn query(&self, request: &Request, account: &AccountInfo) -> Receiver<QueryRequestResult> {
        let receiver = Receiver::new();
        self.feed_network.send_query_request(
            NetworkRequestType::FeedQuery,
            request,
            account,
            receiver.bind(),
        );
        receiver
    }
}

#[test]
fn send_query_request_empty() {
    let fx = Fixture::new();
    let receiver = fx.query(&Request::default(), &fx.account_info());

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(0, result.response_info.status_code);
    assert!(result.response_body.is_none());
}

#[test]
fn send_query_request_sends_valid_request() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    let sent = fx.respond_to_query_request_bytes(b"", HTTP_OK_CODE);

    assert_eq!(spec(&sent.request.url), QUERY_URL);
    assert_eq!(sent.request.method, "GET");
    assert!(!sent.request.headers.has_header(b"content-encoding"));
    assert_eq!(
        sent.request.headers.get_header(b"Authorization"),
        Some(format!("Bearer {ACCESS_TOKEN}").into_bytes())
    );
    assert_eq!(
        fx.histogram_count(QUERY_HISTOGRAM, i64::from(HTTP_OK_CODE)),
        1
    );
    assert!(receiver.get().is_some());
}

#[test]
fn send_query_request_personalized_account_signin() {
    // Request should be signed in if account consent level is kSignin.
    let fx = Fixture::new();
    fx.identity.clear_primary_account();
    fx.sign_in();

    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    let sent = fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    assert_eq!(spec(&sent.request.url), QUERY_URL);
    assert_eq!(sent.request.method, "GET");
    assert!(!sent.request.headers.has_header(b"content-encoding"));
    // Verify that it's a signed-in request.
    assert_eq!(
        sent.request.headers.get_header(b"Authorization"),
        Some(format!("Bearer {ACCESS_TOKEN}").into_bytes())
    );
    assert_eq!(
        fx.histogram_count(QUERY_HISTOGRAM, i64::from(HTTP_OK_CODE)),
        1
    );
    assert!(receiver.get().is_some());
}

#[test]
fn send_query_request_personalized_account_sync() {
    // Request should be signed in if account consent level is kSync.
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    let sent = fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    assert_eq!(spec(&sent.request.url), QUERY_URL);
    assert_eq!(sent.request.method, "GET");
    assert!(!sent.request.headers.has_header(b"content-encoding"));
    assert_eq!(
        sent.request.headers.get_header(b"Authorization"),
        Some(format!("Bearer {ACCESS_TOKEN}").into_bytes())
    );
    assert_eq!(
        fx.histogram_count(QUERY_HISTOGRAM, i64::from(HTTP_OK_CODE)),
        1
    );
    assert!(receiver.get().is_some());
}

#[test]
fn send_query_request_force_signed_out() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &AccountInfo::default(),
    );
    let sent = fx.respond_to_query_request_bytes(b"", HTTP_OK_CODE);

    assert_eq!(spec(&sent.request.url), QUERY_URL_WITH_KEY);
    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(AccountInfo::default(), result.response_info.account_info);
    assert!(!sent.request.headers.has_header(b"Authorization"));
}

#[test]
fn send_query_request_invalid_response() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.respond_to_query_request_bytes(b"invalid", HTTP_OK_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
    assert!(result.response_body.is_none());
}

#[test]
fn send_query_request_receives_response() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
    assert_eq!(
        "https://www.google.com/httpservice/retry/TrellisClankService/FeedQuery",
        spec(&result.response_info.base_request_url)
    );
    assert_ne!(
        chromium_base::time::Time::default(),
        result.response_info.fetch_time
    );
    assert_eq!(fx.account_info(), result.response_info.account_info);
    assert_eq!(
        get_test_feed_response().response_version,
        result
            .response_body
            .as_ref()
            .expect("a body")
            .response_version
    );
}

#[test]
fn send_query_request_ignores_body_for_non_200_response() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_FORBIDDEN_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_FORBIDDEN_CODE, result.response_info.status_code);
    assert!(result.response_body.is_none());
    assert_eq!(
        fx.histogram_count(QUERY_HISTOGRAM, i64::from(HTTP_FORBIDDEN_CODE)),
        1
    );
}

#[test]
fn send_query_request_fails_for_wrong_user() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &AccountInfo::new(
            GaiaId::new("other-gaia".to_owned()),
            "other@foo.com".to_owned(),
        ),
    );
    fx.run_until_idle();
    assert!(fx.loaders.first_pending().is_none());

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(ERR_INVALID_ARGUMENT, result.response_info.status_code);
    assert_eq!(
        AccountTokenFetchStatus::UnexpectedAccount,
        result.response_info.account_token_fetch_status
    );
    assert!(result.response_body.is_none());
    assert_eq!(
        fx.histogram_count(QUERY_HISTOGRAM, i64::from(ERR_INVALID_ARGUMENT)),
        1
    );
}

#[test]
fn cancel_request() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.feed_network.cancel_requests();
    fx.fast_forward_until_no_tasks_remain();

    assert!(receiver.get().is_none());
}

#[test]
fn request_timeout() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.queue.fast_forward_by(TimeDelta::from_secs(30));

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(ERR_TIMED_OUT, result.response_info.status_code);
    assert_eq!(
        1,
        fx.histograms.count(
            DURATION_HISTOGRAM_NAME,
            TimeDelta::from_secs(30).in_millis()
        )
    );
}

#[test]
fn account_token_fetch_timeout() {
    let fx = Fixture::new();
    fx.identity.remove_refresh_token();
    fx.identity.set_automatic_issue(false);

    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.queue
        .fast_forward_by(access_token_fetch_timeout() - TimeDelta::from_secs(1));
    assert!(receiver.get().is_none());

    fx.queue.fast_forward_by(TimeDelta::from_secs(1));

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(
        AccountTokenFetchStatus::TimedOut,
        result.response_info.account_token_fetch_status
    );
    assert_eq!(ERR_TIMED_OUT, result.response_info.status_code);
}

#[test]
fn account_token_refresh_complete_after_fetch_timeout() {
    let fx = Fixture::new();
    fx.identity.set_automatic_issue(false);

    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    // Time-out the token fetch and then complete it.
    fx.queue.fast_forward_by(access_token_fetch_timeout());
    fx.identity.set_automatic_issue(true);
    fx.identity.set_refresh_token();

    // Ensure the fetch failed.
    fx.run_until_idle();
    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(
        AccountTokenFetchStatus::TimedOut,
        result.response_info.account_token_fetch_status
    );
    assert_eq!(ERR_TIMED_OUT, result.response_info.status_code);
}

#[test]
fn account_token_refresh_complete_before_fetch_timeout() {
    let fx = Fixture::new();
    fx.identity.set_automatic_issue(false);

    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    // Time-out the token fetch just after it completes.
    fx.identity.set_automatic_issue(true);
    fx.identity.set_refresh_token();
    fx.queue.fast_forward_by(access_token_fetch_timeout());
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    // Ensure the fetch succeeded.
    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(
        AccountTokenFetchStatus::Unspecified,
        result.response_info.account_token_fetch_status
    );
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
}

#[test]
fn fetch_immediately_aborts_if_offline() {
    // Trying to fetch the token would timeout, but because the device is offline,
    // the fetch quits immediately.
    let fx = Fixture::new();
    fx.identity.remove_refresh_token();
    fx.identity.set_automatic_issue(false);
    fx.delegate.offline.set(true);

    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(
        AccountTokenFetchStatus::Unspecified,
        result.response_info.account_token_fetch_status
    );
    assert_eq!(ERR_INTERNET_DISCONNECTED, result.response_info.status_code);
}

#[test]
fn parallel_requests() {
    let fx = Fixture::new();
    let receiver1 = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    // Make another request with a different URL so Respond() won't affect both
    // requests.
    let receiver2 = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::NEXT_PAGE_SCROLL),
        &fx.account_info(),
    );

    // Respond to both requests, avoiding FastForwardUntilNoTasksRemain until
    // a response is added for both requests.
    fx.run_until_idle();
    assert_eq!(2, fx.loaders.pending().len());
    for i in 0..2 {
        let loader = fx
            .loaders
            .first_pending()
            .unwrap_or_else(|| panic!("for request #{i}"));
        let binary_proto = get_test_feed_response().encode();
        fx.respond(&loader.request.url, binary_proto, HTTP_OK_CODE);
    }
    fx.fast_forward_until_no_tasks_remain();

    assert!(receiver1.get().is_some());
    assert!(receiver2.get().is_some());
}

#[test]
fn should_report_response_status_code() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_FORBIDDEN_CODE);

    assert!(receiver.get().is_some());
    assert_eq!(
        vec![i64::from(HTTP_FORBIDDEN_CODE)],
        fx.histograms.samples(QUERY_HISTOGRAM)
    );
}

#[test]
fn should_include_api_key_for_auth_error() {
    let fx = Fixture::new();
    fx.identity.set_automatic_issue(false);
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    fx.identity
        .respond_with_error(GaiaErrorState::InvalidGaiaCredentials);

    let sent = fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    assert!(spec(&sent.request.url).contains("key=dummy_api_key"));
    assert!(receiver.get().is_some());
    assert_eq!(
        vec![GaiaErrorState::InvalidGaiaCredentials as i64],
        fx.histograms.samples(TOKEN_FETCH_HISTOGRAM)
    );
}

#[test]
fn should_include_api_key_for_no_signed_in_user() {
    let fx = Fixture::new();
    fx.identity.clear_primary_account();
    let _receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );

    let sent = fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    assert!(spec(&sent.request.url).contains("key=dummy_api_key"));
}

#[test]
fn test_duration_histogram() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    let duration = TimeDelta::from_millis(12345);
    fx.queue.fast_forward_by(duration);
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    assert!(receiver.get().is_some());
    assert_eq!(
        1,
        fx.histograms
            .count(DURATION_HISTOGRAM_NAME, duration.in_millis())
    );
}

/// Verify that the kHostOverrideHost pref overrides the feed host
/// and returns the Bless nonce if one sent in the response.
#[test]
fn test_host_override_with_auth_header() {
    let fx = Fixture::new();
    fx.set_host_override("http://www.newhost.com/");
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );
    assert_eq!("www.newhost.com", host(&fx.pending_request_url()));

    *fx.response_headers.borrow_mut() = Some(assemble_raw_headers(
        b"HTTP/1.1 401 Unauthorized\nwww-authenticate: Foo nonce=\"1234123412341234\"\n\n",
    ));
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_FORBIDDEN_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(
        b"1234123412341234".to_vec(),
        result.response_info.bless_nonce
    );
}

#[test]
fn test_host_override_with_path() {
    let fx = Fixture::new();
    fx.set_host_override("http://www.newhost.com/testpath");
    let _receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );

    assert_eq!("www.newhost.com", host(&fx.pending_request_url()));
    assert_eq!(
        "/testpath/httpservice/retry/TrellisClankService/FeedQuery",
        path(&fx.pending_request_url())
    );
}

#[test]
fn test_host_override_with_path_trailing_slash() {
    let fx = Fixture::new();
    fx.set_host_override("http://www.newhost.com/testpath/");
    let _receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::MANUAL_REFRESH),
        &fx.account_info(),
    );

    assert_eq!("www.newhost.com", host(&fx.pending_request_url()));
    assert_eq!(
        "/testpath/httpservice/retry/TrellisClankService/FeedQuery",
        path(&fx.pending_request_url())
    );
}

#[test]
fn send_api_request_upload_actions() {
    let fx = Fixture::new();
    let receiver: Receiver<ApiResult<UploadActionsResponse>> = Receiver::new();
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            request_metadata(),
            receiver.bind(),
        );

    fx.respond_to_action_request(&get_test_action_response(), HTTP_OK_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
    assert!(result.response_body.is_some());
    assert_eq!(
        fx.histogram_count(UPLOAD_HISTOGRAM, i64::from(HTTP_OK_CODE)),
        1
    );
}

#[test]
fn send_api_request_decodes_client_info_with_client_instance_id() {
    let fx = Fixture::new();
    let receiver: Receiver<ApiResult<UploadActionsResponse>> = Receiver::new();
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            request_metadata(),
            receiver.bind(),
        );

    let sent = fx.respond_to_action_request(&get_test_action_response(), HTTP_OK_CODE);
    let client_info = expect_has_client_info_header(&sent);

    assert_eq!(ClientInfo_AppType::CHROME_ANDROID, client_info.app_type());
    assert_eq!(
        Version_BuildType::RELEASE,
        client_info.app_version().build_type()
    );
    assert_eq!(1, client_info.app_version().major());
    assert_eq!(2, client_info.app_version().minor());
    assert_eq!(3, client_info.app_version().build());
    assert_eq!(4, client_info.app_version().revision());
    assert!(!client_info.chrome_client_info().start_surface());
    assert_eq!("client_instance_id", client_info.client_instance_id());
}

#[test]
fn send_api_request_decodes_client_info_with_session_id() {
    let fx = Fixture::new();
    let mut metadata_with_session = request_metadata();
    metadata_with_session.session_id = "session_id".to_owned();
    metadata_with_session.client_instance_id = String::new();

    let receiver: Receiver<ApiResult<UploadActionsResponse>> = Receiver::new();
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            metadata_with_session,
            receiver.bind(),
        );
    let sent = fx.respond_to_action_request(&get_test_action_response(), HTTP_OK_CODE);
    let client_info = expect_has_client_info_header(&sent);

    assert_eq!("session_id", client_info.chrome_client_info().session_id());
    assert_eq!("", client_info.client_instance_id());
}

#[test]
fn send_api_request_upload_actions_fails_for_wrong_user() {
    let fx = Fixture::new();
    let receiver: Receiver<ApiResult<UploadActionsResponse>> = Receiver::new();
    let other_account = AccountInfo::new(
        GaiaId::new("some_other_gaia".to_owned()),
        "some@other.com".to_owned(),
    );
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &other_account,
            request_metadata(),
            receiver.bind(),
        );
    fx.run_until_idle();
    assert!(fx.loaders.first_pending().is_none());

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(ERR_INVALID_ARGUMENT, result.response_info.status_code);
    assert_eq!(
        AccountTokenFetchStatus::UnexpectedAccount,
        result.response_info.account_token_fetch_status
    );
    assert!(result.response_body.is_none());
    assert_eq!(
        fx.histogram_count(UPLOAD_HISTOGRAM, i64::from(ERR_INVALID_ARGUMENT)),
        1
    );
}

#[test]
fn send_api_request_sends_valid_request_upload_actions() {
    let fx = Fixture::new();
    let receiver: Receiver<ApiResult<UploadActionsResponse>> = Receiver::new();
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            request_metadata(),
            receiver.bind(),
        );
    let sent = fx.respond_to_action_request(&get_test_action_response(), HTTP_OK_CODE);

    assert_eq!(
        "https://discover-pa.googleapis.com/v1/actions:upload",
        spec(&sent.request.url)
    );
    assert_eq!(sent.request.method, "POST");
    assert_eq!(
        sent.request.headers.get_header(b"content-encoding"),
        Some(b"gzip".to_vec())
    );
    assert_eq!(
        sent.request.headers.get_header(b"Authorization"),
        Some(format!("Bearer {ACCESS_TOKEN}").into_bytes())
    );

    // Check that the body content is correct. The bytes are unzipped first.
    let (body, _content_type) = sent.upload.clone().expect("an uploaded body");
    let uncompressed = gunzip_stored(&body).expect("a gzip stream");
    assert_eq!(get_test_action_request().encode(), uncompressed);
}

#[test]
fn send_api_request_disco_feed_requests_send_response_encoding_header() {
    let fx = Fixture::new();
    fx.feed_network
        .send_api_request::<QueryBackgroundFeedDiscoverApi>(
            &Request::default(),
            &fx.account_info(),
            request_metadata(),
            Box::new(|_| {}),
        );

    let sent = fx.respond_to_discover_request(b"", HTTP_OK_CODE);
    assert_eq!(
        sent.request.headers.get_header(b"x-response-encoding"),
        Some(b"gzip".to_vec())
    );
}

#[test]
fn test_override_host_does_not_affect_discover_apis() {
    let fx = Fixture::new();
    fx.set_host_override("http://www.newhost.com/");
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            request_metadata(),
            Box::new(|_| {}),
        );

    assert_eq!(
        "https://discover-pa.googleapis.com/v1/actions:upload",
        spec(&fx.pending_request_url())
    );
}

#[test]
fn test_override_discover_endpoint() {
    let fx = Fixture::new();
    fx.prefs.set_string(
        DISCOVER_API_ENDPOINT_OVERRIDE_PREF,
        "http://www.newhost.com/",
    );
    fx.feed_network
        .send_api_request::<UploadActionsDiscoverApi>(
            &get_test_action_request(),
            &fx.account_info(),
            request_metadata(),
            Box::new(|_| {}),
        );

    assert_eq!(
        "http://www.newhost.com/v1/actions:upload",
        spec(&fx.pending_request_url())
    );
}

#[test]
fn app_close_refresh_request_reason_has_url() {
    let fx = Fixture::new();
    let receiver = fx.query(
        &get_test_feed_request(FeedQuery_RequestReason::APP_CLOSE_REFRESH),
        &fx.account_info(),
    );
    fx.respond_to_query_request(&get_test_feed_response(), HTTP_OK_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
    assert_eq!(
        "https://www.google.com/httpservice/noretry/TrellisClankService/FeedQuery",
        spec(&result.response_info.base_request_url)
    );
}

#[test]
fn send_async_data_request() {
    let fx = Fixture::new();
    let receiver: Receiver<RawResponse> = Receiver::new();
    fx.feed_network.send_async_data_request(
        &url_parse_s1::gurl("https://example.com"),
        "POST",
        HttpRequestHeaders::default(),
        b"post data".to_vec(),
        &fx.account_info(),
        receiver.bind(),
    );
    *fx.response_headers.borrow_mut() = Some(assemble_raw_headers(
        b"HTTP/1.1 200 OK\nname1: value1\nname2: value2\n\n",
    ));
    fx.respond_to_discover_request(b"dummy response", HTTP_OK_CODE);

    let result = receiver.get();
    let result = result.as_ref().expect("a result");
    assert_eq!(HTTP_OK_CODE, result.response_info.status_code);
    let expected_response_headers: Vec<Vec<u8>> = vec![
        b"name1".to_vec(),
        b"value1".to_vec(),
        b"name2".to_vec(),
        b"value2".to_vec(),
    ];
    assert_eq!(
        expected_response_headers,
        result.response_info.response_header_names_and_values
    );
    assert_eq!(b"dummy response".to_vec(), result.response_bytes);
}
