// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/contextual_search/footprints/internal/fpop_service_impl.cc` and
//! `.h`: the service that sends the Footprints requests with an OAuth token.
//! `create` is `FpopService::Create()`.
//!
//! The protocol buffer messages of `footprints::oneplatform` are not in
//! `chromium-proto`, so the service takes them as [`FootprintsMessages`]. The
//! identity manager and the URL loader factory are traits, and so are the
//! access token fetcher and the messages.
//!
//! The C++ binds the callbacks to a `WeakPtr` of the service. Here they hold
//! a `Weak` of the service state: when the service is gone, the callbacks are
//! dropped without being run, as the C++ does.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State as AuthState};
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_status_code::HttpStatusCode;

use crate::fpop_service::{FpopService, ResponseCallback};

/// `kFpopGetFacsUrl`.
pub const FPOP_GET_FACS_URL: &str = "https://footprints-pa.googleapis.com/v1/get_facs";
/// `kFpopUpdateFacsUrl`.
pub const FPOP_UPDATE_FACS_URL: &str =
    "https://footprints-pa.googleapis.com/v1/update_activity_controls_settings";
/// `kFpopShouldShowMobileConsentFlowUrl`.
pub const FPOP_SHOULD_SHOW_MOBILE_CONSENT_FLOW_URL: &str =
    "https://footprints-pa.googleapis.com/$rpc/\
     footprints.oneplatform.FootprintsService/ShouldShowMobileConsentFlow";
/// `kMaxResponseSize`: 1 MB.
pub const MAX_RESPONSE_SIZE: usize = 1024 * 1024;
/// The unique ID of `kFpopTrafficAnnotation`, the first argument of
/// `net::DefineNetworkTrafficAnnotation`. Its policy text is not ported.
pub const FPOP_TRAFFIC_ANNOTATION: &str = "contextual_search_fpop_service";

/// A protocol buffer message of `footprints::oneplatform`.
pub trait FootprintsMessage: Default + 'static {
    /// `SerializeToString()`. `None` when it fails.
    fn serialize_to_string(&self) -> Option<Vec<u8>>;
    /// `ParseFromString()`: the message is cleared first. Returns false when
    /// the data is not a valid message.
    fn parse_from_string(&mut self, data: &[u8]) -> bool;
}

/// The six message types of the service, with `'static` types for the
/// callbacks.
pub trait FootprintsMessages: 'static {
    type GetFacsRequest: FootprintsMessage;
    type GetFacsResponse: FootprintsMessage;
    type UpdateActivityControlsSettingsRequest: FootprintsMessage;
    type UpdateActivityControlsSettingsResponse: FootprintsMessage;
    type ShouldShowMobileConsentFlowRequest: FootprintsMessage;
    type ShouldShowMobileConsentFlowResponse: FootprintsMessage;
}

/// `signin::AccessTokenFetcher`. Dropping it cancels the request.
pub trait AccessTokenFetcher {}

/// The part of `signin::IdentityManager` that the service uses.
pub trait IdentityManager {
    /// `GetPrimaryAccountId(ConsentLevel::kSignin)`. Empty when there is none.
    fn primary_account_id(&self) -> String;

    /// `CreateAccessTokenFetcherForAccount()` with the consumer
    /// `OAuthConsumerId::FpopService` and the mode `kImmediate`. The callback
    /// runs once, with the error state and the token information.
    fn create_access_token_fetcher(
        &self,
        account_id: &str,
        consumer: OAuthConsumerId,
        on_done: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    ) -> Box<dyn AccessTokenFetcher>;
}

/// A request that the service sends with `SimpleURLLoader`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostRequest {
    /// The unique ID of the traffic annotation.
    pub traffic_annotation: &'static str,
    pub url: String,
    /// The headers, in the order they are set.
    pub headers: Vec<(String, String)>,
    /// The upload, with `content_type`.
    pub body: Vec<u8>,
    pub content_type: String,
    /// The largest response that is downloaded.
    pub max_response_size: usize,
}

