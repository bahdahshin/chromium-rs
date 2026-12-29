// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/google_service_auth_error.h` and
//! `google_apis/gaia/google_service_auth_error.cc`: the error of a request to
//! the Google authentication service, and of the services that use its
//! tokens.
//!
//! The C++ class is a variant of records. Here it is a private enum, and the
//! accessors that the C++ code checks with `CHECK` return an `Option`.

use std::fmt;

use crate::device_management_error_details::DeviceManagementErrorDetails;
use net_base_s2::net_error_list::Error as NetError;

/// The number of states that were removed. The C++ `kDeprecatedStateCount`.
pub const DEPRECATED_STATE_COUNT: usize = 6;

/// The state of an authentication error. The discriminants are the values of
/// the C++ `GoogleServiceAuthError::State` enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    /// No error.
    None = 0,
    /// The credentials are invalid.
    InvalidGaiaCredentials = 1,
    /// The account was not found.
    AccountNotFound = 2,
    /// The connection to the service failed.
    ConnectionFailed = 3,
    /// The service is unavailable.
    ServiceUnavailable = 7,
    /// The request was canceled.
    RequestCanceled = 9,
    /// The service responded with something unexpected.
    UnexpectedServiceResponse = 11,
    /// The service responded with an error.
    ServiceError = 12,
    /// The OAuth scope cannot be used, and it cannot be recovered.
    ScopeLimitedUnrecoverableError = 14,
    /// The service responded with a token binding challenge.
    ChallengeResponseRequired = 15,
    /// A device management error.
    DeviceManagementError = 16,
}

/// Why the credentials are invalid. The C++ `InvalidGaiaCredentialsReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InvalidGaiaCredentialsReason {
    /// The reason is not known.
    #[default]
    Unknown = 0,
    /// The server rejected the credentials.
    CredentialsRejectedByServer,
    /// The client rejected the credentials.
    CredentialsRejectedByClient,
    /// The credentials are missing.
    CredentialsMissing,
    /// The token binding assertion could not be generated.
    TokenBindingAssertionGenerationFailed,
    /// The server rejected the token binding assertion.
    TokenBindingAssertionRejectedByServer,
}

/// Why the OAuth scope cannot be used. The C++
/// `ScopeLimitedUnrecoverableErrorReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScopeLimitedUnrecoverableErrorReason {
    /// An invalid grant, with a RAPT error.
    InvalidGrantRaptError = 0,
    /// The scope is invalid.
    InvalidScope,
    /// The client is restricted.
    RestrictedClient,
    /// An administrator policy is enforced.
    AdminPolicyEnforced,
    /// A consent must be resolved remotely.
    RemoteConsentResolutionRequired,
    /// The access is denied.
    AccessDenied,
}

/// The details of an error, one variant per error state.
enum Details {
    None,
    InvalidGaiaCredentials {
        reason: InvalidGaiaCredentialsReason,
    },
    AccountNotFound,
    ConnectionFailed {
        network_error: NetError,
    },
    ServiceUnavailable {
        error_message: String,
    },
    RequestCanceled,
    UnexpectedServiceResponse {
        error_message: String,
    },
    ServiceError {
        error_message: String,
    },
    ScopeLimitedUnrecoverableError {
        reason: ScopeLimitedUnrecoverableErrorReason,
    },
    ChallengeResponseRequired {
        token_binding_challenge: String,
    },
    DeviceManagementError {
        details: Box<dyn DeviceManagementErrorDetails>,
    },
}

impl Clone for Details {
    fn clone(&self) -> Details {
        match self {
            Details::None => Details::None,
            Details::InvalidGaiaCredentials { reason } => {
                Details::InvalidGaiaCredentials { reason: *reason }
            }
            Details::AccountNotFound => Details::AccountNotFound,
            Details::ConnectionFailed { network_error } => Details::ConnectionFailed {
                network_error: *network_error,
            },
            Details::ServiceUnavailable { error_message } => Details::ServiceUnavailable {
                error_message: error_message.clone(),
            },
            Details::RequestCanceled => Details::RequestCanceled,
            Details::UnexpectedServiceResponse { error_message } => {
                Details::UnexpectedServiceResponse {
                    error_message: error_message.clone(),
                }
            }
            Details::ServiceError { error_message } => Details::ServiceError {
                error_message: error_message.clone(),
            },
            Details::ScopeLimitedUnrecoverableError { reason } => {
                Details::ScopeLimitedUnrecoverableError { reason: *reason }
            }
            Details::ChallengeResponseRequired {
                token_binding_challenge,
            } => Details::ChallengeResponseRequired {
                token_binding_challenge: token_binding_challenge.clone(),
            },
            // The C++ copy constructor calls `Clone()` of the details.
            Details::DeviceManagementError { details } => Details::DeviceManagementError {
                details: details.clone_box(),
            },
        }
    }
}

