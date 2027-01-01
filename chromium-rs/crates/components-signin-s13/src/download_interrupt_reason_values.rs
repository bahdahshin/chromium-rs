// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The reasons of an interrupted download, from
//! `components/download/public/common/download_interrupt_reason_values.h`.
//!
//! That file is an X-macro list, `INTERRUPT_REASON(NAME, value)`, which the
//! includers expand. Its values are stored by the embedder, so they must not
//! change. The entries are here in the same order, with the same values and
//! names. `DOWNLOAD_INTERRUPT_REASON_NONE` (0) and the other values that the
//! includers add are not in this file, and are not here.

/// The entries of `download_interrupt_reason_values.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DownloadInterruptReasonValue {
    /// `FILE_FAILED`.
    FileFailed = 1,
    /// `FILE_ACCESS_DENIED`.
    FileAccessDenied = 2,
    /// `FILE_NO_SPACE`.
    FileNoSpace = 3,
    /// `FILE_NAME_TOO_LONG`.
    FileNameTooLong = 5,
    /// `FILE_TOO_LARGE`.
    FileTooLarge = 6,
    /// `FILE_VIRUS_INFECTED`.
    FileVirusInfected = 7,
    /// `FILE_TRANSIENT_ERROR`.
    FileTransientError = 10,
    /// `FILE_BLOCKED`.
    FileBlocked = 11,
    /// `FILE_SECURITY_CHECK_FAILED`.
    FileSecurityCheckFailed = 12,
    /// `FILE_TOO_SHORT`.
    FileTooShort = 13,
    /// `FILE_HASH_MISMATCH`.
    FileHashMismatch = 14,
    /// `FILE_SAME_AS_SOURCE`.
    FileSameAsSource = 15,
    /// `NETWORK_FAILED`.
    NetworkFailed = 20,
    /// `NETWORK_TIMEOUT`.
    NetworkTimeout = 21,
    /// `NETWORK_DISCONNECTED`.
    NetworkDisconnected = 22,
    /// `NETWORK_SERVER_DOWN`.
    NetworkServerDown = 23,
    /// `NETWORK_INVALID_REQUEST`.
    NetworkInvalidRequest = 24,
    /// `SERVER_FAILED`.
    ServerFailed = 30,
    /// `SERVER_NO_RANGE`.
    ServerNoRange = 31,
    /// `SERVER_PRECONDITION`.
    ServerPrecondition = 32,
    /// `SERVER_BAD_CONTENT`.
    ServerBadContent = 33,
    /// `SERVER_UNAUTHORIZED`.
    ServerUnauthorized = 34,
    /// `SERVER_CERT_PROBLEM`.
    ServerCertProblem = 35,
    /// `SERVER_FORBIDDEN`.
    ServerForbidden = 36,
    /// `SERVER_UNREACHABLE`.
    ServerUnreachable = 37,
    /// `SERVER_CONTENT_LENGTH_MISMATCH`.
    ServerContentLengthMismatch = 38,
    /// `SERVER_CROSS_ORIGIN_REDIRECT`.
    ServerCrossOriginRedirect = 39,
    /// `USER_CANCELED`.
    UserCanceled = 40,
    /// `USER_SHUTDOWN`.
    UserShutdown = 41,
    /// `CRASH`.
    Crash = 50,
    /// `LOCAL_DOWNLOAD_BLOCKED`.
    LocalDownloadBlocked = 51,
}

