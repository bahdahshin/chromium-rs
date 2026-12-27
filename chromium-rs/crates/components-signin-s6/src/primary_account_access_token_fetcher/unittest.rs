// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/primary_account_access_token_fetcher_unittest.cc`.
//!
//! The C++ fixture uses `IdentityTestEnvironment`, which is in no slice. This
//! module has a fake identity manager, [`Env`], that implements the calls of
//! [`IdentityManagerForPrimaryFetcher`]. Its helpers do what the helpers of the
//! C++ tests do: `SignIn()`, `SetPrimaryAccount`, `MakeAccountAvailable`,
//! `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken` and the others.
//! The tests use the same expected values as the C++ tests. Accounts are named
//! by email address: where the C++ test derives another account from the
//! primary one (`account_id.ToString() + "2"`), the port uses `me2@gmail.com`
//! and `me3@gmail.com`, which play the same role.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::mem;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s2::signin_metrics;
use components_signin_s5::access_token_fetcher::{
    AccessTokenFetcher, Mode as AccessTokenMode, OAuthConsumer, PrimaryAccountManager,
    ProfileOAuth2TokenService, ScopeSet, Source, TokenResponse,
};
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_constants::CHROME_SYNC_OAUTH2_SCOPE;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use super::*;

/// The consent levels of the `TEST_P` tests: `testing::Values(kSignin, kSync)`.
const CONSENTS: [ConsentLevel; 2] = [ConsentLevel::Signin, ConsentLevel::Sync];

/// The fetcher under test, with the fake identity manager.
type Fetcher = PrimaryAccountAccessTokenFetcher<Env>;

/// `TestTokenCallback`: the calls that the callback got, in order.
type Results = Rc<RefCell<Vec<(GoogleServiceAuthError, AccessTokenInfo)>>>;

/// The primary account of the tests: `"me@gmail.com"`.
fn account_id() -> CoreAccountId {
    CoreAccountId::from_email("me@gmail.com")
}

/// `access_token_info_("access token", base::Time::Now() + base::Hours(1),
/// "id_token")`. The expiration time is compared with the results, as the C++
/// `EXPECT_EQ` does, and the port checks nothing else about it.
fn access_token_info() -> AccessTokenInfo {
    // The C++ fixture reads `base::Time::Now()` once, when it is built. The
    // mock clock of the fixture starts at the same time, and the tests advance
    // their clocks only after this value is taken.
    let now = TestClock::default().now();
    AccessTokenInfo::new(
        "access token".to_owned(),
        now + TimeDelta::from_hours(1),
        "id_token".to_owned(),
    )
}

fn recording_callback(results: &Results) -> TokenCallback {
    let results = Rc::clone(results);
    Box::new(move |error, info| results.borrow_mut().push((error, info)))
}

fn new_results() -> Results {
    Rc::new(RefCell::new(Vec::new()))
}

/// A token request that the fetcher started and the test has not answered.
struct PendingRequest {
    id: u64,
    callback: TokenCallback,
}

/// The access token fetcher that the fake hands to the fetcher. Dropping it
/// cancels the request, as dropping the C++ `AccessTokenFetcher` does.
struct TokenRequest {
    id: u64,
    pending: Rc<RefCell<Vec<PendingRequest>>>,
    start_times: Rc<RefCell<Vec<TimeTicks>>>,
}

impl AccessTokenFetcherHandle for TokenRequest {
    fn set_fetch_start_time(&mut self, fetch_start_time: TimeTicks) {
        self.start_times.borrow_mut().push(fetch_start_time);
    }
}

impl Drop for TokenRequest {
    fn drop(&mut self) {
        // The removed request is dropped outside the borrow.
        let removed: Vec<PendingRequest> = {
            let mut pending = self.pending.borrow_mut();
            let (removed, kept): (Vec<_>, Vec<_>) = mem::take(&mut *pending)
                .into_iter()
                .partition(|request| request.id == self.id);
            *pending = kept;
            removed
        };
        drop(removed);
    }
}

/// The primary account change event of the fake.
struct Event {
    /// Whether the event sets the primary account for the signin consent.
    set_signin: bool,
    /// Whether the event sets the primary account for the sync consent.
    set_sync: bool,
}

