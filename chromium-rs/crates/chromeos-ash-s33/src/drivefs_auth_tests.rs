// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/drivefs/drivefs_auth_unittest.cc`.
//!
//! The C++ tests use the identity test environment and a mock timer. Here the
//! identity manager, the timer and the delegate are small fakes. The fake
//! identity manager keeps the one pending token request, and dropping its
//! fetcher handle cancels that request, as the C++ fetcher does.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs::{
    AccessToken, AccessTokenStatus,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
};
use components_user_manager_s1::account_id::AccountId;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::drivefs_auth::{AccessTokenCallback, DriveFsAuth, DriveFsAuthDelegate, OneShotTimer};

const TEST_EMAIL: &str = "test@example.com";
/// `kTokenLifetime`.
const TOKEN_LIFETIME: TimeDelta = TimeDelta::from_secs(60 * 60);

/// A slot that holds at most one value, shared with the fake.
type Slot<T> = Rc<RefCell<Option<T>>>;

/// The fetcher handle of the fake identity manager. Dropping it cancels the
/// request, which clears the slot.
struct FakeFetcherHandle {
    pending: Slot<TokenCallback>,
}

impl AccessTokenFetcherHandle for FakeFetcherHandle {
    fn set_fetch_start_time(&mut self, _fetch_start_time: chromium_base::time::TimeTicks) {}
}

impl Drop for FakeFetcherHandle {
    fn drop(&mut self) {
        let cancelled = self.pending.borrow_mut().take();
        drop(cancelled);
    }
}

/// The identity manager of the tests: the primary account is always
/// available, and each token request stays pending until the test answers it.
struct FakeIdentityManager {
    pending: Slot<TokenCallback>,
}

impl IdentityManagerForPrimaryFetcher for FakeIdentityManager {
    fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
        CoreAccountId::from_email(TEST_EMAIL)
    }

    fn has_account_with_refresh_token(&self, _account_id: &CoreAccountId) -> bool {
        true
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        *self.pending.borrow_mut() = Some(callback);
        Box::new(FakeFetcherHandle {
            pending: Rc::clone(&self.pending),
        })
    }
}

impl FakeIdentityManager {
    /// `IsAccessTokenRequestPending`.
    fn is_request_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    /// Answers the pending request with `error` and `info`.
    fn respond(&self, error: GoogleServiceAuthError, info: AccessTokenInfo) {
        let callback = self.pending.borrow_mut().take();
        match callback {
            Some(callback) => callback(error, info),
            None => panic!("no access token request is pending"),
        }
    }
}

/// The timer of the tests. It keeps the callback, and the test fires it.
struct FakeTimer {
    callback: Slot<Box<dyn FnOnce()>>,
}

impl OneShotTimer for FakeTimer {
    fn start(&self, _delay: TimeDelta, on_fire: Box<dyn FnOnce()>) {
        *self.callback.borrow_mut() = Some(on_fire);
    }

    fn stop(&self) {
        let stopped = self.callback.borrow_mut().take();
        drop(stopped);
    }

    fn is_running(&self) -> bool {
        self.callback.borrow().is_some()
    }
}

/// `AuthDelegateImpl`: the account of the tests.
struct FakeDelegate;

impl DriveFsAuthDelegate for FakeDelegate {
    fn get_url_loader_factory(&self) -> Option<Rc<dyn SharedURLLoaderFactory>> {
        None
    }

    fn get_account_id(&self) -> AccountId {
        AccountId::from_user_email(TEST_EMAIL)
    }

    fn get_obfuscated_account_id(&self) -> String {
        format!("salt-{TEST_EMAIL}")
    }

    fn is_metrics_collection_enabled(&self) -> bool {
        false
    }
}

/// The objects of one test, as the C++ fixture has them.
struct Harness {
    clock: TestClock,
    identity: Rc<FakeIdentityManager>,
    timer: Slot<Box<dyn FnOnce()>>,
    auth: DriveFsAuth,
}

impl Harness {
    fn new() -> Self {
        let clock = TestClock::default();
        let identity = Rc::new(FakeIdentityManager {
            pending: Rc::new(RefCell::new(None)),
        });
        let timer: Slot<Box<dyn FnOnce()>> = Rc::new(RefCell::new(None));
        let auth = DriveFsAuth::new(
            Rc::new(clock.clone()),
            PathBuf::from("/path/to/profile"),
            Rc::clone(&identity) as Rc<dyn IdentityManagerForPrimaryFetcher>,
            Box::new(FakeTimer {
                callback: Rc::clone(&timer),
            }),
            Rc::new(FakeDelegate),
        );
        Self {
            clock,
            identity,
            timer,
            auth,
        }
    }

