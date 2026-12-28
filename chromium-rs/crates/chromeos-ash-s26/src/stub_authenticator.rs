// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/stub_authenticator.{h,cc}`.
//!
//! `StubAuthenticator` is an authenticator for tests and the stub login. It
//! accepts the expected credentials and answers requests with the action that
//! is set for them. Its results are posted to a task queue, as the C++ posts
//! them to its task runner.
//!
//! The C++ class is reference-counted, and each posted task holds a reference
//! to it. Here [`StubAuthenticator::new`] returns an `Rc`, and each task holds a
//! strong `Rc` too, so the object lives until its posted tasks have run.
//!
//! Differences from the C++:
//!
//! - The key transform takes the `crypto_s1::primitives::Primitives` as an
//!   argument of [`StubAuthenticator::new`].
//! - A credential mismatch in `AuthenticateToLogin` reports the
//!   `CredentialsRejectedByServer` error through
//!   `AuthFailure::from_network_auth_failure`, as the C++ does. A mismatch in
//!   `AuthenticateToUnlock` reports `FailureReason::UnlockFailed`.
//! - `CompleteLogin` panics when the context is not the expected one, as the C++
//!   `NOTREACHED()` ends the process.
//! - The Chrome version of the default factor metadata and the session clock are
//!   passed to [`StubAuthenticator::new`]. The C++ reads
//!   `version_info::GetVersionNumber()` and the global clock.
//! - The C++ `StubAuthenticatorBuilder` sets private fields. Its setters are the
//!   `set_*` methods here.
//! - Logging is not ported.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::cryptohome_key_constants::CRYPTOHOME_GAIA_KEY_LABEL;
use chromeos_ash_s12::auth_factors_configuration::AuthFactorsConfiguration;
use chromeos_ash_s16::user_context::{MountState, UserContext};
use chromeos_ash_s18::auth_failure::{AuthFailure, FailureReason};
use chromeos_ash_s2::auth_factor::{
    AuthFactor, AuthFactorCommonMetadata, AuthFactorRef, AuthFactorType,
};
use chromeos_ash_s2::cryptohome_common_types::KeyLabel;
use chromeos_ash_s2::cryptohome_constants::AUTHSESSION_INITIAL_LIFETIME;
use chromeos_ash_s25::authenticator::{Authenticator, AuthenticatorBase, ConsumerRef};
use chromeos_ash_s6::key::{Key, KeyType};
use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::user_type::UserType;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};

/// The suffix of the user ID hash of the stub, as in `fake_userdataauth_client.cc`.
const USER_ID_HASH_SUFFIX: &str = "-hash";

/// `StubAuthenticator::AuthAction`: the action for the requests that match the
/// expected context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthAction {
    /// `kAuthSuccess`.
    #[default]
    AuthSuccess,
    /// `kAuthFailure`.
    AuthFailure,
    /// `kOldEncryption`.
    OldEncryption,
}

/// `StubAuthenticator`.
pub struct StubAuthenticator {
    base: AuthenticatorBase,
    /// The weak pointer of this object, to make a strong one for the tasks.
    this: Weak<StubAuthenticator>,
    task_runner: TaskQueue,
    /// The Chrome version that the default factor metadata gets.
    chrome_version: String,
    clock: Rc<dyn Clock>,
    primitives: Rc<dyn Primitives>,
    expected_user_context: RefCell<UserContext>,
    auth_action: Cell<AuthAction>,
    old_password: RefCell<String>,
    has_incomplete_encryption_migration: Cell<bool>,
    failure_reason: Cell<FailureReason>,
}

