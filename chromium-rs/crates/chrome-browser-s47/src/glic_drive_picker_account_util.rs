// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/host/glic_drive_picker_account_util.h` and
//! `.cc`: the checks that decide whether Chrome's Drive picker may be shown for
//! the account of the web client, and the watcher that reports when that
//! account stops being usable.
//!
//! `signin::IdentityManager` is not ported as a type that this crate can use:
//! the calls of this file are the [`IdentityManager`] trait, and the observer
//! calls are [`IdentityManagerObserver`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// Why Chrome's Drive picker cannot be used with the current profile account
/// state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrivePickerAccountError {
    /// Chrome has no signed-in primary account, or the primary account is missing
    /// a valid refresh token (e.g. sign-in paused).
    ChromeSignInRequired,
    /// The expected Gaia ID is empty or does not match the primary account.
    AccountMismatch,
    /// The primary account is absent from or signed out of the profile's Google
    /// cookie jar.
    WebSessionSignedOut,
}

/// The calls that this file makes on `signin::IdentityManager`.
pub trait IdentityManager {
    /// `GetPrimaryAccountInfo(consent)`.
    fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo;

    /// `HasAccountWithRefreshToken(account_id)`.
    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool;

    /// `HasAccountWithRefreshTokenInPersistentErrorState(account_id)`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;

    /// `GetAccountsInCookieJar()`. It may start a fetch of the cookie jar when
    /// the cached state is stale.
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;

    /// `ScopedObservation::Observe`: `observer` receives the events until it is
    /// removed.
    fn add_observer(&self, observer: Weak<dyn IdentityManagerObserver>);

    /// `ScopedObservation::Reset`: stops the events to `observer`.
    fn remove_observer(&self, observer: &Weak<dyn IdentityManagerObserver>);
}

/// The observer calls that the watcher receives: `signin::IdentityManager::Observer`.
pub trait IdentityManagerObserver {
    /// `OnPrimaryAccountChanged`. The event details are not read here.
    fn on_primary_account_changed(&self);

    /// `OnRefreshTokenRemovedForAccount`.
    fn on_refresh_token_removed_for_account(&self, account_id: &CoreAccountId);

    /// `OnErrorStateOfRefreshTokenUpdatedForAccount`.
    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        account_info: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    );

    /// `OnAccountsInCookieUpdated`.
    fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    );

    /// `OnAccountsCookieDeletedByUserAction`.
    fn on_accounts_cookie_deleted_by_user_action(&self);

    /// `OnIdentityManagerShutdown`.
    fn on_identity_manager_shutdown(&self);
}

/// Checks only the primary account, `expected_gaia` match, and refresh token
/// health, without inspecting the Gaia cookie jar (so callers on enabling
/// observer paths do not trigger `/ListAccounts` fetches).
pub fn check_drive_picker_primary_account(
    identity_manager: Option<&dyn IdentityManager>,
    expected_gaia: &GaiaId,
) -> Option<DrivePickerAccountError> {
    let Some(identity_manager) = identity_manager else {
        return Some(DrivePickerAccountError::ChromeSignInRequired);
    };
    let primary = identity_manager.get_primary_account_info(ConsentLevel::Signin);
    if primary.is_empty() || primary.gaia.empty() {
        return Some(DrivePickerAccountError::ChromeSignInRequired);
    }
    // The web client must be signed in as Chrome's primary account, since the
    // picker's OAuth token is minted for the primary account.
    if expected_gaia.empty() || *expected_gaia != primary.gaia {
        return Some(DrivePickerAccountError::AccountMismatch);
    }
    // Without a valid refresh token the picker's token fetch would fail.
    if !identity_manager.has_account_with_refresh_token(&primary.account_id)
        || identity_manager
            .has_account_with_refresh_token_in_persistent_error_state(&primary.account_id)
    {
        return Some(DrivePickerAccountError::ChromeSignInRequired);
    }
    None
}

