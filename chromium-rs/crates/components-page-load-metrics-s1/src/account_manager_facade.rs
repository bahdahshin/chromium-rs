// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_manager_core/account_manager_facade.{h,cc}`.
//!
//! `AccountManagerFacade` is an interface. The C++ observers are raw pointers
//! that the facade does not own, so they are `Weak` here. The OAuth2 token
//! fetcher and consumer are in another crate that this one does not depend
//! on, so they are associated types of the trait.

use std::rc::Weak;

use components_download_s1::account::{Account, AccountKey};
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// The callback of `get_accounts`.
pub type AccountsCallback = Box<dyn FnOnce(&[Account])>;

/// `AccountManagerFacade::Observer`. The methods take `&self`: an observer
/// that changes its state keeps the state in a cell.
pub trait AccountManagerFacadeObserver {
    /// Invoked when an account is added or updated.
    fn on_account_upserted(&self, account: &Account);

    /// Invoked when an account is removed.
    fn on_account_removed(&self, account: &Account);

    /// Invoked when the error state associated with an account changes.
    fn on_auth_error_changed(&self, account: &AccountKey, error: &GoogleServiceAuthError);
}

/// `AccountManagerFacade`: an interface to talk to `AccountManager`.
pub trait AccountManagerFacade {
    /// The consumer that `create_access_token_fetcher` gets.
    type AccessTokenConsumer: ?Sized;
    /// The fetcher that `create_access_token_fetcher` returns.
    type AccessTokenFetcher;

    /// Registers an observer. Ensures the observer wasn't already registered.
    fn add_observer(&mut self, observer: Weak<dyn AccountManagerFacadeObserver>);

    /// Unregisters an observer that was registered using `add_observer`.
    fn remove_observer(&mut self, observer: &Weak<dyn AccountManagerFacadeObserver>);

    /// Gets the list of accounts in Account Manager. If the remote side doesn't
    /// support this call, an empty list of accounts will be returned.
    fn get_accounts(&self, callback: AccountsCallback);

    /// If `account` is in an error state (for example, if the refresh token is
    /// known to be invalid), `callback` will get the corresponding
    /// `GoogleServiceAuthError`. If there's no known persistent error for
    /// `account`, `callback` will receive `GoogleServiceAuthError` with `None`
    /// state (Note: fetching an access token might still fail in this case).
    fn get_persistent_error_for_account(
        &self,
        account: &AccountKey,
        callback: Box<dyn FnOnce(&GoogleServiceAuthError)>,
    );

    /// Creates an access token fetcher for `account`.
    /// Currently, `account` must be a Gaia account.
    fn create_access_token_fetcher(
        &self,
        account: &AccountKey,
        consumer: &Self::AccessTokenConsumer,
    ) -> Self::AccessTokenFetcher;

    /// Reports an `error` for `account`.
    /// `account` must be a valid Gaia account known to Account Manager.
    /// Setting the error `state` as `None` resets the error state for `account`.
    fn report_auth_error(&self, account: &AccountKey, error: &GoogleServiceAuthError);

    /// Adds or updates an account programmatically without user interaction.
    /// Should only be used in tests.
    fn upsert_account_for_testing(&self, account: &Account, token_value: &str);

    /// Removes an account programmatically without user interaction. Should
    /// only be used in tests.
    fn remove_account_for_testing(&self, account: &AccountKey);
}
