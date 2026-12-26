// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/syncer_error.h` and `.cc`.

use std::fmt;

use net_base_s2::net_errors::error_to_short_string;
use net_http_s1::http_status_code::HttpStatusCode;

use super::sync_protocol_error::{get_sync_error_type_string, SyncProtocolErrorType};

/// `SyncerError::Type`: which kind of result a sync cycle has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyncerErrorType {
    Success,
    NetworkError,
    HttpError,
    ProtocolError,
    ProtocolViolationError,
}

impl SyncerErrorType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ProtocolViolationError;
}

/// `SyncerError`: all the possible results of a sync cycle.
///
/// The C++ stores the value in a `std::variant`. Here each case is a variant of
/// this enum, and [`SyncerError::type_`] gives the index of the case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncerError {
    Success,
    /// A network error code, such as `net::ERR_*`.
    NetworkError(i32),
    HttpError(HttpStatusCode),
    ProtocolError(SyncProtocolErrorType),
    ProtocolViolationError,
}

impl SyncerError {
    /// `SyncerError::Success`.
    pub fn success() -> Self {
        Self::Success
    }

    /// `SyncerError::NetworkError`.
    pub fn network_error(error_code: i32) -> Self {
        Self::NetworkError(error_code)
    }

    /// `SyncerError::HttpError`.
    pub fn http_error(status_code: HttpStatusCode) -> Self {
        Self::HttpError(status_code)
    }

    /// `SyncerError::ProtocolError`. `SYNC_SUCCESS` gives [`SyncerError::Success`],
    /// as the C++ does.
    pub fn protocol_error(error_type: SyncProtocolErrorType) -> Self {
        if error_type == SyncProtocolErrorType::SyncSuccess {
            return Self::success();
        }
        Self::ProtocolError(error_type)
    }

    /// `SyncerError::ProtocolViolationError`.
    pub fn protocol_violation_error() -> Self {
        Self::ProtocolViolationError
    }

    /// `SyncerError::type`: which case this is.
    pub fn type_(&self) -> SyncerErrorType {
        match self {
            Self::Success => SyncerErrorType::Success,
            Self::NetworkError(_) => SyncerErrorType::NetworkError,
            Self::HttpError(_) => SyncerErrorType::HttpError,
            Self::ProtocolError(_) => SyncerErrorType::ProtocolError,
            Self::ProtocolViolationError => SyncerErrorType::ProtocolViolationError,
        }
    }

    /// `SyncerError::GetNetworkErrorOrDie`.
    ///
    /// # Panics
    ///
    /// Panics if this is not a network error. The C++ crashes in the same case.
    pub fn get_network_error_or_die(&self) -> i32 {
        match self {
            Self::NetworkError(code) => *code,
            _ => panic!("SyncerError is not a network error"),
        }
    }

    /// `SyncerError::GetHttpErrorOrDie`.
    ///
    /// # Panics
    ///
    /// Panics if this is not an HTTP error. The C++ crashes in the same case.
    pub fn get_http_error_or_die(&self) -> HttpStatusCode {
        match self {
            Self::HttpError(status) => *status,
            _ => panic!("SyncerError is not an HTTP error"),
        }
    }

    /// `SyncerError::GetProtocolErrorOrDie`.
    ///
    /// # Panics
    ///
    /// Panics if this is not a protocol error. The C++ crashes in the same case.
    pub fn get_protocol_error_or_die(&self) -> SyncProtocolErrorType {
        match self {
            Self::ProtocolError(error_type) => *error_type,
            _ => panic!("SyncerError is not a protocol error"),
        }
    }

    /// `SyncerError::ToString`.
    pub fn describe(&self) -> String {
        match self {
            Self::Success => "Success".to_string(),
            Self::NetworkError(error_code) => {
                format!("Network error ({})", error_to_short_string(*error_code))
            }
            Self::HttpError(status_code) => format!("HTTP error ({})", status_code.0),
            Self::ProtocolError(error_type) => {
                format!(
                    "Protocol error ({})",
                    get_sync_error_type_string(*error_type)
                )
            }
            Self::ProtocolViolationError => "Protocol violation error".to_string(),
        }
    }
}

impl fmt::Display for SyncerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_success_becomes_success() {
        let error = SyncerError::protocol_error(SyncProtocolErrorType::SyncSuccess);
        assert_eq!(error, SyncerError::Success);
        assert_eq!(error.type_(), SyncerErrorType::Success);
    }

    #[test]
    fn protocol_error_keeps_its_type() {
        let error = SyncerError::protocol_error(SyncProtocolErrorType::Throttled);
        assert_eq!(error.type_(), SyncerErrorType::ProtocolError);
        assert_eq!(
            error.get_protocol_error_or_die(),
            SyncProtocolErrorType::Throttled
        );
        assert_eq!(error.describe(), "Protocol error (THROTTLED)");
    }

    #[test]
    fn violation_describes_itself() {
        let error = SyncerError::protocol_violation_error();
        assert_eq!(error.type_(), SyncerErrorType::ProtocolViolationError);
        assert_eq!(error.to_string(), "Protocol violation error");
    }

    #[test]
    fn network_error_keeps_its_code() {
        let error = SyncerError::network_error(-7);
        assert_eq!(error.get_network_error_or_die(), -7);
        assert_eq!(error.type_(), SyncerErrorType::NetworkError);
    }

    #[test]
    fn max_value_is_the_last_type() {
        assert_eq!(
            SyncerErrorType::MAX_VALUE,
            SyncerErrorType::ProtocolViolationError
        );
    }
}
