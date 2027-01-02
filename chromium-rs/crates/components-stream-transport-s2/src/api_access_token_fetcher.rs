// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/api_access_token_fetcher.{h,cc}`.
//!
//! `ApiAccessTokenFetcher` wraps `signin::PrimaryAccountAccessTokenFetcher` into
//! one result value: a token, or the error. It keeps the last token it got, and
//! can remove that token from the identity manager's cache.
//!
//! Differences from the C++: the identity manager is shared through an `Rc`,
//! in place of a `raw_ref`, and the clock of the primary account fetcher is
//! passed in, in place of `base::TimeTicks::Now()`. The callbacks reach the
//! fetcher state through a `Weak` reference. Dropping the fetcher drops the
//! pending callback, which then never runs, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Clock;
use components_performance_manager_s1::fetcher_config::AccessTokenConfig;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    Mode, PrimaryAccountAccessTokenFetcher,
};
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

use crate::identity::IdentityManagerForStream;

/// `ApiAccessTokenFetcher::Consumer`: called once with the token or the error.
pub type Consumer = Box<dyn FnOnce(Result<AccessTokenInfo, GoogleServiceAuthError>)>;

/// The state that the token callbacks reach through a `Weak` reference.
struct FetcherState<I: IdentityManagerForStream> {
    /// The last token that was fetched, kept for `InvalidateToken()`.
    access_token_info: AccessTokenInfo,
    /// The fetcher of the current `GetToken()`. Replacing it cancels the
    /// request of the previous one.
    primary_account_access_token_fetcher: Option<PrimaryAccountAccessTokenFetcher<I>>,
}

/// `supervised_user::ApiAccessTokenFetcher`.
pub struct ApiAccessTokenFetcher<I: IdentityManagerForStream> {
    identity_manager: Rc<I>,
    access_token_config: AccessTokenConfig,
    /// `access_token_config_.mode`, which the constructor requires.
    mode: Mode,
    clock: Rc<dyn Clock>,
    state: Rc<RefCell<FetcherState<I>>>,
}

/// `ToSingleReturnValue(error, access_token_info)`.
fn to_single_return_value(
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) -> Result<AccessTokenInfo, GoogleServiceAuthError> {
    if error.state() == State::None {
        Ok(access_token_info)
    } else {
        Err(error)
    }
}

impl<I: IdentityManagerForStream> ApiAccessTokenFetcher<I> {
    /// `ApiAccessTokenFetcher(identity_manager, access_token_config)`.
    ///
    /// # Panics
    ///
    /// Panics when `access_token_config.mode` is not set, as the C++ `CHECK`
    /// does.
    pub fn new(
        identity_manager: Rc<I>,
        access_token_config: AccessTokenConfig,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let Some(mode) = access_token_config.mode else {
            panic!("signin::PrimaryAccountAccessTokenFetcher::Mode is required");
        };
        Self {
            identity_manager,
            access_token_config,
            mode,
            clock,
            state: Rc::new(RefCell::new(FetcherState {
                access_token_info: AccessTokenInfo::default(),
                primary_account_access_token_fetcher: None,
            })),
        }
    }

    /// `GetToken(consumer)`: fetches an access token, and calls `consumer` with
    /// the result or the error.
    pub fn get_token(&mut self, consumer: Consumer) {
        let weak: Weak<RefCell<FetcherState<I>>> = Rc::downgrade(&self.state);
        let callback: TokenCallback = Box::new(move |error, access_token_info| {
            if let Some(state) = weak.upgrade() {
                on_access_token_fetch_complete(&state, consumer, error, access_token_info);
            }
        });
        // The new fetcher may call the callback before it is stored, so no
        // borrow of the state is held while it is created.
        let fetcher = PrimaryAccountAccessTokenFetcher::new_with_callback(
            self.access_token_config.oauth_consumer_id,
            Rc::clone(&self.identity_manager),
            callback,
            self.mode,
            ConsentLevel::Signin,
            Rc::clone(&self.clock),
        );
        // The previous fetcher is dropped after the state is released.
        let previous = self
            .state
            .borrow_mut()
            .primary_account_access_token_fetcher
            .replace(fetcher);
        drop(previous);
    }

    /// `InvalidateToken()`: removes the last token from the cache of the
    /// identity manager. Call it only after `get_token()` succeeded.
    ///
    /// # Panics
    ///
    /// Panics when there is no token, as the C++ `CHECK` does.
    pub fn invalidate_token(&self) {
        let token = self.state.borrow().access_token_info.token.clone();
        assert!(!token.is_empty());
        let account_id = self
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        self.identity_manager.remove_access_token_from_cache(
            &account_id,
            self.access_token_config.oauth_consumer_id,
            &token,
        );
    }
}

