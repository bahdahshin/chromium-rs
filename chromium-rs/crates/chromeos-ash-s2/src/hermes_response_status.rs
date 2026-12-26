// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/hermes/hermes_response_status.h` and `.cc`.
//!
//! The names of the Hermes D-Bus errors are constants of `cros_system_api`, which
//! is not in the source tree. They are taken from the caller through the trait
//! [`HermesErrorNames`].

use std::fmt;

/// `HermesResponseStatus`: the response status of Hermes client method calls.
/// The values are persisted to logs, so they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HermesResponseStatus {
    Success = 0,
    ErrorAlreadyDisabled = 1,
    ErrorAlreadyEnabled = 2,
    ErrorInvalidActivationCode = 3,
    ErrorInvalidIccid = 4,
    ErrorInvalidParameter = 5,
    ErrorNeedConfirmationCode = 6,
    ErrorSendNotificationFailure = 7,
    ErrorTestProfileInProd = 8,
    ErrorUnknown = 9,
    ErrorUnsupported = 10,
    ErrorWrongState = 11,
    ErrorInvalidResponse = 12,
    ErrorNoResponse = 13,
    ErrorMalformedResponse = 14,
    ErrorInternalLpaFailure = 15,
    ErrorBadRequest = 16,
    ErrorBadNotification = 17,
    ErrorPendingProfile = 18,
    ErrorSendApduFailure = 19,
    ErrorSendHttpsFailure = 20,
    ErrorUnexpectedModemManagerState = 21,
    ErrorModemMessageProcessing = 22,
    ErrorEmptyResponse = 23,
    ErrorUnknownResponse = 24,
}

/// `kMaxValue`: the last value of [`HermesResponseStatus`].
pub const MAX_VALUE: HermesResponseStatus = HermesResponseStatus::ErrorUnknownResponse;

/// `kHermesUserErrorCodes`: the codes that may be a result of user error.
pub const HERMES_USER_ERROR_CODES: [HermesResponseStatus; 4] = [
    HermesResponseStatus::ErrorMalformedResponse,
    HermesResponseStatus::ErrorAlreadyDisabled,
    HermesResponseStatus::ErrorAlreadyEnabled,
    HermesResponseStatus::ErrorInvalidActivationCode,
];

/// `DBUS_ERROR_NO_REPLY` from libdbus: the error of a D-Bus call that got no reply.
pub const DBUS_ERROR_NO_REPLY: &str = "org.freedesktop.DBus.Error.NoReply";

/// The names of the Hermes D-Bus errors, from `cros_system_api`'s
/// `hermes/dbus-constants.h`. The caller implements this trait.
pub trait HermesErrorNames {
    fn already_disabled(&self) -> &str;
    fn already_enabled(&self) -> &str;
    fn invalid_activation_code(&self) -> &str;
    fn invalid_iccid(&self) -> &str;
    fn invalid_parameter(&self) -> &str;
    fn need_confirmation_code(&self) -> &str;
    fn send_notification_failure(&self) -> &str;
    fn test_profile_in_prod(&self) -> &str;
    fn unsupported(&self) -> &str;
    fn wrong_state(&self) -> &str;
    fn no_response(&self) -> &str;
    fn malformed_response(&self) -> &str;
    fn internal_lpa_failure(&self) -> &str;
    fn bad_request(&self) -> &str;
    fn bad_notification(&self) -> &str;
    fn pending_profile(&self) -> &str;
    fn send_apdu_failure(&self) -> &str;
    fn send_https_failure(&self) -> &str;
    fn unexpected_modem_manager_state(&self) -> &str;
    fn modem_message_processing(&self) -> &str;
    fn unknown(&self) -> &str;
}

