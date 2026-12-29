// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/sync/safe_browsing_primary_account_token_fetcher.{h,cc}`.
//!
//! The C++ class holds a `SafeBrowsingTokenFetchTracker` and an access token
//! fetcher for each request. The callbacks of the fetchers and of the tracker
//! reach the class through a `Weak` reference, which plays the role of the
//! `WeakPtr`. The state is in an `Rc`, so that a callback that deletes the
//! fetcher does not free the state while the callback is still running.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use components_safe_browsing_s13::safe_browsing_token_fetch_tracker::SafeBrowsingTokenFetchTracker;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s1::safe_browsing_token_fetcher::{Callback, SafeBrowsingTokenFetcher};
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s6::primary_account_access_token_fetcher::AccessTokenFetcherHandle;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// The histogram of the error state of a token fetch.
const ERROR_TYPE_HISTOGRAM: &str = "SafeBrowsing.TokenFetcher.ErrorType";

/// The calls that the class makes on `signin::IdentityManager`. The methods take
/// `&self`: the identity manager changes its state behind its own borrows.
pub trait SafeBrowsingIdentityManager: 'static {
    /// `GetPrimaryAccountId(consent)`.
    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId;

    /// `CreateAccessTokenFetcherForAccount(account_id, oauth_consumer_id,
    /// callback, mode)`. The returned handle keeps the fetch alive: dropping it
    /// cancels the fetch.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle>;

    /// `RemoveAccessTokenFromCache(account_id, oauth_consumer_id, token)`.
    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        access_token: &str,
    );
}

/// The state of the class, which the callbacks reach through a `Weak` reference.
///
/// The fields are declared in the reverse of the drop order of the C++ members:
/// Rust drops fields in declaration order, C++ destroys members in reverse
/// declaration order. So the tracker is dropped before the fetchers, and the
/// identity manager last.
struct Inner<I: SafeBrowsingIdentityManager> {
    /// `token_fetch_tracker_`. Dropped first.
    token_fetch_tracker: SafeBrowsingTokenFetchTracker,
    /// `token_fetchers_`: the active fetchers, keyed by request id.
    token_fetchers: RefCell<BTreeMap<i32, Box<dyn AccessTokenFetcherHandle>>>,
    /// The histograms of the class.
    histograms: Histograms,
    /// `identity_manager_`: the identity manager outlives this object. Dropped
    /// last.
    identity_manager: Rc<I>,
}

impl<I: SafeBrowsingIdentityManager> Inner<I> {
    /// `OnTokenFetched`.
    fn on_token_fetched(
        &self,
        request_id: i32,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        self.histograms
            .record(ERROR_TYPE_HISTOGRAM, error.state() as i64);
        debug_assert!(self.token_fetchers.borrow().contains_key(&request_id));
        // The fetcher is erased before the tracker runs the client callback, and
        // the borrow ends before that. The fetcher is dropped here.
        let fetcher = self.token_fetchers.borrow_mut().remove(&request_id);
        drop(fetcher);
        if error.state() == State::None {
            self.token_fetch_tracker
                .on_token_fetch_complete(request_id, &access_token_info.token);
        } else {
            self.token_fetch_tracker
                .on_token_fetch_complete(request_id, "");
        }
        // Calling the tracker might have destroyed the owner of this state, so
        // nothing else is done here.
    }

    /// `OnTokenTimeout`.
    fn on_token_timeout(&self, request_id: i32) {
        debug_assert!(self.token_fetchers.borrow().contains_key(&request_id));
        let fetcher = self.token_fetchers.borrow_mut().remove(&request_id);
        drop(fetcher);
    }
}

/// `SafeBrowsingPrimaryAccountTokenFetcher`: fetches access tokens for Safe
/// Browsing for the current primary account.
pub struct SafeBrowsingPrimaryAccountTokenFetcher<I: SafeBrowsingIdentityManager> {
    inner: Rc<Inner<I>>,
}

impl<I: SafeBrowsingIdentityManager> SafeBrowsingPrimaryAccountTokenFetcher<I> {
    /// Creates a fetcher for the primary account of `identity_manager`. The
    /// tracker posts its timeouts to `task_queue`.
    pub fn new(identity_manager: Rc<I>, task_queue: TaskQueue, histograms: Histograms) -> Self {
        Self {
            inner: Rc::new(Inner {
                identity_manager,
                token_fetchers: RefCell::new(BTreeMap::new()),
                token_fetch_tracker: SafeBrowsingTokenFetchTracker::new(task_queue),
                histograms,
            }),
        }
    }

    /// The number of token fetches that have not completed yet.
    pub fn pending_fetch_count(&self) -> usize {
        self.inner.token_fetchers.borrow().len()
    }
}