    /// `RespondWithAccessToken`: the token lasts one hour from now.
    fn respond_with_access_token(&self, token: &str) {
        let info = AccessTokenInfo::new(
            token.to_owned(),
            self.clock.now() + TOKEN_LIFETIME,
            String::new(),
        );
        self.identity
            .respond(GoogleServiceAuthError::default(), info);
    }

    /// `RespondWithAuthError`.
    fn respond_with_auth_error(&self, error: GoogleServiceAuthError) {
        self.identity.respond(
            error,
            AccessTokenInfo::new(String::new(), Time::default(), String::new()),
        );
    }

    /// Fires the timeout of the request.
    fn fire_timer(&self) {
        let on_fire = self.timer.borrow_mut().take();
        match on_fire {
            Some(on_fire) => on_fire(),
            None => panic!("the timer is not running"),
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // `TearDown`: the timer is not running when the test ends.
        if !std::thread::panicking() {
            assert!(self.timer.borrow().is_none(), "the timer is still running");
        }
    }
}

/// The results that a request reported, in order.
type Results = Rc<RefCell<Vec<(AccessTokenStatus, Option<AccessToken>)>>>;

/// Calls `GetAccessToken` and records what the callback gets.
fn get_access_token(auth: &DriveFsAuth, use_cached: bool, results: &Results) {
    let results = Rc::clone(results);
    let callback: AccessTokenCallback = Box::new(move |status, token| {
        results.borrow_mut().push((status, token));
    });
    auth.get_access_token(use_cached, callback);
}

fn new_results() -> Results {
    Rc::new(RefCell::new(Vec::new()))
}

/// The one result of `results`, with its token.
fn only_result(results: &Results) -> (AccessTokenStatus, AccessToken) {
    let results = results.borrow();
    assert_eq!(results.len(), 1, "the callback runs once");
    let (status, token) = &results[0];
    (*status, token.clone().expect("the token is not null"))
}

fn invalid_credentials() -> GoogleServiceAuthError {
    GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    )
}

/// `GetAccessToken_Success`.
#[test]
fn get_access_token_success() {
    let h = Harness::new();
    let time_now = h.clock.now();
    h.clock.set_now(time_now);
    let results = new_results();

    get_access_token(&h.auth, false, &results);
    h.respond_with_access_token("auth token");

    let (status, token) = only_result(&results);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token", token.token);
    assert_eq!(time_now + TOKEN_LIFETIME, token.expiry_time);
}

/// `GetAccessToken_GetAccessTokenFailure_Permanent`.
#[test]
fn get_access_token_failure_permanent() {
    let h = Harness::new();
    let results = new_results();

    get_access_token(&h.auth, false, &results);
    h.respond_with_auth_error(invalid_credentials());

    let (status, _) = only_result(&results);
    assert_eq!(AccessTokenStatus::kAuthError, status);
}

/// `GetAccessToken_GetAccessTokenFailure_Transient`.
#[test]
fn get_access_token_failure_transient() {
    let h = Harness::new();
    let results = new_results();

    get_access_token(&h.auth, false, &results);
    h.respond_with_auth_error(GoogleServiceAuthError::from_service_unavailable(""));

    let (status, _) = only_result(&results);
    assert_eq!(AccessTokenStatus::kTransientError, status);
}

/// `GetAccessToken_GetAccessTokenFailure_Timeout`.
#[test]
fn get_access_token_failure_timeout() {
    let h = Harness::new();
    let results = new_results();

    get_access_token(&h.auth, false, &results);
    // Timer fires before access token becomes available.
    h.fire_timer();

    let (status, _) = only_result(&results);
    assert_eq!(AccessTokenStatus::kTransientError, status);
}

/// `GetAccessToken_GetAccessTokenFailure_TimeoutRace`: the timeout cancels the
/// request, so a late answer does nothing.
#[test]
fn get_access_token_failure_timeout_race() {
    let h = Harness::new();
    let results = new_results();

    get_access_token(&h.auth, false, &results);
    h.fire_timer();
    // Timer callback should stop access token retrieval.
    assert!(!h.identity.is_request_pending());

    let (status, _) = only_result(&results);
    assert_eq!(AccessTokenStatus::kTransientError, status);
}

