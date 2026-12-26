// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_request.{h,cc}`.
//!
//! `TrustedVaultRequest` fetches an access token, sends one HTTP request to the
//! security domain service, and retries transient failures with back-off.
//!
//! The network is not in any crate that this one can use, so it is a trait:
//! [`UrlLoaderFactory`] starts a request, and the returned [`UrlLoader`] keeps
//! it alive; dropping the loader cancels the request, as dropping a
//! `SimpleURLLoader` does in C++. The factory must apply the retry options and
//! must report the body of HTTP error responses, as the C++ loader does.
//!
//! The retry timer and the back-off clock are the task queue returned by
//! [`current_default_task_queue`], which stands in for
//! `SequencedTaskRunner::GetCurrentDefault()` and for the `TimeTicks` clock.

use std::cell::RefCell;
use std::rc::Rc;

use crate::trusted_vault_histograms::histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_trusted_vault_s1::standalone_trusted_vault_server_constants::{
    QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY, QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
};
use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
    FetchingError, TokenCallback, TrustedVaultAccessTokenFetcher,
};
use components_trusted_vault_s2::trusted_vault_connection::Request as ConnectionRequest;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use net_base_s1::url_util::append_query_parameter;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `TrustedVaultRequest::HttpStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpStatus {
    /// Reported when server returns http status code 200 or 204.
    Success,
    /// Reported when server returns http status code 400 (bad request).
    BadRequest,
    /// Reported when server returns http status code 404 (not found).
    NotFound,
    /// Reported when server returns http status code 409 (conflict).
    Conflict,
    /// Reported when access token fetch attempt was failed due to transient
    /// auth error.
    TransientAccessTokenFetchError,
    /// Reported when access token fetch attempt failed due to permanent auth
    /// error.
    PersistentAccessTokenFetchError,
    /// Reported when access token fetch attempt was cancelled due to primary
    /// account change.
    PrimaryAccountChangeAccessTokenFetchError,
    /// Reported when network error occurs.
    NetworkError,
    /// Reported when other http errors occur.
    OtherError,
}

/// `TrustedVaultRequest::HttpMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Patch,
}

/// `TrustedVaultRequest::CompletionCallback`. The body is bytes, since the
/// response is a serialized protocol buffer.
pub type CompletionCallback = Box<dyn FnOnce(HttpStatus, Vec<u8>)>;

/// `TrustedVaultRequest::RecordFetchStatusCallback`: the HTTP status and the
/// network error of each attempt.
pub type RecordFetchStatusCallback = Rc<dyn Fn(i32, i32)>;

/// `google_apis::GetOmitCredentialsModeForGaiaRequests()` returns this value.
/// The `network::mojom::CredentialsMode` enum is not in any crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialsMode {
    OmitBug775438Workaround,
}

/// `google_apis::GetOmitCredentialsModeForGaiaRequests`.
pub fn get_omit_credentials_mode_for_gaia_requests() -> CredentialsMode {
    CredentialsMode::OmitBug775438Workaround
}