impl PrimaryAccountChangeEventView for Event {
    fn is_set_for_consent(&self, consent_level: ConsentLevel) -> bool {
        match consent_level {
            ConsentLevel::Signin => self.set_signin,
            ConsentLevel::Sync => self.set_sync,
        }
    }

    fn current_primary_account_id_is_empty(&self) -> bool {
        false
    }
}

#[derive(Default)]
struct State {
    primary_signin: Option<CoreAccountId>,
    primary_sync: Option<CoreAccountId>,
    refresh_tokens: BTreeSet<CoreAccountId>,
    /// Requests for accounts that have no request in the token service.
    deferred: Vec<PendingRequest>,
    /// Real requests for accounts without a refresh token. The token service
    /// fails them with AccountNotFound, when the test runs its loop.
    real_unauthorized: Vec<u64>,
    next_id: u64,
    /// The fetchers that observe the identity manager.
    fetchers: Vec<Weak<Fetcher>>,
}

/// The real `AccessTokenFetcher` of components-signin-s5 holds `'static`
/// references to its token service and primary account manager. The fixture
/// leaks them, one set per test, since they are small and a test is short.
type RealFetcher = AccessTokenFetcher<'static, RealTokenService, RealPrimaryAccountManager>;

/// The cell that holds a real fetcher. The fixture takes the fetcher out of
/// the cell to answer its request, so that the callbacks run without a borrow.
type RealFetcherCell = Rc<RefCell<Option<RealFetcher>>>;

/// A request of the real fetchers that waits for an answer.
struct RealPending {
    id: u64,
    cell: RealFetcherCell,
}

/// The token service of the real fetchers, the fake of `ProfileOAuth2TokenService`.
/// A request waits until the fixture answers it.
struct RealTokenService {
    state: Rc<RefCell<State>>,
    pending: Rc<RefCell<Vec<RealPending>>>,
    /// The cell of the fetcher that is being created: its request is the next one.
    staging: Rc<RefCell<Option<RealFetcherCell>>>,
    next_id: Rc<Cell<u64>>,
}

/// A request of [`RealTokenService`]. Dropping it removes it from the pending
/// requests, which cancels it, as the C++ request is canceled when it is dropped.
struct RealRequest {
    id: u64,
    pending: Rc<RefCell<Vec<RealPending>>>,
}

impl Drop for RealRequest {
    fn drop(&mut self) {
        // The removed request is dropped outside the borrow.
        let removed = {
            let mut pending = self.pending.borrow_mut();
            pending
                .iter()
                .position(|request| request.id == self.id)
                .map(|index| pending.remove(index))
        };
        drop(removed);
    }
}

impl ProfileOAuth2TokenService for RealTokenService {
    type Request = RealRequest;
    type UrlLoaderFactory = ();

    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        self.state.borrow().refresh_tokens.contains(account_id)
    }

    fn start_request(
        &self,
        account_id: &CoreAccountId,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<RealRequest> {
        let request = self.start()?;
        if !self.state.borrow().refresh_tokens.contains(account_id) {
            self.state.borrow_mut().real_unauthorized.push(request.id);
        }
        Some(request)
    }

    fn start_request_with_context(
        &self,
        _account_id: &CoreAccountId,
        _url_loader_factory: &Rc<()>,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<RealRequest> {
        self.start()
    }
}

impl RealTokenService {
    /// Queues the request of the fetcher that is being created.
    fn start(&self) -> Option<RealRequest> {
        let cell = self.staging.borrow_mut().take()?;
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.pending.borrow_mut().push(RealPending { id, cell });
        Some(RealRequest {
            id,
            pending: Rc::clone(&self.pending),
        })
    }
}

/// `PrimaryAccountManager` of the real fetchers, over the state of the fixture.
struct RealPrimaryAccountManager {
    state: Rc<RefCell<State>>,
}

impl PrimaryAccountManager for RealPrimaryAccountManager {
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        let state = self.state.borrow();
        match consent_level {
            ConsentLevel::Signin => state.primary_signin.is_some(),
            ConsentLevel::Sync => state.primary_sync.is_some(),
        }
    }
}

/// The consumer of the real fetchers: the sync consumer and its scope.
struct RealConsumer {
    name: &'static str,
    scopes: ScopeSet,
}

impl OAuthConsumer for RealConsumer {
    fn get_name(&self) -> &str {
        self.name
    }

    fn get_scopes(&self) -> &ScopeSet {
        &self.scopes
    }
}

