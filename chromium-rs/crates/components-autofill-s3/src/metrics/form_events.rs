// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/form_events/form_events.h`.
//!
//! The C++ is one unscoped enum, `FormEvent`, whose values are recorded as
//! metrics. Each enumerator is a constant here with the same name and number.
//! The numbers must not change or be reused. Names that start with
//! `DEPRECATED_` are the values that the C++ keeps only so that their numbers
//! stay unused.

/// The values of a form event, as recorded in the histograms.
pub type FormEvent = i64;

pub const FORM_EVENT_INTERACTED_ONCE: FormEvent = 0;

pub const FORM_EVENT_SUGGESTIONS_SHOWN: FormEvent = 1;

pub const FORM_EVENT_SUGGESTIONS_SHOWN_ONCE: FormEvent = 2;

pub const FORM_EVENT_LOCAL_SUGGESTION_FILLED: FormEvent = 3;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED: FormEvent = 5;

pub const FORM_EVENT_LOCAL_SUGGESTION_FILLED_ONCE: FormEvent = 6;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED_ONCE: FormEvent = 8;

pub const FORM_EVENT_NO_SUGGESTION_SUBMITTED_ONCE: FormEvent = 9;

pub const FORM_EVENT_LOCAL_SUGGESTION_SUBMITTED_ONCE: FormEvent = 10;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SUBMITTED_ONCE: FormEvent = 12;

pub const FORM_EVENT_NO_SUGGESTION_WILL_SUBMIT_ONCE: FormEvent = 15;

pub const FORM_EVENT_LOCAL_SUGGESTION_WILL_SUBMIT_ONCE: FormEvent = 16;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_WILL_SUBMIT_ONCE: FormEvent = 18;

pub const FORM_EVENT_SUGGESTION_SHOWN_SUBMITTED_ONCE: FormEvent = 19;

pub const FORM_EVENT_SUGGESTION_SHOWN_WILL_SUBMIT_ONCE: FormEvent = 20;

pub const FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_KNOWN_CARD: FormEvent = 21;

pub const FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_UNKNOWN_CARD: FormEvent = 22;

pub const FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_NO_CARD: FormEvent = 23;

pub const FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_WRONG_SIZE_CARD: FormEvent = 24;

pub const FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_FAIL_LUHN_CHECK_CARD: FormEvent = 25;

pub const FORM_EVENT_DID_DYNAMIC_REFILL: FormEvent = 28;

pub const FORM_EVENT_POPUP_SUPPRESSED: FormEvent = 30;

pub const FORM_EVENT_POPUP_SUPPRESSED_ONCE: FormEvent = 31;

pub const FORM_EVENT_DID_PARSE_FORM: FormEvent = 32;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SELECTED: FormEvent = 35;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SELECTED_ONCE: FormEvent = 36;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_FILLED: FormEvent = 37;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_FILLED_ONCE: FormEvent = 38;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_WILL_SUBMIT_ONCE: FormEvent = 39;

pub const FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SUBMITTED_ONCE: FormEvent = 40;

pub const FORM_EVENT_SUGGESTIONS_SHOWN_WITH_VIRTUAL_CARD: FormEvent = 41;

pub const FORM_EVENT_SUGGESTIONS_SHOWN_WITH_VIRTUAL_CARD_ONCE: FormEvent = 42;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_FULL_FILL: FormEvent = 43;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_NAME_MISSING: FormEvent = 44;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_CVC_MISSING: FormEvent = 45;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_NAME_AND_CVC_MISSING: FormEvent = 46;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_FULL_FILL_BUT_EXPDATE_MISSING: FormEvent = 47;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_PARTIAL_FILL: FormEvent = 48;

pub const FORM_EVENT_CREDIT_CARD_MISSING_SHARED_AUTOFILL: FormEvent = 49;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_FULL_FILL: FormEvent = 50;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_NAME_MISSING: FormEvent = 51;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_CVC_MISSING: FormEvent = 52;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_NAME_AND_CVC_MISSING: FormEvent = 53;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_FULL_FILL_BUT_EXPDATE_MISSING: FormEvent = 54;

