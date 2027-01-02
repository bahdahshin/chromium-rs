// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_manager.h` and its `.cc`.
//!
//! The manager caches OAuth2 access tokens per client, account and scope set,
//! and runs one fetch per set of parameters. Consumers that ask for a token
//! while its fetch runs wait for that fetch.
//!
//! Ownership. The C++ objects point at each other. Here:
//!
//! - [`OAuth2AccessTokenManager`] is a handle to the shared state. Cloning it
//!   gives another handle to the same manager. Dropping the last one cancels
//!   all requests, as the C++ destructor does.
//! - Delegates, consumers and observers are `Rc<dyn _>` owned by the caller,
//!   and the manager holds them weakly, or strongly in the case of the
//!   delegate. Their methods take `&self`, so that a callback may call back
//!   into the manager while no borrow of the manager is held.
//! - A fetch is an `Rc<RefCell<Fetcher>>` in the pending map. Its inner fetcher
//!   reports to it through a `FetcherConsumer` that holds a `Weak` reference.
//! - A request is a [`RequestImpl`], owned by the caller. The manager keeps
//!   `Weak` references to it, as the C++ keeps `WeakPtr`s.
//!
//! Callbacks run outside every borrow of the manager's state. An inner fetcher
//! must report its result later, not from inside `start`, as the C++ contract
//! already requires. Otherwise its consumer would find the fetch borrowed.
//!
//! Time and tasks. The [`TaskQueue`] is the task runner of the thread and also
//! the clock (`TaskQueue` implements `base::Clock`). The retry backoff is a
//! delayed task that is cancelled when the fetch ends.
//!
//! The Chrome client id and secret are given to [`OAuth2AccessTokenManager::new`].
//! The C++ reads them from `GaiaUrls::GetInstance()`, which reads the command
//! line. `kMaxFetchRetryNum` is per manager here, not process-wide.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use google_apis_youtube_music_s1::oauth2_access_token_consumer::{
    OAuth2AccessTokenConsumer, TokenResponse,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::fetcher::{ConsumerRef, Latencies, OAuth2AccessTokenFetcher};
use crate::histograms;

/// `OAuth2AccessTokenManager::ScopeSet`: a set of OAuth2 scopes.
pub type ScopeSet = BTreeSet<String>;

/// The URL loader factory of a request. A null `scoped_refptr` is `None`.
pub type UrlLoaderFactory = Option<Rc<dyn SharedURLLoaderFactory>>;

/// The client id and secret of the main Chrome OAuth2 client. These are
/// `GaiaUrls::oauth2_chrome_client_id()` and `oauth2_chrome_client_secret()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeClientCredentials {
    /// The OAuth2 client id.
    pub client_id: String,
    /// The OAuth2 client secret.
    pub client_secret: String,
}

/// `OAuth2AccessTokenManager::RequestParameters`: the parameters of a token
/// fetch. The order is the C++ `operator<`: client id, account, then scopes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestParameters {
    /// OAuth2 client id.
    pub client_id: String,
    /// Account id for which the request is made.
    pub account_id: CoreAccountId,
    /// URL scopes for the requested access token.
    pub scopes: ScopeSet,
}

impl RequestParameters {
    /// `RequestParameters(client_id, account_id, scopes)`.
    pub fn new(client_id: &str, account_id: &CoreAccountId, scopes: &ScopeSet) -> Self {
        Self {
            client_id: client_id.to_owned(),
            account_id: account_id.clone(),
            scopes: scopes.clone(),
        }
    }
}

/// `OAuth2AccessTokenManager::TokenCache`.
pub type TokenCache = BTreeMap<RequestParameters, TokenResponse>;

/// `OAuth2AccessTokenManager::Request`: a request for a token. Dropping it
/// cancels the request for this consumer.
pub trait AccessTokenRequest {
    /// `GetAccountId()`.
    fn get_account_id(&self) -> CoreAccountId;
}

/// `OAuth2AccessTokenManager::Consumer`: receives the result of a request.
/// The methods take `&self`, so a consumer keeps its state in cells.
pub trait AccessTokenConsumer {
    /// `id()`: the id of the consumer. It does not change.
    fn id(&self) -> String;

    /// Called with the token when the request completes.
    fn on_get_token_success(
        &self,
        request: &dyn AccessTokenRequest,
        token_response: &TokenResponse,
    );

    /// Called with the error when the request fails.
    fn on_get_token_failure(
        &self,
        request: &dyn AccessTokenRequest,
        error: &GoogleServiceAuthError,
    );
}

/// `OAuth2AccessTokenManager::DiagnosticsObserver`. Each method has the empty
/// default body of the C++.
pub trait DiagnosticsObserver {
    /// Called when an access token is requested.
    fn on_access_token_requested(
        &self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
    ) {
    }

