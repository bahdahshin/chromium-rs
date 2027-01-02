// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/projector_app/projector_xhr_sender.{h,cc}`.
//!
//! The network is taken as the trait [`SimpleUrlLoaderFactory`]: the factory
//! starts a request with the options that the C++ sets on
//! `network::SimpleURLLoader` and calls back once with the body, the response
//! code and the net error. The API key and the Drive playback feature come from
//! [`ProjectorXhrEnvironment`]. The OAuth token comes from
//! [`ProjectorOAuthTokenFetcher`].
//!
//! The C++ `WeakPtrFactory` is a `Weak` reference to the shared state: when the
//! sender is dropped, the callbacks of pending requests are dropped without
//! running, as with an invalidated `WeakPtr`.
//!
//! `projector::mojom::XhrResponse` is not in `chromium-mojom`, so the types
//! of `public/mojom/projector_types.mojom` that this file uses are defined
//! here.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::strings::match_pattern;
use components_user_manager_s1::account_id::AccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_ACCESS_DENIED, ERR_TIMED_OUT, OK};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::projector_app_client::ProjectorAppClient;
use crate::projector_oauth_token_fetcher::{
    AccessTokenRequestCallback, OAuthIdentityManager, ProjectorOAuthTokenFetcher,
};
use crate::simple_url_loader::{
    LoadResult, LoaderOptions, ResourceRequest, SimpleUrlLoaderFactory, TrafficAnnotation, Upload,
};
use components_signin_s1::access_token_info::AccessTokenInfo;

/// `kDriveV3BaseUrl`.
pub const DRIVE_V3_BASE_URL: &str = "https://www.googleapis.com/drive/v3/files/";

/// `projector::mojom::RequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestType {
    Post = 0,
    Get = 1,
    Patch = 2,
    Delete = 3,
}

/// `projector::mojom::XhrResponseCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XhrResponseCode {
    Success = 0,
    TokenFetchFailure = 1,
    XhrFetchFailure = 2,
    UnsupportedUrl = 3,
    InvalidAccountEmail = 4,
}

/// `projector::mojom::JsNetErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsNetErrorCode {
    NoError = 0,
    AccessDenied = 1,
    FileNotFound = 2,
    FfSilentError = 3,
    CustomError = 4,
    Exception = 5,
    HttpError = 6,
    Abort = 7,
    Timeout = 8,
    Offline = 9,
}

/// `projector::mojom::XhrResponse`. The C++ `string` is kept as bytes: the
/// body of a response is passed on as it was received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XhrResponse {
    pub response: Vec<u8>,
    pub response_code: XhrResponseCode,
    pub net_error_code: Option<JsNetErrorCode>,
}

/// Callback triggered when a XHR request is completed.
pub type SendRequestCallback = Box<dyn FnOnce(XhrResponse)>;

/// `base::flat_map<std::string, std::string>` of the request headers.
pub type Headers = Vec<(String, String)>;

/// The environment of the sender that the C++ reads from globals and from
/// `GetAPIKey()` and the `features::` functions.
pub trait ProjectorXhrEnvironment {
    /// `google_apis::GetAPIKey()`.
    fn api_key(&self) -> String;
    /// `features::IsProjectorUseDVSPlaybackEndpointEnabled()`.
    fn is_dvs_playback_endpoint_enabled(&self) -> bool;
}

/// The state that the callbacks reach through a `Weak` reference.
struct Shared<I: OAuthIdentityManager> {
    oauth_token_fetcher: ProjectorOAuthTokenFetcher<I>,
    url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
    environment: Rc<dyn ProjectorXhrEnvironment>,
    account_id: AccountId,
    /// `next_request_id_`.
    next_request_id: Cell<i32>,
    /// `loader_map_`. The value is `None` while the request is starting, as
    /// the C++ inserts the loader after the download has been started.
    loader_map: RefCell<BTreeMap<i32, Option<Box<dyn Any>>>>,
}

/// Projector XHR sender. Used by Projector App to send XHR requests.
pub struct ProjectorXhrSender<I: OAuthIdentityManager> {
    shared: Rc<Shared<I>>,
}