/// The result of a request that `SimpleURLLoader::DownloadToString` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkResponse {
    /// `NetError()`.
    pub net_error: i32,
    /// `ResponseInfo()->headers->response_code()`, or -1 without headers.
    pub response_code: i32,
    /// The response body, or `None` when it was not downloaded.
    pub body: Option<Vec<u8>>,
}

/// `network::SharedURLLoaderFactory` as the service uses it. The request is
/// sent as a POST with `LOAD_DISABLE_CACHE`, and HTTP error responses are
/// reported, not treated as failures.
pub trait SharedUrlLoaderFactory {
    /// Sends `request` and calls `on_done` once with the result.
    fn post(&self, request: PostRequest, on_done: Box<dyn FnOnce(NetworkResponse)>);
}

/// A callback that receives the access token, or an empty string on failure.
type TokenCallback = Box<dyn FnOnce(&str)>;

/// The state of the service that the callbacks reach through a `Weak`.
struct FpopState {
    identity_manager: Rc<dyn IdentityManager>,
    url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    /// `access_token_fetcher_`.
    access_token_fetcher: Option<Box<dyn AccessTokenFetcher>>,
    /// `queued_token_callbacks_`.
    queued_token_callbacks: Vec<TokenCallback>,
}

/// `contextual_search::FpopServiceImpl`.
pub struct FpopServiceImpl<M: FootprintsMessages> {
    state: Rc<RefCell<FpopState>>,
    _messages: PhantomData<M>,
}

/// `FpopService::Create()`. The result implements `FpopService`, and coerces
/// to `Box<dyn FpopService<...>>` where a trait object is wanted.
pub fn create<M: FootprintsMessages>(
    identity_manager: Rc<dyn IdentityManager>,
    url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
) -> Box<FpopServiceImpl<M>> {
    Box::new(FpopServiceImpl::<M>::new(
        identity_manager,
        url_loader_factory,
    ))
}

impl<M: FootprintsMessages> FpopServiceImpl<M> {
    /// `FpopServiceImpl(identity_manager, url_loader_factory)`.
    pub fn new(
        identity_manager: Rc<dyn IdentityManager>,
        url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FpopState {
                identity_manager,
                url_loader_factory,
                access_token_fetcher: None,
                queued_token_callbacks: Vec::new(),
            })),
            _messages: PhantomData,
        }
    }

    /// Gets a token, then sends `request_body` to `url` with it. `on_done` gets
    /// the success flag and the body, and is not run when the service is gone.
    fn post(&self, url: &str, request_body: Vec<u8>, on_done: Box<dyn FnOnce(bool, Vec<u8>)>) {
        let weak = Rc::downgrade(&self.state);
        let url = url.to_owned();
        request_access_token(
            &self.state,
            Box::new(move |access_token: &str| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let weak_response = Rc::downgrade(&state);
                send_request(
                    &state,
                    &url,
                    request_body,
                    access_token,
                    Box::new(move |success, response_body| {
                        let Some(_state) = weak_response.upgrade() else {
                            return;
                        };
                        on_done(success, response_body);
                    }),
                );
            }),
        );
    }
}

/// `RequestAccessToken()`. A request made while a fetch is in progress is
/// queued, and runs with that fetch's result.
fn request_access_token(state: &Rc<RefCell<FpopState>>, callback: Box<dyn FnOnce(&str)>) {
    let identity_manager = {
        let mut s = state.borrow_mut();
        if s.access_token_fetcher.is_some() {
            s.queued_token_callbacks.push(callback);
            return;
        }
        Rc::clone(&s.identity_manager)
    };

    let account_id = identity_manager.primary_account_id();
    let weak = Rc::downgrade(state);
    let fetcher = identity_manager.create_access_token_fetcher(
        &account_id,
        OAuthConsumerId::FpopService,
        Box::new(move |error, access_token_info| {
            let Some(state) = weak.upgrade() else {
                return;
            };
            on_access_token_fetched(&state, callback, error, access_token_info);
        }),
    );
    state.borrow_mut().access_token_fetcher = Some(fetcher);
}

