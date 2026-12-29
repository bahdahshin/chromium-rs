// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_util.{h,cc}`.

use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::{
    PasswordStoreBackendError, PasswordStoreBackendErrorType,
};
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_store::password_store_change::PasswordStoreChangeList;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;

/// `base::expected<std::optional<PasswordStoreChangeList>, PasswordStoreBackendError>`.
/// `Ok(None)` is the "no change list" result, `Err` the backend error.
pub type ChangesOrError = Result<Option<PasswordStoreChangeList>, PasswordStoreBackendError>;

/// The one method of `PasswordStoreInterface` that the functions of this file
/// call. The C++ takes the whole interface; the Rust takes this trait so that the
/// tests can use a stand-in. Every `PasswordStoreInterface` implements it.
pub trait StoreErrorSource {
    /// `PasswordStoreInterface::GetError()`.
    fn get_error(&self) -> ActionableError;
}

impl<T: PasswordStoreInterface + ?Sized> StoreErrorSource for T {
    fn get_error(&self) -> ActionableError {
        PasswordStoreInterface::get_error(self)
    }
}

/// `JoinPasswordStoreChanges`. Aggregates change lists without deduplication.
/// Stops at the first error or successful result containing nullopt, returning
/// that result. An empty input produces a successful result containing an empty
/// change list.
///
/// The C++ takes its input by const reference. The Rust takes it by value,
/// because `PasswordStoreChange` holds a `StoredCredential`, which is not
/// `Clone`. The moved lists are concatenated in order.
pub fn join_password_store_changes(changes_to_join: Vec<ChangesOrError>) -> ChangesOrError {
    let mut joined_changes = PasswordStoreChangeList::new();
    for changes_or_error in changes_to_join {
        let changes = changes_or_error?;
        let Some(changes) = changes else {
            return Ok(None);
        };
        joined_changes.extend(changes);
    }
    Ok(Some(joined_changes))
}

/// `GetLoginsOrEmptyListOnFailure`. Returns the logins if `result` holds them, or
/// an empty list if it holds an error.
pub fn get_logins_or_empty_list_on_failure(
    result: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
) -> Vec<StoredCredential> {
    result.unwrap_or_default()
}

/// `ConvertPasswordToUniquePtr`. Wraps all password forms in the provided
/// vector in a unique pointer (`Box`).
pub fn convert_password_to_unique_ptr(forms: Vec<PasswordForm>) -> Vec<Box<PasswordForm>> {
    forms.into_iter().map(Box::new).collect()
}

/// `BackendErrorToActionableError`. Returns whether the backend error is
/// actionable.
pub fn backend_error_to_actionable_error(error: PasswordStoreBackendErrorType) -> ActionableError {
    match error {
        PasswordStoreBackendErrorType::Uncategorized => ActionableError::Inactionable,
        PasswordStoreBackendErrorType::Cancelled => ActionableError::InactionableTemporaryError,
        PasswordStoreBackendErrorType::AuthErrorResolvable
        | PasswordStoreBackendErrorType::AuthErrorUnresolvable => ActionableError::SignInNeeded,
        PasswordStoreBackendErrorType::KeyRetrievalRequired
        | PasswordStoreBackendErrorType::EmptySecurityDomain
        | PasswordStoreBackendErrorType::IrretrievableSecurityDomain => {
            ActionableError::TrustedVaultKeyNeeded
        }
        PasswordStoreBackendErrorType::KeychainError => ActionableError::KeychainError,
        PasswordStoreBackendErrorType::NeedsPassphrase => ActionableError::NeedsPassphrase,
    }
}

/// `IsAbleToSavePasswords`. Returns true if saving is allowed with `error`. This
/// typically means there is no error or the error is retriable.
pub fn is_able_to_save_passwords(error: ActionableError) -> bool {
    match error {
        ActionableError::NoError | ActionableError::InactionableTemporaryError => true,
        ActionableError::Inactionable
        | ActionableError::SignInNeeded
        | ActionableError::KeychainError
        | ActionableError::NeedsPassphrase
        | ActionableError::TrustedVaultKeyNeeded => false,
    }
}

