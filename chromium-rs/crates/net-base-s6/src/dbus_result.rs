// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/dbus_result.h` and `dbus/dbus_result.cc`.
//!
//! `GetResult()` takes the error name of a D-Bus error response and returns
//! the matching `DBusResult`. The error names are the `DBUS_ERROR_*` macros
//! of libdbus. The header `dbus-protocol.h` is not in the source tree, so the
//! names were typed from the libdbus convention and not compared with it.

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::ErrorResponse;

/// `dbus::DBusResult`: the result of a D-Bus call, recorded in histograms.
/// The values are the same as in the C++ enum, since they are recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DBusResult {
    Success = 0,
    ErrorNoReply = 1,
    ErrorTimeout = 2,
    ErrorTimedOut = 3,
    ErrorNotSupported = 4,
    ErrorAccessDenied = 5,
    ErrorDisconnected = 6,
    ErrorResponseMissing = 7,
    ErrorUnknown = 8,
    ErrorFailed = 9,
    ErrorNoMemory = 10,
    ErrorServiceUnknown = 11,
    ErrorNameHasNoOwner = 12,
    ErrorIoError = 13,
    ErrorBadAddress = 14,
    ErrorLimitsExceeded = 15,
    ErrorAuthFailed = 16,
    ErrorNoServer = 17,
    ErrorNoNetwork = 18,
    ErrorAddressInUse = 19,
    ErrorInvalidArgs = 20,
    ErrorFileNotFound = 21,
    ErrorFileExists = 22,
    ErrorUnknownMethod = 23,
    ErrorUnknownObject = 24,
    ErrorUnknownInterface = 25,
    ErrorUnknownProperty = 26,
    ErrorPropertyReadOnly = 27,
    ErrorMatchRuleNotFound = 28,
    ErrorMatchRuleInvalid = 29,
    ErrorSpawnExecFailed = 30,
    ErrorSpawnForkFailed = 31,
    ErrorSpawnChildExited = 32,
    ErrorSpawnChildSignaled = 33,
    ErrorSpawnFailed = 34,
    ErrorSpawnSetupFailed = 35,
    ErrorSpawnConfigInvalid = 36,
    ErrorSpawnServiceInvalid = 37,
    ErrorSpawnServiceNotFound = 38,
    ErrorSpawnPermissionsInvalid = 39,
    ErrorSpawnFileInvalid = 40,
    ErrorSpawnNoMemory = 41,
    ErrorUnixProcessIdUnknown = 42,
    ErrorInvalidSignature = 43,
    ErrorInvalidFileContent = 44,
    ErrorSelinuxSecurityContextUnknown = 45,
    ErrorAdtAuditDataUnknown = 46,
    ErrorObjectPathInUse = 47,
    ErrorInconsistentMessage = 48,
    ErrorInteractiveAuthorizationRequired = 49,
    ErrorNotContainer = 50,
}

impl DBusResult {
    /// `DBusResult::kMaxValue`.
    pub const MAX_VALUE: DBusResult = DBusResult::ErrorNotContainer;

    /// The value that is recorded in a histogram.
    pub const fn as_sample(self) -> i64 {
        self as i64
    }
}

