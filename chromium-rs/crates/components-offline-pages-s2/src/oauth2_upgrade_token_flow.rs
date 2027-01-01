// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/internal/identity_manager/oauth2_upgrade_token_flow.h`
//! and `.cc`, with the base class `google_apis/gaia/oauth2_api_call_flow.cc`.
//!
//! The base class runs the request with `network::SimpleURLLoader`, which is in
//! no crate that this crate can use with a test fake. Here the caller supplies
//! the loader as an [`ApiCallLoaderFactory`]. Its `download_to_string` starts the
//! request and reports the result later, through the callback it is given.
//! Dropping the returned [`ApiCallHandle`] cancels the request, as destroying
//! the C++ `url_loader_` does.
//!
//! The only subclass of the base class in this crate is the upgrade flow, so the
//! base class's virtual methods are methods of [`OAuth2UpgradeTokenFlow`].
//!
//! The C++ `GaiaUrls::GetInstance()` is not available, so the endpoint URL is
//! passed to the constructor. The C++ `UmaHistogram*` calls record to the
//! [`Histograms`] that is passed to the constructor.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;
use chromium_base::value::{Dict, Value};
use components_signin_s3::signin_switches::RefreshTokenBindingUpgradeType;
use url_s2::gurl::GURL;

use crate::monotonic_clock::time_ticks_now;

/// `net::OK`.
const NET_OK: i32 = 0;
/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `net::HTTP_NO_CONTENT`.
const HTTP_NO_CONTENT: i32 = 204;

/// The histogram of the HTTP response code or network error.
const UPGRADE_HTTP_RESULT_HISTOGRAM: &str = "Signin.TokenBinding.UpgradeHttpResult";
/// The histogram of the result of the flow.
const UPGRADE_RESULT_HISTOGRAM: &str = "Signin.TokenBinding.UpgradeResult";
/// The histogram of the time that the flow took.
const UPGRADE_DURATION_HISTOGRAM: &str = "Signin.TokenBinding.UpgradeDuration";

/// The traffic annotation id of the partial annotation of this flow.
pub const PARTIAL_TRAFFIC_ANNOTATION_ID: &str = "oauth2_upgrade_token_flow";
/// The traffic annotation id of the complete annotation of the base class.
pub const TRAFFIC_ANNOTATION_ID: &str = "oauth2_api_call_flow";

/// `OAuth2UpgradeTokenFlowResult`. These values are persisted to logs, so they
/// are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuth2UpgradeTokenFlowResult {
    Success = 0,
    NetworkError = 1,
    ServerError = 2,
    TokenGenerationFailure = 3,
    FailedToSaveBindingKey = 4,
}

impl OAuth2UpgradeTokenFlowResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FailedToSaveBindingKey;
}

/// The part of `network::mojom::URLResponseHead` that the flow reads:
/// `head->headers->response_code()`. `response_code` is `None` where the head
/// has no headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResponseHead {
    pub response_code: Option<i32>,
}

/// What the loader reports when a download is done. This is the
/// `SimpleURLLoader` state that `EndApiCall` reads: `NetError()`,
/// `ResponseInfo()` and the body of `DownloadToString`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiCallCompletion {
    pub net_error: i32,
    pub response_head: Option<ResponseHead>,
    pub body: Option<Vec<u8>>,
}

/// The body that is attached to a request, with its content type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub body: Vec<u8>,
    pub content_type: String,
}

/// The request that the base class builds in `CreateURLLoader`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiCallRequest {
    pub url: GURL,
    /// `GET` when the body is empty, `POST` otherwise.
    pub method: String,
    /// The headers, in the order they were set. `Authorization` is set only
    /// when the header value is not empty.
    pub headers: Vec<(String, String)>,
    /// Set when the method is not `GET`.
    pub upload: Option<Upload>,
}

/// The loader of one request. Dropping it cancels the request.
pub trait ApiCallHandle {}

