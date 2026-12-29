// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`SigninErrorController`], ported from
//! `signin_error_controller_unittest.cc`.
//!
//! The C++ tests drive a real identity manager through
//! `IdentityTestEnvironment`. That environment is not available outside
//! `components/signin/`, so these tests use [`FakeIdentityManager`], which
//! implements [`ErrorStateSource`] over the same state.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use super::*;
use google_apis_gaia_s1::google_service_auth_error::{
    InvalidGaiaCredentialsReason, ScopeLimitedUnrecoverableErrorReason,
};
use net_base_s2::net_error_list::ERR_FAILED;

/// `kPrimaryAccountEmail` and the other emails of the C++ test.
const PRIMARY_ACCOUNT_EMAIL: &str = "primary@example.com";
const TEST_EMAIL: &str = "me@test.com";
const OTHER_TEST_EMAIL: &str = "you@test.com";

/// `IdentityTestEnvironment`, reduced to the state the controller reads.
#[derive(Default)]
struct FakeIdentityManager {
    primary: RefCell<CoreAccountId>,
    /// The accounts with a refresh token, in the order they were added.
    accounts: RefCell<Vec<CoreAccountId>>,
    errors: RefCell<BTreeMap<CoreAccountId, GoogleServiceAuthError>>,
}

impl FakeIdentityManager {
    /// `MakeAccountAvailable`. The C++ environment does not notify the
    /// controller here, so this does not either.
    fn make_account_available(&self, email: &str) -> CoreAccountId {
        let id = CoreAccountId::from_email(email);
        self.accounts.borrow_mut().push(id.clone());
        id
    }

    /// `MakePrimaryAccountAvailable` with `ConsentLevel::kSignin`.
    fn make_primary_account_available(&self, email: &str) -> CoreAccountId {
        let id = self.make_account_available(email);
        *self.primary.borrow_mut() = id.clone();
        id
    }

    /// `UpdatePersistentErrorOfRefreshTokenForAccount`: sets the error and
    /// notifies the controller the way the identity manager does.
    fn update_persistent_error(
        &self,
        controller: &mut SigninErrorController<'_, Self>,
        account_id: &CoreAccountId,
        error: GoogleServiceAuthError,
    ) {
        self.errors.borrow_mut().insert(account_id.clone(), error);
        controller.on_error_state_of_refresh_token_updated_for_account();
        controller.on_end_batch_of_refresh_token_state_changes();
    }
}

impl ErrorStateSource for FakeIdentityManager {
    fn primary_account_id(&self) -> CoreAccountId {
        self.primary.borrow().clone()
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.errors
            .borrow()
            .get(account_id)
            .is_some_and(GoogleServiceAuthError::is_persistent_error)
    }

    fn error_state_of_refresh_token_for_account(
        &self,
        account_id: &CoreAccountId,
    ) -> GoogleServiceAuthError {
        self.errors
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_else(GoogleServiceAuthError::auth_error_none)
    }

    fn accounts_with_refresh_tokens(&self) -> Vec<CoreAccountId> {
        self.accounts.borrow().clone()
    }
}

/// `MockSigninErrorControllerObserver`, counting the `OnErrorChanged` calls.
#[derive(Default)]
struct CountingObserver {
    calls: Cell<usize>,
}

impl SigninErrorControllerObserver for CountingObserver {
    fn on_error_changed(&self) {
        self.calls.set(self.calls.get() + 1);
    }
}

/// `FromInvalidGaiaCredentialsReason(UNKNOWN)`.
fn invalid_credentials() -> GoogleServiceAuthError {
    GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    )
}

fn none() -> GoogleServiceAuthError {
    GoogleServiceAuthError::auth_error_none()
}

