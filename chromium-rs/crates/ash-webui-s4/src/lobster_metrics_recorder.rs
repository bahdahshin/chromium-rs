// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/lobster/lobster_metrics_recorder.h` and `.cc`.
//!
//! The UMA histograms of the C++ code are written to [`histograms`], which is
//! one sink per thread, as the C++ histogram state is one per process.

use std::cell::RefCell;

use ash_public_s3::lobster_enums::LobsterSystemCheck;
use ash_public_s3::lobster_metrics_state_enums::LobsterMetricState;
use chromium_base::metrics::Histograms;

/// The name of `base::UmaHistogramEnumeration` for the Lobster state.
const LOBSTER_STATE_HISTOGRAM: &str = "Ash.Lobster.State";

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded. The clone shares the
/// samples, so a test can check them after the recording functions ran.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `RecordLobsterState()`: records `state` in `Ash.Lobster.State`.
pub fn record_lobster_state(state: LobsterMetricState) {
    histograms().record(LOBSTER_STATE_HISTOGRAM, state as i64);
}

/// `RecordLobsterBlockedReason()`: records the metric state that matches the
/// failed system check. `MinValue` and `ForcedDisabledOnManagedUsers` record
/// nothing.
pub fn record_lobster_blocked_reason(failed_reason: LobsterSystemCheck) {
    let state = match failed_reason {
        LobsterSystemCheck::MinValue => return,
        LobsterSystemCheck::InvalidConsent => LobsterMetricState::BlockedByConsent,
        LobsterSystemCheck::InvalidAccountCapabilities => {
            LobsterMetricState::BlockedByAccountCapabilities
        }
        LobsterSystemCheck::InvalidAccountType => LobsterMetricState::BlockedByAccountType,
        LobsterSystemCheck::InvalidRegion => LobsterMetricState::BlockedByGeolocation,
        LobsterSystemCheck::InvalidInputField => LobsterMetricState::BlockedByInputField,
        LobsterSystemCheck::SettingsOff => LobsterMetricState::BlockedBySettings,
        LobsterSystemCheck::NoInternetConnection => LobsterMetricState::BlockedByInternetConnection,
        LobsterSystemCheck::InvalidInputMethod => LobsterMetricState::BlockedByInputMethod,
        LobsterSystemCheck::InvalidFeatureFlags => LobsterMetricState::BlockedByFeatureFlags,
        LobsterSystemCheck::UnsupportedHardware => LobsterMetricState::BlockedByHardware,
        LobsterSystemCheck::UnsupportedInKioskMode => LobsterMetricState::BlockedByKioskMode,
        LobsterSystemCheck::UnsupportedFormFactor => LobsterMetricState::BlockedByFormFactor,
        LobsterSystemCheck::UnsupportedPolicy => LobsterMetricState::BlockedByPolicy,
        LobsterSystemCheck::ForcedDisabledOnManagedUsers => return,
    };
    record_lobster_state(state);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of `LobsterStateMetrics` in the C++ test, in the same order.
    const STATES: [LobsterMetricState; 28] = [
        LobsterMetricState::ShownOpportunity,
        LobsterMetricState::Blocked,
        LobsterMetricState::RightClickTriggerImpression,
        LobsterMetricState::RightClickTriggerFired,
        LobsterMetricState::RightClickTriggerNeedsConsent,
        LobsterMetricState::QuickInsertTriggerImpression,
        LobsterMetricState::QuickInsertTriggerFired,
        LobsterMetricState::QuickInsertTriggerNeedsConsent,
        LobsterMetricState::ConsentScreenImpression,
        LobsterMetricState::ConsentAccepted,
        LobsterMetricState::ConsentRejected,
        LobsterMetricState::QueryPageImpression,
        LobsterMetricState::RequestInitialCandidates,
        LobsterMetricState::RequestInitialCandidatesSuccess,
        LobsterMetricState::RequestInitialCandidatesError,
        LobsterMetricState::InitialCandidatesImpression,
        LobsterMetricState::RequestMoreCandidates,
        LobsterMetricState::RequestMoreCandidatesSuccess,
        LobsterMetricState::RequestMoreCandidatesError,
        LobsterMetricState::MoreCandidatesAppended,
        LobsterMetricState::CandidateDownload,
        LobsterMetricState::CandidateDownloadSuccess,
        LobsterMetricState::CandidateDownloadError,
        LobsterMetricState::CommitAsDownloadSuccess,
        LobsterMetricState::CommitAsDownloadError,
        LobsterMetricState::CommitAsInsert,
        LobsterMetricState::CommitAsInsertSuccess,
        LobsterMetricState::CommitAsInsertError,
    ];

    #[test]
    fn record_when_invoked() {
        // `LobsterStateMetrics`, one case per state.
        for state in STATES {
            let before = histograms().count(LOBSTER_STATE_HISTOGRAM, state as i64);
            record_lobster_state(state);
            let after = histograms().count(LOBSTER_STATE_HISTOGRAM, state as i64);
            // ExpectBucketCount(..., state, 1): the bucket grew by one.
            assert_eq!(after, before + 1, "{state:?}");
        }
    }

    #[test]
    fn blocked_reason_records_matching_state() {
        // Not in the C++ tests: these cases follow the switch of the C++ code.
        let cases = [
            (
                LobsterSystemCheck::InvalidConsent,
                LobsterMetricState::BlockedByConsent,
            ),
            (
                LobsterSystemCheck::InvalidRegion,
                LobsterMetricState::BlockedByGeolocation,
            ),
            (
                LobsterSystemCheck::UnsupportedPolicy,
                LobsterMetricState::BlockedByPolicy,
            ),
        ];
        for (reason, state) in cases {
            let before = histograms().total(LOBSTER_STATE_HISTOGRAM);
            record_lobster_blocked_reason(reason);
            assert_eq!(histograms().total(LOBSTER_STATE_HISTOGRAM), before + 1);
            assert!(histograms()
                .samples(LOBSTER_STATE_HISTOGRAM)
                .contains(&(state as i64)));
        }
    }

    #[test]
    fn blocked_reason_skips_min_value_and_forced_disabled() {
        let before = histograms().total(LOBSTER_STATE_HISTOGRAM);
        record_lobster_blocked_reason(LobsterSystemCheck::MinValue);
        record_lobster_blocked_reason(LobsterSystemCheck::ForcedDisabledOnManagedUsers);
        assert_eq!(histograms().total(LOBSTER_STATE_HISTOGRAM), before);
    }
}