/// The parts that the real fetchers use.
struct RealWorld {
    token: &'static RealTokenService,
    primary_account_manager: &'static RealPrimaryAccountManager,
    consumer: &'static RealConsumer,
    features: FeatureList,
}

/// The handle of a real fetcher. Dropping it cancels the fetcher.
struct RealHandle {
    cell: RealFetcherCell,
}

impl AccessTokenFetcherHandle for RealHandle {
    fn set_fetch_start_time(&mut self, fetch_start_time: TimeTicks) {
        if let Some(fetcher) = self.cell.borrow_mut().as_mut() {
            fetcher.set_fetch_start_time(fetch_start_time);
        }
    }
}

impl Drop for RealHandle {
    fn drop(&mut self) {
        // Taken out of the cell first, so that the fetcher is dropped without
        // a borrow of the cell.
        let fetcher = self.cell.borrow_mut().take();
        drop(fetcher);
    }
}

/// The fake identity manager with the helpers of `IdentityTestEnvironment`.
pub struct Env {
    state: Rc<RefCell<State>>,
    /// The real fetchers, when the fixture uses them.
    real: Option<RealWorld>,
    /// The requests of the token service that are waiting for an answer.
    pending: Rc<RefCell<Vec<PendingRequest>>>,
    /// The fetch start times that the fetchers passed to their requests.
    start_times: Rc<RefCell<Vec<TimeTicks>>>,
    clock: TestClock,
}

