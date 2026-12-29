// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/feed_network_impl.{h,cc}`: the
//! [`FeedNetwork`] that sends the feed requests over the network and forwards
//! the responses.
//!
//! The C++ class uses several services that no crate provides as a class. Each
//! of them is a small trait of this module, with exactly the calls that the
//! C++ makes:
//! - `Delegate`: the language, the account and the offline state.
//! - `FeedIdentityManager`: the primary account, the access token fetch and
//!   the removal of a rejected access token.
//! - `FeedLoaderFactory` and `FeedSimpleLoader`: `network::SimpleURLLoader`
//!   and the shared URL loader factory.
//! - `FeedPrefs`: `PrefService::GetString`.
//! - `GzipCompressor`: `compression::GzipCompress`.
//! - The clock, the system information and the task queue of the services.
//!
//! The command line, the histograms and the metrics reporter are also passed
//! in [`FeedNetworkServices`].
//!
//! Tracing (`TRACE_EVENT`) is left out.
//!
//! Callbacks are `Box<dyn FnOnce(..)>`. A request that is canceled by
//! [`FeedNetwork::cancel_requests`] or by dropping the [`FeedNetworkImpl`] never
//! runs its callback.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_encode, base64url_encode};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::feed::core::proto::v2::wire::feed_query::FeedQuery_RequestReason;
use chromium_proto::components::feed::core::proto::v2::wire::request::Request;
use chromium_proto::components::feed::core::proto::v2::wire::response::Response;
use chromium_proto::wire::Message;
use components_feed_s1::feed_network::{
    FeedNetwork, NetworkRequestMetrics, QueryRequestResult, RawResponse,
};
use components_feed_s1::proto_util::{create_client_info, SysInfo};
use components_feed_s1::types::RequestMetadata;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s3::enums::NetworkRequestType;
use components_signin_s3::feed_feature_list::get_consent_level_needed_for_personalized_feed;
use components_signin_s6::types::{AccountInfo, AccountTokenFetchStatus, NetworkResponseInfo};
use net_base_s2::net_error_list::{ERR_INTERNET_DISCONNECTED, ERR_INVALID_ARGUMENT, ERR_TIMED_OUT};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kAccessTokenFetchTimeout`.
pub fn access_token_fetch_timeout() -> TimeDelta {
    TimeDelta::from_secs_f64(10.0)
}

/// `kClientInfoHeader`.
pub const CLIENT_INFO_HEADER: &str = "search.now.clientinfo-bin";

/// `kApplicationXProtobuf`.
const APPLICATION_X_PROTOBUF: &str = "application/x-protobuf";

/// `kNetworkTimeout`.
fn network_timeout() -> TimeDelta {
    TimeDelta::from_secs_f64(30.0)
}

/// `kDiscoverHost`.
const DISCOVER_HOST: &str = "https://discover-pa.googleapis.com/";

/// The feed preference that holds the host override (`feed::prefs::kHostOverrideHost`).
const HOST_OVERRIDE_HOST_PREF: &str = "feed.host_override.host";

/// `feed::prefs::kDiscoverAPIEndpointOverride`.
const DISCOVER_API_ENDPOINT_OVERRIDE_PREF: &str = "feedv2.actions_endpoint_override";

/// The histograms that the C++ records. Times are recorded in milliseconds.
const TOKEN_FETCH_STATUS_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.TokenFetchStatus";
const TOKEN_DURATION_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.TokenDuration";
const DURATION_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.Duration";
const REQUEST_SIZE_KB_COMPRESSED_HISTOGRAM: &str =
    "ContentSuggestions.Feed.Network.RequestSizeKB.Compressed";
const RESPONSE_SIZE_KB_HISTOGRAM: &str = "ContentSuggestions.Feed.Network.ResponseSizeKB";
const FETCH_TIME_HISTOGRAM: &str = "NewTabPage.Snippets.FetchTime";

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `net::HTTP_UNAUTHORIZED`.
const HTTP_UNAUTHORIZED: i32 = 401;

/// `FeedNetworkImpl::Delegate`: the state of the feed host.
pub trait Delegate {
    /// A string which represents the top locale and region of the device.
    fn get_language_tag(&self) -> String;
    /// The AccountInfo for the signed in user if they are sync-enabled, or empty otherwise.
    fn get_account_info(&self) -> AccountInfo;
    /// Whether the device is offline.
    fn is_offline(&self) -> bool;
}

/// The result of the access token fetch of the feed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessTokenFetchResult {
    /// `GoogleServiceAuthError::state()`, as its numeric value.
    pub error_state: i32,
    /// `AccessTokenInfo::token`. Empty if the fetch failed.
    pub token: String,
}

/// The calls that the feed makes on `signin::IdentityManager`.
pub trait FeedIdentityManager {
    /// `GetPrimaryAccountId(consent)`. Empty if there is no primary account.
    fn primary_account_id(&self, consent: ConsentLevel) -> String;

    /// `RemoveAccessTokenFromCache(account_id, kFeedNetwork, token)`.
    fn remove_access_token_from_cache(&self, account_id: &str, token: &str);

    /// `PrimaryAccountAccessTokenFetcher` for the feed, with the consent level
    /// `consent` and the mode that waits until the account is available. The
    /// callback runs when the fetch finishes. The returned handle keeps the
    /// fetch alive: dropping it cancels the fetch.
    fn fetch_primary_access_token(
        &self,
        consent: ConsentLevel,
        on_done: Box<dyn FnOnce(AccessTokenFetchResult)>,
    ) -> Box<dyn Any>;
}

/// `CompressionUtils::GzipCompress`.
pub trait GzipCompressor {
    /// Returns the gzip stream of `data`.
    fn gzip_compress(&self, data: &[u8]) -> Vec<u8>;
}

/// `PrefService::GetString` for the feed preferences.
pub trait FeedPrefs {
    /// The string preference `path`. Empty if it is not set.
    fn get_string(&self, path: &str) -> String;
}

/// A request that the feed sends, with the fields that `network::ResourceRequest`
/// has in the C++ code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedResourceRequest {
    pub url: GURL,
    pub method: String,
    /// `net::LOAD_BYPASS_CACHE`.
    pub bypass_cache: bool,
    /// `CredentialsMode::kInclude` if true, `kOmit` if false.
    pub include_credentials: bool,
    /// `SiteForCookies::FromUrl(url)`, set only with `include_credentials`.
    pub site_for_cookies: Option<GURL>,
    /// `IsolationInfo::CreateTransient(nullopt)` as the trusted parameters.
    pub transient_isolation: bool,
    pub headers: HttpRequestHeaders,
    /// The traffic annotation tag, `interest_feedv2_send`.
    pub traffic_annotation: &'static str,
}

/// `net::HttpResponseHeaders` as the feed reads it: the status and the header lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResponseHead {
    pub response_code: i32,
    /// `EnumerateHeaderLines` results, in order, as (name, value).
    pub header_lines: Vec<(Vec<u8>, Vec<u8>)>,
}

/// What a finished `network::SimpleURLLoader` reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoaderOutcome {
    /// `NetError()`.
    pub net_error: i32,
    /// `ResponseInfo()`, if the server sent a response head.
    pub response_head: Option<ResponseHead>,
    /// `CompletionStatus()->encoded_data_length`, if there is a completion status.
    pub encoded_data_length: Option<i64>,
    /// The body, if the load succeeded (`std::optional<std::string>` of the callback).
    pub body: Option<Vec<u8>>,
}

/// The `network::SimpleURLLoader` calls that the feed makes.
pub trait FeedSimpleLoader {
    /// `AttachStringForUpload(data, content_type)`.
    fn attach_string_for_upload(&self, body: Vec<u8>, content_type: &str);
    /// `SetAllowHttpErrorResults(allow)`.
    fn set_allow_http_error_results(&self, allow: bool);
    /// `SetTimeoutDuration(timeout)`.
    fn set_timeout_duration(&self, timeout: TimeDelta);
    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie(factory, callback)`. The
    /// callback runs once, when the load completes. Dropping the loader cancels it.
    fn download_to_string_of_unbounded_size(&self, on_complete: Box<dyn FnOnce(LoaderOutcome)>);
}

