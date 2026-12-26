// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/optimization_guide_model_execution_error.{h,cc}`.

use std::fmt;

use chromium_proto::components::optimization_guide::proto::model_execution::{
    ErrorResponse, ErrorState,
};
use net_http_s1::http_status_code::HttpStatusCode;

/// `OptimizationGuideModelExecutionError::ModelExecutionError`. The values are
/// recorded in histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelExecutionError {
    /// Not an error that is sent. See [`OptimizationGuideModelExecutionError::transient`].
    Unknown = 0,
    /// The request was invalid.
    InvalidRequest = 1,
    /// The request was throttled.
    RequestThrottled = 2,
    /// User permission errors such as not signed-in or not allowed to execute
    /// model.
    PermissionDenied = 3,
    /// Other generic failures.
    GenericFailure = 4,
    /// Retryable error occurred in server.
    RetryableError = 5,
    /// Non-retryable error occurred in server.
    NonRetryableError = 6,
    /// Unsupported language.
    UnsupportedLanguage = 7,
    /// Request was filtered.
    Filtered = 8,
    /// Response was disabled.
    Disabled = 9,
    /// The request was cancelled.
    Cancelled = 10,
    /// The response quality was deemed to be low quality.
    ResponseLowQuality = 11,
}

impl ModelExecutionError {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: Self = Self::ResponseLowQuality;
}

/// `operator<<` for `ModelExecutionError`: the name without the `k` prefix.
impl fmt::Display for ModelExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Unknown => "Unknown",
            Self::InvalidRequest => "InvalidRequest",
            Self::RequestThrottled => "RequestThrottled",
            Self::PermissionDenied => "PermissionDenied",
            Self::GenericFailure => "GenericFailure",
            Self::RetryableError => "RetryableError",
            Self::NonRetryableError => "NonRetryableError",
            Self::UnsupportedLanguage => "UnsupportedLanguage",
            Self::Filtered => "Filtered",
            Self::Disabled => "Disabled",
            Self::Cancelled => "Cancelled",
            Self::ResponseLowQuality => "ResponseLowQuality",
        };
        f.write_str(name)
    }
}

/// Contains the error details of model execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptimizationGuideModelExecutionError {
    error: ModelExecutionError,
}

impl OptimizationGuideModelExecutionError {
    /// `FromHttpStatusCode`.
    pub fn from_http_status_code(response_code: HttpStatusCode) -> Self {
        let error = if response_code == HttpStatusCode::HTTP_BAD_REQUEST {
            ModelExecutionError::InvalidRequest
        } else if response_code == HttpStatusCode::HTTP_UNAUTHORIZED
            || response_code == HttpStatusCode::HTTP_FORBIDDEN
            || response_code == HttpStatusCode::HTTP_PROXY_AUTHENTICATION_REQUIRED
        {
            ModelExecutionError::PermissionDenied
        } else if response_code == HttpStatusCode::HTTP_TOO_MANY_REQUESTS {
            ModelExecutionError::RequestThrottled
        } else {
            ModelExecutionError::GenericFailure
        };
        Self::new(error)
    }

    /// `FromModelExecutionServerError`. An error state that the proto does not
    /// list gives `GenericFailure`.
    pub fn from_model_execution_server_error(error: ErrorResponse) -> Self {
        let state = error.error_state();
        let error = if state == ErrorState::ERROR_STATE_UNSPECIFIED {
            ModelExecutionError::GenericFailure
        } else if state == ErrorState::ERROR_STATE_INTERNAL_SERVER_ERROR_RETRY {
            ModelExecutionError::RetryableError
        } else if state == ErrorState::ERROR_STATE_INTERNAL_SERVER_ERROR_NO_RETRY {
            ModelExecutionError::NonRetryableError
        } else if state == ErrorState::ERROR_STATE_UNSUPPORTED_LANGUAGE {
            ModelExecutionError::UnsupportedLanguage
        } else if state == ErrorState::ERROR_STATE_FILTERED {
            ModelExecutionError::Filtered
        } else if state == ErrorState::ERROR_STATE_REQUEST_THROTTLED
            || state == ErrorState::ERROR_STATE_QUOTA_EXCEEDED
        {
            ModelExecutionError::RequestThrottled
        } else if state == ErrorState::ERROR_STATE_DISABLED
            || state == ErrorState::ERROR_STATE_REQUEST_DISABLED
        {
            ModelExecutionError::Disabled
        } else {
            ModelExecutionError::GenericFailure
        };
        Self::new(error)
    }

    /// `FromModelExecutionError`.
    pub fn from_model_execution_error(error: ModelExecutionError) -> Self {
        Self::new(error)
    }

    fn new(error: ModelExecutionError) -> Self {
        Self { error }
    }