impl PartialEq for Details {
    fn eq(&self, other: &Details) -> bool {
        match (self, other) {
            (Details::None, Details::None) => true,
            (
                Details::InvalidGaiaCredentials { reason: a },
                Details::InvalidGaiaCredentials { reason: b },
            ) => a == b,
            (Details::AccountNotFound, Details::AccountNotFound) => true,
            (
                Details::ConnectionFailed { network_error: a },
                Details::ConnectionFailed { network_error: b },
            ) => a == b,
            (
                Details::ServiceUnavailable { error_message: a },
                Details::ServiceUnavailable { error_message: b },
            ) => a == b,
            (Details::RequestCanceled, Details::RequestCanceled) => true,
            (
                Details::UnexpectedServiceResponse { error_message: a },
                Details::UnexpectedServiceResponse { error_message: b },
            ) => a == b,
            (
                Details::ServiceError { error_message: a },
                Details::ServiceError { error_message: b },
            ) => a == b,
            (
                Details::ScopeLimitedUnrecoverableError { reason: a },
                Details::ScopeLimitedUnrecoverableError { reason: b },
            ) => a == b,
            (
                Details::ChallengeResponseRequired {
                    token_binding_challenge: a,
                },
                Details::ChallengeResponseRequired {
                    token_binding_challenge: b,
                },
            ) => a == b,
            (
                Details::DeviceManagementError { details: a },
                Details::DeviceManagementError { details: b },
            ) => a.equals(b.as_ref()),
            _ => false,
        }
    }
}

/// The error of a request to the Google authentication service.
#[derive(Clone, PartialEq)]
pub struct GoogleServiceAuthError {
    details: Details,
}

impl Default for GoogleServiceAuthError {
    /// The C++ default constructor, which has no error.
    fn default() -> GoogleServiceAuthError {
        GoogleServiceAuthError {
            details: Details::None,
        }
    }
}

impl fmt::Debug for GoogleServiceAuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GoogleServiceAuthError({})", self)
    }
}

/// Returns the text of an invalid credentials reason.
fn invalid_credentials_reason_to_string(reason: InvalidGaiaCredentialsReason) -> &'static str {
    match reason {
        InvalidGaiaCredentialsReason::Unknown => "unknown",
        InvalidGaiaCredentialsReason::CredentialsRejectedByServer => {
            "credentials rejected by server"
        }
        InvalidGaiaCredentialsReason::CredentialsRejectedByClient => {
            "credentials rejected by client"
        }
        InvalidGaiaCredentialsReason::CredentialsMissing => "credentials missing",
        InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed => {
            "token binding assertion generation failed"
        }
        InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer => {
            "token binding assertion rejected by server"
        }
    }
}

/// Returns the text of a scope limited error reason.
fn scope_limited_unrecoverable_error_reason_to_string(
    reason: ScopeLimitedUnrecoverableErrorReason,
) -> &'static str {
    match reason {
        ScopeLimitedUnrecoverableErrorReason::InvalidGrantRaptError => "invalid grant rapt error",
        ScopeLimitedUnrecoverableErrorReason::InvalidScope => "invalid scope",
        ScopeLimitedUnrecoverableErrorReason::RestrictedClient => "restricted client",
        ScopeLimitedUnrecoverableErrorReason::AdminPolicyEnforced => "admin policy enforced",
        ScopeLimitedUnrecoverableErrorReason::RemoteConsentResolutionRequired => {
            "remote consent resolution required"
        }
        ScopeLimitedUnrecoverableErrorReason::AccessDenied => "access denied",
    }
}

/// Returns true if an error in this state can go away by itself. The C++
/// anonymous-namespace `IsTransientError`.
fn is_transient_error(state: State) -> bool {
    matches!(
        state,
        State::ConnectionFailed
            | State::ServiceUnavailable
            | State::RequestCanceled
            | State::ChallengeResponseRequired
    )
}

impl GoogleServiceAuthError {
    fn from_details(details: Details) -> GoogleServiceAuthError {
        GoogleServiceAuthError { details }
    }

