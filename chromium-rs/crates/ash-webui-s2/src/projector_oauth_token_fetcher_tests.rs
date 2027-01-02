// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `projector_oauth_token_fetcher.rs`. The C++ has no unit test for
//! this file, so the expected values are read from the C++ source.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::Mode;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use crate::projector_oauth_token_fetcher::{
    AccessTokenFetchCompletion, AccessTokenFetcherHandle, OAuthIdentityManager,
    ProjectorOAuthTokenFetcher,
};

const PRIMARY_EMAIL: &str = "primary@example.com";

/// A far future expiry time, in seconds since the origin.
fn far_future() -> Time {
    Time::from_origin(TimeDelta::from_secs_f64(4.0e9))
}

/// A fake identity manager that keeps the fetch completions until the test
/// calls them.
struct FakeIdentityManager {
    primary: CoreAccountInfo,
    accounts: Vec<String>,
    pending: RefCell<Vec<(CoreAccountId, AccessTokenFetchCompletion)>>,
    removed: RefCell<Vec<(CoreAccountId, String)>>,
    fetches_started: Cell<usize>,
}

impl FakeIdentityManager {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            primary: CoreAccountInfo {
                account_id: CoreAccountId::from_email(PRIMARY_EMAIL),
                email: PRIMARY_EMAIL.to_string(),
                ..Default::default()
            },
            accounts: vec![PRIMARY_EMAIL.to_string()],
            pending: RefCell::new(Vec::new()),
            removed: RefCell::new(Vec::new()),
            fetches_started: Cell::new(0),
        })
    }

    /// Completes the oldest pending fetch.
    fn complete_next(&self, error: GoogleServiceAuthError, info: AccessTokenInfo) {
        let next = self.pending.borrow_mut().remove(0);
        (next.1)(error, info);
    }
}

impl OAuthIdentityManager for FakeIdentityManager {
    type Account = String;

    fn get_extended_account_info_for_accounts_with_refresh_token(&self) -> Vec<String> {
        self.accounts.clone()
    }

    fn account_email(account: &String) -> &str {
        account
    }

    fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo {
        assert_eq!(consent, ConsentLevel::Signin);
        self.primary.clone()
    }

    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId {
        assert_eq!(consent, ConsentLevel::Signin);
        self.primary.account_id.clone()
    }

    fn find_account_id_by_email(&self, email: &str) -> CoreAccountId {
        if email == PRIMARY_EMAIL {
            self.primary.account_id.clone()
        } else {
            CoreAccountId::default()
        }
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        callback: AccessTokenFetchCompletion,
        mode: Mode,
    ) -> AccessTokenFetcherHandle {
        assert_eq!(consumer, OAuthConsumerId::ProjectorTokenFetcher);
        assert_eq!(mode, Mode::Immediate);
        self.fetches_started.set(self.fetches_started.get() + 1);
        self.pending
            .borrow_mut()
            .push((account_id.clone(), callback));
        Box::new(())
    }

    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        token: &str,
    ) {
        assert_eq!(consumer, OAuthConsumerId::ProjectorTokenFetcher);
        self.removed
            .borrow_mut()
            .push((account_id.clone(), token.to_string()));
    }
}

fn token_info(token: &str, expiration_time: Time) -> AccessTokenInfo {
    AccessTokenInfo::new(token.to_string(), expiration_time, String::new())
}

#[test]
fn get_accounts_and_primary_account() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    assert_eq!(fetcher.get_accounts(), vec![PRIMARY_EMAIL.to_string()]);
    assert_eq!(fetcher.get_primary_account_info().email, PRIMARY_EMAIL);
}

