// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/web_history_service.{h,cc}`.
//!
//! [`WebHistoryService`] queries the Google history servers for the synced
//! history of a signed-in user. Each call creates a [`Request`]. A request
//! fetches an OAuth token, then sends its body with a `SimpleURLLoader`.
//!
//! Ownership: the caller of a query owns its [`Request`], and dropping it
//! cancels the request. A request is shared by an `Rc`, and its callbacks hold
//! `Weak` references to it, so a dropped request never completes. Requests that
//! `ExpireHistory` and the other fire-and-forget calls start are kept by the
//! service until they complete, as the C++ `pending_*_requests_` maps do.
//!
//! Everything that the C++ class takes from other classes is a parameter of
//! [`WebHistoryDeps`], or a trait: see [`WebHistoryIdentityManager`],
//! [`WebHistorySyncService`] and [`WebHistoryEnvironment`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, List, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::components::sync::protocol::history_status::{
    HistoryStatusRequest, HistoryStatusResponse,
};
use chromium_proto::wire::Message;
use components_history_s2::base::sync_util::{
    get_sync_service_url, make_user_agent_for_sync, SyncSystem, VersionInfo,
};
use components_history_s2::history_types::{ExpireHistoryArgs, QueryOptions};
use components_segmentation_platform_s2::web_history_service_observer::WebHistoryServiceObserver;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    IdentityManagerForPrimaryFetcher, Mode, PrimaryAccountAccessTokenFetcher,
};
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_http_s1::http_request_headers::{AUTHORIZATION, USER_AGENT};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    complete_network_traffic_annotation, PartialNetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::{gurl, Url};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kQueryHistoryUrl`.
const QUERY_HISTORY_URL: &str = "https://footprints-pa.googleapis.com/v1/read_chrome_history";
/// `kHistoryDeleteHistoryUrl`.
const HISTORY_DELETE_HISTORY_URL: &str =
    "https://footprints-pa.googleapis.com/v1/delete_chrome_history";
/// `kQueryWebAndAppActivityUrl`.
const QUERY_WEB_AND_APP_ACTIVITY_URL: &str = "https://footprints-pa.googleapis.com/v1/get_facs";
/// `kQueryOtherFormsOfBrowsingHistoryUrlSuffix`.
const QUERY_OTHER_FORMS_OF_BROWSING_HISTORY_URL_SUFFIX: &[u8] = b"/historystatus";
/// `kPostDataMimeType`.
const POST_DATA_MIME_TYPE: &[u8] = b"text/plain";
/// `kSyncProtoMimeType`.
const SYNC_PROTO_MIME_TYPE: &[u8] = b"application/octet-stream";
/// `kMaxRetries`: the maximum number of retries of a `SimpleURLLoader` request.
const MAX_RETRIES: i32 = 1;
/// The `SUPPLEMENTAL_WEB_AND_APP_ACTIVITY` value of the `setting` field.
const SUPPLEMENTAL_WEB_AND_APP_ACTIVITY: i32 = 3;
/// The unique id of the annotation of the requests: the first argument of
/// `net::CompleteNetworkTrafficAnnotation` in C++.
const WEB_HISTORY_SERVICE_ANNOTATION_ID: &str = "web_history_service";
/// The `proto` text of the annotation, as the C++ raw string has it.
const WEB_HISTORY_SERVICE_ANNOTATION_PROTO: &str = r##"
          semantics {
            sender: "Web History"
            destination: GOOGLE_OWNED_SERVICE
            api_service_name: "footprints-pa.googleapis.com"
          }
          policy {
            cookies_allowed: NO
            setting:
              "To disable this feature, users can either sign out or disable "
              "history sync via unchecking 'History' setting under 'Advanced "
              "sync settings."
          }"##;

/// The identity manager calls that the web history service makes. The
/// `IdentityManagerForPrimaryFetcher` methods are the ones that the primary
/// account token fetcher makes.
pub trait WebHistoryIdentityManager: IdentityManagerForPrimaryFetcher {
    /// `IdentityManager::RemoveAccessTokenFromCache(account_id, consumer,
    /// access_token)`.
    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        access_token: &str,
    );
}

/// The sync service calls that the web history service makes.
pub trait WebHistorySyncService {
    /// `SyncService::IsLocalSyncEnabled()`.
    fn is_local_sync_enabled(&self) -> bool;
    /// `SyncService::GetActiveDataTypes()`.
    fn get_active_data_types(&self) -> DataTypeSet;
}

/// What the web history service reads from the process and from the build.
pub trait WebHistoryEnvironment {
    /// `base::CommandLine::ForCurrentProcess()`.
    fn command_line(&self) -> &CommandLine;
    /// `GaiaUrls::GetInstance()->oauth2_chrome_client_id()`. The value is read
    /// on every request, as in C++.
    fn oauth2_chrome_client_id(&self) -> String;
    /// The `version_info` functions of the user agent.
    fn version_info(&self) -> &dyn VersionInfo;
    /// The system of the sync user agent: `CROS` on ChromeOS, `LINUX` here.
    fn sync_system(&self) -> SyncSystem;
}

/// The result of one request, as the `RequestOutcome` UMA histograms record it.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestOutcome {
    /// `kSuccess`.
    Success = 0,
    /// `kInvalidResponse`.
    InvalidResponse = 1,
    /// `kFailure`.
    Failure = 2,
}

