// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/endpoint_fetcher/endpoint_fetcher.{h,cc}`: calls an
//! endpoint, with the authentication that the request needs, and returns the
//! response.
//!
//! The C++ uses the identity manager, the URL loader factory and the Mojo
//! classes they return. Here those are behind two traits that the caller
//! supplies: [`AccessTokenSource`] (the primary account and its access tokens,
//! as `signin::PrimaryAccountAccessTokenFetcher` gives them) and
//! [`RequestLoader`] (the `network::SimpleURLLoader` and its factory). The
//! logic of the fetcher is all here: the request that is built, the headers,
//! the authentication, the classification of the response and the redirect
//! policy.
//!
//! Callbacks are run from the trait's implementation, as the C++ runs them
//! from the loader. The fetcher keeps no borrow while it calls out, so a
//! callback may call back into the fetcher.

use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode as NetCredentialsMode, RedirectMode,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;

/// `kNumRetries`.
const NUM_RETRIES: i32 = 3;

/// `kDefaultTimeOut`: 30 seconds, used by the protected constructor.
const DEFAULT_TIME_OUT_MS: i64 = 30_000;

/// `network::SimpleURLLoader::kMaxBoundedStringDownloadSize`: the largest body
/// that the loader reads into a string.
pub const MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize = 5 * 1024 * 1024;

/// `kContentTypeKey`.
pub const CONTENT_TYPE_KEY: &str = "Content-Type";

/// `kDeveloperKey`.
pub const DEVELOPER_KEY: &str = "X-Developer-Key";

/// `net::HttpRequestHeaders::kAuthorization`.
pub const AUTHORIZATION_HEADER: &str = "Authorization";

/// `EndpointFetcher::CredentialsMode`: whether credentials are sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialsMode {
    Omit = 0,
    Include = 1,
}

/// `FetchErrorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchErrorType {
    AuthError = 0,
    NetError = 1,
    ResultParseError = 2,
}

/// `HttpMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HttpMethod {
    Undefined = -1,
    Get = 0,
    Post = 1,
    Delete = 2,
    Put = 3,
}

/// `AuthType`. The C++ names are `CHROME_API_KEY`, `OAUTH` and `NO_AUTH`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AuthType {
    /// Unique identifier to access the Chrome server-side APIs.
    ChromeApiKey,
    /// Authorization protocol to access an API based on account permissions.
    OAuth,
    /// No authentication is used.
    #[default]
    NoAuth,
}

/// `EndpointResponse`: the result of a fetch.
#[derive(Clone, Debug)]
pub struct EndpointResponse {
    /// The body, or the message that replaces it. C++ strings may hold any
    /// bytes, so this is `Vec<u8>`.
    pub response: Vec<u8>,
    /// The HTTP status, or -1 when no response came.
    pub http_status_code: i32,
    pub error_type: Option<FetchErrorType>,
    pub headers: Option<Rc<HttpResponseHeaders>>,
    /// The net error code of the completed request, or `None` when no network
    /// request was made. `net::OK` is 0, so a successful request holds `Some(0)`.
    pub net_error_code: Option<i32>,
}

impl Default for EndpointResponse {
    fn default() -> Self {
        Self {
            response: Vec::new(),
            http_status_code: -1,
            error_type: None,
            headers: None,
            net_error_code: None,
        }
    }
}

/// The callback of `Fetch` and `PerformRequest`.
pub type EndpointFetcherCallback = Box<dyn FnOnce(Box<EndpointResponse>)>;

/// `UploadProgressCallback`: the position and total of an upload.
pub type UploadProgressCallback = Rc<dyn Fn(u64, u64)>;

/// `EndpointFetcher::RequestParams::Header`: one header, its key and value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub key: String,
    pub value: String,
}

impl Header {
    /// Creates a header from `key` and `value`.
    pub fn new(key: &str, value: &str) -> Self {
        Self {
            key: key.to_string(),
            value: value.to_string(),
        }
    }
}

/// A list of headers with the semantics of `net::HttpRequestHeaders`: a name
/// is matched without regard to case, and setting a name replaces its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderList {
    entries: Vec<(String, String)>,
}

impl HeaderList {
    /// `SetHeader`: sets `key` to `value`, replacing an earlier value.
    pub fn set_header(&mut self, key: &str, value: &str) {
        match self.position(key) {
            Some(index) => self.entries[index].1 = value.to_string(),
            None => self.entries.push((key.to_string(), value.to_string())),
        }
    }