/// Returns why Chrome's Drive picker must not be shown (or must be closed) for
/// the web client signed in as `expected_gaia`, or `None` if it may be shown.
/// The picker authenticates with the primary account's OAuth token, and the
/// Google Picker API loads files with the profile's Google cookies, so both the
/// primary account's refresh token and its web session must be healthy, and the
/// web client must be signed in to the same account.
///
/// Fails with `AccountMismatch` if `expected_gaia` is empty or does not match
/// the primary account's Gaia ID. Checks `identity_manager`'s current Gaia
/// cookie jar state when it is fresh.
pub fn check_drive_picker_account(
    identity_manager: Option<&dyn IdentityManager>,
    expected_gaia: &GaiaId,
) -> Option<DrivePickerAccountError> {
    let Some(identity_manager) = identity_manager else {
        return Some(DrivePickerAccountError::ChromeSignInRequired);
    };
    if let Some(error) = check_drive_picker_primary_account(Some(identity_manager), expected_gaia) {
        return Some(error);
    }
    check_cookie_jar(
        expected_gaia,
        &identity_manager.get_accounts_in_cookie_jar(),
    )
}

/// The cookie jar check of [`check_drive_picker_account`].
fn check_cookie_jar(
    expected_gaia: &GaiaId,
    cookie_info: &AccountsInCookieJarInfo,
) -> Option<DrivePickerAccountError> {
    // The Google Picker API loads files with the profile's Google cookies. Losing
    // the session while Glic is interactive should generally not be possible
    // because AuthController transitions Glic to its sign-in/verify error UI when
    // credentials break; this check is defense-in-depth for cases where web
    // cookies are cleared in another tab (or diverge from a legacy <webview>
    // partition) before Glic reloads.
    if cookie_info.are_accounts_fresh() {
        let primary_in_cookies = cookie_info
            .get_valid_signed_in_accounts()
            .iter()
            .any(|account| account.gaia_id == *expected_gaia);
        if !primary_in_cookies {
            return Some(DrivePickerAccountError::WebSessionSignedOut);
        }
    }
    None
}

/// The state of a [`DrivePickerAccountWatcher`] that is observing an identity
/// manager: the manager, and the observer that the manager calls.
struct Observation {
    source: Rc<dyn IdentityManager>,
    observer: Rc<dyn IdentityManagerObserver>,
}

/// The callback that a watcher runs once, with the reason.
type InvalidatedCallback = Box<dyn FnOnce(DrivePickerAccountError)>;

/// The state that the observer reaches through a weak pointer.
struct WatcherState {
    expected_gaia: GaiaId,
    on_account_invalidated: RefCell<Option<InvalidatedCallback>>,
    /// `observation_`: `None` after `Reset`, or when there is no identity manager.
    observation: RefCell<Option<Observation>>,
}

impl WatcherState {
    /// `observation_.GetSource()`.
    fn source(&self) -> Option<Rc<dyn IdentityManager>> {
        self.observation
            .borrow()
            .as_ref()
            .map(|observation| Rc::clone(&observation.source))
    }

    /// `observation_.Reset()`. The observation is dropped after the borrow ends.
    fn reset_observation(&self) {
        let observation = self.observation.borrow_mut().take();
        if let Some(observation) = observation {
            let weak = Rc::downgrade(&observation.observer);
            observation.source.remove_observer(&weak);
        }
    }

    /// `EvaluatePrimaryAccountAndToken`.
    fn evaluate_primary_account_and_token(&self) {
        let source = self.source();
        if let Some(reason) =
            check_drive_picker_primary_account(source.as_deref(), &self.expected_gaia)
        {
            self.report(reason);
        }
    }

    /// `Report`: runs the callback once. The observation ends first.
    fn report(&self, reason: DrivePickerAccountError) {
        if self.on_account_invalidated.borrow().is_none() {
            return;
        }
        self.reset_observation();
        let callback = self.on_account_invalidated.borrow_mut().take();
        if let Some(callback) = callback {
            callback(reason);
        }
    }

    fn on_primary_account_changed(&self) {
        self.evaluate_primary_account_and_token();
    }

    fn on_refresh_token_removed_for_account(&self) {
        self.evaluate_primary_account_and_token();
    }

    fn on_error_state_of_refresh_token_updated_for_account(&self) {
        self.evaluate_primary_account_and_token();
    }

    fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        // A failed /ListAccounts fetch says nothing about the session; ignore it.
        if error.state() != State::None {
            return;
        }
        let source = self.source();
        if let Some(reason) =
            check_drive_picker_primary_account(source.as_deref(), &self.expected_gaia)
        {
            self.report(reason);
            return;
        }
        if let Some(reason) = check_cookie_jar(&self.expected_gaia, accounts_in_cookie_jar_info) {
            self.report(reason);
        }
    }

    fn on_accounts_cookie_deleted_by_user_action(&self) {
        self.report(DrivePickerAccountError::WebSessionSignedOut);
    }

    fn on_identity_manager_shutdown(&self) {
        self.reset_observation();
    }
}

