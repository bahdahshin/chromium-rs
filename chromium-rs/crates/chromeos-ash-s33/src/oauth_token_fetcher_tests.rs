// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `oauth_token_fetcher`, ported from `oauth_token_fetcher_unittest.cc`.
//!
//! The identity manager and the retry timer are fakes. The timer runs on a
//! fake clock that the test moves, as `FastForwardBy` does in C++.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_error_list::ERR_FAILED;

use crate::drivefs_auth::OneShotTimer;
use crate::oauth_token_fetcher::{
    OAuthTokenFetcher, TokenDataWrapper, TokenFetchCallback, TokenFetcher, DEFAULT_UMA_NAME,
};

const OAUTH_TOKEN: &str = "test-token";
const UMA_ERROR_PATH: &str = "Ash.Boca.Babelorca.Tachyon.OAuthFetchError";

/// `kRetryInitialBackoff`.
fn retry_initial_backoff() -> TimeDelta {
    TimeDelta::from_millis(500)
}

/// `kExpirationTime`: any fixed time works, the tests compare it with itself.
fn expiration_time() -> Time {
    Time::from_origin(TimeDelta::from_days(50000))
}

fn primary_account_id() -> CoreAccountId {
    CoreAccountId::from_email("test@school.edu")
}

/// A request of the fake identity manager that has not been answered yet.
struct PendingRequest {
    id: u64,
    callback: TokenCallback,
}

#[derive(Default)]
struct FakeIdentityState {
    next_id: u64,
    pending: Vec<PendingRequest>,
}

/// The fake `IdentityManager` of the primary account. Requests stay pending
/// until the test answers them.
struct FakeIdentityManager {
    state: Rc<RefCell<FakeIdentityState>>,
}

impl IdentityManagerForPrimaryFetcher for FakeIdentityManager {
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId {
        assert_eq!(consent_level, ConsentLevel::Signin);
        primary_account_id()
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        *account_id == primary_account_id()
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        assert_eq!(*account_id, primary_account_id());
        assert_eq!(mode, AccessTokenMode::WaitUntilRefreshTokenAvailable);
        let mut state = self.state.borrow_mut();
        state.next_id += 1;
        let id = state.next_id;
        state.pending.push(PendingRequest { id, callback });
        Box::new(FakeAccessTokenFetcher {
            id,
            state: self.state.clone(),
        })
    }
}

