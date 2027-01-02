// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/finds/core/finds_metrics.{h,cc}.
//!
//! The C++ records to the process-wide UMA histograms. Here the caller passes
//! the [`Histograms`] to record to.

use chromium_base::metrics::Histograms;

/// `finds::FindsNotificationUserInteraction`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum FindsNotificationUserInteraction {
    Click = 0,
    Dismiss = 1,
    HelpfulButtonClick = 2,
    UnhelpfulButtonClick = 3,
}

impl FindsNotificationUserInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnhelpfulButtonClick;
}

/// `finds::FindsOptInTriggerReason`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum FindsOptInTriggerReason {
    ThemeUrlVisitCount = 0,
    SrpBackNavigationCount = 1,
    OmniboxRecentSearchSuggestionCount = 2,
}

impl FindsOptInTriggerReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OmniboxRecentSearchSuggestionCount;
}

/// Records when a finds notification is shown.
pub fn record_notification_shown(histograms: &Histograms) {
    // `UmaHistogramBoolean(..., true)` records the sample 1.
    histograms.record("Notifications.ChromeFinds.NotificationShown", 1);
}

/// Records the type of user interaction with a finds notification.
pub fn record_notification_interaction(
    histograms: &Histograms,
    interaction: FindsNotificationUserInteraction,
) {
    histograms.record(
        "Notifications.ChromeFinds.NotificationInteraction",
        interaction as i64,
    );
}

/// Records when the opt-in criteria is fulfilled, capturing why.
pub fn record_opt_in_criteria_fulfilled(histograms: &Histograms, reason: FindsOptInTriggerReason) {
    histograms.record(
        "Notifications.ChromeFinds.OptInCriteriaFulfilled.Reason",
        reason as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_notification_interaction_records_each_value() {
        let histograms = Histograms::default();
        let name = "Notifications.ChromeFinds.NotificationInteraction";
        record_notification_interaction(&histograms, FindsNotificationUserInteraction::Click);
        assert_eq!(1, histograms.count(name, 0));
        assert_eq!(1, histograms.total(name));

        record_notification_interaction(&histograms, FindsNotificationUserInteraction::Dismiss);
        assert_eq!(1, histograms.count(name, 1));

        record_notification_interaction(
            &histograms,
            FindsNotificationUserInteraction::HelpfulButtonClick,
        );
        assert_eq!(1, histograms.count(name, 2));

        record_notification_interaction(
            &histograms,
            FindsNotificationUserInteraction::UnhelpfulButtonClick,
        );
        assert_eq!(1, histograms.count(name, 3));
        assert_eq!(4, histograms.total(name));
    }

    #[test]
    fn record_notification_shown_records_true() {
        let histograms = Histograms::default();
        record_notification_shown(&histograms);
        assert_eq!(
            vec![1],
            histograms.samples("Notifications.ChromeFinds.NotificationShown")
        );
    }

    #[test]
    fn record_opt_in_criteria_fulfilled_records_reason() {
        let histograms = Histograms::default();
        let name = "Notifications.ChromeFinds.OptInCriteriaFulfilled.Reason";
        record_opt_in_criteria_fulfilled(&histograms, FindsOptInTriggerReason::ThemeUrlVisitCount);
        record_opt_in_criteria_fulfilled(
            &histograms,
            FindsOptInTriggerReason::SrpBackNavigationCount,
        );
        record_opt_in_criteria_fulfilled(
            &histograms,
            FindsOptInTriggerReason::OmniboxRecentSearchSuggestionCount,
        );
        assert_eq!(vec![0, 1, 2], histograms.samples(name));
        assert_eq!(
            FindsOptInTriggerReason::OmniboxRecentSearchSuggestionCount,
            FindsOptInTriggerReason::MAX_VALUE
        );
        assert_eq!(
            FindsNotificationUserInteraction::UnhelpfulButtonClick,
            FindsNotificationUserInteraction::MAX_VALUE
        );
    }
}