impl StubAuthenticator {
    /// `StubAuthenticator(consumer, expected_user_context)`. The tasks run on
    /// `task_runner`, and the session lifetime is computed from `clock`.
    pub fn new(
        consumer: ConsumerRef,
        expected_user_context: UserContext,
        task_runner: TaskQueue,
        chrome_version: &str,
        clock: Rc<dyn Clock>,
        primitives: Rc<dyn Primitives>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| StubAuthenticator {
            base: AuthenticatorBase::new(consumer),
            this: this.clone(),
            task_runner,
            chrome_version: chrome_version.to_string(),
            clock,
            primitives,
            expected_user_context: RefCell::new(expected_user_context),
            auth_action: Cell::new(AuthAction::AuthSuccess),
            old_password: RefCell::new(String::new()),
            has_incomplete_encryption_migration: Cell::new(false),
            failure_reason: Cell::new(FailureReason::None),
        })
    }

    /// Sets the action for the requests that match the expected context.
    pub fn set_auth_action(&self, action: AuthAction) {
        self.auth_action.set(action);
    }

    /// Sets the reason of an auth failure.
    pub fn set_failure_reason(&self, reason: FailureReason) {
        self.failure_reason.set(reason);
    }

    /// Sets the old password, for password change requests.
    pub fn set_old_password(&self, old_password: &str) {
        *self.old_password.borrow_mut() = old_password.to_string();
    }

    /// Sets whether an old encryption detected by a request is an incomplete
    /// encryption migration.
    pub fn set_has_incomplete_encryption_migration(&self, incomplete: bool) {
        self.has_incomplete_encryption_migration.set(incomplete);
    }

    /// `SetExpectedCredentials`.
    pub fn set_expected_credentials(&self, user_context: &UserContext) {
        *self.expected_user_context.borrow_mut() = user_context.clone();
    }

    /// The old password, as set by [`Self::set_old_password`].
    pub fn old_password(&self) -> String {
        self.old_password.borrow().clone()
    }

    /// The expected context, with the factor configuration and session ids that
    /// a successful login sets.
    fn expected_user_context_for_login(&self) -> UserContext {
        let mut user_context = self.expected_user_context.borrow().clone();
        let account_email = user_context.get_account_id().get_user_email().to_string();
        user_context.set_user_id_hash(&format!("{account_email}{USER_ID_HASH_SUFFIX}"));
        user_context.set_key(&self.transformed_expected_key());

        let mut factors = BTreeSet::new();
        factors.insert(AuthFactorType::Password);
        factors.insert(AuthFactorType::Pin);
        factors.insert(AuthFactorType::Recovery);
        let reference = AuthFactorRef::new(
            AuthFactorType::Password,
            KeyLabel::new(CRYPTOHOME_GAIA_KEY_LABEL.to_string()),
        );
        let password = AuthFactor::new(
            reference,
            AuthFactorCommonMetadata::with_chrome_version(&self.chrome_version),
        );
        user_context
            .set_auth_factors_configuration(AuthFactorsConfiguration::new(vec![password], factors));
        user_context.set_auth_session_ids("someauthsessionid", "broadcast");
        user_context.set_session_lifetime(self.clock.now() + AUTHSESSION_INITIAL_LIFETIME);
        user_context
    }

    /// The expected key, transformed as in `ExpectedUserContextWithTransformedKey`:
    /// a salted PBKDF2 key with the label `pin`.
    fn transformed_expected_key(&self) -> Key {
        let mut key = self.expected_user_context.borrow().get_key().clone();
        key.transform(
            self.primitives.as_ref(),
            KeyType::SaltedPbkdf2Aes2561234,
            "pin-salt",
        );
        key.set_label("pin");
        key
    }

    /// Whether the request's context is the expected one, by account and by the
    /// expected key or its transformed form.
    fn matches_expected(&self, user_context: &UserContext) -> bool {
        let expected = self.expected_user_context.borrow();
        if expected.get_account_id() != user_context.get_account_id() {
            return false;
        }
        if expected.get_key() == user_context.get_key() {
            return true;
        }
        drop(expected);
        self.transformed_expected_key() == *user_context.get_key()
    }

    /// The kiosk login of the stub, for a kiosk account of `user_type`. As in the
    /// C++, the account is the expected one, not the app account that the caller
    /// passes.
    fn login_as_kiosk_account_stub(&self, user_type: UserType) {
        let user_context = {
            let expected = self.expected_user_context.borrow();
            let account_id = expected.get_account_id();
            let mut user_context = UserContext::new_with_type(user_type, account_id);
            user_context.set_is_using_oauth(false);
            user_context.set_mount_state(MountState::ExistingPersistent);
            let account_email = account_id.get_user_email().to_string();
            user_context.set_user_id_hash(&format!("{account_email}{USER_ID_HASH_SUFFIX}"));
            user_context.get_key_mut().transform(
                self.primitives.as_ref(),
                KeyType::SaltedSha256TopHalf,
                "some-salt",
            );
            user_context
        };
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_auth_success(&user_context);
        }
    }

    /// Posts `task` to the task queue, with a strong pointer to this object. If
    /// the object is being dropped, the task is not posted.
    fn post(&self, task: impl FnOnce(&StubAuthenticator) + 'static) {
        let Some(this) = self.this.upgrade() else {
            return;
        };
        self.task_runner.post(move || task(&this));
    }

    /// `OnPasswordChangeDetected`: reports that the password changed, to the
    /// consumer.
    pub fn on_password_change_detected(&self) {
        let user_context = self.expected_user_context.borrow().clone();
        if let Some(consumer) = self.base.consumer() {
            consumer
                .borrow_mut()
                .on_online_password_unusable(Box::new(user_context), true);
        }
    }

    /// `OnOldEncryptionDetected`: the user is expected to finish the login with
    /// the context of the login.
    pub fn on_old_encryption_detected(&self) {
        let user_context = self.expected_user_context_for_login();
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_old_encryption_detected(
                Box::new(user_context),
                self.has_incomplete_encryption_migration.get(),
            );
        }
    }
}