pub const FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_PARTIAL_FILL: FormEvent = 55;

pub const FORM_EVENT_LOCAL_SUGGESTION_FILLED_FOR_AN_EXISTING_SERVER_CARD_ONCE: FormEvent = 56;

pub const FORM_EVENT_AUTOFILLED_FIELD_CLEARED_BY_JAVASCRIPT_AFTER_FILL_ONCE: FormEvent = 57;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SHOWN: FormEvent = 58;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SHOWN: FormEvent = 59;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SELECTED: FormEvent = 60;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SELECTED: FormEvent = 61;

pub const FORM_EVENT_RESERVED_NOT_FOR_USE: FormEvent = 63;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SHOWN_ONCE: FormEvent = 64;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SHOWN_ONCE: FormEvent = 65;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SELECTED_ONCE: FormEvent = 66;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SELECTED_ONCE: FormEvent = 67;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_FILLED: FormEvent = 68;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_FILLED: FormEvent = 69;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SUBMITTED_ONCE: FormEvent = 70;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SUBMITTED_ONCE: FormEvent = 71;

pub const FORM_EVENT_SERVER_CARD_SUGGESTION_SELECTED_FOR_AN_EXISTING_LOCAL_CARD_ONCE: FormEvent =
    72;

pub const FORM_EVENT_SERVER_CARD_FILLED_FOR_AN_EXISTING_LOCAL_CARD_ONCE: FormEvent = 73;

pub const FORM_EVENT_SERVER_CARD_SUBMITTED_FOR_AN_EXISTING_LOCAL_CARD_ONCE: FormEvent = 74;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_FILLED_ONCE: FormEvent = 75;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_FILLED_ONCE: FormEvent = 76;

pub const FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_WILL_SUBMIT_ONCE: FormEvent = 77;

pub const FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_WILL_SUBMIT_ONCE: FormEvent = 78;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN: FormEvent = 79;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN_ONCE: FormEvent = 80;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED: FormEvent = 81;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED_ONCE: FormEvent = 82;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED: FormEvent = 83;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED_ONCE: FormEvent = 84;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_WILL_SUBMIT_ONCE: FormEvent = 85;

pub const FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SUBMITTED_ONCE: FormEvent = 86;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED: FormEvent = 87;

pub const FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED_ONCE: FormEvent = 88;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITH_BENEFIT_AVAILABLE_SHOWN: FormEvent = 89;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITHOUT_BENEFIT_AVAILABLE_SHOWN: FormEvent = 90;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE: FormEvent =
    91;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITHOUT_BENEFIT_AVAILABLE_SHOWN_ONCE:
    FormEvent = 92;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SELECTED:
    FormEvent = 93;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SELECTED:
    FormEvent = 94;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SELECTED_ONCE:
    FormEvent = 95;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SELECTED_ONCE: FormEvent = 96;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_FILLED:
    FormEvent = 97;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_FILLED:
    FormEvent = 98;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_FILLED_ONCE:
    FormEvent = 99;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_FILLED_ONCE:
    FormEvent = 100;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_WILL_SUBMIT_ONCE: FormEvent = 101;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_WILL_SUBMIT_ONCE: FormEvent = 102;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SUBMITTED_ONCE:
    FormEvent = 103;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SUBMITTED_ONCE: FormEvent = 104;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_SELECTED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE: FormEvent = 105;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_FILLED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE: FormEvent = 106;

/// Deprecated, the number must not be reused.
pub const DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_SUBMITTED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE: FormEvent = 107;

pub const FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED: FormEvent = 108;

pub const FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED_ONCE: FormEvent = 109;

pub const FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SHOWN: FormEvent = 110;

pub const FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SHOWN_ONCE: FormEvent = 111;

pub const FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SELECTED: FormEvent = 112;