/// The request that `CreateURLLoader` builds, in place of a
/// `network::ResourceRequest` with its `SimpleURLLoader`.
#[derive(Clone, Debug)]
pub struct UrlLoaderRequest {
    /// The request URL, with `alt=proto` added.
    pub url: GURL,
    /// `"GET"`, `"POST"` or `"PATCH"`.
    pub method: &'static str,
    /// The request headers: `Authorization` set to `"Bearer <token>"`.
    pub headers: Vec<(&'static str, String)>,
    /// The credentials mode of the request.
    pub credentials_mode: CredentialsMode,
    /// The body and its content type, if there is a payload.
    pub upload: Option<(Vec<u8>, &'static str)>,
    /// Whether the loader retries up to three times on
    /// `ERR_NETWORK_CHANGED`. The C++ code sets `RETRY_ON_NETWORK_CHANGE` then.
    pub retry_on_network_change: bool,
    /// The name of the network traffic annotation of the request.
    pub traffic_annotation: &'static str,
}

/// What a finished request reports. `response_code` is 0 when there are no
/// response headers, and `body` is `None` when the body could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlLoadResult {
    pub response_code: i32,
    pub net_error: i32,
    pub body: Option<Vec<u8>>,
}

/// A request in progress. Dropping it cancels the request.
pub trait UrlLoader {}

/// `network::SharedURLLoaderFactory`, for the one call that this port makes.
pub trait UrlLoaderFactory {
    /// `CreateURLLoader` followed by `DownloadToStringOfUnboundedSizeUntilCrashAndDie`.
    /// `on_complete` runs once, when the request has finished.
    fn download_to_string_of_unbounded_size(
        &self,
        request: UrlLoaderRequest,
        on_complete: Box<dyn FnOnce(UrlLoadResult)>,
    ) -> Box<dyn UrlLoader>;
}

const AUTHORIZATION_HEADER: &str = "Authorization";
const PROTOBUF_CONTENT_TYPE: &str = "application/x-protobuf";

/// `kRetryPolicy`.
static RETRY_POLICY: Policy = Policy {
    // Number of initial errors to ignore before starting to back off.
    num_errors_to_ignore: 0,
    // Initial delay in ms: 10 second.
    initial_delay_ms: 10000,
    // Factor by which the waiting time is multiplied.
    multiply_factor: 10.0,
    // Fuzzing percentage; this spreads delays randomly between 80% and 100%
    // of the calculated time.
    jitter_factor: 0.20,
    // Maximum amount of time we are willing to delay our request: 25 minutes.
    maximum_backoff_ms: 1000 * 60 * 25,
    // When to discard an entry: never.
    entry_lifetime_ms: -1,
    // `always_use_initial_delay`; false means that the initial delay is
    // applied after the first error, and starts backing off from there.
    always_use_initial_delay: false,
};

/// `net::HTTP_OK`, `net::HTTP_NO_CONTENT` and the other status codes used here.
const HTTP_OK: i32 = 200;
const HTTP_NO_CONTENT: i32 = 204;
const HTTP_BAD_REQUEST: i32 = 400;
const HTTP_NOT_FOUND: i32 = 404;
const HTTP_CONFLICT: i32 = 409;

thread_local! {
    /// The task queue of the thread, which is never freed: one per thread, as
    /// a sequence's default task runner is.
    static CURRENT_DEFAULT_TASK_QUEUE: &'static TaskQueue =
        Box::leak(Box::new(TaskQueue::default()));
}

/// `SequencedTaskRunner::GetCurrentDefault()`, with the `TimeTicks` clock of
/// the thread. Tests move the clock forward with `fast_forward_by`.
pub fn current_default_task_queue() -> &'static TaskQueue {
    CURRENT_DEFAULT_TASK_QUEUE.with(|queue| *queue)
}

/// `CreateTrafficAnnotationTag()`. The annotation text is metadata for the
/// network layer, so only its name is kept.
fn create_traffic_annotation_tag() -> &'static str {
    "trusted_vault_request"
}

/// `GetHttpMethodString()`.
fn get_http_method_string(http_method: HttpMethod) -> &'static str {
    match http_method {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Patch => "PATCH",
    }
}

/// `AccessTokenFetchingErrorToRequestHttpStatus()`.
fn access_token_fetching_error_to_request_http_status(error: FetchingError) -> HttpStatus {
    match error {
        FetchingError::TransientAuthError => HttpStatus::TransientAccessTokenFetchError,
        FetchingError::PersistentAuthError => HttpStatus::PersistentAccessTokenFetchError,
        FetchingError::NotPrimaryAccount => HttpStatus::PrimaryAccountChangeAccessTokenFetchError,
    }
}