/// Starts the requests of the API calls. This is the part of
/// `network::SharedURLLoaderFactory` and `SimpleURLLoader` that the flow uses.
pub trait ApiCallLoaderFactory {
    /// Starts `request`. `on_complete` is called once with the result when the
    /// download is done, unless the returned handle is dropped first. It is
    /// never called inside this call.
    fn download_to_string(
        &self,
        request: ApiCallRequest,
        on_complete: Box<dyn FnOnce(ApiCallCompletion)>,
    ) -> Box<dyn ApiCallHandle>;
}

/// `RefreshTokenBindingUpgradeType` to the string of the request body.
fn upgrade_type_to_string(upgrade_type: RefreshTokenBindingUpgradeType) -> &'static str {
    match upgrade_type {
        RefreshTokenBindingUpgradeType::DarkLaunch => "DARK_LAUNCH_BIND_TO_KEY",
        RefreshTokenBindingUpgradeType::LiveLaunch => "BIND_TO_KEY",
    }
}

/// The states of `OAuth2ApiCallFlow::state_`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApiCallState {
    Initial,
    ApiCallStarted,
    ApiCallDone,
    ErrorState,
}

/// The state that the flow and its callbacks share. Callbacks hold a `Weak`
/// to it, which [`OAuth2UpgradeTokenFlow::get_weak_ptr`] returns.
pub struct FlowInner {
    refresh_token: String,
    upgrade_type: RefreshTokenBindingUpgradeType,
    device_id: String,
    upgrade_token_url: GURL,
    url_loader_factory: Rc<dyn ApiCallLoaderFactory>,
    histograms: Histograms,

    start_time: TimeTicks,

    state: Cell<ApiCallState>,
    binding_registration_token: RefCell<String>,
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `url_loader_`. It is taken out while the result is processed, and dropped
    /// after that.
    url_loader: RefCell<Option<Box<dyn ApiCallHandle>>>,
}

/// `OAuth2UpgradeTokenFlow`. Upgrades an unbound refresh token to a
/// device-bound one.
pub struct OAuth2UpgradeTokenFlow {
    inner: Rc<FlowInner>,
}

impl OAuth2UpgradeTokenFlow {
    /// `OAuth2UpgradeTokenFlow::OAuth2UpgradeTokenFlow`.
    ///
    /// # Panics
    ///
    /// Panics if `refresh_token` is empty, as `CHECK(!refresh_token_.empty())`.
    pub fn new(
        refresh_token: String,
        upgrade_type: RefreshTokenBindingUpgradeType,
        device_id: String,
        upgrade_token_url: GURL,
        url_loader_factory: Rc<dyn ApiCallLoaderFactory>,
        histograms: Histograms,
        callback: Box<dyn FnOnce()>,
    ) -> Self {
        assert!(!refresh_token.is_empty(), "CHECK(!refresh_token_.empty())");
        Self {
            inner: Rc::new(FlowInner {
                refresh_token,
                upgrade_type,
                device_id,
                upgrade_token_url,
                url_loader_factory,
                histograms,
                start_time: time_ticks_now(),
                state: Cell::new(ApiCallState::Initial),
                binding_registration_token: RefCell::new(String::new()),
                callback: RefCell::new(Some(callback)),
                url_loader: RefCell::new(None),
            }),
        }
    }

    /// `refresh_token()`.
    pub fn refresh_token(&self) -> &str {
        &self.inner.refresh_token
    }

    /// `StartWithRegistrationToken`.
    ///
    /// # Panics
    ///
    /// Panics if the flow was started before, as `CHECK(state_ == INITIAL)`.
    pub fn start_with_registration_token(&self, binding_registration_token: String) {
        *self.inner.binding_registration_token.borrow_mut() = binding_registration_token;
        FlowInner::start(&self.inner);
    }