    /// Called when fetching an access token finishes, successfully or not.
    /// `expiration_time` is only valid on success.
    fn on_fetch_access_token_complete(
        &self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
        _error: &GoogleServiceAuthError,
        _expiration_time: Time,
    ) {
    }

    /// Called when an access token is removed.
    fn on_access_token_removed(&self, _account_id: &CoreAccountId, _scopes: &ScopeSet) {}
}

/// `OAuth2AccessTokenManager::Delegate`: the embedder of the manager.
pub trait Delegate {
    /// Creates the fetcher of one attempt. The server may give
    /// `token_binding_challenge`, which the fetcher attaches to its request.
    /// `consumer` is the consumer that the fetcher fires its callbacks to.
    fn create_access_token_fetcher(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        consumer: ConsumerRef,
        token_binding_challenge: &str,
    ) -> Box<dyn OAuth2AccessTokenFetcher>;

    /// Returns true when a refresh token is available for `account_id`.
    fn has_refresh_token(&self, account_id: &CoreAccountId) -> bool;

    /// The URL loader factory of the fetches. The default is `None`.
    fn get_url_loader_factory(&self) -> UrlLoaderFactory {
        None
    }

    /// Gives the delegate the chance to handle a token fetch before the manager
    /// sends it. Returns true when it handled it. The default returns false.
    fn handle_access_token_fetch(
        &self,
        _request: &RequestImpl,
        _account_id: &CoreAccountId,
        _url_loader_factory: UrlLoaderFactory,
        _client_id: &str,
        _client_secret: &str,
        _scopes: &ScopeSet,
    ) -> bool {
        false
    }

    /// Called when an access token is invalidated.
    fn on_access_token_invalidated(
        &self,
        _account_id: &CoreAccountId,
        _client_id: &str,
        _scopes: &ScopeSet,
        _access_token: &str,
    ) {
    }

    /// Called when an access token is fetched.
    fn on_access_token_fetched(
        &self,
        _account_id: &CoreAccountId,
        _error: &GoogleServiceAuthError,
    ) {
    }
}

/// The data that a [`RequestImpl`] shares with the manager.
#[derive(Debug)]
pub struct RequestData {
    account_id: CoreAccountId,
    consumer: Weak<dyn AccessTokenConsumer>,
    consumer_id: String,
}

/// `OAuth2AccessTokenManager::RequestImpl`: a cancelable request. The consumer
/// must outlive it. Dropping it cancels the request.
#[derive(Debug)]
pub struct RequestImpl(Rc<RequestData>);

/// `RequestImpl::AsWeakPtr()`.
pub type WeakRequest = Weak<RequestData>;

impl RequestImpl {
    /// `RequestImpl(account_id, consumer)`. The consumer id is read once. The
    /// C++ `id()` returns a value that does not change.
    pub fn new(account_id: &CoreAccountId, consumer: &Rc<dyn AccessTokenConsumer>) -> Self {
        Self(Rc::new(RequestData {
            account_id: account_id.clone(),
            consumer: Rc::downgrade(consumer),
            consumer_id: consumer.id(),
        }))
    }

    /// `GetConsumerId()`.
    pub fn get_consumer_id(&self) -> String {
        self.0.consumer_id.clone()
    }

    /// `AsWeakPtr()`.
    pub fn as_weak(&self) -> WeakRequest {
        Rc::downgrade(&self.0)
    }

    /// `InformConsumer(error, token_response)`: calls the success or the failure
    /// callback of the consumer. Does nothing when the consumer is gone.
    pub fn inform_consumer(&self, error: &GoogleServiceAuthError, token_response: &TokenResponse) {
        if let Some(consumer) = self.0.consumer.upgrade() {
            if error.state() == State::None {
                consumer.on_get_token_success(self, token_response);
            } else {
                consumer.on_get_token_failure(self, error);
            }
        }
    }
}

impl AccessTokenRequest for RequestImpl {
    fn get_account_id(&self) -> CoreAccountId {
        self.0.account_id.clone()
    }
}

/// The latencies of one fetch, summed over its attempts.
#[derive(Clone, Debug, Default)]
struct CumulativeLatencies {
    network: Option<TimeDelta>,
    backoff: Option<TimeDelta>,
    challenge_signing: Option<TimeDelta>,
}

/// `value_or(TimeDelta()) + delta`, stored in an optional total.
fn add_latency(total: &mut Option<TimeDelta>, delta: TimeDelta) {
    *total = Some(total.unwrap_or_default() + delta);
}

/// `RecordOAuth2TokenFetchResult`: `Signin.OAuth2TokenGetResult`.
fn record_oauth2_token_fetch_result(state: State) {
    histograms().record("Signin.OAuth2TokenGetResult", state as i64);
}

