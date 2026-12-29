// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_manager.{h,cc}`,
//! `google_apis/gaia/oauth2_access_token_consumer.{h,cc}` and
//! `google_apis/gaia/oauth2_access_token_fetcher.{h,cc}`.
//!
//! [`OAuth2AccessTokenManager`] keeps the tokens of the accounts in a cache, and
//! starts one [`OAuth2AccessTokenFetcher`] per account, client and scope set.
//! Requests that arrive while a fetcher runs wait for its result. A fetcher is
//! retried with exponential backoff on transient errors.
//!
//! The delegate of the C++ class is [`OAuth2AccessTokenManagerDelegate`]. The
//! fetcher, which sends the HTTP request, is created by the delegate, so this
//! module has no network code. The consumer of a fetcher is
//! [`OAuth2AccessTokenConsumer`]. The consumer of a request is [`Consumer`].
//!
//! The C++ `ObserverList` of the diagnostics observers and the callbacks that
//! are posted to the task queue are kept in this module. The C++ static retry
//! count is kept per manager.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use components_signin_s5::access_token_fetcher::ScopeSet;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

use crate::metrics;

/// `OAuth2AccessTokenConsumer::TokenResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expiration_time: Time,
    pub id_token: String,
}

/// `OAuth2AccessTokenFetcher::Latencies`: the time that one attempt spent on the
/// network and on signing the token binding challenge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Latencies {
    pub network: Option<TimeDelta>,
    pub challenge_signing: Option<TimeDelta>,
}

/// `OAuth2AccessTokenConsumer`: the object that a fetcher reports its result to.
///
/// The methods take `&self`, since the fetcher calls them while it may still be
/// running.
pub trait OAuth2AccessTokenConsumer {
    /// `OnGetTokenSuccess`.
    fn on_get_token_success(&self, token_response: &TokenResponse);
    /// `OnGetTokenFailure`.
    fn on_get_token_failure(&self, error: &GoogleServiceAuthError);
    /// `GetConsumerName`.
    fn get_consumer_name(&self) -> String;
}

/// `OAuth2AccessTokenFetcher`: fetches one access token. The consumer is given
/// when the fetcher is created, as the C++ constructor does.
///
/// The methods take `&self`, since the consumer may be called from `start`.
pub trait OAuth2AccessTokenFetcher {
    /// `Start`: sends the request for the access token.
    fn start(&self, client_id: &str, client_secret: &str, scopes: &[String]);
    /// `CancelRequest`.
    fn cancel_request(&self);
    /// `GetLatencies`.
    fn get_latencies(&self) -> Latencies;
}

/// `OAuth2AccessTokenFetcher::FireOnGetTokenSuccess` and
/// `FireOnGetTokenFailure`: the consumer that a fetcher implementation holds.
pub struct FetcherBase {
    consumer: Rc<dyn OAuth2AccessTokenConsumer>,
}

impl FetcherBase {
    /// The constructor `OAuth2AccessTokenFetcher(consumer)`.
    pub fn new(consumer: Rc<dyn OAuth2AccessTokenConsumer>) -> Self {
        Self { consumer }
    }

    /// `FireOnGetTokenSuccess`.
    pub fn fire_on_get_token_success(&self, token_response: &TokenResponse) {
        self.consumer.on_get_token_success(token_response);
    }

    /// `FireOnGetTokenFailure`.
    pub fn fire_on_get_token_failure(&self, error: &GoogleServiceAuthError) {
        self.consumer.on_get_token_failure(error);
    }
}

/// `OAuth2AccessTokenManager::Consumer`: the object that a request was started
/// for. It is called back when the request completes.
pub trait Consumer {
    /// `id()`.
    fn id(&self) -> String;
    /// `OnGetTokenSuccess(request, token_response)`.
    fn on_get_token_success(&self, request: &RequestImpl, token_response: &TokenResponse);
    /// `OnGetTokenFailure(request, error)`.
    fn on_get_token_failure(&self, request: &RequestImpl, error: &GoogleServiceAuthError);
}

/// `OAuth2AccessTokenManager::DiagnosticsObserver`.
pub trait DiagnosticsObserver {
    /// `OnAccessTokenRequested`.
    fn on_access_token_requested(
        &mut self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
    ) {
    }

    /// `OnFetchAccessTokenComplete`. `expiration_time` is only valid with a
    /// successful completion.
    fn on_fetch_access_token_complete(
        &mut self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
        _error: &GoogleServiceAuthError,
        _expiration_time: Time,
    ) {
    }

    /// `OnAccessTokenRemoved`.
    fn on_access_token_removed(&mut self, _account_id: &CoreAccountId, _scopes: &ScopeSet) {}
}

