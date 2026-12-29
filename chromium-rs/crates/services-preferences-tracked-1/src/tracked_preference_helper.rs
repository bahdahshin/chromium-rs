// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/tracked_preference_helper.h` and `.cc`.
//!
//! The helper decides what to do with a validation result, and reports it.
//! The C++ records UMA histograms with global functions. Here the samples go
//! to a [`Histograms`] that the caller passes in, and the helper keeps a clone
//! of it. Clones of [`Histograms`] share their samples.

use chromium_base::metrics::Histograms;
use chromium_mojom::services::preferences::public::mojom::preferences::{
    TrackedPreferenceMetadata_EnforcementLevel, TrackedPreferenceMetadata_ValueType,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;

use crate::tracked_preference_histogram_names as names;

/// `TrackedPreferenceHelper::ResetAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetAction {
    /// `DONT_RESET`.
    DontReset,
    /// `DO_RESET_ENCRYPTED`: a preference known to be encrypted is reset.
    DoResetEncrypted,
    /// `WANTED_RESET`: a reset would have been done, but the enforcement level
    /// does not allow it.
    WantedReset,
    /// `WANTED_RESET_ENCRYPTED`: as `WantedReset`, for an encryption check.
    WantedResetEncrypted,
    /// `DO_RESET`.
    DoReset,
}

/// `TrackedPreferenceHelper`.
#[derive(Clone, Debug)]
pub struct TrackedPreferenceHelper {
    reporting_id: usize,
    reporting_ids_count: usize,
    /// Deny setting changes and hash seeding/migration.
    enforce: bool,
    personal: bool,
    histograms: Histograms,
}

impl TrackedPreferenceHelper {
    /// `TrackedPreferenceHelper(...)`. `histograms` receives the samples.
    pub fn new(
        reporting_id: usize,
        reporting_ids_count: usize,
        enforcement_level: TrackedPreferenceMetadata_EnforcementLevel,
        value_type: TrackedPreferenceMetadata_ValueType,
        histograms: Histograms,
    ) -> Self {
        Self {
            reporting_id,
            reporting_ids_count,
            enforce: enforcement_level
                == TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD,
            personal: value_type == TrackedPreferenceMetadata_ValueType::PERSONAL,
            histograms,
        }
    }

    /// `GetAction()`. Returns the action for `value_state`. Can return
    /// `WantedReset` if a reset would be wanted, but the enforcement level does
    /// not allow it.
    ///
    /// # Panics
    ///
    /// Panics for `UNSUPPORTED`, which the C++ does not allow here (NOTREACHED).
    pub fn get_action(&self, value_state: ValueState) -> ResetAction {
        match value_state {
            ValueState::UNCHANGED_HMAC
            | ValueState::UNCHANGED_ENCRYPTED
            | ValueState::UNCHANGED_VIA_HMAC_FALLBACK => {
                // Desired case, nothing to do.
                ResetAction::DontReset
            }
            ValueState::CLEARED_HMAC
            | ValueState::CLEARED_ENCRYPTED
            | ValueState::CLEARED_VIA_HMAC_FALLBACK => {
                // Unfortunate case, but there is nothing we can do.
                ResetAction::DontReset
            }
            // It is okay to seed the hash in these cases.
            ValueState::TRUSTED_NULL_VALUE | ValueState::TRUSTED_UNKNOWN_VALUE => {
                ResetAction::DontReset
            }
            ValueState::UNSUPPORTED => {
                panic!("GetAction should not be called with an UNSUPPORTED value state")
            }
            ValueState::UNTRUSTED_UNKNOWN_VALUE
            | ValueState::CHANGED_HMAC
            | ValueState::CHANGED_VIA_HMAC_FALLBACK => {
                if self.enforce {
                    ResetAction::DoReset
                } else {
                    ResetAction::WantedReset
                }
            }
            ValueState::CHANGED_ENCRYPTED => {
                if self.enforce {
                    ResetAction::DoResetEncrypted
                } else {
                    ResetAction::WantedResetEncrypted
                }
            }
        }
    }