/// `WebHistoryService::Request`: one API request.
pub trait Request {
    /// True if the request was started and has not completed yet.
    fn is_pending(&self) -> bool;
    /// The response code of the server. Valid only if the request succeeded.
    fn response_code(&self) -> i32;
    /// The body of the response. A copy, because the body is shared with the
    /// running request.
    fn response_body(&self) -> Vec<u8>;
    /// `SetPostData(post_data)`: the mime type is `text/plain`.
    fn set_post_data(&self, post_data: &[u8]);
    /// `SetPostDataAndType(post_data, mime_type)`.
    fn set_post_data_and_type(&self, post_data: &[u8], mime_type: &[u8]);
    /// `SetUserAgent(user_agent)`.
    fn set_user_agent(&self, user_agent: &[u8]);
    /// `Start()`: begins the request.
    fn start(&self);
    /// The identity of the request. The service keys its pending requests by
    /// it, as C++ keys them by `Request*`.
    fn request_id(&self) -> usize;
}

impl<T: Request + ?Sized> Request for Rc<T> {
    fn is_pending(&self) -> bool {
        (**self).is_pending()
    }
    fn response_code(&self) -> i32 {
        (**self).response_code()
    }
    fn response_body(&self) -> Vec<u8> {
        (**self).response_body()
    }
    fn set_post_data(&self, post_data: &[u8]) {
        (**self).set_post_data(post_data)
    }
    fn set_post_data_and_type(&self, post_data: &[u8], mime_type: &[u8]) {
        (**self).set_post_data_and_type(post_data, mime_type)
    }
    fn set_user_agent(&self, user_agent: &[u8]) {
        (**self).set_user_agent(user_agent)
    }
    fn start(&self) {
        (**self).start()
    }
    fn request_id(&self) -> usize {
        (**self).request_id()
    }
}

/// The request-completion callback. It gets the request and whether it
/// succeeded (`CompletionCallback`).
pub type CompletionCallback = Box<dyn FnOnce(&dyn Request, bool)>;

/// Callback with the result of a call to `QueryHistory()`. The result is
/// `None` on failure (`QueryWebHistoryCallback`).
pub type QueryWebHistoryCallback = Box<dyn FnOnce(&dyn Request, Option<&QueryHistoryResult>)>;

/// `ExpireWebHistoryCallback`.
pub type ExpireWebHistoryCallback = Box<dyn FnOnce(bool)>;

/// `QueryWebAndAppActivityCallback`.
pub type QueryWebAndAppActivityCallback = Box<dyn FnOnce(bool)>;

/// `QueryOtherFormsOfBrowsingHistoryCallback`.
pub type QueryOtherFormsOfBrowsingHistoryCallback = Box<dyn FnOnce(bool)>;

/// One visit of a `QueryHistory()` result. C++ nests it as
/// `WebHistoryService::QueryHistoryResult::Visit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryHistoryVisit {
    pub url: GURL,
    pub title: String,
    pub favicon_url: GURL,
    pub client_id: String,
    pub timestamp: Time,
}

/// `WebHistoryService::QueryHistoryResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryHistoryResult {
    pub visits: Vec<QueryHistoryVisit>,
    pub has_more_results: bool,
}

/// `WebHistoryService::ReadResponse`: the JSON body of a successful response.
/// Returns `None` if the response code is not `200 OK`, or if the body is not
/// a JSON object. C++ logs a warning for the second case; this port does not.
pub fn read_response(request: &dyn Request) -> Option<Dict> {
    if request.response_code() != HttpStatusCode::HTTP_OK.0 {
        return None;
    }
    let body = request.response_body();
    let text = std::str::from_utf8(&body).ok()?;
    match Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::Dict(dict)) => Some(dict),
        _ => None,
    }
}

/// `IsHistorySyncEnabledFromService`.
fn is_history_sync_enabled_from_service(sync_service: &dyn WebHistorySyncService) -> bool {
    !sync_service.is_local_sync_enabled()
        && sync_service
            .get_active_data_types()
            .has(DataType::HistoryDeleteDirectives)
}

/// The response headers of `response_head`, read as the C++ code reads them:
/// the response code, or -1 without headers.
fn response_code_of(response_head: Option<&URLResponseHead>) -> i32 {
    match response_head.and_then(|head| head.headers.as_ref()) {
        Some(headers) => HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers).response_code(),
        None => -1,
    }
}

/// The header deps of a response: a response code needs none of them.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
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

/// `ServerTimeString`: the time in microseconds since the Unix epoch, as a
/// string. Times before the epoch are `"0"`.
fn server_time_string(time: Time) -> String {
    if time < Time::UNIX_EPOCH {
        return "0".to_owned();
    }
    (time - Time::UNIX_EPOCH).in_micros().to_string()
}

/// `BuildPostDataHeader`.
fn build_post_data_header(client_id: &str, version_info: &str) -> Dict {
    let mut header = Dict::new();
    header.insert("application_id".to_owned(), Value::from(client_id));
    if !version_info.is_empty() {
        header.insert("version_info".to_owned(), Value::from(version_info));
    }
    header
}

