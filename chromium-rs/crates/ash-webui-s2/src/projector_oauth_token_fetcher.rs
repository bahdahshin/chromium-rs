// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/projector_app/projector_oauth_token_fetcher.{h,cc}`.
//!
//! `signin::IdentityManager` is taken as the trait [`OAuthIdentityManager`]
//! with the calls that this class makes. The C++ `base::Unretained(this)`
//! callback becomes a callback that holds a `Weak` reference to the state of
//! the fetcher, so a completion that arrives after the fetcher is gone does
//! nothing.
//!
//! The `signin::AccessTokenFetcher` that keeps a request alive is an opaque
//! [`AccessTokenFetcherHandle`]: the trait implementation returns whatever it
//! needs to keep the request alive until it completes.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::Mode;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// The `signin::AccessTokenFetcher` that keeps a request alive until it
/// completes. The owner only drops it.
pub type AccessTokenFetcherHandle = Box<dyn Any>;

/// Callback that is called when an OAuth token request is resolved. The first
/// argument is the email for which the token request is being made.
pub type AccessTokenRequestCallback =
    Box<dyn FnOnce(&str, GoogleServiceAuthError, &AccessTokenInfo)>;

/// Callback that the identity manager calls when the fetch for one account
/// completes.
pub type AccessTokenFetchCompletion = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

/// `kBufferTime`: a cached token must stay valid this long after now.
fn buffer_time() -> TimeDelta {
    TimeDelta::from_secs_f64(4.0)
}

/// The calls that this class makes on `signin::IdentityManager`.
pub trait OAuthIdentityManager {
    /// `AccountInfo` of `signin::IdentityManager`. Only the email is read.
    type Account;

    /// `GetExtendedAccountInfoForAccountsWithRefreshToken()`.
    fn get_extended_account_info_for_accounts_with_refresh_token(&self) -> Vec<Self::Account>;

    /// The email of an account, as `AccountInfo::GetEmail()` returns it.
    fn account_email(account: &Self::Account) -> &str;

    /// `GetPrimaryAccountInfo(consent)`.
    fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo;

    /// `GetPrimaryAccountId(consent)`.
    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId;

    /// `FindExtendedAccountInfoByEmailAddress(email).GetAccountId()`. The
    /// account id is empty when no account has the email.
    fn find_account_id_by_email(&self, email: &str) -> CoreAccountId;

    /// `CreateAccessTokenFetcherForAccount(account_id, consumer, callback,
    /// mode)`. The returned handle keeps the request alive.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        callback: AccessTokenFetchCompletion,
        mode: Mode,
    ) -> AccessTokenFetcherHandle;

    /// `RemoveAccessTokenFromCache(account_id, consumer, token)`.
    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        token: &str,
    );
}

/// When a request comes for an OAuth token for an account, an instance of this
/// class is created. If more requests come for the account while the original
/// request is pending, this class buffers them in `callbacks` to be resolved
/// when the fetch finishes.
#[derive(Default)]
pub struct AccessTokenRequests {
    pub callbacks: Vec<AccessTokenRequestCallback>,
    pub access_token_fetcher: Option<AccessTokenFetcherHandle>,
}

/// The state that the completion callbacks reach through a `Weak`.
#[derive(Default)]
struct FetcherState {
    /// `fetched_access_tokens_`, keyed by email.
    fetched_access_tokens: BTreeMap<String, AccessTokenInfo>,
    /// `pending_oauth_token_fetch_`, keyed by email.
    pending_oauth_token_fetch: BTreeMap<String, AccessTokenRequests>,
}

/// Class that handles the need of the Projector SWA from IdentityManager. It
/// provides the list of available accounts and scoped OAuth tokens for the
/// Projector SWA. The class caches the tokens until they expire so that it may
/// synchronously resolve some requests that are made.
pub struct ProjectorOAuthTokenFetcher<I: OAuthIdentityManager> {
    identity_manager: Rc<I>,
    state: Rc<RefCell<FetcherState>>,
}

/// `base::Time::Now()`, with the microseconds of the system clock.
fn now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    Time::from_origin(TimeDelta::from_secs_f64(since_epoch))
}

/// `OnAccessTokenRequestCompleted`. The callbacks run with no borrow of the
/// state held, and the fetch handle is dropped after them.
fn on_access_token_request_completed(
    state: &Rc<RefCell<FetcherState>>,
    email: &str,
    error: GoogleServiceAuthError,
    info: AccessTokenInfo,
) {
    let entry = {
        let mut state = state.borrow_mut();
        match state.pending_oauth_token_fetch.remove(email) {
            Some(entry) => entry,
            None => return,
        }
    };
    let AccessTokenRequests {
        callbacks,
        access_token_fetcher,
    } = entry;
    for callback in callbacks {
        callback(email, error.clone(), &info);
    }
    if error.state() == google_apis_gaia_s1::google_service_auth_error::State::None {
        state
            .borrow_mut()
            .fetched_access_tokens
            .insert(email.to_string(), info);
    }
    drop(access_token_fetcher);
}

