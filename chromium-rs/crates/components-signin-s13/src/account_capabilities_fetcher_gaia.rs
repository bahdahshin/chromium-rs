// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_capabilities_fetcher_gaia.{h,cc}`.
//!
//! The fetcher gets an access token for the account capabilities scope from
//! the token service, then calls the account capabilities API with
//! [`GaiaOAuthClient`]. It records the fetch result and its duration in the
//! histograms `Signin.AccountCapabilities.{Foreground,Background}.*`.
//!
//! The C++ class is a subclass of `AccountCapabilitiesFetcher` and also a
//! consumer of the token service and a delegate of the OAuth client. Here the
//! fetcher is a handle, [`AccountCapabilitiesFetcherGaia`], over shared state.
//! The token consumer and the delegate hold only weak references to that
//! state, so the pending requests do not keep the fetcher alive. Dropping the
//! handle cancels the token request and the OAuth client, as the C++
//! destructor does.
//!
//! Differences from the C++:
//! - The `SharedURLLoaderFactory` is a [`GaiaOAuthEnvironment`]. It gives the
//!   URLs, the clock and the network, and the OAuth client uses it.
//! - `ProfileOAuth2TokenService` is the trait [`ProfileOAuth2TokenServiceForGaia`].
//! - The histograms are a [`Histograms`] handle, not the global recorder.
//! - No callback runs while the state is borrowed. A callback may drop the
//!   fetcher. Then the fetch stops after the callback, as the C++
//!   `MaybeDestroySelf` does, and the completion callback does not run.
//! - The C++ DCHECK that compares request pointers compares the account IDs.
//! - Logging (VLOG) and trace events are not ported.
//! - The Android fetcher is not part of this file.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use chromium_base::value::Dict;
use components_optimization_guide_s9::gaia_oauth_client::{
    Delegate as GaiaDelegate, GaiaOAuthClient, GaiaOAuthEnvironment,
};
use components_signin_s10::account_capabilities::AccountCapabilities;
use components_signin_s10::account_info_util::account_capabilities_from_server_response;
use components_signin_s5::account_info::CoreAccountInfo;
use components_url_formatter_s2::account_capabilities::supported_account_capability_names;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_constants::ACCOUNT_CAPABILITIES_OAUTH2_SCOPE;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use google_apis_gaia_s2::oauth2_access_token_manager::{
    AccessTokenConsumer, AccessTokenRequest, ScopeSet,
};
use google_apis_youtube_music_s1::oauth2_access_token_consumer::TokenResponse;

use crate::account_capabilities_fetcher::{
    FetchPriority, OnAllFetchesCompleteCallback, OnSomeCapabilitiesFetchedCallback,
};

/// `AccountCapabilitiesFetcherGaia::kAccountCapabilitiesFetcherHistogramBaseName`.
const HISTOGRAM_BASE_NAME: &str = "Signin.AccountCapabilities";

/// The number of retries of the account capabilities request (`kMaxRetries`).
const MAX_RETRIES: i32 = 3;

/// The ID of the token consumer (`OAuth2AccessTokenManager::Consumer`).
const CONSUMER_ID: &str = "account_capabilities_fetcher";

/// `AccountCapabilitiesFetcherGaia::FetchResult`. These values are persisted to
/// logs. Entries should not be renumbered and numeric values should never be
/// reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchResult {
    /// All capabilities were fetched and are known.
    Success = 0,
    /// The access token could not be obtained.
    GetTokenFailure = 1,
    /// The response could not be parsed.
    ParseResponseFailure = 2,
    /// The server returned an OAuth error.
    OAuthError = 3,
    /// A network error occurred.
    NetworkError = 4,
    /// The fetch was cancelled, by destroying the fetcher.
    Cancelled = 5,
    /// Some capabilities were not known.
    PartialSuccess = 6,
}

impl FetchResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: FetchResult = FetchResult::PartialSuccess;

    /// `ToUmaToken(FetchResult)`: the name of the result in the histogram names.
    fn uma_token(self) -> &'static str {
        match self {
            FetchResult::Success | FetchResult::PartialSuccess => "Success",
            _ => "Failure",
        }
    }
}

/// `ToUmaToken(FetchPriority)`.
fn priority_uma_token(priority: FetchPriority) -> &'static str {
    match priority {
        FetchPriority::Foreground => "Foreground",
        FetchPriority::Background => "Background",
    }
}