/// `BuildQueryPostData`. The query text is converted to UTF-8 as `base::Value`
/// converts a `std::u16string`: invalid units become U+FFFD.
fn build_query_post_data(
    client_id: &str,
    text_query: &[u16],
    options: &QueryOptions,
    version_info: &str,
    now: Time,
) -> String {
    let mut request = Dict::new();
    request.insert(
        "header".to_owned(),
        Value::Dict(build_post_data_header(client_id, version_info)),
    );

    // Take `begin_time`, `end_time`, and `max_count` from the original query
    // options. QueryOptions uses an exclusive `end_time` while the API uses it
    // inclusively, so subtract 1us during the conversion.
    let mut lookup = Dict::new();
    lookup.insert("max_num_results".to_owned(), Value::Int(options.max_count));
    let end_time = if options.end_time.is_null() {
        now
    } else {
        std::cmp::min(options.end_time - TimeDelta::from_micros(1), now)
    };
    lookup.insert(
        "max_timestamp_usec".to_owned(),
        Value::from(server_time_string(end_time)),
    );
    if !options.begin_time.is_null() {
        lookup.insert(
            "min_timestamp_usec".to_owned(),
            Value::from(server_time_string(options.begin_time)),
        );
    }
    if !text_query.is_empty() {
        lookup.insert(
            "query".to_owned(),
            Value::from(String::from_utf16_lossy(text_query)),
        );
    }
    if !options.client_ids.is_empty() {
        let client_ids: List = options
            .client_ids
            .iter()
            .map(|client_id| Value::from(client_id.as_str()))
            .collect();
        lookup.insert("client_id".to_owned(), Value::List(client_ids));
    }
    if !options.hostname_suffix.is_empty() {
        lookup.insert(
            "hostname_suffix".to_owned(),
            Value::List(vec![Value::from(options.hostname_suffix.as_str())]),
        );
    }
    request.insert("lookup".to_owned(), Value::List(vec![Value::Dict(lookup)]));
    Value::Dict(request).to_json()
}

/// `BuildGetFacsPostData`.
fn build_get_facs_post_data(client_id: &str, version_info: &str) -> String {
    let mut request = Dict::new();
    request.insert(
        "header".to_owned(),
        Value::Dict(build_post_data_header(client_id, version_info)),
    );
    request.insert(
        "setting".to_owned(),
        Value::Int(SUPPLEMENTAL_WEB_AND_APP_ACTIVITY),
    );
    Value::Dict(request).to_json()
}

/// `CreateDeletion`: the parameters of one deletion. `url` may be invalid,
/// which means a deletion of the whole time range.
fn create_deletion(min_time: &str, max_time: &str, url: &GURL) -> Dict {
    let mut deletion = Dict::new();
    if url.is_valid() {
        deletion.insert(
            "url".to_owned(),
            Value::from(String::from_utf8_lossy(url.spec()).into_owned()),
        );
    }
    deletion.insert("min_timestamp_usec".to_owned(), Value::from(min_time));
    deletion.insert("max_timestamp_usec".to_owned(), Value::from(max_time));
    deletion
}

/// `BuildDeletePostData`. Each expiry gives one deletion per URL, or one
/// deletion of the whole range if it has no URLs. An end time in the future,
/// or an unset one, is `now`.
fn build_delete_post_data(
    client_id: &str,
    expire_list: &[ExpireHistoryArgs],
    version_info: &str,
    now: Time,
) -> String {
    let mut request = Dict::new();
    request.insert(
        "header".to_owned(),
        Value::Dict(build_post_data_header(client_id, version_info)),
    );

    let mut deletions: List = Vec::new();
    for expire in expire_list {
        // Convert the times to server timestamps.
        let min_timestamp = server_time_string(expire.begin_time);
        let mut end_time = expire.end_time;
        if end_time.is_null() || end_time > now {
            end_time = now;
        }
        let max_timestamp = server_time_string(end_time);
        for url in &expire.urls {
            deletions.push(Value::Dict(create_deletion(
                &min_timestamp,
                &max_timestamp,
                url,
            )));
        }
        // If no URLs were specified, delete everything in the time range.
        if expire.urls.is_empty() {
            deletions.push(Value::Dict(create_deletion(
                &min_timestamp,
                &max_timestamp,
                &GURL::default(),
            )));
        }
    }
    request.insert("delete_chrome_history".to_owned(), Value::List(deletions));
    Value::Dict(request).to_json()
}

/// `ParseQueryResponse`. Entries without a URL or a valid timestamp are
/// skipped. The other fields are optional.
fn parse_query_response(response: &Dict) -> QueryHistoryResult {
    let mut result = QueryHistoryResult::default();
    let Some(Value::List(lookups)) = response.get("lookup") else {
        return result;
    };
    let Some(Value::Dict(lookup_dict)) = lookups.first() else {
        return result;
    };

    // There should be exactly one lookup in the response.
    let Some(Value::List(history_entries)) = lookup_dict.get("chromeHistory") else {
        return result;
    };
    if history_entries.is_empty() {
        return result;
    }

    for entry in history_entries {
        let Value::Dict(entry_dict) = entry else {
            continue;
        };
        // URL and timestamp are required.
        let Some(Value::String(url)) = entry_dict.get("url") else {
            continue;
        };
        let timestamp_usec: i64 = match entry_dict.get("timestamp") {
            Some(Value::String(timestamp_string)) => {
                match chromium_base::strings::string_to_int::<i64>(timestamp_string) {
                    Some(value) => value,
                    None => continue,
                }
            }
            _ => continue,
        };

        // Remaining fields are optional.
        let mut visit = QueryHistoryVisit {
            url: gurl(url),
            ..QueryHistoryVisit::default()
        };
        if let Some(Value::String(title)) = entry_dict.get("title") {
            visit.title = title.clone();
        }
        if let Some(Value::String(favicon_url)) = entry_dict.get("faviconUrl") {
            visit.favicon_url = gurl(favicon_url);
        }
        if let Some(Value::String(client_id)) = entry_dict.get("clientId") {
            visit.client_id = client_id.clone();
        }
        visit.timestamp = Time::UNIX_EPOCH + TimeDelta::from_micros(timestamp_usec);
        result.visits.push(visit);
    }

    result.has_more_results = matches!(lookup_dict.get("hasMoreResults"), Some(Value::Bool(true)));
    result
}

