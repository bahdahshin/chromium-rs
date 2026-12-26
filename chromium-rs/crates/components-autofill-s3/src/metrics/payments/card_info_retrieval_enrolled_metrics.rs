// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/card_info_retrieval_enrolled_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `CardInfoRetrievalEnrolledLoggingEvent`. The values are recorded as
/// metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum CardInfoRetrievalEnrolledLoggingEvent {
    /// A dropdown with suggestions was shown.
    SuggestionShown = 0,
    /// Same as above, but recorded only once per page load.
    SuggestionShownOnce = 1,
    /// A suggestion was selected to fill the form.
    SuggestionSelected = 2,
    /// Same as above, but recorded only once per page load.
    SuggestionSelectedOnce = 3,
    /// A suggestion was used to fill the form.
    SuggestionFilled = 4,
    /// Same as above, but recorded only once per page load.
    SuggestionFilledOnce = 5,
    /// Same as above, but recorded only once per page load.
    SuggestionWillSubmitOnce = 6,
    /// Same as above, but recorded only once per page load.
    SuggestionSubmittedOnce = 7,
}

impl CardInfoRetrievalEnrolledLoggingEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SuggestionSubmittedOnce;
}

/// `CardInfoRetrievalEnrolledUnmaskResult`. The values are recorded as
/// metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum CardInfoRetrievalEnrolledUnmaskResult {
    /// Default value, should never be used in logging.
    #[default]
    Unknown = 0,
    /// Card unmask completed successfully without further authentication steps.
    RiskBasedUnmasked = 1,
    /// Card unmask completed successfully via OTP authentication method.
    AuthenticationUnmasked = 2,
    /// Card unmask failed due to some generic authentication errors.
    AuthenticationError = 3,
    /// Card unmask was aborted due to user cancellation.
    FlowCancelled = 4,
    /// Card unmask failed due to unexpected errors.
    UnexpectedError = 5,
}

impl CardInfoRetrievalEnrolledUnmaskResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnexpectedError;
}

/// `LogCardInfoRetrievalEnrolledFormEventMetric`: records the event in
/// `Autofill.FormEvents.CreditCard.CardInfoRetrievalEnrolled`.
pub fn log_card_info_retrieval_enrolled_form_event_metric(
    histograms: &Histograms,
    event: CardInfoRetrievalEnrolledLoggingEvent,
) {
    histograms.record(
        "Autofill.FormEvents.CreditCard.CardInfoRetrievalEnrolled",
        event as i64,
    );
}