impl Authenticator for StubAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.base
    }

    fn complete_login(&self, _ephemeral: bool, user_context: Box<UserContext>) {
        if *self.expected_user_context.borrow() != *user_context {
            // The C++ `NOTREACHED()`.
            panic!("CompleteLogin was called with a context that is not the expected one");
        }
        self.on_auth_success();
    }

    fn authenticate_to_login(&self, _ephemeral: bool, user_context: Box<UserContext>) {
        if !self.matches_expected(&user_context) {
            let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
            );
            let failure = AuthFailure::from_network_auth_failure(error);
            self.post(move |this| this.on_auth_failure(&failure));
            return;
        }
        match self.auth_action.get() {
            AuthAction::AuthSuccess => self.post(|this| this.on_auth_success()),
            AuthAction::AuthFailure => {
                let failure = AuthFailure::new(self.failure_reason.get());
                self.post(move |this| this.on_auth_failure(&failure));
            }
            AuthAction::OldEncryption => {
                if user_context.is_forcing_dircrypto() {
                    self.post(|this| this.on_old_encryption_detected());
                } else {
                    self.post(|this| this.on_auth_success());
                }
            }
        }
    }

    fn authenticate_to_unlock(&self, _ephemeral: bool, user_context: Box<UserContext>) {
        if !self.matches_expected(&user_context) {
            let failure = AuthFailure::new(FailureReason::UnlockFailed);
            self.post(move |this| this.on_auth_failure(&failure));
            return;
        }
        match self.auth_action.get() {
            AuthAction::AuthFailure => {
                let failure = AuthFailure::new(self.failure_reason.get());
                self.post(move |this| this.on_auth_failure(&failure));
            }
            // The other actions only matter for login.
            AuthAction::AuthSuccess | AuthAction::OldEncryption => {
                self.post(|this| this.on_auth_success());
            }
        }
    }

    fn login_off_the_record(&self) {
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_off_the_record_auth_success();
        }
    }

    fn login_as_public_session(&self, user_context: &UserContext) {
        let mut logged_in_user_context = user_context.clone();
        logged_in_user_context.set_is_using_oauth(false);
        logged_in_user_context.set_mount_state(MountState::Ephemeral);
        let account_email = logged_in_user_context
            .get_account_id()
            .get_user_email()
            .to_string();
        logged_in_user_context.set_user_id_hash(&format!("{account_email}{USER_ID_HASH_SUFFIX}"));
        logged_in_user_context.get_key_mut().transform(
            self.primitives.as_ref(),
            KeyType::SaltedSha256TopHalf,
            "some-salt",
        );
        if let Some(consumer) = self.base.consumer() {
            consumer
                .borrow_mut()
                .on_auth_success(&logged_in_user_context);
        }
    }

    fn login_as_kiosk_account(&self, _app_account_id: &AccountId, _ephemeral: bool) {
        self.login_as_kiosk_account_stub(UserType::KioskChromeApp);
    }

    fn login_as_web_kiosk_account(&self, _app_account_id: &AccountId, _ephemeral: bool) {
        self.login_as_kiosk_account_stub(UserType::KioskWebApp);
    }

    fn login_as_iwa_kiosk_account(&self, _app_account_id: &AccountId, _ephemeral: bool) {
        self.login_as_kiosk_account_stub(UserType::KioskIwa);
    }

    fn login_as_arcvm_kiosk_account(&self, _app_account_id: &AccountId, _ephemeral: bool) {
        self.login_as_kiosk_account_stub(UserType::KioskArcvmApp);
    }

    fn login_authenticated(&self, user_context: Box<UserContext>) {
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_auth_success(&user_context);
        }
    }

    fn on_auth_success(&self) {
        let mut user_context = self.expected_user_context_for_login();
        user_context.set_mount_state(MountState::ExistingPersistent);
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_auth_success(&user_context);
        }
    }

    fn on_auth_failure(&self, failure: &AuthFailure) {
        if let Some(consumer) = self.base.consumer() {
            consumer.borrow_mut().on_auth_failure(failure);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromeos_ash_s25::auth_status_consumer::AuthStatusConsumer;
    use chromium_base::time::TestClock;
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// A consumer that records the results it gets.
    #[derive(Default)]
    struct RecordingConsumer {
        successes: Vec<UserContext>,
        failures: Vec<FailureReason>,
    }

    impl AuthStatusConsumer for RecordingConsumer {
        fn on_auth_failure(&mut self, error: &AuthFailure) {
            self.failures.push(error.reason());
        }

        fn on_auth_success(&mut self, user_context: &UserContext) {
            self.successes.push(user_context.clone());
        }
    }

    fn make_stub(
        expected: UserContext,
    ) -> (
        Rc<StubAuthenticator>,
        Rc<RefCell<RecordingConsumer>>,
        TaskQueue,
    ) {
        let consumer = Rc::new(RefCell::new(RecordingConsumer::default()));
        let dyn_consumer: Rc<RefCell<dyn AuthStatusConsumer>> = consumer.clone();
        let consumer_ref: ConsumerRef = Rc::downgrade(&dyn_consumer);
        let queue = TaskQueue::default();
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        let stub = StubAuthenticator::new(
            consumer_ref,
            expected,
            queue.clone(),
            "1.0.0.0",
            clock,
            Rc::new(ReferencePrimitives),
        );
        (stub, consumer, queue)
    }

    fn expected_context(email: &str) -> UserContext {
        UserContext::new_with_type(UserType::Regular, &AccountId::from_user_email(email))
    }

    #[test]
    fn expected_context_for_login_has_pin_label() {
        let (stub, _consumer, _queue) = make_stub(expected_context("user@example.com"));
        let user_context = stub.expected_user_context_for_login();
        assert_eq!(user_context.get_key().get_label(), "pin");
        assert_eq!(
            user_context.get_key().get_key_type(),
            KeyType::SaltedPbkdf2Aes2561234
        );
    }

    #[test]
    fn kiosk_login_uses_expected_account_not_app_account() {
        let (stub, consumer, _queue) = make_stub(expected_context("user@example.com"));
        let app_account = AccountId::from_user_email("kiosk-app@example.com");
        stub.login_as_kiosk_account(&app_account, false);

        let consumer = consumer.borrow();
        assert_eq!(consumer.successes.len(), 1);
        let logged_in = &consumer.successes[0];
        assert_eq!(
            logged_in.get_account_id().get_user_email(),
            "user@example.com"
        );
        assert_eq!(logged_in.get_user_id_hash(), "user@example.com-hash");
        assert_eq!(
            logged_in.get_key().get_key_type(),
            KeyType::SaltedSha256TopHalf
        );
    }

    #[test]
    fn mismatched_login_reports_credentials_rejected() {
        let (stub, consumer, queue) = make_stub(expected_context("user@example.com"));
        let other = Box::new(expected_context("other@example.com"));
        stub.authenticate_to_login(false, other);
        queue.run_until_idle();

        let consumer = consumer.borrow();
        assert_eq!(consumer.failures, vec![FailureReason::NetworkAuthFailed]);
        assert!(consumer.successes.is_empty());
    }

    #[test]
    fn mismatched_unlock_reports_unlock_failed() {
        let (stub, consumer, queue) = make_stub(expected_context("user@example.com"));
        let other = Box::new(expected_context("other@example.com"));
        stub.authenticate_to_unlock(false, other);
        queue.run_until_idle();

        let consumer = consumer.borrow();
        assert_eq!(consumer.failures, vec![FailureReason::UnlockFailed]);
    }

    #[test]
    fn login_with_transformed_key_matches() {
        let (stub, consumer, queue) = make_stub(expected_context("user@example.com"));
        let mut user_context = expected_context("user@example.com");
        user_context.set_key(&stub.transformed_expected_key());
        stub.authenticate_to_login(false, Box::new(user_context));
        queue.run_until_idle();

        let consumer = consumer.borrow();
        assert!(consumer.failures.is_empty());
        assert_eq!(consumer.successes.len(), 1);
        assert_eq!(
            consumer.successes[0].get_key().get_key_type(),
            KeyType::SaltedPbkdf2Aes2561234
        );
    }
}