    /// Creates an error from a network error code. The C++
    /// `FromConnectionError()`.
    pub fn from_connection_error(error: NetError) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::ConnectionFailed {
            network_error: error,
        })
    }

    /// Creates an error for invalid credentials. The C++
    /// `FromInvalidGaiaCredentialsReason()`.
    pub fn from_invalid_gaia_credentials_reason(
        reason: InvalidGaiaCredentialsReason,
    ) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::InvalidGaiaCredentials { reason })
    }

    /// Creates an error for an unavailable service. The C++
    /// `FromServiceUnavailable()`.
    pub fn from_service_unavailable(error_message: &str) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::ServiceUnavailable {
            error_message: error_message.to_string(),
        })
    }

    /// Creates an error for a scope that cannot be used. The C++
    /// `FromScopeLimitedUnrecoverableErrorReason()`.
    pub fn from_scope_limited_unrecoverable_error_reason(
        reason: ScopeLimitedUnrecoverableErrorReason,
    ) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::ScopeLimitedUnrecoverableError { reason })
    }

    /// Creates an error from a service error. The C++ `FromServiceError()`.
    pub fn from_service_error(error_message: &str) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::ServiceError {
            error_message: error_message.to_string(),
        })
    }

    /// Creates an error for an unexpected service response. The C++
    /// `FromUnexpectedServiceResponse()`.
    pub fn from_unexpected_service_response(error_message: &str) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::UnexpectedServiceResponse {
            error_message: error_message.to_string(),
        })
    }

    /// Creates an error from a token binding challenge. The C++
    /// `FromTokenBindingChallenge()`.
    pub fn from_token_binding_challenge(challenge: &str) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::ChallengeResponseRequired {
            token_binding_challenge: challenge.to_string(),
        })
    }

    /// Returns an error with no error. The C++ `AuthErrorNone()`.
    pub fn auth_error_none() -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::None)
    }

    /// Creates an error from the platform details of a device management error.
    /// The C++ `FromDeviceManagementError()`. The C++ `CHECK` on a null pointer
    /// cannot fail here, because a `Box` is never null.
    pub fn from_device_management_error(
        details: Box<dyn DeviceManagementErrorDetails>,
    ) -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::DeviceManagementError { details })
    }

    /// Creates an error for an account that was not found. The C++
    /// `CreateAccountNotFound()`.
    pub fn create_account_not_found() -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::AccountNotFound)
    }

    /// Creates an error for a canceled request. The C++
    /// `CreateRequestCanceled()`.
    pub fn create_request_canceled() -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_details(Details::RequestCanceled)
    }

    /// Returns true if `state` is a valid state. Every [`State`] value is valid.
    /// The C++ value `NUM_STATES` is not a [`State`] here.
    pub fn is_valid(state: State) -> bool {
        let _ = state;
        true
    }

    /// Returns the state of the error. The C++ `state()`.
    pub fn state(&self) -> State {
        match &self.details {
            Details::None => State::None,
            Details::InvalidGaiaCredentials { .. } => State::InvalidGaiaCredentials,
            Details::AccountNotFound => State::AccountNotFound,
            Details::ConnectionFailed { .. } => State::ConnectionFailed,
            Details::ServiceUnavailable { .. } => State::ServiceUnavailable,
            Details::RequestCanceled => State::RequestCanceled,
            Details::UnexpectedServiceResponse { .. } => State::UnexpectedServiceResponse,
            Details::ServiceError { .. } => State::ServiceError,
            Details::ScopeLimitedUnrecoverableError { .. } => State::ScopeLimitedUnrecoverableError,
            Details::ChallengeResponseRequired { .. } => State::ChallengeResponseRequired,
            Details::DeviceManagementError { .. } => State::DeviceManagementError,
        }
    }

    /// Returns the error message, which is empty for states without one. The
    /// C++ `error_message()`.
    pub fn error_message(&self) -> &str {
        match &self.details {
            Details::ServiceUnavailable { error_message }
            | Details::UnexpectedServiceResponse { error_message }
            | Details::ServiceError { error_message } => error_message.as_str(),
            _ => "",
        }
    }

    /// Returns the network error. The C++ `CHECK`s that the state is
    /// `CONNECTION_FAILED`, and returns `None` here instead.
    pub fn get_network_error(&self) -> Option<NetError> {
        match &self.details {
            Details::ConnectionFailed { network_error } => Some(*network_error),
            _ => None,
        }
    }

    /// Returns the token binding challenge. The C++ `CHECK`s that the state is
    /// `CHALLENGE_RESPONSE_REQUIRED`, and returns `None` here instead.
    pub fn get_token_binding_challenge(&self) -> Option<&str> {
        match &self.details {
            Details::ChallengeResponseRequired {
                token_binding_challenge,
            } => Some(token_binding_challenge.as_str()),
            _ => None,
        }
    }

    /// Returns the reason the credentials are invalid. The C++ `CHECK`s the
    /// state, and returns `None` here instead.
    pub fn get_invalid_gaia_credentials_reason(&self) -> Option<InvalidGaiaCredentialsReason> {
        match &self.details {
            Details::InvalidGaiaCredentials { reason } => Some(*reason),
            _ => None,
        }
    }

    /// Returns the reason the scope cannot be used. The C++ `CHECK`s the state,
    /// and returns `None` here instead.
    pub fn get_scope_limited_unrecoverable_error_reason(
        &self,
    ) -> Option<ScopeLimitedUnrecoverableErrorReason> {
        match &self.details {
            Details::ScopeLimitedUnrecoverableError { reason } => Some(*reason),
            _ => None,
        }
    }

    /// Returns true if the error will not go away by itself. The C++
    /// `IsPersistentError()`.
    pub fn is_persistent_error(&self) -> bool {
        if self.state() == State::None {
            return false;
        }
        !self.is_transient_error()
    }

    /// Returns true if the scope cannot be used and it cannot be recovered. The
    /// C++ `IsScopePersistentError()`.
    pub fn is_scope_persistent_error(&self) -> bool {
        self.state() == State::ScopeLimitedUnrecoverableError
    }

    /// Returns true if the error can go away by itself. The C++
    /// `IsTransientError()`.
    pub fn is_transient_error(&self) -> bool {
        is_transient_error(self.state())
    }

    /// Returns true if the device management error needs user interaction. The
    /// C++ `CHECK`s the state, and returns `None` here instead.
    pub fn is_device_management_error_user_actionable(&self) -> Option<bool> {
        match &self.details {
            Details::DeviceManagementError { details } => Some(details.is_user_actionable()),
            _ => None,
        }
    }

    /// Returns the platform details of the device management error. The C++
    /// `CHECK`s the state, and returns `None` here instead.
    pub fn get_device_management_error_details(&self) -> Option<&dyn DeviceManagementErrorDetails> {
        match &self.details {
            Details::DeviceManagementError { details } => Some(details.as_ref()),
            _ => None,
        }
    }
}

