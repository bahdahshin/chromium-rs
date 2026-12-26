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
}