    /// `AbortWithError`. Ends the flow with `result` and no HTTP code.
    ///
    /// # Panics
    ///
    /// Panics if `result` is `Success`, as `CHECK_NE(result, kSuccess)`.
    pub fn abort_with_error(&self, result: OAuth2UpgradeTokenFlowResult) {
        assert_ne!(result, OAuth2UpgradeTokenFlowResult::Success);
        self.inner.process_result(result, None);
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> Weak<FlowInner> {
        Rc::downgrade(&self.inner)
    }
}

impl FlowInner {
    /// `OAuth2ApiCallFlow::Start`.
    fn start(self: &Rc<Self>) {
        assert_eq!(
            self.state.get(),
            ApiCallState::Initial,
            "CHECK(state_ == INITIAL)"
        );
        self.state.set(ApiCallState::ApiCallStarted);

        let request = self.create_url_loader_request(&self.refresh_token);
        let weak = Rc::downgrade(self);
        let handle = self.url_loader_factory.download_to_string(
            request,
            Box::new(move |completion| {
                if let Some(flow) = weak.upgrade() {
                    flow.on_url_load_complete(completion);
                }
            }),
        );
        *self.url_loader.borrow_mut() = Some(handle);
    }

    /// `OAuth2ApiCallFlow::CreateURLLoader`, as the request that the loader
    /// starts.
    fn create_url_loader_request(&self, access_token: &str) -> ApiCallRequest {
        let body = self.create_api_call_body();
        let request_type = get_request_type_for_body(&body);
        let mut headers = Vec::new();
        let authorization = self.create_authorization_header_value(access_token);
        if !authorization.is_empty() {
            headers.push(("Authorization".to_string(), authorization));
        }
        // Even an empty body sets the content type, because an empty string can
        // be a meaningful value.
        let upload = (request_type != "GET").then(|| Upload {
            body: body.into_bytes(),
            content_type: self.create_api_call_body_content_type(),
        });
        ApiCallRequest {
            url: self.create_api_call_url(),
            method: request_type.to_string(),
            headers,
            upload,
        }
    }

    /// `OAuth2ApiCallFlow::OnURLLoadComplete`.
    fn on_url_load_complete(&self, completion: ApiCallCompletion) {
        assert_eq!(
            self.state.get(),
            ApiCallState::ApiCallStarted,
            "CHECK_EQ(API_CALL_STARTED, state_)"
        );
        self.end_api_call(completion);
    }

    /// `OAuth2ApiCallFlow::EndApiCall`.
    fn end_api_call(&self, completion: ApiCallCompletion) {
        assert_eq!(
            self.state.get(),
            ApiCallState::ApiCallStarted,
            "CHECK_EQ(API_CALL_STARTED, state_)"
        );
        // The loader is destroyed after the result is processed, as the C++
        // `source` is.
        let source = self.url_loader.borrow_mut().take();

        let status_code = completion
            .response_head
            .and_then(|head| head.response_code)
            .unwrap_or(0);
        if completion.net_error != NET_OK || !is_expected_success_code(status_code) {
            self.state.set(ApiCallState::ErrorState);
            self.process_api_call_failure(
                completion.net_error,
                completion.response_head,
                completion.body,
            );
        } else {
            self.state.set(ApiCallState::ApiCallDone);
            self.process_api_call_success(completion.response_head, completion.body);
        }
        drop(source);
    }

    /// `CreateApiCallUrl`.
    fn create_api_call_url(&self) -> GURL {
        self.upgrade_token_url.clone()
    }

    /// `CreateApiCallBody`.
    fn create_api_call_body(&self) -> String {
        let mut dict = Dict::new();
        dict.insert(
            "token".to_string(),
            Value::from(self.refresh_token.as_str()),
        );
        dict.insert(
            "upgradeType".to_string(),
            Value::from(upgrade_type_to_string(self.upgrade_type)),
        );
        dict.insert(
            "tokenBindingRegistrationJwt".to_string(),
            Value::from(self.binding_registration_token.borrow().as_str()),
        );
        if !self.device_id.is_empty() {
            dict.insert("deviceId".to_string(), Value::from(self.device_id.as_str()));
        }
        Value::Dict(dict).to_json()
    }

    /// `CreateApiCallBodyContentType`.
    fn create_api_call_body_content_type(&self) -> String {
        "application/json".to_string()
    }

    /// `ProcessApiCallSuccess`.
    fn process_api_call_success(&self, head: Option<ResponseHead>, _body: Option<Vec<u8>>) {
        self.process_result(
            OAuth2UpgradeTokenFlowResult::Success,
            Some(response_code_or_zero(head)),
        );
    }