/// `WebHistoryService::RequestImpl`: a request to a history API. It gets an
/// OAuth token first, then sends the request with a `SimpleURLLoader`.
pub struct RequestImpl<I: WebHistoryIdentityManager> {
    identity_manager: Rc<I>,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    clock: Rc<dyn Clock>,
    queue: TaskQueue,
    client_id: String,
    /// The URL of the API endpoint.
    url: GURL,
    /// POST data to be sent with the request (may be empty).
    post_data: RefCell<Option<Vec<u8>>>,
    /// MIME type of the post requests. Defaults to text/plain.
    post_data_mime_type: RefCell<Vec<u8>>,
    /// The user agent header used with this request.
    user_agent: RefCell<Vec<u8>>,
    access_token_fetcher: RefCell<Option<PrimaryAccountAccessTokenFetcher<I>>>,
    /// The current OAuth2 access token.
    access_token: RefCell<String>,
    /// Handles the API request after the OAuth token is acquired.
    simple_url_loader: RefCell<Option<Rc<SimpleURLLoader>>>,
    /// The response code received from the server.
    response_code: Cell<i32>,
    /// The response body received from the server.
    response_body: RefCell<Vec<u8>>,
    /// The number of times this request has already been retried due to
    /// authorization problems.
    auth_retry_count: Cell<i32>,
    /// The callback to execute when the query is complete.
    callback: RefCell<Option<CompletionCallback>>,
    /// True if the request was started and has not yet completed.
    is_pending: Cell<bool>,
    partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
    /// Callbacks hold this, so that a dropped request does not complete.
    weak_self: Weak<Self>,
}

impl<I: WebHistoryIdentityManager> RequestImpl<I> {
    /// `RequestImpl(identity_manager, url_loader_factory, url, callback,
    /// partial_traffic_annotation)`. The request is not started. The `Rc` is the
    /// request: when the last clone is dropped, the request and its loader are
    /// dropped too.
    #[allow(clippy::too_many_arguments)]
    pub fn new_request(
        identity_manager: Rc<I>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        clock: Rc<dyn Clock>,
        queue: TaskQueue,
        client_id: String,
        url: GURL,
        callback: CompletionCallback,
        partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            identity_manager,
            url_loader_factory,
            clock,
            queue,
            client_id,
            url,
            post_data: RefCell::new(None),
            post_data_mime_type: RefCell::new(POST_DATA_MIME_TYPE.to_vec()),
            user_agent: RefCell::new(Vec::new()),
            access_token_fetcher: RefCell::new(None),
            access_token: RefCell::new(String::new()),
            simple_url_loader: RefCell::new(None),
            response_code: Cell::new(0),
            response_body: RefCell::new(Vec::new()),
            auth_retry_count: Cell::new(0),
            callback: RefCell::new(Some(callback)),
            is_pending: Cell::new(false),
            partial_traffic_annotation,
            weak_self: weak.clone(),
        })
    }

    /// `OnAccessTokenFetchComplete`: sends the API request with the token.
    fn on_access_token_fetch_complete(
        &self,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        // Dropped outside the borrow: dropping a fetcher can run code.
        let fetcher = self.access_token_fetcher.borrow_mut().take();
        drop(fetcher);

        if error.state() != State::None {
            self.is_pending.set(false);
            self.run_callback(false);
            // It is valid for the callback to drop the request, so do not
            // access any member below here.
            return;
        }

        debug_assert!(!access_token_info.token.is_empty());
        *self.access_token.borrow_mut() = access_token_info.token.clone();

        // Got an access token: start the actual API request.
        let mut resource_request = ResourceRequest {
            url: self.url.clone(),
            credentials_mode: CredentialsMode::kOmit,
            ..ResourceRequest::default()
        };
        let post_data = self.post_data.borrow().clone();
        resource_request.method = if post_data.is_some() {
            b"POST".to_vec()
        } else {
            b"GET".to_vec()
        };
        resource_request.headers.set_header(
            AUTHORIZATION,
            format!("Bearer {}", access_token_info.token).as_bytes(),
        );
        resource_request
            .headers
            .set_header(b"X-Developer-Key", self.client_id.as_bytes());
        let user_agent = self.user_agent.borrow().clone();
        if !user_agent.is_empty() {
            resource_request.headers.set_header(USER_AGENT, &user_agent);
        }

        let traffic_annotation = complete_network_traffic_annotation(
            StringLiteralToHash::new(WEB_HISTORY_SERVICE_ANNOTATION_ID),
            &self.partial_traffic_annotation,
            WEB_HISTORY_SERVICE_ANNOTATION_PROTO,
        );
        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            Box::new(resource_request),
            // The mojom tag holds the hash as an unsigned value, as the C++
            // conversion of the int32 hash does.
            MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: traffic_annotation.unique_id_hash_code as u32,
            },
        ));
        if let Some(data) = post_data {
            let mime_type = self.post_data_mime_type.borrow().clone();
            loader.attach_string_for_upload(data, Some(&mime_type));
        }
        loader.set_retry_options(MAX_RETRIES, SimpleURLLoader::RETRY_ON_5XX);
        *self.simple_url_loader.borrow_mut() = Some(loader.clone());

        let weak = self.weak_self.clone();
        loader.download_to_string_of_unbounded_size(
            Some(self.url_loader_factory.clone() as _),
            Box::new(move |response_body: Option<Vec<u8>>| {
                if let Some(request) = weak.upgrade() {
                    request.on_simple_loader_complete(response_body);
                }
            }),
        );
    }

    /// `Start()` of the request. Its body is set before this, as in C++.
    fn start_fetch(&self) {
        let weak = self.weak_self.clone();
        let fetcher = PrimaryAccountAccessTokenFetcher::new_with_callback(
            OAuthConsumerId::WebHistoryService,
            self.identity_manager.clone(),
            Box::new(
                move |error: GoogleServiceAuthError, info: AccessTokenInfo| {
                    if let Some(request) = weak.upgrade() {
                        request.on_access_token_fetch_complete(error, info);
                    }
                },
            ) as TokenCallback,
            Mode::Immediate,
            ConsentLevel::Signin,
            self.clock.clone(),
        );
        *self.access_token_fetcher.borrow_mut() = Some(fetcher);
        self.is_pending.set(true);
    }

    /// `OnSimpleLoaderComplete`. Retries once with a new token if the server
    /// says the token is not valid.
    fn on_simple_loader_complete(&self, response_body: Option<Vec<u8>>) {
        // Dropped outside the borrow, as the loader can run code.
        let loader = self.simple_url_loader.borrow_mut().take();
        let response_code = match loader.as_ref() {
            Some(loader) => loader.with_response_info(response_code_of),
            None => -1,
        };
        drop(loader);
        self.response_code.set(response_code);

        // If the response code indicates that the token might not be valid,
        // invalidate the token and try again.
        if response_code == HttpStatusCode::HTTP_UNAUTHORIZED.0 {
            let retries = self.auth_retry_count.get() + 1;
            self.auth_retry_count.set(retries);
            if retries <= 1 {
                let account_id = self
                    .identity_manager
                    .get_primary_account_id(ConsentLevel::Signin);
                let token = std::mem::take(&mut *self.access_token.borrow_mut());
                self.identity_manager.remove_access_token_from_cache(
                    &account_id,
                    OAuthConsumerId::WebHistoryService,
                    &token,
                );
                self.start_fetch();
                return;
            }
        }

        *self.response_body.borrow_mut() = response_body.unwrap_or_default();
        self.is_pending.set(false);
        self.run_callback(true);
        // It is valid for the callback to drop the request, so do not access
        // any members below here.
    }

    /// Runs the completion callback once, with this request.
    fn run_callback(&self, success: bool) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(self, success);
        }
    }
}