impl Env {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            state: Rc::new(RefCell::new(State::default())),
            real: None,
            pending: Rc::new(RefCell::new(Vec::new())),
            start_times: Rc::new(RefCell::new(Vec::new())),
            clock: TestClock::default(),
        })
    }

    /// A fixture whose access token fetchers are the real `AccessTokenFetcher`
    /// of components-signin-s5, driven by a fake token service.
    fn new_real() -> Rc<Self> {
        let state = Rc::new(RefCell::new(State::default()));
        let token: &'static RealTokenService = Box::leak(Box::new(RealTokenService {
            state: Rc::clone(&state),
            pending: Rc::new(RefCell::new(Vec::new())),
            staging: Rc::new(RefCell::new(None)),
            next_id: Rc::new(Cell::new(0)),
        }));
        let primary_account_manager: &'static RealPrimaryAccountManager =
            Box::leak(Box::new(RealPrimaryAccountManager {
                state: Rc::clone(&state),
            }));
        let consumer: &'static RealConsumer = Box::leak(Box::new(RealConsumer {
            name: "sync",
            scopes: [CHROME_SYNC_OAUTH2_SCOPE.to_owned()].into_iter().collect(),
        }));
        Rc::new(Self {
            state,
            real: Some(RealWorld {
                token,
                primary_account_manager,
                consumer,
                features: FeatureList::default(),
            }),
            pending: Rc::new(RefCell::new(Vec::new())),
            start_times: Rc::new(RefCell::new(Vec::new())),
            clock: TestClock::default(),
        })
    }

    fn clock(&self) -> TestClock {
        self.clock.clone()
    }

    /// The fetchers that are still alive. They are called without a borrow of
    /// the state, since they call back into this object.
    fn live_fetchers(&self) -> Vec<Rc<Fetcher>> {
        let mut state = self.state.borrow_mut();
        state.fetchers.retain(|fetcher| fetcher.strong_count() > 0);
        state.fetchers.iter().filter_map(Weak::upgrade).collect()
    }

    /// `PrimaryAccountAccessTokenFetcher(kSync, identity_manager, mode, consent)`.
    fn create_fetcher(self: &Rc<Self>, mode: Mode, consent: ConsentLevel) -> Rc<Fetcher> {
        let fetcher = Rc::new(Fetcher::new(
            OAuthConsumerId::Sync,
            Rc::clone(self),
            mode,
            consent,
            Rc::new(self.clock()),
        ));
        self.state
            .borrow_mut()
            .fetchers
            .push(Rc::downgrade(&fetcher));
        fetcher
    }

    /// `PrimaryAccountAccessTokenFetcher(kSync, identity_manager, callback,
    /// mode, consent)`: the constructor that starts the fetcher.
    fn create_fetcher_with_callback(
        self: &Rc<Self>,
        callback: TokenCallback,
        mode: Mode,
        consent: ConsentLevel,
    ) -> Rc<Fetcher> {
        let fetcher = self.create_fetcher(mode, consent);
        fetcher.start(callback);
        fetcher
    }

    /// `SetPrimaryAccount("me@gmail.com", consent)`: sets the primary account
    /// without a refresh token.
    fn set_primary_account(&self, consent: ConsentLevel) {
        {
            let mut state = self.state.borrow_mut();
            state.primary_signin = Some(account_id());
            if consent == ConsentLevel::Sync {
                state.primary_sync = Some(account_id());
            }
        }
        self.notify_primary_set(consent);
    }

    /// `MakePrimaryAccountAvailable("me@gmail.com", consent)`: sets the
    /// primary account, then its refresh token.
    fn make_primary_account_available(&self, consent: ConsentLevel) -> CoreAccountId {
        self.set_primary_account(consent);
        self.set_refresh_token_for_primary_account();
        account_id()
    }

    /// `SignIn()` of the C++ fixture: `MakePrimaryAccountAvailable(kSync)`.
    fn sign_in(&self) -> CoreAccountId {
        self.make_primary_account_available(ConsentLevel::Sync)
    }

    /// `SetRefreshTokenForPrimaryAccount()`.
    fn set_refresh_token_for_primary_account(&self) {
        self.state.borrow_mut().refresh_tokens.insert(account_id());
        self.notify_refresh_token_updated(account_id());
    }

    /// `MakeAccountAvailable(email)` for an account that is not the primary one.
    fn make_account_available(&self, account_id: CoreAccountId) {
        self.state
            .borrow_mut()
            .refresh_tokens
            .insert(account_id.clone());
        self.notify_refresh_token_updated(account_id);
    }

    /// `RemoveRefreshTokenForPrimaryAccount()`: the token service fails the
    /// requests of the account with AccountNotFound.
    fn remove_refresh_token_for_primary_account(&self) {
        self.state.borrow_mut().refresh_tokens.remove(&account_id());
        self.complete_pending_for_account(GoogleServiceAuthError::create_account_not_found());
    }

    /// `ClearPrimaryAccount()`.
    fn clear_primary_account(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.primary_signin = None;
            state.primary_sync = None;
        }
        let event = Event {
            set_signin: false,
            set_sync: false,
        };
        for fetcher in self.live_fetchers() {
            fetcher.on_primary_account_changed(&event);
        }
        self.complete_pending_for_account(GoogleServiceAuthError::create_account_not_found());
    }

    /// Destroys the identity manager: the observers are told, and the
    /// requests are dropped.
    fn shutdown(&self) {
        let fetchers = self.live_fetchers();
        self.state.borrow_mut().fetchers.clear();
        for fetcher in fetchers {
            fetcher.on_identity_manager_shutdown();
        }
        let pending = mem::take(&mut *self.pending.borrow_mut());
        drop(pending);
    }

    /// `IsAccessTokenRequestPending()`.
    fn is_access_token_request_pending(&self) -> bool {
        !self.pending.borrow().is_empty()
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`: answers the
    /// oldest request with the token.
    fn respond_with_token(&self, info: AccessTokenInfo) {
        if self.real.is_some() {
            self.respond_real(Ok(TokenResponse {
                access_token: info.token,
                expiration_time: info.expiration_time,
                id_token: info.id_token,
            }));
            return;
        }
        let request = self.take_oldest_request();
        (request.callback)(GoogleServiceAuthError::auth_error_none(), info);
    }

    /// Answers the oldest real request. The fetcher is taken out of its cell
    /// first, so that its callbacks can start a new fetcher.
    fn respond_real(&self, response: Result<TokenResponse, GoogleServiceAuthError>) {
        let Some(real) = self.real.as_ref() else {
            return;
        };
        let entry = {
            let mut pending = real.token.pending.borrow_mut();
            assert!(!pending.is_empty(), "no access token request is pending");
            pending.remove(0)
        };
        let fetcher = entry.cell.borrow_mut().take();
        drop(entry);
        let Some(mut fetcher) = fetcher else {
            return;
        };
        match response {
            Ok(token_response) => fetcher.on_get_token_success(token_response),
            Err(error) => fetcher.on_get_token_failure(error),
        }
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`: answers the
    /// oldest request with the error.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
        if self.real.is_some() {
            self.respond_real(Err(error));
            return;
        }
        let request = self.take_oldest_request();
        (request.callback)(error, AccessTokenInfo::default());
    }

    fn take_oldest_request(&self) -> PendingRequest {
        let mut pending = self.pending.borrow_mut();
        assert!(!pending.is_empty(), "no access token request is pending");
        pending.remove(0)
    }

    /// Fails the pending requests with `error`. The requests are taken out
    /// before the callbacks run, since a callback may start a new request.
    /// Every pending request is for the primary account, which the tests use.
    fn complete_pending_for_account(&self, error: GoogleServiceAuthError) {
        let requests: Vec<PendingRequest> = mem::take(&mut *self.pending.borrow_mut());
        for request in requests {
            (request.callback)(error.clone(), AccessTokenInfo::default());
        }
    }

    /// Runs the message loop: the requests that were started without an
    /// account fail with AccountNotFound. Without a call to this, they never
    /// run, as in the C++ tests that do not run their loop.
    fn run_loop(&self) {
        if let Some(real) = self.real.as_ref() {
            let ids = mem::take(&mut self.state.borrow_mut().real_unauthorized);
            for id in ids {
                let entry = {
                    let mut pending = real.token.pending.borrow_mut();
                    pending
                        .iter()
                        .position(|request| request.id == id)
                        .map(|index| pending.remove(index))
                };
                let Some(entry) = entry else {
                    continue;
                };
                let fetcher = entry.cell.borrow_mut().take();
                drop(entry);
                if let Some(mut fetcher) = fetcher {
                    fetcher
                        .on_get_token_failure(GoogleServiceAuthError::create_account_not_found());
                }
            }
            return;
        }
        let requests: Vec<PendingRequest> = mem::take(&mut self.state.borrow_mut().deferred);
        for request in requests {
            (request.callback)(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default(),
            );
        }
    }

    fn notify_primary_set(&self, consent: ConsentLevel) {
        let event = Event {
            set_signin: true,
            set_sync: consent == ConsentLevel::Sync,
        };
        for fetcher in self.live_fetchers() {
            fetcher.on_primary_account_changed(&event);
        }
    }

    fn notify_refresh_token_updated(&self, account_id: CoreAccountId) {
        let info = CoreAccountInfo {
            account_id,
            ..CoreAccountInfo::default()
        };
        for fetcher in self.live_fetchers() {
            fetcher.on_refresh_token_updated_for_account(&info);
        }
    }
}