    /// `error()`.
    pub fn error(&self) -> ModelExecutionError {
        self.error
    }

    /// Returns whether the error is transient and may succeed if the request was
    /// retried.
    ///
    /// `Unknown` is a `NOTREACHED()` in C++. Here it is a `debug_assert!`, and
    /// the result is `false` in builds without debug assertions.
    pub fn transient(&self) -> bool {
        match self.error {
            ModelExecutionError::InvalidRequest
            | ModelExecutionError::PermissionDenied
            | ModelExecutionError::NonRetryableError
            | ModelExecutionError::UnsupportedLanguage
            | ModelExecutionError::Filtered
            | ModelExecutionError::Disabled
            | ModelExecutionError::ResponseLowQuality => false,
            ModelExecutionError::RequestThrottled
            | ModelExecutionError::GenericFailure
            | ModelExecutionError::RetryableError
            | ModelExecutionError::Cancelled => true,
            ModelExecutionError::Unknown => {
                debug_assert!(false, "kUnknown is not a sent error");
                false
            }
        }
    }

    /// Returns whether model quality log entry should be added for the error.
    ///
    /// `Unknown` is a `NOTREACHED()` in C++. Here it is a `debug_assert!`, and
    /// the result is `false` in builds without debug assertions.
    pub fn should_log_model_quality(&self) -> bool {
        match self.error {
            ModelExecutionError::Filtered
            | ModelExecutionError::UnsupportedLanguage
            | ModelExecutionError::NonRetryableError
            | ModelExecutionError::RetryableError
            | ModelExecutionError::ResponseLowQuality => true,
            ModelExecutionError::InvalidRequest
            | ModelExecutionError::PermissionDenied
            | ModelExecutionError::Disabled
            | ModelExecutionError::RequestThrottled
            | ModelExecutionError::GenericFailure
            | ModelExecutionError::Cancelled => false,
            ModelExecutionError::Unknown => {
                debug_assert!(false, "kUnknown is not a sent error");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::model_execution::ErrorResponse;

    type Error = OptimizationGuideModelExecutionError;
    type Code = ModelExecutionError;

    fn create_model_execution_error_from_error_state(
        error_state: ErrorState,
    ) -> OptimizationGuideModelExecutionError {
        let error_response = ErrorResponse {
            error_state: Some(error_state),
            ..ErrorResponse::default()
        };
        Error::from_model_execution_server_error(error_response)
    }

    #[test]
    fn from_http_status_code() {
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_BAD_REQUEST).error(),
            Code::InvalidRequest
        );
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_UNAUTHORIZED).error(),
            Code::PermissionDenied
        );
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_FORBIDDEN).error(),
            Code::PermissionDenied
        );
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_PROXY_AUTHENTICATION_REQUIRED)
                .error(),
            Code::PermissionDenied
        );
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_TOO_MANY_REQUESTS).error(),
            Code::RequestThrottled
        );
        assert_eq!(
            Error::from_http_status_code(HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR).error(),
            Code::GenericFailure
        );
    }

    #[test]
    fn should_log_model_quality() {
        assert!(
            create_model_execution_error_from_error_state(ErrorState::ERROR_STATE_FILTERED)
                .should_log_model_quality()
        );
        assert!(create_model_execution_error_from_error_state(
            ErrorState::ERROR_STATE_UNSUPPORTED_LANGUAGE
        )
        .should_log_model_quality());
        assert!(create_model_execution_error_from_error_state(
            ErrorState::ERROR_STATE_INTERNAL_SERVER_ERROR_RETRY
        )
        .should_log_model_quality());
        assert!(create_model_execution_error_from_error_state(
            ErrorState::ERROR_STATE_INTERNAL_SERVER_ERROR_NO_RETRY
        )
        .should_log_model_quality());
        assert!(!create_model_execution_error_from_error_state(
            ErrorState::ERROR_STATE_REQUEST_THROTTLED
        )
        .should_log_model_quality());
        assert!(
            !create_model_execution_error_from_error_state(ErrorState::ERROR_STATE_DISABLED)
                .should_log_model_quality()
        );
    }

    #[test]
    fn transient_and_display() {
        assert!(Error::from_model_execution_error(Code::GenericFailure).transient());
        assert!(!Error::from_model_execution_error(Code::Filtered).transient());
        assert!(Error::from_model_execution_error(Code::Cancelled).transient());
        assert_eq!(Code::Cancelled.to_string(), "Cancelled");
        assert_eq!(Code::MAX_VALUE, Code::ResponseLowQuality);
    }

    #[test]
    fn unlisted_error_state_is_generic_failure() {
        let error = create_model_execution_error_from_error_state(ErrorState(99));
        assert_eq!(error.error(), Code::GenericFailure);
    }
}