/// `OAuth2AccessTokenManager::Delegate`.
pub trait OAuth2AccessTokenManagerDelegate: 'static {
    /// `network::SharedURLLoaderFactory`, as the handle that is cloned.
    type UrlLoaderFactory: Clone + 'static;

    /// `CreateAccessTokenFetcher`. The fetcher reports to `consumer`.
    fn create_access_token_fetcher(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: Option<Self::UrlLoaderFactory>,
        consumer: Rc<dyn OAuth2AccessTokenConsumer>,
        token_binding_challenge: &str,
    ) -> Box<dyn OAuth2AccessTokenFetcher>;

    /// `HasRefreshToken`.
    fn has_refresh_token(&self, account_id: &CoreAccountId) -> bool;

    /// `GetURLLoaderFactory`: nothing by default.
    fn get_url_loader_factory(&self) -> Option<Self::UrlLoaderFactory> {
        None
    }

    /// `HandleAccessTokenFetch`: returns true when the delegate handles the
    /// request itself, so that the manager does not send it.
    fn handle_access_token_fetch(
        &self,
        _request: &RequestImpl,
        _account_id: &CoreAccountId,
        _url_loader_factory: Option<Self::UrlLoaderFactory>,
        _client_id: &str,
        _client_secret: &str,
        _scopes: &ScopeSet,
    ) -> bool {
        false
    }

    /// `OnAccessTokenInvalidated`.
    fn on_access_token_invalidated(
        &self,
        _account_id: &CoreAccountId,
        _client_id: &str,
        _scopes: &ScopeSet,
        _access_token: &str,
    ) {
    }

    /// `OnAccessTokenFetched`.
    fn on_access_token_fetched(
        &self,
        _account_id: &CoreAccountId,
        _error: &GoogleServiceAuthError,
    ) {
    }
}

/// `OAuth2AccessTokenManager::RequestParameters`. The order is the C++ order:
/// the client, then the account, then the scopes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestParameters {
    /// The OAuth2 client ID.
    pub client_id: String,
    /// The account for which the request is made.
    pub account_id: CoreAccountId,
    /// The scopes of the access token.
    pub scopes: ScopeSet,
}

impl RequestParameters {
    /// The constructor `RequestParameters(client_id, account_id, scopes)`.
    pub fn new(client_id: &str, account_id: &CoreAccountId, scopes: &ScopeSet) -> Self {
        Self {
            client_id: client_id.to_string(),
            account_id: account_id.clone(),
            scopes: scopes.clone(),
        }
    }
}

/// The shared part of a request: the account, and the consumer that is called.
struct RequestInner {
    account_id: CoreAccountId,
    consumer: Rc<dyn Consumer>,
}

/// `OAuth2AccessTokenManager::RequestImpl`. The caller owns it. Dropping it
/// cancels the callback: a result that comes later is not given to the consumer.
pub struct RequestImpl {
    inner: Rc<RequestInner>,
}

impl RequestImpl {
    fn new(account_id: CoreAccountId, consumer: Rc<dyn Consumer>) -> Self {
        Self {
            inner: Rc::new(RequestInner {
                account_id,
                consumer,
            }),
        }
    }

    fn from_inner(inner: Rc<RequestInner>) -> Self {
        Self { inner }
    }

    fn weak(&self) -> Weak<RequestInner> {
        Rc::downgrade(&self.inner)
    }

    /// `GetAccountId`.
    pub fn account_id(&self) -> CoreAccountId {
        self.inner.account_id.clone()
    }

    /// `GetConsumerId`.
    pub fn consumer_id(&self) -> String {
        self.inner.consumer.id()
    }

    /// `InformConsumer`: calls the success or the failure of the consumer.
    pub fn inform_consumer(&self, error: &GoogleServiceAuthError, token_response: &TokenResponse) {
        if error.state() == State::None {
            self.inner
                .consumer
                .on_get_token_success(self, token_response);
        } else {
            self.inner.consumer.on_get_token_failure(self, error);
        }
    }
}

/// The part of the manager that the fetchers and the posted tasks refer to.
pub struct ManagerState<D: OAuth2AccessTokenManagerDelegate> {
    delegate: D,
    task_queue: TaskQueue,
    chrome_client_id: String,
    chrome_client_secret: String,
    token_cache: RefCell<BTreeMap<RequestParameters, TokenResponse>>,
    diagnostics_observers: RefCell<Vec<Rc<RefCell<dyn DiagnosticsObserver>>>>,
    pending_fetchers: RefCell<BTreeMap<RequestParameters, Rc<FetcherState<D>>>>,
    max_fetch_retry_num: Cell<i32>,
}