impl IdentityManagerForPrimaryFetcher for Env {
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId {
        let state = self.state.borrow();
        let primary = match consent_level {
            ConsentLevel::Signin => state.primary_signin.clone(),
            ConsentLevel::Sync => state.primary_sync.clone(),
        };
        primary.unwrap_or_default()
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.state.borrow().refresh_tokens.contains(account_id)
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        if let Some(real) = self.real.as_ref() {
            // The real fetcher starts its request when it is created, and the
            // request is queued with the cell that holds the fetcher.
            let cell: RealFetcherCell = Rc::new(RefCell::new(None));
            *real.token.staging.borrow_mut() = Some(Rc::clone(&cell));
            let fetcher = AccessTokenFetcher::new(
                account_id,
                oauth_consumer_id,
                real.consumer,
                real.token,
                real.primary_account_manager,
                callback,
                mode,
                Source::Profile,
                &real.features,
                Rc::new(self.clock()),
            );
            *real.token.staging.borrow_mut() = None;
            *cell.borrow_mut() = Some(fetcher);
            return Box::new(RealHandle { cell });
        }
        let id = {
            let mut state = self.state.borrow_mut();
            state.next_id += 1;
            state.next_id
        };
        if account_id.empty() {
            // The token service is not asked: the request is not pending.
            self.state
                .borrow_mut()
                .deferred
                .push(PendingRequest { id, callback });
        } else {
            self.pending
                .borrow_mut()
                .push(PendingRequest { id, callback });
        }
        Box::new(TokenRequest {
            id,
            pending: Rc::clone(&self.pending),
            start_times: Rc::clone(&self.start_times),
        })
    }
}

/// `EXPECT_CALL(callback, Run(...))` and `Times(0)`: the calls that the
/// callback got are compared at the end of the test.
fn assert_results(results: &Results, expected: &[(GoogleServiceAuthError, AccessTokenInfo)]) {
    assert_eq!(results.borrow().as_slice(), expected);
}

// ---- Tests -----------------------------------------------------------------