/// Records a time in milliseconds, as `UmaHistogramMediumTimes` does.
fn record_medium_time(name: &str, delta: TimeDelta) {
    histograms().record(name, delta.in_millis());
}

/// `base::RandDouble()`: a number in [0, 1), from the randomly seeded std hasher.
fn rand_double() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let bits = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

/// The fetch that the manager runs for one set of parameters. It is the
/// `OAuth2AccessTokenManager::Fetcher` of the C++, including its retries.
struct Fetcher {
    manager: Weak<ManagerInner>,
    url_loader_factory: UrlLoaderFactory,
    account_id: CoreAccountId,
    scopes: ScopeSet,
    consumer_name: String,
    waiting_requests: Vec<WeakRequest>,
    retry_number: i32,
    retry_timer: Option<TaskId>,
    fetcher: Option<Box<dyn OAuth2AccessTokenFetcher>>,
    /// The consumer that the current inner fetcher fires its callbacks to.
    fetcher_consumer: Option<Rc<RefCell<FetcherConsumer>>>,
    attempt_start_time: Option<TimeTicks>,
    backoff_start_time: Option<TimeTicks>,
    cumulative_latencies: CumulativeLatencies,
    seen_token_binding_challenge: bool,
    token_binding_challenge: String,
    client_id: String,
    client_secret: String,
}

/// The consumer of the inner fetcher of a [`Fetcher`]. It is the `this` that the
/// C++ passes to `CreateAccessTokenFetcher`. It holds the fetch weakly.
struct FetcherConsumer {
    fetcher: Weak<RefCell<Fetcher>>,
    consumer_name: String,
}

impl OAuth2AccessTokenConsumer for FetcherConsumer {
    fn on_get_token_success(&mut self, token_response: &TokenResponse) {
        if let Some(fetcher) = self.fetcher.upgrade() {
            Fetcher::on_get_token_success(&fetcher, token_response);
        }
    }

    fn on_get_token_failure(&mut self, error: &GoogleServiceAuthError) {
        if let Some(fetcher) = self.fetcher.upgrade() {
            Fetcher::on_get_token_failure(&fetcher, error);
        }
    }

    fn get_consumer_name(&self) -> String {
        self.consumer_name.clone()
    }
}

impl Drop for Fetcher {
    fn drop(&mut self) {
        // CHECK(waiting_requests_.empty()): the manager takes them first.
        assert!(self.waiting_requests.is_empty());
        if let Some(fetcher) = self.fetcher.as_mut() {
            fetcher.cancel_request();
        }
        if let (Some(id), Some(manager)) = (self.retry_timer.take(), self.manager.upgrade()) {
            manager.task_queue.cancel(id);
        }
    }
}

impl Fetcher {
    /// `CreateAndStart`: a fetch that starts now and waits for `waiting_request`.
    #[allow(clippy::too_many_arguments)]
    fn create_and_start(
        manager: &Rc<ManagerInner>,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer_name: &str,
        waiting_request: WeakRequest,
    ) -> Rc<RefCell<Self>> {
        let fetcher = Rc::new(RefCell::new(Self {
            manager: Rc::downgrade(manager),
            url_loader_factory,
            account_id: account_id.clone(),
            scopes: scopes.clone(),
            consumer_name: consumer_name.to_owned(),
            waiting_requests: vec![waiting_request],
            retry_number: 0,
            retry_timer: None,
            fetcher: None,
            fetcher_consumer: None,
            attempt_start_time: None,
            backoff_start_time: None,
            cumulative_latencies: CumulativeLatencies::default(),
            seen_token_binding_challenge: false,
            token_binding_challenge: String::new(),
            client_id: client_id.to_owned(),
            client_secret: client_secret.to_owned(),
        }));
        Self::start(&fetcher);
        fetcher
    }

    /// `Fetcher::Start`: starts one attempt, and stops the retry timer.
    fn start(this: &Rc<RefCell<Self>>) {
        let Some(manager) = this.borrow().manager.upgrade() else {
            return;
        };
        let now = manager.task_queue.now_ticks();
        {
            let mut me = this.borrow_mut();
            if let Some(start) = me.backoff_start_time.take() {
                add_latency(&mut me.cumulative_latencies.backoff, now - start);
            }
            me.attempt_start_time = Some(now);
        }
        let consumer = Rc::new(RefCell::new(FetcherConsumer {
            fetcher: Rc::downgrade(this),
            consumer_name: this.borrow().consumer_name.clone(),
        }));
        let consumer_ref: ConsumerRef = Rc::downgrade(&consumer) as ConsumerRef;
        this.borrow_mut().fetcher_consumer = Some(consumer);
        let (account_id, url_loader_factory, challenge) = {
            let me = this.borrow();
            (
                me.account_id.clone(),
                me.url_loader_factory.clone(),
                me.token_binding_challenge.clone(),
            )
        };
        let inner = manager.delegate.create_access_token_fetcher(
            &account_id,
            url_loader_factory,
            consumer_ref,
            &challenge,
        );
        let retry_timer = this.borrow_mut().retry_timer.take();
        if let Some(id) = retry_timer {
            manager.task_queue.cancel(id);
        }
        let (client_id, client_secret, scopes) = {
            let me = this.borrow();
            (
                me.client_id.clone(),
                me.client_secret.clone(),
                me.scopes.iter().cloned().collect::<Vec<String>>(),
            )
        };
        let mut me = this.borrow_mut();
        me.fetcher = Some(inner);
        if let Some(fetcher) = me.fetcher.as_mut() {
            fetcher.start(&client_id, &client_secret, &scopes);
        }
    }