impl<I: SafeBrowsingIdentityManager> SafeBrowsingTokenFetcher
    for SafeBrowsingPrimaryAccountTokenFetcher<I>
{
    /// `Start`.
    fn start(&mut self, callback: Callback) {
        // When a token fetch timeout occurs the tracker invokes the client
        // callback, which may destroy this object before this object's own
        // callback is invoked. Hence both callbacks reach this object through a
        // `Weak` reference.
        let timeout_inner: Weak<Inner<I>> = Rc::downgrade(&self.inner);
        let request_id = self.inner.token_fetch_tracker.start_tracking_token_fetch(
            callback,
            Box::new(move |request_id| {
                if let Some(inner) = timeout_inner.upgrade() {
                    inner.on_token_timeout(request_id);
                }
            }),
        );

        let account_id = self
            .inner
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        // `kImmediate`, because the access token is optional for Safe Browsing
        // requests. The fetch does not wait for the refresh flow.
        let fetched_inner: Weak<Inner<I>> = Rc::downgrade(&self.inner);
        let fetcher = self
            .inner
            .identity_manager
            .create_access_token_fetcher_for_account(
                &account_id,
                OAuthConsumerId::SafeBrowsing,
                Box::new(move |error, access_token_info| {
                    if let Some(inner) = fetched_inner.upgrade() {
                        inner.on_token_fetched(request_id, error, access_token_info);
                    }
                }),
                AccessTokenMode::Immediate,
            );
        self.inner
            .token_fetchers
            .borrow_mut()
            .insert(request_id, fetcher);
    }

    /// `OnInvalidAccessToken`.
    fn on_invalid_access_token(&mut self, invalid_access_token: &str) {
        let account_id = self
            .inner
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        self.inner.identity_manager.remove_access_token_from_cache(
            &account_id,
            OAuthConsumerId::SafeBrowsing,
            invalid_access_token,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;
    use components_safe_browsing_s13::safe_browsing_token_fetch_tracker::TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS;
    use net_base_s2::net_error_list::ERR_FAILED;

    use super::*;

    /// `signin::AccessTokenFetcherHandle` of the fake: it keeps nothing.
    struct FakeHandle;

    impl AccessTokenFetcherHandle for FakeHandle {
        fn set_fetch_start_time(&mut self, _fetch_start_time: chromium_base::time::TimeTicks) {}
    }

    /// The identity manager of the tests. A fetch is pending until the test
    /// answers it. `primary_account` is the account that the primary account
    /// call returns, or empty when there is no primary account.
    struct FakeIdentityManager {
        primary_account: RefCell<CoreAccountId>,
        /// The fetches that were created and not answered, with their consumer.
        pending: RefCell<Vec<(OAuthConsumerId, TokenCallback)>>,
        /// The tokens that were removed from the cache, as `(consumer, token)`.
        removed_tokens: RefCell<Vec<(OAuthConsumerId, String)>>,
    }

    impl FakeIdentityManager {
        fn new() -> Self {
            Self {
                primary_account: RefCell::new(CoreAccountId::default()),
                pending: RefCell::new(Vec::new()),
                removed_tokens: RefCell::new(Vec::new()),
            }
        }

        /// `MakePrimaryAccountAvailable`.
        fn make_primary_account_available(&self, account: &str) {
            *self.primary_account.borrow_mut() = CoreAccountId::from_email(account);
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`: answers
        /// the oldest pending fetch with `token`.
        fn respond_with_token(&self, token: &str) {
            self.respond(
                GoogleServiceAuthError::default(),
                AccessTokenInfo::new(
                    token.to_string(),
                    chromium_base::time::Time::default(),
                    String::new(),
                ),
            );
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
        fn respond_with_error(&self, error: GoogleServiceAuthError) {
            self.respond(error, AccessTokenInfo::default());
        }

        fn respond(&self, error: GoogleServiceAuthError, info: AccessTokenInfo) {
            let (_, callback) = self.pending.borrow_mut().remove(0);
            callback(error, info);
        }
    }

    impl SafeBrowsingIdentityManager for FakeIdentityManager {
        fn get_primary_account_id(&self, _consent: ConsentLevel) -> CoreAccountId {
            self.primary_account.borrow().clone()
        }

        fn create_access_token_fetcher_for_account(
            &self,
            _account_id: &CoreAccountId,
            oauth_consumer_id: OAuthConsumerId,
            callback: TokenCallback,
            mode: AccessTokenMode,
        ) -> Box<dyn AccessTokenFetcherHandle> {
            assert_eq!(mode, AccessTokenMode::Immediate);
            self.pending
                .borrow_mut()
                .push((oauth_consumer_id, callback));
            Box::new(FakeHandle)
        }

        fn remove_access_token_from_cache(
            &self,
            _account_id: &CoreAccountId,
            oauth_consumer_id: OAuthConsumerId,
            access_token: &str,
        ) {
            self.removed_tokens
                .borrow_mut()
                .push((oauth_consumer_id, access_token.to_string()));
        }
    }

    /// A client callback that stores the token it gets.
    fn token_sink(target: &Rc<RefCell<String>>) -> Callback {
        let target = Rc::clone(target);
        Box::new(move |token: &str| *target.borrow_mut() = token.to_string())
    }

    struct Fixture {
        identity_manager: Rc<FakeIdentityManager>,
        task_queue: TaskQueue,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                identity_manager: Rc::new(FakeIdentityManager::new()),
                task_queue: TaskQueue::default(),
                histograms: Histograms::default(),
            }
        }

        fn fetcher(&self) -> SafeBrowsingPrimaryAccountTokenFetcher<FakeIdentityManager> {
            SafeBrowsingPrimaryAccountTokenFetcher::new(
                self.identity_manager.clone(),
                self.task_queue.clone(),
                self.histograms.clone(),
            )
        }
    }

    #[test]
    fn success() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        let mut fetcher = fixture.fetcher();
        fetcher.start(token_sink(&access_token));
        fixture.identity_manager.respond_with_token("token");
        assert_eq!(*access_token.borrow(), "token");
        assert_eq!(
            fixture.histograms.samples(ERROR_TYPE_HISTOGRAM),
            vec![State::None as i64]
        );
        assert_eq!(fetcher.pending_fetch_count(), 0);
    }

    #[test]
    fn failure() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        let mut fetcher = fixture.fetcher();
        fetcher.start(token_sink(&access_token));
        fixture
            .identity_manager
            .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));
        assert!(access_token.borrow().is_empty());
        assert_eq!(
            fixture.histograms.samples(ERROR_TYPE_HISTOGRAM),
            vec![State::ConnectionFailed as i64]
        );
    }

    #[test]
    fn success_with_consented_primary_account() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        let mut fetcher = fixture.fetcher();
        fetcher.start(token_sink(&access_token));
        fixture.identity_manager.respond_with_token("token");
        assert_eq!(*access_token.borrow(), "token");
    }

    #[test]
    fn fetcher_destroyed_from_within_on_token_fetched_callback() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        // The client callback destroys the fetcher.
        let fetcher = Rc::new(RefCell::new(Some(fixture.fetcher())));
        let target = Rc::clone(&access_token);
        let owner = Rc::clone(&fetcher);
        let callback: Callback = Box::new(move |token: &str| {
            *target.borrow_mut() = token.to_string();
            drop(owner.borrow_mut().take());
        });
        if let Some(fetcher) = fetcher.borrow_mut().as_mut() {
            fetcher.start(callback);
        }
        fixture
            .identity_manager
            .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));
        assert!(access_token.borrow().is_empty());
        assert!(fetcher.borrow().is_none());
    }

    #[test]
    fn fetcher_destroyed_from_within_on_token_fetched_callback_invoked_on_timeout() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        let callback_invoked = Rc::new(Cell::new(false));
        let fetcher = Rc::new(RefCell::new(Some(fixture.fetcher())));
        let target = Rc::clone(&access_token);
        let invoked = Rc::clone(&callback_invoked);
        let owner = Rc::clone(&fetcher);
        let callback: Callback = Box::new(move |token: &str| {
            invoked.set(true);
            *target.borrow_mut() = token.to_string();
            drop(owner.borrow_mut().take());
        });
        if let Some(fetcher) = fetcher.borrow_mut().as_mut() {
            fetcher.start(callback);
        }
        fixture.task_queue.fast_forward_by(TimeDelta::from_millis(
            TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS,
        ));
        assert!(callback_invoked.get());
        assert!(access_token.borrow().is_empty());
        assert!(fetcher.borrow().is_none());
    }

    #[test]
    fn timeout_after_success() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::new()));
        let mut fetcher = fixture.fetcher();
        fetcher.start(token_sink(&access_token));
        fixture.identity_manager.respond_with_token("token");
        assert_eq!(*access_token.borrow(), "token");
        // The timeout of the completed fetch does nothing.
        fixture.task_queue.fast_forward_by(TimeDelta::from_millis(
            TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS,
        ));
        assert_eq!(*access_token.borrow(), "token");
    }

    #[test]
    fn timeout_gives_empty_token() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let access_token = Rc::new(RefCell::new(String::from("dummy")));
        let mut fetcher = fixture.fetcher();
        fetcher.start(token_sink(&access_token));
        fixture.task_queue.fast_forward_by(TimeDelta::from_millis(
            TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS,
        ));
        assert!(access_token.borrow().is_empty());
        assert_eq!(fetcher.pending_fetch_count(), 0);
    }

    #[test]
    fn invalid_access_token_is_removed_from_cache_for_primary_account() {
        let fixture = Fixture::new();
        fixture
            .identity_manager
            .make_primary_account_available("test@example.com");
        let mut fetcher = fixture.fetcher();
        fetcher.on_invalid_access_token("bad");
        assert_eq!(
            *fixture.identity_manager.removed_tokens.borrow(),
            vec![(OAuthConsumerId::SafeBrowsing, "bad".to_string())]
        );
    }
}