/// `OAuth2AccessTokenManager`.
///
/// The manager's methods are on `&self`, since the consumers may start requests
/// while a result is delivered. Dropping the manager cancels every request that
/// is still pending, with `RequestCanceled`.
pub struct OAuth2AccessTokenManager<D: OAuth2AccessTokenManagerDelegate + 'static> {
    state: Rc<ManagerState<D>>,
}

/// The default maximum number of retries of a fetch (`max_fetch_retry_num_`).
const DEFAULT_MAX_FETCH_RETRY_NUM: i32 = 5;

const RESULT_HISTOGRAM: &str = "Signin.OAuth2TokenGetResult";
const RETRY_HISTOGRAM: &str = "Signin.OAuth2TokenGetRetry";

thread_local! {
    /// The random source of the backoff. `base::RandDouble` is not seeded in C++;
    /// a fixed seed keeps the tests reproducible.
    static RANDOM_STATE: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
}

/// `base::RandDouble()`: a number in [0, 1).
fn rand_double() -> f64 {
    RANDOM_STATE.with(|state| {
        let mut x = state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> OAuth2AccessTokenManager<D> {
    /// The constructor `OAuth2AccessTokenManager(delegate)`. The C++ code reads
    /// the Chrome client ID and secret from `GaiaUrls`. They are passed here.
    pub fn new(
        delegate: D,
        task_queue: TaskQueue,
        chrome_client_id: &str,
        chrome_client_secret: &str,
    ) -> Self {
        Self {
            state: Rc::new(ManagerState {
                delegate,
                task_queue,
                chrome_client_id: chrome_client_id.to_string(),
                chrome_client_secret: chrome_client_secret.to_string(),
                token_cache: RefCell::new(BTreeMap::new()),
                diagnostics_observers: RefCell::new(Vec::new()),
                pending_fetchers: RefCell::new(BTreeMap::new()),
                max_fetch_retry_num: Cell::new(DEFAULT_MAX_FETCH_RETRY_NUM),
            }),
        }
    }

    /// `GetDelegate`.
    pub fn get_delegate(&self) -> &D {
        &self.state.delegate
    }

    /// `GetCachedTokenResponse`: a copy of the cached token, if it is valid.
    pub fn get_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
    ) -> Option<TokenResponse> {
        self.state.get_cached_token_response(request_parameters)
    }

    /// `GetNumPendingRequestsForTesting`.
    pub fn get_num_pending_requests_for_testing(
        &self,
        client_id: &str,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
    ) -> usize {
        let key = RequestParameters::new(client_id, account_id, scopes);
        self.state
            .pending_fetchers
            .borrow()
            .get(&key)
            .map_or(0, |fetcher| fetcher.waiting_count())
    }

    /// `GetDiagnosticsObserversForTesting`.
    pub fn get_diagnostics_observers_for_testing(
        &self,
    ) -> Vec<Rc<RefCell<dyn DiagnosticsObserver>>> {
        self.state.diagnostics_observers.borrow().clone()
    }

    /// `set_max_authorization_token_fetch_retries_for_testing`. The C++ value is
    /// static; here it is per manager.
    pub fn set_max_authorization_token_fetch_retries_for_testing(&self, max_retries: i32) {
        self.state.max_fetch_retry_num.set(max_retries);
    }

    /// `AddDiagnosticsObserver`.
    pub fn add_diagnostics_observer(&self, observer: Rc<RefCell<dyn DiagnosticsObserver>>) {
        self.state.diagnostics_observers.borrow_mut().push(observer);
    }

    /// `RemoveDiagnosticsObserver`.
    pub fn remove_diagnostics_observer(&self, observer: &Rc<RefCell<dyn DiagnosticsObserver>>) {
        self.state
            .diagnostics_observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }

    /// `StartRequest`: uses the Chrome client and the URL loader factory of the
    /// delegate.
    pub fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: Rc<dyn Consumer>,
    ) -> RequestImpl {
        let state = &self.state;
        let factory = state.delegate.get_url_loader_factory();
        state.start_request_for_client_with_context(
            account_id,
            factory,
            &state.chrome_client_id,
            &state.chrome_client_secret,
            scopes,
            consumer,
        )
    }

    /// `StartRequestForClient`.
    pub fn start_request_for_client(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Rc<dyn Consumer>,
    ) -> RequestImpl {
        let factory = self.state.delegate.get_url_loader_factory();
        self.state.start_request_for_client_with_context(
            account_id,
            factory,
            client_id,
            client_secret,
            scopes,
            consumer,
        )
    }

    /// `StartRequestWithContext`: uses the URL loader factory given, and the
    /// Chrome client.
    pub fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: D::UrlLoaderFactory,
        scopes: &ScopeSet,
        consumer: Rc<dyn Consumer>,
    ) -> RequestImpl {
        let state = &self.state;
        state.start_request_for_client_with_context(
            account_id,
            Some(url_loader_factory),
            &state.chrome_client_id,
            &state.chrome_client_secret,
            scopes,
            consumer,
        )
    }

    /// `ClearCacheForAccount`.
    pub fn clear_cache_for_account(&self, account_id: &CoreAccountId) {
        self.state.clear_cache_for_account(account_id);
    }

    /// `CancelRequestsForAccount`.
    pub fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        self.state
            .cancel_request_if_match(error, |params| params.account_id == *account_id);
    }

    /// `InvalidateAccessToken`: the client is the Chrome client.
    pub fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        let client_id = self.state.chrome_client_id.clone();
        self.state
            .invalidate_access_token_impl(account_id, &client_id, scopes, access_token);
    }
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> Drop for OAuth2AccessTokenManager<D> {
    fn drop(&mut self) {
        self.state
            .cancel_request_if_match(&GoogleServiceAuthError::create_request_canceled(), |_| true);
    }
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> ManagerState<D> {
    fn now(&self) -> Time {
        self.task_queue.now()
    }

    fn observers(&self) -> Vec<Rc<RefCell<dyn DiagnosticsObserver>>> {
        self.diagnostics_observers.borrow().clone()
    }

    /// `StartRequestForClientWithContext`.
    fn start_request_for_client_with_context(
        self: &Rc<Self>,
        account_id: &CoreAccountId,
        url_loader_factory: Option<D::UrlLoaderFactory>,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Rc<dyn Consumer>,
    ) -> RequestImpl {
        let request = RequestImpl::new(account_id.clone(), consumer.clone());
        let consumer_id = consumer.id();
        for observer in self.observers() {
            observer
                .borrow_mut()
                .on_access_token_requested(account_id, &consumer_id, scopes);
        }
        if !self.delegate.has_refresh_token(account_id) {
            let error = GoogleServiceAuthError::create_account_not_found();
            for observer in self.observers() {
                observer.borrow_mut().on_fetch_access_token_complete(
                    account_id,
                    &consumer_id,
                    scopes,
                    &error,
                    Time::default(),
                );
            }
            self.post_inform_consumer(&request, error, TokenResponse::default());
            return request;
        }
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        match self.get_cached_token_response(&request_parameters) {
            Some(token_response) if !token_response.access_token.is_empty() => {
                self.inform_consumer_with_cached_token_response(
                    &token_response,
                    &request,
                    &request_parameters,
                );
            }
            _ => {
                // The delegate may handle the request itself.
                let handled_by_delegate = self.delegate.handle_access_token_fetch(
                    &request,
                    account_id,
                    url_loader_factory.clone(),
                    client_id,
                    client_secret,
                    scopes,
                );
                if !handled_by_delegate {
                    self.fetch_oauth2_token(
                        &request,
                        account_id,
                        url_loader_factory,
                        client_id,
                        client_secret,
                        &consumer_id,
                        scopes,
                    );
                }
            }
        }
        request
    }

    /// `FetchOAuth2Token`: joins a fetch that runs, or starts a new one.
    #[allow(clippy::too_many_arguments)]
    fn fetch_oauth2_token(
        self: &Rc<Self>,
        request: &RequestImpl,
        account_id: &CoreAccountId,
        url_loader_factory: Option<D::UrlLoaderFactory>,
        client_id: &str,
        client_secret: &str,
        consumer_name: &str,
        scopes: &ScopeSet,
    ) {
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        let existing = self
            .pending_fetchers
            .borrow()
            .get(&request_parameters)
            .cloned();
        if let Some(fetcher) = existing {
            fetcher.add_waiting_request(request.weak());
            return;
        }
        let fetcher = FetcherState::new(
            Rc::downgrade(self),
            self.task_queue.clone(),
            url_loader_factory,
            account_id.clone(),
            scopes.clone(),
            consumer_name.to_string(),
            client_id.to_string(),
            client_secret.to_string(),
            request.weak(),
        );
        // Inserted before the start, so that a fetcher that completes at once
        // finds its entry.
        self.pending_fetchers
            .borrow_mut()
            .insert(request_parameters, fetcher.clone());
        fetcher.start();
    }

    /// `GetCachedTokenResponse`. An expired entry is removed.
    fn get_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
    ) -> Option<TokenResponse> {
        let expiration_time = self
            .token_cache
            .borrow()
            .get(request_parameters)?
            .expiration_time;
        if expiration_time <= self.now() {
            self.token_cache.borrow_mut().remove(request_parameters);
            return None;
        }
        self.token_cache.borrow().get(request_parameters).cloned()
    }

    /// `ClearCacheForAccount`.
    fn clear_cache_for_account(&self, account_id: &CoreAccountId) {
        let entries: Vec<RequestParameters> = self
            .token_cache
            .borrow()
            .keys()
            .filter(|params| params.account_id == *account_id)
            .cloned()
            .collect();
        for params in entries {
            for observer in self.observers() {
                observer
                    .borrow_mut()
                    .on_access_token_removed(account_id, &params.scopes);
            }
            self.token_cache.borrow_mut().remove(&params);
        }
    }

    /// `CancelRequestIfMatch`: cancels the fetches whose parameters match, in
    /// key order. Each one completes with `error`.
    fn cancel_request_if_match(
        &self,
        error: &GoogleServiceAuthError,
        matches: impl Fn(&RequestParameters) -> bool,
    ) {
        let keys: Vec<RequestParameters> = self
            .pending_fetchers
            .borrow()
            .keys()
            .filter(|params| matches(params))
            .cloned()
            .collect();
        for request_parameters in keys {
            let removed = self
                .pending_fetchers
                .borrow_mut()
                .remove(&request_parameters);
            let Some(fetcher) = removed else {
                continue;
            };
            let waiting_requests = fetcher.take_waiting_requests();
            // Dropping the fetcher cancels its request.
            drop(fetcher);
            self.process_on_fetch_complete(
                &request_parameters,
                Err(error.clone()),
                waiting_requests,
            );
        }
    }

    /// `InvalidateAccessTokenImpl`.
    fn invalidate_access_token_impl(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        self.remove_cached_token_response(&request_parameters, access_token);
        self.delegate
            .on_access_token_invalidated(account_id, client_id, scopes, access_token);
    }

    /// `InformConsumerWithCachedTokenResponse`.
    fn inform_consumer_with_cached_token_response(
        &self,
        cached_token_response: &TokenResponse,
        request: &RequestImpl,
        request_parameters: &RequestParameters,
    ) {
        let consumer_id = request.consumer_id();
        for observer in self.observers() {
            observer.borrow_mut().on_fetch_access_token_complete(
                &request_parameters.account_id,
                &consumer_id,
                &request_parameters.scopes,
                &GoogleServiceAuthError::auth_error_none(),
                cached_token_response.expiration_time,
            );
        }
        self.post_inform_consumer(
            request,
            GoogleServiceAuthError::auth_error_none(),
            cached_token_response.clone(),
        );
    }

    /// Posts `InformConsumer` of the request. Nothing runs if the request has been
    /// dropped by then.
    fn post_inform_consumer(
        &self,
        request: &RequestImpl,
        error: GoogleServiceAuthError,
        token_response: TokenResponse,
    ) {
        let weak = request.weak();
        self.task_queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                RequestImpl::from_inner(inner).inform_consumer(&error, &token_response);
            }
        });
    }

    /// `RemoveCachedTokenResponse`.
    fn remove_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
        token_to_remove: &str,
    ) -> bool {
        let matches = self
            .token_cache
            .borrow()
            .get(request_parameters)
            .is_some_and(|token| token.access_token == token_to_remove);
        if !matches {
            return false;
        }
        for observer in self.observers() {
            observer.borrow_mut().on_access_token_removed(
                &request_parameters.account_id,
                &request_parameters.scopes,
            );
        }
        self.token_cache.borrow_mut().remove(request_parameters);
        true
    }

    /// `OnFetchComplete`: called by a fetcher when it is done.
    fn on_fetch_complete(
        &self,
        client_id: &str,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        response: Result<TokenResponse, GoogleServiceAuthError>,
    ) {
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        let removed = self
            .pending_fetchers
            .borrow_mut()
            .remove(&request_parameters);
        // CHECK in C++: a fetch that completes has an entry.
        let Some(fetcher) = removed else {
            panic!("OnFetchComplete without a pending fetch");
        };
        let waiting_requests = fetcher.take_waiting_requests();
        drop(fetcher);
        self.process_on_fetch_complete(&request_parameters, response, waiting_requests);
    }

    /// `ProcessOnFetchComplete`: caches the token, and informs the observers and
    /// the waiting requests.
    fn process_on_fetch_complete(
        &self,
        request_parameters: &RequestParameters,
        response: Result<TokenResponse, GoogleServiceAuthError>,
        waiting_requests: Vec<Weak<RequestInner>>,
    ) {
        let (error, token_response) = match response {
            Ok(token_response) => {
                self.token_cache
                    .borrow_mut()
                    .insert(request_parameters.clone(), token_response.clone());
                (GoogleServiceAuthError::auth_error_none(), token_response)
            }
            Err(error) => (error, TokenResponse::default()),
        };
        let consumer_ids: Vec<String> = waiting_requests
            .iter()
            .filter_map(Weak::upgrade)
            .map(|inner| inner.consumer.id())
            .collect();
        self.delegate
            .on_access_token_fetched(&request_parameters.account_id, &error);
        let expiration_time = self
            .get_cached_token_response(request_parameters)
            .map_or(Time::default(), |token| token.expiration_time);
        for consumer_id in &consumer_ids {
            for observer in self.observers() {
                observer.borrow_mut().on_fetch_access_token_complete(
                    &request_parameters.account_id,
                    consumer_id,
                    &request_parameters.scopes,
                    &error,
                    expiration_time,
                );
            }
        }
        for weak in waiting_requests {
            if let Some(inner) = weak.upgrade() {
                RequestImpl::from_inner(inner).inform_consumer(&error, &token_response);
            }
        }
    }
}

