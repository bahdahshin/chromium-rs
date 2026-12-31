// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_fetcher_impl.{h,cc}`, and of the
//! histograms of `google_apis/gaia/gaia_access_token_fetcher.cc`, which is the
//! Gaia subclass of the C++ class.
//!
//! [`OAuth2AccessTokenFetcherImpl`] sends one request to the token endpoint and
//! reads the access token of the answer. The network is the trait
//! [`TokenUrlLoader`], which the caller supplies. The C++ `SimpleURLLoader` is
//! not a crate that the Rust code can call directly with a fake.
//!
//! The C++ `CHECK`s are `assert!`s, with a `# Panics` note on the functions.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::value::{JsonOptions, Value};
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason, ScopeLimitedUnrecoverableErrorReason,
};
use net_base_s2::net_error_list::Error as NetError;

/// `net::OK`.
const NET_OK: NetError = 0;

use crate::metrics;
use crate::oauth2_access_token_manager::{
    FetcherBase, Latencies, OAuth2AccessTokenConsumer, OAuth2AccessTokenFetcher, TokenResponse,
};

/// The histogram of the response codes of the Gaia fetcher.
pub const OAUTH2_NET_RESPONSE_CODE_HISTOGRAM_NAME: &str = "Gaia.ResponseCodesForOAuth2AccessToken";
/// The histogram of the responses of the Gaia fetcher.
pub const OAUTH2_RESPONSE_HISTOGRAM_NAME: &str = "Gaia.ResponseForOAuth2AccessToken";

/// The maximum size of the body of the token response: `1024 * 1024`.
pub const MAX_TOKEN_RESPONSE_BODY_SIZE: usize = 1024 * 1024;

/// The number of retries when a request is cancelled by a network change.
pub const RETRIES_ON_NETWORK_CHANGE: u32 = 3;

/// `OAuth2Response` of `google_apis/gaia/oauth2_response.h`. The values are the
/// C++ values, which the histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum OAuth2Response {
    UnknownError = 0,
    Ok = 1,
    OkUnexpectedFormat = 2,
    ErrorUnexpectedFormat = 3,
    InvalidRequest = 4,
    InvalidClient = 5,
    InvalidGrant = 6,
    UnauthorizedClient = 7,
    UnsuportedGrantType = 8,
    InvalidScope = 9,
    RestrictedClient = 10,
    RateLimitExceeded = 11,
    InternalFailure = 12,
    AdminPolicyEnforced = 13,
    AccessDenied = 14,
    ConsentRequired = 15,
    TokenBindingChallenge = 16,
}

/// `OAuth2ResponseErrorToOAuth2Response`: maps the `error` value of a failed
/// response to the enum. An empty error is an unexpected format.
pub fn oauth2_response_error_to_oauth2_response(error: &str) -> OAuth2Response {
    if error.is_empty() {
        return OAuth2Response::ErrorUnexpectedFormat;
    }
    match error {
        "invalid_request" => OAuth2Response::InvalidRequest,
        "invalid_client" => OAuth2Response::InvalidClient,
        "invalid_grant" => OAuth2Response::InvalidGrant,
        "unauthorized_client" => OAuth2Response::UnauthorizedClient,
        "unsupported_grant_type" => OAuth2Response::UnsuportedGrantType,
        "invalid_scope" => OAuth2Response::InvalidScope,
        "restricted_client" => OAuth2Response::RestrictedClient,
        "rate_limit_exceeded" => OAuth2Response::RateLimitExceeded,
        "internal_failure" => OAuth2Response::InternalFailure,
        "admin_policy_enforced" => OAuth2Response::AdminPolicyEnforced,
        "access_denied" => OAuth2Response::AccessDenied,
        _ => OAuth2Response::UnknownError,
    }
}

/// The answer of one token request, as `network::SimpleURLLoader` reports it
/// after `DownloadToString`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenLoadResult {
    /// `NetError()` of the loader.
    pub net_error: NetError,
    /// `ResponseInfo()->headers->response_code()`. It is `None` when the response
    /// has no headers.
    pub response_code: Option<i32>,
    /// The body, or `None` when it could not be read.
    pub body: Option<Vec<u8>>,
}

