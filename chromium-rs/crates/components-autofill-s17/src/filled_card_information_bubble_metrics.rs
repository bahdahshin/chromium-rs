// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/filled_card_information_bubble_metrics.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `FilledCardInformationBubbleResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FilledCardInformationBubbleResult {
    /// The reason why the bubble is closed is not clear. Possible reason is the
    /// logging function is invoked before the closed reason is correctly set.
    Unknown = 0,
    /// The user explicitly closed the bubble with the close button or ESC.
    Closed = 1,
    /// The user did not interact with the bubble.
    NotInteracted = 2,
    // Deprecated: kLostFocus = 3.
}

impl FilledCardInformationBubbleResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotInteracted;
}

/// `FilledCardInformationBubbleFieldClicked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FilledCardInformationBubbleFieldClicked {
    /// The card number field.
    CardNumber = 0,
    /// The expiration month field.
    ExpirationMonth = 1,
    /// The expiration year field.
    ExpirationYear = 2,
    /// The cardholder name field.
    CardholderName = 3,
    /// The CVC field.
    Cvc = 4,
}

impl FilledCardInformationBubbleFieldClicked {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Cvc;
}

/// `LogFilledCardInformationBubbleShown`.
pub fn log_filled_card_information_bubble_shown(histograms: &Histograms, is_reshow: bool) {
    histograms.record(
        "Autofill.FilledCardInformationBubble.Shown",
        i64::from(is_reshow),
    );
}

/// `LogFilledCardInformationBubbleResultMetric`.
pub fn log_filled_card_information_bubble_result_metric(
    histograms: &Histograms,
    metric: FilledCardInformationBubbleResult,
    is_reshow: bool,
) {
    let name = if is_reshow {
        "Autofill.FilledCardInformationBubble.Result.Reshows"
    } else {
        "Autofill.FilledCardInformationBubble.Result.FirstShow"
    };
    histograms.record(name, metric as i64);
}

/// `LogFilledCardInformationBubbleFieldClicked`.
pub fn log_filled_card_information_bubble_field_clicked(
    histograms: &Histograms,
    metric: FilledCardInformationBubbleFieldClicked,
) {
    histograms.record(
        "Autofill.FilledCardInformationBubble.FieldClicked",
        metric as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_records_boolean() {
        let histograms = Histograms::default();
        log_filled_card_information_bubble_shown(&histograms, true);
        log_filled_card_information_bubble_shown(&histograms, false);
        assert_eq!(
            vec![1, 0],
            histograms.samples("Autofill.FilledCardInformationBubble.Shown")
        );
    }

    #[test]
    fn result_goes_to_first_show_or_reshows() {
        let histograms = Histograms::default();
        log_filled_card_information_bubble_result_metric(
            &histograms,
            FilledCardInformationBubbleResult::Closed,
            false,
        );
        log_filled_card_information_bubble_result_metric(
            &histograms,
            FilledCardInformationBubbleResult::NotInteracted,
            true,
        );
        assert_eq!(
            vec![1],
            histograms.samples("Autofill.FilledCardInformationBubble.Result.FirstShow")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Autofill.FilledCardInformationBubble.Result.Reshows")
        );
    }

    #[test]
    fn field_clicked_records_enum_value() {
        let histograms = Histograms::default();
        log_filled_card_information_bubble_field_clicked(
            &histograms,
            FilledCardInformationBubbleFieldClicked::Cvc,
        );
        assert_eq!(
            vec![4],
            histograms.samples("Autofill.FilledCardInformationBubble.FieldClicked")
        );
    }
}
