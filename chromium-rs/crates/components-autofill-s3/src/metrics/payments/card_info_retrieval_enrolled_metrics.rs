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
}
