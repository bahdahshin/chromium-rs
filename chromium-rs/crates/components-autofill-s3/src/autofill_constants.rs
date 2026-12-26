// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_constants.h` and `.cc`.
//!
//! Constants specific to the Autofill component.

use chromium_base::time::{Time, TimeDelta};
use components_autofill_s1::autofill_clock::AutofillClock;

/// The origin of a CreditCard created or modified in the settings page.
pub const K_SETTINGS_ORIGIN: &str = "Chrome settings";

/// The maximum number of `FieldLogEvent` objects that we store per field. We
/// assume that fields that would have more than this number of events are not
/// interesting for Autofill's purpose.
pub const K_MAX_LOG_EVENTS_PER_FIELD: usize = 250;

/// The maximum number of Addresses and CreditCards considered while trying to
/// determine the possible field types of AutofillField's by looking at the
/// submitted value.
pub const K_MAX_DATA_CONSIDERED_FOR_POSSIBLE_TYPES: usize = 10;

/// The maximum number of Autofill fill operations that Autofill is allowed to
/// store in history so that they can be undone later.
pub const K_MAX_STORABLE_FIELD_FILL_HISTORY: usize = 400;

/// The number of fields required by Autofill to execute its heuristic and
/// crowd-sourcing query/upload routines.
pub const K_MIN_REQUIRED_FIELDS_FOR_HEURISTICS: usize = 3;
/// See [`K_MIN_REQUIRED_FIELDS_FOR_HEURISTICS`].
pub const K_MIN_REQUIRED_FIELDS_FOR_QUERY: usize = 1;
/// See [`K_MIN_REQUIRED_FIELDS_FOR_HEURISTICS`].
pub const K_MIN_REQUIRED_FIELDS_FOR_UPLOAD: usize = 1;

/// Set a conservative upper bound on the number of forms we are willing to
/// cache, simply to prevent unbounded memory consumption.
pub const K_AUTOFILL_MANAGER_MAX_FORM_CACHE_SIZE: usize = 100;

/// The maximum number of form fields we are willing to extract, due to
/// computational costs. Several examples of forms with lots of fields that are
/// not relevant to Autofill: (1) the Netflix queue; (2) the Amazon wishlist;
/// (3) router configuration pages; and (4) other configuration pages, e.g. for
/// Google code project settings.
/// Copied to components/autofill/ios/form_util/resources/fill.ts.
pub const K_MAX_EXTRACTABLE_FIELDS: usize = 200;

/// The maximum number of form fields we are willing to extract, due to
/// computational costs.
pub const K_MAX_EXTRACTABLE_CHILD_FRAMES: usize = 20;

/// The maximum string length supported by Autofill. In particular, this is used
/// for the length of field values.
///
/// Truncating strings is to prevent a malicious site from DOS'ing the browser
/// (crbug.com/49332).
///
/// This limit prevents sending overly large strings via IPC to the browser
/// process.
///
/// This is `unsigned` because blink::WebFormControlElement uses `unsigned` for
/// selection indices, not `size_t`.
pub const K_MAX_STRING_LENGTH: u32 = 1024;

/// The maximum string length of selected text in contenteditables, textareas,
/// and text-mode inputs.
pub const K_MAX_SELECTED_TEXT_LENGTH: usize = 50 * K_MAX_STRING_LENGTH as usize;

/// The maximum list size supported by Autofill.
///
/// Allow enough space for all countries (roughly 300 distinct values) and all
/// timezones (roughly 400 distinct values), plus some extra wiggle room.
/// This limit prevents sending overly large strings via IPC to the browser
/// process.
pub const K_MAX_LIST_SIZE: usize = 512;

/// The maximum number of signing algorithms that a page can list in its
/// `Email-Verification-Accepted-Alg-Values` `<meta>` tag. Each one is at most
/// `K_MAX_STRING_LENGTH` long.
///
/// This limit prevents sending overly large lists via IPC to the browser
/// process.
pub const K_MAX_EMAIL_VERIFICATION_ACCEPTED_ALGS: usize = 64;

/// The maximum number of allowed calls to CreditCard::GetMatchingTypes() and
/// AutofillProfile::GetMatchingTypeAndValidities().
///
/// If #fields * (#profiles + #credit-cards) exceeds this number, type matching
/// and voting is omitted.
///
/// The rationale is that for a form with |K_MAX_EXTRACTABLE_FIELDS| = 200 fields,
/// this still allows for 25 profiles plus credit cards.
pub const K_MAX_TYPE_MATCHING_CALLS: usize = 5000;

/// The minimum number of fields in a form that contains only password fields to
/// upload the form to and request predictions from the Autofill servers.
pub const K_REQUIRED_FIELDS_FOR_FORMS_WITH_ONLY_PASSWORD_FIELDS: usize = 2;

