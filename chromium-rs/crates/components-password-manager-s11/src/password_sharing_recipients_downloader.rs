// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_sharing_recipients_downloader.{h,cc}`.
//!
//! The downloader asks the sync server for the possible recipients of a
//! shared password. It fetches an OAuth access token of the primary account,
//! sends one request, and parses the response.
//!
//! The C++ class calls `PrimaryAccountAccessTokenFetcher` and
//! `SimpleURLLoader`, which complete later and call back into the class. Here
//! the embedder does the two calls, through
//! [`PasswordSharingRecipientsTransport`], and reports their results with
//! [`PasswordSharingRecipientsDownloader::access_token_fetched`] and
//! [`PasswordSharingRecipientsDownloader::on_simple_loader_complete`]. These
//! are the two private callbacks of the C++ class.
//!
//! Differences from the C++:
//! - The `IdentityManager` and `SharedURLLoaderFactory` are inside the
//!   transport. The `CHECK`s on them are not needed.
//! - The user agent is given by the transport, since it needs the version
//!   information of the embedder.
//! - The `UmaHistogramSparse` of the request is recorded in the histograms of
//!   `password_manager_metrics_util`.
//! - `SimpleURLLoader` is described by [`RecipientsRequest`], which the
//!   transport sends with the retries and the size limit of the C++ request.

use chromium_base::command_line::CommandLine;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_proto::components::sync::protocol::password_sharing_recipients::{
    PasswordSharingRecipientsRequest, PasswordSharingRecipientsResponse,
};
use chromium_proto::wire::Message;
use components_history_s2::base::sync_util::get_sync_service_url;
use components_password_manager_s5::password_manager_metrics_util::histograms;
use components_variations_s2::channel::Channel;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_error_list::Error as NetError;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `net::OK`.
const NET_OK: NetError = 0;
/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `kPasswordSharingRecipientsEndpoint`.
const PASSWORD_SHARING_RECIPIENTS_ENDPOINT: &str = "password_sharing_recipients";
/// `kRequestTimeout`, in seconds.
const REQUEST_TIMEOUT_SECONDS: u64 = 10;
/// The histogram of the response or error code of the request.
const RESPONSE_OR_ERROR_CODE_HISTOGRAM: &str =
    "PasswordManager.PasswordSharingRecipients.ResponseOrErrorCode";
/// `SimpleURLLoader::kMaxBoundedStringDownloadSize`.
const MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize = 5 * 1024 * 1024;

/// The request that the transport sends. It is the `ResourceRequest` and the
/// settings of the `SimpleURLLoader` of the C++ code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipientsRequest {
    /// The URL of the sync server endpoint.
    pub url: GURL,
    /// The method, `POST`.
    pub method: String,
    /// `LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE`.
    pub bypass_cache: bool,
    /// `get_omit_credentials_mode_for_gaia_requests()`: the credentials mode of
    /// the requests to GAIA.
    pub credentials_mode: CredentialsMode,
    /// The value of the `Authorization` header: `Bearer <token>`.
    pub authorization: String,
    /// The value of the `User-Agent` header.
    pub user_agent: String,
    /// The serialized request, sent with the content type
    /// `application/x-protobuf`.
    pub body: Vec<u8>,
    /// The timeout of the request, in seconds.
    pub timeout_seconds: u64,
    /// `SetRetryOptions(max_retries=2, ...)`.
    pub max_retries: u32,
    /// `RETRY_ON_NETWORK_CHANGE`.
    pub retry_on_network_change: bool,
    /// `RETRY_ON_5XX`.
    pub retry_on_5xx: bool,
    /// `SetAllowHttpErrorResults(true)`.
    pub allow_http_error_results: bool,
    /// The size limit of the download, in bytes.
    pub max_download_size: usize,
}

/// The result of the `SimpleURLLoader` that the transport reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderResult {
    /// `NetError()`.
    pub net_error: NetError,
    /// The HTTP response code, or `None` when there are no response headers.
    pub response_code: Option<i32>,
    /// The body that was downloaded, or `None` when the download failed.
    pub body: Option<Vec<u8>>,
}

