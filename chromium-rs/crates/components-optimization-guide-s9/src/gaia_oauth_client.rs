// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/gaia_oauth_client.h` and `.cc`.
//!
//! `GaiaOAuthClient` gets and refreshes OAuth2 tokens, and calls the userinfo,
//! tokeninfo and account capabilities APIs. It supports one request at a time.
//!
//! The network and the scheduling are taken from [`GaiaOAuthEnvironment`],
//! which the caller supplies. It stands for `SimpleURLLoader`,
//! `SharedURLLoaderFactory` and the task runner of the C++ code, and for the
//! URLs of `GaiaUrls::GetInstance()`. The back-off is `net::BackoffEntry`
//! from `net-base-s3`. Its policy is a constant, so the entry borrows a
//! `static`.
//!
//! Differences from the C++:
//!
//! - The delegate is held as a [`Weak`] pointer, which is the non-owning
//!   pointer of the C++ code. A delegate that has been dropped gets no call.
//! - Callbacks run after the internal borrow is released, so a delegate may
//!   call back into the client. The C++ code calls them while it is inside
//!   its own method.
//! - The traffic annotations are not kept, since they have no behaviour.
//! - The credentials mode is `GetOmitCredentialsModeForGaiaRequests`, which
//!   is always `kOmitBug_775438_Workaround`. The request carries that value.
//!   The function is in `google_apis/credentials_mode.cc`, which
//!   `google-apis-common-s1` ports. That crate is `planned` in INDEX.tsv, so
//!   the constant is written here.
//! - Request bodies and auth codes are `&str`, since the caller passes text.
//!   The response body is bytes. A body that is not UTF-8 gives no
//!   dictionary, as `JSONReader::ReadDict` does.
//! - `GetAccountCapabilities` with no names builds an empty body, and the
//!   request is sent as a `GET`.
//! - `VLOG` messages are not written.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::time::{Clock, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use url_s2::gurl::GURL;

/// `gaia::OAuthClientInfo`: the Google console client of the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OAuthClientInfo {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

/// `GaiaOAuthClient::Delegate`. The methods that the C++ class does not make
/// pure have an empty default.
pub trait Delegate {
    /// Invoked on a successful response to the GetTokensFromAuthCode request.
    fn on_get_tokens_response(
        &self,
        _refresh_token: &str,
        _access_token: &str,
        _expires_in_seconds: i32,
    ) {
    }

    /// Invoked on a successful response to the RefreshToken request.
    fn on_refresh_token_response(&self, _access_token: &str, _expires_in_seconds: i32) {}

    /// Invoked on a successful response to the GetUserEmail request.
    fn on_get_user_email_response(&self, _user_email: &str) {}

    /// Invoked on a successful response to the GetUserId request.
    fn on_get_user_id_response(&self, _user_id: &str) {}

    /// Invoked on a successful response to the GetUserInfo request.
    fn on_get_user_info_response(&self, _user_info: &Dict) {}

    /// Invoked on a successful response to the GetTokenInfo request.
    fn on_get_token_info_response(&self, _token_info: &Dict) {}

    /// Invoked on a successful response to the GetAccountCapabilities request.
    fn on_get_account_capabilities_response(&self, _account_capabilities: &Dict) {}

    /// Invoked when there is an OAuth error with one of the requests.
    fn on_oauth_error(&self);

    /// Invoked when there is a network error or upon receiving an invalid
    /// response, after the maximum number of retries. If max_retries is -1,
    /// this is never invoked.
    fn on_network_error(&self, response_code: i32);
}