    /// `SetHeaderIfMissing`: sets `key` only when it is not set yet.
    pub fn set_header_if_missing(&mut self, key: &str, value: &str) {
        if self.position(key).is_none() {
            self.entries.push((key.to_string(), value.to_string()));
        }
    }

    /// `HasHeader`.
    pub fn has_header(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// `GetHeader`: the value of `key`, if it is set.
    pub fn get_header(&self, key: &str) -> Option<&str> {
        self.position(key)
            .map(|index| self.entries[index].1.as_str())
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case(key))
    }
}

/// `EndpointFetcher::RequestParams`: the request that the client configures.
#[derive(Clone)]
pub struct RequestParams {
    pub credentials_mode: Option<CredentialsMode>,
    pub redirect_mode: Option<RedirectMode>,
    pub max_retries: Option<i32>,
    pub set_site_for_cookies: Option<bool>,
    pub upload_progress_callback: Option<UploadProgressCallback>,
    // Authentication-specific parameters.
    pub oauth_consumer_id: Option<OAuthConsumerId>,
    pub consent_level: Option<ConsentLevel>,
    pub channel: Option<Channel>,

    url: GURL,
    http_method: HttpMethod,
    timeout: TimeDelta,
    auth_type: AuthType,
    content_type: String,
    post_data: Option<String>,
    headers: Vec<Header>,
    cors_exempt_headers: Vec<Header>,
    annotation_tag: NetworkTrafficAnnotationTag,
}

impl RequestParams {
    /// `RequestParams(method, annotation_tag)`.
    pub fn new(method: HttpMethod, annotation_tag: NetworkTrafficAnnotationTag) -> Self {
        Self {
            credentials_mode: None,
            redirect_mode: None,
            max_retries: None,
            set_site_for_cookies: None,
            upload_progress_callback: None,
            oauth_consumer_id: None,
            consent_level: None,
            channel: None,
            url: GURL::default(),
            http_method: method,
            timeout: TimeDelta::ZERO,
            auth_type: AuthType::NoAuth,
            content_type: String::new(),
            post_data: None,
            headers: Vec::new(),
            cors_exempt_headers: Vec::new(),
            annotation_tag,
        }
    }

    pub fn auth_type(&self) -> AuthType {
        self.auth_type
    }

    pub fn url(&self) -> &GURL {
        &self.url
    }

    pub fn http_method(&self) -> HttpMethod {
        self.http_method
    }

    pub fn timeout(&self) -> TimeDelta {
        self.timeout
    }

    pub fn post_data(&self) -> Option<&str> {
        self.post_data.as_deref()
    }

    pub fn headers(&self) -> &[Header] {
        &self.headers
    }

    pub fn cors_exempt_headers(&self) -> &[Header] {
        &self.cors_exempt_headers
    }

    pub fn annotation_tag(&self) -> &NetworkTrafficAnnotationTag {
        &self.annotation_tag
    }

    pub fn content_type(&self) -> &str {
        &self.content_type
    }
}

/// `EndpointFetcher::RequestParams::Builder`.
pub struct RequestParamsBuilder {
    request_params: RequestParams,
}

impl RequestParamsBuilder {
    /// Starts a builder for `method`.
    pub fn new(method: HttpMethod, annotation_tag: NetworkTrafficAnnotationTag) -> Self {
        Self {
            request_params: RequestParams::new(method, annotation_tag),
        }
    }

    /// Starts a builder from an existing set of parameters.
    pub fn from_params(other: RequestParams) -> Self {
        Self {
            request_params: other,
        }
    }

    /// `Build`: checks that the parameters of the authentication are present.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when an `OAuth` request has no consumer ID or
    /// consent level, or a `ChromeApiKey` request has no channel. The C++ checks
    /// these with `DCHECK`.
    pub fn build(self) -> RequestParams {
        let params = &self.request_params;
        match params.auth_type {
            AuthType::OAuth => {
                debug_assert!(
                    params.oauth_consumer_id.is_some(),
                    "OAUTH requests require oauth_consumer_id."
                );
                debug_assert!(
                    params.consent_level.is_some(),
                    "OAUTH requests require consent_level."
                );
            }
            AuthType::ChromeApiKey => {
                debug_assert!(
                    params.channel.is_some(),
                    "CHROME_API_KEY requests require channel."
                );
            }
            AuthType::NoAuth => {}
        }
        self.request_params
    }

