// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/connection_metrics_logger.{h,cc}`.
//!
//! The histograms are written to a [`Histograms`] recorder, which stands in
//! for the `UmaHistogram*` functions.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// The histogram of the result of a Nearby initiator connection.
pub const NEARBY_INITIATOR_CONNECTION_RESULT_HISTOGRAM: &str =
    "MultiDevice.SecureChannel.Nearby.ConnectionResult";

/// The shortest latency that the latency histogram covers.
pub const MIN_LATENCY_DURATION: TimeDelta = TimeDelta::from_millis(1);
/// The longest latency that the latency histogram covers.
pub const MAX_LATENCY_DURATION: TimeDelta = TimeDelta::from_secs(45);
/// The number of buckets of the latency histogram.
pub const NUM_METRICS_BUCKETS: i32 = 100;

/// `NearbyInitiatorConnectionResult`. The values are written to the histogram,
/// so they must not change. Values 1 to 3 are deprecated and not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum NearbyInitiatorConnectionResult {
    ConnectionSuccess = 0,
    ConnectivityError = 4,
    AuthenticationError = 5,
}

/// `NearbyInitiatorConnectionResult::kMaxValue`.
pub const NEARBY_INITIATOR_CONNECTION_RESULT_MAX_VALUE: NearbyInitiatorConnectionResult =
    NearbyInitiatorConnectionResult::AuthenticationError;

/// `LogNearbyInitiatorConnectionResult`: records the result as an enum sample.
pub fn log_nearby_initiator_connection_result(
    connection_result: NearbyInitiatorConnectionResult,
    histograms: &Histograms,
) {
    histograms.record(
        NEARBY_INITIATOR_CONNECTION_RESULT_HISTOGRAM,
        connection_result as i64,
    );
}

/// `LogLatencyMetric`: records `duration` in milliseconds, truncated as the
/// C++ `AddTime` does.
pub fn log_latency_metric(metric_name: &str, duration: TimeDelta, histograms: &Histograms) {
    histograms.record(metric_name, duration.in_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_values_match_the_histogram_enum() {
        assert_eq!(0, NearbyInitiatorConnectionResult::ConnectionSuccess as i64);
        assert_eq!(4, NearbyInitiatorConnectionResult::ConnectivityError as i64);
        assert_eq!(
            5,
            NearbyInitiatorConnectionResult::AuthenticationError as i64
        );
        assert_eq!(
            NearbyInitiatorConnectionResult::AuthenticationError,
            NEARBY_INITIATOR_CONNECTION_RESULT_MAX_VALUE
        );
    }

    #[test]
    fn logs_connection_result() {
        let histograms = Histograms::default();
        log_nearby_initiator_connection_result(
            NearbyInitiatorConnectionResult::ConnectivityError,
            &histograms,
        );
        assert_eq!(
            1,
            histograms.count(NEARBY_INITIATOR_CONNECTION_RESULT_HISTOGRAM, 4)
        );
    }

    #[test]
    fn logs_latency_in_milliseconds() {
        let histograms = Histograms::default();
        log_latency_metric("Metric", TimeDelta::from_micros(2_500), &histograms);
        assert_eq!(vec![2], histograms.samples("Metric"));
        assert_eq!(1, MIN_LATENCY_DURATION.in_millis());
        assert_eq!(45_000, MAX_LATENCY_DURATION.in_millis());
        assert_eq!(100, NUM_METRICS_BUCKETS);
    }
}
