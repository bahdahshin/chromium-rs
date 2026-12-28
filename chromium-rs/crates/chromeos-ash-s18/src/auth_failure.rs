// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/auth_failure.h` and
//! `.cc`.
//!
//! `AuthFailure::FailureReason` is [`FailureReason`], and `SuccessReason` is
//! [`SuccessReason`]. The C++ `NUM_*` entries are not variants of
//! [`SuccessReason`]. [`FailureReason::NumFailureReasons`] is kept, because
//! the C++ `switch` in `GetErrorString` lists it.

use chromeos_ash_s2::recovery_types::CryptohomeRecoveryServerStatusCode;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_errors::error_to_string;

/// `AuthFailure::FailureReason`. The discriminants are the values of the C++
/// enum, which are used for UMA.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FailureReason {
    None = 0,
    CouldNotMountCryptohome = 1,
    CouldNotMountTmpfs = 2,
    CouldNotUnmountCryptohome = 3,
    /// Could not destroy your old data.
    DataRemovalFailed = 4,
    LoginTimedOut = 5,
    UnlockFailed = 6,
    /// Could not authenticate against Google.
    NetworkAuthFailed = 7,
    /// Only the device owner can log in.
    OwnerRequired = 8,
    /// Login attempt blocked by allowlist. This value is synthesized by the
    /// ExistingUserController and passed to the login status consumer in
    /// tests only.
    AllowlistCheckFailed = 9,
    /// Critical TPM error encountered.
    TpmError = 10,
    /// Could not get username hash.
    UsernameHashFailed = 11,
    /// Could not get OAuth2 token.
    FailedToInitializeToken = 12,
    /// cryptohome missing from disk.
    MissingCryptohome = 13,
    /// Authentication disabled for user.
    AuthDisabled = 14,
    /// TPM firmware update is required.
    TpmUpdateRequired = 15,
    /// cryptohome is corrupted.
    UnrecoverableCryptohome = 16,
    /// Failed interaction with cryptohome recovery service.
    CryptohomeRecoveryServiceError = 17,
    /// Failed to fetch OAuth2 token for cryptohome recovery service.
    CryptohomeRecoveryOauthTokenError = 18,
    /// `NUM_FAILURE_REASONS`. It has to be the last item.
    NumFailureReasons = 19,
}

/// `SuccessReason`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SuccessReason {
    OfflineAndOnline = 0,
    OfflineOnly = 1,
    OnlineOnly = 2,
}

/// `AuthFailure`. It holds the reason, and the detailed error for the two
/// reasons that carry one.
#[derive(Clone)]
pub struct AuthFailure {
    reason: FailureReason,
    /// The detailed error if `reason == NetworkAuthFailed`.
    google_service_auth_error: GoogleServiceAuthError,
    /// The detailed error if `reason == CryptohomeRecoveryServiceError`.
    cryptohome_recovery_server_error: CryptohomeRecoveryServerStatusCode,
}

impl AuthFailure {
    /// `AuthFailure(FailureReason)`. The two reasons that need a detailed
    /// error must use their own constructors.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `reason` is `NetworkAuthFailed` or
    /// `CryptohomeRecoveryServiceError`, as the C++ `DCHECK_NE` does.
    pub fn new(reason: FailureReason) -> Self {
        debug_assert_ne!(reason, FailureReason::NetworkAuthFailed);
        debug_assert_ne!(reason, FailureReason::CryptohomeRecoveryServiceError);
        Self {
            reason,
            google_service_auth_error: GoogleServiceAuthError::auth_error_none(),
            cryptohome_recovery_server_error: CryptohomeRecoveryServerStatusCode::Success,
        }
    }

    /// `AuthFailure(GoogleServiceAuthError)`, which is private in C++.
    fn from_google_error(error: GoogleServiceAuthError) -> Self {
        Self {
            reason: FailureReason::NetworkAuthFailed,
            google_service_auth_error: error,
            cryptohome_recovery_server_error: CryptohomeRecoveryServerStatusCode::Success,
        }
    }

    /// `AuthFailure::FromNetworkAuthFailure`.
    pub fn from_network_auth_failure(error: GoogleServiceAuthError) -> Self {
        Self::from_google_error(error)
    }

    /// `AuthFailure::GetErrorString`. The texts are the ones of the C++ code.
    ///
    /// # Panics
    ///
    /// Panics for `None` and `NumFailureReasons`, as the C++ `NOTREACHED()`
    /// does.
    pub fn get_error_string(&self) -> String {
        let text = match self.reason {
            FailureReason::DataRemovalFailed => "Could not destroy your old data.",
            FailureReason::CouldNotMountCryptohome => "Could not mount cryptohome.",
            FailureReason::CouldNotUnmountCryptohome => "Could not unmount cryptohome.",
            FailureReason::CouldNotMountTmpfs => "Could not mount tmpfs.",
            FailureReason::LoginTimedOut => "Login timed out. Please try again.",
            FailureReason::UnlockFailed => "Unlock failed.",
            FailureReason::NetworkAuthFailed => {
                if self.google_service_auth_error.state() == State::ConnectionFailed {
                    if let Some(network_error) = self.google_service_auth_error.get_network_error()
                    {
                        return error_to_string(network_error);
                    }
                }
                "Google authentication failed."
            }
            FailureReason::OwnerRequired => "Login is restricted to the owner's account only.",
            FailureReason::AllowlistCheckFailed => "Login attempt blocked by allowlist.",
            FailureReason::FailedToInitializeToken => "OAuth2 token fetch failed.",
            FailureReason::MissingCryptohome => "Cryptohome missing from disk.",
            FailureReason::AuthDisabled => "Auth disabled for user.",
            FailureReason::TpmError => "Critical TPM error encountered.",
            FailureReason::TpmUpdateRequired => "TPM firmware update required.",
            FailureReason::UnrecoverableCryptohome => "Cryptohome is corrupted.",
            FailureReason::UsernameHashFailed => "Failed to get hashed username",
            FailureReason::CryptohomeRecoveryServiceError => {
                "Failed interaction with cryptohome recovery server"
            }
            FailureReason::CryptohomeRecoveryOauthTokenError => {
                "Failed to fetch OAuth2 token for recovery service"
            }
            FailureReason::None | FailureReason::NumFailureReasons => {
                unreachable!("NOTREACHED() in AuthFailure::GetErrorString")
            }
        };
        text.to_string()
    }