pub const FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SELECTED_ONCE: FormEvent = 113;

pub const FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SHOWN: FormEvent = 114;

pub const FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SHOWN_ONCE: FormEvent = 115;

pub const FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SELECTED: FormEvent = 116;

pub const FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SELECTED_ONCE: FormEvent = 117;

/// The number of form events, one more than the last value.
pub const NUM_FORM_EVENTS: FormEvent = 118;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_the_cpp_enum() {
        assert_eq!(FORM_EVENT_INTERACTED_ONCE, 0);
        assert_eq!(FORM_EVENT_SUGGESTIONS_SHOWN, 1);
        assert_eq!(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED, 5);
        assert_eq!(FORM_EVENT_DID_PARSE_FORM, 32);
        assert_eq!(FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SELECTED, 35);
        assert_eq!(FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SELECTED_ONCE, 117);
        assert_eq!(NUM_FORM_EVENTS, 118);
    }

    #[test]
    fn every_value_is_below_the_count() {
        let values = [
            FORM_EVENT_INTERACTED_ONCE,
            FORM_EVENT_SUGGESTIONS_SHOWN,
            FORM_EVENT_SUGGESTIONS_SHOWN_ONCE,
            FORM_EVENT_LOCAL_SUGGESTION_FILLED,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED,
            FORM_EVENT_LOCAL_SUGGESTION_FILLED_ONCE,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED_ONCE,
            FORM_EVENT_NO_SUGGESTION_SUBMITTED_ONCE,
            FORM_EVENT_LOCAL_SUGGESTION_SUBMITTED_ONCE,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SUBMITTED_ONCE,
            FORM_EVENT_NO_SUGGESTION_WILL_SUBMIT_ONCE,
            FORM_EVENT_LOCAL_SUGGESTION_WILL_SUBMIT_ONCE,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_WILL_SUBMIT_ONCE,
            FORM_EVENT_SUGGESTION_SHOWN_SUBMITTED_ONCE,
            FORM_EVENT_SUGGESTION_SHOWN_WILL_SUBMIT_ONCE,
            FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_KNOWN_CARD,
            FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_UNKNOWN_CARD,
            FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_NO_CARD,
            FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_WRONG_SIZE_CARD,
            FORM_EVENT_SUBMIT_WITHOUT_SELECTING_SUGGESTIONS_FAIL_LUHN_CHECK_CARD,
            FORM_EVENT_DID_DYNAMIC_REFILL,
            FORM_EVENT_POPUP_SUPPRESSED,
            FORM_EVENT_POPUP_SUPPRESSED_ONCE,
            FORM_EVENT_DID_PARSE_FORM,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SELECTED,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SELECTED_ONCE,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_FILLED,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_FILLED_ONCE,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_WILL_SUBMIT_ONCE,
            FORM_EVENT_VIRTUAL_CARD_SUGGESTION_SUBMITTED_ONCE,
            FORM_EVENT_SUGGESTIONS_SHOWN_WITH_VIRTUAL_CARD,
            FORM_EVENT_SUGGESTIONS_SHOWN_WITH_VIRTUAL_CARD_ONCE,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_FULL_FILL,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_NAME_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_CVC_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_OPTIONAL_NAME_AND_CVC_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_FULL_FILL_BUT_EXPDATE_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILL_PARTIAL_FILL,
            FORM_EVENT_CREDIT_CARD_MISSING_SHARED_AUTOFILL,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_FULL_FILL,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_NAME_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_CVC_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_OPTIONAL_NAME_AND_CVC_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_FULL_FILL_BUT_EXPDATE_MISSING,
            FORM_EVENT_CREDIT_CARD_SEAMLESS_FILLABLE_PARTIAL_FILL,
            FORM_EVENT_LOCAL_SUGGESTION_FILLED_FOR_AN_EXISTING_SERVER_CARD_ONCE,
            FORM_EVENT_AUTOFILLED_FIELD_CLEARED_BY_JAVASCRIPT_AFTER_FILL_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SHOWN,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SHOWN,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SELECTED,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SELECTED,
            FORM_EVENT_RESERVED_NOT_FOR_USE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SHOWN_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SHOWN_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SELECTED_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SELECTED_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_FILLED,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_FILLED,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_SUBMITTED_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_SUBMITTED_ONCE,
            FORM_EVENT_SERVER_CARD_SUGGESTION_SELECTED_FOR_AN_EXISTING_LOCAL_CARD_ONCE,
            FORM_EVENT_SERVER_CARD_FILLED_FOR_AN_EXISTING_LOCAL_CARD_ONCE,
            FORM_EVENT_SERVER_CARD_SUBMITTED_FOR_AN_EXISTING_LOCAL_CARD_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_FILLED_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_FILLED_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITH_METADATA_WILL_SUBMIT_ONCE,
            FORM_EVENT_CARD_SUGGESTION_WITHOUT_METADATA_WILL_SUBMIT_ONCE,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN_ONCE,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED_ONCE,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED_ONCE,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_WILL_SUBMIT_ONCE,
            FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SUBMITTED_ONCE,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED,
            FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITH_BENEFIT_AVAILABLE_SHOWN,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITHOUT_BENEFIT_AVAILABLE_SHOWN,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_CARD_WITHOUT_BENEFIT_AVAILABLE_SHOWN_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SELECTED,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SELECTED,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SELECTED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SELECTED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_FILLED,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_FILLED,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_FILLED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_FILLED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_WILL_SUBMIT_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_WILL_SUBMIT_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITH_BENEFIT_AVAILABLE_SUBMITTED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_WITHOUT_BENEFIT_AVAILABLE_SUBMITTED_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_SELECTED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_FILLED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE,
            DEPRECATED_FORM_EVENT_SUGGESTION_FOR_SERVER_CARD_SUBMITTED_AFTER_CARD_WITH_BENEFIT_AVAILABLE_SHOWN_ONCE,
            FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED,
            FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED_ONCE,
            FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SHOWN,
            FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SHOWN_ONCE,
            FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SELECTED,
            FORM_EVENT_SUGGESTION_FOR_EXTERNALLY_SAVED_CARD_SELECTED_ONCE,
            FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SHOWN,
            FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SHOWN_ONCE,
            FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SELECTED,
            FORM_EVENT_SUGGESTION_FOR_NEVER_USED_CARD_SELECTED_ONCE,
        ];
        assert!(values.iter().all(|v| *v < NUM_FORM_EVENTS));
    }
}

