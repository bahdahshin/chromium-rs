// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_hub_metrics_recorder.{h,cc}`.
//!
//! Records the connection metrics of Phone Hub. The histograms go to the
//! [`Histograms`] that the caller passes in, which stand in for the UMA
//! functions. Times are recorded in milliseconds.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::nearby_metrics_recorder::NearbyMetricsRecorder;

/// `ash::phonehub::PhoneHubMetricsRecorder`.
#[derive(Clone, Debug, Default)]
pub struct PhoneHubMetricsRecorder {
    histograms: Histograms,
}

impl PhoneHubMetricsRecorder {
    /// Records into `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }
}

impl NearbyMetricsRecorder for PhoneHubMetricsRecorder {
    fn record_connection_result(&self, success: bool) {
        self.histograms
            .record("PhoneHub.Connection.Result", i64::from(success));
    }

    fn record_connection_failure_reason(&self, reason: ConnectionAttemptFailureReason) {
        self.histograms.record(
            "PhoneHub.Connection.Result.FailureReason",
            i64::from(reason as i32),
        );
    }

    fn record_connection_latency(&self, latency: TimeDelta) {
        self.histograms
            .record("PhoneHub.Connection.Latency", latency.in_millis());
    }

    fn record_connection_duration(&self, duration: TimeDelta) {
        self.histograms
            .record("PhoneHub.Connection.Duration", duration.in_millis());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_connection_success_records_result_and_latency() {
        let histograms = Histograms::default();
        let recorder = PhoneHubMetricsRecorder::new(histograms.clone());
        recorder.record_connection_success(TimeDelta::from_millis(1500));
        assert_eq!(vec![1], histograms.samples("PhoneHub.Connection.Result"));
        assert_eq!(
            vec![1500],
            histograms.samples("PhoneHub.Connection.Latency")
        );
        assert!(histograms
            .samples("PhoneHub.Connection.Result.FailureReason")
            .is_empty());
    }

    #[test]
    fn record_connection_failure_records_result_and_reason() {
        let histograms = Histograms::default();
        let recorder = PhoneHubMetricsRecorder::new(histograms.clone());
        recorder.record_connection_failure(ConnectionAttemptFailureReason::default());
        assert_eq!(vec![0], histograms.samples("PhoneHub.Connection.Result"));
        assert_eq!(
            vec![0],
            histograms.samples("PhoneHub.Connection.Result.FailureReason")
        );
    }

    #[test]
    fn record_connection_duration_records_milliseconds() {
        let histograms = Histograms::default();
        let recorder = PhoneHubMetricsRecorder::new(histograms.clone());
        recorder.record_connection_duration(TimeDelta::from_secs(2));
        assert_eq!(
            vec![2000],
            histograms.samples("PhoneHub.Connection.Duration")
        );
    }
}