/// A request that the client sends. It is the `ResourceRequest` and the body
/// of `SimpleURLLoader` that the C++ code builds.
#[derive(Clone, Debug)]
pub struct OAuthRequest {
    pub url: GURL,
    /// `GET`, or `POST` when there is a body.
    pub method: &'static str,
    /// `Authorization` and `X-HTTP-Method-Override`, when they are set.
    pub headers: Vec<(&'static str, String)>,
    /// The body, sent as `application/x-www-form-urlencoded`.
    pub post_body: Option<String>,
    /// `resource_request->credentials_mode`: the value of
    /// `GetOmitCredentialsModeForGaiaRequests()`.
    pub credentials_mode: CredentialsMode,
}

/// The answer to an [`OAuthRequest`].
#[derive(Clone, Debug)]
pub struct OAuthResponse {
    /// The HTTP status code, or -1 when there is no response info.
    pub response_code: i32,
    /// The body, or `None` when the body is missing.
    pub body: Option<Vec<u8>>,
}

/// The URLs that the client calls. They are the values of `GaiaUrls`.
#[derive(Clone, Debug, Default)]
pub struct OAuthUrls {
    pub oauth2_token_url: GURL,
    pub oauth_user_info_url: GURL,
    pub oauth2_token_info_url: GURL,
    pub account_capabilities_batch_get_url: GURL,
}

/// What the client needs from its caller: the network, the scheduler, the
/// clock and the URLs.
pub trait GaiaOAuthEnvironment {
    /// The URLs of `GaiaUrls::GetInstance()`.
    fn urls(&self) -> &OAuthUrls;

    /// The clock of the back-off entries.
    fn clock(&self) -> Rc<dyn Clock>;

    /// `SingleThreadTaskRunner::PostDelayedTask`.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// Sends `request` once, with no retries. `SimpleURLLoader` and
    /// `SharedURLLoaderFactory` do this in C++. `on_complete` runs once with
    /// the answer, possibly later.
    fn send(&self, request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>);
}

/// `GaiaOAuthClient::Core::RequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestType {
    NoPendingRequest,
    TokensFromAuthCode,
    RefreshToken,
    TokenInfo,
    UserEmail,
    UserId,
    UserInfo,
    AccountCapabilities,
}

/// The back-off policy of `GaiaOAuthClient::Core`.
static BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 2,
    initial_delay_ms: 700,
    multiply_factor: 1.4,
    jitter_factor: 0.4,
    maximum_backoff_ms: 15 * 60 * 1000,
    entry_lifetime_ms: 2 * 60 * 1000,
    always_use_initial_delay: false,
};

const HTTP_OK: i32 = 200;
const HTTP_BAD_REQUEST: i32 = 400;
const HTTP_UNAUTHORIZED: i32 = 401;

/// The parts of a request that `GaiaOAuthClient::Core::MakeRequest` stores.
struct RequestParts {
    request_type: RequestType,
    url: GURL,
    post_body: String,
    authorization_header: String,
    http_method_override_header: String,
}

/// `GaiaOAuthClient::Core`: the state of the one request in flight.
struct Core {
    env: Rc<dyn GaiaOAuthEnvironment>,
    backoff_entry: BackoffEntry<'static>,
    num_retries: i32,
    max_retries: i32,
    url: GURL,
    post_body: String,
    authorization_header: String,
    http_method_override_header: String,
    delegate: Option<Weak<dyn Delegate>>,
    request_in_flight: bool,
    request_type: RequestType,
    /// Alive while the owning [`GaiaOAuthClient`] is. It stands for the
    /// `WeakPtr` of the C++ client, which tells whether `this` was deleted.
    client_alive: Weak<()>,
}

/// A delegate that is still alive, or `None`.
type LiveDelegate = Option<Rc<dyn Delegate>>;

/// What `handle_response` decided, to be carried out without a borrow held.
enum Plan {
    Retry,
    OAuthError(LiveDelegate),
    NetworkError(LiveDelegate, i32),
    Deliver {
        request_type: RequestType,
        dict: Dict,
        delegate: LiveDelegate,
    },
}

/// `gaia::GaiaOAuthClient`. Supports one request at a time. For parallel
/// requests, create several clients.
pub struct GaiaOAuthClient {
    core: Rc<RefCell<Core>>,
    _client_alive: Rc<()>,
}

impl GaiaOAuthClient {
    /// `GaiaOAuthClient(url_loader_factory)`. The environment takes the place
    /// of the URL loader factory.
    pub fn new(env: Rc<dyn GaiaOAuthEnvironment>) -> Self {
        let client_alive = Rc::new(());
        let core = Core {
            backoff_entry: BackoffEntry::with_shared_clock(&BACKOFF_POLICY, env.clock()),
            env,
            num_retries: 0,
            max_retries: 0,
            url: GURL::default(),
            post_body: String::new(),
            authorization_header: String::new(),
            http_method_override_header: String::new(),
            delegate: None,
            request_in_flight: false,
            request_type: RequestType::NoPendingRequest,
            client_alive: Rc::downgrade(&client_alive),
        };
        Self {
            core: Rc::new(RefCell::new(core)),
            _client_alive: client_alive,
        }
    }