/// Automatic refills, which may happen after DOM changes, have a tigther timeout
/// than programmatic refills, which can be triggered by JavaScript.
pub const K_LIMIT_BEFORE_AUTOMATIC_REFILL: TimeDelta = TimeDelta::from_secs(1);
/// See [`K_LIMIT_BEFORE_AUTOMATIC_REFILL`].
pub const K_LIMIT_BEFORE_PROGRAMMATIC_REFILL: TimeDelta = TimeDelta::from_secs(3);

/// The time the renderer waits for a response from the browser to a
/// RequestRefill() message.
pub const K_REQUEST_REFILL_TIMEOUT: TimeDelta = TimeDelta::from_millis(500);

/// Constants for the soft deletion of Autofill data.
pub const K_DISUSED_DATA_MODEL_TIME_DELTA: TimeDelta = TimeDelta::from_days(180);
/// Constants for the hard deletion of Autofill data.
pub const K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA: TimeDelta = TimeDelta::from_days(395);

/// Defines for how long recently submitted profile fragments are retained in
/// memory for multi-step imports.
pub const K_MULTI_STEP_IMPORT_TTL: TimeDelta = TimeDelta::from_minutes(5);

/// Returns whether the entry with the given `use_date` is deletable, that is
/// whether it has not been used for a long time.
pub fn is_autofill_entry_with_use_date_deletable(use_date: Time) -> bool {
    use_date < AutofillClock::now() - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA
}

/// The period after which autocomplete entries should be cleaned-up in days.
/// Equivalent to roughly 14 months.
pub const K_AUTOCOMPLETE_RETENTION_POLICY_PERIOD: TimeDelta = TimeDelta::from_days(14 * 31);

/// Limits the number of times the value of a specific type can be filled into a
/// form.
///
/// Credit card numbers are sometimes distributed between up to 19 individual
/// fields. Therefore, credit cards need a higher limit.
///
/// State fields are effectively unlimited because there are sometimes hidden
/// fields select boxes, each with a list of states for one specific countries,
/// which are displayed only upon country selection.
pub const K_TYPE_VALUE_FORM_FILLING_LIMIT: usize = 9;
/// See [`K_TYPE_VALUE_FORM_FILLING_LIMIT`].
pub const K_CREDIT_CARD_TYPE_VALUE_FORM_FILLING_LIMIT: usize = 19;
/// See [`K_TYPE_VALUE_FORM_FILLING_LIMIT`].
pub const K_STATE_TYPE_VALUE_FORM_FILLING_LIMIT: usize = 1000;

/// Limits the number of profiles from the list of matching profiles for
/// suggestions that Autofill will keep after deduplication. Remaining profiles
/// will be dropped.
pub const K_MAX_DEDUPLICATED_PROFILES_FOR_SUGGESTION: usize = 10;

/// Limits the number of profiles used to generate suggestions when triggering
/// Autofill via manual fallback. When using manual fallback, filters such as
/// prefix matching and the last time a profile was used used are not applied.
pub const K_MAX_DISPLAYED_ADDRESS_SUGGESTIONS: usize = 10;

/// Limits the number of profiles from the list of stored profiles that Autofill
/// will keep after prefix matching with a field's contents to show as
/// suggestions. Remaining profiles will be dropped.
pub const K_MAX_PREFIX_MATCHED_PROFILES_FOR_SUGGESTION: usize = 50;

/// Maximum limit on the number of the options of the select field for
/// determining the field to be of |PHONE_HOME_COUNTRY_CODE| type.
/// Currently, there are approximately 250 countries that have been assigned a
/// phone country code, therefore, 275 is taken as the upper bound.
pub const K_MAX_SELECT_OPTIONS_FOR_COUNTRY_CODE: usize = 275;

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn use_date_deletable_uses_the_autofill_clock() {
        let clock = chromium_base::time::TestClock::default();
        clock.set_now(Time::UNIX_EPOCH + TimeDelta::from_days(1000));
        let previous = AutofillClock::set_test_clock_for_test(Some(Rc::new(clock.clone())));
        let now = AutofillClock::now();
        let old = now - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA - TimeDelta::from_secs(1);
        let recent = now - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA + TimeDelta::from_secs(1);
        assert!(is_autofill_entry_with_use_date_deletable(old));
        assert!(!is_autofill_entry_with_use_date_deletable(recent));
        AutofillClock::set_test_clock_for_test(previous);
    }

    #[test]
    fn settings_origin_is_the_chrome_settings_label() {
        assert_eq!(K_SETTINGS_ORIGIN, "Chrome settings");
    }

    #[test]
    fn derived_constants_have_the_expected_values() {
        assert_eq!(K_MAX_SELECTED_TEXT_LENGTH, 51_200);
        assert_eq!(
            K_AUTOCOMPLETE_RETENTION_POLICY_PERIOD,
            TimeDelta::from_days(434)
        );
        assert_eq!(K_LIMIT_BEFORE_PROGRAMMATIC_REFILL, TimeDelta::from_secs(3));
        assert_eq!(K_REQUEST_REFILL_TIMEOUT.in_millis(), 500);
    }
}