    pub fn set_url(mut self, url: GURL) -> Self {
        self.request_params.url = url;
        self
    }

    pub fn set_timeout(mut self, timeout: TimeDelta) -> Self {
        self.request_params.timeout = timeout;
        self
    }

    pub fn set_credentials_mode(mut self, mode: CredentialsMode) -> Self {
        self.request_params.credentials_mode = Some(mode);
        self
    }

    pub fn set_redirect_mode(mut self, mode: RedirectMode) -> Self {
        self.request_params.redirect_mode = Some(mode);
        self
    }

    pub fn set_max_retries(mut self, retries: i32) -> Self {
        self.request_params.max_retries = Some(retries);
        self
    }

    pub fn set_set_site_for_cookies(mut self, should_set_site_for_cookies: bool) -> Self {
        self.request_params.set_site_for_cookies = Some(should_set_site_for_cookies);
        self
    }

    pub fn set_upload_progress_callback(mut self, callback: UploadProgressCallback) -> Self {
        self.request_params.upload_progress_callback = Some(callback);
        self
    }

    pub fn set_post_data(mut self, post_data: &str) -> Self {
        self.request_params.post_data = Some(post_data.to_string());
        self
    }

    /// `SetHeaders(const std::vector<Header>&)`.
    pub fn set_headers(mut self, headers: Vec<Header>) -> Self {
        self.request_params.headers = headers;
        self
    }

    /// The legacy `SetHeaders(const std::vector<std::string>&)`, with the key and
    /// value alternating. The C++ checks that the length is even.
    pub fn set_headers_legacy(mut self, headers: &[&str]) -> Self {
        debug_assert_eq!(headers.len() % 2, 0);
        for pair in headers.chunks_exact(2) {
            self.request_params
                .headers
                .push(Header::new(pair[0], pair[1]));
        }
        self
    }

    /// `SetCorsExemptHeaders(const std::vector<Header>&)`.
    pub fn set_cors_exempt_headers(mut self, cors_exempt_headers: Vec<Header>) -> Self {
        self.request_params.cors_exempt_headers = cors_exempt_headers;
        self
    }

    /// The legacy `SetCorsExemptHeaders(const std::vector<std::string>&)`. The C++
    /// adds these to `headers_`, not to the CORS-exempt list. That is kept.
    pub fn set_cors_exempt_headers_legacy(mut self, cors_exempt_headers: &[&str]) -> Self {
        debug_assert_eq!(cors_exempt_headers.len() % 2, 0);
        for pair in cors_exempt_headers.chunks_exact(2) {
            self.request_params
                .headers
                .push(Header::new(pair[0], pair[1]));
        }
        self
    }

    pub fn set_auth_type(mut self, auth_type: AuthType) -> Self {
        self.request_params.auth_type = auth_type;
        self
    }

    pub fn set_content_type(mut self, content_type: &str) -> Self {
        self.request_params.content_type = content_type.to_string();
        self
    }

    pub fn set_oauth_consumer_id(mut self, id: OAuthConsumerId) -> Self {
        self.request_params.oauth_consumer_id = Some(id);
        self
    }

    pub fn set_consent_level(mut self, level: ConsentLevel) -> Self {
        self.request_params.consent_level = Some(level);
        self
    }

    pub fn set_channel(mut self, channel: Channel) -> Self {
        self.request_params.channel = Some(channel);
        self
    }
}

/// The primary account and its access tokens: what `EndpointFetcher` asks of
/// `signin::IdentityManager` and `signin::PrimaryAccountAccessTokenFetcher`.
pub trait AccessTokenSource {
    /// `IdentityManager::HasPrimaryAccount(consent_level)`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;

    /// Fetches an access token for the primary account, waiting until the
    /// account is available, as `PrimaryAccountAccessTokenFetcher` with
    /// `kWaitUntilAvailable` does. The callback gets the error and the token
    /// info, once.
    fn fetch_access_token(
        &self,
        oauth_consumer_id: OAuthConsumerId,
        consent_level: ConsentLevel,
        callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    );
}