/// `IsDVSPlaybackUrl`.
fn is_dvs_playback_url(url: &GURL) -> bool {
    if !url.is_valid() {
        return false;
    }
    // Compare origins with url::Origin, not with the text of the URL.
    let expected_origin = Origin::create(
        &Url::default(),
        &gurl("https://workspacevideo-pa.googleapis.com"),
    );
    if Origin::create(&Url::default(), url) != expected_origin {
        return false;
    }
    match_pattern(
        url.spec(),
        "https://workspacevideo-pa.googleapis.com/v1/drive/media/*/playback",
    )
}

/// `kUrlAllowlist`: the origin and the path prefix of each allowed URL.
const URL_ALLOWLIST: [(&str, &str); 5] = [
    ("https://www.googleapis.com", "/drive/v3/files/"),
    ("https://www.googleapis.com", "/upload/drive/v3/files/"),
    // The web component is updated with the base URL that forces the primary
    // account credential. Until then, this prefix stays.
    ("https://drive.google.com", "/get_video_info"),
    ("https://drive.google.com", "/u/0/get_video_info"),
    (
        "https://translation.googleapis.com",
        "/language/translate/v2",
    ),
];

/// `IsUrlAllowlisted`.
fn is_url_allowlisted(url_string: &str, environment: &dyn ProjectorXhrEnvironment) -> bool {
    let url = gurl(url_string);
    if !url.is_valid() {
        return false;
    }
    if environment.is_dvs_playback_endpoint_enabled() && is_dvs_playback_url(&url) {
        return true;
    }
    let target_origin = Origin::create(&Url::default(), &url);
    let canonical_path = url.path();
    for (origin, path_prefix) in URL_ALLOWLIST {
        let allowed_origin = Origin::create(&Url::default(), &gurl(origin));
        if target_origin != allowed_origin {
            continue;
        }
        if canonical_path.starts_with(path_prefix.as_bytes()) {
            return true;
        }
    }
    false
}

/// `RequestTypeToString`.
pub fn request_type_to_string(method: RequestType) -> &'static str {
    match method {
        RequestType::Post => "POST",
        RequestType::Get => "GET",
        RequestType::Patch => "PATCH",
        RequestType::Delete => "DELETE",
    }
}

/// `kNetworkTrafficAnnotationTag`: the annotation of a request without cookies.
const TRAFFIC_ANNOTATION: TrafficAnnotation = TrafficAnnotation("projector_xhr_loader");

/// `kNetworkTrafficAnnotationTagAllowCookie`.
const TRAFFIC_ANNOTATION_ALLOW_COOKIE: TrafficAnnotation =
    TrafficAnnotation("projector_xhr_loader_allow_cookie");

/// `kMaxRetries`: three times is an arbitrary number to start with.
const MAX_RETRIES: i32 = 3;

/// `HandleAccessTokenErrorState`. The logging of the C++ is left out.
fn handle_access_token_error_state(
    account_id: &AccountId,
    email: &str,
    error: &GoogleServiceAuthError,
) {
    if error.state() == State::InvalidGaiaCredentials {
        <dyn ProjectorAppClient>::get().handle_account_reauth(account_id, email);
    }
}

/// `GetJsNetErrorCodeFromNetError`.
pub fn get_js_net_error_code_from_net_error(net_error_code: i32) -> JsNetErrorCode {
    match net_error_code {
        OK => JsNetErrorCode::NoError,
        ERR_ACCESS_DENIED => JsNetErrorCode::AccessDenied,
        ERR_ABORTED => JsNetErrorCode::Abort,
        ERR_TIMED_OUT => JsNetErrorCode::Timeout,
        _ => JsNetErrorCode::HttpError,
    }
}

/// `CreateXhrResposne`. The net error code is set separately when needed.
fn create_xhr_response(response_body: Vec<u8>, response_code: XhrResponseCode) -> XhrResponse {
    XhrResponse {
        response: response_body,
        response_code,
        net_error_code: None,
    }
}