/// One request to the token endpoint: a POST with a form body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRequest {
    /// The URL of the token endpoint.
    pub url: String,
    /// The form body. The request is a POST, since the body is never empty.
    pub body: String,
    /// The largest body that is read (`DownloadToString`).
    pub max_body_size: usize,
    /// How often the request is retried when a network change cancels it.
    pub retries_on_network_change: u32,
}

/// The URL loader of the fetcher, which the caller supplies. The loader must
/// allow HTTP error results, so that the body of an error is read, and must omit
/// credentials for Gaia requests, as the C++ `CreateURLLoader` does.
pub trait TokenUrlLoader {
    /// Starts the request. `on_done` runs once, later, with the answer, and never
    /// when the returned handle has been dropped. Dropping the handle cancels
    /// the request, as the C++ `url_loader_.reset()` does.
    fn download_to_string(
        &self,
        request: TokenRequest,
        on_done: Box<dyn FnOnce(TokenLoadResult)>,
    ) -> Box<dyn Any>;
}

/// What the fetcher needs to know about its flavour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetcherConfig {
    /// `GetAccessTokenURL()`.
    pub token_url: String,
    /// Records the Gaia histograms, as `GaiaAccessTokenFetcher` does. The base
    /// fetcher records nothing.
    pub gaia_histograms: bool,
    /// Maps the RAPT errors of the invalid grant to the scope-limited error. The
    /// C++ code does this on ChromeOS only. Other systems keep the invalid
    /// credentials error.
    pub chromeos_rapt_errors: bool,
}

/// The states of `OAuth2AccessTokenFetcherImpl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Initial,
    GetAccessTokenStarted,
    GetAccessTokenDone,
    GetAccessTokenCanceled,
    Error,
}

/// The implementation of `OAuth2AccessTokenFetcherImpl`, with the state and the
/// callbacks. The loader's callback holds a `Weak` handle to it.
struct FetcherCore {
    config: FetcherConfig,
    task_queue: TaskQueue,
    loader: Rc<dyn TokenUrlLoader>,
    base: FetcherBase,
    refresh_token: String,
    auth_code: String,
    state: Cell<State>,
    client_id: RefCell<String>,
    client_secret: RefCell<String>,
    scopes: RefCell<Vec<String>>,
    /// `url_loader_`: dropping it cancels the request.
    request: RefCell<Option<Box<dyn Any>>>,
    /// `network_request_timer_`: when the current request started.
    network_request_start: Cell<Option<TimeTicks>>,
    latencies: Cell<Latencies>,
}

/// `OAuth2AccessTokenFetcherImpl`: fetches an access token from a refresh token or
/// an auth code, and reports the result to its consumer.
pub struct OAuth2AccessTokenFetcherImpl {
    core: Rc<FetcherCore>,
}

impl OAuth2AccessTokenFetcherImpl {
    /// The constructor. Exactly one of `refresh_token` and `auth_code` is set.
    ///
    /// # Panics
    ///
    /// Panics when both or neither of them is empty, as the C++ `CHECK_NE` does.
    pub fn new(
        config: FetcherConfig,
        task_queue: TaskQueue,
        consumer: Rc<dyn OAuth2AccessTokenConsumer>,
        loader: Rc<dyn TokenUrlLoader>,
        refresh_token: &str,
        auth_code: &str,
    ) -> Self {
        assert_ne!(
            refresh_token.is_empty(),
            auth_code.is_empty(),
            "exactly one of the refresh token and the auth code is set"
        );
        OAuth2AccessTokenFetcherImpl {
            core: Rc::new(FetcherCore {
                config,
                task_queue,
                loader,
                base: FetcherBase::new(consumer),
                refresh_token: refresh_token.to_owned(),
                auth_code: auth_code.to_owned(),
                state: Cell::new(State::Initial),
                client_id: RefCell::new(String::new()),
                client_secret: RefCell::new(String::new()),
                scopes: RefCell::new(Vec::new()),
                request: RefCell::new(None),
                network_request_start: Cell::new(None),
                latencies: Cell::new(Latencies::default()),
            }),
        }
    }
}

