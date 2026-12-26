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
//! The tests use the same inputs and expected values as the C++ tests.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::mem;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::Mode as AccessTokenMode;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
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
/// "id_token")`. The expiration time is only compared, not checked.
fn access_token_info() -> AccessTokenInfo {
    AccessTokenInfo::new(
        "access token".to_owned(),
        chromium_base::time::Time::default(),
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
    next_id: u64,
    /// The fetchers that observe the identity manager.
    fetchers: Vec<Weak<Fetcher>>,
}

/// The fake identity manager with the helpers of `IdentityTestEnvironment`.
pub struct Env {
    state: RefCell<State>,
    /// The requests of the token service that are waiting for an answer.
    pending: Rc<RefCell<Vec<PendingRequest>>>,
    /// The fetch start times that the fetchers passed to their requests.
    start_times: Rc<RefCell<Vec<TimeTicks>>>,
    clock: TestClock,
}

impl Env {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(State::default()),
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
        let request = self.take_oldest_request();
        (request.callback)(GoogleServiceAuthError::auth_error_none(), info);
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`: answers the
    /// oldest request with the error.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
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
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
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
        let env = Env::new();
        let results = new_results();
        env.set_primary_account(ConsentLevel::Sync);
        let _fetcher = env.create_fetcher_with_callback(
            recording_callback(&results),
            Mode::Immediate,
            consent,
        );
        env.respond_with_error(GoogleServiceAuthError::create_account_not_found());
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