/// `GetAccessToken_ParallelRequests`: a second request while one is pending
/// fails at once with a transient error.
#[test]
fn get_access_token_parallel_requests() {
    let h = Harness::new();
    let time_now = h.clock.now();
    h.clock.set_now(time_now);
    let first = new_results();
    let second = new_results();

    get_access_token(&h.auth, false, &first);
    get_access_token(&h.auth, false, &second);
    h.respond_with_access_token("auth token");

    let (status, token) = only_result(&first);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token", token.token);
    assert_eq!(time_now + TOKEN_LIFETIME, token.expiry_time);

    let (status, _) = only_result(&second);
    assert_eq!(AccessTokenStatus::kTransientError, status);
}

/// `GetAccessToken_SequentialRequests`.
#[test]
fn get_access_token_sequential_requests() {
    let h = Harness::new();
    for _ in 0..3 {
        let results = new_results();
        get_access_token(&h.auth, false, &results);
        h.respond_with_access_token("auth token");
        let (status, token) = only_result(&results);
        assert_eq!(AccessTokenStatus::kSuccess, status);
        assert_eq!("auth token", token.token);
    }
    for _ in 0..3 {
        let results = new_results();
        get_access_token(&h.auth, false, &results);
        h.respond_with_auth_error(invalid_credentials());
        let (status, _) = only_result(&results);
        assert_eq!(AccessTokenStatus::kAuthError, status);
    }
}

/// `Caching`: the second request reuses the token, with no new fetch.
#[test]
fn caching() {
    let h = Harness::new();
    let time_now = h.clock.now();
    h.clock.set_now(time_now);
    let expiry_time = time_now + TOKEN_LIFETIME;
    let first = new_results();
    let second = new_results();

    get_access_token(&h.auth, true, &first);
    assert!(h.identity.is_request_pending());
    h.respond_with_access_token("auth token");
    // Second attempt should reuse already available token.
    get_access_token(&h.auth, true, &second);
    assert!(!h.identity.is_request_pending());

    for results in [&first, &second] {
        let (status, token) = only_result(results);
        assert_eq!(AccessTokenStatus::kSuccess, status);
        assert_eq!("auth token", token.token);
        assert_eq!(expiry_time, token.expiry_time);
    }
}

/// `CachedAndNotCached`: the cache keeps its expiry, and `use_cached == false`
/// bypasses it.
#[test]
fn cached_and_not_cached() {
    let h = Harness::new();
    let mut time_now = h.clock.now();
    h.clock.set_now(time_now);
    let expiry_time = time_now + TOKEN_LIFETIME;
    let first = new_results();
    let second = new_results();
    let third = new_results();

    get_access_token(&h.auth, true, &first);
    assert!(h.identity.is_request_pending());
    h.respond_with_access_token("auth token");

    // Advance the clock 30 mins, the token should still retain the old expiry
    // time.
    h.clock.advance(TimeDelta::from_secs(30 * 60));
    time_now = time_now + TimeDelta::from_secs(30 * 60);

    // Second attempt should reuse already available token.
    get_access_token(&h.auth, true, &second);
    assert!(!h.identity.is_request_pending());
    let (status, token) = only_result(&second);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token", token.token);
    assert_eq!(expiry_time, token.expiry_time);

    // Now ask for token explicitly bypassing the cache.
    get_access_token(&h.auth, false, &third);
    assert!(h.identity.is_request_pending());
    h.respond_with_access_token("auth token 2");
    assert!(!h.identity.is_request_pending());

    let (status, token) = only_result(&third);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token 2", token.token);
    assert_eq!(time_now + TOKEN_LIFETIME, token.expiry_time);
}

/// `CacheExpired`: after the token expires, a new one is requested.
#[test]
fn cache_expired() {
    let h = Harness::new();
    let first = new_results();
    let second = new_results();

    get_access_token(&h.auth, true, &first);
    assert!(h.identity.is_request_pending());
    h.respond_with_access_token("auth token");
    let (status, token) = only_result(&first);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token", token.token);

    h.clock.advance(TimeDelta::from_secs(2 * 60 * 60));

    // The token expired so a new one is requested.
    get_access_token(&h.auth, true, &second);
    h.respond_with_access_token("auth token 2");
    let (status, token) = only_result(&second);
    assert_eq!(AccessTokenStatus::kSuccess, status);
    assert_eq!("auth token 2", token.token);
    assert!(!h.identity.is_request_pending());
}