    /// `IsPersonal()`: whether the value may contain personal information.
    pub fn is_personal(&self) -> bool {
        self.personal
    }

    /// `ReportValidationResult()`. Records `value_state` under the reporting ID.
    /// `validation_type_suffix` is appended to the histogram name, after a dot,
    /// when it is not empty.
    ///
    /// # Panics
    ///
    /// Panics for `UNSUPPORTED`, which the C++ does not allow here (NOTREACHED).
    pub fn report_validation_result(&self, value_state: ValueState, validation_type_suffix: &str) {
        let histogram_name = match value_state {
            ValueState::UNCHANGED_HMAC => names::TRACKED_PREF_HISTOGRAM_UNCHANGED,
            ValueState::CLEARED_HMAC => names::TRACKED_PREF_HISTOGRAM_CLEARED,
            ValueState::CHANGED_HMAC => names::TRACKED_PREF_HISTOGRAM_CHANGED,
            ValueState::UNCHANGED_ENCRYPTED => names::TRACKED_PREF_HISTOGRAM_UNCHANGED_ENCRYPTED,
            ValueState::CLEARED_ENCRYPTED => names::TRACKED_PREF_HISTOGRAM_CLEARED_ENCRYPTED,
            ValueState::CHANGED_ENCRYPTED => names::TRACKED_PREF_HISTOGRAM_CHANGED_ENCRYPTED,
            ValueState::UNCHANGED_VIA_HMAC_FALLBACK => {
                names::TRACKED_PREF_HISTOGRAM_UNCHANGED_VIA_HMAC_FALLBACK
            }
            ValueState::CLEARED_VIA_HMAC_FALLBACK => {
                names::TRACKED_PREF_HISTOGRAM_CLEARED_VIA_HMAC_FALLBACK
            }
            ValueState::CHANGED_VIA_HMAC_FALLBACK => {
                names::TRACKED_PREF_HISTOGRAM_CHANGED_VIA_HMAC_FALLBACK
            }
            ValueState::UNTRUSTED_UNKNOWN_VALUE => names::TRACKED_PREF_HISTOGRAM_INITIALIZED,
            ValueState::TRUSTED_UNKNOWN_VALUE => names::TRACKED_PREF_HISTOGRAM_TRUSTED_INITIALIZED,
            ValueState::TRUSTED_NULL_VALUE => names::TRACKED_PREF_HISTOGRAM_NULL_INITIALIZED,
            ValueState::UNSUPPORTED => {
                panic!(
                    "ReportValidationResult should not be called with an UNSUPPORTED value state"
                )
            }
        };
        let full_histogram_name = if validation_type_suffix.is_empty() {
            histogram_name.to_owned()
        } else {
            format!("{histogram_name}.{validation_type_suffix}")
        };
        // The C++ uses a LinearHistogram with a dynamic name, which has the
        // same samples as UMA_HISTOGRAM_EXACT_LINEAR.
        self.histograms
            .record(&full_histogram_name, self.reporting_id as i64);
    }

    /// `ReportAction()`. Records `reset_action`. `DontReset` records nothing.
    pub fn report_action(&self, reset_action: ResetAction) {
        let histogram_name = match reset_action {
            ResetAction::DontReset => return,
            ResetAction::WantedReset => names::TRACKED_PREF_HISTOGRAM_WANTED_RESET,
            ResetAction::WantedResetEncrypted => {
                names::TRACKED_PREF_HISTOGRAM_WANTED_RESET_ENCRYPTED
            }
            ResetAction::DoReset => names::TRACKED_PREF_HISTOGRAM_RESET,
            ResetAction::DoResetEncrypted => names::TRACKED_PREF_HISTOGRAM_RESET_ENCRYPTED,
        };
        self.histograms
            .record(histogram_name, self.reporting_id as i64);
    }

