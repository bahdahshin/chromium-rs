// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/contextual_tasks/smart_tab_sharing_metrics.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `SmartTabSharingToggleState`. The values are recorded as enum samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartTabSharingToggleState {
    ToggledOff = 0,
    ToggledOn = 1,
}

impl SmartTabSharingToggleState {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::ToggledOn;
}

/// `SmartTabSharingPromoAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartTabSharingPromoAction {
    PromoShown = 0,
    PromoAccepted = 1,
    PromoDismissed = 2,
}

impl SmartTabSharingPromoAction {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::PromoDismissed;
}

/// `SmartTabSharingFilterReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartTabSharingFilterReason {
    NotFiltered = 0,
    SensitiveContent = 1,
    DomainDenylisted = 2,
    LowRelevance = 3,
}

impl SmartTabSharingFilterReason {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::LowRelevance;
}

/// `LogMenuOptionClicked`: records the enum under
/// `ContextualSearch.SmartTabSharing.MenuOptionClicked`.
pub fn log_menu_option_clicked(histograms: &Histograms, state: SmartTabSharingToggleState) {
    histograms.record(
        "ContextualSearch.SmartTabSharing.MenuOptionClicked",
        state as i64,
    );
}

/// `LogPromoInteraction`.
pub fn log_promo_interaction(histograms: &Histograms, action: SmartTabSharingPromoAction) {
    histograms.record(
        "ContextualSearch.SmartTabSharing.PromoInteraction",
        action as i64,
    );
}

/// `LogTabFilterReason`.
pub fn log_tab_filter_reason(histograms: &Histograms, reason: SmartTabSharingFilterReason) {
    histograms.record(
        "ContextualSearch.SmartTabSharing.TabFilterReason",
        reason as i64,
    );
}

/// `LogThreadWithTabsSubmitted`: records a boolean as 0 or 1.
pub fn log_thread_with_tabs_submitted(histograms: &Histograms, submitted: bool) {
    histograms.record(
        "ContextualSearch.SmartTabSharing.ThreadWithTabsSubmitted",
        i64::from(submitted),
    );
}

/// `LogOptOutMidThread`: records a boolean as 0 or 1.
pub fn log_opt_out_mid_thread(histograms: &Histograms, opted_out: bool) {
    histograms.record(
        "ContextualSearch.SmartTabSharing.OptOutMidThread",
        i64::from(opted_out),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_record_their_values() {
        let histograms = Histograms::default();
        log_menu_option_clicked(&histograms, SmartTabSharingToggleState::ToggledOn);
        log_promo_interaction(&histograms, SmartTabSharingPromoAction::PromoDismissed);
        log_tab_filter_reason(&histograms, SmartTabSharingFilterReason::LowRelevance);
        assert_eq!(
            histograms.samples("ContextualSearch.SmartTabSharing.MenuOptionClicked"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("ContextualSearch.SmartTabSharing.PromoInteraction"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("ContextualSearch.SmartTabSharing.TabFilterReason"),
            vec![3]
        );
    }

    #[test]
    fn booleans_record_zero_or_one() {
        let histograms = Histograms::default();
        log_thread_with_tabs_submitted(&histograms, true);
        log_opt_out_mid_thread(&histograms, false);
        assert_eq!(
            histograms.samples("ContextualSearch.SmartTabSharing.ThreadWithTabsSubmitted"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("ContextualSearch.SmartTabSharing.OptOutMidThread"),
            vec![0]
        );
    }
}
