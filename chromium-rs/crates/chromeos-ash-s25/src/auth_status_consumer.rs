// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/auth_status_consumer.{h,cc}`.
//!
//! `AuthStatusConsumer` is a `base::CheckedObserver` in C++. Here it is a
//! trait. The methods that the C++ marks `NOTREACHED()` panic, since
//! `NOTREACHED()` ends the process.

use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s18::auth_failure::AuthFailure;
use components_user_manager_s1::account_id::AccountId;

/// `ash::AuthStatusConsumer`.
pub trait AuthStatusConsumer {
    /// `OnAuthFailure`: the current login attempt has ended in failure, with
    /// the error `error`.
    fn on_auth_failure(&mut self, error: &AuthFailure);

    /// `OnAuthSuccess`: the current login attempt has succeeded for
    /// `user_context`.
    fn on_auth_success(&mut self, user_context: &UserContext);

    /// `OnOffTheRecordAuthSuccess`: the current guest login attempt has
    /// succeeded. Does nothing by default.
    fn on_off_the_record_auth_success(&mut self) {}

    /// `OnOnlinePasswordUnusable`: the password verified by the online flow
    /// does not work for local authentication. When `online_password_mismatch`
    /// is set, the password changed, so the password change is reported.
    fn on_online_password_unusable(
        &mut self,
        user_context: Box<UserContext>,
        online_password_mismatch: bool,
    ) {
        if online_password_mismatch {
            let account = user_context.get_account_id().clone();
            self.on_password_change_detected_for(&account);
        }
    }

    /// `OnPasswordChangeDetectedFor`: a password change of `account` was
    /// detected. Not implemented by default.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does, when the consumer does not
    /// implement it.
    fn on_password_change_detected_for(&mut self, _account: &AccountId) {
        panic!("NOTREACHED: OnPasswordChangeDetectedFor is not implemented");
    }

    /// `OnLocalAuthenticationRequired`: the user went through online
    /// authentication, and the local authentication step is required. Not
    /// implemented by default.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does, when the consumer does not
    /// implement it.
    fn on_local_authentication_required(&mut self, _user_context: Box<UserContext>) {
        panic!("NOTREACHED: OnLocalAuthenticationRequired is not implemented");
    }

    /// `OnOldEncryptionDetected`: the cryptohome is encrypted in an old format
    /// and needs migration. Not implemented by default.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does, when the consumer does not
    /// implement it.
    fn on_old_encryption_detected(
        &mut self,
        _context: Box<UserContext>,
        _has_incomplete_migration: bool,
    ) {
        panic!("NOTREACHED: OnOldEncryptionDetected is not implemented");
    }
}
