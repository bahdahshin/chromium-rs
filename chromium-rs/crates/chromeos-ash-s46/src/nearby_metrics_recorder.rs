// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/nearby_metrics_recorder.{h,cc}`.
//!
//! The base class of the recorders of Nearby connections. `record_connection_success`
//! and `record_connection_failure` are the public entry points; the subclass
//! supplies the five recording functions.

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

    /// Records the length of time that the connection stayed up.
    fn record_connection_duration(&self, duration: TimeDelta);

    /// `RecordConnectionLatency`, called by [`Self::record_connection_success`].
    fn record_connection_latency(&self, latency: TimeDelta);

    /// `RecordConnectionResult`, called by the success and failure functions.
    fn record_connection_result(&self, success: bool);

    /// `RecordConnectionFailureReason`, called by [`Self::record_connection_failure`].
    fn record_connection_failure_reason(&self, reason: ConnectionAttemptFailureReason);
}