#[test]
fn single_account() {
    let identity = FakeIdentityManager::default();
    let observer = Rc::new(CountingObserver::default());
    let observer_dyn: Rc<dyn SigninErrorControllerObserver> = observer.clone();
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    controller.add_observer(&observer_dyn);

    assert!(!controller.has_error());
    assert_eq!(observer.calls.get(), 0);

    // `MakeAccountAvailable` does not update the controller.
    let test_account_id = identity.make_account_available(TEST_EMAIL);
    assert_eq!(observer.calls.get(), 0);

    let error1 = invalid_credentials();
    identity.update_persistent_error(&mut controller, &test_account_id, error1.clone());
    assert!(controller.has_error());
    assert!(controller.auth_error() == &error1);
    assert_eq!(observer.calls.get(), 1);
    observer.calls.set(0);

    let error2 = GoogleServiceAuthError::create_account_not_found();
    identity.update_persistent_error(&mut controller, &test_account_id, error2.clone());
    assert!(controller.has_error());
    assert!(controller.auth_error() == &error2);
    assert_eq!(observer.calls.get(), 1);
    observer.calls.set(0);

    identity.update_persistent_error(&mut controller, &test_account_id, none());
    assert!(!controller.has_error());
    assert!(controller.auth_error() == &none());
    assert_eq!(observer.calls.get(), 1);
    controller.remove_observer(&observer_dyn);
}

