// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/features.h` and `features.cc`.
//!
//! The C++ `base::FeatureList::IsEnabled` reads the process-wide feature list.
//! Here the feature list is passed in, as a [`FeatureList`].

use chromium_base::feature::{Feature, FeatureList};

/// `kFeedbackTabDomainsOnly`.
pub const FEEDBACK_TAB_DOMAINS_ONLY: Feature = Feature {
    name: "FeedbackTabDomainsOnly",
    enabled_by_default: true,
};

/// `kOsFeedbackSaveReportToLocalForE2ETesting`.
pub const OS_FEEDBACK_SAVE_REPORT_TO_LOCAL_FOR_E2E_TESTING: Feature = Feature {
    name: "OsFeedbackSaveReportToLocalForE2ETesting",
    enabled_by_default: false,
};

/// `kSkipSendingFeedbackReportInTastTests`.
pub const SKIP_SENDING_FEEDBACK_REPORT_IN_TAST_TESTS: Feature = Feature {
    name: "SkipSendingFeedbackReportInTastTests",
    enabled_by_default: false,
};

/// `IsFeedbackTabDomainsOnlyEnabled()`.
pub fn is_feedback_tab_domains_only_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEEDBACK_TAB_DOMAINS_ONLY)
}

/// `IsOsFeedbackSaveReportToLocalForE2ETestingEnabled()`.
pub fn is_os_feedback_save_report_to_local_for_e2e_testing_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OS_FEEDBACK_SAVE_REPORT_TO_LOCAL_FOR_E2E_TESTING)
}

/// `IsSkipSendingFeedbackReportInTastTestsEnabled()`.
pub fn is_skip_sending_feedback_report_in_tast_tests_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SKIP_SENDING_FEEDBACK_REPORT_IN_TAST_TESTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp() {
        let features = FeatureList::default();
        assert!(is_feedback_tab_domains_only_enabled(&features));
        assert!(!is_os_feedback_save_report_to_local_for_e2e_testing_enabled(&features));
        assert!(!is_skip_sending_feedback_report_in_tast_tests_enabled(
            &features
        ));
    }

    #[test]
    fn overrides_are_read_from_the_feature_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&FEEDBACK_TAB_DOMAINS_ONLY, false);
        features.set_enabled(&OS_FEEDBACK_SAVE_REPORT_TO_LOCAL_FOR_E2E_TESTING, true);
        features.set_enabled(&SKIP_SENDING_FEEDBACK_REPORT_IN_TAST_TESTS, true);
        assert!(!is_feedback_tab_domains_only_enabled(&features));
        assert!(is_os_feedback_save_report_to_local_for_e2e_testing_enabled(
            &features
        ));
        assert!(is_skip_sending_feedback_report_in_tast_tests_enabled(
            &features
        ));
    }
}