/// The error names of the C++ `GetResult()`, in the order of its `if` chain.
/// Where two entries have the same name, the first one wins.
const ERROR_NAME_RESULTS: &[(&str, DBusResult)] = &[
    (
        "org.freedesktop.DBus.Error.NoReply",
        DBusResult::ErrorNoReply,
    ),
    (
        "org.freedesktop.DBus.Error.Timeout",
        DBusResult::ErrorTimeout,
    ),
    (
        "org.freedesktop.DBus.Error.TimedOut",
        DBusResult::ErrorTimedOut,
    ),
    (
        "org.freedesktop.DBus.Error.NotSupported",
        DBusResult::ErrorNotSupported,
    ),
    (
        "org.freedesktop.DBus.Error.AccessDenied",
        DBusResult::ErrorAccessDenied,
    ),
    (
        "org.freedesktop.DBus.Error.Disconnected",
        DBusResult::ErrorDisconnected,
    ),
    ("org.freedesktop.DBus.Error.Failed", DBusResult::ErrorFailed),
    (
        "org.freedesktop.DBus.Error.NoMemory",
        DBusResult::ErrorNoMemory,
    ),
    (
        "org.freedesktop.DBus.Error.ServiceUnknown",
        DBusResult::ErrorServiceUnknown,
    ),
    (
        "org.freedesktop.DBus.Error.NameHasNoOwner",
        DBusResult::ErrorNameHasNoOwner,
    ),
    (
        "org.freedesktop.DBus.Error.IOError",
        DBusResult::ErrorIoError,
    ),
    (
        "org.freedesktop.DBus.Error.BadAddress",
        DBusResult::ErrorBadAddress,
    ),
    (
        "org.freedesktop.DBus.Error.LimitsExceeded",
        DBusResult::ErrorLimitsExceeded,
    ),
    (
        "org.freedesktop.DBus.Error.AuthFailed",
        DBusResult::ErrorAuthFailed,
    ),
    (
        "org.freedesktop.DBus.Error.NoServer",
        DBusResult::ErrorNoServer,
    ),
    (
        "org.freedesktop.DBus.Error.NoNetwork",
        DBusResult::ErrorNoNetwork,
    ),
    (
        "org.freedesktop.DBus.Error.AddressInUse",
        DBusResult::ErrorAddressInUse,
    ),
    (
        "org.freedesktop.DBus.Error.InvalidArgs",
        DBusResult::ErrorInvalidArgs,
    ),
    (
        "org.freedesktop.DBus.Error.FileNotFound",
        DBusResult::ErrorFileNotFound,
    ),
    (
        "org.freedesktop.DBus.Error.FileExists",
        DBusResult::ErrorFileExists,
    ),
    (
        "org.freedesktop.DBus.Error.UnknownMethod",
        DBusResult::ErrorUnknownMethod,
    ),
    (
        "org.freedesktop.DBus.Error.UnknownObject",
        DBusResult::ErrorUnknownObject,
    ),
    (
        "org.freedesktop.DBus.Error.UnknownInterface",
        DBusResult::ErrorUnknownInterface,
    ),
    (
        "org.freedesktop.DBus.Error.UnknownProperty",
        DBusResult::ErrorUnknownProperty,
    ),
    (
        "org.freedesktop.DBus.Error.PropertyReadOnly",
        DBusResult::ErrorPropertyReadOnly,
    ),
    (
        "org.freedesktop.DBus.Error.MatchRuleNotFound",
        DBusResult::ErrorMatchRuleNotFound,
    ),
    (
        "org.freedesktop.DBus.Error.MatchRuleInvalid",
        DBusResult::ErrorMatchRuleInvalid,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ExecFailed",
        DBusResult::ErrorSpawnExecFailed,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ForkFailed",
        DBusResult::ErrorSpawnForkFailed,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ChildExited",
        DBusResult::ErrorSpawnChildExited,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ChildSignaled",
        DBusResult::ErrorSpawnChildSignaled,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.Failed",
        DBusResult::ErrorSpawnFailed,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.SetupFailed",
        DBusResult::ErrorSpawnSetupFailed,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ConfigInvalid",
        DBusResult::ErrorSpawnConfigInvalid,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ServiceInvalid",
        DBusResult::ErrorSpawnServiceInvalid,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.ServiceNotFound",
        DBusResult::ErrorSpawnServiceNotFound,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.PermissionsInvalid",
        DBusResult::ErrorSpawnPermissionsInvalid,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.FileInvalid",
        DBusResult::ErrorSpawnFileInvalid,
    ),
    (
        "org.freedesktop.DBus.Error.Spawn.NoMemory",
        DBusResult::ErrorSpawnNoMemory,
    ),
    (
        "org.freedesktop.DBus.Error.UnixProcessIdUnknown",
        DBusResult::ErrorUnixProcessIdUnknown,
    ),
    (
        "org.freedesktop.DBus.Error.InvalidSignature",
        DBusResult::ErrorInvalidSignature,
    ),
    (
        "org.freedesktop.DBus.Error.InvalidFileContent",
        DBusResult::ErrorInvalidFileContent,
    ),
    (
        "org.freedesktop.DBus.Error.SELinuxSecurityContextUnknown",
        DBusResult::ErrorSelinuxSecurityContextUnknown,
    ),
    (
        "org.freedesktop.DBus.Error.AdtAuditDataUnknown",
        DBusResult::ErrorAdtAuditDataUnknown,
    ),
    (
        "org.freedesktop.DBus.Error.ObjectPathInUse",
        DBusResult::ErrorObjectPathInUse,
    ),
    (
        "org.freedesktop.DBus.Error.InconsistentMessage",
        DBusResult::ErrorInconsistentMessage,
    ),
    (
        "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
        DBusResult::ErrorInteractiveAuthorizationRequired,
    ),
];

