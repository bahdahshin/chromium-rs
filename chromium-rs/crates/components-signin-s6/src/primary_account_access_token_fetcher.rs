// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/primary_account_access_token_fetcher.{h,cc}`.
//!
//! The C++ class observes the `IdentityManager`. In this port the embedder
//! forwards the observed events to the methods `on_primary_account_changed`,
//! `on_refresh_token_updated_for_account` and `on_identity_manager_shutdown`.
//! The methods of the `IdentityManager` that the fetcher calls are named by
//! [`IdentityManagerForPrimaryFetcher`].
//!
//! The callbacks of the access token fetchers hold a `Weak` reference to the
//! state of the fetcher. In C++ the callback is bound with `Unretained(this)`,
//! which is valid because the token fetcher is destroyed with this object.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// `PrimaryAccountAccessTokenFetcher::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `kImmediate`: requests the token now.
    Immediate,
    /// `kWaitUntilAvailable`: waits until the primary account has a refresh token.
    WaitUntilAvailable,
}

/// The part of `AccessTokenFetcher` that this class uses: the fetch start time.
pub trait AccessTokenFetcherHandle {
    /// `AccessTokenFetcher::SetFetchStartTime`. The `PassKey` is not modeled.
    fn set_fetch_start_time(&mut self, fetch_start_time: TimeTicks);
}

/// The part of `PrimaryAccountChangeEvent` that the fetcher reads.
pub trait PrimaryAccountChangeEventView {
    /// `event.GetEventTypeFor(consent) == Type::kSet`.
    fn is_set_for_consent(&self, consent_level: ConsentLevel) -> bool;

    /// `event.GetCurrentState().primary_account.account_id.empty()`.
    fn current_primary_account_id_is_empty(&self) -> bool;
}

/// The methods of the `IdentityManager` that the fetcher calls. They take
/// `&self`: the identity manager is shared, and it changes its state behind
/// its own borrows.
pub trait IdentityManagerForPrimaryFetcher: 'static {
    /// `IdentityManager::GetPrimaryAccountId(consent_level)`.
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId;

    /// `IdentityManager::HasAccountWithRefreshToken(account_id)`.
    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool;

    /// `IdentityManager::CreateAccessTokenFetcherForAccount(account_id,
    /// oauth_consumer_id, callback, mode)`.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle>;
}

/// The state of one fetcher. The callbacks of the token fetchers reach it
/// through a `Weak` reference.
struct FetcherState<I: IdentityManagerForPrimaryFetcher> {
    oauth_consumer_id: OAuthConsumerId,
    identity_manager: Rc<I>,
    callback: Option<TokenCallback>,
    /// `identity_manager_observation_`: false after the identity manager shut
    /// down, when the fetcher stops observing it.
    observing: bool,
    access_token_fetcher: Option<Box<dyn AccessTokenFetcherHandle>>,
    access_token_retried: bool,
    waiting_for_account_available: bool,
    fetch_start_time: TimeTicks,
    mode: Mode,
    consent: ConsentLevel,
    clock: Rc<dyn Clock>,
}

type Shared<I> = Rc<RefCell<FetcherState<I>>>;

/// `signin::PrimaryAccountAccessTokenFetcher`.
pub struct PrimaryAccountAccessTokenFetcher<I: IdentityManagerForPrimaryFetcher> {
    state: Shared<I>,
}

impl<I: IdentityManagerForPrimaryFetcher> PrimaryAccountAccessTokenFetcher<I> {
    /// `PrimaryAccountAccessTokenFetcher(oauth_consumer_id, identity_manager,
    /// mode, consent)`. The fetcher observes the identity manager from here on.
    pub fn new(
        oauth_consumer_id: OAuthConsumerId,
        identity_manager: Rc<I>,
        mode: Mode,
        consent: ConsentLevel,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FetcherState {
                oauth_consumer_id,
                identity_manager,
                callback: None,
                observing: true,
                access_token_fetcher: None,
                access_token_retried: false,
                waiting_for_account_available: false,
                fetch_start_time: TimeTicks::default(),
                mode,
                consent,
                clock,
            })),
        }
    }

    /// `PrimaryAccountAccessTokenFetcher(oauth_consumer_id, identity_manager,
    /// callback, mode, consent)`: the constructor that also calls `Start`.
    pub fn new_with_callback(
        oauth_consumer_id: OAuthConsumerId,
        identity_manager: Rc<I>,
        callback: TokenCallback,
        mode: Mode,
        consent: ConsentLevel,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let fetcher = Self::new(oauth_consumer_id, identity_manager, mode, consent, clock);
        fetcher.start(callback);
        fetcher
    }

    /// `Start(callback)`: requests the token now, or once the primary account
    /// has a refresh token.
    pub fn start(&self, callback: TokenCallback) {
        let immediate = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.callback.is_none());
            state.callback = Some(callback);
            state.mode == Mode::Immediate
        };
        if immediate || are_credentials_available(&self.state) {
            start_access_token_request(&self.state);
            return;
        }
        let mut state = self.state.borrow_mut();
        state.waiting_for_account_available = true;
        state.fetch_start_time = state.clock.now_ticks();
    }

    /// `access_token_request_retried()`.
    pub fn access_token_request_retried(&self) -> bool {
        self.state.borrow().access_token_retried
    }

    /// `OnPrimaryAccountChanged(event)`, forwarded by the embedder.
    pub fn on_primary_account_changed(&self, event: &impl PrimaryAccountChangeEventView) {
        let consent = {
            let state = self.state.borrow();
            if !state.observing {
                return;
            }
            state.consent
        };
        if !event.is_set_for_consent(consent) {
            return;
        }
        debug_assert!(!event.current_primary_account_id_is_empty());
        process_signin_state_change(&self.state);
    }

    /// `OnRefreshTokenUpdatedForAccount(account_info)`, forwarded by the embedder.
    pub fn on_refresh_token_updated_for_account(&self, _account_info: &CoreAccountInfo) {
        if !self.state.borrow().observing {
            return;
        }
        process_signin_state_change(&self.state);
    }

    /// `OnIdentityManagerShutdown(identity_manager)`, forwarded by the embedder.
    /// The callback, if any, gets a request-canceled error and an empty token.
    pub fn on_identity_manager_shutdown(&self) {
        let (token_fetcher, callback) = {
            let mut state = self.state.borrow_mut();
            state.observing = false;
            (state.access_token_fetcher.take(), state.callback.take())
        };
        // Dropped outside the borrow: dropping a token fetcher can run code.
        drop(token_fetcher);
        if let Some(callback) = callback {
            callback(
                GoogleServiceAuthError::create_request_canceled(),
                AccessTokenInfo::default(),
            );
        }
    }
}

