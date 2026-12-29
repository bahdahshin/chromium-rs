// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/drivefs/drivefs_auth.{h,cc}`.
//!
//! [`DriveFsAuth`] gets OAuth2 access tokens for DriveFS from the primary
//! account, and it caches the last one until it expires. A request that takes
//! longer than 30 seconds fails with a transient error.
//!
//! The C++ class owns its timer and its token fetcher, and the callbacks of
//! both use `Unretained(this)`. Here the state is in one [`Inner`], and the
//! callbacks hold it only by a `Weak`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs::{
    AccessToken, AccessTokenStatus,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher, Mode,
    PrimaryAccountAccessTokenFetcher,
};
use components_user_manager_s1::account_id::AccountId;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `AccessTokenCallback`: the status and the token. The token is always
/// present, and it is empty on a failure.
pub type AccessTokenCallback = Box<dyn FnOnce(AccessTokenStatus, Option<AccessToken>)>;

/// `base::Seconds(30)`: how long a token request may take.
const AUTH_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// `DriveFsAuth::Delegate`: the account and the profile of the auth object.
pub trait DriveFsAuthDelegate {
    /// `GetURLLoaderFactory`. `None` when there is no loader.
    fn get_url_loader_factory(&self) -> Option<Rc<dyn SharedURLLoaderFactory>>;

    /// `GetAccountId`.
    fn get_account_id(&self) -> AccountId;

    /// `GetObfuscatedAccountId`.
    fn get_obfuscated_account_id(&self) -> String;

    /// `IsMetricsCollectionEnabled`.
    fn is_metrics_collection_enabled(&self) -> bool;
}

/// The timer of the auth object. It runs its callback once, after its delay.
pub trait OneShotTimer {
    /// `Start`: runs `on_fire` after `delay`, unless it is stopped first.
    /// Starting a running timer restarts it.
    fn start(&self, delay: TimeDelta, on_fire: Box<dyn FnOnce()>);

    /// `Stop`: the callback does not run.
    fn stop(&self);

    /// `IsRunning`.
    fn is_running(&self) -> bool;
}

/// The identity manager as the token fetcher uses it, shared with the auth
/// object.
struct IdentityManagerRef(Rc<dyn IdentityManagerForPrimaryFetcher>);

impl IdentityManagerForPrimaryFetcher for IdentityManagerRef {
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId {
        self.0.get_primary_account_id(consent_level)
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.0.has_account_with_refresh_token(account_id)
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        self.0.create_access_token_fetcher_for_account(
            account_id,
            oauth_consumer_id,
            callback,
            mode,
        )
    }
}

/// The last token of the auth object.
#[derive(Default)]
struct CachedToken {
    token: String,
    expiry: Time,
}

/// The state of the auth object. The timer and the callbacks reach it through
/// a `Weak`.
struct Inner {
    clock: Rc<dyn Clock>,
    profile_path: PathBuf,
    identity_manager: Rc<dyn IdentityManagerForPrimaryFetcher>,
    timer: Box<dyn OneShotTimer>,
    delegate: Rc<dyn DriveFsAuthDelegate>,
    /// `access_token_fetcher_`: present while a request is in flight.
    access_token_fetcher: RefCell<Option<PrimaryAccountAccessTokenFetcher<IdentityManagerRef>>>,
    /// `get_access_token_callback_`: the pending callback of a request.
    get_access_token_callback: RefCell<Option<AccessTokenCallback>>,
    /// `last_token_` and `last_token_expiry_`.
    last_token: RefCell<CachedToken>,
}

/// `DriveFsAuth`: the access tokens of DriveFS, from the primary account.
pub struct DriveFsAuth {
    inner: Rc<Inner>,
}

/// Builds the error values of the auth object.
fn empty_token() -> Option<AccessToken> {
    Some(AccessToken::default())
}

/// Runs the pending callback with `status` and `token`. The callback is taken
/// out first, so it runs with no borrow held.
///
/// # Panics
///
/// Panics if there is no pending callback, as the C++ `std::move(callback)`
/// of a null callback crashes.
fn run_pending_callback(inner: &Inner, status: AccessTokenStatus, token: Option<AccessToken>) {
    let callback = inner.get_access_token_callback.borrow_mut().take();
    match callback {
        Some(callback) => callback(status, token),
        None => panic!("the access token callback is null"),
    }
}

/// `GetOrResetCachedToken`: the cached token, which is cleared when it is not
/// wanted or it has expired.
fn get_or_reset_cached_token(inner: &Inner, use_cached: bool) -> String {
    let mut cached = inner.last_token.borrow_mut();
    if !use_cached || inner.clock.now() >= cached.expiry {
        cached.token.clear();
    }
    cached.token.clone()
}