/// The calls that the downloader makes to the identity and network layers.
pub trait PasswordSharingRecipientsTransport {
    /// Starts fetching the access token of the primary account, in the
    /// `kWaitUntilAvailable` mode. The embedder calls
    /// [`PasswordSharingRecipientsDownloader::access_token_fetched`] when the
    /// fetch completes.
    fn start_access_token_fetch(&mut self);

    /// `MakeUserAgentForSync(channel)` of the embedder.
    fn sync_user_agent(&self, channel: Channel) -> String;

    /// Starts the request. The embedder calls
    /// [`PasswordSharingRecipientsDownloader::on_simple_loader_complete`] when
    /// it completes.
    fn start_request(&mut self, request: RecipientsRequest);
}

/// `PasswordSharingRecipientsDownloader`. It is used once per request.
pub struct PasswordSharingRecipientsDownloader {
    channel: Channel,
    transport: Box<dyn PasswordSharingRecipientsTransport>,
    on_request_complete_callback: Option<Box<dyn FnOnce()>>,
    ongoing_access_token_fetch: bool,
    simple_url_loader_active: bool,
    response: Option<PasswordSharingRecipientsResponse>,
    net_error: NetError,
    http_error: i32,
    access_token_retried: bool,
    last_auth_error: GoogleServiceAuthError,
}

impl PasswordSharingRecipientsDownloader {
    /// `PasswordSharingRecipientsDownloader(channel, url_loader_factory,
    /// identity_manager)`.
    pub fn new(channel: Channel, transport: Box<dyn PasswordSharingRecipientsTransport>) -> Self {
        Self {
            channel,
            transport,
            on_request_complete_callback: None,
            ongoing_access_token_fetch: false,
            simple_url_loader_active: false,
            response: None,
            net_error: NET_OK,
            http_error: 0,
            access_token_retried: false,
            last_auth_error: GoogleServiceAuthError::auth_error_none(),
        }
    }

    /// Starts a request to the server. Once the request succeeds or fails,
    /// `on_complete` is called. Must be called at most once.
    pub fn start(&mut self, on_complete: Box<dyn FnOnce()>) {
        assert!(
            self.on_request_complete_callback.is_none(),
            "Start must be called at most once"
        );
        self.on_request_complete_callback = Some(on_complete);
        self.start_fetching_access_token();
    }

    /// Returns the response if the request completed successfully, and `None`
    /// otherwise. Must be called at most once.
    pub fn take_response(&mut self) -> Option<PasswordSharingRecipientsResponse> {
        self.response.take()
    }

    /// The network error of the request.
    pub fn get_net_error(&self) -> NetError {
        self.net_error
    }

    /// The HTTP error of the request, or 0 when there is no response.
    pub fn get_http_error(&self) -> i32 {
        self.http_error
    }

    /// The last error of the access token fetch.
    pub fn get_auth_error(&self) -> GoogleServiceAuthError {
        self.last_auth_error.clone()
    }

    /// `AccessTokenFetched`: the embedder reports the result of the access
    /// token fetch. `token` is the access token, when `error` is `NONE`.
    pub fn access_token_fetched(&mut self, error: GoogleServiceAuthError, token: &str) {
        assert!(
            self.ongoing_access_token_fetch,
            "an access token fetch must be ongoing"
        );
        self.ongoing_access_token_fetch = false;

        self.last_auth_error = error.clone();
        if error.state() == State::None {
            self.send_request(token);
            return;
        }

        // Do not retry on a permanent error, or if there was a retry before.
        if error.is_persistent_error() || self.access_token_retried {
            self.complete();
            return;
        }

        // Otherwise, retry the access token fetch.
        self.access_token_retried = true;
        self.start_fetching_access_token();
    }