    /// Given an OAuth2 authorization code, fetches the refresh token and an
    /// access token. `max_retries` is the number of retries after a network
    /// error or an invalid response, and -1 means no limit.
    pub fn get_tokens_from_auth_code(
        &self,
        oauth_client_info: &OAuthClientInfo,
        auth_code: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        let post_body = format!(
            "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code",
            escape(auth_code),
            escape(&oauth_client_info.client_id),
            escape(&oauth_client_info.client_secret),
            escape(&oauth_client_info.redirect_uri),
        );
        let url = self.oauth2_token_url();
        make_request(
            &self.core,
            RequestParts {
                request_type: RequestType::TokensFromAuthCode,
                url,
                post_body,
                authorization_header: String::new(),
                http_method_override_header: String::new(),
            },
            max_retries,
            delegate,
        );
    }

    /// Given a refresh token, fetches a fresh access token. If `scopes` is not
    /// empty, the access token is for those scopes.
    pub fn refresh_token(
        &self,
        oauth_client_info: &OAuthClientInfo,
        refresh_token: &str,
        scopes: &[String],
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        let mut post_body = format!(
            "refresh_token={}&client_id={}&client_secret={}&grant_type=refresh_token",
            escape(refresh_token),
            escape(&oauth_client_info.client_id),
            escape(&oauth_client_info.client_secret),
        );
        if !scopes.is_empty() {
            post_body.push_str("&scope=");
            post_body.push_str(&escape(&scopes.join(" ")));
        }
        let url = self.oauth2_token_url();
        make_request(
            &self.core,
            RequestParts {
                request_type: RequestType::RefreshToken,
                url,
                post_body,
                authorization_header: String::new(),
                http_method_override_header: String::new(),
            },
            max_retries,
            delegate,
        );
    }

    /// Calls the userinfo API for the email address of the access token.
    pub fn get_user_email(
        &self,
        oauth_access_token: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        self.get_user_info_impl(
            RequestType::UserEmail,
            oauth_access_token,
            max_retries,
            delegate,
        );
    }

    /// Calls the userinfo API for the gaia ID of the access token.
    pub fn get_user_id(
        &self,
        oauth_access_token: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        self.get_user_info_impl(
            RequestType::UserId,
            oauth_access_token,
            max_retries,
            delegate,
        );
    }

    /// Calls the userinfo API for all the user info of the access token.
    pub fn get_user_info(
        &self,
        oauth_access_token: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        self.get_user_info_impl(
            RequestType::UserInfo,
            oauth_access_token,
            max_retries,
            delegate,
        );
    }

    /// Calls the tokeninfo API for an access token.
    pub fn get_token_info(
        &self,
        oauth_access_token: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        self.get_token_info_impl("access_token", oauth_access_token, max_retries, delegate);
    }

    /// Calls the tokeninfo API for a token handle.
    pub fn get_token_handle_info(
        &self,
        token_handle: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        self.get_token_info_impl("token_handle", token_handle, max_retries, delegate);
    }

    /// Calls the account capabilities API for the named capabilities.
    pub fn get_account_capabilities(
        &self,
        oauth_access_token: &str,
        capabilities_names: &[&str],
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        let mut post_body = String::new();
        for (index, name) in capabilities_names.iter().enumerate() {
            post_body.push_str(if index == 0 { "names=" } else { "&names=" });
            post_body.push_str(&escape(name));
        }
        let url = self
            .core
            .borrow()
            .env
            .urls()
            .account_capabilities_batch_get_url
            .clone();
        make_request(
            &self.core,
            RequestParts {
                request_type: RequestType::AccountCapabilities,
                url,
                post_body,
                authorization_header: format!("Bearer {oauth_access_token}"),
                http_method_override_header: "GET".to_owned(),
            },
            max_retries,
            delegate,
        );
    }

    fn oauth2_token_url(&self) -> GURL {
        self.core.borrow().env.urls().oauth2_token_url.clone()
    }