/// `OnAccessTokenFetched()`.
fn on_access_token_fetched(
    state: &Rc<RefCell<FpopState>>,
    callback: Box<dyn FnOnce(&str)>,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) {
    // `access_token_fetcher_.reset()`. The fetcher is dropped outside the
    // borrow, because dropping it may run code.
    let old_fetcher = state.borrow_mut().access_token_fetcher.take();
    drop(old_fetcher);

    if error.state() != AuthState::None {
        callback("");
        run_queued_token_callbacks(state, "");
        return;
    }

    let token = access_token_info.token;
    callback(&token);
    run_queued_token_callbacks(state, &token);
}

/// Runs the queued token callbacks, which were taken out of the state first.
fn run_queued_token_callbacks(state: &Rc<RefCell<FpopState>>, token: &str) {
    let callbacks = std::mem::take(&mut state.borrow_mut().queued_token_callbacks);
    for callback in callbacks {
        callback(token);
    }
}

/// `SendRequest()`: sends the authenticated request. `on_done` gets true only
/// for a response with HTTP status 200 and no network error.
fn send_request(
    state: &Rc<RefCell<FpopState>>,
    url: &str,
    request_body: Vec<u8>,
    access_token: &str,
    on_done: Box<dyn FnOnce(bool, Vec<u8>)>,
) {
    if access_token.is_empty() {
        on_done(false, Vec::new());
        return;
    }

    let url_loader_factory = Rc::clone(&state.borrow().url_loader_factory);
    url_loader_factory.post(
        PostRequest {
            traffic_annotation: FPOP_TRAFFIC_ANNOTATION,
            url: url.to_owned(),
            headers: vec![
                ("Authorization".to_owned(), format!("Bearer {access_token}")),
                ("Accept".to_owned(), "application/x-protobuf".to_owned()),
            ],
            body: request_body,
            content_type: "application/x-protobuf".to_owned(),
            max_response_size: MAX_RESPONSE_SIZE,
        },
        Box::new(move |response: NetworkResponse| {
            let success = response.net_error == NET_OK
                && response.response_code == HttpStatusCode::HTTP_OK.0
                && response.body.is_some();
            on_done(success, response.body.unwrap_or_default());
        }),
    );
}

impl<M: FootprintsMessages> FpopService for FpopServiceImpl<M> {
    type GetFacsRequest = M::GetFacsRequest;
    type GetFacsResponse = M::GetFacsResponse;
    type UpdateActivityControlsSettingsRequest = M::UpdateActivityControlsSettingsRequest;
    type UpdateActivityControlsSettingsResponse = M::UpdateActivityControlsSettingsResponse;
    type ShouldShowMobileConsentFlowRequest = M::ShouldShowMobileConsentFlowRequest;
    type ShouldShowMobileConsentFlowResponse = M::ShouldShowMobileConsentFlowResponse;

    /// `GetFacs()`.
    fn get_facs(
        &mut self,
        request: M::GetFacsRequest,
        callback: ResponseCallback<M::GetFacsResponse>,
    ) {
        let Some(request_body) = request.serialize_to_string() else {
            callback(false, &M::GetFacsResponse::default());
            return;
        };
        self.post(
            FPOP_GET_FACS_URL,
            request_body,
            Box::new(move |success, response_body| {
                let mut response = M::GetFacsResponse::default();
                let parse_success = response.parse_from_string(&response_body);
                if !success || !parse_success {
                    callback(false, &M::GetFacsResponse::default());
                    return;
                }
                callback(true, &response);
            }),
        );
    }

