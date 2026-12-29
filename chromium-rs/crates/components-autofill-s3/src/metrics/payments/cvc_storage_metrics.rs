// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/cvc_storage_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// Records whether CVC storage was enabled at startup, in
/// `Autofill.PaymentMethods.CvcStorageIsEnabled.Startup`.
pub fn log_is_autofill_payments_cvc_storage_enabled_at_startup(
    histograms: &Histograms,
    enabled: bool,
) {
    histograms.record(
        "Autofill.PaymentMethods.CvcStorageIsEnabled.Startup",
        i64::from(enabled),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_flag_as_a_boolean() {
        let histograms = Histograms::default();
        log_is_autofill_payments_cvc_storage_enabled_at_startup(&histograms, true);
        log_is_autofill_payments_cvc_storage_enabled_at_startup(&histograms, false);
        assert_eq!(
            histograms.samples("Autofill.PaymentMethods.CvcStorageIsEnabled.Startup"),
            vec![1, 0]
        );
    }

    use crate::metrics::form_events::logger_emulation::{
        assert_buckets_include, form_event_histogram, Card, Emulator, RecordType,
    };
    use crate::metrics::form_events::*;

    /// `CvcFormType`: which kind of CVC form the test uses.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum CvcFormType {
        NormalCreditCardForm,
        StandaloneCvcWithLegacyVerificationCodeField,
        StandaloneCvcForm,
    }

    /// The parameters of `CvcStorageMetricsTest` in the order of
    /// `INSTANTIATE_TEST_SUITE_P`: each form type, with a local card and then
    /// with a masked server card.
    fn parameters() -> Vec<(CvcFormType, bool)> {
        let mut params = Vec::new();
        for form_type in [
            CvcFormType::NormalCreditCardForm,
            CvcFormType::StandaloneCvcWithLegacyVerificationCodeField,
            CvcFormType::StandaloneCvcForm,
        ] {
            for using_local_card in [true, false] {
                params.push((form_type, using_local_card));
            }
        }
        params
    }

    /// `GetExpectedHistogramName`: the form whose histogram gets the events.
    fn form_name(form_type: CvcFormType) -> &'static str {
        match form_type {
            CvcFormType::NormalCreditCardForm => "CreditCard",
            CvcFormType::StandaloneCvcWithLegacyVerificationCodeField
            | CvcFormType::StandaloneCvcForm => "StandaloneCvc",
        }
    }

    /// `GetHistogramNameForEmptyRecord`: the form whose histogram stays empty.
    fn other_form_name(form_type: CvcFormType) -> &'static str {
        match form_type {
            CvcFormType::NormalCreditCardForm => "StandaloneCvc",
            CvcFormType::StandaloneCvcWithLegacyVerificationCodeField
            | CvcFormType::StandaloneCvcForm => "CreditCard",
        }
    }

    /// The card of `SetUp`: a local card, or a masked server card. Both have a
    /// CVC, and neither is enrolled in card info retrieval.
    fn card(using_local_card: bool) -> Card {
        Card {
            record_type: if using_local_card {
                RecordType::Local
            } else {
                RecordType::MaskedServer
            },
            has_cvc: true,
            card_info_retrieval_enrolled: false,
        }
    }

    fn context(form_type: CvcFormType, using_local_card: bool) -> String {
        format!("{form_type:?}, using_local_card: {using_local_card}")
    }

    /// `CvcStorageMetricsTest.LogShownMetrics`.
    #[test]
    fn log_shown_metrics() {
        for (form_type, using_local_card) in parameters() {
            let context = context(form_type, using_local_card);
            let histograms = Histograms::default();
            let name = form_event_histogram(form_name(form_type));
            let other = form_event_histogram(other_form_name(form_type));
            let card = card(using_local_card);
            let mut logger = Emulator::new(&histograms, form_name(form_type));

            // Simulate activating the autofill popup for the credit card field.
            logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
            logger.on_did_show_suggestions();
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (FORM_EVENT_SUGGESTIONS_SHOWN, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN_ONCE, 1),
                ],
                &context,
            );

            // Show the popup again.
            logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
            logger.on_did_show_suggestions();
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (FORM_EVENT_SUGGESTIONS_SHOWN, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN_ONCE, 1),
                ],
                &context,
            );
            assert_eq!(histograms.total(&other), 0, "{context}");
        }
    }

    /// `CvcStorageMetricsTest.LogSelectedMetrics`.
    #[test]
    fn log_selected_metrics() {
        for (form_type, using_local_card) in parameters() {
            let context = context(form_type, using_local_card);
            let histograms = Histograms::default();
            let name = form_event_histogram(form_name(form_type));
            let other = form_event_histogram(other_form_name(form_type));
            let card = card(using_local_card);
            let mut logger = Emulator::new(&histograms, form_name(form_type));

            // The suggestion with the CVC is selected. A masked server card is
            // not fetched in this test, so only the selection is logged for it.
            logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
            logger.on_did_show_suggestions();
            logger.on_fill_or_preview(card, /*fetch_completes=*/ false);
            let first_event = if using_local_card {
                FORM_EVENT_LOCAL_SUGGESTION_FILLED
            } else {
                FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED
            };
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (first_event, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED_ONCE, 1),
                ],
                &context,
            );

            // Simulate selecting the suggestion again.
            logger.on_fill_or_preview(card, /*fetch_completes=*/ false);
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (first_event, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED_ONCE, 1),
                ],
                &context,
            );
            assert_eq!(histograms.total(&other), 0, "{context}");
        }
    }

    /// `CvcStorageMetricsTest.LogFilledMetrics`.
    #[test]
    fn log_filled_metrics() {
        for (form_type, using_local_card) in parameters() {
            let context = context(form_type, using_local_card);
            let histograms = Histograms::default();
            let name = form_event_histogram(form_name(form_type));
            let other = form_event_histogram(other_form_name(form_type));
            let card = card(using_local_card);
            let mut logger = Emulator::new(&histograms, form_name(form_type));

            // The suggestion with the CVC is filled. A masked server card is
            // fetched first, and the fetch completes.
            logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
            let filled = if using_local_card {
                FORM_EVENT_LOCAL_SUGGESTION_FILLED
            } else {
                FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED
            };
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (filled, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED_ONCE, 1),
                ],
                &context,
            );

            // Fill the suggestion again.
            logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (filled, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED, 2),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED_ONCE, 1),
                ],
                &context,
            );
            assert_eq!(histograms.total(&other), 0, "{context}");
        }
    }

    /// `CvcStorageMetricsTest.LogSubmitMetrics`.
    #[test]
    fn log_submit_metrics() {
        for (form_type, using_local_card) in parameters() {
            let context = context(form_type, using_local_card);
            let histograms = Histograms::default();
            let name = form_event_histogram(form_name(form_type));
            let other = form_event_histogram(other_form_name(form_type));
            let card = card(using_local_card);
            let mut logger = Emulator::new(&histograms, form_name(form_type));

            // The card is filled, and then the form is submitted. A masked
            // server card is fetched first, and the fetch completes.
            logger.on_ask_for_values(card.has_cvc, card.card_info_retrieval_enrolled);
            logger.on_fill_or_preview(card, /*fetch_completes=*/ true);
            logger.on_submit_form();

            let (will_submit, submitted) = if using_local_card {
                (
                    FORM_EVENT_LOCAL_SUGGESTION_WILL_SUBMIT_ONCE,
                    FORM_EVENT_LOCAL_SUGGESTION_SUBMITTED_ONCE,
                )
            } else {
                (
                    FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_WILL_SUBMIT_ONCE,
                    FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SUBMITTED_ONCE,
                )
            };
            assert_buckets_include(
                &histograms,
                &name,
                &[
                    (will_submit, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_WILL_SUBMIT_ONCE, 1),
                    (submitted, 1),
                    (FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SUBMITTED_ONCE, 1),
                ],
                &context,
            );
            assert_eq!(histograms.total(&other), 0, "{context}");
        }
    }
}