/// `HermesResponseStatusFromErrorName`: the status for a D-Bus error name.
///
/// The names are checked in the order of the C++ code, so a name that equals two
/// of them gives the first status. An empty name gives
/// [`HermesResponseStatus::ErrorEmptyResponse`], and any other unknown name gives
/// [`HermesResponseStatus::ErrorUnknownResponse`].
pub fn hermes_response_status_from_error_name(
    error_name: &str,
    names: &impl HermesErrorNames,
) -> HermesResponseStatus {
    use HermesResponseStatus as S;
    let checks: [(&str, HermesResponseStatus); 20] = [
        (names.already_disabled(), S::ErrorAlreadyDisabled),
        (names.already_enabled(), S::ErrorAlreadyEnabled),
        (
            names.invalid_activation_code(),
            S::ErrorInvalidActivationCode,
        ),
        (names.invalid_iccid(), S::ErrorInvalidIccid),
        (names.invalid_parameter(), S::ErrorInvalidParameter),
        (names.need_confirmation_code(), S::ErrorNeedConfirmationCode),
        (
            names.send_notification_failure(),
            S::ErrorSendNotificationFailure,
        ),
        (names.test_profile_in_prod(), S::ErrorTestProfileInProd),
        (names.unsupported(), S::ErrorUnsupported),
        (names.wrong_state(), S::ErrorWrongState),
        (names.no_response(), S::ErrorNoResponse),
        (names.malformed_response(), S::ErrorMalformedResponse),
        (names.internal_lpa_failure(), S::ErrorInternalLpaFailure),
        (names.bad_request(), S::ErrorBadRequest),
        (names.bad_notification(), S::ErrorBadNotification),
        (names.pending_profile(), S::ErrorPendingProfile),
        (names.send_apdu_failure(), S::ErrorSendApduFailure),
        (names.send_https_failure(), S::ErrorSendHttpsFailure),
        (
            names.unexpected_modem_manager_state(),
            S::ErrorUnexpectedModemManagerState,
        ),
        (
            names.modem_message_processing(),
            S::ErrorModemMessageProcessing,
        ),
    ];
    // `kErrorNoResponse` also matches the libdbus no-reply error.
    for (name, status) in checks {
        if error_name == name || (status == S::ErrorNoResponse && error_name == DBUS_ERROR_NO_REPLY)
        {
            return status;
        }
    }
    if error_name == names.unknown() {
        return S::ErrorUnknown;
    }
    if error_name.is_empty() {
        return S::ErrorEmptyResponse;
    }
    S::ErrorUnknownResponse
}

impl fmt::Display for HermesResponseStatus {
    /// `operator<<`: writes the name of the status in brackets, such as
    /// `[kErrorUnknown]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Success => "[kSuccess]",
            Self::ErrorAlreadyDisabled => "[kErrorAlreadyDisabled]",
            Self::ErrorAlreadyEnabled => "[kErrorAlreadyEnabled]",
            Self::ErrorInvalidActivationCode => "[kErrorInvalidActivationCode]",
            Self::ErrorInvalidIccid => "[kErrorInvalidIccid]",
            Self::ErrorInvalidParameter => "[kErrorInvalidParameter]",
            Self::ErrorNeedConfirmationCode => "[kErrorNeedConfirmationCode]",
            Self::ErrorSendNotificationFailure => "[kErrorSendNotificationFailure]",
            Self::ErrorTestProfileInProd => "[kErrorTestProfileInProd]",
            Self::ErrorUnknown => "[kErrorUnknown]",
            Self::ErrorUnsupported => "[kErrorUnsupported]",
            Self::ErrorWrongState => "[kErrorWrongState]",
            Self::ErrorInvalidResponse => "[kErrorInvalidResponse]",
            Self::ErrorNoResponse => "[kErrorNoResponse]",
            Self::ErrorMalformedResponse => "[kErrorMalformedResponse]",
            Self::ErrorInternalLpaFailure => "[kErrorInternalLpaFailure]",
            Self::ErrorBadRequest => "[kErrorBadRequest]",
            Self::ErrorBadNotification => "[kErrorBadNotification]",
            Self::ErrorPendingProfile => "[kErrorPendingProfile]",
            Self::ErrorSendApduFailure => "[kErrorSendApduFailure]",
            Self::ErrorSendHttpsFailure => "[kErrorSendHttpsFailure]",
            Self::ErrorUnexpectedModemManagerState => "[kErrorUnexpectedModemManagerState]",
            Self::ErrorModemMessageProcessing => "[kErrorModemMessageProcessing]",
            Self::ErrorEmptyResponse => "[kErrorEmptyResponse]",
            Self::ErrorUnknownResponse => "[kErrorUnknownResponse]",
        };
        f.write_str(text)
    }
}