    /// `UpdateActivityControlsSettings()`.
    fn update_activity_controls_settings(
        &mut self,
        request: M::UpdateActivityControlsSettingsRequest,
        callback: ResponseCallback<M::UpdateActivityControlsSettingsResponse>,
    ) {
        let Some(request_body) = request.serialize_to_string() else {
            callback(false, &M::UpdateActivityControlsSettingsResponse::default());
            return;
        };
        self.post(
            FPOP_UPDATE_FACS_URL,
            request_body,
            Box::new(move |success, response_body| {
                let mut response = M::UpdateActivityControlsSettingsResponse::default();
                let parse_success = response.parse_from_string(&response_body);
                if !success || !parse_success {
                    callback(false, &M::UpdateActivityControlsSettingsResponse::default());
                    return;
                }
                callback(true, &response);
            }),
        );
    }

    /// `ShouldShowMobileConsentFlow()`. Unlike the other two, a response that
    /// does not parse is passed on as it was parsed, with the failure flag.
    fn should_show_mobile_consent_flow(
        &mut self,
        request: M::ShouldShowMobileConsentFlowRequest,
        callback: ResponseCallback<M::ShouldShowMobileConsentFlowResponse>,
    ) {
        let Some(request_body) = request.serialize_to_string() else {
            callback(false, &M::ShouldShowMobileConsentFlowResponse::default());
            return;
        };
        self.post(
            FPOP_SHOULD_SHOW_MOBILE_CONSENT_FLOW_URL,
            request_body,
            Box::new(move |success, response_body| {
                let mut response = M::ShouldShowMobileConsentFlowResponse::default();
                if !success {
                    callback(false, &response);
                    return;
                }
                if !response.parse_from_string(&response_body) {
                    callback(false, &response);
                    return;
                }
                callback(true, &response);
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::Time;
    use components_signin_s1::access_token_info::AccessTokenInfo;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

    use super::*;

    /// A message whose bytes are the payload, as the proto is a byte string.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct FakeMessage {
        payload: Vec<u8>,
    }

    impl FootprintsMessage for FakeMessage {
        fn serialize_to_string(&self) -> Option<Vec<u8>> {
            Some(self.payload.clone())
        }

        fn parse_from_string(&mut self, data: &[u8]) -> bool {
            self.payload = data.to_vec();
            true
        }
    }

    struct FakeMessages;

    impl FootprintsMessages for FakeMessages {
        type GetFacsRequest = FakeMessage;
        type GetFacsResponse = FakeMessage;
        type UpdateActivityControlsSettingsRequest = FakeMessage;
        type UpdateActivityControlsSettingsResponse = FakeMessage;
        type ShouldShowMobileConsentFlowRequest = FakeMessage;
        type ShouldShowMobileConsentFlowResponse = FakeMessage;
    }

    type Callback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

    /// `signin::IdentityTestEnvironment`: one primary account, and the token
    /// fetches are answered by the test.
    struct FakeIdentity {
        primary_account: String,
        fetches: Cell<u32>,
        pending: RefCell<Option<Callback>>,
    }

    struct FakeFetcher;

    impl AccessTokenFetcher for FakeFetcher {}

    impl FakeIdentity {
        fn with_primary_account(account: &str) -> Rc<Self> {
            Rc::new(Self {
                primary_account: account.to_owned(),
                fetches: Cell::new(0),
                pending: RefCell::new(None),
            })
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken()`.
        fn respond_with_token(&self, token: &str) {
            let callback = self.take_pending();
            callback(
                GoogleServiceAuthError::auth_error_none(),
                AccessTokenInfo::new(token.to_owned(), Time::MAX, String::new()),
            );
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError()`.
        fn respond_with_error(&self) {
            let callback = self.take_pending();
            callback(
                GoogleServiceAuthError::from_service_error(""),
                AccessTokenInfo::default(),
            );
        }

        fn take_pending(&self) -> Callback {
            let callback = self.pending.borrow_mut().take();
            match callback {
                Some(callback) => callback,
                None => panic!("no access token request is pending"),
            }
        }
    }

    impl IdentityManager for FakeIdentity {
        fn primary_account_id(&self) -> String {
            self.primary_account.clone()
        }

        fn create_access_token_fetcher(
            &self,
            account_id: &str,
            consumer: OAuthConsumerId,
            on_done: Callback,
        ) -> Box<dyn AccessTokenFetcher> {
            assert_eq!(account_id, self.primary_account);
            assert_eq!(consumer, OAuthConsumerId::FpopService);
            self.fetches.set(self.fetches.get() + 1);
            *self.pending.borrow_mut() = Some(on_done);
            Box::new(FakeFetcher)
        }
    }

    /// A request and the callback that answers it.
    type PendingPost = (PostRequest, Box<dyn FnOnce(NetworkResponse)>);

    /// `network::TestURLLoaderFactory`: the requests stay pending until the
    /// test answers them.
    #[derive(Default)]
    struct FakeLoader {
        pending: RefCell<Vec<PendingPost>>,
    }

    impl FakeLoader {
        fn num_pending(&self) -> usize {
            self.pending.borrow().len()
        }

        fn pending_request(&self, index: usize) -> PostRequest {
            self.pending.borrow()[index].0.clone()
        }

        /// `SimulateResponseForPendingRequest()`: answers the first request
        /// with `url`.
        fn simulate_response(&self, url: &str, body: &[u8], response_code: i32) {
            let index = self
                .pending
                .borrow()
                .iter()
                .position(|(request, _)| request.url == url);
            let Some(index) = index else {
                panic!("no pending request for {url}");
            };
            let (_, on_done) = self.pending.borrow_mut().remove(index);
            on_done(NetworkResponse {
                net_error: NET_OK,
                response_code,
                body: Some(body.to_vec()),
            });
        }
    }

    impl SharedUrlLoaderFactory for FakeLoader {
        fn post(&self, request: PostRequest, on_done: Box<dyn FnOnce(NetworkResponse)>) {
            self.pending.borrow_mut().push((request, on_done));
        }
    }

    const TEST_EMAIL: &str = "user@gmail.com";
    const TEST_APP_ID: &[u8] = b"test_app";
    const TEST_TOKEN: &str = "token";
    const HTTP_OK_CODE: i32 = 200;
    const HTTP_BAD_REQUEST_CODE: i32 = 400;

    struct Fixture {
        identity: Rc<FakeIdentity>,
        loader: Rc<FakeLoader>,
    }

    fn fixture() -> Fixture {
        Fixture {
            identity: FakeIdentity::with_primary_account(TEST_EMAIL),
            loader: Rc::new(FakeLoader::default()),
        }
    }

    fn service(f: &Fixture) -> FpopServiceImpl<FakeMessages> {
        FpopServiceImpl::new(f.identity.clone(), f.loader.clone())
    }

    fn get_facs_request() -> FakeMessage {
        FakeMessage {
            payload: TEST_APP_ID.to_vec(),
        }
    }

    #[test]
    fn sends_requests() {
        let f = fixture();
        let mut service = service(&f);

        {
            let callback_called = Rc::new(Cell::new(false));
            let called = callback_called.clone();
            service.get_facs(
                get_facs_request(),
                Box::new(move |_success, _response| called.set(true)),
            );

            f.identity.respond_with_token(TEST_TOKEN);

            assert_eq!(f.loader.num_pending(), 1);
            let pending_request = f.loader.pending_request(0);
            assert_eq!(pending_request.url, FPOP_GET_FACS_URL);

            f.loader
                .simulate_response(&pending_request.url, b"", HTTP_OK_CODE);

            assert!(callback_called.get());
        }

        {
            let callback_called = Rc::new(Cell::new(false));
            let called = callback_called.clone();
            service.update_activity_controls_settings(
                FakeMessage::default(),
                Box::new(move |_success, _response| called.set(true)),
            );

            f.identity.respond_with_token(TEST_TOKEN);

            assert_eq!(f.loader.num_pending(), 1);
            let pending_request = f.loader.pending_request(0);
            assert_eq!(pending_request.url, FPOP_UPDATE_FACS_URL);

            f.loader
                .simulate_response(&pending_request.url, b"", HTTP_OK_CODE);

            assert!(callback_called.get());
        }
    }

    #[test]
    fn get_facs_auth_error() {
        let f = fixture();
        let mut service = service(&f);

        let callback_called = Rc::new(Cell::new(false));
        let result_success = Rc::new(Cell::new(true));
        let (called, success_out) = (callback_called.clone(), result_success.clone());
        service.get_facs(
            get_facs_request(),
            Box::new(move |success, _response| {
                called.set(true);
                success_out.set(success);
            }),
        );

        f.identity.respond_with_error();

        assert_eq!(f.loader.num_pending(), 0);
        assert!(callback_called.get());
        assert!(!result_success.get());
    }

    #[test]
    fn get_facs_network_error() {
        let f = fixture();
        let mut service = service(&f);

        let callback_called = Rc::new(Cell::new(false));
        let result_success = Rc::new(Cell::new(true));
        let (called, success_out) = (callback_called.clone(), result_success.clone());
        service.get_facs(
            get_facs_request(),
            Box::new(move |success, _response| {
                called.set(true);
                success_out.set(success);
            }),
        );

        f.identity.respond_with_token(TEST_TOKEN);

        assert_eq!(f.loader.num_pending(), 1);
        let pending_request = f.loader.pending_request(0);
        f.loader
            .simulate_response(&pending_request.url, b"", HTTP_BAD_REQUEST_CODE);

        assert!(callback_called.get());
        assert!(!result_success.get());
    }

    #[test]
    fn request_carries_the_serialized_body_and_the_token() {
        let f = fixture();
        let mut service = service(&f);

        service.get_facs(get_facs_request(), Box::new(move |_success, _response| {}));
        f.identity.respond_with_token(TEST_TOKEN);

        let pending_request = f.loader.pending_request(0);
        assert_eq!(pending_request.traffic_annotation, FPOP_TRAFFIC_ANNOTATION);
        assert_eq!(pending_request.body, TEST_APP_ID);
        assert_eq!(pending_request.content_type, "application/x-protobuf");
        assert_eq!(pending_request.max_response_size, MAX_RESPONSE_SIZE);
        assert_eq!(
            pending_request.headers,
            [
                ("Authorization".to_owned(), format!("Bearer {TEST_TOKEN}")),
                ("Accept".to_owned(), "application/x-protobuf".to_owned()),
            ]
        );
    }

    #[test]
    fn requests_made_during_a_token_fetch_share_it() {
        let f = fixture();
        let mut service = service(&f);
        let results = Rc::new(RefCell::new(Vec::new()));

        for _ in 0..2 {
            let results = results.clone();
            service.get_facs(
                get_facs_request(),
                Box::new(move |success, _response| results.borrow_mut().push(success)),
            );
        }
        assert_eq!(f.identity.fetches.get(), 1);

        f.identity.respond_with_token(TEST_TOKEN);

        assert_eq!(f.loader.num_pending(), 2);
        for _ in 0..2 {
            let url = f.loader.pending_request(0).url;
            f.loader.simulate_response(&url, b"", HTTP_OK_CODE);
        }
        assert_eq!(*results.borrow(), [true, true]);
    }

    #[test]
    fn callbacks_are_dropped_when_the_service_is_gone() {
        let f = fixture();
        let mut service = service(&f);
        let callback_called = Rc::new(Cell::new(false));
        let called = callback_called.clone();
        service.get_facs(
            get_facs_request(),
            Box::new(move |_success, _response| called.set(true)),
        );
        drop(service);

        f.identity.respond_with_token(TEST_TOKEN);

        assert_eq!(f.loader.num_pending(), 0);
        assert!(!callback_called.get());
    }
}