    /// `AuthFailure::reason`.
    pub fn reason(&self) -> FailureReason {
        self.reason
    }

    /// `AuthFailure::error`. It is the error that was set, which is `none`
    /// for every reason but `NetworkAuthFailed`.
    pub fn error(&self) -> &GoogleServiceAuthError {
        &self.google_service_auth_error
    }

    /// `AuthFailure::cryptohome_recovery_server_error`.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the reason is not
    /// `CryptohomeRecoveryServiceError`, as the C++ `DCHECK_EQ` does.
    pub fn cryptohome_recovery_server_error(&self) -> CryptohomeRecoveryServerStatusCode {
        debug_assert_eq!(self.reason, FailureReason::CryptohomeRecoveryServiceError);
        self.cryptohome_recovery_server_error
    }
}

/// `AuthFailure(CryptohomeRecoveryServerStatusCode)`.
///
/// # Panics
///
/// In debug builds, panics if the code is `Success`, as the C++ `DCHECK_NE`
/// does.
impl From<CryptohomeRecoveryServerStatusCode> for AuthFailure {
    fn from(status_code: CryptohomeRecoveryServerStatusCode) -> Self {
        debug_assert_ne!(status_code, CryptohomeRecoveryServerStatusCode::Success);
        Self {
            reason: FailureReason::CryptohomeRecoveryServiceError,
            google_service_auth_error: GoogleServiceAuthError::auth_error_none(),
            cryptohome_recovery_server_error: status_code,
        }
    }
}

/// `AuthFailure::operator==`. The detailed error is compared only for
/// `NetworkAuthFailed`, and the recovery status code is not compared, as in C++.
impl PartialEq for AuthFailure {
    fn eq(&self, other: &Self) -> bool {
        if self.reason != other.reason {
            return false;
        }
        if self.reason == FailureReason::NetworkAuthFailed {
            return self.google_service_auth_error == other.google_service_auth_error;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection_failed(net_error: i32) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_connection_error(net_error)
    }

    #[test]
    fn plain_reasons_compare_equal() {
        assert!(
            AuthFailure::new(FailureReason::TpmError) == AuthFailure::new(FailureReason::TpmError)
        );
        assert!(
            AuthFailure::new(FailureReason::TpmError)
                != AuthFailure::new(FailureReason::UnlockFailed)
        );
    }

    #[test]
    fn network_failures_compare_their_errors() {
        let a = AuthFailure::from_network_auth_failure(GoogleServiceAuthError::auth_error_none());
        let b = AuthFailure::from_network_auth_failure(connection_failed(-7));
        assert!(a != b);
        assert!(b == AuthFailure::from_network_auth_failure(connection_failed(-7)));
    }

    #[test]
    fn recovery_failures_ignore_the_status_code() {
        let a = AuthFailure::from(CryptohomeRecoveryServerStatusCode::NetworkError);
        let b = AuthFailure::from(CryptohomeRecoveryServerStatusCode::AuthError);
        assert!(a == b);
        assert_eq!(
            a.cryptohome_recovery_server_error(),
            CryptohomeRecoveryServerStatusCode::NetworkError
        );
        assert_eq!(a.reason(), FailureReason::CryptohomeRecoveryServiceError);
    }

    #[test]
    fn error_strings_match_cpp() {
        assert_eq!(
            AuthFailure::new(FailureReason::LoginTimedOut).get_error_string(),
            "Login timed out. Please try again."
        );
        assert_eq!(
            AuthFailure::new(FailureReason::OwnerRequired).get_error_string(),
            "Login is restricted to the owner's account only."
        );
        assert_eq!(
            AuthFailure::new(FailureReason::UsernameHashFailed).get_error_string(),
            "Failed to get hashed username"
        );
        assert_eq!(
            AuthFailure::from_network_auth_failure(GoogleServiceAuthError::auth_error_none())
                .get_error_string(),
            "Google authentication failed."
        );
        assert_eq!(
            AuthFailure::from_network_auth_failure(connection_failed(-7)).get_error_string(),
            error_to_string(-7)
        );
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(FailureReason::CryptohomeRecoveryOauthTokenError as i32, 18);
        assert_eq!(FailureReason::NumFailureReasons as i32, 19);
        assert_eq!(SuccessReason::OnlineOnly as i32, 2);
    }
}