/// Creates the loaders of the feed. The implementation adds the variations
/// header (`CreateSimpleURLLoaderWithVariationsHeader`), and holds the shared
/// URL loader factory.
pub trait FeedLoaderFactory {
    fn create_loader(
        &self,
        request: FeedResourceRequest,
        signed_in: bool,
    ) -> Rc<dyn FeedSimpleLoader>;
}

/// The services that the feed network uses besides its delegate and identity
/// manager.
#[derive(Clone)]
pub struct FeedNetworkServices {
    /// `PrefService` of the profile.
    pub prefs: Rc<dyn FeedPrefs>,
    /// `base::CommandLine::ForCurrentProcess()`.
    pub command_line: Rc<CommandLine>,
    pub gzip: Rc<dyn GzipCompressor>,
    pub clock: Rc<dyn Clock>,
    pub sys_info: Rc<dyn SysInfo>,
    /// The queue of the sequence that the C++ runs on: the access token timeout is posted to it.
    pub task_queue: TaskQueue,
    /// The histograms that the C++ records.
    pub histograms: Histograms,
    /// `MetricsReporter::NetworkRequestComplete`.
    pub metrics: Rc<dyn NetworkRequestMetrics>,
}

/// The state that every fetch shares with the [`FeedNetworkImpl`].
struct Shared {
    delegate: Rc<dyn Delegate>,
    identity_manager: Rc<dyn FeedIdentityManager>,
    api_key: String,
    loader_factory: Rc<dyn FeedLoaderFactory>,
    services: FeedNetworkServices,
}