/// State shared between the request and the callbacks that it hands out. The
/// callbacks hold a `Weak`, so they do nothing once the request is destroyed.
struct State {
    account_id: CoreAccountId,
    http_method: HttpMethod,
    request_url: GURL,
    serialized_request_proto: Option<Vec<u8>>,
    url_loader_factory: Rc<dyn UrlLoaderFactory>,
    // Shared, so that a fetch never holds the state borrowed.
    access_token_fetcher:
        Rc<RefCell<Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>>>>,
    record_fetch_status_callback: Option<RecordFetchStatusCallback>,
    max_retry_time: TimeTicks,
    retry_on_network_change: bool,
    backoff_entry: BackoffEntry<'static>,
    completion_callback: Option<CompletionCallback>,
    // Set once the access token has been fetched.
    url_loader: Option<Box<dyn UrlLoader>>,
}

/// `TrustedVaultRequest`. Dropping it cancels the request, and its callbacks
/// do not run afterwards.
pub struct TrustedVaultRequest {
    state: Rc<RefCell<State>>,
}

impl TrustedVaultRequest {
    /// `TrustedVaultRequest::TrustedVaultRequest`. For `GET` requests,
    /// `serialized_request_proto` must be `None`. `max_retry_duration` is how
    /// long the request may be retried; zero means no retries.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        account_id: CoreAccountId,
        http_method: HttpMethod,
        request_url: GURL,
        serialized_request_proto: Option<Vec<u8>>,
        max_retry_duration: TimeDelta,
        url_loader_factory: Rc<dyn UrlLoaderFactory>,
        access_token_fetcher: Box<
            dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>,
        >,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        retry_on_network_change: bool,
    ) -> Self {
        debug_assert!(
            matches!(http_method, HttpMethod::Post | HttpMethod::Patch)
                || serialized_request_proto.is_none()
        );
        let clock: &'static dyn Clock = current_default_task_queue();
        let backoff_entry = BackoffEntry::with_clock(&RETRY_POLICY, Some(clock));
        let max_retry_time = backoff_entry.get_time_ticks_now() + max_retry_duration;
        Self {
            state: Rc::new(RefCell::new(State {
                account_id,
                http_method,
                request_url,
                serialized_request_proto,
                url_loader_factory,
                access_token_fetcher: Rc::new(RefCell::new(access_token_fetcher)),
                record_fetch_status_callback,
                max_retry_time,
                retry_on_network_change,
                backoff_entry,
                completion_callback: None,
                url_loader: None,
            })),
        }
    }

    /// `FetchAccessTokenAndSendRequest`. Calls `callback` when the request has
    /// finished, never synchronously in this call. It is not called if the
    /// request is dropped first. Should be called at most once.
    pub fn fetch_access_token_and_send_request(&self, callback: CompletionCallback) {
        self.state.borrow_mut().completion_callback = Some(callback);
        fetch_access_token(&self.state);
    }
}

impl ConnectionRequest for TrustedVaultRequest {}

/// `TrustedVaultRequest::FetchAccessToken`: asks the fetcher for a token, and
/// runs `OnAccessTokenFetched` with the answer.
fn fetch_access_token(state: &Rc<RefCell<State>>) {
    let (fetcher, account_id) = {
        let state = state.borrow();
        (state.access_token_fetcher.clone(), state.account_id.clone())
    };
    let weak = Rc::downgrade(state);
    let callback: TokenCallback<AccessTokenInfo> = Box::new(move |result| {
        if let Some(state) = weak.upgrade() {
            on_access_token_fetched(&state, result);
        }
    });
    fetcher
        .borrow_mut()
        .fetch_access_token(&account_id, callback);
}