    fn get_user_info_impl(
        &self,
        request_type: RequestType,
        oauth_access_token: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        let url = self.core.borrow().env.urls().oauth_user_info_url.clone();
        make_request(
            &self.core,
            RequestParts {
                request_type,
                url,
                post_body: String::new(),
                authorization_header: format!("OAuth {oauth_access_token}"),
                http_method_override_header: String::new(),
            },
            max_retries,
            delegate,
        );
    }

    fn get_token_info_impl(
        &self,
        qualifier: &str,
        query: &str,
        max_retries: i32,
        delegate: Weak<dyn Delegate>,
    ) {
        let post_body = format!("{qualifier}={}", escape(query));
        let url = self.core.borrow().env.urls().oauth2_token_info_url.clone();
        make_request(
            &self.core,
            RequestParts {
                request_type: RequestType::TokenInfo,
                url,
                post_body,
                authorization_header: String::new(),
                http_method_override_header: String::new(),
            },
            max_retries,
            delegate,
        );
    }
}

/// `escape` of the request bodies: `base::EscapeUrlEncodedData(s, true)`.
fn escape(text: &str) -> String {
    escape_url_encoded_data(text.as_bytes(), true)
}

/// `Core::MakeRequest`: stores the request, then sends it.
fn make_request(
    core: &Rc<RefCell<Core>>,
    parts: RequestParts,
    max_retries: i32,
    delegate: Weak<dyn Delegate>,
) {
    {
        let mut c = core.borrow_mut();
        debug_assert_eq!(c.request_type, RequestType::NoPendingRequest);
        c.request_type = parts.request_type;
        c.delegate = Some(delegate);
        c.num_retries = 0;
        c.max_retries = max_retries;
        c.url = parts.url;
        c.post_body = parts.post_body;
        c.authorization_header = parts.authorization_header;
        c.http_method_override_header = parts.http_method_override_header;
    }
    send_request(core);
}

/// `Core::SendRequest`: sends now, or later when the back-off rejects it.
fn send_request(core: &Rc<RefCell<Core>>) {
    let (reject, delay, env) = {
        let c = core.borrow();
        (
            c.backoff_entry.should_reject_request(),
            c.backoff_entry.get_time_until_release(),
            c.env.clone(),
        )
    };
    if reject {
        let weak = Rc::downgrade(core);
        env.post_delayed_task(
            delay,
            Box::new(move || {
                if let Some(core) = weak.upgrade() {
                    send_request_impl(&core);
                }
            }),
        );
    } else {
        send_request_impl(core);
    }
}

/// `Core::SendRequestImpl`: builds the request and hands it to the loader.
fn send_request_impl(core: &Rc<RefCell<Core>>) {
    let (request, env) = {
        let mut c = core.borrow_mut();
        debug_assert!(!c.request_in_flight, "Tried to fetch two things at once!");
        c.request_in_flight = true;
        let mut headers = Vec::new();
        if !c.authorization_header.is_empty() {
            headers.push(("Authorization", c.authorization_header.clone()));
        }
        if !c.http_method_override_header.is_empty() {
            headers.push((
                "X-HTTP-Method-Override",
                c.http_method_override_header.clone(),
            ));
        }
        let has_body = !c.post_body.is_empty();
        let request = OAuthRequest {
            url: c.url.clone(),
            method: if has_body { "POST" } else { "GET" },
            headers,
            post_body: has_body.then(|| c.post_body.clone()),
            credentials_mode: CredentialsMode::kOmitBug_775438_Workaround,
        };
        (request, c.env.clone())
    };
    let weak = Rc::downgrade(core);
    env.send(
        request,
        Box::new(move |response| {
            if let Some(core) = weak.upgrade() {
                on_url_load_complete(&core, response);
            }
        }),
    );
}

/// `Core::OnURLLoadComplete`: handles the answer, and retries if needed.
fn on_url_load_complete(core: &Rc<RefCell<Core>>, response: OAuthResponse) {
    let client_alive = core.borrow().client_alive.clone();
    let should_retry = handle_response(core, response);
    if should_retry {
        {
            let mut c = core.borrow_mut();
            c.num_retries += 1;
            c.backoff_entry.inform_of_request(false);
        }
        send_request(core);
    } else if client_alive.upgrade().is_some() {
        core.borrow_mut().backoff_entry.inform_of_request(true);
    }
}