impl<I: WebHistoryIdentityManager> Request for RequestImpl<I> {
    fn is_pending(&self) -> bool {
        self.is_pending.get()
    }

    fn response_code(&self) -> i32 {
        self.response_code.get()
    }

    fn response_body(&self) -> Vec<u8> {
        self.response_body.borrow().clone()
    }

    fn set_post_data(&self, post_data: &[u8]) {
        self.set_post_data_and_type(post_data, POST_DATA_MIME_TYPE);
    }

    fn set_post_data_and_type(&self, post_data: &[u8], mime_type: &[u8]) {
        *self.post_data.borrow_mut() = Some(post_data.to_vec());
        *self.post_data_mime_type.borrow_mut() = mime_type.to_vec();
    }

    fn set_user_agent(&self, user_agent: &[u8]) {
        *self.user_agent.borrow_mut() = user_agent.to_vec();
    }

    fn start(&self) {
        self.start_fetch();
    }

    fn request_id(&self) -> usize {
        self as *const Self as *const () as usize
    }
}

/// Everything that a [`WebHistoryService`] is built from.
pub struct WebHistoryDeps<I: WebHistoryIdentityManager> {
    /// The sync service. `None` means that there is no sync, so the service is
    /// disabled. The service is an observer of it while it is set.
    pub sync_service: Option<Rc<dyn WebHistorySyncService>>,
    /// The identity manager. Must outlive the service.
    pub identity_manager: Rc<I>,
    /// The URL loader factory of the requests.
    pub url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    /// The clock: the current time, and ticks for the token fetcher.
    pub clock: Rc<dyn Clock>,
    /// The queue that the requests run on.
    pub queue: TaskQueue,
    /// The UMA histograms that the service records.
    pub histograms: Histograms,
    /// The process and build values that the service reads.
    pub environment: Rc<dyn WebHistoryEnvironment>,
}

/// A replacement for the C++ virtual `CreateRequest`, which a test subclass
/// overrides. It gets the URL, the completion callback and the annotation.
pub type CreateRequestOverride =
    Rc<dyn Fn(&GURL, CompletionCallback, &PartialNetworkTrafficAnnotationTag) -> Rc<dyn Request>>;

/// `WebHistoryService`: queries and deletes the synced history of the user.
///
/// Its methods panic if the service is not enabled, as the C++ `CHECK`s do.
/// The service is always shared by `Rc`, because its callbacks hold it weakly.
pub struct WebHistoryService<I: WebHistoryIdentityManager> {
    deps: WebHistoryDeps<I>,
    /// Whether the history sync is enabled. Set from the sync service.
    is_enabled: Cell<bool>,
    /// Whether the service still observes the sync service.
    observing_sync: Cell<bool>,
    /// The version info token that the server sent with the last mutation.
    server_version_info: RefCell<String>,
    /// Pending expiration requests, to be canceled if not complete at shutdown.
    pending_expire_requests: RefCell<BTreeMap<usize, Rc<dyn Request>>>,
    /// Pending web and app activity queries.
    pending_web_and_app_activity_requests: RefCell<BTreeMap<usize, Rc<dyn Request>>>,
    /// Pending queries for other forms of browsing history.
    pending_other_forms_of_browsing_history_requests: RefCell<BTreeMap<usize, Rc<dyn Request>>>,
    /// Observers, which are notified of the sync state and of deletions.
    observer_list: ObserverList<RefCell<dyn WebHistoryServiceObserver>>,
    create_request_override: RefCell<Option<CreateRequestOverride>>,
    weak_self: Weak<Self>,
}

