// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_items_collection/core/fail_state.{h,cc}`.

use std::fmt;

/// `offline_items_collection::FailState`: why an offline item failed. The
/// discriminants are the C++ values, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FailState {
    /// `FailState::NO_FAILURE`.
    NoFailure = 0,
    /// `FailState::CANNOT_DOWNLOAD`.
    CannotDownload = 1,
    /// `FailState::NETWORK_INSTABILITY`.
    NetworkInstability = 2,
    /// `FailState::FILE_FAILED`.
    FileFailed = 3,
    /// `FailState::FILE_ACCESS_DENIED`.
    FileAccessDenied = 4,
    /// `FailState::FILE_NO_SPACE`.
    FileNoSpace = 5,
    /// `FailState::FILE_NAME_TOO_LONG`.
    FileNameTooLong = 6,
    /// `FailState::FILE_TOO_LARGE`.
    FileTooLarge = 7,
    /// `FailState::FILE_VIRUS_INFECTED`.
    FileVirusInfected = 8,
    /// `FailState::FILE_TRANSIENT_ERROR`.
    FileTransientError = 9,
    /// `FailState::FILE_BLOCKED`.
    FileBlocked = 10,
    /// `FailState::FILE_SECURITY_CHECK_FAILED`.
    FileSecurityCheckFailed = 11,
    /// `FailState::FILE_TOO_SHORT`.
    FileTooShort = 12,
    /// `FailState::FILE_HASH_MISMATCH`.
    FileHashMismatch = 13,
    /// `FailState::FILE_SAME_AS_SOURCE`.
    FileSameAsSource = 14,
    /// `FailState::NETWORK_FAILED`.
    NetworkFailed = 15,
    /// `FailState::NETWORK_TIMEOUT`.
    NetworkTimeout = 16,
    /// `FailState::NETWORK_DISCONNECTED`.
    NetworkDisconnected = 17,
    /// `FailState::NETWORK_SERVER_DOWN`.
    NetworkServerDown = 18,
    /// `FailState::NETWORK_INVALID_REQUEST`.
    NetworkInvalidRequest = 19,
    /// `FailState::SERVER_FAILED`.
    ServerFailed = 20,
    /// `FailState::SERVER_NO_RANGE`.
    ServerNoRange = 21,
    /// `FailState::SERVER_BAD_CONTENT`.
    ServerBadContent = 22,
    /// `FailState::SERVER_UNAUTHORIZED`.
    ServerUnauthorized = 23,
    /// `FailState::SERVER_CERT_PROBLEM`.
    ServerCertProblem = 24,
    /// `FailState::SERVER_FORBIDDEN`.
    ServerForbidden = 25,
    /// `FailState::SERVER_UNREACHABLE`.
    ServerUnreachable = 26,
    /// `FailState::SERVER_CONTENT_LENGTH_MISMATCH`.
    ServerContentLengthMismatch = 27,
    /// `FailState::SERVER_CROSS_ORIGIN_REDIRECT`.
    ServerCrossOriginRedirect = 28,
    /// `FailState::USER_CANCELED`.
    UserCanceled = 29,
    /// `FailState::USER_SHUTDOWN`.
    UserShutdown = 30,
    /// `FailState::CRASH`.
    Crash = 31,
    /// `FailState::LOCAL_DOWNLOAD_BLOCKED`.
    LocalDownloadBlocked = 32,
}

/// Every state, in the order of the discriminants.
const ALL_FAIL_STATES: [FailState; 33] = [
    FailState::NoFailure,
    FailState::CannotDownload,
    FailState::NetworkInstability,
    FailState::FileFailed,
    FailState::FileAccessDenied,
    FailState::FileNoSpace,
    FailState::FileNameTooLong,
    FailState::FileTooLarge,
    FailState::FileVirusInfected,
    FailState::FileTransientError,
    FailState::FileBlocked,
    FailState::FileSecurityCheckFailed,
    FailState::FileTooShort,
    FailState::FileHashMismatch,
    FailState::FileSameAsSource,
    FailState::NetworkFailed,
    FailState::NetworkTimeout,
    FailState::NetworkDisconnected,
    FailState::NetworkServerDown,
    FailState::NetworkInvalidRequest,
    FailState::ServerFailed,
    FailState::ServerNoRange,
    FailState::ServerBadContent,
    FailState::ServerUnauthorized,
    FailState::ServerCertProblem,
    FailState::ServerForbidden,
    FailState::ServerUnreachable,
    FailState::ServerContentLengthMismatch,
    FailState::ServerCrossOriginRedirect,
    FailState::UserCanceled,
    FailState::UserShutdown,
    FailState::Crash,
    FailState::LocalDownloadBlocked,
];