    /// `Fetcher::OnGetTokenSuccess`.
    fn on_get_token_success(this: &Rc<RefCell<Self>>, token_response: &TokenResponse) {
        assert!(this.borrow().fetcher.is_some());
        Self::record_attempt_latency(this, true);
        let token_copy = token_response.clone();
        // The inner fetcher is released before the result is passed on.
        let released = this.borrow_mut().fetcher.take();
        drop(released);
        record_oauth2_token_fetch_result(State::None);
        Self::inform_fetch_completed(this, Ok(token_copy));
    }

    /// `Fetcher::OnGetTokenFailure`.
    fn on_get_token_failure(this: &Rc<RefCell<Self>>, error: &GoogleServiceAuthError) {
        assert!(this.borrow().fetcher.is_some());
        Self::record_attempt_latency(this, false);
        let fetcher_error = error.clone();
        let released = this.borrow_mut().fetcher.take();
        drop(released);
        if fetcher_error.is_transient_error() && Self::retry_if_possible(this, &fetcher_error) {
            return;
        }
        record_oauth2_token_fetch_result(fetcher_error.state());
        Self::inform_fetch_completed(this, Err(fetcher_error));
    }

    /// `Fetcher::RecordAttemptLatency`.
    fn record_attempt_latency(this: &Rc<RefCell<Self>>, success: bool) {
        let attempt: Latencies = this
            .borrow()
            .fetcher
            .as_ref()
            .map(|fetcher| fetcher.get_latencies())
            .unwrap_or_default();
        {
            let mut me = this.borrow_mut();
            if let Some(network) = attempt.network {
                add_latency(&mut me.cumulative_latencies.network, network);
            }
            if let Some(challenge_signing) = attempt.challenge_signing {
                add_latency(
                    &mut me.cumulative_latencies.challenge_signing,
                    challenge_signing,
                );
            }
        }
        // The C++ CHECK is not fatal at this milestone, so a null start time
        // returns without recording.
        let start = this.borrow().attempt_start_time;
        let manager = this.borrow().manager.upgrade();
        let (Some(start), Some(manager)) = (start, manager) else {
            return;
        };
        let elapsed = manager.task_queue.now_ticks() - start;
        record_medium_time(
            if success {
                "Signin.AccessTokenFetch.Latency.TokenService.Success"
            } else {
                "Signin.AccessTokenFetch.Latency.TokenService.Failure"
            },
            elapsed,
        );
        this.borrow_mut().attempt_start_time = None;
    }

    /// `Fetcher::RecordCumulativeLatencies`.
    fn record_cumulative_latencies(this: &Rc<RefCell<Self>>, success: bool) {
        let latencies = std::mem::take(&mut this.borrow_mut().cumulative_latencies);
        let suffix = if success { "Success" } else { "Failure" };
        if let Some(network) = latencies.network {
            record_medium_time(
                &format!("Signin.AccessTokenFetch.Latency.Network.{suffix}"),
                network,
            );
        }
        if let Some(backoff) = latencies.backoff {
            record_medium_time(
                &format!("Signin.AccessTokenFetch.Latency.Backoff.{suffix}"),
                backoff,
            );
        }
        if let Some(challenge_signing) = latencies.challenge_signing {
            record_medium_time(
                &format!("Signin.AccessTokenFetch.Latency.ChallengeSigning.{suffix}"),
                challenge_signing,
            );
        }
    }

    /// `Fetcher::ComputeExponentialBackOffMilliseconds`: `(2^retry_num + rand) * 1000`.
    fn compute_exponential_back_off_milliseconds(retry_num: i32) -> i64 {
        let exponential_backoff_in_seconds = 1i64.checked_shl(retry_num as u32).unwrap_or(i64::MAX);
        ((exponential_backoff_in_seconds as f64 + rand_double()) * 1000.0) as i64
    }

