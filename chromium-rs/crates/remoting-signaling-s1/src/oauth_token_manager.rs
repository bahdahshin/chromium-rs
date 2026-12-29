// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/oauth_token_manager.h` and `.cc`.
//!
//! The C++ takes a `network::SharedURLLoaderFactory`, the global API keys and
//! `base::TimeTicks`-based timers. Here the caller supplies a
//! [`GaiaOAuthEnvironment`] (requests, clock and delayed tasks), and an
//! [`ApiKeyCache`] for the OAuth client ids and secrets.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta};
use components_optimization_guide_s9::gaia_oauth_client::{
    Delegate, GaiaOAuthClient, GaiaOAuthEnvironment, OAuthClientInfo,
};
use google_apis_gaia_s1::google_api_keys::{
    get_oauth2_client_id, get_oauth2_client_secret, ApiKeyCache, OAuth2Client,
};
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;

/// Maximum number of retries on network/500 errors.
const MAX_RETRIES: i32 = 3;

/// Refresh cached tokens this long before their reported expiration.
const TOKEN_UPDATE_TIME_BEFORE_EXPIRY: TimeDelta = TimeDelta::from_secs(120);

/// Max time to wait for a Gaia response before failing with NETWORK_ERROR.
const RESPONSE_TIMEOUT_DURATION: TimeDelta = TimeDelta::from_secs(30);

/// The login and refresh token of an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub login: String,
    pub refresh_token: String,
    pub is_service_account: bool,
}

impl Credentials {
    pub fn new(login: &str, refresh_token: &str, is_service_account: bool) -> Self {
        Self {
            login: login.to_string(),
            refresh_token: refresh_token.to_string(),
            is_service_account,
        }
    }
}

/// The state that the manager and its views share. A view holds a `Weak` to
/// it, so that a destroyed manager drops the calls of its views.
struct ManagerShared {
    credentials: Rc<Credentials>,
    env: Rc<dyn GaiaOAuthEnvironment>,
    api_keys: Rc<dyn ApiKeyCache>,
    scope_states: RefCell<BTreeMap<Vec<String>, Rc<ScopeState>>>,
}

/// Per-scope cache and Gaia refresh state. Each scope key owns its own
/// `GaiaOAuthClient` and timeout timer, so that distinct scopes refresh
/// concurrently and isolate per-scope errors.
struct ScopeState {
    manager: Weak<ManagerShared>,
    credentials: Rc<Credentials>,
    env: Rc<dyn GaiaOAuthEnvironment>,
    api_keys: Rc<dyn ApiKeyCache>,
    scopes: Vec<String>,
    gaia_oauth_client: RefCell<Rc<GaiaOAuthClient>>,
    email_verified: Cell<bool>,
    access_token: RefCell<String>,
    access_token_expiry_time: Cell<Time>,
    pending_access_token: RefCell<String>,
    pending_access_token_expiry_time: Cell<Time>,
    pending_callbacks: RefCell<VecDeque<TokenCallback>>,
    /// Generation of the response timer. A timer that fires with another
    /// generation was stopped or replaced.
    timer_generation: Cell<u64>,
    timer_running: Cell<bool>,
    self_weak: RefCell<Weak<ScopeState>>,
}

impl ScopeState {
    fn new(
        manager: Weak<ManagerShared>,
        credentials: Rc<Credentials>,
        env: Rc<dyn GaiaOAuthEnvironment>,
        api_keys: Rc<dyn ApiKeyCache>,
        scopes: Vec<String>,
    ) -> Rc<Self> {
        let gaia_oauth_client = Rc::new(GaiaOAuthClient::new(Rc::clone(&env)));
        let state = Rc::new(Self {
            manager,
            credentials,
            env,
            api_keys,
            scopes,
            gaia_oauth_client: RefCell::new(gaia_oauth_client),
            email_verified: Cell::new(false),
            access_token: RefCell::new(String::new()),
            access_token_expiry_time: Cell::new(Time::default()),
            pending_access_token: RefCell::new(String::new()),
            pending_access_token_expiry_time: Cell::new(Time::default()),
            pending_callbacks: RefCell::new(VecDeque::new()),
            timer_generation: Cell::new(0),
            timer_running: Cell::new(false),
            self_weak: RefCell::new(Weak::new()),
        });
        *state.self_weak.borrow_mut() = Rc::downgrade(&state);
        state
    }