/// `TrustedVaultRequest::OnAccessTokenFetched`.
fn on_access_token_fetched(
    state: &Rc<RefCell<State>>,
    access_token_info_or_error: Result<AccessTokenInfo, FetchingError>,
) {
    histograms().record(
        "TrustedVault.AccessTokenFetchSuccess",
        i64::from(access_token_info_or_error.is_ok()),
    );

    let token = match access_token_info_or_error {
        Ok(info) => info.token,
        Err(error) => {
            let retry = {
                let mut state_ref = state.borrow_mut();
                state_ref.backoff_entry.inform_of_request(false);
                error == FetchingError::TransientAuthError && can_retry(&state_ref)
            };
            if retry {
                schedule_retry(state);
                return;
            }
            run_completion_callback_and_maybe_destroy_self(
                state,
                access_token_fetching_error_to_request_http_status(error),
                Vec::new(),
            );
            return;
        }
    };

    let (request, factory) = {
        let state_ref = state.borrow();
        (
            create_url_loader_request(&state_ref, &token),
            state_ref.url_loader_factory.clone(),
        )
    };
    // The request is destroyed with this object, so the callback holds a Weak.
    let weak = Rc::downgrade(state);
    let loader = factory.download_to_string_of_unbounded_size(
        request,
        Box::new(move |result| {
            if let Some(state) = weak.upgrade() {
                on_url_load_complete(&state, result);
            }
        }),
    );
    // The previous loader, if any, is dropped after the borrow ends, since
    // dropping a loader can run code.
    let previous = state.borrow_mut().url_loader.replace(loader);
    drop(previous);
}

/// `TrustedVaultRequest::OnURLLoadComplete`.
fn on_url_load_complete(state: &Rc<RefCell<State>>, result: UrlLoadResult) {
    let http_response_code = result.response_code;

    let record = state.borrow().record_fetch_status_callback.clone();
    if let Some(record) = record {
        record(http_response_code, result.net_error);
    }

    let response_content = result.body.unwrap_or_default();

    if http_response_code == 0 {
        let retry = {
            let mut state_ref = state.borrow_mut();
            state_ref.backoff_entry.inform_of_request(false);
            can_retry(&state_ref)
        };
        if retry {
            schedule_retry(state);
            return;
        }
        run_completion_callback_and_maybe_destroy_self(
            state,
            HttpStatus::NetworkError,
            response_content,
        );
        return;
    }
    let status = match http_response_code {
        HTTP_BAD_REQUEST => HttpStatus::BadRequest,
        HTTP_NOT_FOUND => HttpStatus::NotFound,
        HTTP_CONFLICT => HttpStatus::Conflict,
        HTTP_OK | HTTP_NO_CONTENT => HttpStatus::Success,
        _ => HttpStatus::OtherError,
    };
    run_completion_callback_and_maybe_destroy_self(state, status, response_content);
}

/// `TrustedVaultRequest::CreateURLLoader`, as a request for the factory.
fn create_url_loader_request(state: &State, access_token: &str) -> UrlLoaderRequest {
    // Specify that the server's response body should be formatted as a
    // serialized proto.
    let url = append_query_parameter(
        &Url::default(),
        &state.request_url,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
    );
    UrlLoaderRequest {
        url,
        method: get_http_method_string(state.http_method),
        headers: vec![(AUTHORIZATION_HEADER, format!("Bearer {access_token}"))],
        credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
        upload: state
            .serialized_request_proto
            .as_ref()
            .map(|body| (body.clone(), PROTOBUF_CONTENT_TYPE)),
        retry_on_network_change: state.retry_on_network_change,
        traffic_annotation: create_traffic_annotation_tag(),
    }
}

/// `TrustedVaultRequest::CanRetry`.
fn can_retry(state: &State) -> bool {
    state.backoff_entry.get_release_time() < state.max_retry_time
}

/// `TrustedVaultRequest::ScheduleRetry`.
fn schedule_retry(state: &Rc<RefCell<State>>) {
    let delay = state.borrow().backoff_entry.get_time_until_release();
    let weak = Rc::downgrade(state);
    current_default_task_queue().post_delayed(delay, move || {
        if let Some(state) = weak.upgrade() {
            retry(&state);
        }
    });
}