    /// `ReportAuthDataCalculated()`.
    pub fn report_auth_data_calculated(&self) {
        self.histograms.record(
            names::TRACKED_PREF_HISTOGRAM_AUTH_DATA_CALCULATED,
            self.reporting_id as i64,
        );
    }

    /// `GetReportingId()`.
    pub fn get_reporting_id(&self) -> usize {
        self.reporting_id
    }

    /// The number of reporting IDs, as given to the constructor. The C++
    /// histograms use it as their maximum.
    pub fn reporting_ids_count(&self) -> usize {
        self.reporting_ids_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper(enforce: bool, histograms: Histograms) -> TrackedPreferenceHelper {
        let level = if enforce {
            TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD
        } else {
            TrackedPreferenceMetadata_EnforcementLevel::NO_ENFORCEMENT
        };
        TrackedPreferenceHelper::new(
            7,
            10,
            level,
            TrackedPreferenceMetadata_ValueType::PERSONAL,
            histograms,
        )
    }

    #[test]
    fn get_action_enforced() {
        let h = helper(true, Histograms::default());
        assert_eq!(h.get_action(ValueState::CHANGED_HMAC), ResetAction::DoReset);
        assert_eq!(
            h.get_action(ValueState::UNTRUSTED_UNKNOWN_VALUE),
            ResetAction::DoReset
        );
        assert_eq!(
            h.get_action(ValueState::CHANGED_ENCRYPTED),
            ResetAction::DoResetEncrypted
        );
        assert_eq!(
            h.get_action(ValueState::UNCHANGED_HMAC),
            ResetAction::DontReset
        );
        assert_eq!(
            h.get_action(ValueState::TRUSTED_NULL_VALUE),
            ResetAction::DontReset
        );
        assert_eq!(
            h.get_action(ValueState::CLEARED_ENCRYPTED),
            ResetAction::DontReset
        );
    }

    #[test]
    fn get_action_not_enforced_only_wants_reset() {
        let h = helper(false, Histograms::default());
        assert_eq!(
            h.get_action(ValueState::CHANGED_HMAC),
            ResetAction::WantedReset
        );
        assert_eq!(
            h.get_action(ValueState::CHANGED_VIA_HMAC_FALLBACK),
            ResetAction::WantedReset
        );
        assert_eq!(
            h.get_action(ValueState::CHANGED_ENCRYPTED),
            ResetAction::WantedResetEncrypted
        );
    }

    #[test]
    fn report_action_records_under_reporting_id() {
        let histograms = Histograms::default();
        let h = helper(true, histograms.clone());
        h.report_action(ResetAction::DontReset);
        h.report_action(ResetAction::DoReset);
        assert_eq!(
            histograms.samples(names::TRACKED_PREF_HISTOGRAM_RESET),
            vec![7]
        );
        assert_eq!(
            histograms.total(names::TRACKED_PREF_HISTOGRAM_WANTED_RESET),
            0
        );
    }

    #[test]
    fn report_validation_result_appends_suffix() {
        let histograms = Histograms::default();
        let h = helper(true, histograms.clone());
        h.report_validation_result(ValueState::UNCHANGED_HMAC, "");
        h.report_validation_result(ValueState::UNCHANGED_HMAC, "FromRegistry");
        assert_eq!(
            histograms.samples(names::TRACKED_PREF_HISTOGRAM_UNCHANGED),
            vec![7]
        );
        assert_eq!(
            histograms.samples("Settings.TrackedPreferenceUnchanged.FromRegistry"),
            vec![7]
        );
    }

    #[test]
    #[should_panic(expected = "UNSUPPORTED")]
    fn get_action_unsupported_panics() {
        let h = helper(true, Histograms::default());
        h.get_action(ValueState::UNSUPPORTED);
    }
}