    /// `ProcessApiCallFailure`.
    fn process_api_call_failure(
        &self,
        net_error: i32,
        head: Option<ResponseHead>,
        _body: Option<Vec<u8>>,
    ) {
        if net_error != NET_OK {
            self.process_result(OAuth2UpgradeTokenFlowResult::NetworkError, Some(net_error));
        } else {
            self.process_result(
                OAuth2UpgradeTokenFlowResult::ServerError,
                Some(response_code_or_zero(head)),
            );
        }
    }

    /// `CreateAuthorizationHeaderValue`. This flow doesn't use the
    /// Authorization header.
    fn create_authorization_header_value(&self, _access_token: &str) -> String {
        String::new()
    }

    /// `ProcessResult`. Records the histograms, then runs the callback once.
    fn process_result(
        &self,
        result: OAuth2UpgradeTokenFlowResult,
        net_error_or_http_code: Option<i32>,
    ) {
        if let Some(value) = net_error_or_http_code {
            self.histograms
                .record(UPGRADE_HTTP_RESULT_HISTOGRAM, i64::from(value));
        }
        self.histograms
            .record(UPGRADE_RESULT_HISTOGRAM, result as i64);
        let elapsed = time_ticks_now() - self.start_time;
        self.histograms
            .record(UPGRADE_DURATION_HISTOGRAM, elapsed.in_millis());

        // The callback is taken out first, so that no borrow is held while it
        // runs. It may drop the flow.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `IsExpectedSuccessCode`.
fn is_expected_success_code(code: i32) -> bool {
    code == HTTP_OK || code == HTTP_NO_CONTENT
}

/// `GetRequestTypeForBody`.
fn get_request_type_for_body(body: &str) -> &'static str {
    if body.is_empty() {
        "GET"
    } else {
        "POST"
    }
}

/// `(head && head->headers) ? head->headers->response_code() : 0`.
fn response_code_or_zero(head: Option<ResponseHead>) -> i32 {
    head.and_then(|head| head.response_code).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// `net::HTTP_UNAUTHORIZED`.
    const HTTP_UNAUTHORIZED: i32 = 401;
    /// `net::ERR_FAILED`.
    const ERR_FAILED: i32 = -2;

    /// `GaiaUrls::oauth2_upgrade_token_url()` with the default origin.
    const UPGRADE_URL: &str = "https://oauthaccountmanager.googleapis.com/v1/upgradetoken";

    fn upgrade_url() -> GURL {
        url_parse_s1::gurl(UPGRADE_URL)
    }

    struct PendingRequest {
        id: u64,
        request: ApiCallRequest,
        on_complete: Box<dyn FnOnce(ApiCallCompletion)>,
    }

    #[derive(Default)]
    struct FakeState {
        next_id: u64,
        pending: Vec<PendingRequest>,
        /// The canned response of each URL, as `AddFetchResult` sets it.
        responses: Vec<(GURL, ApiCallCompletion)>,
    }

    /// Keeps the requests that are started. `deliver_pending` completes those
    /// that have a canned response, as `TestURLLoaderFactory` does when the
    /// test runs the task environment. A dropped handle removes its request.
    #[derive(Clone, Default)]
    struct FakeLoaderFactory {
        state: Rc<RefCell<FakeState>>,
    }

    struct FakeHandle {
        state: Rc<RefCell<FakeState>>,
        id: u64,
    }

    impl ApiCallHandle for FakeHandle {}

    impl Drop for FakeHandle {
        fn drop(&mut self) {
            let mut state = self.state.borrow_mut();
            state.pending.retain(|pending| pending.id != self.id);
        }
    }

    impl ApiCallLoaderFactory for FakeLoaderFactory {
        fn download_to_string(
            &self,
            request: ApiCallRequest,
            on_complete: Box<dyn FnOnce(ApiCallCompletion)>,
        ) -> Box<dyn ApiCallHandle> {
            let mut state = self.state.borrow_mut();
            let id = state.next_id;
            state.next_id += 1;
            state.pending.push(PendingRequest {
                id,
                request,
                on_complete,
            });
            Box::new(FakeHandle {
                state: Rc::clone(&self.state),
                id,
            })
        }
    }

    impl FakeLoaderFactory {
        fn add_fetch_result(
            &self,
            url: GURL,
            fetch_succeeds: bool,
            response_code: i32,
            body: &str,
        ) {
            let net_error = if fetch_succeeds { NET_OK } else { ERR_FAILED };
            let completion = ApiCallCompletion {
                net_error,
                response_head: Some(ResponseHead {
                    response_code: Some(response_code),
                }),
                body: Some(body.as_bytes().to_vec()),
            };
            self.state.borrow_mut().responses.push((url, completion));
        }

        fn pending_count(&self) -> usize {
            self.state.borrow().pending.len()
        }

        /// The request of the pending download `index`, as a copy.
        fn pending_request(&self, index: usize) -> ApiCallRequest {
            self.state.borrow().pending[index].request.clone()
        }

        /// Completes every pending request that has a canned response. The
        /// callbacks run with no borrow held.
        fn deliver_pending(&self) {
            loop {
                let next = {
                    let mut state = self.state.borrow_mut();
                    let position = state.pending.iter().position(|pending| {
                        state
                            .responses
                            .iter()
                            .any(|(url, _)| *url == pending.request.url)
                    });
                    position.map(|index| {
                        let pending = state.pending.remove(index);
                        let url = pending.request.url.clone();
                        let completion = state
                            .responses
                            .iter()
                            .find(|(response_url, _)| *response_url == url)
                            .map(|(_, completion)| completion.clone());
                        (pending, completion)
                    })
                };
                let Some((pending, Some(completion))) = next else {
                    return;
                };
                (pending.on_complete)(completion);
            }
        }
    }

    /// `base::test::IsJson`: the body parses to the expected JSON.
    fn json_dict(entries: &[(&str, &str)]) -> Value {
        let mut dict: BTreeMap<String, Value> = BTreeMap::new();
        for (key, value) in entries {
            dict.insert((*key).to_string(), Value::from(*value));
        }
        Value::Dict(dict)
    }

    fn upload_json(request: &ApiCallRequest) -> Value {
        let upload = request.upload.as_ref().expect("the request has a body");
        let text = std::str::from_utf8(&upload.body).expect("the body is UTF-8");
        Value::from_json(text).expect("the body is JSON")
    }

    /// A flow with a callback that counts its runs.
    struct Fixture {
        factory: FakeLoaderFactory,
        histograms: Histograms,
        callback_runs: Rc<Cell<u32>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                factory: FakeLoaderFactory::default(),
                histograms: Histograms::default(),
                callback_runs: Rc::new(Cell::new(0)),
            }
        }