impl<I: OAuthIdentityManager + 'static> ProjectorXhrSender<I> {
    /// Creates a sender that reads the accounts and tokens of
    /// `identity_manager`, sends through `url_loader_factory`, and acts for
    /// `account_id`.
    pub fn new(
        identity_manager: Rc<I>,
        url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
        environment: Rc<dyn ProjectorXhrEnvironment>,
        account_id: AccountId,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                oauth_token_fetcher: ProjectorOAuthTokenFetcher::new(identity_manager),
                url_loader_factory,
                environment,
                account_id,
                next_request_id: Cell::new(0),
                loader_map: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// Sends a XHR request and calls `callback` when it completes.
    ///
    /// There are three ways to authorize a request:
    /// 1. API key: when `use_api_key` is true, the request is anonymous and the
    ///    end user credentials are ignored.
    /// 2. Account email: by default the primary account email is used to get
    ///    the OAuth token. If `account_email` is given, it is used instead.
    /// 3. Credentials: when `use_credentials` is true, the request is sent with
    ///    cookies along with the auth token.
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        url: &GURL,
        method: RequestType,
        request_body: Option<String>,
        use_credentials: bool,
        use_api_key: bool,
        callback: SendRequestCallback,
        headers: Option<Headers>,
        account_email: Option<String>,
    ) {
        let url_text = std::str::from_utf8(url.spec()).unwrap_or("");
        if !is_url_allowlisted(url_text, self.shared.environment.as_ref()) {
            callback(create_xhr_response(
                Vec::new(),
                XhrResponseCode::UnsupportedUrl,
            ));
            return;
        }

        let mut request_url = url.clone();
        if use_api_key {
            request_url = append_query_parameter(
                &Url::default(),
                url,
                "key",
                &self.shared.environment.api_key(),
            );
            // Use end user credentials or API key to authorize the request.
            // No OAuth token is needed.
            send_request(
                &self.shared,
                request_url,
                method,
                request_body,
                String::new(),
                headers,
                false,
                callback,
            );
            return;
        }

        // Send the request with an OAuth token. An absent account email is
        // accepted and falls back to the primary account email.
        if !self.is_valid_email(account_email.as_deref()) {
            callback(create_xhr_response(
                Vec::new(),
                XhrResponseCode::InvalidAccountEmail,
            ));
            return;
        }

        let email = match account_email {
            Some(email) if !email.is_empty() => email,
            _ => {
                self.shared
                    .oauth_token_fetcher
                    .get_primary_account_info()
                    .email
            }
        };

        // Fetch an OAuth token for authorizing the request.
        let weak: Weak<Shared<I>> = Rc::downgrade(&self.shared);
        let token_callback: AccessTokenRequestCallback = Box::new(move |email, error, info| {
            if let Some(shared) = weak.upgrade() {
                on_access_token_request_completed(
                    &shared,
                    request_url,
                    method,
                    request_body,
                    headers,
                    use_credentials,
                    callback,
                    email,
                    error,
                    info.clone(),
                );
            }
        });
        self.shared
            .oauth_token_fetcher
            .get_access_token_for(&email, token_callback);
    }

    /// `IsValidEmail`: an empty or absent email is valid, and otherwise the
    /// email must be the email of an account that has a refresh token.
    fn is_valid_email(&self, email_check: Option<&str>) -> bool {
        let email = email_check.unwrap_or("");
        if email.is_empty() {
            // The C++ accepts an absent account email here, until the callers
            // always give one.
            return true;
        }
        self.shared
            .oauth_token_fetcher
            .get_accounts()
            .iter()
            .any(|account| I::account_email(account) == email)
    }

    /// The number of requests that are in flight.
    pub fn pending_request_count_for_test(&self) -> usize {
        self.shared.loader_map.borrow().len()
    }
}

/// `OnAccessTokenRequestCompleted`.
#[allow(clippy::too_many_arguments)]
fn on_access_token_request_completed<I: OAuthIdentityManager + 'static>(
    shared: &Rc<Shared<I>>,
    url: GURL,
    method: RequestType,
    request_body: Option<String>,
    headers: Option<Headers>,
    use_credentials: bool,
    callback: SendRequestCallback,
    email: &str,
    error: GoogleServiceAuthError,
    info: AccessTokenInfo,
) {
    if error.state() != State::None {
        callback(create_xhr_response(
            Vec::new(),
            XhrResponseCode::TokenFetchFailure,
        ));
        handle_access_token_error_state(&shared.account_id, email, &error);
        return;
    }
    send_request(
        shared,
        url,
        method,
        request_body,
        info.token,
        headers,
        use_credentials,
        callback,
    );
}

