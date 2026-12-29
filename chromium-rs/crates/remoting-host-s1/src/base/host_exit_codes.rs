// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Exit codes of the host process. Ports `remoting/host/base/host_exit_codes.{h,cc}`.

use remoting_base_s1::name_value_map::{value_to_name, value_to_name_unchecked, NameMapElement};

/// `HostExitCodes`: an unscoped C++ enum, kept as one with its values.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum HostExitCodes {
    // Error codes that don't indicate a permanent error condition.
    kSuccessExitCode = 0,
    kReservedForX11ExitCode = 1,
    kInitializationFailed = 2,
    kInvalidCommandLineExitCode = 3,
    kNoPermissionExitCode = 4,
    kAgentProcessBrokerDisconnected = 5,
    /// The Windows host service stopped to load a deferred update.
    kRestartForUpdateExitCode = 6,
    // Error codes that do indicate a permanent error condition.
    kInvalidHostConfigurationExitCode = 100,
    kInvalidHostIdExitCode = 101,
    kInvalidOAuthCredentialsExitCode = 102,
    kInvalidHostDomainExitCode = 103,
    kTerminatedByAgentProcessBroker = 104,
    kUsernameMismatchExitCode = 105,
    kHostDeletedExitCode = 106,
    kRemoteAccessDisallowedExitCode = 107,
    kCpuNotSupported = 108,
}

#[allow(non_upper_case_globals)]
impl HostExitCodes {
    /// `kMinPermanentErrorExitCode`. It is an alias of another value, which
    /// an enum cannot repeat, so it is a constant.
    pub const kMinPermanentErrorExitCode: HostExitCodes =
        HostExitCodes::kInvalidHostConfigurationExitCode;
    /// `kMaxPermanentErrorExitCode`.
    pub const kMaxPermanentErrorExitCode: HostExitCodes = HostExitCodes::kCpuNotSupported;
}

/// `kHostExitCodeStrings`. Values are kept as `i32`, so that unknown codes
/// can be looked up too. `kReservedForX11ExitCode` has no name.
const HOST_EXIT_CODE_STRINGS: &[NameMapElement<i32>] = &[
    NameMapElement {
        value: HostExitCodes::kSuccessExitCode as i32,
        name: "SUCCESS_EXIT",
    },
    NameMapElement {
        value: HostExitCodes::kInitializationFailed as i32,
        name: "INITIALIZATION_FAILED",
    },
    NameMapElement {
        value: HostExitCodes::kInvalidCommandLineExitCode as i32,
        name: "INVALID_COMMAND_LINE",
    },
    NameMapElement {
        value: HostExitCodes::kNoPermissionExitCode as i32,
        name: "NO_PERMISSION",
    },
    NameMapElement {
        value: HostExitCodes::kAgentProcessBrokerDisconnected as i32,
        name: "AGENT_PROCESS_BROKER_DISCONNECTED",
    },
    NameMapElement {
        value: HostExitCodes::kRestartForUpdateExitCode as i32,
        name: "RESTART_FOR_UPDATE",
    },
    NameMapElement {
        value: HostExitCodes::kInvalidHostConfigurationExitCode as i32,
        name: "INVALID_HOST_CONFIGURATION",
    },
    NameMapElement {
        value: HostExitCodes::kInvalidHostIdExitCode as i32,
        name: "INVALID_HOST_ID",
    },
    NameMapElement {
        value: HostExitCodes::kInvalidOAuthCredentialsExitCode as i32,
        name: "INVALID_OAUTH_CREDENTIALS",
    },
    NameMapElement {
        value: HostExitCodes::kInvalidHostDomainExitCode as i32,
        name: "INVALID_HOST_DOMAIN",
    },
    NameMapElement {
        value: HostExitCodes::kTerminatedByAgentProcessBroker as i32,
        name: "TERMINATED_BY_AGENT_PROCESS_BROKER",
    },
    NameMapElement {
        value: HostExitCodes::kUsernameMismatchExitCode as i32,
        name: "USERNAME_MISMATCH",
    },
    NameMapElement {
        value: HostExitCodes::kHostDeletedExitCode as i32,
        name: "HOST_DELETED",
    },
    NameMapElement {
        value: HostExitCodes::kRemoteAccessDisallowedExitCode as i32,
        name: "REMOTE_ACCESS_DISALLOWED",
    },
    NameMapElement {
        value: HostExitCodes::kCpuNotSupported as i32,
        name: "CPU_NOT_SUPPORTED",
    },
];

/// `ExitCodeToString`. A code that is not in the table gives an empty string
/// in release builds, after a `debug_assert` (see `value_to_name`).
pub fn exit_code_to_string(exit_code: HostExitCodes) -> &'static str {
    value_to_name(HOST_EXIT_CODE_STRINGS, exit_code as i32)
}

/// `ExitCodeToStringUnchecked`: the name of any integer, or `None` if the
/// code has no name (C++ returns a null pointer).
pub fn exit_code_to_string_unchecked(exit_code: i32) -> Option<&'static str> {
    value_to_name_unchecked(HOST_EXIT_CODE_STRINGS, exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_known_codes() {
        assert_eq!(
            exit_code_to_string(HostExitCodes::kSuccessExitCode),
            "SUCCESS_EXIT"
        );
        assert_eq!(
            exit_code_to_string(HostExitCodes::kCpuNotSupported),
            "CPU_NOT_SUPPORTED"
        );
        assert_eq!(exit_code_to_string_unchecked(101), Some("INVALID_HOST_ID"));
        assert_eq!(exit_code_to_string_unchecked(1), None);
        assert_eq!(exit_code_to_string_unchecked(999), None);
        assert_eq!(HostExitCodes::kMinPermanentErrorExitCode as i32, 100);
        assert_eq!(HostExitCodes::kMaxPermanentErrorExitCode as i32, 108);
    }
}
