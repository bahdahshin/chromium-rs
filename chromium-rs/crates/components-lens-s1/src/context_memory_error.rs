// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/personal_context/core/context_memory_error.{h,cc}`:
//! the error of a context memory request.

// The HTTP status codes from `net/http/http_status_code.h` that are used here.
const HTTP_BAD_REQUEST: i32 = 400;
const HTTP_UNAUTHORIZED: i32 = 401;
const HTTP_FORBIDDEN: i32 = 403;
const HTTP_PROXY_AUTHENTICATION_REQUIRED: i32 = 407;
const HTTP_TOO_MANY_REQUESTS: i32 = 429;

/// `ContextMemoryError::ExecutionError`. The values are recorded in metrics
/// and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionError {
    Unknown = 0,
    /// The request was invalid.
    InvalidRequest = 1,
    /// The request was throttled.
    RequestThrottled = 2,
    /// User permission errors such as not signed-in or not allowed.
    PermissionDenied = 3,
    /// Other generic failures.
    GenericFailure = 4,
    /// Retryable error occurred in server.
    RetryableError = 5,
    /// Non-retryable error occurred in server.
    NonRetryableError = 6,
    /// The request was cancelled by the client.
    Cancelled = 7,
    /// The response could not be parsed.
    ResponseParseError = 8,
}

impl ExecutionError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ResponseParseError;
}

/// Contains the error details of the context memory request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextMemoryError {
    error: ExecutionError,
}

impl ContextMemoryError {
    fn new(error: ExecutionError) -> Self {
        Self { error }
    }

    /// `FromHttpStatusCode()`. `response_code` is the numeric HTTP status.
    pub fn from_http_status_code(response_code: i32) -> Self {
        match response_code {
            HTTP_BAD_REQUEST => Self::new(ExecutionError::InvalidRequest),
            HTTP_UNAUTHORIZED | HTTP_FORBIDDEN | HTTP_PROXY_AUTHENTICATION_REQUIRED => {
                Self::new(ExecutionError::PermissionDenied)
            }
            HTTP_TOO_MANY_REQUESTS => Self::new(ExecutionError::RequestThrottled),
            _ => Self::new(ExecutionError::GenericFailure),
        }
    }

    /// `FromExecutionError()`.
    pub fn from_execution_error(error: ExecutionError) -> Self {
        Self::new(error)
    }

    /// `error()`.
    pub fn error(&self) -> ExecutionError {
        self.error
    }

    /// `transient()`: whether the error is transient and may succeed if the
    /// request is retried. The C++ code calls `NOTREACHED()` for `kUnknown`;
    /// this port returns `false` for it instead.
    pub fn transient(&self) -> bool {
        match self.error {
            ExecutionError::InvalidRequest
            | ExecutionError::PermissionDenied
            | ExecutionError::NonRetryableError
            | ExecutionError::Cancelled
            | ExecutionError::ResponseParseError
            | ExecutionError::Unknown => false,
            ExecutionError::RequestThrottled
            | ExecutionError::GenericFailure
            | ExecutionError::RetryableError => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_http_status_code_maps_known_codes() {
        assert_eq!(
            ContextMemoryError::from_http_status_code(HTTP_BAD_REQUEST).error(),
            ExecutionError::InvalidRequest
        );
        for code in [
            HTTP_UNAUTHORIZED,
            HTTP_FORBIDDEN,
            HTTP_PROXY_AUTHENTICATION_REQUIRED,
        ] {
            assert_eq!(
                ContextMemoryError::from_http_status_code(code).error(),
                ExecutionError::PermissionDenied
            );
        }
        assert_eq!(
            ContextMemoryError::from_http_status_code(HTTP_TOO_MANY_REQUESTS).error(),
            ExecutionError::RequestThrottled
        );
        assert_eq!(
            ContextMemoryError::from_http_status_code(500).error(),
            ExecutionError::GenericFailure
        );
    }

    #[test]
    fn from_execution_error_keeps_the_error() {
        assert_eq!(
            ContextMemoryError::from_execution_error(ExecutionError::Cancelled).error(),
            ExecutionError::Cancelled
        );
    }

    #[test]
    fn transient_follows_the_error_kind() {
        let transient = |error| ContextMemoryError::from_execution_error(error).transient();
        assert!(transient(ExecutionError::RequestThrottled));
        assert!(transient(ExecutionError::GenericFailure));
        assert!(transient(ExecutionError::RetryableError));
        assert!(!transient(ExecutionError::InvalidRequest));
        assert!(!transient(ExecutionError::PermissionDenied));
        assert!(!transient(ExecutionError::NonRetryableError));
        assert!(!transient(ExecutionError::Cancelled));
        assert!(!transient(ExecutionError::ResponseParseError));
    }

    #[test]
    fn max_value_is_the_last_error() {
        assert_eq!(ExecutionError::MAX_VALUE as i32, 8);
    }
}