/// `GetActionableErrorFromPasswordStores`. Returns the ActionableError for the
/// given account and profile password stores. Only returns profile errors if
/// there aren't any account store errors.
pub fn get_actionable_error_from_password_stores(
    account_store: Option<&dyn StoreErrorSource>,
    profile_store: Option<&dyn StoreErrorSource>,
) -> ActionableError {
    let mut error = ActionableError::NoError;
    if let Some(account_store) = account_store {
        error = account_store.get_error();
    }
    if error == ActionableError::NoError {
        if let Some(profile_store) = profile_store {
            error = profile_store.get_error();
        }
    }
    error
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
    use components_password_manager_s4::browser::password_store::password_store_change::{
        ChangeType, PasswordStoreChange,
    };

    use super::*;

    /// A change of the given type on a credential with the given signon realm,
    /// so that the tests can tell the changes apart.
    fn change(change_type: ChangeType, signon_realm: &str) -> PasswordStoreChange {
        let credential = StoredCredential {
            signon_realm: signon_realm.to_owned(),
            ..Default::default()
        };
        PasswordStoreChange::new(change_type, credential)
    }

    /// The change type and the signon realm of each change, in order.
    fn change_keys(list: &PasswordStoreChangeList) -> Vec<(ChangeType, String)> {
        list.iter()
            .map(|c| (c.change_type(), c.credential().signon_realm.clone()))
            .collect()
    }

    /// A store that answers `get_error` with the value the test sets. It stands
    /// in for `MockPasswordStoreInterface`, which only needs `GetError`.
    struct FakeStore {
        error: Cell<ActionableError>,
    }

    impl FakeStore {
        fn new(error: ActionableError) -> Self {
            Self {
                error: Cell::new(error),
            }
        }
    }

    impl StoreErrorSource for FakeStore {
        fn get_error(&self) -> ActionableError {
            self.error.get()
        }
    }

    #[test]
    fn join_changes_preserves_empty_and_unknown_results() {
        assert!(matches!(
            join_password_store_changes(vec![]),
            Ok(Some(list)) if list.is_empty()
        ));
        assert!(matches!(
            join_password_store_changes(vec![Ok(Some(Vec::new()))]),
            Ok(Some(list)) if list.is_empty()
        ));
        assert!(matches!(
            join_password_store_changes(vec![Ok(None)]),
            Ok(None)
        ));
        assert!(matches!(
            join_password_store_changes(vec![Ok(Some(Vec::new())), Ok(None)]),
            Ok(None)
        ));
    }

    #[test]
    fn join_changes_preserves_order() {
        let results = vec![
            Ok(Some(vec![change(ChangeType::Add, "https://a.example/")])),
            Ok(Some(Vec::new())),
            Ok(Some(vec![change(ChangeType::Remove, "https://b.example/")])),
        ];
        let joined = join_password_store_changes(results);
        let Ok(Some(joined)) = joined else {
            panic!("expected a joined list");
        };
        assert_eq!(
            change_keys(&joined),
            vec![
                (ChangeType::Add, "https://a.example/".to_owned()),
                (ChangeType::Remove, "https://b.example/".to_owned()),
            ]
        );
    }

    #[test]
    fn join_changes_preserves_first_error_and_its_details() {
        let first_error =
            PasswordStoreBackendError::new(PasswordStoreBackendErrorType::AuthErrorResolvable);
        let second_error =
            PasswordStoreBackendError::new(PasswordStoreBackendErrorType::Uncategorized);
        let results = vec![Ok(Some(Vec::new())), Err(first_error), Err(second_error)];
        assert_eq!(join_password_store_changes(results), Err(first_error));
    }

    #[test]
    fn join_changes_stops_at_first_unknown_result_or_error() {
        let error = PasswordStoreBackendError::new(PasswordStoreBackendErrorType::Uncategorized);
        assert!(matches!(
            join_password_store_changes(vec![Ok(None), Err(error)]),
            Ok(None)
        ));
        assert_eq!(
            join_password_store_changes(vec![Err(error), Ok(None)]),
            Err(error)
        );
    }

    #[test]
    fn account_store_error() {
        let account_store = FakeStore::new(ActionableError::TrustedVaultKeyNeeded);
        let profile_store = FakeStore::new(ActionableError::NoError);
        assert_eq!(
            get_actionable_error_from_password_stores(Some(&account_store), Some(&profile_store)),
            ActionableError::TrustedVaultKeyNeeded
        );
    }

    #[test]
    fn profile_store_error() {
        let account_store = FakeStore::new(ActionableError::NoError);
        let profile_store = FakeStore::new(ActionableError::TrustedVaultKeyNeeded);
        // Account store is clean.
        assert_eq!(
            get_actionable_error_from_password_stores(Some(&account_store), Some(&profile_store)),
            ActionableError::TrustedVaultKeyNeeded
        );
        // Account store is null.
        assert_eq!(
            get_actionable_error_from_password_stores(None, Some(&profile_store)),
            ActionableError::TrustedVaultKeyNeeded
        );
    }

    #[test]
    fn account_store_precedence() {
        let account_store = FakeStore::new(ActionableError::TrustedVaultKeyNeeded);
        let profile_store = FakeStore::new(ActionableError::SignInNeeded);
        assert_eq!(
            get_actionable_error_from_password_stores(Some(&account_store), Some(&profile_store)),
            ActionableError::TrustedVaultKeyNeeded
        );
        account_store.error.set(ActionableError::SignInNeeded);
        profile_store
            .error
            .set(ActionableError::TrustedVaultKeyNeeded);
        assert_eq!(
            get_actionable_error_from_password_stores(Some(&account_store), Some(&profile_store)),
            ActionableError::SignInNeeded
        );
    }

    #[test]
    fn no_error() {
        let account_store = FakeStore::new(ActionableError::NoError);
        let profile_store = FakeStore::new(ActionableError::NoError);
        assert_eq!(
            get_actionable_error_from_password_stores(Some(&account_store), Some(&profile_store)),
            ActionableError::NoError
        );
        assert_eq!(
            get_actionable_error_from_password_stores(None, None),
            ActionableError::NoError
        );
    }

    #[test]
    fn maps_each_backend_error_type() {
        use PasswordStoreBackendErrorType as T;
        assert_eq!(
            backend_error_to_actionable_error(T::Uncategorized),
            ActionableError::Inactionable
        );
        assert_eq!(
            backend_error_to_actionable_error(T::Cancelled),
            ActionableError::InactionableTemporaryError
        );
        assert_eq!(
            backend_error_to_actionable_error(T::AuthErrorResolvable),
            ActionableError::SignInNeeded
        );
        assert_eq!(
            backend_error_to_actionable_error(T::AuthErrorUnresolvable),
            ActionableError::SignInNeeded
        );
        assert_eq!(
            backend_error_to_actionable_error(T::KeyRetrievalRequired),
            ActionableError::TrustedVaultKeyNeeded
        );
        assert_eq!(
            backend_error_to_actionable_error(T::EmptySecurityDomain),
            ActionableError::TrustedVaultKeyNeeded
        );
        assert_eq!(
            backend_error_to_actionable_error(T::IrretrievableSecurityDomain),
            ActionableError::TrustedVaultKeyNeeded
        );
        assert_eq!(
            backend_error_to_actionable_error(T::KeychainError),
            ActionableError::KeychainError
        );
        assert_eq!(
            backend_error_to_actionable_error(T::NeedsPassphrase),
            ActionableError::NeedsPassphrase
        );
    }
}