/// `LogCardInfoRetrievalEnrolledUnmaskResult`: records the result in
/// `Autofill.CardInfoRetrievalEnrolled.Result`.
pub fn log_card_info_retrieval_enrolled_unmask_result(
    histograms: &Histograms,
    unmask_result: CardInfoRetrievalEnrolledUnmaskResult,
) {
    histograms.record(
        "Autofill.CardInfoRetrievalEnrolled.Result",
        unmask_result as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_events_go_to_the_form_event_histogram() {
        let histograms = Histograms::default();
        log_card_info_retrieval_enrolled_form_event_metric(
            &histograms,
            CardInfoRetrievalEnrolledLoggingEvent::SuggestionShown,
        );
        log_card_info_retrieval_enrolled_form_event_metric(
            &histograms,
            CardInfoRetrievalEnrolledLoggingEvent::SuggestionSubmittedOnce,
        );
        assert_eq!(
            histograms.samples("Autofill.FormEvents.CreditCard.CardInfoRetrievalEnrolled"),
            vec![0, 7]
        );
    }

    #[test]
    fn unmask_results_go_to_the_result_histogram() {
        let histograms = Histograms::default();
        log_card_info_retrieval_enrolled_unmask_result(
            &histograms,
            CardInfoRetrievalEnrolledUnmaskResult::FlowCancelled,
        );
        assert_eq!(
            histograms.samples("Autofill.CardInfoRetrievalEnrolled.Result"),
            vec![4]
        );
        assert_eq!(
            CardInfoRetrievalEnrolledUnmaskResult::default(),
            CardInfoRetrievalEnrolledUnmaskResult::Unknown
        );
    }

    use crate::metrics::form_events::logger_emulation::{
        assert_buckets_are, assert_buckets_include, Card, Emulator, RecordType,
    };

    /// The histogram of the events of this file, as the C++ test names it.
    const HISTOGRAM: &str = "Autofill.FormEvents.CreditCard.CardInfoRetrievalEnrolled";

    /// The card of `CardInfoRetrievalEnrolledMetricsTest::SetUp`: a masked
    /// server card with a CVC, enrolled in card info retrieval.
    fn enrolled_card() -> Card {
        Card {
            record_type: RecordType::MaskedServer,
            has_cvc: true,
            card_info_retrieval_enrolled: true,
        }
    }

    /// `CardInfoRetrievalEnrolledMetricsTest.LogShownMetrics`.
    #[test]
    fn log_shown_metrics() {
        let histograms = Histograms::default();
        let card = enrolled_card();
        let mut logger = Emulator::new(&histograms, "CreditCard");

        // Simulate activating the autofill popup for the CVC field.
        logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
        logger.on_did_show_suggestions();
        assert_buckets_are(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionShown as i64,
                    1,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionShownOnce as i64,
                    1,
                ),
            ],
            "first show",
        );

        // Simulate activating the autofill popup for the CVC field again.
        logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
        logger.on_did_show_suggestions();
        assert_buckets_are(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionShown as i64,
                    2,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionShownOnce as i64,
                    1,
                ),
            ],
            "second show",
        );
    }

    /// `CardInfoRetrievalEnrolledMetricsTest.LogSelectedMetrics`.
    #[test]
    fn log_selected_metrics() {
        let histograms = Histograms::default();
        let card = enrolled_card();
        let mut logger = Emulator::new(&histograms, "CreditCard");

        // Simulate selecting the CVC suggestion. The card is not fetched, so
        // it is not filled.
        logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
        logger.on_fill_or_preview(card, /*fetch_completes=*/ false);
        assert_buckets_are(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelected as i64,
                    1,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelectedOnce as i64,
                    1,
                ),
            ],
            "first selection",
        );

        // Simulate selecting the suggestion again.
        logger.on_fill_or_preview(card, /*fetch_completes=*/ false);
        assert_buckets_are(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelected as i64,
                    2,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelectedOnce as i64,
                    1,
                ),
            ],
            "second selection",
        );
    }

    /// `CardInfoRetrievalEnrolledMetricsTest.LogFilledMetrics`.
    #[test]
    fn log_filled_metrics() {
        let histograms = Histograms::default();
        let card = enrolled_card();
        let mut logger = Emulator::new(&histograms, "CreditCard");

        // Simulate filling the CVC suggestion. The card is fetched, and the
        // fetch completes.
        logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
        logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
        assert_buckets_include(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilled as i64,
                    1,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilledOnce as i64,
                    1,
                ),
            ],
            "first fill",
        );

        // Fill the suggestion again.
        logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
        assert_buckets_include(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilled as i64,
                    2,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilledOnce as i64,
                    1,
                ),
            ],
            "second fill",
        );
    }

    /// `CardInfoRetrievalEnrolledMetricsTest.LogSubmitMetrics`.
    #[test]
    fn log_submit_metrics() {
        let histograms = Histograms::default();
        let card = enrolled_card();
        let mut logger = Emulator::new(&histograms, "CreditCard");

        // Simulate filling and then submitting the card.
        logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
        logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
        logger.on_submit_form();
        assert_buckets_include(
            &histograms,
            HISTOGRAM,
            &[
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionWillSubmitOnce as i64,
                    1,
                ),
                (
                    CardInfoRetrievalEnrolledLoggingEvent::SuggestionSubmittedOnce as i64,
                    1,
                ),
            ],
            "submit",
        );
    }
}