impl<I: OAuthIdentityManager> ProjectorOAuthTokenFetcher<I> {
    /// Creates a fetcher that reads and updates `identity_manager`.
    pub fn new(identity_manager: Rc<I>) -> Self {
        Self {
            identity_manager,
            state: Rc::new(RefCell::new(FetcherState::default())),
        }
    }

    /// Returns the accounts that have a refresh token.
    pub fn get_accounts(&self) -> Vec<I::Account> {
        self.identity_manager
            .get_extended_account_info_for_accounts_with_refresh_token()
    }

    /// Returns the info of the primary account, for the sign-in consent level.
    pub fn get_primary_account_info(&self) -> CoreAccountInfo {
        self.identity_manager
            .get_primary_account_info(ConsentLevel::Signin)
    }

    /// Resolves `callback` with an access token for `email`, from the cache
    /// when the cached token stays valid for [`BUFFER_TIME`], else from a
    /// pending fetch or a new fetch.
    pub fn get_access_token_for(&self, email: &str, callback: AccessTokenRequestCallback) {
        let cached = {
            let mut state = self.state.borrow_mut();
            match state.fetched_access_tokens.get(email).cloned() {
                Some(info) => {
                    if now() + buffer_time() < info.expiration_time {
                        Some(info)
                    } else {
                        // The stored value is expired. Remove its entry.
                        state.fetched_access_tokens.remove(email);
                        None
                    }
                }
                None => None,
            }
        };
        if let Some(info) = cached {
            callback(email, GoogleServiceAuthError::auth_error_none(), &info);
            return;
        }

        // If there is a pending fetch for the email, append the callback to
        // the pending callbacks.
        {
            let mut state = self.state.borrow_mut();
            if let Some(entry) = state.pending_oauth_token_fetch.get_mut(email) {
                entry.callbacks.push(callback);
                return;
            }
        }
        self.initiate_access_token_fetch_for(email, callback);
    }

    /// Removes the cached tokens equal to `token` and removes it from the
    /// identity manager's cache for the primary account.
    pub fn invalidate_token(&self, token: &str) {
        self.state
            .borrow_mut()
            .fetched_access_tokens
            .retain(|_, info| info.token != token);
        let primary = self
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        self.identity_manager.remove_access_token_from_cache(
            &primary,
            OAuthConsumerId::ProjectorTokenFetcher,
            token,
        );
    }

    /// Whether a token is cached for `email`.
    pub fn has_cached_token_for_test(&self, email: &str) -> bool {
        self.state
            .borrow()
            .fetched_access_tokens
            .contains_key(email)
    }

    /// Whether a fetch is pending for `email`.
    pub fn has_pending_request_for_test(&self, email: &str) -> bool {
        self.state
            .borrow()
            .pending_oauth_token_fetch
            .contains_key(email)
    }

    /// `InitiateAccessTokenFetchFor`: starts a one-shot fetch for `email`.
    fn initiate_access_token_fetch_for(&self, email: &str, callback: AccessTokenRequestCallback) {
        debug_assert!(!self.has_pending_request_for_test(email));
        // The entry with the callback exists before the request starts, so
        // that a completion that arrives at once finds it.
        {
            let mut state = self.state.borrow_mut();
            let entry = state
                .pending_oauth_token_fetch
                .entry(email.to_string())
                .or_default();
            entry.callbacks.push(callback);
        }

        let account_id = self.identity_manager.find_account_id_by_email(email);
        let weak: Weak<RefCell<FetcherState>> = Rc::downgrade(&self.state);
        let owned_email = email.to_string();
        let completion: AccessTokenFetchCompletion = Box::new(move |error, info| {
            if let Some(state) = weak.upgrade() {
                on_access_token_request_completed(&state, &owned_email, error, info);
            }
        });
        let handle = self
            .identity_manager
            .create_access_token_fetcher_for_account(
                &account_id,
                OAuthConsumerId::ProjectorTokenFetcher,
                completion,
                Mode::Immediate,
            );

        let leftover = {
            let mut state = self.state.borrow_mut();
            match state.pending_oauth_token_fetch.get_mut(email) {
                Some(entry) => {
                    entry.access_token_fetcher = Some(handle);
                    None
                }
                // The request completed at once and the entry is gone.
                None => Some(handle),
            }
        };
        drop(leftover);
    }
}
