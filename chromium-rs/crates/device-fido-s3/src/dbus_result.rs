// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Part of `dbus/dbus_result.h` and `dbus/dbus_result.cc`, which are outside
//! this slice. The enum `DBusResult` is ported in full. `GetResult()` takes the
//! error name of the response, not the response itself, and `None` where the C++
//! passes a null response.
//!
//! The error names are the `DBUS_ERROR_*` macros of libdbus. They are typed
//! from libdbus's `dbus-protocol.h`, which is not in the source tree, so they
//! were not compared with it.

/// `dbus::DBusResult`: the result of a D-Bus call, for the UMA histograms.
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

/// The error names of the C++ `GetResult()`, in its order. Where two entries
/// have the same name, the first one wins, as in the C++ `if` chain.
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

/// `dbus::GetResult()`. `error_name` is the name of the error response, or
/// `None` if there is no response. Unknown names give `ErrorUnknown`.
pub fn get_result(error_name: Option<&str>) -> DBusResult {
    let Some(error_name) = error_name else {
        return DBusResult::ErrorResponseMissing;
    };
    ERROR_NAME_RESULTS
        .iter()
        .find(|(name, _)| *name == error_name)
        .map_or(DBusResult::ErrorUnknown, |(_, result)| *result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_response_is_missing() {
        assert_eq!(DBusResult::ErrorResponseMissing, get_result(None));
    }

    #[test]
    fn known_and_unknown_names() {
        assert_eq!(
            DBusResult::ErrorUnknownObject,
            get_result(Some("org.freedesktop.DBus.Error.UnknownObject"))
        );
        assert_eq!(
            DBusResult::ErrorUnknown,
            get_result(Some("org.example.Error.Nope"))
        );
        assert_eq!(DBusResult::ErrorUnknown, get_result(Some("")));
    }

    #[test]
    fn values_match_the_enum() {
        assert_eq!(0, DBusResult::Success.as_sample());
        assert_eq!(50, DBusResult::MAX_VALUE.as_sample());
    }
}
