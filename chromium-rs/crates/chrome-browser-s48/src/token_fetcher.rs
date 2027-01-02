// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TokenFetcher`, from `chrome/browser/nearby_sharing/instantmessaging/token_fetcher.{h,cc}`.
//!
//! The C++ class asks `signin::IdentityManager` for an OAuth access token for
//! the primary account. The identity manager answers later through a callback.
//! Here the identity manager is the trait [`TokenFetcherIdentityManager`], and
//! the running fetch is the handle returned by it. Dropping the handle stops
//! the fetch, as destroying the `AccessTokenFetcher` does in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// One access token fetch in progress, from
/// `signin::AccessTokenFetcher`. Dropping it cancels the fetch.
pub trait AccessTokenFetcher {}

/// The part of `signin::IdentityManager` that `TokenFetcher` uses.
pub trait TokenFetcherIdentityManager {
    /// `GetPrimaryAccountId(signin::ConsentLevel::kSignin)`.
    fn primary_account_id_for_signin(&self) -> CoreAccountId;

    /// `CreateAccessTokenFetcherForAccount` in immediate mode. `callback`
    /// receives the error and the token info when the fetch finishes. The
    /// returned handle keeps the fetch alive until it is dropped.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    ) -> Box<dyn AccessTokenFetcher>;
}

/// The state that a fetch reports to. The callback of a fetch holds a `Weak`
/// pointer to it, as the C++ callback holds a `WeakPtr`.
#[derive(Default)]
struct TokenFetcherState {
    /// `token_fetcher_`: the fetch in progress, if any.
    token_fetcher: Option<Box<dyn AccessTokenFetcher>>,
}

/// `TokenFetcher`: fetches OAuth tokens for the Instant Messaging servers.
pub struct TokenFetcher {
    /// `identity_manager_`.
    identity_manager: Rc<dyn TokenFetcherIdentityManager>,
    state: Rc<RefCell<TokenFetcherState>>,
}

impl TokenFetcher {
    /// The constructor.
    pub fn new(identity_manager: Rc<dyn TokenFetcherIdentityManager>) -> Self {
        Self {
            identity_manager,
            state: Rc::new(RefCell::new(TokenFetcherState::default())),
        }
    }