        fn flow(
            &self,
            device_id: &str,
            upgrade_type: RefreshTokenBindingUpgradeType,
        ) -> OAuth2UpgradeTokenFlow {
            let runs = Rc::clone(&self.callback_runs);
            OAuth2UpgradeTokenFlow::new(
                "test_token".to_string(),
                upgrade_type,
                device_id.to_string(),
                upgrade_url(),
                Rc::new(self.factory.clone()),
                self.histograms.clone(),
                Box::new(move || runs.set(runs.get() + 1)),
            )
        }
    }

    #[test]
    fn request_config() {
        let fixture = Fixture::new();
        let flow = fixture.flow("test_device_id", RefreshTokenBindingUpgradeType::LiveLaunch);
        flow.start_with_registration_token("token_binding_assertion".to_string());

        assert_eq!(1, fixture.factory.pending_count());
        let request = fixture.factory.pending_request(0);
        assert_eq!(upgrade_url(), request.url);
        assert_eq!("POST", request.method);

        assert!(!request
            .headers
            .iter()
            .any(|(name, _)| name == "Authorization"));
        let upload = request.upload.as_ref().expect("the request has a body");
        assert_eq!("application/json", upload.content_type);
        assert_eq!(
            json_dict(&[
                ("deviceId", "test_device_id"),
                ("token", "test_token"),
                ("tokenBindingRegistrationJwt", "token_binding_assertion"),
                ("upgradeType", "BIND_TO_KEY"),
            ]),
            upload_json(&request)
        );
    }