impl fmt::Display for GoogleServiceAuthError {
    /// The C++ `ToString()`, through `ToString` of `Display`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details {
            Details::None => Ok(()),
            Details::InvalidGaiaCredentials { reason } => write!(
                f,
                "Invalid credentials ({}).",
                invalid_credentials_reason_to_string(*reason)
            ),
            Details::AccountNotFound => f.write_str("Not authorized."),
            Details::ConnectionFailed { network_error } => {
                write!(f, "Connection failed ({}).", network_error)
            }
            Details::ServiceUnavailable { error_message } => write!(
                f,
                "Service unavailable; try again later ({}).",
                error_message
            ),
            Details::RequestCanceled => f.write_str("Request canceled."),
            Details::UnexpectedServiceResponse { error_message } => {
                write!(f, "Unexpected service response ({})", error_message)
            }
            Details::ServiceError { error_message } => {
                write!(f, "Service responded with error: '{}'", error_message)
            }
            Details::ScopeLimitedUnrecoverableError { reason } => write!(
                f,
                "OAuth scope error ({}).",
                scope_limited_unrecoverable_error_reason_to_string(*reason)
            ),
            Details::ChallengeResponseRequired { .. } => {
                f.write_str("Service responded with a token binding challenge.")
            }
            Details::DeviceManagementError { details } => write!(
                f,
                "Device management error (is_user_actionable: {})",
                if details.is_user_actionable() {
                    "true"
                } else {
                    "false"
                }
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_FAILED;

    #[test]
    fn default_has_no_error() {
        let error = GoogleServiceAuthError::default();
        assert_eq!(error.state(), State::None);
        assert!(!error.is_persistent_error());
        assert_eq!(error.error_message(), "");
        assert_eq!(error.to_string(), "");
    }

    #[test]
    fn state_values_match_chromium() {
        assert_eq!(State::None as i32, 0);
        assert_eq!(State::ConnectionFailed as i32, 3);
        assert_eq!(State::DeviceManagementError as i32, 16);
        assert_eq!(DEPRECATED_STATE_COUNT, 6);
    }

    #[test]
    fn transient_and_persistent_errors() {
        let connection = GoogleServiceAuthError::from_connection_error(ERR_FAILED);
        assert!(connection.is_transient_error());
        assert!(!connection.is_persistent_error());
        assert_eq!(connection.get_network_error(), Some(ERR_FAILED));
        assert_eq!(connection.to_string(), "Connection failed (-2).");

        let rejected = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        );
        assert!(rejected.is_persistent_error());
        assert_eq!(
            rejected.get_invalid_gaia_credentials_reason(),
            Some(InvalidGaiaCredentialsReason::CredentialsRejectedByServer)
        );
        assert_eq!(
            rejected.to_string(),
            "Invalid credentials (credentials rejected by server)."
        );
    }