/// One request to the network, as `EndpointFetcher` builds it for the loader.
#[derive(Clone)]
pub struct OutgoingRequest {
    /// The method, such as `GET`. Empty for `Undefined`, as in C++.
    pub method: String,
    pub url: GURL,
    pub credentials_mode: NetCredentialsMode,
    /// Set only when the request gives a redirect mode.
    pub redirect_mode: Option<RedirectMode>,
    /// Whether to set the site for cookies from the URL, as
    /// `net::SiteForCookies::FromUrl` does.
    pub set_site_for_cookies: bool,
    pub headers: HeaderList,
    pub cors_exempt_headers: HeaderList,
    /// The body, and its content type, when the request has one.
    pub body: Option<(String, String)>,
    pub max_retries: i32,
    pub timeout: TimeDelta,
    /// `DownloadToString(..., kMaxBoundedStringDownloadSize)`: a larger body is
    /// not read.
    pub max_body_size: usize,
    pub upload_progress_callback: Option<UploadProgressCallback>,
    /// `SetOnRedirectCallback(OnRedirect)`: given the URL before the redirect
    /// and the new URL, returns the headers that are removed.
    pub on_redirect: OnRedirectCallback,
    pub annotation_tag: NetworkTrafficAnnotationTag,
}

/// `OnRedirectCallback`: see [`OutgoingRequest::on_redirect`].
pub type OnRedirectCallback = Rc<dyn Fn(&GURL, &GURL) -> Vec<String>>;

/// The outcome of an [`OutgoingRequest`], as `SimpleURLLoader` reports it.
#[derive(Clone, Debug, Default)]
pub struct LoadResult {
    /// The response headers, when the server sent a response.
    pub headers: Option<Rc<HttpResponseHeaders>>,
    /// The net error code of the request. `net::OK` is 0.
    pub net_error_code: i32,
    /// The body, when it was read to the end.
    pub body: Option<Vec<u8>>,
}

/// The network: `SimpleURLLoader` on a URL loader factory, plus the two
/// Chrome-specific values that the requests carry.
pub trait RequestLoader {
    /// Sends `request` and calls `callback` once with the result.
    fn load(&self, request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>);

    /// `GaiaUrls::oauth2_chrome_client_id()`: the value of `X-Developer-Key`.
    fn oauth2_chrome_client_id(&self) -> String;

    /// `google_apis::AddDefaultAPIKeyToRequest`: adds the API key of `channel`
    /// to `headers`.
    fn add_default_api_key(&self, headers: &mut HeaderList, channel: Channel);
}

/// `OnRedirect`: strips the `Authorization` header when a redirect goes to a
/// different origin, so that a token does not leak to another server.
pub fn on_redirect(url_before_redirect: &GURL, new_url: &GURL) -> Vec<String> {
    if !url_s3::origin::is_same_origin_with(
        &url_parse_s1::Url::default(),
        url_before_redirect,
        new_url,
    ) {
        return vec![AUTHORIZATION_HEADER.to_string()];
    }
    Vec::new()
}

/// `GetHttpMethodString`. The unknown methods give "", after a DCHECK.
fn get_http_method_string(http_method: HttpMethod) -> &'static str {
    match http_method {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Delete => "DELETE",
        HttpMethod::Put => "PUT",
        HttpMethod::Undefined => {
            debug_assert!(false, "Unknown HttpMethod {}", http_method as i32);
            ""
        }
    }
}

/// `EndpointFetcher`: calls an endpoint and returns the response.
///
/// It is used through an `Rc`, because its callbacks hold a `Weak` reference to
/// it, as the C++ holds a `WeakPtr`. Dropping the fetcher while a request is in
/// flight means that the response is not delivered.
pub struct EndpointFetcher<A: AccessTokenSource, L: RequestLoader> {
    identity: Option<Rc<A>>,
    loader: Rc<L>,
    request_params: RequestParams,
    /// `access_token_fetcher_` is set while the token is fetched.
    fetching_token: std::cell::Cell<bool>,
    /// `simple_url_loader_` is set while the request is in flight.
    loading: std::cell::Cell<bool>,
}

impl<A: AccessTokenSource + 'static, L: RequestLoader + 'static> EndpointFetcher<A, L> {
    /// Creates a fetcher. `identity` is needed for `OAuth` requests. The C++
    /// checks this with a `DCHECK`.
    pub fn new(identity: Option<Rc<A>>, loader: Rc<L>, request_params: RequestParams) -> Rc<Self> {
        debug_assert!(
            request_params.auth_type != AuthType::OAuth || identity.is_some(),
            "IdentityManager is required for OAUTH authentication."
        );
        Rc::new(Self {
            identity,
            loader,
            request_params,
            fetching_token: std::cell::Cell::new(false),
            loading: std::cell::Cell::new(false),
        })
    }