/// The part of `ProfileOAuth2TokenService` that the fetcher uses.
pub trait ProfileOAuth2TokenServiceForGaia {
    /// `StartRequest(account_id, scopes, consumer)`. The request is cancelled
    /// when the returned value is dropped, as in C++.
    fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: Rc<dyn AccessTokenConsumer>,
    ) -> Box<dyn AccessTokenRequest>;
}

/// The state of one fetch. Shared by the handle, the token consumer and the
/// OAuth client's delegate.
struct State {
    account_info: CoreAccountInfo,
    fetch_priority: FetchPriority,
    token_service: Rc<dyn ProfileOAuth2TokenServiceForGaia>,
    env: Rc<dyn GaiaOAuthEnvironment>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// `None` only while the callback runs, since it is taken out of the state.
    on_some_capabilities_fetched_callback: Option<OnSomeCapabilitiesFetchedCallback>,
    /// `None` after the completion callback ran.
    on_all_fetches_complete_callback: Option<OnAllFetchesCompleteCallback>,
    /// `login_token_request_`.
    login_token_request: Option<Box<dyn AccessTokenRequest>>,
    /// `gaia_oauth_client_`.
    gaia_oauth_client: Option<Rc<GaiaOAuthClient>>,
    /// Keeps the delegate of `gaia_oauth_client_` alive: the client holds it
    /// weakly.
    gaia_delegate: Option<Rc<dyn GaiaDelegate>>,
    /// `fetch_start_time_`. `None` is the null time of the C++ default.
    fetch_start_time: Option<chromium_base::time::TimeTicks>,
    /// `fetch_histograms_recorded_`.
    fetch_histograms_recorded: bool,
}

impl State {
    /// `RecordFetchResultAndDuration(result)`: records the histograms only once.
    fn record_fetch_result_and_duration(&mut self, result: FetchResult) {
        if self.fetch_histograms_recorded {
            return;
        }
        self.fetch_histograms_recorded = true;

        let priority = priority_uma_token(self.fetch_priority);
        self.histograms.record(
            &format!("{HISTOGRAM_BASE_NAME}.{priority}.FetchResult"),
            result as i64,
        );

        let Some(start) = self.fetch_start_time else {
            // Cannot record the duration of a fetch that has not started.
            debug_assert_eq!(result, FetchResult::Cancelled);
            return;
        };
        let duration = self.clock.now_ticks() - start;
        self.histograms.record(
            &format!(
                "{HISTOGRAM_BASE_NAME}.{priority}.FetchDuration.{}",
                result.uma_token()
            ),
            duration.in_millis(),
        );
    }
}

type Shared = Rc<RefCell<State>>;

/// The token consumer of one fetch (`OAuth2AccessTokenManager::Consumer`). It
/// holds the state weakly.
struct TokenConsumer {
    shared: Weak<RefCell<State>>,
    alive: Weak<()>,
}

impl AccessTokenConsumer for TokenConsumer {
    fn id(&self) -> String {
        CONSUMER_ID.to_owned()
    }

    fn on_get_token_success(
        &self,
        request: &dyn AccessTokenRequest,
        token_response: &TokenResponse,
    ) {
        if let Some(shared) = self.shared.upgrade() {
            on_get_token_success(&shared, &self.alive, request, token_response);
        }
    }

    fn on_get_token_failure(
        &self,
        request: &dyn AccessTokenRequest,
        _error: &GoogleServiceAuthError,
    ) {
        if let Some(shared) = self.shared.upgrade() {
            on_get_token_failure(&shared, request);
        }
    }
}

/// The delegate of the OAuth client of one fetch (`GaiaOAuthClient::Delegate`).
/// It holds the state weakly.
struct ResponseDelegate {
    shared: Weak<RefCell<State>>,
    alive: Weak<()>,
}

impl GaiaDelegate for ResponseDelegate {
    fn on_get_account_capabilities_response(&self, account_capabilities: &Dict) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let parsed = account_capabilities_from_server_response(account_capabilities);
        let result = match &parsed {
            None => FetchResult::ParseResponseFailure,
            Some(capabilities) if !capabilities.are_all_capabilities_known() => {
                FetchResult::PartialSuccess
            }
            Some(_) => FetchResult::Success,
        };
        shared.borrow_mut().record_fetch_result_and_duration(result);
        update_and_complete_fetch(&shared, &self.alive, parsed.as_ref());
    }

    fn on_oauth_error(&self) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        shared
            .borrow_mut()
            .record_fetch_result_and_duration(FetchResult::OAuthError);
        complete_fetch(&shared);
    }

    fn on_network_error(&self, _response_code: i32) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        shared
            .borrow_mut()
            .record_fetch_result_and_duration(FetchResult::NetworkError);
        complete_fetch(&shared);
    }
}