impl OAuth2AccessTokenFetcher for OAuth2AccessTokenFetcherImpl {
    /// `Start`: stores the client and the scopes, and starts the request.
    ///
    /// # Panics
    ///
    /// Panics when the fetcher was started before, as the C++ `CHECK_EQ` does.
    fn start(&self, client_id: &str, client_secret: &str, scopes: &[String]) {
        *self.core.client_id.borrow_mut() = client_id.to_owned();
        *self.core.client_secret.borrow_mut() = client_secret.to_owned();
        *self.core.scopes.borrow_mut() = scopes.to_vec();
        self.core.start_get_access_token();
    }

    /// `CancelRequest`.
    fn cancel_request(&self) {
        self.core.state.set(State::GetAccessTokenCanceled);
        self.core.network_request_start.set(None);
        self.core.request.borrow_mut().take();
    }

    /// `GetLatencies`.
    fn get_latencies(&self) -> Latencies {
        self.core.latencies.get()
    }
}

impl FetcherCore {
    /// `StartGetAccessToken`.
    fn start_get_access_token(self: &Rc<Self>) {
        assert_eq!(self.state.get(), State::Initial);
        self.state.set(State::GetAccessTokenStarted);
        let body = make_get_access_token_body(
            &self.client_id.borrow(),
            &self.client_secret.borrow(),
            &self.refresh_token,
            &self.auth_code,
            &self.scopes.borrow(),
        );
        self.network_request_start
            .set(Some(self.task_queue.now_ticks()));
        let weak: Weak<FetcherCore> = Rc::downgrade(self);
        let request = TokenRequest {
            url: self.config.token_url.clone(),
            body,
            max_body_size: MAX_TOKEN_RESPONSE_BODY_SIZE,
            retries_on_network_change: RETRIES_ON_NETWORK_CHANGE,
        };
        let handle = self.loader.download_to_string(
            request,
            Box::new(move |result| {
                if let Some(core) = weak.upgrade() {
                    core.on_url_load_complete(result);
                }
            }),
        );
        *self.request.borrow_mut() = Some(handle);
    }

    /// `OnURLLoadComplete`.
    ///
    /// # Panics
    ///
    /// Panics when the request is not in progress, as the C++ `CHECK_EQ` does.
    fn on_url_load_complete(&self, result: TokenLoadResult) {
        assert_eq!(self.state.get(), State::GetAccessTokenStarted);
        self.end_get_access_token(result);
    }

