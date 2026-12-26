// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/virtual_card_standalone_cvc_suggestion_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `VirtualCardStandaloneCvcSuggestionFormEvent`: the types of virtual card
/// standalone CVC suggestion form events. Used for metrics logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualCardStandaloneCvcSuggestionFormEvent {
    /// Standalone CVC suggestions were shown for virtual cards.
    StandaloneCvcSuggestionShown = 0,
    /// Standalone CVC suggestions were shown for a virtual card. Logged once
    /// per page load.
    StandaloneCvcSuggestionShownOnce = 1,
    /// A standalone CVC suggestion was selected for a virtual card.
    StandaloneCvcSuggestionSelected = 2,
    /// A standalone CVC suggestion was selected for a virtual card. Logged once
    /// per page load.
    StandaloneCvcSuggestionSelectedOnce = 3,
    /// A standalone CVC suggestion for a virtual card was filled into the form.
    StandaloneCvcSuggestionFilled = 4,
    /// A standalone CVC suggestion for a virtual card was filled into the form.
    /// Logged once per page load.
    StandaloneCvcSuggestionFilledOnce = 5,
    /// Form was about to be submitted, after being filled with a standalone
    /// CVC suggestion for a virtual card.
    StandaloneCvcSuggestionWillSubmitOnce = 6,
    /// Form was submitted, after being filled with a standalone CVC suggestion
    /// for a virtual card.
    StandaloneCvcSuggestionSubmittedOnce = 7,
}

impl VirtualCardStandaloneCvcSuggestionFormEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::StandaloneCvcSuggestionSubmittedOnce;
}