/// `GetAccountId()`: the primary account of the consent level.
fn get_account_id<I: IdentityManagerForPrimaryFetcher>(state: &Shared<I>) -> CoreAccountId {
    let (identity_manager, consent) = {
        let state = state.borrow();
        (Rc::clone(&state.identity_manager), state.consent)
    };
    identity_manager.get_primary_account_id(consent)
}

/// `AreCredentialsAvailable()`. The identity manager is called with no borrow
/// of the state held.
fn are_credentials_available<I: IdentityManagerForPrimaryFetcher>(state: &Shared<I>) -> bool {
    debug_assert_eq!(state.borrow().mode, Mode::WaitUntilAvailable);
    let identity_manager = Rc::clone(&state.borrow().identity_manager);
    let account_id = get_account_id(state);
    identity_manager.has_account_with_refresh_token(&account_id)
}

/// `StartAccessTokenRequest()`.
fn start_access_token_request<I: IdentityManagerForPrimaryFetcher>(state: &Shared<I>) {
    {
        let mode = state.borrow().mode;
        let waiting = state.borrow().waiting_for_account_available;
        let has_fetcher = state.borrow().access_token_fetcher.is_some();
        debug_assert!(mode == Mode::Immediate || are_credentials_available(state));
        debug_assert!(!waiting);
        debug_assert!(!has_fetcher);
    }
    let (identity_manager, oauth_consumer_id) = {
        let state = state.borrow();
        (Rc::clone(&state.identity_manager), state.oauth_consumer_id)
    };
    let account_id = get_account_id(state);
    let weak: Weak<RefCell<FetcherState<I>>> = Rc::downgrade(state);
    let callback: TokenCallback = Box::new(move |error, token_info| {
        if let Some(state) = weak.upgrade() {
            on_access_token_fetch_complete(&state, error, token_info);
        }
    });
    let mut token_fetcher = identity_manager.create_access_token_fetcher_for_account(
        &account_id,
        oauth_consumer_id,
        callback,
        AccessTokenMode::Immediate,
    );
    // std::exchange(fetch_start_time_, base::TimeTicks()).
    let fetch_start_time = std::mem::take(&mut state.borrow_mut().fetch_start_time);
    token_fetcher.set_fetch_start_time(fetch_start_time);
    state.borrow_mut().access_token_fetcher = Some(token_fetcher);
}

/// `ProcessSigninStateChange()`.
fn process_signin_state_change<I: IdentityManagerForPrimaryFetcher>(state: &Shared<I>) {
    if !state.borrow().waiting_for_account_available {
        return;
    }
    debug_assert_eq!(state.borrow().mode, Mode::WaitUntilAvailable);
    if !are_credentials_available(state) {
        return;
    }
    state.borrow_mut().waiting_for_account_available = false;
    start_access_token_request(state);
}

/// `OnAccessTokenFetchComplete(error, access_token_info)`.
fn on_access_token_fetch_complete<I: IdentityManagerForPrimaryFetcher>(
    state: &Shared<I>,
    error: GoogleServiceAuthError,
    token_info: AccessTokenInfo,
) {
    // Dropped outside the borrow of the state.
    let finished_fetcher = state.borrow_mut().access_token_fetcher.take();
    drop(finished_fetcher);

    let may_retry = {
        let state = state.borrow();
        state.mode == Mode::WaitUntilAvailable
            && !state.access_token_retried
            && error.state() == State::RequestCanceled
    };
    if may_retry && are_credentials_available(state) {
        state.borrow_mut().access_token_retried = true;
        start_access_token_request(state);
        return;
    }

    let callback = state.borrow_mut().callback.take();
    match callback {
        Some(callback) => callback(error, token_info),
        None => debug_assert!(false, "the token callback was already run"),
    }
}

#[cfg(test)]
mod unittest;