/// Every entry with its C++ name, in the order of the header.
pub const INTERRUPT_REASON_ENTRIES: [(&str, DownloadInterruptReasonValue); 31] = [
    ("FILE_FAILED", DownloadInterruptReasonValue::FileFailed),
    (
        "FILE_ACCESS_DENIED",
        DownloadInterruptReasonValue::FileAccessDenied,
    ),
    ("FILE_NO_SPACE", DownloadInterruptReasonValue::FileNoSpace),
    (
        "FILE_NAME_TOO_LONG",
        DownloadInterruptReasonValue::FileNameTooLong,
    ),
    ("FILE_TOO_LARGE", DownloadInterruptReasonValue::FileTooLarge),
    (
        "FILE_VIRUS_INFECTED",
        DownloadInterruptReasonValue::FileVirusInfected,
    ),
    (
        "FILE_TRANSIENT_ERROR",
        DownloadInterruptReasonValue::FileTransientError,
    ),
    ("FILE_BLOCKED", DownloadInterruptReasonValue::FileBlocked),
    (
        "FILE_SECURITY_CHECK_FAILED",
        DownloadInterruptReasonValue::FileSecurityCheckFailed,
    ),
    ("FILE_TOO_SHORT", DownloadInterruptReasonValue::FileTooShort),
    (
        "FILE_HASH_MISMATCH",
        DownloadInterruptReasonValue::FileHashMismatch,
    ),
    (
        "FILE_SAME_AS_SOURCE",
        DownloadInterruptReasonValue::FileSameAsSource,
    ),
    (
        "NETWORK_FAILED",
        DownloadInterruptReasonValue::NetworkFailed,
    ),
    (
        "NETWORK_TIMEOUT",
        DownloadInterruptReasonValue::NetworkTimeout,
    ),
    (
        "NETWORK_DISCONNECTED",
        DownloadInterruptReasonValue::NetworkDisconnected,
    ),
    (
        "NETWORK_SERVER_DOWN",
        DownloadInterruptReasonValue::NetworkServerDown,
    ),
    (
        "NETWORK_INVALID_REQUEST",
        DownloadInterruptReasonValue::NetworkInvalidRequest,
    ),
    ("SERVER_FAILED", DownloadInterruptReasonValue::ServerFailed),
    (
        "SERVER_NO_RANGE",
        DownloadInterruptReasonValue::ServerNoRange,
    ),
    (
        "SERVER_PRECONDITION",
        DownloadInterruptReasonValue::ServerPrecondition,
    ),
    (
        "SERVER_BAD_CONTENT",
        DownloadInterruptReasonValue::ServerBadContent,
    ),
    (
        "SERVER_UNAUTHORIZED",
        DownloadInterruptReasonValue::ServerUnauthorized,
    ),
    (
        "SERVER_CERT_PROBLEM",
        DownloadInterruptReasonValue::ServerCertProblem,
    ),
    (
        "SERVER_FORBIDDEN",
        DownloadInterruptReasonValue::ServerForbidden,
    ),
    (
        "SERVER_UNREACHABLE",
        DownloadInterruptReasonValue::ServerUnreachable,
    ),
    (
        "SERVER_CONTENT_LENGTH_MISMATCH",
        DownloadInterruptReasonValue::ServerContentLengthMismatch,
    ),
    (
        "SERVER_CROSS_ORIGIN_REDIRECT",
        DownloadInterruptReasonValue::ServerCrossOriginRedirect,
    ),
    ("USER_CANCELED", DownloadInterruptReasonValue::UserCanceled),
    ("USER_SHUTDOWN", DownloadInterruptReasonValue::UserShutdown),
    ("CRASH", DownloadInterruptReasonValue::Crash),
    (
        "LOCAL_DOWNLOAD_BLOCKED",
        DownloadInterruptReasonValue::LocalDownloadBlocked,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_have_the_values_of_the_header() {
        assert_eq!(INTERRUPT_REASON_ENTRIES.len(), 31);
        for (name, code) in INTERRUPT_REASON_ENTRIES {
            let expected = match name {
                "FILE_FAILED" => 1,
                "FILE_ACCESS_DENIED" => 2,
                "FILE_NO_SPACE" => 3,
                "FILE_NAME_TOO_LONG" => 5,
                "FILE_TOO_LARGE" => 6,
                "FILE_VIRUS_INFECTED" => 7,
                "FILE_TRANSIENT_ERROR" => 10,
                "FILE_BLOCKED" => 11,
                "FILE_SECURITY_CHECK_FAILED" => 12,
                "FILE_TOO_SHORT" => 13,
                "FILE_HASH_MISMATCH" => 14,
                "FILE_SAME_AS_SOURCE" => 15,
                "NETWORK_FAILED" => 20,
                "NETWORK_TIMEOUT" => 21,
                "NETWORK_DISCONNECTED" => 22,
                "NETWORK_SERVER_DOWN" => 23,
                "NETWORK_INVALID_REQUEST" => 24,
                "SERVER_FAILED" => 30,
                "SERVER_NO_RANGE" => 31,
                "SERVER_PRECONDITION" => 32,
                "SERVER_BAD_CONTENT" => 33,
                "SERVER_UNAUTHORIZED" => 34,
                "SERVER_CERT_PROBLEM" => 35,
                "SERVER_FORBIDDEN" => 36,
                "SERVER_UNREACHABLE" => 37,
                "SERVER_CONTENT_LENGTH_MISMATCH" => 38,
                "SERVER_CROSS_ORIGIN_REDIRECT" => 39,
                "USER_CANCELED" => 40,
                "USER_SHUTDOWN" => 41,
                "CRASH" => 50,
                "LOCAL_DOWNLOAD_BLOCKED" => 51,
                _ => panic!("unexpected entry"),
            };
            assert_eq!(code as i32, expected, "{name}");
        }
    }

    #[test]
    fn first_last_and_a_few_in_the_middle() {
        assert_eq!(INTERRUPT_REASON_ENTRIES[0].0, "FILE_FAILED");
        assert_eq!(DownloadInterruptReasonValue::FileFailed as i32, 1);
        assert_eq!(INTERRUPT_REASON_ENTRIES[30].0, "LOCAL_DOWNLOAD_BLOCKED");
        assert_eq!(
            DownloadInterruptReasonValue::LocalDownloadBlocked as i32,
            51
        );
        assert_eq!(DownloadInterruptReasonValue::NetworkFailed as i32, 20);
        assert_eq!(
            DownloadInterruptReasonValue::ServerCrossOriginRedirect as i32,
            39
        );
        assert_eq!(DownloadInterruptReasonValue::UserCanceled as i32, 40);
    }
}