/// The result for an error name, as the C++ `if` chain gives it. A name that
/// is not in the table gives `ErrorUnknown`.
fn result_for_error_name(error_name: &str) -> DBusResult {
    ERROR_NAME_RESULTS
        .iter()
        .find(|(name, _)| *name == error_name)
        .map_or(DBusResult::ErrorUnknown, |(_, result)| *result)
}

/// The part of `GetResult()` that works on the error name. `None` is a null
/// response.
pub fn get_result_for_error_name(error_name: Option<&str>) -> DBusResult {
    match error_name {
        None => DBusResult::ErrorResponseMissing,
        Some(name) => result_for_error_name(name),
    }
}

/// `dbus::GetResult(ErrorResponse* response)`. A missing response gives
/// `ErrorResponseMissing`.
pub fn get_result<L: LibDbus>(response: Option<&ErrorResponse<L>>) -> DBusResult {
    match response {
        None => DBusResult::ErrorResponseMissing,
        Some(response) => result_for_error_name(&response.get_error_name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_response_is_missing() {
        assert_eq!(
            get_result_for_error_name(None),
            DBusResult::ErrorResponseMissing
        );
    }

    #[test]
    fn known_names_map_to_their_results() {
        assert_eq!(
            get_result_for_error_name(Some("org.freedesktop.DBus.Error.NoReply")),
            DBusResult::ErrorNoReply
        );
        assert_eq!(
            get_result_for_error_name(Some("org.freedesktop.DBus.Error.Timeout")),
            DBusResult::ErrorTimeout
        );
        assert_eq!(
            get_result_for_error_name(Some("org.freedesktop.DBus.Error.TimedOut")),
            DBusResult::ErrorTimedOut
        );
        assert_eq!(
            get_result_for_error_name(Some("org.freedesktop.DBus.Error.Spawn.ChildSignaled")),
            DBusResult::ErrorSpawnChildSignaled
        );
        assert_eq!(
            get_result_for_error_name(Some(
                "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
            )),
            DBusResult::ErrorInteractiveAuthorizationRequired
        );
    }

    #[test]
    fn unknown_and_empty_names_are_unknown() {
        assert_eq!(
            get_result_for_error_name(Some("org.example.Error.Other")),
            DBusResult::ErrorUnknown
        );
        assert_eq!(
            get_result_for_error_name(Some("")),
            DBusResult::ErrorUnknown
        );
        // Names are compared exactly, not by case.
        assert_eq!(
            get_result_for_error_name(Some("org.freedesktop.dbus.error.failed")),
            DBusResult::ErrorUnknown
        );
    }

    #[test]
    fn samples_match_the_enum_values() {
        assert_eq!(DBusResult::Success.as_sample(), 0);
        assert_eq!(DBusResult::MAX_VALUE.as_sample(), 50);
    }
}