    fn now(&self) -> Time {
        self.env.clock().now()
    }

    fn call_with_token(&self, on_access_token: TokenCallback) {
        if self.is_response_pending() {
            self.pending_callbacks
                .borrow_mut()
                .push_back(on_access_token);
            return;
        }

        let need_new_auth_token = self.access_token_expiry_time.get().is_null()
            || self.now() >= self.access_token_expiry_time.get()
            || (!self.credentials.is_service_account && !self.email_verified.get());
        if need_new_auth_token {
            self.pending_callbacks
                .borrow_mut()
                .push_back(on_access_token);
            self.refresh_access_token();
            return;
        }

        assert!(self.pending_callbacks.borrow().is_empty());
        let info =
            OAuthTokenInfo::with_user_email(&self.access_token.borrow(), &self.credentials.login);
        on_access_token(TokenStatus::Success, &info);
    }

    fn invalidate_cache(&self) {
        self.access_token.borrow_mut().clear();
        self.access_token_expiry_time.set(Time::default());
    }

    fn refresh_access_token(&self) {
        assert!(!self.is_response_pending());
        // The C++ logs "Refreshing OAuth access token." here.
        self.start_timer();

        let client = if self.credentials.is_service_account {
            OAuth2Client::ClientRemotingHost
        } else {
            OAuth2Client::ClientRemoting
        };
        let client_info = OAuthClientInfo {
            client_id: get_oauth2_client_id(self.api_keys.as_ref(), client).to_string(),
            client_secret: get_oauth2_client_secret(self.api_keys.as_ref(), client).to_string(),
            redirect_uri: String::new(),
        };

        let delegate: Weak<dyn Delegate> = self.self_weak.borrow().clone();
        let gaia = Rc::clone(&self.gaia_oauth_client.borrow());
        gaia.refresh_token(
            &client_info,
            &self.credentials.refresh_token,
            &self.scopes,
            MAX_RETRIES,
            delegate,
        );
    }

    fn is_response_pending(&self) -> bool {
        self.timer_running.get()
    }

