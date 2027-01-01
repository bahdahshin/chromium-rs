// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/eche_connection_metrics_recorder.{h,cc}`.
//!
//! The C++ class derives from `secure_channel::NearbyMetricsRecorder`, which is
//! in `chromeos/ash/services/secure_channel/public/cpp/client/`. That crate does
//! not build yet, so the base class is the trait [`NearbyMetricsRecorder`] here,
//! with the two entry points of the base class as default methods.
//!
//! The `UmaHistogram*` functions are the [`Histograms`] that the recorder is
//! given, in place of the process-wide histograms of C++.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

/// `secure_channel::NearbyMetricsRecorder`.
pub trait NearbyMetricsRecorder {
    /// `RecordConnectionSuccess`: records the success, then the latency from the
    /// start of the connection attempt.
    fn record_connection_success(&self, latency: TimeDelta) {
        self.record_connection_result(true);
        self.record_connection_latency(latency);
    }

    /// `RecordConnectionFailure`: records the failure, then its reason.
    fn record_connection_failure(&self, reason: ConnectionAttemptFailureReason) {
        self.record_connection_result(false);
        self.record_connection_failure_reason(reason);
    }

    /// `RecordConnectionDuration`: the length of time that the connection stayed up.
    fn record_connection_duration(&self, duration: TimeDelta);

    /// `RecordConnectionLatency`.
    fn record_connection_latency(&self, latency: TimeDelta);

    /// `RecordConnectionResult`.
    fn record_connection_result(&self, success: bool);

    /// `RecordConnectionFailureReason`.
    fn record_connection_failure_reason(&self, reason: ConnectionAttemptFailureReason);
}

/// `eche_app::EcheConnectionMetricsRecorder`.
pub struct EcheConnectionMetricsRecorder {
    histograms: Histograms,
}

impl EcheConnectionMetricsRecorder {
    /// The constructor. The samples go to `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }
}

impl NearbyMetricsRecorder for EcheConnectionMetricsRecorder {
    /// `base::UmaHistogramBoolean("Eche.Connection.Result", success)`.
    fn record_connection_result(&self, success: bool) {
        self.histograms
            .record("Eche.Connection.Result", i64::from(success));
    }

    /// `base::UmaHistogramEnumeration("Eche.Connection.Result.FailureReason", reason)`.
    fn record_connection_failure_reason(&self, reason: ConnectionAttemptFailureReason) {
        self.histograms.record(
            "Eche.Connection.Result.FailureReason",
            i64::from(reason as i32),
        );
    }

    /// `base::UmaHistogramTimes("Eche.Connectivity.Latency", latency)`. The sample
    /// is in milliseconds.
    fn record_connection_latency(&self, latency: TimeDelta) {
        self.histograms
            .record("Eche.Connectivity.Latency", latency.in_millis());
    }

    /// `base::UmaHistogramLongTimes100("Eche.Connection.Duration", duration)`. The
    /// sample is in milliseconds.
    fn record_connection_duration(&self, duration: TimeDelta) {
        self.histograms
            .record("Eche.Connection.Duration", duration.in_millis());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESULT: &str = "Eche.Connection.Result";
    const FAILURE_REASON: &str = "Eche.Connection.Result.FailureReason";
    const LATENCY: &str = "Eche.Connectivity.Latency";
    const DURATION: &str = "Eche.Connection.Duration";

    fn recorder() -> (EcheConnectionMetricsRecorder, Histograms) {
        let histograms = Histograms::default();
        (
            EcheConnectionMetricsRecorder::new(histograms.clone()),
            histograms,
        )
    }

    #[test]
    fn success_records_the_result_and_the_latency_in_milliseconds() {
        let (recorder, histograms) = recorder();
        recorder.record_connection_success(TimeDelta::from_micros(1_500_000));
        assert_eq!(histograms.samples(RESULT), vec![1]);
        assert_eq!(histograms.samples(LATENCY), vec![1_500]);
        assert_eq!(histograms.total(FAILURE_REASON), 0);
    }

    #[test]
    fn failure_records_the_result_and_the_reason() {
        let (recorder, histograms) = recorder();
        recorder.record_connection_failure(ConnectionAttemptFailureReason::GATT_CONNECTION_ERROR);
        assert_eq!(histograms.samples(RESULT), vec![0]);
        assert_eq!(
            histograms.samples(FAILURE_REASON),
            vec![ConnectionAttemptFailureReason::GATT_CONNECTION_ERROR as i64]
        );
        assert_eq!(histograms.total(LATENCY), 0);
    }

    #[test]
    fn duration_is_recorded_in_milliseconds() {
        let (recorder, histograms) = recorder();
        recorder.record_connection_duration(TimeDelta::from_micros(2_345_678));
        assert_eq!(histograms.samples(DURATION), vec![2_345]);
    }

    #[test]
    fn the_reason_is_the_enum_value() {
        let (recorder, histograms) = recorder();
        recorder
            .record_connection_failure_reason(ConnectionAttemptFailureReason::CONNECTION_CANCELLED);
        assert_eq!(
            histograms.samples(FAILURE_REASON),
            vec![ConnectionAttemptFailureReason::CONNECTION_CANCELLED as i64]
        );
    }
}