/// `HermesResponseCallback`: receives only a status.
pub type HermesResponseCallback = Box<dyn FnOnce(HermesResponseStatus)>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Stand-in names. They are not the real `cros_system_api` values, which are
    /// not in the tree, so these tests check the mapping only.
    struct TestNames;

    impl HermesErrorNames for TestNames {
        fn already_disabled(&self) -> &str {
            "test.AlreadyDisabled"
        }
        fn already_enabled(&self) -> &str {
            "test.AlreadyEnabled"
        }
        fn invalid_activation_code(&self) -> &str {
            "test.InvalidActivationCode"
        }
        fn invalid_iccid(&self) -> &str {
            "test.InvalidIccid"
        }
        fn invalid_parameter(&self) -> &str {
            "test.InvalidParameter"
        }
        fn need_confirmation_code(&self) -> &str {
            "test.NeedConfirmationCode"
        }
        fn send_notification_failure(&self) -> &str {
            "test.SendNotificationFailure"
        }
        fn test_profile_in_prod(&self) -> &str {
            "test.TestProfileInProd"
        }
        fn unsupported(&self) -> &str {
            "test.Unsupported"
        }
        fn wrong_state(&self) -> &str {
            "test.WrongState"
        }
        fn no_response(&self) -> &str {
            "test.NoResponse"
        }
        fn malformed_response(&self) -> &str {
            "test.MalformedResponse"
        }
        fn internal_lpa_failure(&self) -> &str {
            "test.InternalLpaFailure"
        }
        fn bad_request(&self) -> &str {
            "test.BadRequest"
        }
        fn bad_notification(&self) -> &str {
            "test.BadNotification"
        }
        fn pending_profile(&self) -> &str {
            "test.PendingProfile"
        }
        fn send_apdu_failure(&self) -> &str {
            "test.SendApduFailure"
        }
        fn send_https_failure(&self) -> &str {
            "test.SendHttpsFailure"
        }
        fn unexpected_modem_manager_state(&self) -> &str {
            "test.UnexpectedModemManagerState"
        }
        fn modem_message_processing(&self) -> &str {
            "test.ModemMessageProcessing"
        }
        fn unknown(&self) -> &str {
            "test.Unknown"
        }
    }

    #[test]
    fn error_names_map_to_statuses() {
        let names = TestNames;
        assert_eq!(
            hermes_response_status_from_error_name("test.InvalidIccid", &names),
            HermesResponseStatus::ErrorInvalidIccid
        );
        assert_eq!(
            hermes_response_status_from_error_name("test.Unknown", &names),
            HermesResponseStatus::ErrorUnknown
        );
        assert_eq!(
            hermes_response_status_from_error_name("test.ModemMessageProcessing", &names),
            HermesResponseStatus::ErrorModemMessageProcessing
        );
    }

    #[test]
    fn no_reply_and_empty_and_other_names() {
        let names = TestNames;
        assert_eq!(
            hermes_response_status_from_error_name(DBUS_ERROR_NO_REPLY, &names),
            HermesResponseStatus::ErrorNoResponse
        );
        assert_eq!(
            hermes_response_status_from_error_name("test.NoResponse", &names),
            HermesResponseStatus::ErrorNoResponse
        );
        assert_eq!(
            hermes_response_status_from_error_name("", &names),
            HermesResponseStatus::ErrorEmptyResponse
        );
        assert_eq!(
            hermes_response_status_from_error_name("something.else", &names),
            HermesResponseStatus::ErrorUnknownResponse
        );
    }

    #[test]
    fn display_writes_bracketed_name() {
        assert_eq!(HermesResponseStatus::Success.to_string(), "[kSuccess]");
        assert_eq!(
            HermesResponseStatus::ErrorUnknownResponse.to_string(),
            "[kErrorUnknownResponse]"
        );
        assert_eq!(MAX_VALUE, HermesResponseStatus::ErrorUnknownResponse);
    }

    #[test]
    fn user_error_codes_are_the_four_listed() {
        assert_eq!(HERMES_USER_ERROR_CODES.len(), 4);
        assert!(HERMES_USER_ERROR_CODES.contains(&HermesResponseStatus::ErrorAlreadyEnabled));
    }
}