#[test]
fn account_transition_any_account() {
    let identity = FakeIdentityManager::default();
    let test_account_id = identity.make_account_available(TEST_EMAIL);
    let other_test_account_id = identity.make_account_available(OTHER_TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    assert!(!controller.has_error());

    identity.update_persistent_error(&mut controller, &test_account_id, invalid_credentials());
    identity.update_persistent_error(&mut controller, &other_test_account_id, none());
    assert!(controller.has_error());
    assert_eq!(controller.error_account_id(), &test_account_id);

    // Resolving the error makes the menu item go away.
    identity.update_persistent_error(&mut controller, &test_account_id, none());
    assert!(!controller.has_error());
}

#[test]
fn unconsented_primary_account() {
    let identity = FakeIdentityManager::default();
    let test_account_id = identity.make_primary_account_available(TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    assert!(!controller.has_error());

    identity.update_persistent_error(&mut controller, &test_account_id, invalid_credentials());
    assert!(controller.has_error());
    assert_eq!(controller.error_account_id(), &test_account_id);

    identity.update_persistent_error(&mut controller, &test_account_id, none());
    assert!(!controller.has_error());
}

#[test]
fn auth_status_enumerate_all_errors() {
    let identity = FakeIdentityManager::default();
    let test_account_id = identity.make_account_available(TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);

    // The non-deprecated errors of the C++ table, except DEVICE_MANAGEMENT_ERROR.
    let table = [
        none(),
        invalid_credentials(),
        GoogleServiceAuthError::create_account_not_found(),
        GoogleServiceAuthError::from_connection_error(ERR_FAILED),
        GoogleServiceAuthError::from_service_unavailable(""),
        GoogleServiceAuthError::create_request_canceled(),
        GoogleServiceAuthError::from_unexpected_service_response(""),
        GoogleServiceAuthError::from_service_error(""),
        GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
            ScopeLimitedUnrecoverableErrorReason::InvalidScope,
        ),
        GoogleServiceAuthError::from_token_binding_challenge(""),
    ];
    for error in table {
        if error.is_transient_error() || error.is_scope_persistent_error() {
            // Only non scope persistent errors or non-errors are reported.
            continue;
        }
        identity.update_persistent_error(&mut controller, &test_account_id, error.clone());
        assert_eq!(controller.has_error(), error.is_persistent_error());
        if error.is_persistent_error() {
            assert_eq!(controller.auth_error().state(), error.state());
            assert_eq!(controller.error_account_id(), &test_account_id);
        } else {
            assert_eq!(controller.auth_error().state(), State::None);
            assert_eq!(controller.error_account_id(), &CoreAccountId::default());
        }
    }
}

#[test]
fn auth_status_change() {
    let identity = FakeIdentityManager::default();
    let test_account_id = identity.make_account_available(TEST_EMAIL);
    let other_test_account_id = identity.make_account_available(OTHER_TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    assert!(!controller.has_error());

    // Set an error for other_test_account_id.
    identity.update_persistent_error(&mut controller, &test_account_id, none());
    identity.update_persistent_error(
        &mut controller,
        &other_test_account_id,
        invalid_credentials(),
    );
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &other_test_account_id);

    // Change the error for other_test_account_id.
    identity.update_persistent_error(
        &mut controller,
        &other_test_account_id,
        GoogleServiceAuthError::from_service_error(""),
    );
    assert_eq!(controller.auth_error().state(), State::ServiceError);
    assert_eq!(controller.error_account_id(), &other_test_account_id);

    // Set the error for test_account_id. Nothing should change.
    identity.update_persistent_error(
        &mut controller,
        &test_account_id,
        GoogleServiceAuthError::from_unexpected_service_response(""),
    );
    assert_eq!(controller.auth_error().state(), State::ServiceError);
    assert_eq!(controller.error_account_id(), &other_test_account_id);

    // Clear the error for other_test_account_id, so test_account_id's error is used.
    identity.update_persistent_error(&mut controller, &other_test_account_id, none());
    assert_eq!(
        controller.auth_error().state(),
        State::UnexpectedServiceResponse
    );
    assert_eq!(controller.error_account_id(), &test_account_id);

    // Clear the remaining error.
    identity.update_persistent_error(&mut controller, &test_account_id, none());
    assert!(!controller.has_error());
}

#[test]
fn primary_account_errors_are_preferred_to_secondary_account_errors() {
    let identity = FakeIdentityManager::default();
    let primary_account_id = identity.make_primary_account_available(PRIMARY_ACCOUNT_EMAIL);
    let secondary_account_id = identity.make_account_available(TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    assert!(!controller.has_error());

    // Set an error for the Secondary Account.
    identity.update_persistent_error(
        &mut controller,
        &secondary_account_id,
        invalid_credentials(),
    );
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &secondary_account_id);

    // Set an error for the Primary Account. This overrides the previous error.
    identity.update_persistent_error(&mut controller, &primary_account_id, invalid_credentials());
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &primary_account_id);

    // Clear the Primary Account error. The Secondary Account error is returned again.
    identity.update_persistent_error(&mut controller, &primary_account_id, none());
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &secondary_account_id);

    // Clear the Secondary Account error too. All errors are gone.
    identity.update_persistent_error(&mut controller, &secondary_account_id, none());
    assert!(!controller.has_error());
}

#[test]
fn primary_account_errors_are_sticky() {
    let identity = FakeIdentityManager::default();
    let primary_account_id = identity.make_primary_account_available(PRIMARY_ACCOUNT_EMAIL);
    let secondary_account_id = identity.make_account_available(TEST_EMAIL);
    let mut controller = SigninErrorController::new(AccountMode::AnyAccount, &identity);
    assert!(!controller.has_error());

    // Set an error for the Primary Account.
    identity.update_persistent_error(&mut controller, &primary_account_id, invalid_credentials());
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &primary_account_id);

    // Set an error for the Secondary Account. The Primary Account error sticks.
    identity.update_persistent_error(
        &mut controller,
        &secondary_account_id,
        invalid_credentials(),
    );
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &primary_account_id);

    // Clear the Primary Account error. The Secondary Account error is returned.
    identity.update_persistent_error(&mut controller, &primary_account_id, none());
    assert_eq!(
        controller.auth_error().state(),
        State::InvalidGaiaCredentials
    );
    assert_eq!(controller.error_account_id(), &secondary_account_id);

    // Clear the Secondary Account error too. All errors are gone.
    identity.update_persistent_error(&mut controller, &secondary_account_id, none());
    assert!(!controller.has_error());
}