    /// `OnSimpleLoaderComplete`: the embedder reports the result of the request.
    pub fn on_simple_loader_complete(&mut self, result: LoaderResult) {
        assert!(
            self.on_request_complete_callback.is_some(),
            "Start must have been called"
        );
        assert!(
            !self.ongoing_access_token_fetch,
            "the access token fetch must be complete"
        );
        assert!(self.simple_url_loader_active, "the request must be sent");

        log_request_result(&result);
        self.net_error = result.net_error;
        if let Some(code) = result.response_code {
            self.http_error = code;
        }

        let body = match result.body {
            Some(body) if self.http_error == HTTP_OK => body,
            _ => {
                self.complete();
                return;
            }
        };

        match PasswordSharingRecipientsResponse::decode(&body) {
            Ok(response) => self.response = Some(response),
            Err(_) => {
                self.complete();
                return;
            }
        }
        self.complete();
    }

    /// `SendRequest`: sends the request with the access token `token`.
    fn send_request(&mut self, token: &str) {
        // The request is empty, because the OAuth token is enough to return
        // the recipients.
        let body = PasswordSharingRecipientsRequest::default().encode();
        let user_agent = self.transport.sync_user_agent(self.channel);
        let request = RecipientsRequest {
            url: Self::get_password_sharing_recipients_url(self.channel),
            method: "POST".to_owned(),
            bypass_cache: true,
            credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
            authorization: format!("Bearer {token}"),
            user_agent,
            body,
            timeout_seconds: REQUEST_TIMEOUT_SECONDS,
            max_retries: 2,
            retry_on_network_change: true,
            retry_on_5xx: true,
            allow_http_error_results: true,
            max_download_size: MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
        };
        self.simple_url_loader_active = true;
        self.transport.start_request(request);
    }

    /// `GetPasswordSharingRecipientsURL(channel)`: the sync server URL of
    /// `channel`, with the path of the endpoint appended.
    pub fn get_password_sharing_recipients_url(channel: Channel) -> GURL {
        let command_line = CommandLine::from_argv(
            std::env::args()
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str),
        );
        let sync_service_url = get_sync_service_url(&command_line, channel, None);
        let mut path = sync_service_url.path().to_vec();
        if path.last() != Some(&b'/') {
            path.push(b'/');
        }
        path.extend_from_slice(PASSWORD_SHARING_RECIPIENTS_ENDPOINT.as_bytes());
        let mut replacements = Replacements::new(
            sync_service_url.spec(),
            sync_service_url.parsed_for_possibly_invalid_spec(),
        );
        replacements.set_path_str(&path);
        sync_service_url.replace_components(&Url::default(), &replacements)
    }

    /// `StartFetchingAccessToken`.
    fn start_fetching_access_token(&mut self) {
        assert!(
            !self.ongoing_access_token_fetch,
            "an access token fetch must not be ongoing"
        );
        self.ongoing_access_token_fetch = true;
        self.transport.start_access_token_fetch();
    }

    /// Runs the completion callback, once.
    fn complete(&mut self) {
        if let Some(callback) = self.on_request_complete_callback.take() {
            callback();
        }
    }
}

