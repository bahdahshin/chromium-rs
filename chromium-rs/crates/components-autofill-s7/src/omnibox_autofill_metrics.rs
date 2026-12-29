// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/omnibox_autofill_metrics.h`
//! and `.cc`.
//!
//! The C++ `base::UmaHistogramEnumeration` is `Histograms::record` with the
//! enum value.

use chromium_base::metrics::Histograms;

/// `OmniboxAutofillShowChipDecisionPart1`. The first chunk of the decision of
/// whether to show the omnibox autofill chip or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OmniboxAutofillShowChipDecisionPart1 {
    /// Was not the active, outermost main frame's BrowserAutofillManager.
    NotActiveOutermostMainFrameBam = 0,
    /// The Autofill payment methods policy pref (kAutofillCreditCardEnabled) was
    /// disabled, regardless of if it was by the user, enterprise admin, or
    /// extension.
    AutofillPaymentMethodsPolicyDisabled = 1,
    /// The user did not have any cards saved, so nothing can be autofilled.
    NoCreditCardsSaved = 2,
    /// Fetching the form via its FormGlobalId failed.
    CouldNotFindCachedForm = 3,
    /// The form did not have a credit card number and expiration date on it.
    NotCompleteCreditCardForm = 4,
    /// The form or client context was not secure, such as being HTTP.
    FormOrClientContextNotSecure = 5,
    /// The form contained more than one visible CREDIT_CARD_NUMBER field.
    FoundMultipleVisibleCreditCardNumberFields = 6,
    /// The OptimizationGuideDecider was not present.
    MissingOptimizationGuideDecider = 7,
    /// Form field was in a non-allowlisted iframe.
    NonAllowlistedIframe = 8,
    /// All checks up to this point passed, and the IntersectionObserver checks
    /// can be started.
    Success = 9,
    /// The form did not contain any visible CREDIT_CARD_NUMBER fields.
    NoVisibleCreditCardNumberFields = 10,
}

impl OmniboxAutofillShowChipDecisionPart1 {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoVisibleCreditCardNumberFields;
}

/// `OmniboxAutofillShowChipDecisionPart2`. The second chunk of the decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OmniboxAutofillShowChipDecisionPart2 {
    /// IntersectionObserver never reported that the field became visible.
    IntersectionObserverNeverReportedVisibility = 0,
    /// IntersectionObserver reported that the field became visible, and the
    /// omnibox chip can be shown.
    Success = 1,
}

impl OmniboxAutofillShowChipDecisionPart2 {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Success;
}

/// `OmniboxAutofillEvents`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OmniboxAutofillEvents {
    ChipShown = 0,
    ChipShownOnce = 1,
    ChipClicked = 2,
    ChipClickedOnce = 3,
    SuggestionAccepted = 4,
    SuggestionAcceptedOnce = 5,
    FormFilled = 6,
    FormFilledOnce = 7,
    FormSubmittedOnce = 8,
}

impl OmniboxAutofillEvents {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FormSubmittedOnce;
}

/// `autofill_metrics::LogOmniboxAutofillShowChipDecisionPart1`.
pub fn log_omnibox_autofill_show_chip_decision_part1(
    histograms: &Histograms,
    metric: OmniboxAutofillShowChipDecisionPart1,
) {
    histograms.record(
        "Autofill.OmniboxAutofill.ShowChipDecisionPart1",
        metric as i64,
    );
}

/// `autofill_metrics::LogOmniboxAutofillShowChipDecisionPart2`.
pub fn log_omnibox_autofill_show_chip_decision_part2(
    histograms: &Histograms,
    metric: OmniboxAutofillShowChipDecisionPart2,
) {
    histograms.record(
        "Autofill.OmniboxAutofill.ShowChipDecisionPart2",
        metric as i64,
    );
}

/// `autofill_metrics::LogOmniboxAutofillEvents`.
pub fn log_omnibox_autofill_events(histograms: &Histograms, metric: OmniboxAutofillEvents) {
    histograms.record("Autofill.OmniboxAutofill.Events", metric as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_each_enum_under_its_histogram() {
        let histograms = Histograms::default();
        log_omnibox_autofill_show_chip_decision_part1(
            &histograms,
            OmniboxAutofillShowChipDecisionPart1::NoCreditCardsSaved,
        );
        log_omnibox_autofill_show_chip_decision_part2(
            &histograms,
            OmniboxAutofillShowChipDecisionPart2::Success,
        );
        log_omnibox_autofill_events(&histograms, OmniboxAutofillEvents::FormSubmittedOnce);
        assert_eq!(
            histograms.samples("Autofill.OmniboxAutofill.ShowChipDecisionPart1"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Autofill.OmniboxAutofill.ShowChipDecisionPart2"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("Autofill.OmniboxAutofill.Events"),
            vec![8]
        );
    }

    #[test]
    fn max_values() {
        assert_eq!(OmniboxAutofillShowChipDecisionPart1::MAX_VALUE as i64, 10);
        assert_eq!(OmniboxAutofillShowChipDecisionPart2::MAX_VALUE as i64, 1);
        assert_eq!(OmniboxAutofillEvents::MAX_VALUE as i64, 8);
    }
}
