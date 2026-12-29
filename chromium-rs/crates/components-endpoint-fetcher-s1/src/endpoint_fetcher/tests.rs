// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/endpoint_fetcher/endpoint_fetcher_unittest.cc`.
//!
//! The C++ fixture uses the identity test environment and the test URL loader
//! factory, and waits on run loops. Here the same two services are fakes that
//! answer when the test says so: [`FakeIdentity`] for the primary account and
//! its tokens, and [`FakeNetwork`] for the loads. Callbacks run synchronously.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode as NetCredentialsMode, RedirectMode,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_s2::gurl::GURL;

use super::{
    AccessTokenSource, AuthType, CredentialsMode, EndpointFetcher, EndpointFetcherCallback,
    EndpointResponse, FetchErrorType, Header, HeaderList, HttpMethod, LoadResult, OutgoingRequest,
    RequestLoader, RequestParams, RequestParamsBuilder,
};

const CONTENT_TYPE: &str = "mock_content_type";
const ENDPOINT: &str = "https://my-endpoint.com";
const EXPECTED_RESPONSE: &str = "{}";
const EXPECTED_AUTH_ERROR: &str = "There was an authentication error";
const EXPECTED_RESPONSE_ERROR: &str = "There was a response error";
const EXPECTED_PRIMARY_ACCOUNT_ERROR: &str = "No primary accounts found";
const LOCATION_RESPONSE_HEADER: &str =
    "HTTP/1.1 200 OK\nContent-type: application/json\n\nLOCATION: http://www.google.com\n\n";
const MALFORMED_RESPONSE: &str = "asdf";
const JSON_MIME_TYPE: &str = "application/json";
const MOCK_POST_DATA: &str = "mock_post_data";
const MOCK_TIMEOUT_MS: i64 = 1000000;
const API_KEY: &str = "api_key";
/// `google_apis::internal::kApiKeyHeaderName`, from `api_key_request_util.h`.
const API_KEY_HEADER_NAME: &str = "X-Goog-Api-Key";
/// The API key that the fake adds, in place of the one of the channel.
const FAKE_API_KEY: &str = "fake_api_key";
const DEVELOPER_CLIENT_ID: &str = "fake_client_id";

/// The callback of a token request.
type TokenCallback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

/// The response headers of the fake: the parser needs no time or MIME support.
struct TestHeaderDeps;

impl ResponseHeadersDeps for TestHeaderDeps {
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
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }
    fn parse_content_type(
        &self,
        value: &[u8],
        mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        let end = value.iter().position(|&b| b == b';').unwrap_or(value.len());
        *mime_type = value[..end].trim_ascii().to_vec();
        *had_charset = false;
    }
}

/// `HttpResponseHeaders` of the text, after `AssembleRawHeaders`, as the C++
/// test builds them.
fn parse_headers(raw: &str) -> Rc<HttpResponseHeaders> {
    let assembled = http_util::http_util::assemble_raw_headers(raw.as_bytes());
    Rc::new(HttpResponseHeaders::new(&TestHeaderDeps, &assembled))
}

/// `TRAFFIC_ANNOTATION_FOR_TESTS`: an annotation that only the tests use. No
/// test here checks its content.
fn annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("endpoint_fetcher_test"), "")
}

fn spec(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// The primary account and its tokens. A token is answered at once when
/// `auto_issue` is set, and otherwise by the test.
#[derive(Default)]
struct FakeIdentity {
    has_primary: Cell<bool>,
    auto_issue: Cell<bool>,
    pending_token: RefCell<Option<TokenCallback>>,
}

impl FakeIdentity {
    fn sign_in(&self) {
        self.has_primary.set(true);
        self.auto_issue.set(true);
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
        let callback = self.pending_token.borrow_mut().take();
        if let Some(callback) = callback {
            callback(error, AccessTokenInfo::default());
        }
    }
}

impl AccessTokenSource for FakeIdentity {
    fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
        self.has_primary.get()
    }

    fn fetch_access_token(
        &self,
        _oauth_consumer_id: OAuthConsumerId,
        _consent_level: ConsentLevel,
        callback: TokenCallback,
    ) {
        if self.auto_issue.get() {
            let info = AccessTokenInfo {
                token: "access_token".to_string(),
                ..AccessTokenInfo::default()
            };
            callback(GoogleServiceAuthError::default(), info);
        } else {
            *self.pending_token.borrow_mut() = Some(callback);
        }
    }
}