impl<I: WebHistoryIdentityManager> WebHistoryService<I> {
    /// `WebHistoryService(sync_service, identity_manager, url_loader_factory)`.
    /// If there is a sync service, the service is enabled when history sync is.
    pub fn new(deps: WebHistoryDeps<I>) -> Rc<Self> {
        let is_enabled = match &deps.sync_service {
            Some(sync_service) => is_history_sync_enabled_from_service(sync_service.as_ref()),
            None => false,
        };
        let observing_sync = deps.sync_service.is_some();
        Rc::new_cyclic(|weak| Self {
            deps,
            is_enabled: Cell::new(is_enabled),
            observing_sync: Cell::new(observing_sync),
            server_version_info: RefCell::new(String::new()),
            pending_expire_requests: RefCell::new(BTreeMap::new()),
            pending_web_and_app_activity_requests: RefCell::new(BTreeMap::new()),
            pending_other_forms_of_browsing_history_requests: RefCell::new(BTreeMap::new()),
            observer_list: ObserverList::default(),
            create_request_override: RefCell::new(None),
            weak_self: weak.clone(),
        })
    }

    /// `AddObserver(observer)`.
    pub fn add_observer(&self, observer: &Rc<RefCell<dyn WebHistoryServiceObserver>>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<RefCell<dyn WebHistoryServiceObserver>>) {
        self.observer_list.remove(observer);
    }