#[test]
fn one_shot_should_return_access_token() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        let account = env.sign_in();
        assert!(!account.empty());
        // Signed in and refresh token already exists, so this should result in a
        // request for an access token.
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        // Once the access token request is fulfilled, we should get called back
        // with the access token.
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
    }
}

#[test]
fn delayed_one_shot_should_return_access_token() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let fetcher = env.create_fetcher(Mode::Immediate, consent);
        fetcher.start(recording_callback(&results));
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
    }
}

#[test]
fn wait_and_retry_should_return_access_token() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
    }
}

#[test]
fn delayed_wait_and_retry_should_return_access_token() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let fetcher = env.create_fetcher(Mode::WaitUntilAvailable, consent);
        fetcher.start(recording_callback(&results));
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
    }
}

#[test]
fn should_not_reply_if_destroyed() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        drop(fetcher);
        // The request is canceled with the fetcher: there is nothing to answer.
        assert!(!env.is_access_token_request_pending());
        assert_results(&results, &[]);
    }
}

#[test]
fn should_not_reply_if_not_started() {
    for consent in CONSENTS {
        let env = Env::new();
        env.sign_in();
        let _fetcher = env.create_fetcher(Mode::Immediate, consent);
        assert!(!env.is_access_token_request_pending());
    }
}

#[test]
fn one_shot_calls_back_when_signed_out() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        env.run_loop();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

#[test]
fn one_shot_calls_back_when_no_refresh_token() {
    for consent in CONSENTS {
        let env = Env::new_real();
        let results = new_results();
        // Signed in, but there is no refresh token -> we should get called back.
        env.set_primary_account(ConsentLevel::Sync);
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        env.run_loop();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

#[test]
fn wait_and_retry_no_callback_when_signed_out() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        assert!(!env.is_access_token_request_pending());
        assert_results(&results, &[]);
    }
}

#[test]
fn should_wait_for_sign_in() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        let fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.sign_in();
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert!(!fetcher.access_token_request_retried());
    }
}

#[test]
fn should_wait_for_refresh_token() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.set_primary_account(ConsentLevel::Sync);
        let fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.set_refresh_token_for_primary_account();
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert!(!fetcher.access_token_request_retried());
    }
}

#[test]
fn should_ignore_refresh_tokens_for_other_accounts() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.set_primary_account(ConsentLevel::Sync);
        env.make_account_available(CoreAccountId::from_email("me2@gmail.com"));
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.make_account_available(CoreAccountId::from_email("me3@gmail.com"));
        assert!(!env.is_access_token_request_pending());
        assert_results(&results, &[]);
    }
}

#[test]
fn one_shot_canceled_access_token_request() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let error = GoogleServiceAuthError::create_request_canceled();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        env.respond_with_error(error.clone());
        assert_results(&results, &[(error, AccessTokenInfo::default())]);
    }
}

#[test]
fn wait_and_retry_canceled_access_token_request() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.respond_with_error(GoogleServiceAuthError::create_request_canceled());
        assert_results(&results, &[]);
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert!(fetcher.access_token_request_retried());
    }
}

#[test]
fn should_retry_canceled_access_token_request_only_once() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        let error = GoogleServiceAuthError::create_request_canceled();
        env.respond_with_error(error.clone());
        assert_results(&results, &[]);
        env.respond_with_error(error.clone());
        assert_results(&results, &[(error, AccessTokenInfo::default())]);
    }
}

#[test]
fn identity_manager_shutdown() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.shutdown();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_request_canceled(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

#[test]
fn identity_manager_shutdown_no_account() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.shutdown();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_request_canceled(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

/// `#if !BUILDFLAG(IS_CHROMEOS)`: compiled on Linux.
#[test]
fn should_not_retry_canceled_access_token_request_if_signed_out() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.clear_primary_account();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

#[test]
fn should_not_retry_canceled_access_token_request_if_refresh_token_revoked() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        env.remove_refresh_token_for_primary_account();
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default(),
            )],
        );
    }
}

#[test]
fn should_not_retry_failed_access_token_request() {
    for consent in CONSENTS {
        let env = Env::new();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        let error = GoogleServiceAuthError::from_service_unavailable("");
        env.respond_with_error(error.clone());
        assert_results(&results, &[(error, AccessTokenInfo::default())]);
    }
}