/// `LogRequestResult`: records the HTTP code if the request succeeded, and the
/// network error code otherwise.
fn log_request_result(result: &LoaderResult) {
    let http_status_code = result.response_code.unwrap_or(-1);
    let request_succeeded = result.net_error == NET_OK && http_status_code != -1;
    let sample = if request_succeeded {
        i64::from(http_status_code)
    } else {
        i64::from(result.net_error)
    };
    histograms().record(RESPONSE_OR_ERROR_CODE_HISTOGRAM, sample);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_proto::components::sync::protocol::password_sharing_recipients::PasswordSharingRecipientsResponse_PasswordSharingRecipientsResult as Result_;
    use net_base_s2::net_error_list::ERR_FAILED;

    use super::*;

    /// What the fake transport was asked.
    #[derive(Default)]
    struct Recorded {
        token_fetches: u32,
        requests: Vec<RecipientsRequest>,
    }

    struct FakeTransport {
        recorded: Rc<RefCell<Recorded>>,
    }

    impl PasswordSharingRecipientsTransport for FakeTransport {
        fn start_access_token_fetch(&mut self) {
            self.recorded.borrow_mut().token_fetches += 1;
        }

        fn sync_user_agent(&self, _channel: Channel) -> String {
            "test-user-agent".to_owned()
        }

        fn start_request(&mut self, request: RecipientsRequest) {
            self.recorded.borrow_mut().requests.push(request);
        }
    }

    fn make_downloader(recorded: Rc<RefCell<Recorded>>) -> PasswordSharingRecipientsDownloader {
        PasswordSharingRecipientsDownloader::new(
            Channel::DEFAULT,
            Box::new(FakeTransport { recorded }),
        )
    }

    fn make_default_response() -> PasswordSharingRecipientsResponse {
        PasswordSharingRecipientsResponse {
            result: Some(Result_::SUCCESS),
            ..PasswordSharingRecipientsResponse::default()
        }
    }

    #[test]
    fn should_download_recipients() {
        let recorded = Rc::new(RefCell::new(Recorded::default()));
        let mut downloader = make_downloader(Rc::clone(&recorded));
        let completions = Rc::new(Cell::new(0));
        let completions_in_callback = Rc::clone(&completions);

        downloader.start(Box::new(move || {
            completions_in_callback.set(completions_in_callback.get() + 1);
        }));
        assert_eq!(recorded.borrow().token_fetches, 1);

        // The access token is issued at once.
        downloader.access_token_fetched(GoogleServiceAuthError::auth_error_none(), "token");

        {
            let recorded = recorded.borrow();
            assert_eq!(recorded.requests.len(), 1);
            let request = &recorded.requests[0];
            assert_eq!(
                request.url.spec(),
                PasswordSharingRecipientsDownloader::get_password_sharing_recipients_url(
                    Channel::DEFAULT
                )
                .spec()
            );
            assert_eq!(request.method, "POST");
            assert_eq!(request.authorization, "Bearer token");
            assert_eq!(request.user_agent, "test-user-agent");
            assert_eq!(request.body, Vec::<u8>::new());
        }

        let body = make_default_response().encode();
        downloader.on_simple_loader_complete(LoaderResult {
            net_error: NET_OK,
            response_code: Some(HTTP_OK),
            body: Some(body),
        });

        assert_eq!(completions.get(), 1);
        let response = downloader.take_response().expect("a response");
        assert_eq!(response.result(), Result_::SUCCESS);
        assert_eq!(downloader.get_http_error(), HTTP_OK);
        assert_eq!(downloader.get_net_error(), NET_OK);
    }

    #[test]
    fn should_retry_access_token_fetch_once_on_transient_error() {
        let recorded = Rc::new(RefCell::new(Recorded::default()));
        let mut downloader = make_downloader(Rc::clone(&recorded));
        let completions = Rc::new(Cell::new(0));
        let completions_in_callback = Rc::clone(&completions);
        downloader.start(Box::new(move || {
            completions_in_callback.set(completions_in_callback.get() + 1);
        }));

        // A transient error starts a retry, so the callback has not run yet.
        downloader.access_token_fetched(
            GoogleServiceAuthError::from_connection_error(ERR_FAILED),
            "",
        );
        assert_eq!(completions.get(), 0);
        assert_eq!(recorded.borrow().token_fetches, 2);
        assert!(matches!(
            downloader.get_auth_error().state(),
            State::ConnectionFailed
        ));

        // The second transient error ends the download.
        downloader.access_token_fetched(
            GoogleServiceAuthError::from_connection_error(ERR_FAILED),
            "",
        );
        assert_eq!(completions.get(), 1);
        assert_eq!(recorded.borrow().token_fetches, 2);
        assert!(recorded.borrow().requests.is_empty());
        assert!(matches!(
            downloader.get_auth_error().state(),
            State::ConnectionFailed
        ));
    }
}