/// `SendRequest`: builds the request and starts it with the network.
#[allow(clippy::too_many_arguments)]
fn send_request<I: OAuthIdentityManager + 'static>(
    shared: &Rc<Shared<I>>,
    url: GURL,
    method: RequestType,
    request_body: Option<String>,
    token: String,
    headers: Option<Headers>,
    allow_cookie: bool,
    callback: SendRequestCallback,
) {
    let mut resource_request = ResourceRequest {
        url,
        method: request_type_to_string(method).to_string(),
        // Projector does not navigate to any URL outside of Drive, so every
        // kind of redirect is disabled.
        redirect_error: true,
        include_credentials: allow_cookie,
        headers: Vec::new(),
    };
    // The OAuth token is empty when the request uses end user credentials.
    if !token.is_empty() {
        resource_request.set_header("Authorization", &format!("Bearer {token}"));
    }
    resource_request.set_header("Accept", "application/json");
    if let Some(headers) = headers {
        for (key, value) in headers {
            resource_request.set_header(&key, &value);
        }
    }

    let upload = match request_body {
        Some(body) if !body.is_empty() => Some(Upload {
            data: body.into_bytes(),
            content_type: "application/json",
        }),
        _ => None,
    };
    let options = LoaderOptions {
        annotation: if allow_cookie {
            TRAFFIC_ANNOTATION_ALLOW_COOKIE
        } else {
            TRAFFIC_ANNOTATION
        },
        // Return the response body of a non-2xx response, so that it can be
        // passed on.
        allow_http_error_results: true,
        upload,
        max_retries: MAX_RETRIES,
        retry_on_5xx: true,
        retry_on_network_change: true,
        max_body_size: None,
    };

    let request_id = shared.next_request_id.get();
    shared.next_request_id.set(request_id + 1);
    // The loader is in the map before the download starts, so that a result
    // that arrives at once finds its entry.
    shared.loader_map.borrow_mut().insert(request_id, None);

    let weak: Weak<Shared<I>> = Rc::downgrade(shared);
    let on_complete: Box<dyn FnOnce(LoadResult)> = Box::new(move |result| {
        if let Some(shared) = weak.upgrade() {
            on_simple_url_loader_complete(&shared, request_id, callback, &token, result);
        }
    });
    let handle =
        shared
            .url_loader_factory
            .download_to_string(resource_request, options, on_complete);

    let leftover = {
        let mut loader_map = shared.loader_map.borrow_mut();
        match loader_map.get_mut(&request_id) {
            Some(slot) => {
                *slot = Some(handle);
                None
            }
            // The request completed at once and its entry is gone.
            None => Some(handle),
        }
    };
    drop(leftover);
}

/// `OnSimpleURLLoaderComplete`.
fn on_simple_url_loader_complete<I: OAuthIdentityManager + 'static>(
    shared: &Rc<Shared<I>>,
    request_id: i32,
    callback: SendRequestCallback,
    token: &str,
    result: LoadResult,
) {
    let response_code = result.response_code.unwrap_or(-1);
    // A request was successful if there is a response body and the response
    // code is 2XX.
    let is_success = result.response_body.is_some() && (200..300).contains(&response_code);
    let response_body = result.response_body.unwrap_or_default();
    let xhr_response_code = if is_success {
        XhrResponseCode::Success
    } else {
        XhrResponseCode::XhrFetchFailure
    };
    let mut response = create_xhr_response(response_body.clone(), xhr_response_code);
    response.net_error_code = Some(get_js_net_error_code_from_net_error(result.net_error));
    callback(response);

    if !is_success && response_code == HttpStatusCode::HTTP_UNAUTHORIZED.0 {
        // The user is asked to open the Screencast app and try again. If the
        // user does so, `handle_access_token_error_state` runs for the reauth.
        shared.oauth_token_fetcher.invalidate_token(token);
    }

    // The loader is released after the callback, as the C++ erases it last.
    let entry = shared.loader_map.borrow_mut().remove(&request_id);
    drop(entry);
}