    /// `Fetcher::RetryIfPossible`: returns true when a retry is started.
    fn retry_if_possible(this: &Rc<RefCell<Self>>, error: &GoogleServiceAuthError) -> bool {
        let Some(manager) = this.borrow().manager.upgrade() else {
            return false;
        };
        if error.state() == State::ChallengeResponseRequired {
            let challenge = error.get_token_binding_challenge().unwrap_or("").to_owned();
            this.borrow_mut().token_binding_challenge = challenge;
            if !this.borrow().seen_token_binding_challenge {
                this.borrow_mut().seen_token_binding_challenge = true;
                Self::start(this);
                return true;
            }
        } else {
            this.borrow_mut().token_binding_challenge.clear();
        }
        let max_retries = manager.state.borrow().max_fetch_retry_num;
        let retry_number = this.borrow().retry_number;
        if retry_number < max_retries {
            let backoff = TimeDelta::from_millis(Self::compute_exponential_back_off_milliseconds(
                retry_number,
            ));
            this.borrow_mut().retry_number += 1;
            histograms().record("Signin.OAuth2TokenGetRetry", error.state() as i64);
            let weak = Rc::downgrade(this);
            let now = manager.task_queue.now_ticks();
            let old_timer = this.borrow_mut().retry_timer.take();
            if let Some(id) = old_timer {
                manager.task_queue.cancel(id);
            }
            let id = manager.task_queue.post_delayed(backoff, move || {
                if let Some(fetcher) = weak.upgrade() {
                    Self::start(&fetcher);
                }
            });
            let mut me = this.borrow_mut();
            me.backoff_start_time = Some(now);
            me.retry_timer = Some(id);
            return true;
        }
        false
    }

    /// `Fetcher::InformFetchCompleted`.
    fn inform_fetch_completed(
        this: &Rc<RefCell<Self>>,
        response: Result<TokenResponse, GoogleServiceAuthError>,
    ) {
        Self::record_cumulative_latencies(this, response.is_ok());
        let (manager, client_id, account_id, scopes) = {
            let me = this.borrow();
            (
                me.manager.upgrade(),
                me.client_id.clone(),
                me.account_id.clone(),
                me.scopes.clone(),
            )
        };
        if let Some(manager) = manager {
            manager.on_fetch_complete(&client_id, &account_id, &scopes, response);
        }
    }

    /// `Fetcher::TakeWaitingRequests`.
    fn take_waiting_requests(&mut self) -> Vec<WeakRequest> {
        std::mem::take(&mut self.waiting_requests)
    }

    /// `AddWaitingRequest`.
    fn add_waiting_request(&mut self, waiting_request: WeakRequest) {
        self.waiting_requests.push(waiting_request);
    }

    /// `GetWaitingRequestCount`.
    fn waiting_request_count(&self) -> usize {
        self.waiting_requests.len()
    }
}

/// The state of the manager that the fetches and the requests share.
struct ManagerState {
    token_cache: TokenCache,
    diagnostics_observers: Vec<Weak<dyn DiagnosticsObserver>>,
    pending_fetchers: BTreeMap<RequestParameters, Rc<RefCell<Fetcher>>>,
    /// `max_fetch_retry_num_`.
    max_fetch_retry_num: i32,
}

/// The shared part of the manager. Fetches hold it weakly.
struct ManagerInner {
    task_queue: Rc<TaskQueue>,
    chrome_client: ChromeClientCredentials,
    delegate: Rc<dyn Delegate>,
    state: RefCell<ManagerState>,
}

/// The default `max_fetch_retry_num_`.
const DEFAULT_MAX_FETCH_RETRY_NUM: i32 = 5;

/// `OAuth2AccessTokenManager`: manages the requests for OAuth2 access tokens.
#[derive(Clone)]
pub struct OAuth2AccessTokenManager {
    inner: Rc<ManagerInner>,
}

impl OAuth2AccessTokenManager {
    /// `OAuth2AccessTokenManager(Delegate*)`. `task_queue` is the task runner of
    /// the thread, and the clock.
    pub fn new(
        delegate: Rc<dyn Delegate>,
        task_queue: Rc<TaskQueue>,
        chrome_client: ChromeClientCredentials,
    ) -> Self {
        Self {
            inner: Rc::new(ManagerInner {
                task_queue,
                chrome_client,
                delegate,
                state: RefCell::new(ManagerState {
                    token_cache: TokenCache::new(),
                    diagnostics_observers: Vec::new(),
                    pending_fetchers: BTreeMap::new(),
                    max_fetch_retry_num: DEFAULT_MAX_FETCH_RETRY_NUM,
                }),
            }),
        }
    }

    /// `GetDelegate()`.
    pub fn get_delegate(&self) -> Rc<dyn Delegate> {
        Rc::clone(&self.inner.delegate)
    }