impl FakeIdentityManager {
    /// Takes the oldest pending request. The borrow ends before the caller
    /// runs its callback.
    fn take_oldest_request(&self) -> PendingRequest {
        let mut state = self.state.borrow_mut();
        assert!(!state.pending.is_empty(), "no access token request pending");
        state.pending.remove(0)
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithTokenForConsumerId`.
    fn respond_with_token(&self, token: &str, expiration: Time) {
        let request = self.take_oldest_request();
        let info = AccessTokenInfo::new(token.to_string(), expiration, String::new());
        (request.callback)(GoogleServiceAuthError::auth_error_none(), info);
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
        let request = self.take_oldest_request();
        (request.callback)(error, AccessTokenInfo::default());
    }
}

/// The handle of a pending request. Dropping it cancels the request.
struct FakeAccessTokenFetcher {
    id: u64,
    state: Rc<RefCell<FakeIdentityState>>,
}

impl AccessTokenFetcherHandle for FakeAccessTokenFetcher {
    fn set_fetch_start_time(&mut self, _fetch_start_time: TimeTicks) {}
}

impl Drop for FakeAccessTokenFetcher {
    fn drop(&mut self) {
        let id = self.id;
        self.state
            .borrow_mut()
            .pending
            .retain(|request| request.id != id);
    }
}

#[derive(Default)]
struct FakeTimerState {
    now_millis: i64,
    /// The due time in milliseconds, and the callback of the running timer.
    scheduled: Option<(i64, Box<dyn FnOnce()>)>,
}

/// The fake clock and the timer that runs on it. Clones share the state.
#[derive(Clone, Default)]
struct FakeClock {
    state: Rc<RefCell<FakeTimerState>>,
}

impl FakeClock {
    /// `FastForwardBy`: moves the clock, and runs the timer when it is due.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let target = self.state.borrow().now_millis + delta.in_millis();
        loop {
            let due = {
                let mut state = self.state.borrow_mut();
                match state.scheduled.take() {
                    Some((due_millis, callback)) if due_millis <= target => {
                        state.now_millis = due_millis;
                        Some(callback)
                    }
                    other => {
                        state.scheduled = other;
                        state.now_millis = target;
                        None
                    }
                }
            };
            match due {
                Some(callback) => callback(),
                None => break,
            }
        }
    }
}

/// The timer that the fetcher owns. It runs on the fake clock.
struct FakeTimer {
    clock: FakeClock,
}

impl OneShotTimer for FakeTimer {
    fn start(&self, delay: TimeDelta, on_fire: Box<dyn FnOnce()>) {
        // A running timer is replaced, as in `base::OneShotTimer::Start`. The
        // old callback is dropped after the borrow ends.
        let mut state = self.clock.state.borrow_mut();
        let due = state.now_millis + delay.in_millis();
        let old = state.scheduled.replace((due, on_fire));
        drop(state);
        drop(old);
    }

    fn stop(&self) {
        let old = self.clock.state.borrow_mut().scheduled.take();
        drop(old);
    }

    fn is_running(&self) -> bool {
        self.clock.state.borrow().scheduled.is_some()
    }
}

/// The objects of one test.
struct Fixture {
    identity: Rc<FakeIdentityManager>,
    clock: FakeClock,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture {
            identity: Rc::new(FakeIdentityManager {
                state: Rc::new(RefCell::new(FakeIdentityState::default())),
            }),
            clock: FakeClock::default(),
            histograms: Histograms::default(),
        }
    }

    fn fetcher(&self) -> OAuthTokenFetcher {
        OAuthTokenFetcher::new(
            self.identity.clone(),
            OAuthConsumerId::ChromeOsBabelOrca,
            DEFAULT_UMA_NAME,
            self.histograms.clone(),
            Box::new(FakeTimer {
                clock: self.clock.clone(),
            }),
        )
    }
}

/// A callback that stores its result, as `TestFuture::GetCallback` does.
type Results = Rc<RefCell<Vec<Option<TokenDataWrapper>>>>;

fn recording_callback(results: &Results) -> TokenFetchCallback {
    let results = results.clone();
    Box::new(move |token_data| results.borrow_mut().push(token_data))
}

fn new_results() -> Results {
    Rc::new(RefCell::new(Vec::new()))
}

/// The result of a fetch that has completed.
fn only_result(results: &Results) -> Option<TokenDataWrapper> {
    let results = results.borrow();
    assert_eq!(results.len(), 1, "the callback must run exactly once");
    results[0].clone()
}

#[test]
fn successful_oauth_token_fetch() {
    let fixture = Fixture::new();
    let results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&results));

    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    let token_data = only_result(&results).expect("the fetch must succeed");
    assert_eq!(token_data.token, OAUTH_TOKEN);
    assert_eq!(token_data.expiration_time, expiration_time());
    assert_eq!(fixture.histograms.count(UMA_ERROR_PATH, 0), 1);
}

#[test]
fn failed_oauth_token_fetch() {
    let fixture = Fixture::new();
    let results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&results));

    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_error(""));

    assert!(only_result(&results).is_none());
    assert_eq!(
        fixture
            .histograms
            .count(UMA_ERROR_PATH, State::ServiceError as i64),
        1
    );
}

#[test]
fn overlapping_token_fetch_should_fail() {
    let fixture = Fixture::new();
    let first_results = new_results();
    let overlap_results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&first_results));
    fetcher.fetch_token(recording_callback(&overlap_results));

    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    assert!(only_result(&first_results).is_some());
    assert!(only_result(&overlap_results).is_none());
}

#[test]
fn successive_token_fetch_should_proceed() {
    let fixture = Fixture::new();
    let first_results = new_results();
    let second_results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&first_results));
    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    fetcher.fetch_token(recording_callback(&second_results));
    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    assert!(only_result(&first_results).is_some());
    assert!(only_result(&second_results).is_some());
}

#[test]
fn retry_on_retriable_error() {
    let fixture = Fixture::new();
    let results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&results));

    // Failure.
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));

    // First retry success.
    fixture.clock.fast_forward_by(retry_initial_backoff());
    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    assert!(only_result(&results).is_some());
}

#[test]
fn respond_on_last_successful_retry() {
    let fixture = Fixture::new();
    let results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&results));

    // Failure.
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));
    fixture.clock.fast_forward_by(retry_initial_backoff());

    // First retry failure.
    fixture.clock.fast_forward_by(retry_initial_backoff());
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));

    // Second retry success.
    fixture.clock.fast_forward_by(TimeDelta::from_millis(1000));
    fixture
        .identity
        .respond_with_token(OAUTH_TOKEN, expiration_time());

    assert!(only_result(&results).is_some());
}

#[test]
fn respond_after_max_retries() {
    let fixture = Fixture::new();
    let results = new_results();
    let fetcher = fixture.fetcher();
    fetcher.fetch_token(recording_callback(&results));

    // Failure.
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));

    // First retry failure.
    fixture.clock.fast_forward_by(retry_initial_backoff());
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));

    // Second retry failure.
    fixture.clock.fast_forward_by(TimeDelta::from_millis(1000));
    fixture
        .identity
        .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));

    assert!(only_result(&results).is_none());
    assert_eq!(
        fixture
            .histograms
            .count(UMA_ERROR_PATH, State::ServiceUnavailable as i64),
        2
    );
    assert_eq!(
        fixture
            .histograms
            .count(UMA_ERROR_PATH, State::ConnectionFailed as i64),
        1
    );
}