/// Test-only stand-in for `CreditCardFormEventLogger`, the logger that calls
/// the metric functions of this crate for a credit card form.
///
/// It has the flags and the branches of the C++ logger for the events that
/// the metric tests check, and writes them with the same histogram names. The
/// caller plays the part of the autofill manager: it says which suggestions
/// were fetched, which card was selected, and whether a fetch completed before
/// a fill. The events that the C++ logger writes for metadata, benefits, BNPL,
/// virtual cards, Save and Fill, the omnibox and the UKM are not written here,
/// because no test of this crate checks them.
#[cfg(test)]
pub(crate) mod logger_emulation {
    use chromium_base::metrics::Histograms;

    use super::*;
    use crate::metrics::payments::card_info_retrieval_enrolled_metrics::{
        log_card_info_retrieval_enrolled_form_event_metric, CardInfoRetrievalEnrolledLoggingEvent,
    };

    /// The record types that the logger tells apart: `CreditCard::RecordType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum RecordType {
        Local,
        MaskedServer,
    }

    /// The fields of a `CreditCard` that the logger reads.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) struct Card {
        pub(crate) record_type: RecordType,
        /// `!credit_card.cvc().empty()`.
        pub(crate) has_cvc: bool,
        /// `card_info_retrieval_enrollment_state() == kRetrievalEnrolled`.
        pub(crate) card_info_retrieval_enrolled: bool,
    }

    /// The histogram of the form events of a form, `Autofill.FormEvents.<name>`.
    pub(crate) fn form_event_histogram(form_name: &str) -> String {
        format!("Autofill.FormEvents.{form_name}")
    }

    /// Checks that each bucket in `expected` has its count. Other buckets may
    /// exist, as in gmock's `BucketsInclude`. `context` names the parameters
    /// of the test case.
    pub(crate) fn assert_buckets_include(
        histograms: &Histograms,
        name: &str,
        expected: &[(i64, usize)],
        context: &str,
    ) {
        for (sample, count) in expected {
            assert_eq!(
                histograms.count(name, *sample),
                *count,
                "bucket {sample} of {name} ({context})"
            );
        }
    }

    /// Checks that the histogram has exactly the buckets in `expected`, as in
    /// gmock's `BucketsAre`.
    pub(crate) fn assert_buckets_are(
        histograms: &Histograms,
        name: &str,
        expected: &[(i64, usize)],
        context: &str,
    ) {
        assert_buckets_include(histograms, name, expected, context);
        let total: usize = expected.iter().map(|(_, count)| count).sum();
        assert_eq!(histograms.total(name), total, "total of {name} ({context})");
    }

    /// The flags of `CreditCardFormEventLogger` and of `FormEventLoggerBase`
    /// that the emulation uses. Everything starts as `false`.
    #[derive(Debug, Default)]
    pub(crate) struct Emulator {
        histograms: Histograms,
        form_name: &'static str,
        has_logged_interacted: bool,
        has_logged_suggestions_shown: bool,
        suggestion_contains_card_with_cvc: bool,
        suggestion_contains_card_info_retrieval_enrolled_card: bool,
        has_logged_suggestion_for_card_with_cvc_shown: bool,
        has_logged_suggestion_for_card_with_cvc_selected: bool,
        has_logged_suggestion_for_card_with_cvc_filled: bool,
        has_logged_suggestion_for_card_info_retrieval_enrolled_shown: bool,
        has_logged_suggestion_for_card_info_retrieval_enrolled_selected: bool,
        has_logged_suggestion_for_card_info_retrieval_enrolled_filled: bool,
        has_logged_masked_server_card_suggestion_selected: bool,
        has_logged_local_card_suggestion_selected: bool,
        has_logged_form_filling_suggestion_filled: bool,
        logged_suggestion_filled_was_masked_server_card: bool,
        latest_filled_card_was_masked_server_card: bool,
        latest_filled_card_was_card_info_retrieval_enrolled: bool,
        has_logged_will_submit: bool,
        has_logged_submitted: bool,
    }

    impl Emulator {
        /// A logger for a form whose histograms are `Autofill.FormEvents.<form_name>`,
        /// for example `CreditCard` or `StandaloneCvc`. It writes to `histograms`.
        pub(crate) fn new(histograms: &Histograms, form_name: &'static str) -> Self {
            Self {
                histograms: histograms.clone(),
                form_name,
                ..Self::default()
            }
        }

        fn log(&self, event: FormEvent) {
            self.histograms
                .record(&form_event_histogram(self.form_name), event);
        }

        fn log_card_info(&self, event: CardInfoRetrievalEnrolledLoggingEvent) {
            log_card_info_retrieval_enrolled_form_event_metric(&self.histograms, event);
        }

        /// `FormEventLoggerBase::OnDidInteractWithAutofillableForm`.
        fn on_did_interact(&mut self) {
            if !self.has_logged_interacted {
                self.has_logged_interacted = true;
                self.log(FORM_EVENT_INTERACTED_ONCE);
            }
        }

        /// The user asks for suggestions in a field. The manager interacts with
        /// the form and fetches the suggestions, which tell whether a card
        /// has a CVC and whether a card is enrolled in card info retrieval
        /// (`OnDidFetchSuggestion`).
        pub(crate) fn on_ask_for_values(
            &mut self,
            with_cvc: bool,
            with_card_info_retrieval_enrolled: bool,
        ) {
            self.on_did_interact();
            self.suggestion_contains_card_with_cvc = with_cvc;
            self.suggestion_contains_card_info_retrieval_enrolled_card =
                with_card_info_retrieval_enrolled;
        }

        /// `OnDidShowSuggestions`, with the base class's part first.
        pub(crate) fn on_did_show_suggestions(&mut self) {
            self.log(FORM_EVENT_SUGGESTIONS_SHOWN);
            if !self.has_logged_suggestions_shown {
                self.has_logged_suggestions_shown = true;
                self.log(FORM_EVENT_SUGGESTIONS_SHOWN_ONCE);
            }

            if self.suggestion_contains_card_with_cvc {
                self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN);
                if !self.has_logged_suggestion_for_card_with_cvc_shown {
                    self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SHOWN_ONCE);
                }
                self.has_logged_suggestion_for_card_with_cvc_shown = true;
            }

            if self.suggestion_contains_card_info_retrieval_enrolled_card {
                self.log_card_info(CardInfoRetrievalEnrolledLoggingEvent::SuggestionShown);
                if !self.has_logged_suggestion_for_card_info_retrieval_enrolled_shown {
                    self.log_card_info(CardInfoRetrievalEnrolledLoggingEvent::SuggestionShownOnce);
                }
                self.has_logged_suggestion_for_card_info_retrieval_enrolled_shown = true;
            }
        }

        /// `OnDidSelectCardSuggestion`.
        pub(crate) fn on_did_select_card_suggestion(&mut self, card: Card) {
            match card.record_type {
                RecordType::Local => {
                    self.log(FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED);
                    if !self.has_logged_local_card_suggestion_selected {
                        self.has_logged_local_card_suggestion_selected = true;
                        self.log(FORM_EVENT_LOCAL_CARD_SUGGESTION_SELECTED_ONCE);
                    }
                }
                RecordType::MaskedServer => {
                    self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED);
                    if !self.has_logged_masked_server_card_suggestion_selected {
                        self.has_logged_masked_server_card_suggestion_selected = true;
                        self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SELECTED_ONCE);
                    }
                    if card.card_info_retrieval_enrolled {
                        self.log_card_info(
                            CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelected,
                        );
                        if !self.has_logged_suggestion_for_card_info_retrieval_enrolled_selected {
                            self.log_card_info(
                                CardInfoRetrievalEnrolledLoggingEvent::SuggestionSelectedOnce,
                            );
                        }
                        self.has_logged_suggestion_for_card_info_retrieval_enrolled_selected = true;
                    }
                }
            }

            if card.has_cvc {
                self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED);
                if !self.has_logged_suggestion_for_card_with_cvc_selected {
                    self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SELECTED_ONCE);
                }
                self.has_logged_suggestion_for_card_with_cvc_selected = true;
            }
        }

        /// `OnDidFillFormFillingSuggestion`.
        pub(crate) fn on_did_fill_form_filling_suggestion(&mut self, card: Card) {
            self.latest_filled_card_was_masked_server_card = false;
            self.latest_filled_card_was_card_info_retrieval_enrolled = false;
            match card.record_type {
                RecordType::Local => self.log(FORM_EVENT_LOCAL_SUGGESTION_FILLED),
                RecordType::MaskedServer => {
                    self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED);
                    self.latest_filled_card_was_masked_server_card = true;
                    if card.card_info_retrieval_enrolled {
                        self.log_card_info(CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilled);
                        if !self.has_logged_suggestion_for_card_info_retrieval_enrolled_filled {
                            self.log_card_info(
                                CardInfoRetrievalEnrolledLoggingEvent::SuggestionFilledOnce,
                            );
                        }
                        self.has_logged_suggestion_for_card_info_retrieval_enrolled_filled = true;
                        self.latest_filled_card_was_card_info_retrieval_enrolled = true;
                    }
                }
            }

            if card.has_cvc {
                self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED);
                if !self.has_logged_suggestion_for_card_with_cvc_filled {
                    self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_FILLED_ONCE);
                }
                self.has_logged_suggestion_for_card_with_cvc_filled = true;
            }

            if !self.has_logged_form_filling_suggestion_filled {
                self.has_logged_form_filling_suggestion_filled = true;
                self.logged_suggestion_filled_was_masked_server_card =
                    card.record_type == RecordType::MaskedServer;
                match card.record_type {
                    RecordType::Local => self.log(FORM_EVENT_LOCAL_SUGGESTION_FILLED_ONCE),
                    RecordType::MaskedServer => {
                        self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_FILLED_ONCE)
                    }
                }
            }
        }

        /// The manager's `FillOrPreviewCreditCard` for a suggestion. The card is
        /// selected first. It is filled when it is known: a local card at once,
        /// a masked card only if its fetch `fetch_completes`.
        pub(crate) fn on_fill_or_preview(&mut self, card: Card, fetch_completes: bool) {
            self.on_did_select_card_suggestion(card);
            if card.record_type == RecordType::Local || fetch_completes {
                self.on_did_fill_form_filling_suggestion(card);
            }
        }

        /// `FormEventLoggerBase::OnWillSubmitForm` with the logger's
        /// `LogWillSubmitForm`.
        fn on_will_submit_form(&mut self) {
            if !self.has_logged_interacted || self.has_logged_will_submit {
                return;
            }
            self.has_logged_will_submit = true;

            if !self.has_logged_form_filling_suggestion_filled {
                self.log(FORM_EVENT_NO_SUGGESTION_WILL_SUBMIT_ONCE);
            } else if self.logged_suggestion_filled_was_masked_server_card {
                self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_WILL_SUBMIT_ONCE);
            } else {
                self.log(FORM_EVENT_LOCAL_SUGGESTION_WILL_SUBMIT_ONCE);
            }
            if self.has_logged_suggestion_for_card_with_cvc_filled {
                self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_WILL_SUBMIT_ONCE);
            }
            if self.latest_filled_card_was_card_info_retrieval_enrolled {
                self.log_card_info(CardInfoRetrievalEnrolledLoggingEvent::SuggestionWillSubmitOnce);
            }

            if self.has_logged_suggestions_shown {
                self.log(FORM_EVENT_SUGGESTION_SHOWN_WILL_SUBMIT_ONCE);
            }
        }

        /// `FormEventLoggerBase::OnFormSubmitted` with the logger's
        /// `LogFormSubmitted`.
        fn on_form_submitted(&mut self) {
            if !self.has_logged_interacted || self.has_logged_submitted {
                return;
            }
            self.has_logged_submitted = true;

            if !self.has_logged_form_filling_suggestion_filled {
                self.log(FORM_EVENT_NO_SUGGESTION_SUBMITTED_ONCE);
            } else if self.logged_suggestion_filled_was_masked_server_card {
                self.log(FORM_EVENT_MASKED_SERVER_CARD_SUGGESTION_SUBMITTED_ONCE);
            } else {
                self.log(FORM_EVENT_LOCAL_SUGGESTION_SUBMITTED_ONCE);
            }
            if self.has_logged_suggestion_for_card_with_cvc_filled {
                self.log(FORM_EVENT_SUGGESTION_FOR_CARD_WITH_CVC_SUBMITTED_ONCE);
            }
            if self.latest_filled_card_was_card_info_retrieval_enrolled {
                self.log_card_info(CardInfoRetrievalEnrolledLoggingEvent::SuggestionSubmittedOnce);
            }

            if self.has_logged_suggestions_shown {
                self.log(FORM_EVENT_SUGGESTION_SHOWN_SUBMITTED_ONCE);
            }
        }

        /// The manager's `SubmitForm`: the form reports that it will be
        /// submitted, and then that it was submitted.
        pub(crate) fn on_submit_form(&mut self) {
            self.on_will_submit_form();
            self.on_form_submitted();
        }
    }
}
