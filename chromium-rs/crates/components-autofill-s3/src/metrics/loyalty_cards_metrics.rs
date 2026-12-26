// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/loyalty_cards_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `AutofillEmailOrLoyaltyCardAcceptanceMetricValue`. The values are recorded
/// as metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum AutofillEmailOrLoyaltyCardAcceptanceMetricValue {
    EmailSelected = 0,
    LoyaltyCardSelected = 1,
}

impl AutofillEmailOrLoyaltyCardAcceptanceMetricValue {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::LoyaltyCardSelected;
}

/// `LogEmailOrLoyaltyCardSuggestionAccepted`: records the value of the
/// `Autofill.LoyaltyCard.EmailOrLoyaltyCardAcceptance` histogram.
pub fn log_email_or_loyalty_card_suggestion_accepted(
    histograms: &Histograms,
    value: AutofillEmailOrLoyaltyCardAcceptanceMetricValue,
) {
    histograms.record(
        "Autofill.LoyaltyCard.EmailOrLoyaltyCardAcceptance",
        value as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_value_in_the_histogram() {
        let histograms = Histograms::default();
        log_email_or_loyalty_card_suggestion_accepted(
            &histograms,
            AutofillEmailOrLoyaltyCardAcceptanceMetricValue::LoyaltyCardSelected,
        );
        log_email_or_loyalty_card_suggestion_accepted(
            &histograms,
            AutofillEmailOrLoyaltyCardAcceptanceMetricValue::EmailSelected,
        );
        assert_eq!(
            histograms.samples("Autofill.LoyaltyCard.EmailOrLoyaltyCardAcceptance"),
            vec![1, 0]
        );
    }
}