/// `TrustedVaultRequest::Retry`. Starts over from access token fetching, since
/// its errors also trigger retries.
fn retry(state: &Rc<RefCell<State>>) {
    fetch_access_token(state);
}

/// `TrustedVaultRequest::RunCompletionCallbackAndMaybeDestroySelf`. The
/// callback is taken out first, so that it may drop this request.
fn run_completion_callback_and_maybe_destroy_self(
    state: &Rc<RefCell<State>>,
    status: HttpStatus,
    response_body: Vec<u8>,
) {
    let callback = state.borrow_mut().completion_callback.take();
    if let Some(callback) = callback {
        callback(status, response_body);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;
    use components_signin_s1::access_token_info::AccessTokenInfo;
    use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
        FetchingError, TokenCallback, TrustedVaultAccessTokenFetcher,
    };
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use net_base_s2::net_error_list::{
        ERR_DNS_REQUEST_CANCELLED, ERR_FAILED, ERR_NETWORK_CHANGED, OK,
    };
    use url_parse_s1::gurl;

    use super::*;

    const ACCESS_TOKEN: &str = "access_token";
    const REQUEST_URL: &str = "https://test.com/test";
    const REQUEST_URL_WITH_ALTERNATE_OUTPUT_PROTO: &str = "https://test.com/test?alt=proto";
    const RESPONSE_BODY: &[u8] = b"response_body";

    fn make_access_token_info(token: &str) -> AccessTokenInfo {
        AccessTokenInfo::new(
            token.to_string(),
            chromium_base::time::Time::default(),
            String::new(),
        )
    }

    /// `FakeTrustedVaultAccessTokenFetcher`: answers on the task queue, as the
    /// C++ fake does, so the answer is never synchronous.
    #[derive(Clone)]
    struct FakeAccessTokenFetcher {
        result: Result<AccessTokenInfo, FetchingError>,
    }

    impl TrustedVaultAccessTokenFetcher for FakeAccessTokenFetcher {
        type AccessTokenInfo = AccessTokenInfo;

        fn fetch_access_token(
            &mut self,
            _account_id: &CoreAccountId,
            callback: TokenCallback<AccessTokenInfo>,
        ) {
            let result = self.result.clone();
            current_default_task_queue().post(move || callback(result));
        }

        fn clone_fetcher(
            &self,
        ) -> Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>> {
            Box::new(self.clone())
        }
    }

    struct PendingRequest {
        id: u64,
        request: UrlLoaderRequest,
        on_complete: Box<dyn FnOnce(UrlLoadResult)>,
        network_change_retries_left: i32,
    }

    /// Stands in for `network::TestURLLoaderFactory`. A loader that is dropped
    /// removes its request, as a cancelled `SimpleURLLoader` does.
    #[derive(Default)]
    struct FakeUrlLoaderFactory {
        next_id: RefCell<u64>,
        pending: Rc<RefCell<Vec<PendingRequest>>>,
    }

    struct FakeUrlLoader {
        id: u64,
        pending: Rc<RefCell<Vec<PendingRequest>>>,
    }

    impl UrlLoader for FakeUrlLoader {}

    impl Drop for FakeUrlLoader {
        fn drop(&mut self) {
            let removed = {
                let mut pending = self.pending.borrow_mut();
                pending
                    .iter()
                    .position(|p| p.id == self.id)
                    .map(|index| pending.remove(index))
            };
            drop(removed);
        }
    }

    impl UrlLoaderFactory for FakeUrlLoaderFactory {
        fn download_to_string_of_unbounded_size(
            &self,
            request: UrlLoaderRequest,
            on_complete: Box<dyn FnOnce(UrlLoadResult)>,
        ) -> Box<dyn UrlLoader> {
            let id = {
                let mut next_id = self.next_id.borrow_mut();
                *next_id += 1;
                *next_id
            };
            let network_change_retries_left = if request.retry_on_network_change {
                3
            } else {
                0
            };
            self.pending.borrow_mut().push(PendingRequest {
                id,
                request,
                on_complete,
                network_change_retries_left,
            });
            Box::new(FakeUrlLoader {
                id,
                pending: self.pending.clone(),
            })
        }
    }

    impl FakeUrlLoaderFactory {
        /// `SimulateResponseForPendingRequest`. Returns false if no request
        /// with this URL is pending.
        fn simulate_response(
            &self,
            url: &str,
            net_error: i32,
            http_response_code: Option<i32>,
            response_body: &[u8],
        ) -> bool {
            let found = {
                let mut pending = self.pending.borrow_mut();
                pending
                    .iter()
                    .position(|p| p.request.url.spec() == url.as_bytes())
                    .map(|index| pending.remove(index))
            };
            let Some(mut found) = found else {
                return false;
            };
            // The loader retries on ERR_NETWORK_CHANGED before it completes.
            if net_error == ERR_NETWORK_CHANGED && found.network_change_retries_left > 0 {
                found.network_change_retries_left -= 1;
                self.pending.borrow_mut().push(found);
                return true;
            }
            // With no network response there are no response headers.
            let response_code = if net_error == OK {
                http_response_code.unwrap_or(0)
            } else {
                0
            };
            let body = if net_error == OK {
                Some(response_body.to_vec())
            } else {
                None
            };
            (found.on_complete)(UrlLoadResult {
                response_code,
                net_error,
                body,
            });
            true
        }

        fn num_pending(&self) -> usize {
            self.pending.borrow().len()
        }

        fn pending_request(&self) -> Option<UrlLoaderRequest> {
            self.pending
                .borrow()
                .first()
                .map(|pending| pending.request.clone())
        }
    }

    type Results = Rc<RefCell<Vec<(HttpStatus, Vec<u8>)>>>;

    fn completion_into(results: &Results) -> CompletionCallback {
        let results = results.clone();
        Box::new(move |status, body| results.borrow_mut().push((status, body)))
    }

    struct Harness {
        factory: Rc<FakeUrlLoaderFactory>,
        queue: &'static TaskQueue,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                factory: Rc::new(FakeUrlLoaderFactory::default()),
                queue: current_default_task_queue(),
            }
        }

        fn start_with_retries(
            &self,
            http_method: HttpMethod,
            request_body: Option<Vec<u8>>,
            max_retry_duration: TimeDelta,
            completion: CompletionCallback,
            retry_on_network_change: bool,
        ) -> TrustedVaultRequest {
            let account_id = CoreAccountId::from_gaia_id(&GaiaId::new("user_id".to_string()));
            let request = TrustedVaultRequest::new(
                account_id,
                http_method,
                gurl(REQUEST_URL),
                request_body,
                max_retry_duration,
                self.factory.clone(),
                Box::new(FakeAccessTokenFetcher {
                    result: Ok(make_access_token_info(ACCESS_TOKEN)),
                }),
                Some(Rc::new(|_, _| {})),
                retry_on_network_change,
            );
            request.fetch_access_token_and_send_request(completion);
            request
        }

        fn start(
            &self,
            http_method: HttpMethod,
            request_body: Option<Vec<u8>>,
            completion: CompletionCallback,
        ) -> TrustedVaultRequest {
            self.start_with_retries(
                http_method,
                request_body,
                TimeDelta::from_secs_f64(0.0),
                completion,
                true,
            )
        }

        fn respond(
            &self,
            net_error: i32,
            http_response_code: Option<i32>,
            response_body: &[u8],
        ) -> bool {
            self.factory.simulate_response(
                REQUEST_URL_WITH_ALTERNATE_OUTPUT_PROTO,
                net_error,
                http_response_code,
                response_body,
            )
        }
    }

    fn counts(name: &str, sample: i64) -> usize {
        histograms().count(name, sample)
    }

    #[test]
    fn should_send_get_request_and_handle_success() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert_eq!(counts("TrustedVault.AccessTokenFetchSuccess", 1), 1);
        let pending = harness.factory.pending_request();
        let Some(pending) = pending else {
            panic!("no pending request");
        };
        assert_eq!(
            pending.headers,
            vec![("Authorization", "Bearer access_token".to_string())]
        );
        assert_eq!(pending.method, "GET");
        assert_eq!(
            pending.url.spec(),
            REQUEST_URL_WITH_ALTERNATE_OUTPUT_PROTO.as_bytes()
        );
        assert_eq!(pending.upload, None);

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_send_post_request_without_payload_and_handle_success() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Post, None, completion_into(&results));
        harness.queue.run_until_idle();

        let Some(pending) = harness.factory.pending_request() else {
            panic!("no pending request");
        };
        assert_eq!(pending.method, "POST");
        assert_eq!(
            pending.url.spec(),
            REQUEST_URL_WITH_ALTERNATE_OUTPUT_PROTO.as_bytes()
        );
        assert_eq!(pending.upload, None);

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_send_patch_request_without_payload_and_handle_success() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Patch, None, completion_into(&results));
        harness.queue.run_until_idle();

        let Some(pending) = harness.factory.pending_request() else {
            panic!("no pending request");
        };
        assert_eq!(pending.method, "PATCH");
        assert_eq!(pending.upload, None);

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_send_post_request_with_payload_and_handle_success() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let request_body = b"Request body".to_vec();
        let _request = harness.start(
            HttpMethod::Post,
            Some(request_body.clone()),
            completion_into(&results),
        );
        harness.queue.run_until_idle();

        let Some(pending) = harness.factory.pending_request() else {
            panic!("no pending request");
        };
        assert_eq!(pending.method, "POST");
        assert_eq!(pending.upload, Some((request_body, PROTOBUF_CONTENT_TYPE)));

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_handle_network_failures() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert!(harness.respond(ERR_FAILED, None, b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::NetworkError);
    }

    #[test]
    fn should_handle_http_errors() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert!(harness.respond(OK, Some(500), b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::OtherError);
    }

    #[test]
    fn should_handle_bad_request_status() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert!(harness.respond(OK, Some(HTTP_BAD_REQUEST), b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::BadRequest);
    }

    #[test]
    fn should_handle_conflict_status_and_populate_response_body() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert!(harness.respond(OK, Some(HTTP_CONFLICT), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Conflict, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_handle_not_found_status() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        assert!(harness.respond(OK, Some(HTTP_NOT_FOUND), b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::NotFound);
    }

    #[test]
    fn should_retry_upon_network_change() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start(HttpMethod::Get, None, completion_into(&results));
        harness.queue.run_until_idle();

        // Mimic network change error for the first request: the loader retries
        // it, so the callback does not run.
        assert!(harness.respond(ERR_NETWORK_CHANGED, Some(HTTP_OK), b""));
        assert!(results.borrow().is_empty());
        assert_eq!(harness.factory.num_pending(), 1);

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_not_retry_upon_network_change_when_disabled() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start_with_retries(
            HttpMethod::Post,
            Some(b"payload".to_vec()),
            TimeDelta::from_secs_f64(0.0),
            completion_into(&results),
            false,
        );
        harness.queue.run_until_idle();

        assert!(harness.respond(ERR_NETWORK_CHANGED, None, b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::NetworkError);
        assert_eq!(harness.factory.num_pending(), 0);
    }

    #[test]
    fn should_retry_upon_transient_error_and_handle_success() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start_with_retries(
            HttpMethod::Get,
            None,
            TimeDelta::from_secs_f64(60.0),
            completion_into(&results),
            true,
        );
        harness.queue.run_until_idle();

        // Mimic network error for the first request.
        assert!(harness.respond(ERR_DNS_REQUEST_CANCELLED, Some(HTTP_OK), b""));
        assert!(results.borrow().is_empty());

        // Forward time and expect the second attempt.
        harness
            .queue
            .fast_forward_by(TimeDelta::from_secs_f64(15.0));
        assert_eq!(harness.factory.num_pending(), 1);

        assert!(harness.respond(OK, Some(HTTP_OK), RESPONSE_BODY));
        assert_eq!(
            results.borrow().as_slice(),
            &[(HttpStatus::Success, RESPONSE_BODY.to_vec())]
        );
    }

    #[test]
    fn should_stop_retrying_and_report_transient_error() {
        let harness = Harness::new();
        let results = Rc::new(RefCell::new(Vec::new()));
        let _request = harness.start_with_retries(
            HttpMethod::Get,
            None,
            TimeDelta::from_secs_f64(60.0),
            completion_into(&results),
            true,
        );
        // Mimic network error for the first request with significant delay,
        // sufficient to stop retries.
        harness
            .queue
            .fast_forward_by(TimeDelta::from_secs_f64(120.0));

        assert!(harness.respond(ERR_DNS_REQUEST_CANCELLED, Some(HTTP_OK), b""));
        assert_eq!(results.borrow().len(), 1);
        assert_eq!(results.borrow()[0].0, HttpStatus::NetworkError);
    }

    #[test]
    fn should_handle_access_token_fetching_failures() {
        let cases = [
            (
                FetchingError::TransientAuthError,
                HttpStatus::TransientAccessTokenFetchError,
            ),
            (
                FetchingError::PersistentAuthError,
                HttpStatus::PersistentAccessTokenFetchError,
            ),
            (
                FetchingError::NotPrimaryAccount,
                HttpStatus::PrimaryAccountChangeAccessTokenFetchError,
            ),
        ];
        for (index, (fetching_error, expected_http_status)) in cases.into_iter().enumerate() {
            let factory = Rc::new(FakeUrlLoaderFactory::default());
            let queue = current_default_task_queue();
            let results = Rc::new(RefCell::new(Vec::new()));
            let request = TrustedVaultRequest::new(
                CoreAccountId::from_gaia_id(&GaiaId::new("user_id".to_string())),
                HttpMethod::Get,
                gurl(REQUEST_URL),
                None,
                TimeDelta::from_secs_f64(0.0),
                factory,
                Box::new(FakeAccessTokenFetcher {
                    result: Err(fetching_error),
                }),
                Some(Rc::new(|_, _| {})),
                true,
            );
            request.fetch_access_token_and_send_request(completion_into(&results));
            // Access token fetching failure must be reported asynchronously,
            // never synchronously inside `fetch_access_token_and_send_request`.
            assert!(results.borrow().is_empty());
            queue.run_until_idle();

            assert_eq!(
                results.borrow().as_slice(),
                &[(expected_http_status, Vec::new())]
            );
            assert_eq!(counts("TrustedVault.AccessTokenFetchSuccess", 0), index + 1);
        }
    }

    #[test]
    fn should_not_run_callback_when_destroyed_before_access_token_fetched() {
        let factory = Rc::new(FakeUrlLoaderFactory::default());
        let results = Rc::new(RefCell::new(Vec::new()));
        let request = TrustedVaultRequest::new(
            CoreAccountId::from_gaia_id(&GaiaId::new("user_id".to_string())),
            HttpMethod::Get,
            gurl(REQUEST_URL),
            None,
            TimeDelta::from_secs_f64(0.0),
            factory,
            Box::new(FakeAccessTokenFetcher {
                result: Err(FetchingError::PersistentAuthError),
            }),
            Some(Rc::new(|_, _| {})),
            true,
        );
        request.fetch_access_token_and_send_request(completion_into(&results));
        drop(request);

        // Flush the queued access-token callback task.
        current_default_task_queue().run_until_idle();
        assert!(results.borrow().is_empty());
    }
}