    /// `IsEnabled()`. If this is false, no query may be made: the query
    /// methods panic. The observers are told when it becomes true.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled.get()
    }

    /// `server_version_info_for_test()`.
    pub fn server_version_info_for_test(&self) -> String {
        self.server_version_info.borrow().clone()
    }

    /// Replaces `CreateRequest` for a test, as a test subclass does. The test
    /// gets the same URL, callback and annotation as the request would.
    #[cfg(test)]
    pub(crate) fn set_create_request_override(&self, create_request: CreateRequestOverride) {
        *self.create_request_override.borrow_mut() = Some(create_request);
    }

    /// Sets the value of the `is_enabled_` member, as a test subclass does.
    #[cfg(test)]
    pub(crate) fn set_is_enabled_for_test(&self, enabled: bool) {
        self.is_enabled.set(enabled);
    }

    /// `CreateRequest(url, callback, partial_traffic_annotation)`. Virtual for
    /// testing in C++.
    fn create_request(
        &self,
        url: GURL,
        callback: CompletionCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) -> Rc<dyn Request> {
        let create_request = self.create_request_override.borrow().clone();
        if let Some(create_request) = create_request {
            return create_request(&url, callback, partial_traffic_annotation);
        }
        RequestImpl::new_request(
            self.deps.identity_manager.clone(),
            self.deps.url_loader_factory.clone(),
            self.deps.clock.clone(),
            self.deps.queue.clone(),
            self.deps.environment.oauth2_chrome_client_id(),
            url,
            callback,
            *partial_traffic_annotation,
        )
    }

    /// Starts a request whose handle the service keeps in `pending`, so that
    /// the request is alive until its completion callback runs.
    fn keep_and_start(
        pending: &RefCell<BTreeMap<usize, Rc<dyn Request>>>,
        request: Rc<dyn Request>,
    ) {
        let key = request.request_id();
        pending.borrow_mut().insert(key, request.clone());
        // Started after the insert, and with no borrow held: a request may
        // complete at once.
        request.start();
    }

    /// `QueryHistory(text_query, options, callback, partial_traffic_annotation)`.
    /// The caller owns the request: dropping it cancels the request.
    ///
    /// # Panics
    ///
    /// Panics if the service is not enabled.
    pub fn query_history(
        &self,
        text_query: &[u16],
        options: &QueryOptions,
        callback: QueryWebHistoryCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) -> Box<dyn Request> {
        assert!(self.is_enabled(), "WebHistoryService is not enabled");
        // Wrap the original callback into a generic completion callback.
        let histograms = self.deps.histograms.clone();
        let completion_callback: CompletionCallback = Box::new(move |request, success| {
            query_history_completion_callback(callback, request, success, &histograms);
        });
        let request = self.create_request(
            gurl(QUERY_HISTORY_URL),
            completion_callback,
            partial_traffic_annotation,
        );
        let body = build_query_post_data(
            self.deps.environment.oauth2_chrome_client_id().as_str(),
            text_query,
            options,
            &self.server_version_info.borrow(),
            self.deps.clock.now(),
        );
        request.set_post_data(body.as_bytes());
        request.start();
        Box::new(request)
    }

    /// `ExpireHistory(expire_list, callback, partial_traffic_annotation)`.
    ///
    /// # Panics
    ///
    /// Panics if the service is not enabled.
    pub fn expire_history(
        &self,
        expire_list: &[ExpireHistoryArgs],
        callback: ExpireWebHistoryCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) {
        assert!(self.is_enabled(), "WebHistoryService is not enabled");
        // Wrap the original callback into a generic completion callback. If the
        // service is gone, the callback never runs, as with a weak pointer.
        let weak = self.weak_self.clone();
        let completion_callback: CompletionCallback = Box::new(move |request, success| {
            if let Some(service) = weak.upgrade() {
                service.expire_history_completion_callback(callback, request, success);
            }
        });
        let request = self.create_request(
            gurl(HISTORY_DELETE_HISTORY_URL),
            completion_callback,
            partial_traffic_annotation,
        );
        let body = build_delete_post_data(
            self.deps.environment.oauth2_chrome_client_id().as_str(),
            expire_list,
            &self.server_version_info.borrow(),
            self.deps.clock.now(),
        );
        request.set_post_data(body.as_bytes());
        Self::keep_and_start(&self.pending_expire_requests, request);
    }

    /// `ExpireHistoryBetween(restrict_urls, begin_time, end_time, callback,
    /// partial_traffic_annotation)`.
    ///
    /// # Panics
    ///
    /// Panics if the service is not enabled.
    pub fn expire_history_between(
        &self,
        restrict_urls: &BTreeSet<GURL>,
        begin_time: Time,
        end_time: Time,
        callback: ExpireWebHistoryCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) {
        assert!(self.is_enabled(), "WebHistoryService is not enabled");
        let expire = ExpireHistoryArgs {
            urls: restrict_urls.clone(),
            begin_time,
            end_time,
            ..ExpireHistoryArgs::default()
        };
        self.expire_history(&[expire], callback, partial_traffic_annotation);
    }

    /// `QueryWebAndAppActivity(callback, partial_traffic_annotation)`.
    ///
    /// # Panics
    ///
    /// Panics if the service is not enabled.
    pub fn query_web_and_app_activity(
        &self,
        callback: QueryWebAndAppActivityCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) {
        assert!(self.is_enabled(), "WebHistoryService is not enabled");
        // Wrap the original callback into a generic completion callback.
        let weak = self.weak_self.clone();
        let completion_callback: CompletionCallback = Box::new(move |request, success| {
            if let Some(service) = weak.upgrade() {
                service.query_web_and_app_activity_completion_callback(callback, request, success);
            }
        });
        let request = self.create_request(
            gurl(QUERY_WEB_AND_APP_ACTIVITY_URL),
            completion_callback,
            partial_traffic_annotation,
        );
        let body = build_get_facs_post_data(
            self.deps.environment.oauth2_chrome_client_id().as_str(),
            &self.server_version_info.borrow(),
        );
        request.set_post_data(body.as_bytes());
        Self::keep_and_start(&self.pending_web_and_app_activity_requests, request);
    }

    /// `QueryOtherFormsOfBrowsingHistory(channel, callback,
    /// partial_traffic_annotation)`: asks whether there are other forms of
    /// browsing history on the server.
    ///
    /// # Panics
    ///
    /// Panics if the service is not enabled.
    pub fn query_other_forms_of_browsing_history(
        &self,
        channel: Channel,
        callback: QueryOtherFormsOfBrowsingHistoryCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) {
        assert!(self.is_enabled(), "WebHistoryService is not enabled");
        // Wrap the original callback into a generic completion callback.
        let weak = self.weak_self.clone();
        let completion_callback: CompletionCallback = Box::new(move |request, success| {
            if let Some(service) = weak.upgrade() {
                service.query_other_forms_of_browsing_history_completion_callback(
                    callback, request, success,
                );
            }
        });

        // Find the Sync request URL.
        let environment = self.deps.environment.clone();
        let sync_url = get_sync_service_url(environment.command_line(), channel, None);
        let mut new_path = sync_url.get_path();
        new_path.extend_from_slice(QUERY_OTHER_FORMS_OF_BROWSING_HISTORY_URL_SUFFIX);
        let mut replace_path =
            Replacements::<u8>::new(sync_url.spec(), sync_url.parsed_for_possibly_invalid_spec());
        replace_path.set_path_str(&new_path);
        let url = sync_url.replace_components(&Url::default(), &replace_path);
        debug_assert!(url.is_valid());

        let request = self.create_request(url, completion_callback, partial_traffic_annotation);
        // Set the Sync-specific user agent.
        let user_agent = make_user_agent_for_sync(
            environment.version_info(),
            channel,
            environment.sync_system(),
        );
        request.set_user_agent(user_agent.as_bytes());
        // Set the request protobuf.
        let post_data = HistoryStatusRequest::default().encode();
        request.set_post_data_and_type(&post_data, SYNC_PROTO_MIME_TYPE);
        Self::keep_and_start(
            &self.pending_other_forms_of_browsing_history_requests,
            request,
        );
    }

    /// `ExpireHistoryCompletionCallback`: records the outcome.
    fn expire_history_completion_callback(
        &self,
        callback: ExpireWebHistoryCallback,
        request: &dyn Request,
        success: bool,
    ) {
        let outcome = self.expire_history_completion_callback_impl(callback, request, success);
        self.deps.histograms.record(
            "History.WebHistoryRequestOutcome.ExpireHistory",
            outcome as i64,
        );
    }

    /// `ExpireHistoryCompletionCallbackImpl`.
    fn expire_history_completion_callback_impl(
        &self,
        callback: ExpireWebHistoryCallback,
        request: &dyn Request,
        success: bool,
    ) -> RequestOutcome {
        // Held until the end of the function, as the C++ unique_ptr is.
        let _request_ptr = self
            .pending_expire_requests
            .borrow_mut()
            .remove(&request.request_id());

        if !success {
            callback(false);
            return RequestOutcome::Failure;
        }

        let Some(response) = read_response(request) else {
            callback(false);
            return RequestOutcome::InvalidResponse;
        };

        if let Some(Value::String(version)) = response.get("versionInfo") {
            *self.server_version_info.borrow_mut() = version.clone();
        }

        // Inform the observers about the history deletion.
        self.observer_list.notify(|observer| {
            observer.borrow_mut().on_web_history_deleted();
        });

        callback(true);
        RequestOutcome::Success
    }

    /// `QueryWebAndAppActivityCompletionCallback`: records the outcome.
    fn query_web_and_app_activity_completion_callback(
        &self,
        callback: QueryWebAndAppActivityCallback,
        request: &dyn Request,
        success: bool,
    ) {
        let outcome =
            self.query_web_and_app_activity_completion_callback_impl(callback, request, success);
        self.deps.histograms.record(
            "History.WebHistoryRequestOutcome.QueryWebAndAppActivity",
            outcome as i64,
        );
    }

    /// `QueryWebAndAppActivityCompletionCallbackImpl`.
    fn query_web_and_app_activity_completion_callback_impl(
        &self,
        callback: QueryWebAndAppActivityCallback,
        request: &dyn Request,
        success: bool,
    ) -> RequestOutcome {
        // Held until the end of the function, as the C++ unique_ptr is.
        let _request_ptr = self
            .pending_web_and_app_activity_requests
            .borrow_mut()
            .remove(&request.request_id());

        if !success {
            callback(false);
            return RequestOutcome::Failure;
        }

        let mut enabled: Option<bool> = None;
        if let Some(response) = read_response(request) {
            if let Some(Value::List(facs_setting)) = response.get("facsSetting") {
                if facs_setting.len() == 1 {
                    if let Some(Value::Dict(setting_dict)) = facs_setting.first() {
                        enabled = match setting_dict.get("dataRecordingEnabled") {
                            Some(Value::Bool(value)) => Some(*value),
                            _ => None,
                        };
                    }
                }
            }
        }

        match enabled {
            Some(enabled) => {
                self.deps.histograms.record(
                    "History.WebHistory.QueryWebAndAppActivityResult",
                    i64::from(enabled),
                );
                callback(enabled);
                RequestOutcome::Success
            }
            None => {
                callback(false);
                RequestOutcome::InvalidResponse
            }
        }
    }

    /// `QueryOtherFormsOfBrowsingHistoryCompletionCallback`. It records no
    /// histogram, as in C++.
    fn query_other_forms_of_browsing_history_completion_callback(
        &self,
        callback: QueryOtherFormsOfBrowsingHistoryCallback,
        request: &dyn Request,
        success: bool,
    ) {
        // Held until the end of the function, as the C++ unique_ptr is.
        let _request_ptr = self
            .pending_other_forms_of_browsing_history_requests
            .borrow_mut()
            .remove(&request.request_id());

        let mut has_other_forms_of_browsing_history = false;
        if success && request.response_code() == HttpStatusCode::HTTP_OK.0 {
            if let Ok(history_status) = HistoryStatusResponse::decode(&request.response_body()) {
                has_other_forms_of_browsing_history = history_status.has_derived_data();
            }
        }
        callback(has_other_forms_of_browsing_history);
    }

    /// `Shutdown()`: stops observing the sync service. Requests that are still
    /// pending are cancelled when the service is dropped.
    pub fn shutdown(&self) {
        self.observing_sync.set(false);
    }
}

