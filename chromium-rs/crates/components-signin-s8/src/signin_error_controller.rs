// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/signin_error_controller.{h,cc}`.
//!
//! The controller reads the refresh-token error states of an identity manager.
//! The C++ class observes `signin::IdentityManager` itself. The Rust
//! `IdentityManager` has no observer list that this crate can subscribe to, so
//! the caller forwards the three notifications that the C++ class handles to
//! [`SigninErrorController::on_end_batch_of_refresh_token_state_changes`],
//! [`SigninErrorController::on_error_state_of_refresh_token_updated_for_account`]
//! and [`SigninErrorController::on_primary_account_changed`].

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::signin_metrics::log_auth_error;
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// `SigninErrorController::AccountMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountMode {
    /// The controller monitors all the accounts. When multiple accounts are in
    /// an error state, only one of the errors is reported.
    AnyAccount,
    /// Only errors on the primary account are reported. The primary account
    /// must have sync consent. Other accounts are ignored.
    PrimaryAccount,
}

/// The part of `signin::IdentityManager` that the controller reads.
pub trait ErrorStateSource {
    /// `IdentityManager::GetPrimaryAccountId(ConsentLevel::kSignin)`.
    fn primary_account_id(&self) -> CoreAccountId;

    /// `IdentityManager::HasAccountWithRefreshTokenInPersistentErrorState`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;

    /// `IdentityManager::GetErrorStateOfRefreshTokenForAccount`.
    fn error_state_of_refresh_token_for_account(
        &self,
        account_id: &CoreAccountId,
    ) -> GoogleServiceAuthError;

    /// The IDs of the accounts with a refresh token, from
    /// `IdentityManager::GetAccountsWithRefreshTokens`.
    fn accounts_with_refresh_tokens(&self) -> Vec<CoreAccountId>;
}

impl<S: IdentityManagerServices> ErrorStateSource for IdentityManager<S> {
    fn primary_account_id(&self) -> CoreAccountId {
        self.get_primary_account_id(ConsentLevel::Signin)
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        IdentityManager::has_account_with_refresh_token_in_persistent_error_state(self, account_id)
    }

    fn error_state_of_refresh_token_for_account(
        &self,
        account_id: &CoreAccountId,
    ) -> GoogleServiceAuthError {
        IdentityManager::get_error_state_of_refresh_token_for_account(self, account_id)
    }

    fn accounts_with_refresh_tokens(&self) -> Vec<CoreAccountId> {
        IdentityManager::get_accounts_with_refresh_tokens(self)
            .into_iter()
            .map(|account_info| account_info.account_id)
            .collect()
    }
}

/// `SigninErrorController::Observer`.
pub trait SigninErrorControllerObserver {
    /// Called when an error arises or changes.
    fn on_error_changed(&self);
}

/// Keeps track of auth errors and exposes them to observers in the UI.
///
/// Errors are discovered through the identity manager, by tracking the error
/// states of either the primary account only, or all accounts, depending on the
/// [`AccountMode`].
pub struct SigninErrorController<'a, I: ErrorStateSource> {
    account_mode: AccountMode,
    identity_manager: &'a I,
    observing: bool,
    /// The account that generated the last auth error.
    error_account_id: CoreAccountId,
    /// The last detected auth error.
    auth_error: GoogleServiceAuthError,
    observers: ObserverList<dyn SigninErrorControllerObserver>,
}

impl<'a, I: ErrorStateSource> SigninErrorController<'a, I> {
    /// `SigninErrorController::SigninErrorController`. Updates the error state
    /// at once.
    pub fn new(mode: AccountMode, identity_manager: &'a I) -> Self {
        let mut controller = Self {
            account_mode: mode,
            identity_manager,
            observing: true,
            error_account_id: CoreAccountId::default(),
            auth_error: GoogleServiceAuthError::auth_error_none(),
            observers: ObserverList::default(),
        };
        controller.update();
        controller
    }

    /// `SigninErrorController::Shutdown`: stops observing the identity manager.
    ///
    /// # Panics
    ///
    /// Panics if the controller is not observing, as the C++ `DCHECK` does.
    pub fn shutdown(&mut self) {
        assert!(
            self.observing,
            "the controller is observing the identity manager"
        );
        self.observing = false;
    }

    /// `SigninErrorController::HasError`. True if there is an error worth
    /// elevating to the user. In `AnyAccount` mode the error can be for any
    /// account, see [`Self::error_account_id`].
    ///
    /// # Panics
    ///
    /// Panics if the error is transient, as the C++ `DCHECK` does.
    pub fn has_error(&self) -> bool {
        assert!(
            !self.auth_error.is_transient_error(),
            "a transient error is not reported"
        );
        self.auth_error.state() != State::None
    }