/// `OnGetTokenSuccess`: starts the account capabilities request with the token.
fn on_get_token_success(
    shared: &Shared,
    alive: &Weak<()>,
    request: &dyn AccessTokenRequest,
    token_response: &TokenResponse,
) {
    let (env, account_id) = {
        let state = shared.borrow();
        (Rc::clone(&state.env), state.account_info.account_id.clone())
    };
    debug_assert_eq!(request.get_account_id(), account_id);
    // `login_token_request_.reset()`. The request is dropped at the end.
    let finished_request = shared.borrow_mut().login_token_request.take();

    let client = Rc::new(GaiaOAuthClient::new(env));
    let delegate: Rc<dyn GaiaDelegate> = Rc::new(ResponseDelegate {
        shared: Rc::downgrade(shared),
        alive: alive.clone(),
    });
    {
        let mut state = shared.borrow_mut();
        state.gaia_oauth_client = Some(Rc::clone(&client));
        state.gaia_delegate = Some(Rc::clone(&delegate));
    }
    client.get_account_capabilities(
        &token_response.access_token,
        &supported_account_capability_names(),
        MAX_RETRIES,
        Rc::downgrade(&delegate),
    );
    drop(finished_request);
}

/// `OnGetTokenFailure`: records the failure and completes the fetch.
fn on_get_token_failure(shared: &Shared, request: &dyn AccessTokenRequest) {
    debug_assert_eq!(
        request.get_account_id(),
        shared.borrow().account_info.account_id
    );
    let finished_request = shared.borrow_mut().login_token_request.take();
    shared
        .borrow_mut()
        .record_fetch_result_and_duration(FetchResult::GetTokenFailure);
    complete_fetch(shared);
    drop(finished_request);
}

/// `UpdateAndCompleteFetchAndMaybeDestroySelf`. Calls the some-capabilities
/// callback when there are capabilities. Completes the fetch only if the
/// callback did not destroy the fetcher.
fn update_and_complete_fetch(
    shared: &Shared,
    alive: &Weak<()>,
    capabilities: Option<&AccountCapabilities>,
) {
    if let Some(capabilities) = capabilities {
        if !update_fetched_capabilities(shared, alive, capabilities) {
            return;
        }
    }
    complete_fetch(shared);
}

/// `UpdateFetchedCapabilities`. Returns `false` if the callback destroyed the
/// fetcher.
///
/// # Panics
///
/// Panics if the callback is not there, as the C++ `CHECK` does.
fn update_fetched_capabilities(
    shared: &Shared,
    alive: &Weak<()>,
    capabilities: &AccountCapabilities,
) -> bool {
    let (account_id, callback) = {
        let mut state = shared.borrow_mut();
        (
            state.account_info.account_id.clone(),
            state.on_some_capabilities_fetched_callback.take(),
        )
    };
    assert!(
        callback.is_some(),
        "the some-capabilities callback is missing"
    );
    let Some(mut callback) = callback else {
        return false;
    };
    callback(&account_id, capabilities);
    if alive.upgrade().is_none() {
        return false;
    }
    shared.borrow_mut().on_some_capabilities_fetched_callback = Some(callback);
    true
}

/// `CompleteFetchAndMaybeDestroySelf`: calls the completion callback, once.
///
/// # Panics
///
/// Panics if the completion callback already ran, as the C++ `CHECK` does.
fn complete_fetch(shared: &Shared) {
    let (account_id, callback) = {
        let mut state = shared.borrow_mut();
        (
            state.account_info.account_id.clone(),
            state.on_all_fetches_complete_callback.take(),
        )
    };
    assert!(
        callback.is_some(),
        "CompleteFetchAndMaybeDestroySelf was called after the fetch completed"
    );
    if let Some(callback) = callback {
        callback(&account_id);
    }
}

/// `AccountCapabilitiesFetcherGaia`: fetches the account capabilities of one
/// account with the token service and the Gaia OAuth client. It is started
/// once with [`start`](Self::start). Dropping it cancels the fetch.
pub struct AccountCapabilitiesFetcherGaia {
    shared: Shared,
    /// Alive while this handle is. The callbacks check it after they run a
    /// user callback, which may drop the handle.
    alive: Rc<()>,
    /// `started_`: ensures that `start` is not called twice.
    started: bool,
}