#[test]
fn pending_requests_share_one_fetch_and_are_all_resolved() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    let results: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    for _ in 0..2 {
        let results = results.clone();
        fetcher.get_access_token_for(
            PRIMARY_EMAIL,
            Box::new(move |email, error, info| {
                assert_eq!(email, PRIMARY_EMAIL);
                assert_eq!(
                    error.state(),
                    google_apis_gaia_s1::google_service_auth_error::State::None
                );
                results.borrow_mut().push(info.token.clone());
            }),
        );
    }

    // The second request waits for the first fetch.
    assert_eq!(identity.fetches_started.get(), 1);
    assert!(fetcher.has_pending_request_for_test(PRIMARY_EMAIL));
    assert!(!fetcher.has_cached_token_for_test(PRIMARY_EMAIL));

    identity.complete_next(
        GoogleServiceAuthError::auth_error_none(),
        token_info("token-1", far_future()),
    );
    assert_eq!(
        *results.borrow(),
        vec!["token-1".to_string(), "token-1".to_string()]
    );
    assert!(!fetcher.has_pending_request_for_test(PRIMARY_EMAIL));
    assert!(fetcher.has_cached_token_for_test(PRIMARY_EMAIL));
}

#[test]
fn cached_token_is_returned_without_a_fetch() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    fetcher.get_access_token_for(PRIMARY_EMAIL, Box::new(|_, _, _| {}));
    identity.complete_next(
        GoogleServiceAuthError::auth_error_none(),
        token_info("cached", far_future()),
    );

    let seen = Rc::new(RefCell::new(String::new()));
    let seen_in_callback = seen.clone();
    fetcher.get_access_token_for(
        PRIMARY_EMAIL,
        Box::new(move |_, _, info| {
            *seen_in_callback.borrow_mut() = info.token.clone();
        }),
    );
    assert_eq!(*seen.borrow(), "cached");
    assert_eq!(identity.fetches_started.get(), 1);
}

#[test]
fn expired_token_is_dropped_and_fetched_again() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    fetcher.get_access_token_for(PRIMARY_EMAIL, Box::new(|_, _, _| {}));
    // Expires at the origin, so it is already expired.
    identity.complete_next(
        GoogleServiceAuthError::auth_error_none(),
        token_info("old", Time::from_origin(TimeDelta::from_secs_f64(0.0))),
    );
    assert!(fetcher.has_cached_token_for_test(PRIMARY_EMAIL));

    fetcher.get_access_token_for(PRIMARY_EMAIL, Box::new(|_, _, _| {}));
    assert!(!fetcher.has_cached_token_for_test(PRIMARY_EMAIL));
    assert_eq!(identity.fetches_started.get(), 2);
}

#[test]
fn failed_fetch_is_not_cached() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    let called = Rc::new(Cell::new(false));
    let called_in_callback = called.clone();
    fetcher.get_access_token_for(
        PRIMARY_EMAIL,
        Box::new(move |_, error, _| {
            assert_ne!(
                error.state(),
                google_apis_gaia_s1::google_service_auth_error::State::None
            );
            called_in_callback.set(true);
        }),
    );
    identity.complete_next(
        GoogleServiceAuthError::from_service_error("boom"),
        token_info("", far_future()),
    );
    assert!(called.get());
    assert!(!fetcher.has_cached_token_for_test(PRIMARY_EMAIL));
    assert!(!fetcher.has_pending_request_for_test(PRIMARY_EMAIL));
}

#[test]
fn invalidate_token_removes_the_cached_token_and_the_identity_cache_entry() {
    let identity = FakeIdentityManager::new();
    let fetcher = ProjectorOAuthTokenFetcher::new(identity.clone());
    fetcher.get_access_token_for(PRIMARY_EMAIL, Box::new(|_, _, _| {}));
    identity.complete_next(
        GoogleServiceAuthError::auth_error_none(),
        token_info("bad-token", far_future()),
    );

    fetcher.invalidate_token("bad-token");
    assert!(!fetcher.has_cached_token_for_test(PRIMARY_EMAIL));
    assert_eq!(
        *identity.removed.borrow(),
        vec![(
            CoreAccountId::from_email(PRIMARY_EMAIL),
            "bad-token".to_string()
        )]
    );
}