/// `FeedNetworkImpl`: the [`FeedNetwork`] that sends the requests.
pub struct FeedNetworkImpl {
    shared: Rc<Shared>,
    /// `pending_requests_`: the fetches that have not completed.
    pending_requests: Rc<RefCell<Vec<Rc<NetworkFetch>>>>,
}

impl FeedNetworkImpl {
    /// `FeedNetworkImpl(delegate, identity_manager, api_key, loader_factory, pref_service)`.
    /// The preferences are in `services.prefs`.
    pub fn new(
        delegate: Rc<dyn Delegate>,
        identity_manager: Rc<dyn FeedIdentityManager>,
        api_key: &str,
        loader_factory: Rc<dyn FeedLoaderFactory>,
        services: FeedNetworkServices,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                delegate,
                identity_manager,
                api_key: api_key.to_owned(),
                loader_factory,
                services,
            }),
            pending_requests: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// `Send(url, request_method, request_body, allow_bless_auth, account_info, headers, callback)`.
    #[allow(clippy::too_many_arguments)]
    fn send(
        &self,
        url: GURL,
        request_method: &str,
        request_body: Vec<u8>,
        allow_bless_auth: bool,
        account_info: &AccountInfo,
        headers: HttpRequestHeaders,
        callback: Box<dyn FnOnce(RawResponse)>,
    ) {
        let fetch = NetworkFetch::new(
            self.shared.clone(),
            url,
            request_method,
            request_body,
            account_info.clone(),
            headers,
            allow_bless_auth,
        );
        self.pending_requests.borrow_mut().push(fetch.clone());

        // If the impl is destroyed, the pending list is gone and the callback
        // does not run, as the C++ fetch is deleted with the impl.
        let pending = Rc::downgrade(&self.pending_requests);
        let fetch_weak = Rc::downgrade(&fetch);
        fetch.start(Box::new(move |raw_response| {
            if let Some(pending) = pending.upgrade() {
                send_complete(&pending, &fetch_weak, callback, raw_response);
            }
        }));
    }

    /// `GetOverriddenUrl(url)`: the host override of the discover API.
    fn get_overridden_url(&self, url: &GURL) -> GURL {
        let mut host_override = self
            .shared
            .services
            .command_line
            .switch_value("feedv2-discover-host-override")
            .to_owned();
        if host_override.is_empty() {
            host_override = self
                .shared
                .services
                .prefs
                .get_string(DISCOVER_API_ENDPOINT_OVERRIDE_PREF);
        }
        if !host_override.is_empty() {
            let override_url = url_parse_s1::gurl(&host_override);
            if override_url.is_valid() {
                return override_scheme_host_port(url, &override_url);
            }
        }
        url.clone()
    }

    /// `CreateApiRequestHeaders(request_metadata)`.
    fn create_api_request_headers(&self, request_metadata: &RequestMetadata) -> HttpRequestHeaders {
        let client_info =
            create_client_info(self.shared.services.sys_info.as_ref(), request_metadata);
        let encoded_client_info = base64_encode(&client_info.encode());
        let mut headers = HttpRequestHeaders::default();
        headers.set_header(
            CLIENT_INFO_HEADER.as_bytes(),
            encoded_client_info.as_bytes(),
        );
        headers
    }
}