impl AccountCapabilitiesFetcherGaia {
    /// The constructor of `AccountCapabilitiesFetcherGaia`. The environment
    /// replaces the URL loader factory.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        token_service: Rc<dyn ProfileOAuth2TokenServiceForGaia>,
        env: Rc<dyn GaiaOAuthEnvironment>,
        account_info: &CoreAccountInfo,
        fetch_priority: FetchPriority,
        on_some_capabilities_fetched_callback: OnSomeCapabilitiesFetchedCallback,
        on_all_fetches_complete_callback: OnAllFetchesCompleteCallback,
        histograms: Histograms,
    ) -> Self {
        let clock = env.clock();
        let state = State {
            account_info: account_info.clone(),
            fetch_priority,
            token_service,
            env,
            clock,
            histograms,
            on_some_capabilities_fetched_callback: Some(on_some_capabilities_fetched_callback),
            on_all_fetches_complete_callback: Some(on_all_fetches_complete_callback),
            login_token_request: None,
            gaia_oauth_client: None,
            gaia_delegate: None,
            fetch_start_time: None,
            fetch_histograms_recorded: false,
        };
        Self {
            shared: Rc::new(RefCell::new(state)),
            alive: Rc::new(()),
            started: false,
        }
    }

    /// `account_info()`.
    pub fn account_info(&self) -> CoreAccountInfo {
        self.shared.borrow().account_info.clone()
    }

    /// `account_id()`.
    pub fn account_id(&self) -> CoreAccountId {
        self.shared.borrow().account_info.account_id.clone()
    }

    /// `fetch_priority()`.
    pub fn fetch_priority(&self) -> FetchPriority {
        self.shared.borrow().fetch_priority
    }

    /// `Start()`: starts the fetch. Must be called no more than once.
    pub fn start(&mut self) {
        debug_assert!(!self.started, "Start() was called twice");
        self.started = true;

        // `StartImpl()`.
        let (token_service, account_id) = {
            let mut state = self.shared.borrow_mut();
            let now = state.clock.now_ticks();
            state.fetch_start_time = Some(now);
            (
                Rc::clone(&state.token_service),
                state.account_info.account_id.clone(),
            )
        };
        let mut scopes = ScopeSet::new();
        scopes.insert(ACCOUNT_CAPABILITIES_OAUTH2_SCOPE.to_owned());
        let consumer: Rc<dyn AccessTokenConsumer> = Rc::new(TokenConsumer {
            shared: Rc::downgrade(&self.shared),
            alive: Rc::downgrade(&self.alive),
        });
        let request = token_service.start_request(&account_id, &scopes, consumer);
        self.shared.borrow_mut().login_token_request = Some(request);
    }
}

