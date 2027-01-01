// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_task_metrics_logger.{h,cc}`.
//!
//! The C++ writes each sample with `base::UmaHistogramEnumeration`. Here the
//! histograms are passed in as a [`Histograms`] recorder.

use chromeos_ash_s39::network_request_error::NetworkRequestError;
use chromium_base::metrics::Histograms;

/// `CryptAuthAsyncTaskResult`. The values are logged and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum CryptAuthAsyncTaskResult {
    Success = 0,
    Timeout = 1,
    Error = 2,
}

impl CryptAuthAsyncTaskResult {
    /// `CryptAuthAsyncTaskResult::kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::Error;
}

/// `CryptAuthApiCallResult`. The values are logged and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum CryptAuthApiCallResult {
    Success = 0,
    Timeout = 1,
    NetworkRequestErrorOffline = 2,
    NetworkRequestErrorEndpointNotFound = 3,
    NetworkRequestErrorAuthenticationError = 4,
    NetworkRequestErrorBadRequest = 5,
    NetworkRequestErrorResponseMalformed = 6,
    NetworkRequestErrorInternalServerError = 7,
    NetworkRequestErrorUnknown = 8,
}

/// `CryptAuthApiCallResultFromNetworkRequestError()`.
pub fn cryptauth_api_call_result_from_network_request_error(
    network_request_error: NetworkRequestError,
) -> CryptAuthApiCallResult {
    match network_request_error {
        NetworkRequestError::Offline => CryptAuthApiCallResult::NetworkRequestErrorOffline,
        NetworkRequestError::EndpointNotFound => {
            CryptAuthApiCallResult::NetworkRequestErrorEndpointNotFound
        }
        NetworkRequestError::AuthenticationError => {
            CryptAuthApiCallResult::NetworkRequestErrorAuthenticationError
        }
        NetworkRequestError::BadRequest => CryptAuthApiCallResult::NetworkRequestErrorBadRequest,
        NetworkRequestError::ResponseMalformed => {
            CryptAuthApiCallResult::NetworkRequestErrorResponseMalformed
        }
        NetworkRequestError::InternalServerError => {
            CryptAuthApiCallResult::NetworkRequestErrorInternalServerError
        }
        NetworkRequestError::Unknown => CryptAuthApiCallResult::NetworkRequestErrorUnknown,
    }
}

/// `LogCryptAuthAsyncTaskSuccessMetric()`: records `result` in the histogram
/// `metric_name`.
pub fn log_cryptauth_async_task_success_metric(
    histograms: &Histograms,
    metric_name: &str,
    result: CryptAuthAsyncTaskResult,
) {
    histograms.record(metric_name, result as i64);
}

/// `LogCryptAuthApiCallSuccessMetric()`: records `result` in the histogram
/// `metric_name`.
pub fn log_cryptauth_api_call_success_metric(
    histograms: &Histograms,
    metric_name: &str,
    result: CryptAuthApiCallResult,
) {
    histograms.record(metric_name, result as i64);
}

impl CryptAuthApiCallResult {
    /// `CryptAuthApiCallResult::kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::NetworkRequestErrorUnknown;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_network_request_error() {
        assert_eq!(
            cryptauth_api_call_result_from_network_request_error(NetworkRequestError::Offline),
            CryptAuthApiCallResult::NetworkRequestErrorOffline
        );
        assert_eq!(
            cryptauth_api_call_result_from_network_request_error(NetworkRequestError::Unknown),
            CryptAuthApiCallResult::NetworkRequestErrorUnknown
        );
        assert_eq!(
            cryptauth_api_call_result_from_network_request_error(
                NetworkRequestError::ResponseMalformed
            ),
            CryptAuthApiCallResult::NetworkRequestErrorResponseMalformed
        );
    }

    #[test]
    fn records_enum_values() {
        let histograms = Histograms::default();
        log_cryptauth_async_task_success_metric(
            &histograms,
            "Cryptauth.Task",
            CryptAuthAsyncTaskResult::Timeout,
        );
        log_cryptauth_api_call_success_metric(
            &histograms,
            "Cryptauth.Api",
            CryptAuthApiCallResult::NetworkRequestErrorUnknown,
        );
        assert_eq!(histograms.samples("Cryptauth.Task"), vec![1]);
        assert_eq!(histograms.samples("Cryptauth.Api"), vec![8]);
        assert_eq!(CryptAuthAsyncTaskResult::MAX_VALUE as i64, 2);
        assert_eq!(CryptAuthApiCallResult::MAX_VALUE as i64, 8);
    }
}