impl Drop for FeedNetworkImpl {
    fn drop(&mut self) {
        // The fetches are deleted with the impl, so their callbacks never run.
        let pending = std::mem::take(&mut *self.pending_requests.borrow_mut());
        drop(pending);
    }
}

impl FeedNetwork for FeedNetworkImpl {
    fn metrics(&self) -> Rc<dyn NetworkRequestMetrics> {
        self.shared.services.metrics.clone()
    }

    fn send_query_request(
        &self,
        request_type: NetworkRequestType,
        request: &Request,
        account_info: &AccountInfo,
        callback: Box<dyn FnOnce(QueryRequestResult)>,
    ) {
        let mut url = get_feed_query_url(request.feed_request().feed_query().reason());
        if url.is_empty() {
            callback(QueryRequestResult::default());
            return;
        }

        let binary_proto = request.encode();
        let base64proto = base64url_encode(&binary_proto, true);

        // Override url if requested from internals page.
        let mut host_overridden = false;
        let mut host_override = self
            .shared
            .services
            .prefs
            .get_string(HOST_OVERRIDE_HOST_PREF);
        if host_override.is_empty() {
            host_override = self
                .shared
                .services
                .command_line
                .switch_value("feedv2-host-override")
                .to_owned();
        }

        if !host_override.is_empty() {
            let override_host_url = url_parse_s1::gurl(&host_override);
            if override_host_url.is_valid() {
                let mut replacements = Replacements::<u8>::default();
                replacements.set_scheme_str(override_host_url.scheme());
                replacements.set_host_str(override_host_url.host());
                replacements.set_port_str(override_host_url.port());
                // Allow the host override to also add a prefix for the path. Ignore
                // trailing slashes if they are provided, as the path part of |url| will
                // always include "/".
                let trimmed_path_prefix = trim_trailing_slashes(override_host_url.path());
                let mut replacement_path = trimmed_path_prefix.to_vec();
                replacement_path.extend_from_slice(url.path());
                replacements.set_path_str(&replacement_path);

                url = url.replace_components(&url_parse_s1::Url::default(), &replacements);
                host_overridden = true;
            }
        }

        let url = add_mothership_payload_query_params(
            url,
            &base64proto,
            &self.shared.delegate.get_language_tag(),
        );

        let metrics = self.shared.services.metrics.clone();
        let clock = self.shared.services.clock.clone();
        self.send(
            url,
            "GET",
            Vec::new(),
            host_overridden,
            account_info,
            HttpRequestHeaders::default(),
            Box::new(move |raw_response| {
                parse_and_forward_query_response(
                    metrics.as_ref(),
                    clock.as_ref(),
                    request_type,
                    callback,
                    raw_response,
                );
            }),
        );
    }

    fn send_discover_api_request(
        &self,
        _request_type: NetworkRequestType,
        request_path: &str,
        method: &str,
        request_body: Vec<u8>,
        account_info: &AccountInfo,
        request_metadata: Option<RequestMetadata>,
        callback: Box<dyn FnOnce(RawResponse)>,
    ) {
        let url = self.get_overridden_url(&url_parse_s1::gurl(&format!(
            "{DISCOVER_HOST}{request_path}"
        )));

        let mut headers = match request_metadata {
            Some(request_metadata) => self.create_api_request_headers(&request_metadata),
            None => HttpRequestHeaders::default(),
        };

        // Set the x-response-encoding header to enable compression for DiscoFeed.
        headers.set_header(b"x-response-encoding", b"gzip");

        self.send(
            url,
            method,
            request_body,
            false,
            account_info,
            headers,
            callback,
        );
    }

    fn send_async_data_request(
        &self,
        url: &GURL,
        request_method: &str,
        request_headers: HttpRequestHeaders,
        request_body: Vec<u8>,
        account_info: &AccountInfo,
        callback: Box<dyn FnOnce(RawResponse)>,
    ) {
        let request_url = self.get_overridden_url(url);
        self.send(
            request_url,
            request_method,
            request_body,
            false,
            account_info,
            request_headers,
            callback,
        );
    }

    fn cancel_requests(&self) {
        // The fetches are deleted without running their callbacks.
        let pending = std::mem::take(&mut *self.pending_requests.borrow_mut());
        drop(pending);
    }
}