/// `QueryHistoryCompletionCallback`: records the outcome.
fn query_history_completion_callback(
    callback: QueryWebHistoryCallback,
    request: &dyn Request,
    success: bool,
    histograms: &Histograms,
) {
    let outcome = query_history_completion_callback_impl(callback, request, success, histograms);
    histograms.record(
        "History.WebHistoryRequestOutcome.QueryHistory",
        outcome as i64,
    );
}

/// `QueryHistoryCompletionCallbackImpl`: unpacks the response, calls the
/// callback, and returns the outcome. The result is `None` on failure.
fn query_history_completion_callback_impl(
    callback: QueryWebHistoryCallback,
    request: &dyn Request,
    success: bool,
    histograms: &Histograms,
) -> RequestOutcome {
    if !success {
        callback(request, None);
        return RequestOutcome::Failure;
    }

    let Some(response) = read_response(request) else {
        callback(request, None);
        return RequestOutcome::InvalidResponse;
    };

    let result = parse_query_response(&response);
    // The histogram max of 150 is chosen to match `RESULTS_PER_PAGE` in the
    // history page and `kMaxQueryCount` in the Android bridge.
    histograms.record(
        "History.WebHistory.QueryHistoryResultsCount",
        i64::try_from(result.visits.len()).unwrap_or(i64::MAX),
    );
    callback(request, Some(&result));
    RequestOutcome::Success
}

impl<I: WebHistoryIdentityManager> SyncServiceObserver for WebHistoryService<I> {
    type SyncService = dyn WebHistorySyncService;

    /// `OnStateChanged`: the enabled state follows the sync service, and the
    /// observers are told of it.
    fn on_state_changed(&self, sync_service: &dyn WebHistorySyncService) {
        if !self.observing_sync.get() {
            return;
        }
        let enabled = is_history_sync_enabled_from_service(sync_service);
        self.is_enabled.set(enabled);
        self.observer_list.notify(|observer| {
            observer.borrow_mut().on_web_history_enabled(enabled);
        });
    }

    /// `OnSyncShutdown`: the service observes the sync service only while it
    /// is alive, so this is never called. C++ `NOTREACHED()`.
    fn on_sync_shutdown(&self, _sync_service: &dyn WebHistorySyncService) {
        unreachable!("WebHistoryService observes a sync service that is not shut down");
    }
}

#[cfg(test)]
mod tests;