/// The state of one fetch: the requests that wait for it, and the retries.
/// `Fetcher` in the C++ code, which is also the consumer of its fetcher.
pub struct FetcherState<D: OAuth2AccessTokenManagerDelegate + 'static> {
    manager: Weak<ManagerState<D>>,
    task_queue: TaskQueue,
    url_loader_factory: Option<D::UrlLoaderFactory>,
    account_id: CoreAccountId,
    scopes: ScopeSet,
    consumer_name: String,
    client_id: String,
    client_secret: String,
    inner: RefCell<FetcherInner>,
}

/// The latencies that the fetch adds up over its attempts.
#[derive(Clone, Copy, Debug, Default)]
struct CumulativeLatencies {
    network: Option<TimeDelta>,
    backoff: Option<TimeDelta>,
    challenge_signing: Option<TimeDelta>,
}

struct FetcherInner {
    waiting_requests: Vec<Weak<RequestInner>>,
    retry_number: i32,
    retry_task: Option<TaskId>,
    fetcher: Option<Rc<dyn OAuth2AccessTokenFetcher>>,
    attempt_start_time: Option<TimeTicks>,
    backoff_start_time: Option<TimeTicks>,
    cumulative_latencies: CumulativeLatencies,
    seen_token_binding_challenge: bool,
    token_binding_challenge: String,
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> FetcherState<D> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        manager: Weak<ManagerState<D>>,
        task_queue: TaskQueue,
        url_loader_factory: Option<D::UrlLoaderFactory>,
        account_id: CoreAccountId,
        scopes: ScopeSet,
        consumer_name: String,
        client_id: String,
        client_secret: String,
        waiting_request: Weak<RequestInner>,
    ) -> Rc<Self> {
        Rc::new(Self {
            manager,
            task_queue,
            url_loader_factory,
            account_id,
            scopes,
            consumer_name,
            client_id,
            client_secret,
            inner: RefCell::new(FetcherInner {
                waiting_requests: vec![waiting_request],
                retry_number: 0,
                retry_task: None,
                fetcher: None,
                attempt_start_time: None,
                backoff_start_time: None,
                cumulative_latencies: CumulativeLatencies::default(),
                seen_token_binding_challenge: false,
                token_binding_challenge: String::new(),
            }),
        })
    }

    fn add_waiting_request(&self, request: Weak<RequestInner>) {
        self.inner.borrow_mut().waiting_requests.push(request);
    }

    fn waiting_count(&self) -> usize {
        self.inner.borrow().waiting_requests.len()
    }

    fn take_waiting_requests(&self) -> Vec<Weak<RequestInner>> {
        std::mem::take(&mut self.inner.borrow_mut().waiting_requests)
    }

    /// `Start`: creates a fetcher for the current attempt, and starts it.
    fn start(self: &Rc<Self>) {
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        let now = self.task_queue.now_ticks();
        let retry_task = {
            let mut inner = self.inner.borrow_mut();
            if let Some(backoff_start) = inner.backoff_start_time.take() {
                let elapsed = now - backoff_start;
                inner.cumulative_latencies.backoff =
                    Some(inner.cumulative_latencies.backoff.unwrap_or_default() + elapsed);
            }
            inner.attempt_start_time = Some(now);
            inner.retry_task.take()
        };
        if let Some(task) = retry_task {
            let _ = self.task_queue.cancel(task);
        }
        let consumer: Rc<dyn OAuth2AccessTokenConsumer> = Rc::new(FetcherConsumer {
            fetcher: Rc::downgrade(self),
        });
        let challenge = self.inner.borrow().token_binding_challenge.clone();
        let fetcher: Rc<dyn OAuth2AccessTokenFetcher> =
            Rc::from(manager.delegate.create_access_token_fetcher(
                &self.account_id,
                self.url_loader_factory.clone(),
                consumer,
                &challenge,
            ));
        self.inner.borrow_mut().fetcher = Some(fetcher.clone());
        let scopes: Vec<String> = self.scopes.iter().cloned().collect();
        fetcher.start(&self.client_id, &self.client_secret, &scopes);
    }

    /// `OnGetTokenSuccess`.
    fn on_get_token_success(self: &Rc<Self>, token_response: &TokenResponse) {
        let fetcher = self.inner.borrow_mut().fetcher.take();
        // CHECK in C++: a fetcher reports once.
        let Some(fetcher) = fetcher else {
            panic!("OnGetTokenSuccess without a running fetcher");
        };
        self.record_attempt_latency(fetcher.get_latencies(), true);
        drop(fetcher);
        metrics::record(RESULT_HISTOGRAM, State::None as i64);
        self.inform_fetch_completed(Ok(token_response.clone()));
    }

    /// `OnGetTokenFailure`.
    fn on_get_token_failure(self: &Rc<Self>, error: &GoogleServiceAuthError) {
        let fetcher = self.inner.borrow_mut().fetcher.take();
        // CHECK in C++: a fetcher reports once.
        let Some(fetcher) = fetcher else {
            panic!("OnGetTokenFailure without a running fetcher");
        };
        self.record_attempt_latency(fetcher.get_latencies(), false);
        drop(fetcher);
        let fetcher_error = error.clone();
        if fetcher_error.is_transient_error() && self.retry_if_possible(&fetcher_error) {
            return;
        }
        metrics::record(RESULT_HISTOGRAM, fetcher_error.state() as i64);
        self.inform_fetch_completed(Err(fetcher_error));
    }

    /// `RecordAttemptLatency`.
    fn record_attempt_latency(self: &Rc<Self>, attempt_latencies: Latencies, success: bool) {
        let attempt_start_time = {
            let mut inner = self.inner.borrow_mut();
            if let Some(network) = attempt_latencies.network {
                inner.cumulative_latencies.network =
                    Some(inner.cumulative_latencies.network.unwrap_or_default() + network);
            }
            if let Some(challenge_signing) = attempt_latencies.challenge_signing {
                inner.cumulative_latencies.challenge_signing = Some(
                    inner
                        .cumulative_latencies
                        .challenge_signing
                        .unwrap_or_default()
                        + challenge_signing,
                );
            }
            inner.attempt_start_time.take()
        };
        let Some(start) = attempt_start_time else {
            return;
        };
        let elapsed = self.task_queue.now_ticks() - start;
        metrics::record(
            match success {
                true => "Signin.AccessTokenFetch.Latency.TokenService.Success",
                false => "Signin.AccessTokenFetch.Latency.TokenService.Failure",
            },
            elapsed.in_millis(),
        );
    }

    /// `RecordCumulativeLatencies`.
    fn record_cumulative_latencies(&self, success: bool) {
        let latencies = std::mem::take(&mut self.inner.borrow_mut().cumulative_latencies);
        let record = |name: &str, delta: Option<TimeDelta>| {
            if let Some(delta) = delta {
                metrics::record(name, delta.in_millis());
            }
        };
        record(
            if success {
                "Signin.AccessTokenFetch.Latency.Network.Success"
            } else {
                "Signin.AccessTokenFetch.Latency.Network.Failure"
            },
            latencies.network,
        );
        record(
            if success {
                "Signin.AccessTokenFetch.Latency.Backoff.Success"
            } else {
                "Signin.AccessTokenFetch.Latency.Backoff.Failure"
            },
            latencies.backoff,
        );
        record(
            if success {
                "Signin.AccessTokenFetch.Latency.ChallengeSigning.Success"
            } else {
                "Signin.AccessTokenFetch.Latency.ChallengeSigning.Failure"
            },
            latencies.challenge_signing,
        );
    }

    /// `InformFetchCompleted`.
    fn inform_fetch_completed(
        self: &Rc<Self>,
        response: Result<TokenResponse, GoogleServiceAuthError>,
    ) {
        self.record_cumulative_latencies(response.is_ok());
        if let Some(manager) = self.manager.upgrade() {
            manager.on_fetch_complete(&self.client_id, &self.account_id, &self.scopes, response);
        }
    }

    /// `RetryIfPossible`: returns true when the fetch goes on, with a new attempt.
    fn retry_if_possible(self: &Rc<Self>, error: &GoogleServiceAuthError) -> bool {
        if error.state() == State::ChallengeResponseRequired {
            let challenge = error
                .get_token_binding_challenge()
                .unwrap_or_default()
                .to_string();
            let first_challenge = {
                let mut inner = self.inner.borrow_mut();
                inner.token_binding_challenge = challenge;
                let first = !inner.seen_token_binding_challenge;
                inner.seen_token_binding_challenge = true;
                first
            };
            if first_challenge {
                self.start();
                return true;
            }
        } else {
            self.inner.borrow_mut().token_binding_challenge.clear();
        }
        let Some(manager) = self.manager.upgrade() else {
            return false;
        };
        let retry_number = self.inner.borrow().retry_number;
        if retry_number >= manager.max_fetch_retry_num.get() {
            return false;
        }
        let backoff = TimeDelta::from_millis(compute_exponential_backoff_ms(retry_number));
        let old_task = {
            let mut inner = self.inner.borrow_mut();
            inner.retry_number += 1;
            inner.backoff_start_time = Some(self.task_queue.now_ticks());
            inner.retry_task.take()
        };
        if let Some(task) = old_task {
            let _ = self.task_queue.cancel(task);
        }
        metrics::record(RETRY_HISTOGRAM, error.state() as i64);
        let weak = Rc::downgrade(self);
        let task = self.task_queue.post_delayed(backoff, move || {
            if let Some(state) = weak.upgrade() {
                state.start();
            }
        });
        self.inner.borrow_mut().retry_task = Some(task);
        true
    }
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> Drop for FetcherState<D> {
    /// `~Fetcher`: cancels the fetcher that still runs.
    fn drop(&mut self) {
        let fetcher = self.inner.get_mut().fetcher.take();
        if let Some(fetcher) = fetcher {
            fetcher.cancel_request();
        }
    }
}