/// One request that is still waiting for its response.
struct PendingLoad {
    request: OutgoingRequest,
    callback: Option<Box<dyn FnOnce(LoadResult)>>,
}

/// The network: records each request, and answers from the mock responses.
#[derive(Default)]
struct FakeNetwork {
    mocks: RefCell<Vec<(String, LoadResult)>>,
    pending: RefCell<Vec<PendingLoad>>,
}

impl FakeNetwork {
    /// `SetMockResponse`: answers the requests to `url`, now and later.
    fn set_mock_response(&self, url: &str, result: LoadResult) {
        // The URL is canonical, as a request's URL is: "https://a.com" is
        // "https://a.com/".
        let url = spec(&url_parse_s1::gurl(url));
        self.mocks.borrow_mut().push((url.clone(), result.clone()));
        let waiting: Vec<usize> = self
            .pending
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, p)| spec(&p.request.url) == url)
            .map(|(i, _)| i)
            .collect();
        for index in waiting.into_iter().rev() {
            self.complete(index, result.clone());
        }
    }

    fn complete(&self, index: usize, result: LoadResult) {
        let callback = {
            let mut pending = self.pending.borrow_mut();
            pending.get_mut(index).and_then(|p| p.callback.take())
        };
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `GetPendingRequest(index)`: the request, if it is still in flight.
    fn pending_request(&self, index: usize) -> Option<OutgoingRequest> {
        self.pending.borrow().get(index).map(|p| p.request.clone())
    }

    /// `pending_request->client->OnReceiveRedirect`: the headers that the
    /// redirect policy removes, as they go to `FollowRedirect`.
    fn redirect(&self, index: usize, new_url: &str) -> Option<Vec<String>> {
        let pending = self.pending.borrow();
        let load = pending.get(index)?;
        Some((load.request.on_redirect)(
            &load.request.url,
            &url_parse_s1::gurl(new_url),
        ))
    }
}

impl RequestLoader for FakeNetwork {
    fn load(&self, request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>) {
        let url = spec(&request.url);
        let mock = self
            .mocks
            .borrow()
            .iter()
            .find(|(mock_url, _)| *mock_url == url)
            .map(|(_, result)| result.clone());
        self.pending.borrow_mut().push(PendingLoad {
            request,
            callback: Some(callback),
        });
        if let Some(result) = mock {
            let index = self.pending.borrow().len() - 1;
            self.complete(index, result);
        }
    }

    fn oauth2_chrome_client_id(&self) -> String {
        DEVELOPER_CLIENT_ID.to_string()
    }

    fn add_default_api_key(&self, headers: &mut HeaderList, _channel: Channel) {
        headers.set_header(API_KEY_HEADER_NAME, FAKE_API_KEY);
    }
}

/// The fixture: one identity, one network, and the responses that the
/// callbacks have received.
struct Fixture {
    identity: Rc<FakeIdentity>,
    network: Rc<FakeNetwork>,
    responses: Rc<RefCell<Vec<EndpointResponse>>>,
    fetcher: Rc<EndpointFetcher<FakeIdentity, FakeNetwork>>,
}