/// `ApiAccessTokenFetcher::OnAccessTokenFetchComplete`. Stores the token, then
/// calls the consumer with the single result value.
fn on_access_token_fetch_complete<I: IdentityManagerForStream>(
    state: &RefCell<FetcherState<I>>,
    consumer: Consumer,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) {
    let result = {
        let mut state = state.borrow_mut();
        state.access_token_info = access_token_info;
        to_single_return_value(error, state.access_token_info.clone())
    };
    consumer(result);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::{TestClock, Time};
    use components_performance_manager_s1::fetcher_config::{
        CLASSIFY_URL_CONFIG, LIST_FAMILY_MEMBERS_CONFIG,
    };
    use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
    use components_signin_s6::primary_account_access_token_fetcher::{
        AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
    };
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason;

    use super::*;

    /// The identity manager of the tests. It keeps the one pending access token
    /// request, which the test answers.
    struct FakeIdentityManager {
        account_id: CoreAccountId,
        pending_request: RefCell<Option<TokenCallback>>,
        token_removed_from_cache: Cell<bool>,
    }

    /// The handle of one access token request.
    struct FakeFetcherHandle;

    impl AccessTokenFetcherHandle for FakeFetcherHandle {
        fn set_fetch_start_time(&mut self, _fetch_start_time: chromium_base::time::TimeTicks) {}
    }

    impl IdentityManagerForPrimaryFetcher for FakeIdentityManager {
        fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
            self.account_id.clone()
        }

        fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
            *account_id == self.account_id
        }

        fn create_access_token_fetcher_for_account(
            &self,
            _account_id: &CoreAccountId,
            _oauth_consumer_id: OAuthConsumerId,
            callback: TokenCallback,
            _mode: components_signin_s5::access_token_fetcher::Mode,
        ) -> Box<dyn AccessTokenFetcherHandle> {
            *self.pending_request.borrow_mut() = Some(callback);
            Box::new(FakeFetcherHandle)
        }
    }

    impl IdentityManagerForStream for FakeIdentityManager {
        fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
            true
        }

        fn remove_access_token_from_cache(
            &self,
            account_id: &CoreAccountId,
            _oauth_consumer_id: OAuthConsumerId,
            _access_token: &str,
        ) {
            assert_eq!(*account_id, self.account_id);
            self.token_removed_from_cache.set(true);
        }
    }

    impl FakeIdentityManager {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                account_id: CoreAccountId::from_email("bob@example.com"),
                pending_request: RefCell::new(None),
                token_removed_from_cache: Cell::new(false),
            })
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`.
        fn respond_with_token(&self, token: &str) {
            let callback = self.pending_request.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("no access token request is pending");
            };
            callback(
                GoogleServiceAuthError::default(),
                AccessTokenInfo::new(token.to_string(), Time::MAX, String::new()),
            );
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
        fn respond_with_error(&self, error: GoogleServiceAuthError) {
            let callback = self.pending_request.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("no access token request is pending");
            };
            callback(error, AccessTokenInfo::default());
        }
    }

    type FetchResult = Result<AccessTokenInfo, GoogleServiceAuthError>;

    /// `Receiver`: the consumer of the fetch, which keeps the result.
    #[derive(Clone, Default)]
    struct Receiver {
        result: Rc<RefCell<Option<FetchResult>>>,
    }

    impl Receiver {
        fn consumer(&self) -> Consumer {
            let result = Rc::clone(&self.result);
            Box::new(move |fetch_result| {
                *result.borrow_mut() = Some(fetch_result);
            })
        }

        fn get(&self) -> FetchResult {
            match self.result.borrow().clone() {
                Some(result) => result,
                None => panic!("the consumer was not called"),
            }
        }
    }

    /// `GetParam()` of the test suite: the two access token configs.
    fn configs() -> Vec<AccessTokenConfig> {
        [CLASSIFY_URL_CONFIG, LIST_FAMILY_MEMBERS_CONFIG]
            .into_iter()
            .map(|config| match config.access_token_config {
                Some(access_token_config) => access_token_config,
                None => panic!("the config has no access token config"),
            })
            .collect()
    }

    fn new_fetcher(
        identity_manager: &Rc<FakeIdentityManager>,
        config: AccessTokenConfig,
    ) -> ApiAccessTokenFetcher<FakeIdentityManager> {
        ApiAccessTokenFetcher::new(
            Rc::clone(identity_manager),
            config,
            Rc::new(TestClock::default()),
        )
    }

    fn token_of(result: &FetchResult) -> String {
        match result {
            Ok(info) => info.token.clone(),
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    #[test]
    fn read_token() {
        for config in configs() {
            let identity_manager = FakeIdentityManager::new();
            let receiver = Receiver::default();
            let mut service = new_fetcher(&identity_manager, config);

            service.get_token(receiver.consumer());
            identity_manager.respond_with_token("expected_access_token");

            assert_eq!(token_of(&receiver.get()), "expected_access_token");
        }
    }

    #[test]
    fn auth_error() {
        for config in configs() {
            let identity_manager = FakeIdentityManager::new();
            let receiver = Receiver::default();
            let mut service = new_fetcher(&identity_manager, config);

            service.get_token(receiver.consumer());
            identity_manager.respond_with_error(
                GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                    InvalidGaiaCredentialsReason::Unknown,
                ),
            );

            match receiver.get() {
                Err(error) => assert_eq!(error.state(), State::InvalidGaiaCredentials),
                Ok(info) => panic!("unexpected token: {}", info.token),
            }
        }
    }

    #[test]
    fn invalidate_token() {
        for config in configs() {
            let identity_manager = FakeIdentityManager::new();
            let receiver = Receiver::default();
            let mut service = new_fetcher(&identity_manager, config);

            service.get_token(receiver.consumer());
            identity_manager.respond_with_token("expected_access_token");
            assert_eq!(token_of(&receiver.get()), "expected_access_token");
            assert!(!identity_manager.token_removed_from_cache.get());

            service.invalidate_token();
            assert!(identity_manager.token_removed_from_cache.get());

            service.get_token(receiver.consumer());
            identity_manager.respond_with_token("new_expected_access_token");
            assert_eq!(token_of(&receiver.get()), "new_expected_access_token");
        }
    }
}