/// `WaitForCredentialsRecordsLatencyOnSuccess`, the part this crate owns: the
/// start time of the wait is handed to the access token fetcher, which records
/// the `Signin.AccessTokenFetch.Latency.*` histograms. Those histograms are
/// recorded by `AccessTokenFetcher::record_latency` in components-signin-s5,
/// whose tests (`records_end_to_end_and_request_latency`,
/// `records_refresh_token_wait_latency_on_failure`) check their values.
#[test]
fn wait_for_credentials_passes_fetch_start_time_on_success() {
    for consent in CONSENTS {
        let env = Env::new();
        let clock = env.clock();
        let results = new_results();
        let fetcher = env.create_fetcher(Mode::WaitUntilAvailable, consent);
        clock.advance(TimeDelta::from_millis(500));
        let fetch_start = clock.now_ticks();
        fetcher.start(recording_callback(&results));
        clock.advance(TimeDelta::from_millis(200));
        env.set_primary_account(ConsentLevel::Sync);
        clock.advance(TimeDelta::from_millis(150));
        env.set_refresh_token_for_primary_account();
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert_eq!(env.start_times.borrow().as_slice(), &[fetch_start]);
    }
}

/// `RetryOnRequestCanceledDoesNotDoubleCountWaitTime`, the part this crate owns:
/// the retry hands over no start time, so the wait is counted once. The
/// histogram values are checked by components-signin-s5.
#[test]
fn retry_on_request_canceled_does_not_double_count_wait_time() {
    for consent in CONSENTS {
        let env = Env::new();
        let clock = env.clock();
        let results = new_results();
        let first_start = clock.now_ticks();
        env.set_primary_account(ConsentLevel::Sync);
        let fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        clock.advance(TimeDelta::from_millis(200));
        env.set_refresh_token_for_primary_account();
        clock.advance(TimeDelta::from_millis(50));
        env.respond_with_error(GoogleServiceAuthError::create_request_canceled());
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert!(fetcher.access_token_request_retried());
        assert_eq!(
            env.start_times.borrow().as_slice(),
            &[first_start, TimeTicks::default()]
        );
    }
}

/// `ImmediateModeRecordsZeroRefreshTokenWait`, the part this crate owns: in
/// immediate mode the wait is zero, so no fetch start time is passed. The
/// histogram value is checked by components-signin-s5's
/// `records_zero_refresh_token_wait_when_no_wait_needed`.
#[test]
fn immediate_mode_records_zero_refresh_token_wait() {
    for consent in CONSENTS {
        let env = Env::new();
        let clock = env.clock();
        let results = new_results();
        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());
        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert_eq!(env.start_times.borrow().as_slice(), &[TimeTicks::default()]);
    }
}

/// `#if BUILDFLAG(IS_CHROMEOS)` tests. They are ported, since they are the
/// ChromeOS side of the code.
#[test]
fn unconsented_primary_account_with_sync_consent_not_required() {
    let env = Env::new();
    let results = new_results();
    env.make_primary_account_available(ConsentLevel::Signin);
    let _fetcher = env.create_fetcher_with_callback(
        recording_callback(&results),
        Mode::Immediate,
        ConsentLevel::Signin,
    );
    env.respond_with_token(access_token_info());
    assert_results(
        &results,
        &[(
            GoogleServiceAuthError::auth_error_none(),
            access_token_info(),
        )],
    );
}

#[test]
fn unconsented_primary_account_with_sync_consent_required() {
    let env = Env::new();
    let results = new_results();
    env.make_primary_account_available(ConsentLevel::Signin);
    let _fetcher = env.create_fetcher_with_callback(
        recording_callback(&results),
        Mode::Immediate,
        ConsentLevel::Sync,
    );
    assert!(!env.is_access_token_request_pending());
}

#[test]
fn should_wait_for_unconsented_account_login() {
    let env = Env::new();
    let results = new_results();
    let _fetcher = env.create_fetcher_with_callback(
        recording_callback(&results),
        Mode::WaitUntilAvailable,
        ConsentLevel::Signin,
    );
    assert!(!env.is_access_token_request_pending());
    env.make_primary_account_available(ConsentLevel::Signin);
    env.respond_with_token(access_token_info());
    assert_results(
        &results,
        &[(
            GoogleServiceAuthError::auth_error_none(),
            access_token_info(),
        )],
    );
}