impl Fixture {
    /// The OAuth fetcher of the fixture.
    fn new() -> Self {
        let identity = Rc::new(FakeIdentity::default());
        let network = Rc::new(FakeNetwork::default());
        let params = RequestParamsBuilder::new(HttpMethod::Post, annotation())
            .set_auth_type(AuthType::OAuth)
            .set_oauth_consumer_id(OAuthConsumerId::Sync)
            .set_url(url_parse_s1::gurl(ENDPOINT))
            .set_content_type(CONTENT_TYPE)
            .set_timeout(TimeDelta::from_millis(MOCK_TIMEOUT_MS))
            .set_post_data(MOCK_POST_DATA)
            .set_consent_level(ConsentLevel::Signin)
            .build();
        let fetcher = EndpointFetcher::new(Some(Rc::clone(&identity)), Rc::clone(&network), params);
        Self {
            identity,
            network,
            responses: Rc::new(RefCell::new(Vec::new())),
            fetcher,
        }
    }

    /// `GetNonOAuthEndpointFetcherWithParams`: a fetcher with no identity.
    fn non_oauth(&self, params: RequestParams) -> Rc<EndpointFetcher<FakeIdentity, FakeNetwork>> {
        EndpointFetcher::new(None, Rc::clone(&self.network), params)
    }

    /// `endpoint_fetcher_callback()`: records the response.
    fn callback(&self) -> EndpointFetcherCallback {
        let responses = Rc::clone(&self.responses);
        Box::new(move |response| responses.borrow_mut().push(*response))
    }

    fn only_response(&self) -> EndpointResponse {
        let responses = self.responses.borrow();
        assert_eq!(responses.len(), 1, "expected exactly one response");
        responses[0].clone()
    }

    fn sign_in(&self) {
        self.identity.sign_in();
    }

    /// `SetMockResponse` with a body, a MIME type, a status and a net error.
    /// A network error gives no response head and no body, as in the C++.
    fn set_mock_response(&self, url: &str, body: &str, mime: &str, status: i32, net_error: i32) {
        let raw = format!("HTTP/1.1 {status} OK\nContent-type: {mime}\n\n");
        let result = if net_error == 0 {
            LoadResult {
                headers: Some(parse_headers(&raw)),
                net_error_code: 0,
                body: Some(body.as_bytes().to_vec()),
            }
        } else {
            LoadResult {
                headers: None,
                net_error_code: net_error,
                body: None,
            }
        };
        self.network.set_mock_response(url, result);
    }

    fn set_mock_response_with_headers(
        &self,
        url: &str,
        body: &str,
        headers: Rc<HttpResponseHeaders>,
    ) {
        self.network.set_mock_response(
            url,
            LoadResult {
                headers: Some(headers),
                net_error_code: 0,
                body: Some(body.as_bytes().to_vec()),
            },
        );
    }
}

fn expect_response(
    response: &EndpointResponse,
    body: &str,
    status: i32,
    error: Option<FetchErrorType>,
    net_error: Option<i32>,
) {
    assert_eq!(response.response, body.as_bytes());
    assert_eq!(response.http_status_code, status);
    assert_eq!(response.error_type, error);
    assert_eq!(response.net_error_code, net_error);
}

#[test]
fn fetch_response() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    fixture.fetcher.fetch(fixture.callback());
    expect_response(
        &fixture.only_response(),
        EXPECTED_RESPONSE,
        200,
        None,
        Some(0),
    );
}

#[test]
fn fetch_endpoint_response_error() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 400, -2);
    fixture.fetcher.fetch(fixture.callback());
    // The network error gives no response head, so the status is -1.
    expect_response(
        &fixture.only_response(),
        EXPECTED_RESPONSE_ERROR,
        -1,
        Some(FetchErrorType::NetError),
        Some(-2),
    );
}

#[test]
fn fetch_redirection_response() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 302, 0);
    fixture.fetcher.fetch(fixture.callback());
    expect_response(
        &fixture.only_response(),
        EXPECTED_RESPONSE,
        302,
        None,
        Some(0),
    );
}

#[test]
fn fetch_oauth_error() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.identity.auto_issue.set(false);
    fixture.fetcher.fetch(fixture.callback());
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));
    // No network request was made, so there is no net error code.
    expect_response(
        &fixture.only_response(),
        EXPECTED_AUTH_ERROR,
        -1,
        Some(FetchErrorType::AuthError),
        None,
    );
}