    /// `EndGetAccessToken`: turns the answer into the token or into an error.
    fn end_get_access_token(&self, result: TokenLoadResult) {
        assert_eq!(self.state.get(), State::GetAccessTokenStarted);
        self.state.set(State::GetAccessTokenDone);
        if let Some(start) = self.network_request_start.take() {
            self.latencies.set(Latencies {
                network: Some(self.task_queue.now_ticks() - start),
                challenge_signing: None,
            });
        }
        // A network error, or a response without headers, is a connection error.
        let response_code = match result.response_code {
            Some(response_code) if result.net_error == NET_OK => response_code,
            _ => {
                self.record_response_code_uma(i64::from(result.net_error));
                self.on_get_token_failure(&GoogleServiceAuthError::from_connection_error(
                    result.net_error,
                ));
                return;
            }
        };
        self.record_response_code_uma(i64::from(response_code));

        let body = result.body.unwrap_or_default();
        // The body is read as UTF-8: a body that is not UTF-8 does not parse.
        let body_text = std::str::from_utf8(&body).unwrap_or("");
        let body_message = String::from_utf8_lossy(&body).into_owned();

        if response_code == 200 {
            let mut token_response = TokenResponse::default();
            if parse_get_access_token_success_response(
                body_text,
                &mut token_response,
                self.task_queue.now(),
            ) {
                self.record_oauth2_response(OAuth2Response::Ok);
                self.on_get_token_success(&token_response);
            } else {
                self.record_oauth2_response(OAuth2Response::OkUnexpectedFormat);
                self.on_get_token_failure(&GoogleServiceAuthError::from_service_unavailable(
                    &body_message,
                ));
            }
            return;
        }

        let (oauth2_error, error_subtype, error_description) =
            parse_get_access_token_failure_response(body_text);
        let response = oauth2_response_error_to_oauth2_response(&oauth2_error);
        self.record_oauth2_response(response);

        let error = match response {
            OAuth2Response::Ok
            | OAuth2Response::OkUnexpectedFormat
            | OAuth2Response::TokenBindingChallenge
            | OAuth2Response::ConsentRequired => {
                unreachable!("the token endpoint does not send this response")
            }
            OAuth2Response::RateLimitExceeded | OAuth2Response::InternalFailure => Some(
                GoogleServiceAuthError::from_service_unavailable(&body_message),
            ),
            OAuth2Response::InvalidGrant => {
                Some(self.create_error_for_invalid_grant(&error_subtype, &error_description))
            }
            OAuth2Response::InvalidScope => Some(
                GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                    ScopeLimitedUnrecoverableErrorReason::InvalidScope,
                ),
            ),
            OAuth2Response::RestrictedClient => Some(
                GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                    ScopeLimitedUnrecoverableErrorReason::RestrictedClient,
                ),
            ),
            OAuth2Response::AdminPolicyEnforced => Some(
                GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                    ScopeLimitedUnrecoverableErrorReason::AdminPolicyEnforced,
                ),
            ),
            OAuth2Response::AccessDenied => Some(
                GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                    ScopeLimitedUnrecoverableErrorReason::AccessDenied,
                ),
            ),
            OAuth2Response::InvalidRequest
            | OAuth2Response::InvalidClient
            | OAuth2Response::UnauthorizedClient
            | OAuth2Response::UnsuportedGrantType => {
                Some(GoogleServiceAuthError::from_service_error(&body_message))
            }
            OAuth2Response::UnknownError | OAuth2Response::ErrorUnexpectedFormat => None,
        };

        let error = error.unwrap_or_else(|| {
            // The code is not 200 here, since the 200 case returned above.
            if response_code == 403 || response_code == 407 || response_code >= 500 {
                GoogleServiceAuthError::from_service_unavailable(&body_message)
            } else {
                GoogleServiceAuthError::from_service_error(&body_message)
            }
        });
        self.on_get_token_failure(&error);
    }

    /// `CreateErrorForInvalidGrant`.
    fn create_error_for_invalid_grant(
        &self,
        error_subtype: &str,
        _error_description: &str,
    ) -> GoogleServiceAuthError {
        if self.config.chromeos_rapt_errors {
            // ChromeOS cannot handle RAPT re-authentication requests. Treating
            // them as an unrecoverable error keeps a RAPT-protected scope from
            // sending the user into a re-authentication loop.
            let subtype = error_subtype.to_ascii_lowercase();
            if subtype == "rapt_required" || subtype == "invalid_rapt" {
                return GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                    ScopeLimitedUnrecoverableErrorReason::InvalidGrantRaptError,
                );
            }
        }
        // A persistent error that requires the user to sign in again.
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        )
    }

    /// `OnGetTokenSuccess`.
    fn on_get_token_success(&self, token_response: &TokenResponse) {
        self.base.fire_on_get_token_success(token_response);
    }

    /// `OnGetTokenFailure`: the fetcher is in the error state.
    fn on_get_token_failure(&self, error: &GoogleServiceAuthError) {
        self.state.set(State::Error);
        self.base.fire_on_get_token_failure(error);
    }

    /// `RecordResponseCodeUma`, which the Gaia flavour records.
    fn record_response_code_uma(&self, sample: i64) {
        if self.config.gaia_histograms {
            metrics::record(OAUTH2_NET_RESPONSE_CODE_HISTOGRAM_NAME, sample);
        }
    }

    /// `RecordOAuth2Response`, which the Gaia flavour records.
    fn record_oauth2_response(&self, response: OAuth2Response) {
        if self.config.gaia_histograms {
            metrics::record(OAUTH2_RESPONSE_HISTOGRAM_NAME, response as i64);
        }
    }
}

