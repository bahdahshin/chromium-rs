// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/authentication_error.{h,cc}`.
//!
//! The C++ class has three constructors. Rust has no overloads, so they are
//! `from_cryptohome_error`, `from_failure_reason` and `from_auth_failure`.

use chromeos_ash_s13::userdataauth_util::ErrorWrapper;
use chromeos_ash_s18::auth_failure::{AuthFailure, FailureReason};
use chromeos_ash_s2::recovery_types::CryptohomeRecoveryServerStatusCode;

/// `AuthenticationError::Origin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The error comes from `cryptohomed`.
    Cryptohome,
    /// The error represents some erroneous state detected by the chrome.
    Chrome,
}

/// Struct that wraps various errors that can happen during login/authentication.
#[derive(Clone)]
pub struct AuthenticationError {
    origin: Origin,
    /// Cryptohome-specific fields.
    cryptohome_error: ErrorWrapper,
    /// Mapping of the `error_code` to auth flow failure reason.
    auth_failure: AuthFailure,
}

impl AuthenticationError {
    /// `AuthenticationError(cryptohome::ErrorWrapper)`.
    pub fn from_cryptohome_error(wrapper: ErrorWrapper) -> Self {
        Self {
            origin: Origin::Cryptohome,
            cryptohome_error: wrapper,
            auth_failure: AuthFailure::new(FailureReason::None),
        }
    }

    /// `AuthenticationError(AuthFailure::FailureReason)`. Same as
    /// `from_auth_failure(AuthFailure(reason))`.
    pub fn from_failure_reason(auth_failure_reason: FailureReason) -> Self {
        Self::from_auth_failure(AuthFailure::new(auth_failure_reason))
    }

    /// `AuthenticationError(AuthFailure)`.
    pub fn from_auth_failure(auth_failure: AuthFailure) -> Self {
        Self {
            origin: Origin::Chrome,
            cryptohome_error: ErrorWrapper::success(),
            auth_failure,
        }
    }

    /// `get_origin`.
    pub fn get_origin(&self) -> Origin {
        self.origin
    }

    /// `get_resolved_failure`.
    pub fn get_resolved_failure(&self) -> FailureReason {
        self.auth_failure.reason()
    }

    /// `get_cryptohome_recovery_server_error`.
    pub fn get_cryptohome_recovery_server_error(&self) -> CryptohomeRecoveryServerStatusCode {
        self.auth_failure.cryptohome_recovery_server_error()
    }

    /// `ResolveToFailure`: replaces the failure with one that has only `reason`.
    pub fn resolve_to_failure(&mut self, auth_failure_reason: FailureReason) {
        self.auth_failure = AuthFailure::new(auth_failure_reason);
    }

    /// `get_cryptohome_code`. The legacy error code, kept during the migration.
    pub fn get_cryptohome_code(
        &self,
    ) -> <chromeos_ash_s13::userdataauth_util::UserDataAuthErrorTypes as chromeos_ash_s1::error_types::CryptohomeErrorTypes>::Code{
        self.cryptohome_error.code()
    }

    /// `get_cryptohome_error`: the new `CryptohomeErrorInfo` structure.
    pub fn get_cryptohome_error(&self) -> ErrorWrapper {
        self.cryptohome_error.clone()
    }

    /// `ToDebugString`.
    pub fn to_debug_string(&self) -> String {
        let mut result = String::from("AuthenticationError: ");
        if self.origin == Origin::Cryptohome {
            let code: i64 = self.get_cryptohome_code().into();
            result.push_str(&format!("Origin: Cryptohome, CryptohomeErrorCode: {code}"));
        } else if self.origin == Origin::Chrome {
            let reason = self.get_resolved_failure();
            result.push_str(&format!("Origin: Chrome, FailureReason: {}", reason as i32));
            if reason == FailureReason::CryptohomeRecoveryServiceError {
                result.push_str(&format!(
                    ", CryptohomeRecoveryServerStatusCode: {}",
                    self.get_cryptohome_recovery_server_error() as i32
                ));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s18::auth_failure::AuthFailure;

    #[test]
    fn chrome_origin_from_failure_reason() {
        let error = AuthenticationError::from_failure_reason(FailureReason::UnlockFailed);
        assert_eq!(error.get_origin(), Origin::Chrome);
        assert_eq!(error.get_resolved_failure(), FailureReason::UnlockFailed);
        assert_eq!(
            error.to_debug_string(),
            format!(
                "AuthenticationError: Origin: Chrome, FailureReason: {}",
                FailureReason::UnlockFailed as i32
            )
        );
    }

    #[test]
    fn chrome_origin_from_auth_failure_is_same_as_reason() {
        let error = AuthenticationError::from_auth_failure(AuthFailure::new(FailureReason::None));
        assert_eq!(error.get_origin(), Origin::Chrome);
        assert_eq!(error.get_resolved_failure(), FailureReason::None);
    }

    #[test]
    fn resolve_to_failure_replaces_reason() {
        let mut error = AuthenticationError::from_failure_reason(FailureReason::None);
        error.resolve_to_failure(FailureReason::DataRemovalFailed);
        assert_eq!(
            error.get_resolved_failure(),
            FailureReason::DataRemovalFailed
        );
    }

    #[test]
    fn chrome_origin_debug_string_has_no_recovery_status_for_other_reasons() {
        let error = AuthenticationError::from_failure_reason(FailureReason::LoginTimedOut);
        assert!(!error
            .to_debug_string()
            .contains("CryptohomeRecoveryServerStatusCode"));
    }

    #[test]
    fn cryptohome_origin_success_has_not_set_code() {
        let error = AuthenticationError::from_cryptohome_error(ErrorWrapper::success());
        assert_eq!(error.get_origin(), Origin::Cryptohome);
        let code: i64 = error.get_cryptohome_code().into();
        assert_eq!(
            error.to_debug_string(),
            format!("AuthenticationError: Origin: Cryptohome, CryptohomeErrorCode: {code}")
        );
    }
}