impl Drop for AccountCapabilitiesFetcherGaia {
    /// The C++ destructor: records the fetch as cancelled, then drops the token
    /// request and the OAuth client. Nothing is borrowed while they are dropped.
    fn drop(&mut self) {
        let (login_token_request, gaia_oauth_client, gaia_delegate) = {
            let mut state = self.shared.borrow_mut();
            state.record_fetch_result_and_duration(FetchResult::Cancelled);
            (
                state.login_token_request.take(),
                state.gaia_oauth_client.take(),
                state.gaia_delegate.take(),
            )
        };
        drop(login_token_request);
        drop(gaia_oauth_client);
        drop(gaia_delegate);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::{Rc, Weak};

    use chromium_base::metrics::Histograms;
    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
    use components_optimization_guide_s9::gaia_oauth_client::{
        GaiaOAuthEnvironment, OAuthRequest, OAuthResponse, OAuthUrls,
    };
    use components_signin_s1::account_capabilities_constants::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME;
    use components_signin_s10::account_capabilities::AccountCapabilities;
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_url_formatter_s2::account_capabilities::supported_account_capability_names;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_constants::ACCOUNT_CAPABILITIES_OAUTH2_SCOPE;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use google_apis_gaia_s1::google_service_auth_error::{
        GoogleServiceAuthError, InvalidGaiaCredentialsReason,
    };
    use google_apis_gaia_s2::oauth2_access_token_manager::{
        AccessTokenConsumer, AccessTokenRequest, ScopeSet,
    };
    use google_apis_youtube_music_s1::oauth2_access_token_consumer::{
        TokenResponse, TokenResponseBuilder,
    };
    use url_parse_s1::gurl;

    use super::*;
    use crate::account_capabilities_fetcher::{
        FetchPriority, OnAllFetchesCompleteCallback, OnSomeCapabilitiesFetchedCallback,
    };

    /// The batch URL of the account capabilities API: the default
    /// `accountcapabilities-pa.googleapis.com` origin of `gaia_urls.cc` with
    /// the suffix `v1/accountcapabilities:batchGet`.
    const BATCH_URL: &str =
        "https://accountcapabilities-pa.googleapis.com/v1/accountcapabilities:batchGet";

    const FOREGROUND_RESULT: &str = "Signin.AccountCapabilities.Foreground.FetchResult";
    const FOREGROUND_DURATION_SUCCESS: &str =
        "Signin.AccountCapabilities.Foreground.FetchDuration.Success";
    const FOREGROUND_DURATION_FAILURE: &str =
        "Signin.AccountCapabilities.Foreground.FetchDuration.Failure";
    const BACKGROUND_RESULT: &str = "Signin.AccountCapabilities.Background.FetchResult";
    const BACKGROUND_DURATION_SUCCESS: &str =
        "Signin.AccountCapabilities.Background.FetchDuration.Success";

    /// The account of `GetTestAccountInfoByEmail`. The gaia ID is a fixture
    /// value: the C++ test helper derives it from the e-mail address.
    fn test_account_info(email: &str) -> CoreAccountInfo {
        let gaia = GaiaId::new(format!("gaia-id-{email}"));
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia),
            gaia,
            email: email.to_owned(),
            is_under_advanced_protection: false,
        }
    }

    /// The `AccountCapabilitiesTestMutator` of the C++ test, with every
    /// supported capability set to `value`.
    fn all_supported(value: bool) -> AccountCapabilities {
        let map: BTreeMap<String, bool> = supported_account_capability_names()
            .into_iter()
            .map(|name| (name.to_owned(), value))
            .collect();
        AccountCapabilities::from(map)
    }

    /// The JSON body of the API, with the given capabilities. It is the body of
    /// `GenerateValidAccountCapabilitiesResponse`.
    fn response_body(names: &[&str], value: bool) -> String {
        let entries: Vec<String> = names
            .iter()
            .map(|name| format!(r#"{{"name": "{name}", "booleanValue": {value}}}"#))
            .collect();
        format!(r#"{{"accountCapabilities": [{}]}}"#, entries.join(","))
    }

    /// The environment of the OAuth client. It keeps the requests that the
    /// client sends, until the test answers them.
    /// A request that the fake environment has not answered yet.
    type PendingOAuthRequest = (OAuthRequest, Box<dyn FnOnce(OAuthResponse)>);

    struct FakeEnv {
        urls: OAuthUrls,
        clock: TestClock,
        pending: RefCell<Vec<PendingOAuthRequest>>,
        delayed_tasks: RefCell<usize>,
    }

    impl FakeEnv {
        fn new() -> Self {
            Self {
                urls: OAuthUrls {
                    account_capabilities_batch_get_url: gurl(BATCH_URL),
                    ..Default::default()
                },
                clock: TestClock::default(),
                pending: RefCell::new(Vec::new()),
                delayed_tasks: RefCell::new(0),
            }
        }

        /// Whether a request to `url` waits for an answer.
        fn is_pending(&self, url: &str) -> bool {
            let url = gurl(url);
            self.pending
                .borrow()
                .iter()
                .any(|(request, _)| request.url == url)
        }

        /// Answers the pending requests to `url`, as
        /// `SimulateResponseForPendingRequest` does, until none is left. Each
        /// request is checked with `verify` first. The answer is taken out of the
        /// list before it is given, so that a new request can be sent from it.
        fn respond_to_all(
            &self,
            url: &str,
            response_code: i32,
            body: &str,
            verify: impl Fn(&OAuthRequest),
        ) {
            let url = gurl(url);
            loop {
                let index = self
                    .pending
                    .borrow()
                    .iter()
                    .position(|(request, _)| request.url == url);
                let Some(index) = index else {
                    break;
                };
                let (request, on_complete) = self.pending.borrow_mut().remove(index);
                verify(&request);
                on_complete(OAuthResponse {
                    response_code,
                    body: Some(body.as_bytes().to_vec()),
                });
            }
        }
    }

    impl GaiaOAuthEnvironment for FakeEnv {
        fn urls(&self) -> &OAuthUrls {
            &self.urls
        }

        fn clock(&self) -> Rc<dyn Clock> {
            Rc::new(self.clock.clone())
        }

        /// The tests never retry, so a posted task is counted and not run.
        fn post_delayed_task(&self, _delay: TimeDelta, _task: Box<dyn FnOnce()>) {
            *self.delayed_tasks.borrow_mut() += 1;
        }

        fn send(&self, request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>) {
            self.pending.borrow_mut().push((request, on_complete));
        }
    }

    /// A token request. It is cancelled when it is dropped, since the service
    /// holds only a weak reference to it.
    struct PendingToken {
        account_id: CoreAccountId,
        consumer: Rc<dyn AccessTokenConsumer>,
    }

    struct FakeTokenRequest(Rc<PendingToken>);

    impl AccessTokenRequest for FakeTokenRequest {
        fn get_account_id(&self) -> CoreAccountId {
            self.0.account_id.clone()
        }
    }

    /// The token service. It has only the accounts that were added, and it
    /// checks the scope of each request.
    #[derive(Default)]
    struct FakeTokenService {
        accounts: RefCell<BTreeSet<CoreAccountId>>,
        pending: RefCell<Vec<Weak<PendingToken>>>,
    }

    impl FakeTokenService {
        fn add_account(&self, account_id: &CoreAccountId) {
            self.accounts.borrow_mut().insert(account_id.clone());
        }

        /// Takes out the live requests of `account_id`.
        fn take_pending(&self, account_id: &CoreAccountId) -> Vec<Rc<PendingToken>> {
            let mut pending = self.pending.borrow_mut();
            let mut taken = Vec::new();
            let mut kept = Vec::new();
            for weak in pending.drain(..) {
                let Some(token) = weak.upgrade() else {
                    continue;
                };
                if token.account_id == *account_id {
                    taken.push(token);
                } else {
                    kept.push(weak);
                }
            }
            *pending = kept;
            taken
        }

        /// `IssueAllTokensForAccount`.
        fn issue_all_tokens_for_account(&self, account_id: &CoreAccountId, token: &TokenResponse) {
            for pending in self.take_pending(account_id) {
                let consumer = Rc::clone(&pending.consumer);
                consumer.on_get_token_success(&FakeTokenRequest(Rc::clone(&pending)), token);
            }
        }

        /// `IssueErrorForAllPendingRequestsForAccount`.
        fn issue_error_for_all_pending_requests_for_account(
            &self,
            account_id: &CoreAccountId,
            error: &GoogleServiceAuthError,
        ) {
            for pending in self.take_pending(account_id) {
                let consumer = Rc::clone(&pending.consumer);
                consumer.on_get_token_failure(&FakeTokenRequest(Rc::clone(&pending)), error);
            }
        }
    }

    impl ProfileOAuth2TokenServiceForGaia for FakeTokenService {
        fn start_request(
            &self,
            account_id: &CoreAccountId,
            scopes: &ScopeSet,
            consumer: Rc<dyn AccessTokenConsumer>,
        ) -> Box<dyn AccessTokenRequest> {
            assert!(
                self.accounts.borrow().contains(account_id),
                "the account has no refresh token"
            );
            let expected_scopes: ScopeSet =
                BTreeSet::from([ACCOUNT_CAPABILITIES_OAUTH2_SCOPE.to_owned()]);
            assert_eq!(*scopes, expected_scopes);
            let pending = Rc::new(PendingToken {
                account_id: account_id.clone(),
                consumer,
            });
            self.pending.borrow_mut().push(Rc::downgrade(&pending));
            Box::new(FakeTokenRequest(pending))
        }
    }

    /// One callback call of the test.
    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        Some(CoreAccountId, AccountCapabilities),
        All(CoreAccountId),
    }

    type Events = Rc<RefCell<Vec<Event>>>;

    /// The two callbacks, which record their calls in `events`.
    fn callbacks(
        events: &Events,
    ) -> (
        OnSomeCapabilitiesFetchedCallback,
        OnAllFetchesCompleteCallback,
    ) {
        let some_events = Rc::clone(events);
        let all_events = Rc::clone(events);
        (
            Box::new(
                move |id: &CoreAccountId, capabilities: &AccountCapabilities| {
                    some_events
                        .borrow_mut()
                        .push(Event::Some(id.clone(), capabilities.clone()));
                },
            ),
            Box::new(move |id: &CoreAccountId| {
                all_events.borrow_mut().push(Event::All(id.clone()));
            }),
        )
    }

    /// The test fixture: the account, the fakes and the histograms.
    struct Fixture {
        account_info: CoreAccountInfo,
        token_service: Rc<FakeTokenService>,
        env: Rc<FakeEnv>,
        histograms: Histograms,
    }

    impl Fixture {
        /// `SetUp()`: the account has a refresh token.
        fn new() -> Self {
            let account_info = test_account_info("test@gmail.com");
            let token_service = Rc::new(FakeTokenService::default());
            token_service.add_account(&account_info.account_id);
            Self {
                account_info,
                token_service,
                env: Rc::new(FakeEnv::new()),
                histograms: Histograms::default(),
            }
        }

        fn create_fetcher(
            &self,
            on_some: OnSomeCapabilitiesFetchedCallback,
            on_all: OnAllFetchesCompleteCallback,
            priority: FetchPriority,
        ) -> AccountCapabilitiesFetcherGaia {
            AccountCapabilitiesFetcherGaia::new(
                Rc::clone(&self.token_service) as Rc<dyn ProfileOAuth2TokenServiceForGaia>,
                Rc::clone(&self.env) as Rc<dyn GaiaOAuthEnvironment>,
                &self.account_info,
                priority,
                on_some,
                on_all,
                self.histograms.clone(),
            )
        }

        /// `IssueAccessToken`, then the response with every capability set to `value`.
        fn return_success(&self, value: bool) {
            self.issue_access_token();
            self.return_results(
                200,
                &response_body(&supported_account_capability_names(), value),
            );
        }

        /// The response with the named capabilities only.
        fn return_partial_success(&self, names: &[&str], value: bool) {
            self.issue_access_token();
            self.return_results(200, &response_body(names, value));
        }

        /// The response with HTTP 400 and no body.
        fn return_failure(&self) {
            self.issue_access_token();
            self.return_results(400, "");
        }

        fn simulate_issue_access_token_persistent_error(&self) {
            self.token_service
                .issue_error_for_all_pending_requests_for_account(
                    &self.account_info.account_id,
                    &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                        InvalidGaiaCredentialsReason::Unknown,
                    ),
                );
        }

        fn issue_access_token(&self) {
            let mut builder = TokenResponseBuilder::new();
            builder
                .with_access_token(&format!("access_token-{}", self.account_info.account_id))
                .with_expiration_time(&Time::MAX);
            let token = builder.build();
            self.token_service
                .issue_all_tokens_for_account(&self.account_info.account_id, &token);
        }

        /// `ReturnFetchResults`: the request is checked, then answered, for
        /// every pending request to the batch URL.
        fn return_results(&self, response_code: i32, body: &str) {
            assert!(self.env.is_pending(BATCH_URL));
            self.env.respond_to_all(
                BATCH_URL,
                response_code,
                body,
                verify_account_capabilities_request,
            );
        }
    }

    /// `VerifyAccountCapabilitiesRequest`: the URL, the method, the override
    /// header and the names in the body.
    fn verify_account_capabilities_request(request: &OAuthRequest) {
        assert_eq!(request.url, gurl(BATCH_URL));
        assert_eq!(request.method, "POST");
        let override_header = request
            .headers
            .iter()
            .find(|(name, _)| *name == "X-HTTP-Method-Override")
            .map(|(_, value)| value.as_str());
        assert_eq!(override_header, Some("GET"));

        // The body looks like "names=Name1&names=Name2".
        let body = request.post_body.clone().unwrap_or_default();
        let names: Vec<&str> = body
            .split('&')
            .map(|part| {
                part.strip_prefix("names=")
                    .unwrap_or_else(|| panic!("`{part}` does not start with names="))
            })
            .collect();
        assert_eq!(names, supported_account_capability_names());
    }

    /// A copy of the callback calls, in the order they happened.
    fn event_list(events: &Events) -> Vec<Event> {
        events.borrow().clone()
    }

    #[test]
    fn success_true() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        fetcher.start();
        fixture.return_success(true);

        assert_eq!(
            event_list(&events),
            vec![
                Event::Some(fixture.account_info.account_id.clone(), all_supported(true)),
                Event::All(fixture.account_info.account_id.clone()),
            ]
        );
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 1);
        assert_eq!(
            fixture
                .histograms
                .total("Signin.AccountCapabilities.Foreground.FetchDuration.Failure"),
            0
        );
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::Success as i64]
        );
    }

    #[test]
    fn success_true_background() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Background);

        fetcher.start();
        fixture.return_success(true);

        assert_eq!(
            event_list(&events),
            vec![
                Event::Some(fixture.account_info.account_id.clone(), all_supported(true)),
                Event::All(fixture.account_info.account_id.clone()),
            ]
        );
        assert_eq!(fixture.histograms.total(BACKGROUND_DURATION_SUCCESS), 1);
        assert_eq!(
            fixture.histograms.samples(BACKGROUND_RESULT),
            vec![FetchResult::Success as i64]
        );
    }

    #[test]
    fn success_false() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        fetcher.start();
        fixture.return_success(false);

        assert_eq!(
            event_list(&events),
            vec![
                Event::Some(
                    fixture.account_info.account_id.clone(),
                    all_supported(false)
                ),
                Event::All(fixture.account_info.account_id.clone()),
            ]
        );
    }

    #[test]
    fn partial_success() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        // Only the family member capability is set, as `set_can_fetch_family_member_info`.
        let expected = AccountCapabilities::from(BTreeMap::from([(
            CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME.to_owned(),
            true,
        )]));

        fetcher.start();
        fixture.return_partial_success(&[CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME], true);

        assert_eq!(
            event_list(&events),
            vec![
                Event::Some(fixture.account_info.account_id.clone(), expected),
                Event::All(fixture.account_info.account_id.clone()),
            ]
        );
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 1);
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::PartialSuccess as i64]
        );
    }

    #[test]
    fn fetch_failure() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        fetcher.start();
        fixture.return_failure();

        // No capabilities are reported, only the completion.
        assert_eq!(
            event_list(&events),
            vec![Event::All(fixture.account_info.account_id.clone())]
        );
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 0);
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_FAILURE), 1);
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::OAuthError as i64]
        );
    }

    #[test]
    fn token_failure() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        fetcher.start();
        fixture.simulate_issue_access_token_persistent_error();

        assert_eq!(
            event_list(&events),
            vec![Event::All(fixture.account_info.account_id.clone())]
        );
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 0);
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_FAILURE), 1);
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::GetTokenFailure as i64]
        );
        // The request was not sent, since there is no token.
        assert!(!fixture.env.is_pending(BATCH_URL));
    }

    #[test]
    fn cancelled() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let (on_some, on_all) = callbacks(&events);
        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);

        fetcher.start();
        drop(fetcher);

        assert_eq!(event_list(&events), Vec::new());
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 0);
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_FAILURE), 1);
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::Cancelled as i64]
        );
    }

    #[test]
    fn destroyed_in_some_capabilities_fetched_callback() {
        let fixture = Fixture::new();
        let events: Events = Rc::default();
        let holder: Rc<RefCell<Option<AccountCapabilitiesFetcherGaia>>> = Rc::default();

        let some_events = Rc::clone(&events);
        let some_holder = Rc::clone(&holder);
        let all_events = Rc::clone(&events);
        let on_some: OnSomeCapabilitiesFetchedCallback = Box::new(
            move |id: &CoreAccountId, capabilities: &AccountCapabilities| {
                some_events
                    .borrow_mut()
                    .push(Event::Some(id.clone(), capabilities.clone()));
                // Destroys the fetcher while it calls back.
                let fetcher = some_holder.borrow_mut().take();
                drop(fetcher);
            },
        );
        let on_all: OnAllFetchesCompleteCallback = Box::new(move |id: &CoreAccountId| {
            all_events.borrow_mut().push(Event::All(id.clone()));
        });

        let mut fetcher = fixture.create_fetcher(on_some, on_all, FetchPriority::Foreground);
        fetcher.start();
        *holder.borrow_mut() = Some(fetcher);
        fixture.return_success(true);

        // The completion callback does not run after the fetcher is destroyed.
        assert_eq!(
            event_list(&events),
            vec![Event::Some(
                fixture.account_info.account_id.clone(),
                all_supported(true)
            )]
        );
        assert!(holder.borrow().is_none());
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_SUCCESS), 1);
        assert_eq!(fixture.histograms.total(FOREGROUND_DURATION_FAILURE), 0);
        assert_eq!(
            fixture.histograms.samples(FOREGROUND_RESULT),
            vec![FetchResult::Success as i64]
        );
    }
}