/// `ToFailState(int value, FailState* fail_state)`: returns the state with the
/// given value, or `None` when the value is not one of the states.
pub fn to_fail_state(value: i32) -> Option<FailState> {
    usize::try_from(value)
        .ok()
        .and_then(|index| ALL_FAIL_STATES.get(index).copied())
}

impl fmt::Display for FailState {
    /// The name of the state, as `operator<<` writes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            FailState::NoFailure => "NO_FAILURE",
            FailState::CannotDownload => "CANNOT_DOWNLOAD",
            FailState::NetworkInstability => "NETWORK_INSTABILITY",
            FailState::FileFailed => "FILE_FAILED",
            FailState::FileAccessDenied => "FILE_ACCESS_DENIED",
            FailState::FileNoSpace => "FILE_NO_SPACE",
            FailState::FileNameTooLong => "FILE_NAME_TOO_LONG",
            FailState::FileTooLarge => "FILE_TOO_LARGE",
            FailState::FileVirusInfected => "FILE_VIRUS_INFECTED",
            FailState::FileTransientError => "FILE_TRANSIENT_ERROR",
            FailState::FileBlocked => "FILE_BLOCKED",
            FailState::FileSecurityCheckFailed => "FILE_SECURITY_CHECK_FAILED",
            FailState::FileTooShort => "FILE_TOO_SHORT",
            FailState::FileHashMismatch => "FILE_HASH_MISMATCH",
            FailState::FileSameAsSource => "FILE_SAME_AS_SOURCE",
            FailState::NetworkFailed => "NETWORK_FAILED",
            FailState::NetworkTimeout => "NETWORK_TIMEOUT",
            FailState::NetworkDisconnected => "NETWORK_DISCONNECTED",
            FailState::NetworkServerDown => "NETWORK_SERVER_DOWN",
            FailState::NetworkInvalidRequest => "NETWORK_INVALID_REQUEST",
            FailState::ServerFailed => "SERVER_FAILED",
            FailState::ServerNoRange => "SERVER_NO_RANGE",
            FailState::ServerBadContent => "SERVER_BAD_CONTENT",
            FailState::ServerUnauthorized => "SERVER_UNAUTHORIZED",
            FailState::ServerCertProblem => "SERVER_CERT_PROBLEM",
            FailState::ServerForbidden => "SERVER_FORBIDDEN",
            FailState::ServerUnreachable => "SERVER_UNREACHABLE",
            FailState::ServerContentLengthMismatch => "SERVER_CONTENT_LENGTH_MISMATCH",
            FailState::ServerCrossOriginRedirect => "SERVER_CROSS_ORIGIN_REDIRECT",
            FailState::UserCanceled => "USER_CANCELED",
            FailState::UserShutdown => "USER_SHUTDOWN",
            FailState::Crash => "CRASH",
            FailState::LocalDownloadBlocked => "LOCAL_DOWNLOAD_BLOCKED",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_range() {
        assert_eq!(Some(FailState::NoFailure), to_fail_state(0));
        assert_eq!(Some(FailState::CannotDownload), to_fail_state(1));
        assert_eq!(Some(FailState::FileFailed), to_fail_state(3));
        assert_eq!(Some(FailState::LocalDownloadBlocked), to_fail_state(32));
        assert_eq!(None, to_fail_state(33));
        assert_eq!(None, to_fail_state(-1));
        assert_eq!(None, to_fail_state(i32::MIN));
        assert_eq!(None, to_fail_state(i32::MAX));
        for value in 0..33 {
            let state = to_fail_state(value);
            assert_eq!(Some(value), state.map(|state| state as i32));
        }
    }

    #[test]
    fn display_names() {
        assert_eq!("NO_FAILURE", FailState::NoFailure.to_string());
        assert_eq!(
            "FILE_HASH_MISMATCH",
            FailState::FileHashMismatch.to_string()
        );
        assert_eq!(
            "SERVER_CROSS_ORIGIN_REDIRECT",
            FailState::ServerCrossOriginRedirect.to_string()
        );
        assert_eq!(
            "LOCAL_DOWNLOAD_BLOCKED",
            FailState::LocalDownloadBlocked.to_string()
        );
    }
}
