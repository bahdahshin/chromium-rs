// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_manager_core/account_upsertion_result.{h,cc}`.

use components_download_s1::account::Account;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// `AccountUpsertionResult::Status`. The values are persisted to logs, so they
/// are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Status {
    /// The account was added successfully.
    Success = 0,
    /// The dialog is already open.
    AlreadyInProgress = 1,
    /// User closed the dialog.
    CancelledByUser = 2,
    /// Network error.
    NetworkError = 3,
    /// Unexpected response (e.g., OAuth ID token identity mismatch or malformed
    /// response).
    UnexpectedResponse = 4,
    /// The sign-in was blocked by policy for this user.
    BlockedByPolicy = 5,
    /// Mojo remote to Account Manager is disconnected.
    MojoRemoteDisconnected = 6,
    /// Remote and receiver have incompatible Mojo versions.
    IncompatibleMojoVersions = 7,
}

impl Status {
    /// `kMaxValue`.
    pub const MAX_VALUE: Status = Status::IncompatibleMojoVersions;
}

/// The result of account addition request.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountUpsertionResult {
    status: Status,
    /// Set iff `status` is `Success`.
    account: Option<Account>,
    /// The error state is `None` unless `status` is `NetworkError`.
    error: GoogleServiceAuthError,
}

impl AccountUpsertionResult {
    /// Creates result with `status` different from `Success` and
    /// `NetworkError`. `account` is `None` and `error` is `None`.
    pub fn from_status(status: Status) -> Self {
        debug_assert_ne!(status, Status::Success);
        debug_assert_ne!(status, Status::NetworkError);
        Self::new(status, None, GoogleServiceAuthError::auth_error_none())
    }

    /// Creates result with `status` set to `Success`. `error` is `None`.
    pub fn from_account(account: &Account) -> Self {
        Self::new(
            Status::Success,
            Some(account.clone()),
            GoogleServiceAuthError::auth_error_none(),
        )
    }

    /// Creates result with `status` set to `NetworkError`. `account` is `None`,
    /// error state must not be `None`.
    pub fn from_error(error: &GoogleServiceAuthError) -> Self {
        debug_assert_ne!(error.state(), State::None);
        Self::new(Status::NetworkError, None, error.clone())
    }

    fn new(status: Status, account: Option<Account>, error: GoogleServiceAuthError) -> Self {
        debug_assert_eq!(account.is_some(), status == Status::Success);
        debug_assert!((error.state() == State::None) != (status == Status::NetworkError));
        Self {
            status,
            account,
            error,
        }
    }

    /// If `status` is `Success`, the reauthenticated/added account will be
    /// returned from `account`. Otherwise `account` will be `None`.
    pub fn status(&self) -> Status {
        self.status
    }

    /// The account that was added. Set iff `status` is set to `Success`.
    pub fn account(&self) -> Option<&Account> {
        self.account.as_ref()
    }

    /// The error state is `None` unless `status` is set to `NetworkError`.
    pub fn error(&self) -> &GoogleServiceAuthError {
        &self.error
    }
}

#[cfg(test)]
mod tests {
    use components_download_s1::account::AccountKey;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::*;

    fn account() -> Account {
        Account {
            key: AccountKey::from_gaia_id(&GaiaId::new("1234".to_owned())),
            raw_email: "user@example.com".to_owned(),
        }
    }

    #[test]
    fn from_status_has_no_account_and_no_error() {
        let result = AccountUpsertionResult::from_status(Status::CancelledByUser);
        assert_eq!(result.status(), Status::CancelledByUser);
        assert!(result.account().is_none());
        assert_eq!(result.error().state(), State::None);
    }

    #[test]
    fn from_account_is_success() {
        let account = account();
        let result = AccountUpsertionResult::from_account(&account);
        assert_eq!(result.status(), Status::Success);
        assert_eq!(result.account(), Some(&account));
        assert_eq!(result.error().state(), State::None);
    }

    #[test]
    fn from_error_is_network_error() {
        let error = GoogleServiceAuthError::from_service_error("network error");
        let result = AccountUpsertionResult::from_error(&error);
        assert_eq!(result.status(), Status::NetworkError);
        assert!(result.account().is_none());
        assert_eq!(result.error(), &error);
    }

    #[test]
    #[should_panic]
    fn from_status_rejects_success() {
        let _ = AccountUpsertionResult::from_status(Status::Success);
    }
}