    /// `AddDiagnosticsObserver`. The observer is held weakly.
    pub fn add_diagnostics_observer(&self, observer: &Rc<dyn DiagnosticsObserver>) {
        self.inner
            .state
            .borrow_mut()
            .diagnostics_observers
            .push(Rc::downgrade(observer));
    }

    /// `RemoveDiagnosticsObserver`.
    pub fn remove_diagnostics_observer(&self, observer: &Rc<dyn DiagnosticsObserver>) {
        let target = Rc::downgrade(observer);
        self.inner
            .state
            .borrow_mut()
            .diagnostics_observers
            .retain(|o| !Weak::ptr_eq(o, &target));
    }

    /// `StartRequest`: uses the Chrome client, and the URL loader factory of the
    /// delegate.
    pub fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: Rc<dyn AccessTokenConsumer>,
    ) -> RequestImpl {
        let url_loader_factory = self.inner.delegate.get_url_loader_factory();
        let client = self.inner.chrome_client.clone();
        self.inner.start_request_for_client_with_context(
            account_id,
            url_loader_factory,
            &client.client_id,
            &client.client_secret,
            scopes,
            consumer,
        )
    }

    /// `StartRequestForClient`: uses the given client.
    pub fn start_request_for_client(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Rc<dyn AccessTokenConsumer>,
    ) -> RequestImpl {
        let url_loader_factory = self.inner.delegate.get_url_loader_factory();
        self.inner.start_request_for_client_with_context(
            account_id,
            url_loader_factory,
            client_id,
            client_secret,
            scopes,
            consumer,
        )
    }

    /// `StartRequestWithContext`: uses the given URL loader factory.
    pub fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        scopes: &ScopeSet,
        consumer: Rc<dyn AccessTokenConsumer>,
    ) -> RequestImpl {
        let client = self.inner.chrome_client.clone();
        self.inner.start_request_for_client_with_context(
            account_id,
            url_loader_factory,
            &client.client_id,
            &client.client_secret,
            scopes,
            consumer,
        )
    }

    /// `FetchOAuth2Token`: joins the pending fetch of these parameters, or
    /// starts one.
    #[allow(clippy::too_many_arguments)]
    pub fn fetch_oauth2_token(
        &self,
        request: &RequestImpl,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        client_id: &str,
        client_secret: &str,
        consumer_name: &str,
        scopes: &ScopeSet,
    ) {
        self.inner.fetch_oauth2_token(
            request,
            account_id,
            url_loader_factory,
            client_id,
            client_secret,
            consumer_name,
            scopes,
        );
    }

    /// `GetCachedTokenResponse`: a copy of the valid cached token, or `None`.
    /// An expired entry is removed.
    pub fn get_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
    ) -> Option<TokenResponse> {
        self.inner.get_cached_token_response(request_parameters)
    }

    /// `ClearCacheForAccount`: removes the tokens of `account_id` from the cache,
    /// whatever their client and scopes.
    pub fn clear_cache_for_account(&self, account_id: &CoreAccountId) {
        self.inner.clear_cache_for_account(account_id);
    }

    /// `CancelRequestsForAccount`.
    pub fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        self.inner.cancel_requests_for_account(account_id, error);
    }

    /// `InvalidateAccessToken`: uses the Chrome client.
    pub fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        let client_id = self.inner.chrome_client.client_id.clone();
        self.invalidate_access_token_impl(account_id, &client_id, scopes, access_token);
    }

    /// `InvalidateAccessTokenImpl`.
    pub fn invalidate_access_token_impl(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        self.inner
            .invalidate_access_token_impl(account_id, client_id, scopes, access_token);
    }

    /// `set_max_authorization_token_fetch_retries_for_testing`.
    pub fn set_max_authorization_token_fetch_retries_for_testing(&self, max_retries: i32) {
        self.inner.state.borrow_mut().max_fetch_retry_num = max_retries;
    }

    /// `GetNumPendingRequestsForTesting`: the number of requests that wait for
    /// the pending fetch of these parameters.
    pub fn get_num_pending_requests_for_testing(
        &self,
        client_id: &str,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
    ) -> usize {
        let params = RequestParameters::new(client_id, account_id, scopes);
        self.inner
            .state
            .borrow()
            .pending_fetchers
            .get(&params)
            .map_or(0, |fetcher| fetcher.borrow().waiting_request_count())
    }

    /// `GetDiagnosticsObserversForTesting`: the observers that are still alive.
    pub fn get_diagnostics_observers_for_testing(&self) -> Vec<Rc<dyn DiagnosticsObserver>> {
        self.inner.observers()
    }
}