/// `MakeGetAccessTokenBody`: the form body of the token request.
///
/// # Panics
///
/// Panics when both or neither of the refresh token and the auth code are set.
pub fn make_get_access_token_body(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
    auth_code: &str,
    scopes: &[String],
) -> String {
    assert_ne!(refresh_token.is_empty(), auth_code.is_empty());
    let enc_client_id = escape_url_encoded_data(client_id.as_bytes(), true);
    let enc_client_secret = escape_url_encoded_data(client_secret.as_bytes(), true);
    let (key, grant_type, value) = if refresh_token.is_empty() {
        ("code", "authorization_code", auth_code)
    } else {
        ("refresh_token", "refresh_token", refresh_token)
    };
    let enc_value = escape_url_encoded_data(value.as_bytes(), true);
    let mut body = format!(
        "client_id={enc_client_id}&client_secret={enc_client_secret}&grant_type={grant_type}&{key}={enc_value}"
    );
    if !scopes.is_empty() {
        let scopes_string = scopes.join(" ");
        body.push_str("&scope=");
        body.push_str(&escape_url_encoded_data(scopes_string.as_bytes(), true));
    }
    body
}

/// `ParseGetAccessTokenSuccessResponse`. It returns true when the body holds an
/// access token and a lifetime. The expiration is 9/10 of the lifetime from `now`.
pub fn parse_get_access_token_success_response(
    response_body: &str,
    token_response: &mut TokenResponse,
    now: chromium_base::time::Time,
) -> bool {
    let Some(value) = Value::from_json_with(response_body, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return false;
    };
    let Some(dict) = value.as_dict() else {
        return false;
    };
    if let Some(refresh_token) = dict.get("refresh_token").and_then(Value::as_str) {
        token_response.refresh_token = refresh_token.to_owned();
    }
    if let Some(id_token) = dict.get("id_token").and_then(Value::as_str) {
        token_response.id_token = id_token.to_owned();
    }
    let access_token = dict.get("access_token").and_then(Value::as_str);
    if let Some(access_token) = access_token {
        token_response.access_token = access_token.to_owned();
    }
    let expires_in = dict.get("expires_in").and_then(Value::as_int);
    let ok = access_token.is_some() && expires_in.is_some();
    if let (true, Some(expires_in)) = (ok, expires_in) {
        // `9 * expires_in / 10` seconds, computed without overflow.
        let seconds = 9 * i64::from(expires_in) / 10;
        token_response.expiration_time = now + TimeDelta::from_secs(seconds);
    }
    ok
}

/// `ParseGetAccessTokenFailureResponse`: the `error`, `error_subtype` and
/// `error_description` of a failed response. The strings are empty when the body
/// does not parse, or when it has no `error`, as the C++ outputs stay empty.
pub fn parse_get_access_token_failure_response(response_body: &str) -> (String, String, String) {
    let mut error = String::new();
    let mut error_subtype = String::new();
    let mut error_description = String::new();
    let Some(value) = Value::from_json_with(response_body, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return (error, error_subtype, error_description);
    };
    let Some(dict) = value.as_dict() else {
        return (error, error_subtype, error_description);
    };
    let Some(error_value) = dict.get("error").and_then(Value::as_str) else {
        return (error, error_subtype, error_description);
    };
    error = error_value.to_owned();
    if let Some(subtype) = dict.get("error_subtype").and_then(Value::as_str) {
        error_subtype = subtype.to_owned();
    }
    if let Some(description) = dict.get("error_description").and_then(Value::as_str) {
        error_description = description.to_owned();
    }
    (error, error_subtype, error_description)
}