/// `Core::HandleResponse`. Returns whether the request should be retried. The
/// delegate is called after the borrow of the state is released.
fn handle_response(core: &Rc<RefCell<Core>>, response: OAuthResponse) -> bool {
    let plan = {
        let mut c = core.borrow_mut();
        c.request_in_flight = false;
        let delegate = c.delegate.as_ref().and_then(Weak::upgrade);
        let response_code = response.response_code;
        // HTTP_BAD_REQUEST means the arguments are invalid. HTTP_UNAUTHORIZED
        // means the access or refresh token is invalid. No point retrying.
        if response_code == HTTP_BAD_REQUEST || response_code == HTTP_UNAUTHORIZED {
            Plan::OAuthError(delegate)
        } else {
            let dict = if response_code == HTTP_OK {
                response.body.as_deref().and_then(parse_dict)
            } else {
                None
            };
            match dict {
                None => {
                    // If the error was not HTTP_BAD_REQUEST, the request may be
                    // retried, until the limit is reached.
                    if c.max_retries != -1 && c.num_retries >= c.max_retries {
                        c.request_type = RequestType::NoPendingRequest;
                        Plan::NetworkError(delegate, response_code)
                    } else {
                        Plan::Retry
                    }
                }
                Some(dict) => {
                    let request_type = c.request_type;
                    c.request_type = RequestType::NoPendingRequest;
                    Plan::Deliver {
                        request_type,
                        dict,
                        delegate,
                    }
                }
            }
        }
    };
    match plan {
        Plan::Retry => true,
        Plan::OAuthError(delegate) => {
            if let Some(delegate) = delegate {
                delegate.on_oauth_error();
            }
            false
        }
        Plan::NetworkError(delegate, response_code) => {
            if let Some(delegate) = delegate {
                delegate.on_network_error(response_code);
            }
            false
        }
        Plan::Deliver {
            request_type,
            dict,
            delegate,
        } => {
            deliver(request_type, &dict, delegate.as_deref());
            false
        }
    }
}

/// Parses a body with `JSONReader::ReadDict(body, JSON_PARSE_CHROMIUM_EXTENSIONS)`.
/// A body that is not UTF-8, or that is not an object, gives `None`.
fn parse_dict(body: &[u8]) -> Option<Dict> {
    let text = std::str::from_utf8(body).ok()?;
    match Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::Dict(dict)) => Some(dict),
        _ => None,
    }
}

/// `FindString`: the string under `key`, if the value is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key)?.as_str()
}

/// Calls the delegate for a successful response, as the `switch` of
/// `Core::HandleResponse` does.
fn deliver(request_type: RequestType, dict: &Dict, delegate: Option<&dyn Delegate>) {
    let Some(delegate) = delegate else {
        return;
    };
    match request_type {
        RequestType::UserEmail => {
            delegate.on_get_user_email_response(find_string(dict, "email").unwrap_or(""));
        }
        RequestType::UserId => {
            delegate.on_get_user_id_response(find_string(dict, "id").unwrap_or(""));
        }
        RequestType::UserInfo => delegate.on_get_user_info_response(dict),
        RequestType::TokenInfo => delegate.on_get_token_info_response(dict),
        RequestType::TokensFromAuthCode | RequestType::RefreshToken => {
            let access_token = find_string(dict, "access_token").unwrap_or("");
            let refresh_token = find_string(dict, "refresh_token").unwrap_or("");
            let expires_in_seconds = dict.get("expires_in").and_then(Value::as_int).unwrap_or(0);
            if access_token.is_empty() {
                delegate.on_oauth_error();
            } else if request_type == RequestType::RefreshToken {
                delegate.on_refresh_token_response(access_token, expires_in_seconds);
            } else {
                delegate.on_get_tokens_response(refresh_token, access_token, expires_in_seconds);
            }
        }
        RequestType::AccountCapabilities => delegate.on_get_account_capabilities_response(dict),
        RequestType::NoPendingRequest => unreachable!("NOTREACHED: a response without a request"),
    }
}

#[cfg(test)]
mod tests;