/// `SendComplete(fetch, callback, raw_response)`: forgets the fetch and runs the callback.
fn send_complete(
    pending: &RefCell<Vec<Rc<NetworkFetch>>>,
    fetch: &Weak<NetworkFetch>,
    callback: Box<dyn FnOnce(RawResponse)>,
    raw_response: RawResponse,
) {
    // The fetch is removed with the borrow released, since dropping it can run code.
    let removed = {
        let mut list = pending.borrow_mut();
        let position = list
            .iter()
            .position(|candidate| std::ptr::eq(Rc::as_ptr(candidate), fetch.as_ptr()));
        debug_assert!(position.is_some(), "the fetch must be pending once");
        position.map(|position| list.remove(position))
    };
    drop(removed);
    callback(raw_response);
}

/// `ParseAndForwardQueryResponse`: reports the request to the metrics, parses
/// the body and runs the callback.
fn parse_and_forward_query_response(
    metrics: &dyn NetworkRequestMetrics,
    clock: &dyn Clock,
    request_type: NetworkRequestType,
    callback: Box<dyn FnOnce(QueryRequestResult)>,
    raw_response: RawResponse,
) {
    let RawResponse {
        response_bytes,
        response_info,
    } = raw_response;
    metrics.network_request_complete(request_type, &response_info);

    let mut result = QueryRequestResult {
        response_info,
        ..QueryRequestResult::default()
    };
    result.response_info.fetch_time_ticks = clock.now_ticks();
    if result.response_info.status_code == HTTP_OK {
        if let Some(response) = parse_length_prefixed_response(&response_bytes) {
            result.response_body = Some(Box::new(response));
        }
    }
    callback(result);
}

/// Parses a `feedwire::Response` that is preceded by its size as a varint. The
/// size is skipped, not checked, as the C++ does.
fn parse_length_prefixed_response(body: &[u8]) -> Option<Response> {
    Response::decode(&body[skip_varint(body)..]).ok()
}

/// Returns the number of bytes of the varint at the start of `data`. A varint
/// that does not end within 10 bytes is consumed up to that point, and then
/// the message starts after it, as the protobuf stream does.
fn skip_varint(data: &[u8]) -> usize {
    for (index, byte) in data.iter().take(10).enumerate() {
        if byte & 0x80 == 0 {
            return index + 1;
        }
    }
    data.len().min(10)
}

/// `AddMothershipPayloadQueryParams(payload, language_tag, url)`.
fn add_mothership_payload_query_params(url: GURL, payload: &str, language_tag: &str) -> GURL {
    let deps = url_parse_s1::Url::default();
    let mut url = append_query_parameter_to(&deps, &url, "reqpld", payload);
    url = append_query_parameter_to(&deps, &url, "fmt", "bin");
    if !language_tag.is_empty() {
        url = append_query_parameter_to(&deps, &url, "hl", language_tag);
    }
    url
}

/// `net::AppendQueryParameter(url, name, value)`.
fn append_query_parameter_to(
    deps: &url_parse_s1::Url<'_>,
    url: &GURL,
    name: &str,
    value: &str,
) -> GURL {
    net_base_s1::url_util::append_query_parameter(deps, url, name, value)
}

/// `GetFeedQueryURL(reason)`. The reasons that the feed does not know give an empty URL.
fn get_feed_query_url(reason: FeedQuery_RequestReason) -> GURL {
    // Add URLs for Bling when it is supported.
    if reason == FeedQuery_RequestReason::SCHEDULED_REFRESH
        || reason == FeedQuery_RequestReason::APP_CLOSE_REFRESH
    {
        return url_parse_s1::gurl(
            "https://www.google.com/httpservice/noretry/TrellisClankService/FeedQuery",
        );
    }
    if reason == FeedQuery_RequestReason::NEXT_PAGE_SCROLL {
        return url_parse_s1::gurl(
            "https://www.google.com/httpservice/retry/TrellisClankService/NextPageQuery",
        );
    }
    if reason == FeedQuery_RequestReason::MANUAL_REFRESH {
        return url_parse_s1::gurl(
            "https://www.google.com/httpservice/retry/TrellisClankService/FeedQuery",
        );
    }
    GURL::default()
}