/// Runs `body` for each consent on a new thread. The `Signin.AccessTokenFetch`
/// histograms are per thread, so each run starts with none, as each `TEST_P`
/// instance of the C++ tests has its own `base::HistogramTester`.
fn for_each_consent_on_fresh_thread(body: fn(ConsentLevel)) {
    for consent in CONSENTS {
        std::thread::spawn(move || body(consent))
            .join()
            .expect("the test body passed");
    }
}

/// The samples of a histogram, in milliseconds.
fn samples(name: &str) -> Vec<i64> {
    signin_metrics::histograms().samples(name)
}

/// `TEST_P(PrimaryAccountAccessTokenFetcherTest, WaitForCredentialsRecordsLatencyOnSuccess)`,
/// with the real `AccessTokenFetcher` of components-signin-s5.
#[test]
fn latency_wait_for_credentials_on_success() {
    for_each_consent_on_fresh_thread(|consent| {
        let env = Env::new_real();
        let clock = env.clock();
        let results = new_results();

        let fetcher = env.create_fetcher(Mode::WaitUntilAvailable, consent);
        // Time before Start() should not be counted.
        clock.advance(TimeDelta::from_millis(500));
        fetcher.start(recording_callback(&results));

        // Time waiting for sign-in and for the refresh token should both be counted.
        clock.advance(TimeDelta::from_millis(200));
        env.set_primary_account(ConsentLevel::Sync);
        clock.advance(TimeDelta::from_millis(150));
        env.set_refresh_token_for_primary_account();
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());

        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        let total_wait_delay = 200 + 150;
        assert_eq!(
            vec![total_wait_delay],
            samples("Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success")
        );
        assert_eq!(
            vec![100],
            samples("Signin.AccessTokenFetch.Latency.Request.Success")
        );
        assert_eq!(
            vec![total_wait_delay + 100],
            samples("Signin.AccessTokenFetch.Latency.EndToEnd.Success")
        );
    });
}

/// `TEST_P(PrimaryAccountAccessTokenFetcherTest, RetryOnRequestCanceledDoesNotDoubleCountWaitTime)`,
/// with the real `AccessTokenFetcher` of components-signin-s5.
#[test]
fn latency_retry_on_request_canceled_does_not_double_count_wait_time() {
    for_each_consent_on_fresh_thread(|consent| {
        let env = Env::new_real();
        let clock = env.clock();
        let results = new_results();

        env.set_primary_account(ConsentLevel::Sync);
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::WaitUntilAvailable,
            consent,
        );
        clock.advance(TimeDelta::from_millis(200));
        env.set_refresh_token_for_primary_account();
        clock.advance(TimeDelta::from_millis(50));
        env.respond_with_error(GoogleServiceAuthError::create_request_canceled());
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());

        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert_eq!(
            vec![200],
            samples("Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure")
        );
        assert_eq!(
            vec![50],
            samples("Signin.AccessTokenFetch.Latency.Request.Failure")
        );
        assert_eq!(
            vec![250],
            samples("Signin.AccessTokenFetch.Latency.EndToEnd.Failure")
        );

        assert_eq!(
            vec![0],
            samples("Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success")
        );
        assert_eq!(
            vec![100],
            samples("Signin.AccessTokenFetch.Latency.Request.Success")
        );
        assert_eq!(
            vec![100],
            samples("Signin.AccessTokenFetch.Latency.EndToEnd.Success")
        );
    });
}

/// `TEST_P(PrimaryAccountAccessTokenFetcherTest, ImmediateModeRecordsZeroRefreshTokenWait)`,
/// with the real `AccessTokenFetcher` of components-signin-s5.
#[test]
fn latency_immediate_mode_records_zero_refresh_token_wait() {
    for_each_consent_on_fresh_thread(|consent| {
        let env = Env::new_real();
        let clock = env.clock();
        let results = new_results();

        env.sign_in();
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        clock.advance(TimeDelta::from_millis(100));
        env.respond_with_token(access_token_info());

        assert_results(
            &results,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info(),
            )],
        );
        assert_eq!(
            vec![0],
            samples("Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success")
        );
        assert_eq!(
            vec![100],
            samples("Signin.AccessTokenFetch.Latency.Request.Success")
        );
        assert_eq!(
            vec![100],
            samples("Signin.AccessTokenFetch.Latency.EndToEnd.Success")
        );
    });
}