    fn start_timer(&self) {
        let generation = self.timer_generation.get().wrapping_add(1);
        self.timer_generation.set(generation);
        self.timer_running.set(true);
        let weak = self.self_weak.borrow().clone();
        self.env.post_delayed_task(
            RESPONSE_TIMEOUT_DURATION,
            Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    if state.timer_running.get() && state.timer_generation.get() == generation {
                        // A one-shot timer is not running while its callback runs.
                        state.stop_timer();
                        state.on_response_timeout();
                    }
                }
            }),
        );
    }

    fn stop_timer(&self) {
        self.timer_running.set(false);
    }

    /// Replaces the `GaiaOAuthClient`. The old one is dropped after the
    /// replacement, so that a callback that is running in it can finish.
    fn recreate_gaia_oauth_client(&self) {
        let new_client = Rc::new(GaiaOAuthClient::new(Rc::clone(&self.env)));
        let old = std::mem::replace(&mut *self.gaia_oauth_client.borrow_mut(), new_client);
        drop(old);
    }

    fn on_response_timeout(&self) {
        // The C++ logs "GaiaOAuthClient response timeout." here.
        self.recreate_gaia_oauth_client();
        self.notify_token_callbacks(TokenStatus::NetworkError, OAuthTokenInfo::default());
    }

    fn notify_token_callbacks(&self, status: TokenStatus, token_info: OAuthTokenInfo) {
        self.stop_timer();
        self.pending_access_token.borrow_mut().clear();
        self.pending_access_token_expiry_time.set(Time::default());

        let mut callbacks = std::mem::take(&mut *self.pending_callbacks.borrow_mut());

        // Check the manager between invocations, in case a callback destroys
        // it. A destroyed manager destroys every scope state.
        let manager_alive = self.manager.clone();
        while let Some(callback) = callbacks.pop_front() {
            callback(status, &token_info);
            if manager_alive.upgrade().is_none() {
                return;
            }
        }
    }

    fn on_refresh_token_response(&self, access_token: &str, expires_in_seconds: i32) {
        // The C++ logs "Received OAuth access token." here.
        let expiry_time = self.now() + TimeDelta::from_secs(i64::from(expires_in_seconds))
            - TOKEN_UPDATE_TIME_BEFORE_EXPIRY;

        if !self.credentials.is_service_account && !self.email_verified.get() {
            *self.pending_access_token.borrow_mut() = access_token.to_string();
            self.pending_access_token_expiry_time.set(expiry_time);
            let delegate: Weak<dyn Delegate> = self.self_weak.borrow().clone();
            let gaia = Rc::clone(&self.gaia_oauth_client.borrow());
            gaia.get_user_email(access_token, MAX_RETRIES, delegate);
        } else {
            *self.access_token.borrow_mut() = access_token.to_string();
            self.access_token_expiry_time.set(expiry_time);
            let info = OAuthTokenInfo::with_user_email(
                &self.access_token.borrow(),
                &self.credentials.login,
            );
            self.notify_token_callbacks(TokenStatus::Success, info);
        }
    }

    fn on_get_user_email_response(&self, user_email: &str) {
        // The C++ logs "Received user email." here.
        if user_email != self.credentials.login {
            // The C++ logs "OAuth token and email address do not refer to the
            // same account." here.
            self.on_oauth_error();
            return;
        }

        self.email_verified.set(true);
        *self.access_token.borrow_mut() =
            std::mem::take(&mut *self.pending_access_token.borrow_mut());
        self.access_token_expiry_time
            .set(self.pending_access_token_expiry_time.get());
        self.pending_access_token_expiry_time.set(Time::default());
        let info =
            OAuthTokenInfo::with_user_email(&self.access_token.borrow(), &self.credentials.login);
        self.notify_token_callbacks(TokenStatus::Success, info);
    }

    fn on_oauth_error(&self) {
        // The C++ logs "OAuth: invalid credentials or scope." here.
        self.access_token.borrow_mut().clear();
        self.access_token_expiry_time.set(Time::default());
        self.email_verified.set(false);
        // Recreate GaiaOAuthClient because its HTTP 400/401 path invokes
        // OnOAuthError() without resetting its internal request_type_.
        self.recreate_gaia_oauth_client();

        self.notify_token_callbacks(TokenStatus::AuthError, OAuthTokenInfo::default());
    }

    fn on_network_error(&self, _response_code: i32) {
        // The C++ logs "Network error when trying to update OAuth token:" with
        // the response code here.
        self.notify_token_callbacks(TokenStatus::NetworkError, OAuthTokenInfo::default());
    }
}

impl Delegate for ScopeState {
    fn on_refresh_token_response(&self, access_token: &str, expires_in_seconds: i32) {
        ScopeState::on_refresh_token_response(self, access_token, expires_in_seconds);
    }

    fn on_get_user_email_response(&self, user_email: &str) {
        ScopeState::on_get_user_email_response(self, user_email);
    }

    fn on_oauth_error(&self) {
        ScopeState::on_oauth_error(self);
    }

    fn on_network_error(&self, response_code: i32) {
        ScopeState::on_network_error(self, response_code);
    }
}

/// A view of the token of one scope set. It is what `CreateTokenGetter`
/// returns.
struct ScopedTokenGetter {
    manager: Weak<ManagerShared>,
    scopes: Vec<String>,
    /// Lives as long as the view. Callbacks hold a `Weak` to it, so that a
    /// destroyed view does not run its callback.
    alive: Rc<()>,
}

impl OAuthTokenGetter for ScopedTokenGetter {
    /// The C++ `ScopedTokenGetter::CallWithToken`. The callback runs only while
    /// this view is alive, as the `OnTokenReceived` bind does.
    fn call_with_token(&mut self, on_access_token: TokenCallback) {
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        let alive = Rc::downgrade(&self.alive);
        manager.call_with_token(
            &self.scopes,
            Box::new(move |status, info| {
                ScopedTokenGetter::on_token_received(&alive, on_access_token, status, info);
            }),
        );
    }

    fn invalidate_cache(&mut self) {
        if let Some(manager) = self.manager.upgrade() {
            manager.invalidate_cache(&self.scopes);
        }
    }
}

impl ScopedTokenGetter {
    /// The C++ `ScopedTokenGetter::OnTokenReceived`: runs the callback only
    /// while the view that bound it is alive.
    fn on_token_received(
        alive: &Weak<()>,
        on_access_token: TokenCallback,
        status: TokenStatus,
        info: &OAuthTokenInfo,
    ) {
        if alive.upgrade().is_some() {
            on_access_token(status, info);
        }
    }
}