    #[test]
    fn request_config_dark_launch_no_device_id() {
        let fixture = Fixture::new();
        let flow = fixture.flow("", RefreshTokenBindingUpgradeType::DarkLaunch);
        flow.start_with_registration_token("token_binding_assertion".to_string());

        assert_eq!(1, fixture.factory.pending_count());
        let request = fixture.factory.pending_request(0);
        assert_eq!(
            json_dict(&[
                ("token", "test_token"),
                ("tokenBindingRegistrationJwt", "token_binding_assertion"),
                ("upgradeType", "DARK_LAUNCH_BIND_TO_KEY"),
            ]),
            upload_json(&request)
        );
    }

    #[test]
    fn assertion_generation_failure() {
        let fixture = Fixture::new();
        let flow = fixture.flow("test_device_id", RefreshTokenBindingUpgradeType::LiveLaunch);
        flow.abort_with_error(OAuth2UpgradeTokenFlowResult::TokenGenerationFailure);

        assert_eq!(1, fixture.callback_runs.get());
        assert_eq!(
            vec![OAuth2UpgradeTokenFlowResult::TokenGenerationFailure as i64],
            fixture.histograms.samples(UPGRADE_RESULT_HISTOGRAM)
        );
        assert_eq!(1, fixture.histograms.total(UPGRADE_DURATION_HISTOGRAM));
    }

    #[test]
    fn success() {
        let fixture = Fixture::new();
        fixture
            .factory
            .add_fetch_result(upgrade_url(), true, HTTP_OK, "");

        let flow = fixture.flow("test_device_id", RefreshTokenBindingUpgradeType::LiveLaunch);
        flow.start_with_registration_token("token_binding_assertion".to_string());
        fixture.factory.deliver_pending();

        assert_eq!(1, fixture.callback_runs.get());
        assert_eq!(
            vec![i64::from(HTTP_OK)],
            fixture.histograms.samples(UPGRADE_HTTP_RESULT_HISTOGRAM)
        );
        assert_eq!(
            vec![OAuth2UpgradeTokenFlowResult::Success as i64],
            fixture.histograms.samples(UPGRADE_RESULT_HISTOGRAM)
        );
        assert_eq!(1, fixture.histograms.total(UPGRADE_DURATION_HISTOGRAM));
    }

    #[test]
    fn network_error() {
        let fixture = Fixture::new();
        fixture
            .factory
            .add_fetch_result(upgrade_url(), false, HTTP_OK, "");

        let flow = fixture.flow("test_device_id", RefreshTokenBindingUpgradeType::LiveLaunch);
        flow.start_with_registration_token("token_binding_assertion".to_string());
        fixture.factory.deliver_pending();

        assert_eq!(1, fixture.callback_runs.get());
        assert_eq!(
            vec![i64::from(ERR_FAILED)],
            fixture.histograms.samples(UPGRADE_HTTP_RESULT_HISTOGRAM)
        );
        assert_eq!(
            vec![OAuth2UpgradeTokenFlowResult::NetworkError as i64],
            fixture.histograms.samples(UPGRADE_RESULT_HISTOGRAM)
        );
        assert_eq!(1, fixture.histograms.total(UPGRADE_DURATION_HISTOGRAM));
    }

    #[test]
    fn http_error() {
        let fixture = Fixture::new();
        fixture
            .factory
            .add_fetch_result(upgrade_url(), true, HTTP_UNAUTHORIZED, "");

        let flow = fixture.flow("test_device_id", RefreshTokenBindingUpgradeType::LiveLaunch);
        flow.start_with_registration_token("token_binding_assertion".to_string());
        fixture.factory.deliver_pending();

        assert_eq!(1, fixture.callback_runs.get());
        assert_eq!(
            vec![i64::from(HTTP_UNAUTHORIZED)],
            fixture.histograms.samples(UPGRADE_HTTP_RESULT_HISTOGRAM)
        );
        assert_eq!(
            vec![OAuth2UpgradeTokenFlowResult::ServerError as i64],
            fixture.histograms.samples(UPGRADE_RESULT_HISTOGRAM)
        );
        assert_eq!(1, fixture.histograms.total(UPGRADE_DURATION_HISTOGRAM));
    }
}