    /// `SigninErrorController::AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn SigninErrorControllerObserver>) {
        self.observers.add(observer);
    }

    /// `SigninErrorController::RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn SigninErrorControllerObserver>) {
        self.observers.remove(observer);
    }

    /// `SigninErrorController::error_account_id`.
    pub fn error_account_id(&self) -> &CoreAccountId {
        &self.error_account_id
    }

    /// `SigninErrorController::auth_error`.
    pub fn auth_error(&self) -> &GoogleServiceAuthError {
        &self.auth_error
    }

    /// `IdentityManager::Observer::OnEndBatchOfRefreshTokenStateChanges`.
    pub fn on_end_batch_of_refresh_token_state_changes(&mut self) {
        self.update();
    }

    /// `IdentityManager::Observer::OnErrorStateOfRefreshTokenUpdatedForAccount`.
    pub fn on_error_state_of_refresh_token_updated_for_account(&mut self) {
        self.update();
    }

    /// `IdentityManager::Observer::OnPrimaryAccountChanged`.
    /// `signin_event_occurred` is true when the change event for
    /// `ConsentLevel::kSignin` is not of type `kNone`.
    pub fn on_primary_account_changed(&mut self, signin_event_occurred: bool) {
        if !signin_event_occurred {
            return;
        }
        // Ignore updates to the primary account if not in PRIMARY_ACCOUNT mode.
        if self.account_mode != AccountMode::PrimaryAccount {
            return;
        }
        self.update();
    }

    /// `SigninErrorController::Update`: finds the error to report, and notifies
    /// the observers if it changed.
    fn update(&mut self) {
        let prev_error_state = self.auth_error.state();
        let prev_account_id = self.error_account_id.clone();
        let mut error_changed = false;

        let primary_account_id = self.identity_manager.primary_account_id();
        if self
            .identity_manager
            .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id)
        {
            // Prioritize Primary Account errors over everything else.
            self.auth_error = self
                .identity_manager
                .error_state_of_refresh_token_for_account(&primary_account_id);
            assert!(
                self.auth_error.is_persistent_error(),
                "the primary account error is persistent"
            );
            self.error_account_id = primary_account_id;
            error_changed = true;
        } else if self.account_mode != AccountMode::PrimaryAccount {
            // Additionally, check for Secondary Account errors, if we are not in
            // `AccountMode::PrimaryAccount` mode.
            error_changed = self.update_secondary_account_errors(
                &primary_account_id,
                &prev_account_id,
                prev_error_state,
            );
        }

        if !error_changed && prev_error_state != State::None {
            // No provider reported an error, so clear the error we have now.
            self.auth_error = GoogleServiceAuthError::auth_error_none();
            self.error_account_id = CoreAccountId::default();
            error_changed = true;
        }
        if !error_changed {
            return;
        }
        if self.auth_error.state() == prev_error_state && self.error_account_id == prev_account_id {
            // Only fire notification if the auth error state or account were updated.
            return;
        }

        log_auth_error(&self.auth_error);
        self.observers
            .notify(|observer| observer.on_error_changed());
    }

    /// `SigninErrorController::UpdateSecondaryAccountErrors`. Returns true if an
    /// error was found in a secondary account.
    ///
    /// # Panics
    ///
    /// Panics in `PrimaryAccount` mode, as the C++ `DCHECK` does.
    fn update_secondary_account_errors(
        &mut self,
        primary_account_id: &CoreAccountId,
        prev_account_id: &CoreAccountId,
        prev_error_state: State,
    ) -> bool {
        assert_ne!(
            self.account_mode,
            AccountMode::PrimaryAccount,
            "secondary errors are not read in primary account mode"
        );
        // Find an error among the accounts. If `auth_error` has an actionable error
        // state and some account has a similar error and account id, use that
        // error. Otherwise, just take the first actionable error we find.
        let mut error_changed = false;
        for account_id in self.identity_manager.accounts_with_refresh_tokens() {
            // Ignore the Primary Account. We are only interested in Secondary
            // Accounts.
            if &account_id == primary_account_id {
                continue;
            }
            if !self
                .identity_manager
                .has_account_with_refresh_token_in_persistent_error_state(&account_id)
            {
                continue;
            }
            let error = self
                .identity_manager
                .error_state_of_refresh_token_for_account(&account_id);
            // The identity manager only reports persistent errors.
            assert!(
                error.is_persistent_error(),
                "the identity manager reports persistent errors"
            );

            // Prioritize this error if it matches the previous `auth_error`.
            if error.state() == prev_error_state && &account_id == prev_account_id {
                // The previous error for the previous account still exists. This
                // error is preferred to avoid UI churn, so `auth_error` and
                // `error_account_id` must be updated to match the previous state.
                self.auth_error = error;
                self.error_account_id = account_id;
                error_changed = true;
                break;
            }
            // Use this error if we have not found one already, but keep looking for
            // the previous `auth_error` in case there is a match elsewhere.
            if !error_changed {
                self.auth_error = error;
                self.error_account_id = account_id;
                error_changed = true;
            }
        }
        error_changed
    }
}

#[cfg(test)]
mod tests;