    #[test]
    fn accessors_of_other_states_return_none() {
        let error = GoogleServiceAuthError::create_request_canceled();
        assert_eq!(error.get_network_error(), None);
        assert_eq!(error.get_token_binding_challenge(), None);
        assert_eq!(error.get_invalid_gaia_credentials_reason(), None);
        assert_eq!(error.get_scope_limited_unrecoverable_error_reason(), None);
        assert_eq!(error.is_device_management_error_user_actionable(), None);
        assert!(error.get_device_management_error_details().is_none());
    }

    #[test]
    fn messages_follow_the_chromium_text() {
        assert_eq!(
            GoogleServiceAuthError::from_service_unavailable("busy").to_string(),
            "Service unavailable; try again later (busy)."
        );
        assert_eq!(
            GoogleServiceAuthError::from_unexpected_service_response("x").to_string(),
            "Unexpected service response (x)"
        );
        assert_eq!(
            GoogleServiceAuthError::from_service_error("bad").to_string(),
            "Service responded with error: 'bad'"
        );
        assert_eq!(
            GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
                ScopeLimitedUnrecoverableErrorReason::AccessDenied
            )
            .to_string(),
            "OAuth scope error (access denied)."
        );
        assert_eq!(
            GoogleServiceAuthError::create_account_not_found().to_string(),
            "Not authorized."
        );
        assert_eq!(
            GoogleServiceAuthError::from_token_binding_challenge("c").to_string(),
            "Service responded with a token binding challenge."
        );
    }

    #[test]
    fn scope_errors_are_persistent() {
        let error = GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
            ScopeLimitedUnrecoverableErrorReason::InvalidScope,
        );
        assert!(error.is_scope_persistent_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            error.get_scope_limited_unrecoverable_error_reason(),
            Some(ScopeLimitedUnrecoverableErrorReason::InvalidScope)
        );
    }

    #[test]
    fn equality_compares_state_and_message() {
        assert_eq!(
            GoogleServiceAuthError::from_service_error("a"),
            GoogleServiceAuthError::from_service_error("a")
        );
        assert_ne!(
            GoogleServiceAuthError::from_service_error("a"),
            GoogleServiceAuthError::from_service_error("b")
        );
        assert_ne!(
            GoogleServiceAuthError::from_service_error("a"),
            GoogleServiceAuthError::from_unexpected_service_response("a")
        );
    }

    #[test]
    fn is_valid_accepts_every_state() {
        assert!(GoogleServiceAuthError::is_valid(
            State::DeviceManagementError
        ));
    }

    /// The fake of `gaia::FakeDeviceManagementErrorDetails` in
    /// `gaia_auth_test_util.cc`.
    struct FakeDeviceManagementErrorDetails;

    impl DeviceManagementErrorDetails for FakeDeviceManagementErrorDetails {
        fn clone_box(&self) -> Box<dyn DeviceManagementErrorDetails> {
            Box::new(FakeDeviceManagementErrorDetails)
        }

        fn equals(&self, _other: &dyn DeviceManagementErrorDetails) -> bool {
            true
        }

        fn is_user_actionable(&self) -> bool {
            false
        }
    }

    fn create_fake_device_management_error_details() -> Box<dyn DeviceManagementErrorDetails> {
        Box::new(FakeDeviceManagementErrorDetails)
    }

    #[test]
    fn from_connection_error() {
        let error = GoogleServiceAuthError::from_connection_error(-7);
        assert_eq!(State::ConnectionFailed, error.state());
        assert_eq!(Some(-7), error.get_network_error());
        assert!(error.is_transient_error());
        assert!(!error.is_persistent_error());
    }

    #[test]
    fn from_service_unavailable() {
        let error = GoogleServiceAuthError::from_service_unavailable("Foo");
        assert_eq!(State::ServiceUnavailable, error.state());
        assert_eq!("Foo", error.error_message());
        assert!(error.is_transient_error());
        assert!(!error.is_persistent_error());
    }

    #[test]
    fn create_request_canceled_is_transient() {
        let error = GoogleServiceAuthError::create_request_canceled();
        assert_eq!(State::RequestCanceled, error.state());
        assert!(error.is_transient_error());
        assert!(!error.is_persistent_error());
    }

    #[test]
    fn from_token_binding_challenge() {
        let error = GoogleServiceAuthError::from_token_binding_challenge("Foo");
        assert_eq!(State::ChallengeResponseRequired, error.state());
        assert_eq!(Some("Foo"), error.get_token_binding_challenge());
        assert!(error.is_transient_error());
        assert!(!error.is_persistent_error());
    }

    #[test]
    fn from_service_error() {
        let error = GoogleServiceAuthError::from_service_error("Foo");
        assert_eq!(State::ServiceError, error.state());
        assert_eq!("Foo", error.error_message());
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
    }

    #[test]
    fn from_unexpected_service_response() {
        let error = GoogleServiceAuthError::from_unexpected_service_response("Foo");
        assert_eq!(State::UnexpectedServiceResponse, error.state());
        assert_eq!("Foo", error.error_message());
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
    }

    #[test]
    fn from_device_management_error() {
        let error = GoogleServiceAuthError::from_device_management_error(
            create_fake_device_management_error_details(),
        );
        assert_eq!(State::DeviceManagementError, error.state());
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            Some(false),
            error.is_device_management_error_user_actionable()
        );
        assert!(error.get_device_management_error_details().is_some());
        assert_eq!(
            error.to_string(),
            "Device management error (is_user_actionable: false)"
        );
    }

    #[test]
    fn copy_of_device_management_error_is_equal() {
        let error = GoogleServiceAuthError::from_device_management_error(
            create_fake_device_management_error_details(),
        );
        assert_eq!(error, error.clone());
    }

    #[test]
    fn from_invalid_gaia_credentials_reason() {
        let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        );
        assert_eq!(State::InvalidGaiaCredentials, error.state());
        assert_eq!(
            Some(InvalidGaiaCredentialsReason::CredentialsRejectedByServer),
            error.get_invalid_gaia_credentials_reason()
        );
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            "Invalid credentials (credentials rejected by server).",
            error.to_string()
        );
    }

    #[test]
    fn from_invalid_gaia_credentials_reason_token_binding_generation_failed() {
        let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed,
        );
        assert_eq!(State::InvalidGaiaCredentials, error.state());
        assert_eq!(
            Some(InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed),
            error.get_invalid_gaia_credentials_reason()
        );
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            "Invalid credentials (token binding assertion generation failed).",
            error.to_string()
        );
    }

    #[test]
    fn from_invalid_gaia_credentials_reason_token_binding_rejected_by_server() {
        let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer,
        );
        assert_eq!(State::InvalidGaiaCredentials, error.state());
        assert_eq!(
            Some(InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer),
            error.get_invalid_gaia_credentials_reason()
        );
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            "Invalid credentials (token binding assertion rejected by server).",
            error.to_string()
        );
    }

    #[test]
    fn from_scope_limited_unrecoverable_error_reason() {
        let error = GoogleServiceAuthError::from_scope_limited_unrecoverable_error_reason(
            ScopeLimitedUnrecoverableErrorReason::AdminPolicyEnforced,
        );
        assert_eq!(State::ScopeLimitedUnrecoverableError, error.state());
        assert_eq!(
            Some(ScopeLimitedUnrecoverableErrorReason::AdminPolicyEnforced),
            error.get_scope_limited_unrecoverable_error_reason()
        );
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
        assert_eq!(
            "OAuth scope error (admin policy enforced).",
            error.to_string()
        );
    }

    #[test]
    fn create_account_not_found() {
        let error = GoogleServiceAuthError::create_account_not_found();
        assert_eq!(State::AccountNotFound, error.state());
        assert!(!error.is_transient_error());
        assert!(error.is_persistent_error());
    }

    #[test]
    fn auth_error_none() {
        let error = GoogleServiceAuthError::auth_error_none();
        assert_eq!(State::None, error.state());
        assert!(!error.is_transient_error());
        assert!(!error.is_persistent_error());
    }
}
