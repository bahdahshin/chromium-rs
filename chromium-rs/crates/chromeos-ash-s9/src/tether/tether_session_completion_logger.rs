// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_session_completion_logger.h`
//! and `.cc`.
//!
//! The C++ records the reason into the UMA histogram
//! `InstantTethering.SessionCompletionReason`. Here the sink is a
//! [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;

/// The name of the histogram.
pub const SESSION_COMPLETION_REASON_HISTOGRAM: &str = "InstantTethering.SessionCompletionReason";

/// `SessionCompletionReason`. The C++ enum value that comes after the last
/// one is `SESSION_COMPLETION_REASON_MAX`, which is the number of buckets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionCompletionReason {
    Other = 0,
    UserDisconnected = 1,
    ConnectionDropped = 2,
    UserLoggedOut = 3,
    UserClosedLid = 4,
    PrefDisabled = 5,
    BluetoothDisabled = 6,
    CellularDisabled = 7,
    WifiDisabled = 8,
    BluetoothControllerDisappeared = 9,
    MultideviceHostUnverified = 10,
    BetterTogetherSuiteDisabled = 11,
}

/// `SESSION_COMPLETION_REASON_MAX`.
pub const SESSION_COMPLETION_REASON_MAX: i64 = 12;

/// Records how a Tether session ended.
pub struct TetherSessionCompletionLogger {
    histograms: Histograms,
}

impl TetherSessionCompletionLogger {
    pub fn new(histograms: Histograms) -> Self {
        TetherSessionCompletionLogger { histograms }
    }

    /// `RecordTetherSessionCompletion()`.
    pub fn record_tether_session_completion(&self, reason: SessionCompletionReason) {
        self.histograms
            .record(SESSION_COMPLETION_REASON_HISTOGRAM, reason as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_session_completion_reason_recorded(reason: SessionCompletionReason) {
        let histograms = Histograms::default();
        let logger = TetherSessionCompletionLogger::new(histograms.clone());
        logger.record_tether_session_completion(reason);
        // ExpectUniqueSample: one sample, with the value of the reason.
        assert_eq!(
            histograms.samples(SESSION_COMPLETION_REASON_HISTOGRAM),
            vec![reason as i64]
        );
        assert_eq!(histograms.total(SESSION_COMPLETION_REASON_HISTOGRAM), 1);
    }

    #[test]
    fn test_other() {
        test_session_completion_reason_recorded(SessionCompletionReason::Other);
    }

    #[test]
    fn test_user_disconnected() {
        test_session_completion_reason_recorded(SessionCompletionReason::UserDisconnected);
    }

    #[test]
    fn test_connection_dropped() {
        test_session_completion_reason_recorded(SessionCompletionReason::ConnectionDropped);
    }

    #[test]
    fn test_user_logged_out() {
        test_session_completion_reason_recorded(SessionCompletionReason::UserLoggedOut);
    }

    #[test]
    fn test_user_closed_lid() {
        test_session_completion_reason_recorded(SessionCompletionReason::UserClosedLid);
    }

    #[test]
    fn test_bluetooth_disabled() {
        test_session_completion_reason_recorded(SessionCompletionReason::BluetoothDisabled);
    }

    #[test]
    fn test_cellular_disabled() {
        test_session_completion_reason_recorded(SessionCompletionReason::CellularDisabled);
    }

    #[test]
    fn test_wifi_disabled() {
        test_session_completion_reason_recorded(SessionCompletionReason::WifiDisabled);
    }

    #[test]
    fn test_bluetooth_controller_disappeared() {
        test_session_completion_reason_recorded(
            SessionCompletionReason::BluetoothControllerDisappeared,
        );
    }

    #[test]
    fn test_multidevice_host_unverified() {
        test_session_completion_reason_recorded(SessionCompletionReason::MultideviceHostUnverified);
    }

    #[test]
    fn test_better_together_suite_disabled() {
        test_session_completion_reason_recorded(
            SessionCompletionReason::BetterTogetherSuiteDisabled,
        );
    }
}