/// The observer that the identity manager calls. It holds the watcher state
/// weakly, so the manager does not keep the watcher alive.
struct WatcherObserver {
    state: Weak<WatcherState>,
}

impl IdentityManagerObserver for WatcherObserver {
    fn on_primary_account_changed(&self) {
        if let Some(state) = self.state.upgrade() {
            state.on_primary_account_changed();
        }
    }

    fn on_refresh_token_removed_for_account(&self, _account_id: &CoreAccountId) {
        if let Some(state) = self.state.upgrade() {
            state.on_refresh_token_removed_for_account();
        }
    }

    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        _account_info: &CoreAccountInfo,
        _error: &GoogleServiceAuthError,
        _token_operation_source: SourceForRefreshTokenOperation,
    ) {
        if let Some(state) = self.state.upgrade() {
            state.on_error_state_of_refresh_token_updated_for_account();
        }
    }

    fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        if let Some(state) = self.state.upgrade() {
            state.on_accounts_in_cookie_updated(accounts_in_cookie_jar_info, error);
        }
    }

    fn on_accounts_cookie_deleted_by_user_action(&self) {
        if let Some(state) = self.state.upgrade() {
            state.on_accounts_cookie_deleted_by_user_action();
        }
    }

    fn on_identity_manager_shutdown(&self) {
        if let Some(state) = self.state.upgrade() {
            state.on_identity_manager_shutdown();
        }
    }
}

/// While alive, watches for the primary account losing its web session or
/// refresh token, or changing, and runs `on_account_invalidated` once with the
/// reason.
///
/// Dropping the watcher stops the observation.
pub struct DrivePickerAccountWatcher {
    state: Rc<WatcherState>,
}

impl DrivePickerAccountWatcher {
    /// `expected_gaia` is the primary account's Gaia ID when the picker opened.
    pub fn new(
        identity_manager: Option<Rc<dyn IdentityManager>>,
        expected_gaia: GaiaId,
        on_account_invalidated: InvalidatedCallback,
    ) -> Self {
        let state = Rc::new(WatcherState {
            expected_gaia,
            on_account_invalidated: RefCell::new(Some(on_account_invalidated)),
            observation: RefCell::new(None),
        });
        if let Some(source) = identity_manager {
            let observer: Rc<dyn IdentityManagerObserver> = Rc::new(WatcherObserver {
                state: Rc::downgrade(&state),
            });
            let weak = Rc::downgrade(&observer);
            source.add_observer(weak);
            *state.observation.borrow_mut() = Some(Observation { source, observer });
        }
        Self { state }
    }

    /// `IdentityManager::Observer::OnPrimaryAccountChanged`.
    pub fn on_primary_account_changed(&self) {
        self.state.on_primary_account_changed();
    }

    /// `IdentityManager::Observer::OnRefreshTokenRemovedForAccount`.
    pub fn on_refresh_token_removed_for_account(&self, account_id: &CoreAccountId) {
        let _ = account_id;
        self.state.on_refresh_token_removed_for_account();
    }

    /// `IdentityManager::Observer::OnErrorStateOfRefreshTokenUpdatedForAccount`.
    pub fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        account_info: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        let _ = (account_info, error, token_operation_source);
        self.state
            .on_error_state_of_refresh_token_updated_for_account();
    }

    /// `IdentityManager::Observer::OnAccountsInCookieUpdated`.
    pub fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        self.state
            .on_accounts_in_cookie_updated(accounts_in_cookie_jar_info, error);
    }

    /// `IdentityManager::Observer::OnAccountsCookieDeletedByUserAction`.
    pub fn on_accounts_cookie_deleted_by_user_action(&self) {
        self.state.on_accounts_cookie_deleted_by_user_action();
    }

    /// `IdentityManager::Observer::OnIdentityManagerShutdown`.
    pub fn on_identity_manager_shutdown(&self) {
        self.state.on_identity_manager_shutdown();
    }
}

impl Drop for DrivePickerAccountWatcher {
    fn drop(&mut self) {
        self.state.reset_observation();
    }
}