/// `UpdateCachedToken`.
fn update_cached_token(inner: &Inner, token: String, expiry: Time) {
    let mut cached = inner.last_token.borrow_mut();
    cached.token = token;
    cached.expiry = expiry;
}

/// `GotChromeAccessToken`: the reply of the token fetcher.
fn got_chrome_access_token(inner: &Inner, error: GoogleServiceAuthError, info: AccessTokenInfo) {
    inner.timer.stop();
    if error.state() != State::None {
        let status = if error.is_persistent_error() {
            AccessTokenStatus::kAuthError
        } else {
            AccessTokenStatus::kTransientError
        };
        run_pending_callback(inner, status, empty_token());
        return;
    }
    update_cached_token(inner, info.token.clone(), info.expiration_time);
    run_pending_callback(
        inner,
        AccessTokenStatus::kSuccess,
        Some(AccessToken {
            token: info.token,
            expiry_time: info.expiration_time,
        }),
    );
}

/// `AuthTimeout`: the request took too long. The fetcher is dropped, which
/// cancels its request.
fn auth_timeout(inner: &Inner) {
    inner.access_token_fetcher.borrow_mut().take();
    run_pending_callback(inner, AccessTokenStatus::kTransientError, empty_token());
}

impl DriveFsAuth {
    /// The constructor. `identity_manager` must outlive the object, as it does
    /// in C++. `timer` is the timer of the request timeout.
    pub fn new(
        clock: Rc<dyn Clock>,
        profile_path: PathBuf,
        identity_manager: Rc<dyn IdentityManagerForPrimaryFetcher>,
        timer: Box<dyn OneShotTimer>,
        delegate: Rc<dyn DriveFsAuthDelegate>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                clock,
                profile_path,
                identity_manager,
                timer,
                delegate,
                access_token_fetcher: RefCell::new(None),
                get_access_token_callback: RefCell::new(None),
                last_token: RefCell::new(CachedToken::default()),
            }),
        }
    }

    /// `GetProfilePath`.
    pub fn get_profile_path(&self) -> PathBuf {
        self.inner.profile_path.clone()
    }

    /// `GetAccountId`.
    pub fn get_account_id(&self) -> AccountId {
        self.inner.delegate.get_account_id()
    }

    /// `GetObfuscatedAccountId`.
    pub fn get_obfuscated_account_id(&self) -> String {
        self.inner.delegate.get_obfuscated_account_id()
    }

    /// `IsMetricsCollectionEnabled`.
    pub fn is_metrics_collection_enabled(&self) -> bool {
        self.inner.delegate.is_metrics_collection_enabled()
    }

    /// `GetCachedAccessToken`: the cached token, if it has not expired.
    pub fn get_cached_access_token(&self) -> Option<String> {
        let token = get_or_reset_cached_token(&self.inner, true);
        if token.is_empty() {
            None
        } else {
            Some(token)
        }
    }

    /// `GetAccessToken`: the cached token when `use_cached` allows it, or a
    /// new one from the primary account. The callback runs once.
    pub fn get_access_token(&self, use_cached: bool, callback: AccessTokenCallback) {
        let inner = &self.inner;
        if inner.get_access_token_callback.borrow().is_some() {
            callback(AccessTokenStatus::kTransientError, empty_token());
            return;
        }

        let token = get_or_reset_cached_token(inner, use_cached);
        if !token.is_empty() {
            let expiry = inner.last_token.borrow().expiry;
            callback(
                AccessTokenStatus::kSuccess,
                Some(AccessToken {
                    token,
                    expiry_time: expiry,
                }),
            );
            return;
        }

        *inner.get_access_token_callback.borrow_mut() = Some(callback);
        let weak = Rc::downgrade(inner);
        inner.timer.start(
            AUTH_TIMEOUT,
            Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    auth_timeout(&inner);
                }
            }),
        );

        let weak = Rc::downgrade(inner);
        let fetcher = PrimaryAccountAccessTokenFetcher::new_with_callback(
            OAuthConsumerId::DrivefsAuth,
            Rc::new(IdentityManagerRef(Rc::clone(&inner.identity_manager))),
            Box::new(move |error, info| {
                if let Some(inner) = weak.upgrade() {
                    got_chrome_access_token(&inner, error, info);
                }
            }),
            Mode::WaitUntilAvailable,
            ConsentLevel::Signin,
            Rc::clone(&inner.clock),
        );
        *inner.access_token_fetcher.borrow_mut() = Some(fetcher);
    }
}