/// `ComputeExponentialBackOffMilliseconds`: (2^retry + random) seconds.
fn compute_exponential_backoff_ms(retry_number: i32) -> i64 {
    let exponential_backoff_in_seconds = 1i64
        .checked_shl(retry_number.max(0) as u32)
        .unwrap_or(i64::MAX);
    ((exponential_backoff_in_seconds as f64 + rand_double()) * 1000.0) as i64
}

/// The consumer that a fetcher of one fetch reports to. It holds the fetch
/// through a `Weak`, so the fetch is not kept alive by its own fetcher.
struct FetcherConsumer<D: OAuth2AccessTokenManagerDelegate + 'static> {
    fetcher: Weak<FetcherState<D>>,
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static> OAuth2AccessTokenConsumer
    for FetcherConsumer<D>
{
    fn on_get_token_success(&self, token_response: &TokenResponse) {
        if let Some(state) = self.fetcher.upgrade() {
            state.on_get_token_success(token_response);
        }
    }

    fn on_get_token_failure(&self, error: &GoogleServiceAuthError) {
        if let Some(state) = self.fetcher.upgrade() {
            state.on_get_token_failure(error);
        }
    }

    fn get_consumer_name(&self) -> String {
        self.fetcher
            .upgrade()
            .map(|state| state.consumer_name.clone())
            .unwrap_or_default()
    }
}