    /// `GetAccessToken`: fetches an access token for the primary account, and
    /// passes the token to `callback`. Nearby Share is only available for
    /// signed-in users, so the fetch uses immediate mode. A fetch that is
    /// still in progress is replaced, and its callback is dropped without
    /// running, as the C++ replaces `token_fetcher_`.
    pub fn get_access_token(&mut self, callback: Box<dyn FnOnce(String)>) {
        let account_id = self.identity_manager.primary_account_id_for_signin();
        let weak: Weak<RefCell<TokenFetcherState>> = Rc::downgrade(&self.state);
        let fetch_callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)> =
            Box::new(move |error, access_token_info| {
                Self::on_oauth_token_fetched(&weak, callback, error, access_token_info);
            });
        let fetcher = self
            .identity_manager
            .create_access_token_fetcher_for_account(
                &account_id,
                OAuthConsumerId::NearbySharing,
                fetch_callback,
            );
        // The C++ assigns the result after the call returns. The old fetch is
        // destroyed here, after the new one has started.
        let old = self.state.borrow_mut().token_fetcher.replace(fetcher);
        drop(old);
    }

    /// `OnOAuthTokenFetched`. The error is not used: an empty token is passed
    /// on as it is.
    fn on_oauth_token_fetched(
        weak: &Weak<RefCell<TokenFetcherState>>,
        callback: Box<dyn FnOnce(String)>,
        _error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        let Some(state) = weak.upgrade() else {
            // The TokenFetcher was destroyed, so the callback is dropped.
            return;
        };
        // It is safe to reset the token fetcher now. It is dropped after the
        // borrow ends, because dropping a fetch may run code.
        let finished = state.borrow_mut().token_fetcher.take();
        drop(finished);
        callback(access_token_info.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use std::cell::Cell;

    /// A fetch that records its callback and is finished by the test.
    struct FakeFetcher {
        live: Rc<Cell<usize>>,
    }

    impl AccessTokenFetcher for FakeFetcher {}

    impl Drop for FakeFetcher {
        fn drop(&mut self) {
            self.live.set(self.live.get() - 1);
        }
    }

    type FetchCallback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

    #[derive(Default)]
    struct FakeIdentityManager {
        primary: RefCell<CoreAccountId>,
        callbacks: RefCell<Vec<FetchCallback>>,
        consumers: RefCell<Vec<OAuthConsumerId>>,
        accounts: RefCell<Vec<CoreAccountId>>,
        live: Rc<Cell<usize>>,
    }

    impl TokenFetcherIdentityManager for FakeIdentityManager {
        fn primary_account_id_for_signin(&self) -> CoreAccountId {
            self.primary.borrow().clone()
        }

        fn create_access_token_fetcher_for_account(
            &self,
            account_id: &CoreAccountId,
            consumer: OAuthConsumerId,
            callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
        ) -> Box<dyn AccessTokenFetcher> {
            self.accounts.borrow_mut().push(account_id.clone());
            self.consumers.borrow_mut().push(consumer);
            self.callbacks.borrow_mut().push(callback);
            self.live.set(self.live.get() + 1);
            Box::new(FakeFetcher {
                live: Rc::clone(&self.live),
            })
        }
    }

    fn info(token: &str) -> AccessTokenInfo {
        AccessTokenInfo::new(token.to_string(), Time::default(), String::new())
    }

    #[test]
    fn get_access_token_uses_primary_account_and_nearby_sharing_consumer() {
        let manager = Rc::new(FakeIdentityManager::default());
        *manager.primary.borrow_mut() = CoreAccountId::from_string("gaia-id");
        let mut fetcher = TokenFetcher::new(manager.clone());

        fetcher.get_access_token(Box::new(|_| {}));

        assert_eq!(
            *manager.accounts.borrow(),
            vec![CoreAccountId::from_string("gaia-id")]
        );
        assert_eq!(
            *manager.consumers.borrow(),
            vec![OAuthConsumerId::NearbySharing]
        );
        assert_eq!(manager.live.get(), 1);
    }

    #[test]
    fn token_is_passed_to_callback_and_fetch_is_released() {
        let manager = Rc::new(FakeIdentityManager::default());
        let mut fetcher = TokenFetcher::new(manager.clone());
        let received: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);

        fetcher.get_access_token(Box::new(move |token| {
            *sink.borrow_mut() = Some(token);
        }));
        let callback = manager.callbacks.borrow_mut().remove(0);
        callback(GoogleServiceAuthError::default(), info("token-1"));

        assert_eq!(received.borrow().as_deref(), Some("token-1"));
        assert_eq!(manager.live.get(), 0);
    }

    #[test]
    fn empty_token_is_passed_on_unchanged() {
        let manager = Rc::new(FakeIdentityManager::default());
        let mut fetcher = TokenFetcher::new(manager.clone());
        let received: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);

        fetcher.get_access_token(Box::new(move |token| {
            *sink.borrow_mut() = Some(token);
        }));
        let callback = manager.callbacks.borrow_mut().remove(0);
        callback(GoogleServiceAuthError::default(), info(""));

        assert_eq!(received.borrow().as_deref(), Some(""));
    }

    #[test]
    fn callback_is_dropped_without_running_when_fetcher_is_destroyed() {
        let manager = Rc::new(FakeIdentityManager::default());
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        let mut fetcher = TokenFetcher::new(manager.clone());

        fetcher.get_access_token(Box::new(move |_| flag.set(true)));
        let callback = manager.callbacks.borrow_mut().remove(0);
        drop(fetcher);
        callback(GoogleServiceAuthError::default(), info("late"));

        assert!(!ran.get());
        assert_eq!(manager.live.get(), 0);
    }
}