/// `GetUrlWithoutQuery(url)`.
fn get_url_without_query(url: &GURL) -> GURL {
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_query();
    url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

/// `OverrideUrlSchemeHostPort(url, override_scheme_host_port)`.
fn override_scheme_host_port(url: &GURL, override_scheme_host_port: &GURL) -> GURL {
    let mut replacements = Replacements::<u8>::default();
    replacements.set_scheme_str(override_scheme_host_port.scheme());
    replacements.set_host_str(override_scheme_host_port.host());
    replacements.set_port_str(override_scheme_host_port.port());
    url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

/// `base::TrimString(path, "/", base::TRIM_TRAILING)`.
fn trim_trailing_slashes(path: &[u8]) -> &[u8] {
    let mut end = path.len();
    while end > 0 && path[end - 1] == b'/' {
        end -= 1;
    }
    &path[..end]
}

/// `PopulateRequestBody`: gzips and attaches `request_body` if it is not empty.
/// Returns the compressed size of the request.
fn populate_request_body(
    gzip: &dyn GzipCompressor,
    request_body: &[u8],
    loader: &dyn FeedSimpleLoader,
) -> usize {
    if request_body.is_empty() {
        return 0;
    }
    let compressed_request_body = gzip.gzip_compress(request_body);
    let compressed_size = compressed_request_body.len();
    loader.attach_string_for_upload(compressed_request_body, APPLICATION_X_PROTOBUF);
    compressed_size
}

/// `MakeFailureResponse(status_code, token_fetch_status)`.
fn make_failure_response(
    status_code: i32,
    token_fetch_status: AccountTokenFetchStatus,
) -> RawResponse {
    RawResponse {
        response_bytes: Vec::new(),
        response_info: NetworkResponseInfo {
            status_code,
            account_token_fetch_status: token_fetch_status,
            ..NetworkResponseInfo::default()
        },
    }
}

/// `FeedNetworkImpl::NetworkFetch`: one logical fetch. It fetches an access
/// token first if there is a signed in user, then the URL. The callback runs
/// once, with the response or with an error.
struct NetworkFetch {
    shared: Rc<Shared>,
    weak_self: Weak<NetworkFetch>,
    url: GURL,
    request_method: String,
    request_body: Vec<u8>,
    account_info: AccountInfo,
    headers: HttpRequestHeaders,
    allow_bless_auth: bool,
    /// Set when the fetch is constructed, before the token and the article fetch.
    entire_send_start_ticks: TimeTicks,
    state: RefCell<FetchState>,
}

#[derive(Default)]
struct FetchState {
    access_token: String,
    access_token_fetch_complete: bool,
    /// Dropping the handle cancels the token fetch.
    token_fetcher: Option<Box<dyn Any>>,
    /// Set right before the article fetch, and after the token fetch if there is one.
    loader_only_start_ticks: TimeTicks,
    simple_loader: Option<Rc<dyn FeedSimpleLoader>>,
    done_callback: Option<Box<dyn FnOnce(RawResponse)>>,
}

impl NetworkFetch {
    fn new(
        shared: Rc<Shared>,
        url: GURL,
        request_method: &str,
        request_body: Vec<u8>,
        account_info: AccountInfo,
        headers: HttpRequestHeaders,
        allow_bless_auth: bool,
    ) -> Rc<Self> {
        let entire_send_start_ticks = shared.services.clock.now_ticks();
        Rc::new_cyclic(|weak_self| NetworkFetch {
            shared,
            weak_self: weak_self.clone(),
            url,
            request_method: request_method.to_owned(),
            request_body,
            account_info,
            headers,
            allow_bless_auth,
            entire_send_start_ticks,
            state: RefCell::new(FetchState::default()),
        })
    }

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<NetworkFetch> {
        self.weak_self.clone()
    }

    fn start(&self, done_callback: Box<dyn FnOnce(RawResponse)>) {
        self.state.borrow_mut().done_callback = Some(done_callback);

        if self.shared.delegate.is_offline() {
            self.finish(make_failure_response(
                ERR_INTERNET_DISCONNECTED,
                AccountTokenFetchStatus::Unspecified,
            ));
            return;
        }
        if self.account_info.is_empty() {
            self.start_loader();
            return;
        }

        self.start_access_token_fetch();
    }

    /// Runs the callback, once. The borrow of the state is released first.
    fn finish(&self, raw_response: RawResponse) {
        let done_callback = self.state.borrow_mut().done_callback.take();
        if let Some(done_callback) = done_callback {
            done_callback(raw_response);
        }
    }

    fn start_access_token_fetch(&self) {
        let token_start_ticks = self.shared.services.clock.now_ticks();
        let weak = self.get_weak_ptr();
        let token_fetcher = self.shared.identity_manager.fetch_primary_access_token(
            get_consent_level_needed_for_personalized_feed(),
            Box::new(move |access_token_result| {
                if let Some(fetch) = weak.upgrade() {
                    fetch.access_token_fetch_finished(token_start_ticks, access_token_result);
                }
            }),
        );
        self.state.borrow_mut().token_fetcher = Some(token_fetcher);

        let weak = self.get_weak_ptr();
        let _timeout =
            self.shared
                .services
                .task_queue
                .post_delayed(access_token_fetch_timeout(), move || {
                    if let Some(fetch) = weak.upgrade() {
                        fetch.access_token_timeout();
                    }
                });
    }

    fn access_token_timeout(&self) {
        {
            let mut state = self.state.borrow_mut();
            if state.access_token_fetch_complete {
                return;
            }
            state.access_token_fetch_complete = true;
        }
        self.finish(make_failure_response(
            ERR_TIMED_OUT,
            AccountTokenFetchStatus::TimedOut,
        ));
    }

    fn access_token_fetch_finished(
        &self,
        token_start_ticks: TimeTicks,
        result: AccessTokenFetchResult,
    ) {
        debug_assert!(!self.account_info.is_empty());
        {
            let mut state = self.state.borrow_mut();
            if state.access_token_fetch_complete {
                return;
            }
            state.access_token_fetch_complete = true;
        }

        let histograms = &self.shared.services.histograms;
        histograms.record(TOKEN_FETCH_STATUS_HISTOGRAM, i64::from(result.error_state));
        let token_duration = self.shared.services.clock.now_ticks() - token_start_ticks;
        histograms.record(TOKEN_DURATION_HISTOGRAM, token_duration.in_millis());

        self.state.borrow_mut().access_token = result.token;

        // Abort if the signed-in user doesn't match.
        if self.shared.delegate.get_account_info() != self.account_info {
            self.finish(make_failure_response(
                ERR_INVALID_ARGUMENT,
                AccountTokenFetchStatus::UnexpectedAccount,
            ));
            return;
        }

        self.start_loader();
    }

    fn start_loader(&self) {
        let now = self.shared.services.clock.now_ticks();
        self.state.borrow_mut().loader_only_start_ticks = now;

        let simple_loader = self.make_loader();
        self.state.borrow_mut().simple_loader = Some(simple_loader.clone());

        let weak = self.get_weak_ptr();
        simple_loader.download_to_string_of_unbounded_size(Box::new(move |outcome| {
            if let Some(fetch) = weak.upgrade() {
                fetch.on_simple_loader_complete(outcome);
            }
        }));
    }

    fn make_loader(&self) -> Rc<dyn FeedSimpleLoader> {
        let access_token = self.state.borrow().access_token.clone();

        let mut url = self.url.clone();
        if access_token.is_empty() && !self.shared.api_key.is_empty() {
            url = append_query_parameter_to(
                &url_parse_s1::Url::default(),
                &self.url,
                "key",
                &self.shared.api_key,
            );
        }

        let mut request = FeedResourceRequest {
            url: url.clone(),
            method: self.request_method.clone(),
            bypass_cache: true,
            include_credentials: false,
            site_for_cookies: None,
            transient_isolation: false,
            headers: HttpRequestHeaders::default(),
            traffic_annotation: "interest_feedv2_send",
        };
        if self.allow_bless_auth {
            // Include credentials ONLY if the user has overridden the feed host
            // through the internals page. This allows for some authentication
            // workflows we need for testing.
            request.include_credentials = true;
            request.site_for_cookies = Some(url);
        } else {
            // Otherwise, isolate feed traffic from other requests the browser might
            // be making. This prevents the browser from reusing network connections
            // which may not match the signed-in/out status of the feed.
            request.transient_isolation = true;
        }

        self.set_request_headers(
            !self.request_body.is_empty(),
            &mut request.headers,
            &access_token,
        );

        // Feed is only enabled for regular (non-OTR) profiles.
        let signed_in = !access_token.is_empty();
        let simple_loader = self.shared.loader_factory.create_loader(request, signed_in);
        simple_loader.set_allow_http_error_results(true);
        simple_loader.set_timeout_duration(network_timeout());

        let compressed_size = populate_request_body(
            self.shared.services.gzip.as_ref(),
            &self.request_body,
            simple_loader.as_ref(),
        );
        self.shared.services.histograms.record(
            REQUEST_SIZE_KB_COMPRESSED_HISTOGRAM,
            (compressed_size / 1024) as i64,
        );
        simple_loader
    }

    /// `SetRequestHeaders(has_request_body, request)`.
    fn set_request_headers(
        &self,
        has_request_body: bool,
        request_headers: &mut HttpRequestHeaders,
        access_token: &str,
    ) {
        // content-type in the request header affects server response, so include it
        // even if there's no body.
        request_headers.set_header(b"Content-Type", APPLICATION_X_PROTOBUF.as_bytes());
        if has_request_body {
            request_headers.set_header(b"Content-Encoding", b"gzip");
        }

        request_headers.merge_from(&self.headers);

        if !access_token.is_empty() {
            let token_override = self
                .shared
                .services
                .command_line
                .switch_value("feed-token-override");
            let token = if token_override.is_empty() {
                access_token
            } else {
                token_override
            };
            let mut authorization = b"Bearer ".to_vec();
            authorization.extend_from_slice(token.as_bytes());
            request_headers.set_header(b"Authorization", &authorization);
        }
    }

    /// `OnSimpleLoaderComplete(response)`.
    fn on_simple_loader_complete(&self, outcome: LoaderOutcome) {
        let (access_token, loader_only_start_ticks) = {
            let state = self.state.borrow();
            (state.access_token.clone(), state.loader_only_start_ticks)
        };
        let clock = &self.shared.services.clock;
        let now_ticks = clock.now_ticks();

        let mut response_info = NetworkResponseInfo {
            status_code: outcome.net_error,
            fetch_duration: now_ticks - self.entire_send_start_ticks,
            fetch_time: clock.now(),
            base_request_url: get_url_without_query(&self.url),
            ..NetworkResponseInfo::default()
        };
        if !access_token.is_empty() {
            response_info.account_info = self.account_info.clone();
        }
        response_info.loader_start_time_ticks = loader_only_start_ticks;
        response_info.encoded_size_bytes = outcome
            .encoded_data_length
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or(0);

        if let Some(head) = &outcome.response_head {
            for (name, value) in &head.header_lines {
                // If overriding the feed host, try to grab the Bless nonce. This is
                // strictly informational, and only displayed in snippets-internals.
                if self.allow_bless_auth
                    && name.as_slice() == b"www-authenticate"
                    && response_info.bless_nonce.is_empty()
                {
                    if let Some(pos) = find_subslice(value, b"nonce=\"") {
                        let start = pos + 7;
                        let end = (start + 16).min(value.len());
                        let nonce = &value[start..end];
                        if nonce.len() == 16 {
                            response_info.bless_nonce = nonce.to_vec();
                        }
                    }
                }
                response_info
                    .response_header_names_and_values
                    .push(name.clone());
                response_info
                    .response_header_names_and_values
                    .push(value.clone());
            }
        }

        let mut response_body = Vec::new();
        if let Some(body) = outcome.body {
            if let Some(head) = &outcome.response_head {
                response_info.status_code = head.response_code;
            }
            response_info.response_body_bytes = body.len();
            response_body = body;

            if response_info.status_code == HTTP_UNAUTHORIZED {
                let account_id = self
                    .shared
                    .identity_manager
                    .primary_account_id(ConsentLevel::Signin);
                if !account_id.is_empty() {
                    self.shared
                        .identity_manager
                        .remove_access_token_from_cache(&account_id, &access_token);
                }
            }
        }

        let histograms = &self.shared.services.histograms;
        histograms.record(DURATION_HISTOGRAM, response_info.fetch_duration.in_millis());

        // This histogram purposefully matches name and bucket size used in
        // RemoteSuggestionsFetcherImpl.
        let loader_only_duration = now_ticks - loader_only_start_ticks;
        histograms.record(FETCH_TIME_HISTOGRAM, loader_only_duration.in_millis());

        // The below is true even if there is a protocol error, so this will
        // record response size as long as the request completed.
        if response_info.status_code >= 200 {
            histograms.record(
                RESPONSE_SIZE_KB_HISTOGRAM,
                (response_body.len() / 1024) as i64,
            );
        }

        self.finish(RawResponse {
            response_bytes: response_body,
            response_info,
        });
    }
}

/// Returns the position of the first occurrence of `needle` in `haystack`.
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests;
