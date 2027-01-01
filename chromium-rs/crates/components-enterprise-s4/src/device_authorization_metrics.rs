// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/device_authorization/device_authorization_metrics.h`
//! and `.cc`.
//!
//! The histograms are recorded into the [`Histograms`] the caller passes,
//! not into a process-wide store.

use chromium_base::metrics::Histograms;

/// `FETCH_RESULT_HISTOGRAM`.
const FETCH_RESULT_HISTOGRAM: &str = "WebAuthentication.DeviceAuthorization.FetchResult";
/// `HTTP_STATUS_OR_NET_ERROR_HISTOGRAM`.
const HTTP_STATUS_OR_NET_ERROR_HISTOGRAM: &str =
    "WebAuthentication.DeviceAuthorization.HttpStatusOrNetError";

/// `webauthn::DeviceAuthorizationFetchResultForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum DeviceAuthorizationFetchResultForUma {
    KeysFetched = 0,
    ReAuthChallenge = 1,
    NetworkError = 2,
    HttpError = 3,
    ProtoParseError = 4,
    AlreadyInProgress = 5,
}

impl DeviceAuthorizationFetchResultForUma {
    /// `kMaxValue`: `kAlreadyInProgress`.
    pub const MAX_VALUE: Self = Self::AlreadyInProgress;
}

/// `RecordDeviceAuthorizationFetchResult`: an enumeration histogram.
pub fn record_device_authorization_fetch_result(
    histograms: &Histograms,
    result: DeviceAuthorizationFetchResultForUma,
) {
    histograms.record(FETCH_RESULT_HISTOGRAM, result as i64);
}

/// `RecordDeviceAuthorizationHttpStatusOrNetError`: a sparse histogram.
pub fn record_device_authorization_http_status_or_net_error(
    histograms: &Histograms,
    http_status_or_net_error: i32,
) {
    histograms.record(
        HTTP_STATUS_OR_NET_ERROR_HISTOGRAM,
        i64::from(http_status_or_net_error),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_result_is_recorded_under_its_name() {
        let histograms = Histograms::default();
        record_device_authorization_fetch_result(
            &histograms,
            DeviceAuthorizationFetchResultForUma::HttpError,
        );
        record_device_authorization_fetch_result(
            &histograms,
            DeviceAuthorizationFetchResultForUma::KeysFetched,
        );
        assert_eq!(DeviceAuthorizationFetchResultForUma::MAX_VALUE as i64, 5);
        assert_eq!(2, histograms.total(FETCH_RESULT_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(
                FETCH_RESULT_HISTOGRAM,
                DeviceAuthorizationFetchResultForUma::HttpError as i64
            )
        );
        assert_eq!(
            1,
            histograms.count(
                FETCH_RESULT_HISTOGRAM,
                DeviceAuthorizationFetchResultForUma::KeysFetched as i64
            )
        );
    }

    #[test]
    fn http_status_is_recorded_as_sparse_sample() {
        let histograms = Histograms::default();
        record_device_authorization_http_status_or_net_error(&histograms, -201);
        record_device_authorization_http_status_or_net_error(&histograms, 500);
        assert_eq!(2, histograms.total(HTTP_STATUS_OR_NET_ERROR_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(HTTP_STATUS_OR_NET_ERROR_HISTOGRAM, -201)
        );
        assert_eq!(1, histograms.count(HTTP_STATUS_OR_NET_ERROR_HISTOGRAM, 500));
    }
}