impl<D: OAuth2AccessTokenManagerDelegate + 'static>
    crate::profile_oauth2_token_service::OAuth2AccessTokenManagerForService
    for OAuth2AccessTokenManager<D>
{
    type Request = RequestImpl;
    type Consumer = Rc<dyn Consumer>;
    type DiagnosticsObserver = dyn DiagnosticsObserver;
    type UrlLoaderFactory = D::UrlLoaderFactory;

    fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request {
        OAuth2AccessTokenManager::start_request(self, account_id, scopes, consumer)
    }

    fn start_request_for_client(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request {
        OAuth2AccessTokenManager::start_request_for_client(
            self,
            account_id,
            client_id,
            client_secret,
            scopes,
            consumer,
        )
    }

    fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: Self::UrlLoaderFactory,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request {
        OAuth2AccessTokenManager::start_request_with_context(
            self,
            account_id,
            url_loader_factory,
            scopes,
            consumer,
        )
    }

    fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        OAuth2AccessTokenManager::invalidate_access_token(self, account_id, scopes, access_token);
    }

    fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: GoogleServiceAuthError,
    ) {
        OAuth2AccessTokenManager::cancel_requests_for_account(self, account_id, &error);
    }

    fn clear_cache_for_account(&self, account_id: &CoreAccountId) {
        OAuth2AccessTokenManager::clear_cache_for_account(self, account_id);
    }

    fn add_diagnostics_observer(&self, observer: Rc<RefCell<Self::DiagnosticsObserver>>) {
        OAuth2AccessTokenManager::add_diagnostics_observer(self, observer);
    }

    fn remove_diagnostics_observer(&self, observer: &Rc<RefCell<Self::DiagnosticsObserver>>) {
        OAuth2AccessTokenManager::remove_diagnostics_observer(self, observer);
    }

    fn set_max_authorization_token_fetch_retries_for_testing(&self, max_retries: i32) {
        OAuth2AccessTokenManager::set_max_authorization_token_fetch_retries_for_testing(
            self,
            max_retries,
        );
    }
}