impl ManagerInner {
    /// The live observers, copied out, so that no borrow is held while they run.
    fn observers(&self) -> Vec<Rc<dyn DiagnosticsObserver>> {
        self.state
            .borrow()
            .diagnostics_observers
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `StartRequestForClientWithContext`.
    fn start_request_for_client_with_context(
        self: &Rc<Self>,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Rc<dyn AccessTokenConsumer>,
    ) -> RequestImpl {
        let request = RequestImpl::new(account_id, &consumer);
        let consumer_id = request.get_consumer_id();
        for observer in self.observers() {
            observer.on_access_token_requested(account_id, &consumer_id, scopes);
        }
        if !self.delegate.has_refresh_token(account_id) {
            let error = GoogleServiceAuthError::create_account_not_found();
            for observer in self.observers() {
                observer.on_fetch_access_token_complete(
                    account_id,
                    &consumer_id,
                    scopes,
                    &error,
                    Time::default(),
                );
            }
            self.post_inform_consumer(request.as_weak(), error, TokenResponse::default());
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
                let handled = self.delegate.handle_access_token_fetch(
                    &request,
                    account_id,
                    url_loader_factory.clone(),
                    client_id,
                    client_secret,
                    scopes,
                );
                if !handled {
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

    /// `FetchOAuth2Token`.
    #[allow(clippy::too_many_arguments)]
    fn fetch_oauth2_token(
        self: &Rc<Self>,
        request: &RequestImpl,
        account_id: &CoreAccountId,
        url_loader_factory: UrlLoaderFactory,
        client_id: &str,
        client_secret: &str,
        consumer_name: &str,
        scopes: &ScopeSet,
    ) {
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        let existing = self
            .state
            .borrow()
            .pending_fetchers
            .get(&request_parameters)
            .cloned();
        if let Some(fetcher) = existing {
            fetcher.borrow_mut().add_waiting_request(request.as_weak());
            return;
        }
        let fetcher = Fetcher::create_and_start(
            self,
            account_id,
            url_loader_factory,
            client_id,
            client_secret,
            scopes,
            consumer_name,
            request.as_weak(),
        );
        self.state
            .borrow_mut()
            .pending_fetchers
            .insert(request_parameters, fetcher);
    }

    /// `PostTask(InformConsumer)` for a request that is still alive.
    fn post_inform_consumer(
        &self,
        request: WeakRequest,
        error: GoogleServiceAuthError,
        token_response: TokenResponse,
    ) {
        self.task_queue.post(move || {
            if let Some(data) = request.upgrade() {
                RequestImpl(data).inform_consumer(&error, &token_response);
            }
        });
    }

    /// `GetCachedTokenResponse`.
    fn get_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
    ) -> Option<TokenResponse> {
        let now = self.task_queue.now();
        let mut state = self.state.borrow_mut();
        let token_response = state.token_cache.get(request_parameters)?.clone();
        if token_response.expiration_time <= now {
            state.token_cache.remove(request_parameters);
            return None;
        }
        Some(token_response)
    }

    /// `ClearCacheForAccount`: for each matching entry, in key order, the
    /// observers are told while the entry is still cached, then it is removed.
    fn clear_cache_for_account(&self, account_id: &CoreAccountId) {
        let keys: Vec<RequestParameters> = self
            .state
            .borrow()
            .token_cache
            .keys()
            .filter(|key| key.account_id == *account_id)
            .cloned()
            .collect();
        for key in keys {
            for observer in self.observers() {
                observer.on_access_token_removed(account_id, &key.scopes);
            }
            self.state.borrow_mut().token_cache.remove(&key);
        }
    }

    /// `CancelAllRequests`.
    fn cancel_all_requests(&self, error: &GoogleServiceAuthError) {
        self.cancel_request_if_match(error, &|_| true);
    }

    /// `CancelRequestsForAccount`.
    fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        self.cancel_request_if_match(error, &|params: &RequestParameters| {
            params.account_id == *account_id
        });
    }

    /// `CancelRequestIfMatch`. The pending fetches are visited in key order, as
    /// the C++ map iterator does: a fetch that a callback adds after the current
    /// key is visited later in the same pass.
    fn cancel_request_if_match(
        &self,
        error: &GoogleServiceAuthError,
        match_request: &dyn Fn(&RequestParameters) -> bool,
    ) {
        let mut last: Option<RequestParameters> = None;
        loop {
            let next = {
                let state = self.state.borrow();
                let lower = match &last {
                    Some(key) => Bound::Excluded(key.clone()),
                    None => Bound::Unbounded,
                };
                state
                    .pending_fetchers
                    .range((lower, Bound::Unbounded))
                    .find(|(key, _)| match_request(key))
                    .map(|(key, _)| key.clone())
            };
            let Some(key) = next else {
                break;
            };
            let removed = self.state.borrow_mut().pending_fetchers.remove(&key);
            if let Some(fetcher) = removed {
                let waiting_requests = fetcher.borrow_mut().take_waiting_requests();
                drop(fetcher);
                self.process_on_fetch_complete(&key, Err(error.clone()), waiting_requests);
            }
            last = Some(key);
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
        self.remove_cached_token_response(
            &RequestParameters::new(client_id, account_id, scopes),
            access_token,
        );
        self.delegate
            .on_access_token_invalidated(account_id, client_id, scopes, access_token);
    }

    /// `RemoveCachedTokenResponse`: returns true when the entry with this token
    /// was removed.
    fn remove_cached_token_response(
        &self,
        request_parameters: &RequestParameters,
        token_to_remove: &str,
    ) -> bool {
        let matches = self
            .state
            .borrow()
            .token_cache
            .get(request_parameters)
            .is_some_and(|entry| entry.access_token == token_to_remove);
        if !matches {
            return false;
        }
        for observer in self.observers() {
            observer.on_access_token_removed(
                &request_parameters.account_id,
                &request_parameters.scopes,
            );
        }
        self.state
            .borrow_mut()
            .token_cache
            .remove(request_parameters);
        true
    }

    /// `InformConsumerWithCachedTokenResponse`.
    fn inform_consumer_with_cached_token_response(
        &self,
        cache_token_response: &TokenResponse,
        request: &RequestImpl,
        request_parameters: &RequestParameters,
    ) {
        let consumer_id = request.get_consumer_id();
        for observer in self.observers() {
            observer.on_fetch_access_token_complete(
                &request_parameters.account_id,
                &consumer_id,
                &request_parameters.scopes,
                &GoogleServiceAuthError::auth_error_none(),
                cache_token_response.expiration_time,
            );
        }
        self.post_inform_consumer(
            request.as_weak(),
            GoogleServiceAuthError::auth_error_none(),
            cache_token_response.clone(),
        );
    }

    /// `OnFetchComplete`: called by a fetch when it finishes.
    ///
    /// # Panics
    ///
    /// Panics when no fetch is pending for these parameters, as the C++ `CHECK`.
    fn on_fetch_complete(
        &self,
        client_id: &str,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        response: Result<TokenResponse, GoogleServiceAuthError>,
    ) {
        let request_parameters = RequestParameters::new(client_id, account_id, scopes);
        let fetcher = self
            .state
            .borrow_mut()
            .pending_fetchers
            .remove(&request_parameters);
        // CHECK(iter != pending_fetchers_.end()).
        let Some(fetcher) = fetcher else {
            panic!("OnFetchComplete: no pending fetch for these parameters");
        };
        let waiting_requests = fetcher.borrow_mut().take_waiting_requests();
        drop(fetcher);
        self.process_on_fetch_complete(&request_parameters, response, waiting_requests);
    }

    /// `ProcessOnFetchComplete`: caches the token, and informs the observers,
    /// the delegate and the waiting requests, in that order.
    fn process_on_fetch_complete(
        &self,
        request_parameters: &RequestParameters,
        response: Result<TokenResponse, GoogleServiceAuthError>,
        waiting_requests: Vec<WeakRequest>,
    ) {
        let (error, token_response) = match response {
            Ok(token_response) => {
                self.state
                    .borrow_mut()
                    .token_cache
                    .insert(request_parameters.clone(), token_response.clone());
                (GoogleServiceAuthError::auth_error_none(), token_response)
            }
            Err(error) => (error, TokenResponse::default()),
        };
        let consumer_ids: Vec<String> = waiting_requests
            .iter()
            .filter_map(Weak::upgrade)
            .map(|data| RequestImpl(data).get_consumer_id())
            .collect();
        self.delegate
            .on_access_token_fetched(&request_parameters.account_id, &error);
        let entry_expiration = self
            .get_cached_token_response(request_parameters)
            .map_or(Time::default(), |entry| entry.expiration_time);
        for consumer_id in &consumer_ids {
            for observer in self.observers() {
                observer.on_fetch_access_token_complete(
                    &request_parameters.account_id,
                    consumer_id,
                    &request_parameters.scopes,
                    &error,
                    entry_expiration,
                );
            }
        }
        for request in waiting_requests {
            if let Some(data) = request.upgrade() {
                RequestImpl(data).inform_consumer(&error, &token_response);
            }
        }
    }
}

impl Drop for ManagerInner {
    /// `~OAuth2AccessTokenManager`: cancels all requests.
    fn drop(&mut self) {
        self.cancel_all_requests(&GoogleServiceAuthError::create_request_canceled());
    }
}

#[cfg(test)]
impl OAuth2AccessTokenManager {
    /// `token_cache()`: a copy of the cache, for the tests.
    pub(crate) fn token_cache(&self) -> TokenCache {
        self.inner.state.borrow().token_cache.clone()
    }
}