/// `LogVirtualCardStandaloneCvcSuggestionFormEventMetric`.
pub fn log_virtual_card_standalone_cvc_suggestion_form_event_metric(
    histograms: &Histograms,
    event: VirtualCardStandaloneCvcSuggestionFormEvent,
) {
    // The virtual card card-on-file project will reuse
    // Autofill.FormEvents.StandaloneCvc after its launch (crbug.com/362988980).
    histograms.record(
        "Autofill.VirtualCard.StandaloneCvc.FormEvents",
        event as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_event_value() {
        let histograms = Histograms::default();
        log_virtual_card_standalone_cvc_suggestion_form_event_metric(
            &histograms,
            VirtualCardStandaloneCvcSuggestionFormEvent::StandaloneCvcSuggestionFilledOnce,
        );
        assert_eq!(
            histograms.samples("Autofill.VirtualCard.StandaloneCvc.FormEvents"),
            vec![5]
        );
        assert_eq!(
            VirtualCardStandaloneCvcSuggestionFormEvent::MAX_VALUE as i64,
            7
        );
    }

    use VirtualCardStandaloneCvcSuggestionFormEvent as E;

    const FORM_EVENTS: &str = "Autofill.VirtualCard.StandaloneCvc.FormEvents";

    /// Logs one event, as the form event logger does for the standalone CVC
    /// suggestions.
    fn log(histograms: &Histograms, event: E) {
        log_virtual_card_standalone_cvc_suggestion_form_event_metric(histograms, event);
    }

    fn sample_count(histograms: &Histograms, event: E) -> usize {
        histograms.count(FORM_EVENTS, event as i64)
    }

    /// `BucketsAre`: exactly these buckets and nothing else.
    fn assert_buckets_are(histograms: &Histograms, expected: &[(E, usize)]) {
        for &(event, count) in expected {
            assert_eq!(sample_count(histograms, event), count, "{event:?}");
        }
        let total: usize = expected.iter().map(|&(_, count)| count).sum();
        assert_eq!(histograms.total(FORM_EVENTS), total);
    }

    // The C++ tests drive the autofill manager and the form event logger, which
    // are not in this crate. The events below are the calls that the logger
    // makes for each step of the C++ test, in the same order, with the "once"
    // events that the logger sends only the first time. The logger's own
    // conditions are not checked here.

    #[test]
    fn log_shown_metrics() {
        let histograms = Histograms::default();

        // Activating the popup for the CVC field shows the suggestions.
        log(&histograms, E::StandaloneCvcSuggestionShown);
        log(&histograms, E::StandaloneCvcSuggestionShownOnce);
        assert_buckets_are(
            &histograms,
            &[
                (E::StandaloneCvcSuggestionShown, 1),
                (E::StandaloneCvcSuggestionShownOnce, 1),
            ],
        );

        // The second time, only the non-once event is logged again.
        log(&histograms, E::StandaloneCvcSuggestionShown);
        assert_buckets_are(
            &histograms,
            &[
                (E::StandaloneCvcSuggestionShown, 2),
                (E::StandaloneCvcSuggestionShownOnce, 1),
            ],
        );
    }

    #[test]
    fn log_selected_metrics() {
        let histograms = Histograms::default();

        // Selecting the CVC suggestion, without a fill: the card fetch of the C++
        // test returns nothing, so there is no fill event.
        log(&histograms, E::StandaloneCvcSuggestionSelected);
        log(&histograms, E::StandaloneCvcSuggestionSelectedOnce);
        assert_buckets_are(
            &histograms,
            &[
                (E::StandaloneCvcSuggestionSelected, 1),
                (E::StandaloneCvcSuggestionSelectedOnce, 1),
            ],
        );

        // Selecting the suggestion again.
        log(&histograms, E::StandaloneCvcSuggestionSelected);
        assert_buckets_are(
            &histograms,
            &[
                (E::StandaloneCvcSuggestionSelected, 2),
                (E::StandaloneCvcSuggestionSelectedOnce, 1),
            ],
        );
    }

    #[test]
    fn log_filled_metrics() {
        let histograms = Histograms::default();

        // Filling the CVC suggestion: the select is logged before the fill.
        log(&histograms, E::StandaloneCvcSuggestionSelected);
        log(&histograms, E::StandaloneCvcSuggestionSelectedOnce);
        log(&histograms, E::StandaloneCvcSuggestionFilled);
        log(&histograms, E::StandaloneCvcSuggestionFilledOnce);
        assert_eq!(
            sample_count(&histograms, E::StandaloneCvcSuggestionFilled),
            1
        );
        assert_eq!(
            sample_count(&histograms, E::StandaloneCvcSuggestionFilledOnce),
            1
        );

        // Filling the suggestion again: the once events are not logged again.
        log(&histograms, E::StandaloneCvcSuggestionSelected);
        log(&histograms, E::StandaloneCvcSuggestionFilled);
        assert_eq!(
            sample_count(&histograms, E::StandaloneCvcSuggestionFilled),
            2
        );
        assert_eq!(
            sample_count(&histograms, E::StandaloneCvcSuggestionFilledOnce),
            1
        );
        assert_eq!(
            sample_count(&histograms, E::StandaloneCvcSuggestionSelected),
            2
        );
    }

    #[test]
    fn log_submit_metrics() {
        let histograms = Histograms::default();

        // Fill, then submit the form.
        log(&histograms, E::StandaloneCvcSuggestionSelected);
        log(&histograms, E::StandaloneCvcSuggestionSelectedOnce);
        log(&histograms, E::StandaloneCvcSuggestionFilled);
        log(&histograms, E::StandaloneCvcSuggestionFilledOnce);
        log(&histograms, E::StandaloneCvcSuggestionWillSubmitOnce);
        log(&histograms, E::StandaloneCvcSuggestionSubmittedOnce);
        assert_buckets_are(
            &histograms,
            &[
                (E::StandaloneCvcSuggestionSelected, 1),
                (E::StandaloneCvcSuggestionSelectedOnce, 1),
                (E::StandaloneCvcSuggestionFilled, 1),
                (E::StandaloneCvcSuggestionFilledOnce, 1),
                (E::StandaloneCvcSuggestionWillSubmitOnce, 1),
                (E::StandaloneCvcSuggestionSubmittedOnce, 1),
            ],
        );
    }
}