    /// The protected constructor `EndpointFetcher(annotation_tag)` of the C++,
    /// for subclasses. It has no identity, the method is `Undefined`, the
    /// authentication is `NoAuth`, and the timeout is 30 seconds. C++ has no
    /// loader here (a null factory), so the caller gives one: Rust has no null
    /// shared pointer.
    pub fn new_for_subclass(
        loader: Rc<L>,
        annotation_tag: NetworkTrafficAnnotationTag,
    ) -> Rc<Self> {
        let request_params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation_tag)
            .set_timeout(TimeDelta::from_millis(DEFAULT_TIME_OUT_MS))
            .build();
        Self::new(None, loader, request_params)
    }

    /// `Fetch`: fetches the endpoint, authenticated as the parameters say.
    pub fn fetch(self: &Rc<Self>, callback: EndpointFetcherCallback) {
        debug_assert!(!self.fetching_token.get());
        debug_assert!(!self.loading.get());

        match self.request_params.auth_type {
            AuthType::OAuth => {
                // The constructor and the builder already require an identity for
                // this case. Without one, the request fails as if there were no
                // primary account.
                let identity = self.identity.clone();
                let consent = self.request_params.consent_level;
                let consumer_id = self.request_params.oauth_consumer_id;
                let (Some(identity), Some(consent_level), Some(consumer_id)) =
                    (identity, consent, consumer_id)
                else {
                    debug_assert!(
                        false,
                        "OAUTH requests need an identity, a consent level and a consumer ID."
                    );
                    let response = EndpointResponse {
                        response: b"No primary accounts found".to_vec(),
                        error_type: Some(FetchErrorType::AuthError),
                        ..EndpointResponse::default()
                    };
                    callback(Box::new(response));
                    return;
                };

                if !identity.has_primary_account(consent_level) {
                    let response = EndpointResponse {
                        response: b"No primary accounts found".to_vec(),
                        error_type: Some(FetchErrorType::AuthError),
                        ..EndpointResponse::default()
                    };
                    callback(Box::new(response));
                    return;
                }

                self.fetching_token.set(true);
                let weak: Weak<Self> = Rc::downgrade(self);
                identity.fetch_access_token(
                    consumer_id,
                    consent_level,
                    Box::new(move |error, access_token_info| {
                        if let Some(fetcher) = weak.upgrade() {
                            fetcher.on_auth_token_fetched(callback, error, access_token_info);
                        }
                    }),
                );
            }
            AuthType::ChromeApiKey | AuthType::NoAuth => {
                // No asynchronous authentication is needed.
                self.perform_http_request(None, callback);
            }
        }
    }

    /// `PerformRequest`: deprecated. Performs the request with `key` as the
    /// access token, without fetching one.
    pub fn perform_request(self: &Rc<Self>, callback: EndpointFetcherCallback, key: &str) {
        self.perform_http_request(Some(key.to_string()), callback);
    }

    /// `OnAuthTokenFetched`.
    fn on_auth_token_fetched(
        self: &Rc<Self>,
        callback: EndpointFetcherCallback,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        self.fetching_token.set(false);

        if error.state() != google_apis_gaia_s1::google_service_auth_error::State::None {
            let response = EndpointResponse {
                response: b"There was an authentication error".to_vec(),
                error_type: Some(FetchErrorType::AuthError),
                ..EndpointResponse::default()
            };
            callback(Box::new(response));
            return;
        }
        // Proceed to perform the HTTP request using the fetched token.
        self.perform_http_request(Some(access_token_info.token), callback);
    }

    /// `PerformHttpRequest`: builds the request and sends it.
    fn perform_http_request(
        self: &Rc<Self>,
        auth_token_key: Option<String>,
        callback: EndpointFetcherCallback,
    ) {
        let params = &self.request_params;
        let method = params.http_method;
        let has_body_content =
            (method == HttpMethod::Post || method == HttpMethod::Put) && params.post_data.is_some();

        let mut headers = HeaderList::default();
        if has_body_content {
            headers.set_header(CONTENT_TYPE_KEY, &params.content_type);
        }
        // Add the custom headers.
        for header in &params.headers {
            headers.set_header(&header.key, &header.value);
        }
        let mut cors_exempt_headers = HeaderList::default();
        for header in &params.cors_exempt_headers {
            cors_exempt_headers.set_header_if_missing(&header.key, &header.value);
        }

        // Apply the authentication headers, as the auth type says.
        match params.auth_type {
            AuthType::OAuth => {
                debug_assert!(
                    auth_token_key.is_some(),
                    "OAuth token key is null for an OAUTH request."
                );
                headers.set_header(DEVELOPER_KEY, &self.loader.oauth2_chrome_client_id());
                let token = auth_token_key.clone().unwrap_or_default();
                headers.set_header(AUTHORIZATION_HEADER, &format!("Bearer {token}"));
            }
            AuthType::ChromeApiKey => {
                debug_assert!(
                    params.channel.is_some(),
                    "Channel is missing for CHROME_API_KEY request."
                );
                if let Some(channel) = params.channel {
                    self.loader.add_default_api_key(&mut headers, channel);
                }
            }
            AuthType::NoAuth => {}
        }

        let body = if has_body_content {
            Some((
                params.post_data.clone().unwrap_or_default(),
                params.content_type.clone(),
            ))
        } else {
            None
        };

        let request = OutgoingRequest {
            method: get_http_method_string(method).to_string(),
            url: params.url.clone(),
            credentials_mode: self.get_credentials_mode(),
            redirect_mode: params.redirect_mode,
            set_site_for_cookies: self.get_set_site_for_cookies(),
            headers,
            cors_exempt_headers,
            body,
            max_retries: self.get_max_retries(),
            timeout: params.timeout,
            max_body_size: MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
            upload_progress_callback: self.get_upload_progress_callback(),
            on_redirect: Rc::new(on_redirect),
            annotation_tag: params.annotation_tag,
        };

        self.loading.set(true);
        let weak: Weak<Self> = Rc::downgrade(self);
        self.loader.load(
            request,
            Box::new(move |result| {
                if let Some(fetcher) = weak.upgrade() {
                    fetcher.on_response_fetched(callback, result);
                }
            }),
        );
    }

    /// `OnResponseFetched`: turns the loader's result into a response.
    fn on_response_fetched(self: &Rc<Self>, callback: EndpointFetcherCallback, result: LoadResult) {
        self.loading.set(false);

        let mut response = EndpointResponse::default();
        if let Some(headers) = &result.headers {
            response.http_status_code = headers.response_code();
            response.headers = Some(Rc::clone(headers));
        }
        let net_error_code = result.net_error_code;
        response.net_error_code = Some(net_error_code);

        if response.http_status_code == HttpStatusCode::HTTP_UNAUTHORIZED.0
            || response.http_status_code == HttpStatusCode::HTTP_FORBIDDEN.0
        {
            response.error_type = Some(FetchErrorType::AuthError);
            // The body cannot be assumed to be JSON, so it is sent as it is.
            response.response = result
                .body
                .unwrap_or_else(|| b"There was a response error.".to_vec());
            callback(Box::new(response));
            return;
        }

        if net_error_code != NET_OK {
            response.error_type = Some(FetchErrorType::NetError);
        }

        response.response = match result.body {
            Some(body) => body,
            None => b"There was a response error".to_vec(),
        };
        callback(Box::new(response));
    }

    /// `GetCredentialsMode`.
    pub fn get_credentials_mode(&self) -> NetCredentialsMode {
        match self.request_params.credentials_mode {
            None => NetCredentialsMode::kOmit,
            Some(CredentialsMode::Omit) => NetCredentialsMode::kOmit,
            Some(CredentialsMode::Include) => NetCredentialsMode::kInclude,
        }
    }

    /// `GetMaxRetries`.
    pub fn get_max_retries(&self) -> i32 {
        self.request_params.max_retries.unwrap_or(NUM_RETRIES)
    }

    /// `GetSetSiteForCookies`.
    pub fn get_set_site_for_cookies(&self) -> bool {
        self.request_params.set_site_for_cookies.unwrap_or(false)
    }

    /// `GetUploadProgressCallback`.
    pub fn get_upload_progress_callback(&self) -> Option<UploadProgressCallback> {
        self.request_params.upload_progress_callback.clone()
    }

    /// `GetUrlForTesting`. The canonical spec of a GURL is ASCII, so the lossy
    /// conversion does not change it.
    pub fn get_url_for_testing(&self) -> String {
        String::from_utf8_lossy(self.request_params.url.spec()).into_owned()
    }
}

#[cfg(test)]
mod tests;