#[test]
fn fetch_oauth_no_primary_account() {
    let fixture = Fixture::new();
    fixture.fetcher.fetch(fixture.callback());
    expect_response(
        &fixture.only_response(),
        EXPECTED_PRIMARY_ACCOUNT_ERROR,
        -1,
        Some(FetchErrorType::AuthError),
        None,
    );
}

#[test]
fn perform_request_auth_error() {
    let fixture = Fixture::new();
    fixture.set_mock_response(ENDPOINT, "", JSON_MIME_TYPE, 401, 0);
    fixture.fetcher.perform_request(fixture.callback(), API_KEY);
    let response = fixture.only_response();
    assert_eq!(response.response, b"");
    assert_eq!(response.http_status_code, 401);
    assert_eq!(response.error_type, Some(FetchErrorType::AuthError));
}

#[test]
fn fetch_non_json_response() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.set_mock_response(
        ENDPOINT,
        MALFORMED_RESPONSE,
        "application/x-protobuf",
        200,
        0,
    );
    fixture.fetcher.fetch(fixture.callback());
    let response = fixture.only_response();
    assert_eq!(response.response, MALFORMED_RESPONSE.as_bytes());
    assert_eq!(response.http_status_code, 200);
    assert_eq!(response.error_type, None);
}

#[test]
fn fetch_put_response() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    let params = RequestParamsBuilder::new(HttpMethod::Put, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::NoAuth)
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());
    expect_response(
        &fixture.only_response(),
        EXPECTED_RESPONSE,
        200,
        None,
        Some(0),
    );
}

#[test]
fn test_credentials_mode_unspecified() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert_eq!(fetcher.get_credentials_mode(), NetCredentialsMode::kOmit);
}

#[test]
fn test_omit_credentials_mode() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_credentials_mode(CredentialsMode::Omit)
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert_eq!(fetcher.get_credentials_mode(), NetCredentialsMode::kOmit);
}

#[test]
fn test_include_credentials_mode() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_credentials_mode(CredentialsMode::Include)
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert_eq!(fetcher.get_credentials_mode(), NetCredentialsMode::kInclude);
}

#[test]
fn test_max_retries_unspecified() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    // kNumRetries.
    assert_eq!(fetcher.get_max_retries(), 3);
}

#[test]
fn test_max_retries() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_max_retries(42)
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert_eq!(fetcher.get_max_retries(), 42);
}

#[test]
fn test_set_site_for_cookies_unspecified() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert!(!fetcher.get_set_site_for_cookies());
}

#[test]
fn test_set_site_for_cookies() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Undefined, annotation())
        .set_set_site_for_cookies(true)
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    assert!(fetcher.get_set_site_for_cookies());
}

#[test]
fn chrome_api_key_auth_fetch_with_params() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Post, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::ChromeApiKey)
        .set_channel(Channel::Canary)
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert!(request.headers.has_header(API_KEY_HEADER_NAME));
    assert!(!request.headers.has_header("Authorization"));
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    assert_eq!(
        fixture.only_response().response,
        EXPECTED_RESPONSE.as_bytes()
    );
}

#[test]
fn no_auth_fetch_with_params() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Get, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::NoAuth)
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert!(!request.headers.has_header(API_KEY_HEADER_NAME));
    assert!(!request.headers.has_header("Authorization"));
    assert_eq!(
        request.redirect_mode.unwrap_or_default(),
        RedirectMode::kFollow
    );
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    assert_eq!(
        fixture.only_response().response,
        EXPECTED_RESPONSE.as_bytes()
    );
}

#[test]
fn custom_headers_are_added() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Get, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::NoAuth)
        .set_headers(vec![Header::new("X-Custom-Header", "value1")])
        .set_cors_exempt_headers(vec![Header::new("X-Custom-Cors-Exempt", "value2")])
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert_eq!(
        request.headers.get_header("X-Custom-Header"),
        Some("value1")
    );
    assert_eq!(
        request
            .cors_exempt_headers
            .get_header("X-Custom-Cors-Exempt"),
        Some("value2")
    );
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    assert_eq!(fixture.responses.borrow().len(), 1);
}