impl ManagerShared {
    /// The C++ `OAuthTokenManager::GetOrCreateScopeState`.
    fn get_or_create_scope_state(self: &Rc<Self>, scopes: &[String]) -> Rc<ScopeState> {
        let mut states = self.scope_states.borrow_mut();
        Rc::clone(states.entry(scopes.to_vec()).or_insert_with(|| {
            ScopeState::new(
                Rc::downgrade(self),
                Rc::clone(&self.credentials),
                Rc::clone(&self.env),
                Rc::clone(&self.api_keys),
                scopes.to_vec(),
            )
        }))
    }

    /// The C++ `OAuthTokenManager::CallWithToken`.
    fn call_with_token(self: &Rc<Self>, scopes: &[String], on_access_token: TokenCallback) {
        self.get_or_create_scope_state(scopes)
            .call_with_token(on_access_token);
    }

    /// The C++ `OAuthTokenManager::InvalidateCache`. A scope without a state
    /// is a no-op.
    fn invalidate_cache(&self, scopes: &[String]) {
        let state = self.scope_states.borrow().get(scopes).cloned();
        if let Some(state) = state {
            state.invalidate_cache();
        }
    }
}

/// Manages the OAuth access tokens of one account. Dropping it drops the
/// pending calls of its views.
pub struct OAuthTokenManager {
    shared: Rc<ManagerShared>,
}

impl OAuthTokenManager {
    /// `env` must provide the requests, `credentials.login` and
    /// `credentials.refresh_token` must be non-empty.
    ///
    /// # Panics
    ///
    /// Panics when the login or the refresh token is empty (`CHECK`).
    pub fn new(
        credentials: Credentials,
        env: Rc<dyn GaiaOAuthEnvironment>,
        api_keys: Rc<dyn ApiKeyCache>,
    ) -> Self {
        assert!(!credentials.login.is_empty());
        assert!(!credentials.refresh_token.is_empty());
        Self {
            shared: Rc::new(ManagerShared {
                credentials: Rc::new(credentials),
                env,
                api_keys,
                scope_states: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// Returns a lightweight token getter bound to `scopes`, canonicalized by
    /// sorting and deduplicating. Empty `scopes` uses the grant's full scope
    /// set.
    ///
    /// # Panics
    ///
    /// Panics when a scope is empty, or when a non-service-account grant is
    /// given scopes (`CHECK`).
    pub fn create_token_getter(&self, scopes: Vec<String>) -> Box<dyn OAuthTokenGetter> {
        Box::new(self.new_scoped_token_getter(scopes))
    }

    /// Like [`Self::create_token_getter`], but the view is shared, so that a
    /// [`Weak`] to it can be given to an
    /// `OAuthTokenGetterProxy`. The weak pointer of the C++ `GetWeakPtr()` is
    /// `Rc::downgrade` of this value. The view is dropped with its last `Rc`.
    ///
    /// # Panics
    ///
    /// Panics in the same cases as [`Self::create_token_getter`].
    pub fn create_shared_token_getter(
        &self,
        scopes: Vec<String>,
    ) -> Rc<RefCell<dyn OAuthTokenGetter>> {
        Rc::new(RefCell::new(self.new_scoped_token_getter(scopes)))
    }

    fn new_scoped_token_getter(&self, scopes: Vec<String>) -> ScopedTokenGetter {
        let canonical_scopes = canonicalize_scopes(scopes);
        assert!(self.shared.credentials.is_service_account || canonical_scopes.is_empty());
        ScopedTokenGetter {
            manager: Rc::downgrade(&self.shared),
            scopes: canonical_scopes,
            alive: Rc::new(()),
        }
    }
}

#[cfg(test)]
mod tests;

/// `CanonicalizeScopes`: sorts the scopes and removes duplicates.
///
/// # Panics
///
/// Panics when a scope is empty (`CHECK`).
fn canonicalize_scopes(mut scopes: Vec<String>) -> Vec<String> {
    for scope in &scopes {
        assert!(!scope.is_empty());
    }
    scopes.sort();
    scopes.dedup();
    scopes
}