#[test]
fn redirect_mode_is_applied_to_resource_request() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Post, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::NoAuth)
        .set_redirect_mode(RedirectMode::kError)
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert_eq!(request.redirect_mode, Some(RedirectMode::kError));
    fixture.set_mock_response(ENDPOINT, EXPECTED_RESPONSE, JSON_MIME_TYPE, 200, 0);
    assert_eq!(fixture.responses.borrow().len(), 1);
}

#[test]
fn response_headers_are_set() {
    let fixture = Fixture::new();
    fixture.sign_in();
    let headers = parse_headers(LOCATION_RESPONSE_HEADER);
    fixture.set_mock_response_with_headers(ENDPOINT, EXPECTED_RESPONSE, headers);
    fixture.fetcher.fetch(fixture.callback());

    let response = fixture.only_response();
    assert_eq!(response.response, EXPECTED_RESPONSE.as_bytes());
    assert_eq!(response.http_status_code, 200);
    assert_eq!(response.error_type, None);
    let headers = response.headers.expect("the response headers");
    let location = headers.enumerate_header(None, b"Location");
    assert_eq!(location, Some(&b"http://www.google.com"[..]));
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "OAUTH requests require oauth_consumer_id")]
fn oauth_dcheck_missing_params() {
    let _ = RequestParamsBuilder::new(HttpMethod::Get, annotation())
        .set_auth_type(AuthType::OAuth)
        // Missing consumer id.
        .set_consent_level(ConsentLevel::Signin)
        .build();
}

#[test]
fn authorization_header_kept_on_same_origin_redirect() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert!(request.headers.has_header(AUTHORIZATION_HEADER_NAME));
    let removed = fixture
        .network
        .redirect(0, "https://my-endpoint.com/redirect")
        .expect("a pending request");
    assert!(removed.is_empty());
}

#[test]
fn authorization_header_removed_on_cross_origin_redirect() {
    let fixture = Fixture::new();
    fixture.sign_in();
    fixture.fetcher.fetch(fixture.callback());

    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    assert!(request.headers.has_header(AUTHORIZATION_HEADER_NAME));
    let removed = fixture
        .network
        .redirect(0, "https://other-endpoint.com/redirect")
        .expect("a pending request");
    assert_eq!(removed, vec![AUTHORIZATION_HEADER_NAME.to_string()]);
}

const AUTHORIZATION_HEADER_NAME: &str = "Authorization";

#[test]
fn subclass_constructor_has_default_timeout_and_no_auth() {
    let fixture = Fixture::new();
    let fetcher = EndpointFetcher::<FakeIdentity, FakeNetwork>::new_for_subclass(
        Rc::clone(&fixture.network),
        annotation(),
    );
    // kDefaultTimeOut is 30000 ms, and the method is undefined, as in C++.
    assert_eq!(
        fetcher.request_params.timeout(),
        TimeDelta::from_millis(30_000)
    );
    assert_eq!(fetcher.request_params.auth_type(), AuthType::NoAuth);
    assert_eq!(fetcher.request_params.http_method(), HttpMethod::Undefined);
    assert!(fetcher.identity.is_none());
}

#[test]
fn request_carries_the_bounded_download_size() {
    let fixture = Fixture::new();
    let params = RequestParamsBuilder::new(HttpMethod::Get, annotation())
        .set_url(url_parse_s1::gurl(ENDPOINT))
        .set_auth_type(AuthType::NoAuth)
        .build();
    let fetcher = fixture.non_oauth(params);
    fetcher.fetch(fixture.callback());
    let request = fixture
        .network
        .pending_request(0)
        .expect("a pending request");
    // kMaxBoundedStringDownloadSize is 5 MiB.
    assert_eq!(request.max_body_size, 5 * 1024 * 1024);
}
