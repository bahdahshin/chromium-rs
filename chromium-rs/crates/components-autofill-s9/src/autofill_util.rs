// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_util.{h,cc}`.
//!
//! The C++ reads the global command line, the global `FeatureList` and the ICU
//! library. Here they are parameters: a [`CommandLine`], a [`FeatureList`], a
//! [`TextServices`] and a [`RegexEngine`].

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    AutofillSuggestionTriggerSource, FocusedFieldType, FormControlType, SubmissionIndicatorEvent,
    SubmissionSource,
};
use components_autofill_s1::autofill_features as features;
use components_autofill_s1::autofill_regex_constants::AUGMENTED_PHONE_COUNTRY_CODE_PARSING_RE;
use components_autofill_s1::autofill_regexes::RegexEngine;
use components_autofill_s1::matches_regex_static;
use components_autofill_s3::autofill_constants::K_MAX_SELECT_OPTIONS_FOR_COUNTRY_CODE;
use components_autofill_s4::autofill_switches::SHOW_AUTOFILL_SIGNATURES;
use components_autofill_s8::form_data::{ButtonTitleList, FormData};
use components_autofill_s8::form_field_data::{
    field_properties_flags, FormFieldData, SelectOption, U16String,
};
use third_party_api::icu::TextServices;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kLocalGuidSize`: the length of the GUIDs of local autofill data. It is
/// different from the length of server autofill data.
pub const LOCAL_GUID_SIZE: i32 = 36;

/// `IsPasswordRequestManuallyTriggered`: a `base::StrongAlias<bool>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsPasswordRequestManuallyTriggered(pub bool);

/// The whitespace of `WHITESPACE_UNICODE` (`base::kWhitespaceUTF16`).
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `base::TrimString(value, chars, TRIM_ALL)` for a predicate on the code units.
fn trim_all(value: &[u16], is_trimmed: impl Fn(u16) -> bool) -> &[u16] {
    let start = value
        .iter()
        .position(|&c| !is_trimmed(c))
        .unwrap_or(value.len());
    let end = value
        .iter()
        .rposition(|&c| !is_trimmed(c))
        .map_or(start, |last| last + 1);
    value.get(start..end).unwrap_or_default()
}

/// `base::RemoveChars(value, chars)`: the code units that are not in `remove`.
fn remove_chars(value: &[u16], remove: impl Fn(u16) -> bool) -> Vec<u16> {
    value.iter().copied().filter(|&c| !remove(c)).collect()
}

/// `IsShowAutofillSignaturesEnabled()`. The C++ reads
/// `CommandLine::ForCurrentProcess()`, which is `command_line` here.
pub fn is_show_autofill_signatures_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(SHOW_AUTOFILL_SIGNATURES)
}

/// `IsPrefixOfEmailEndingWithAtSign(full_string, prefix)`: true if `full_string`
/// starts with `prefix` and the prefix ends at a token boundary, that is, the
/// next code unit is `@`.
pub fn is_prefix_of_email_ending_with_at_sign(full_string: &[u16], prefix: &[u16]) -> bool {
    full_string.len() > prefix.len()
        && full_string.starts_with(prefix)
        && full_string.get(prefix.len()) == Some(&u16::from(b'@'))
}

/// `FindShortestSubstringMatchInSelect(value, ignore_whitespace, field_options)`:
/// the index of the shortest option of which `value` is a substring, ignoring
/// case and accents. `None` if there is no such option.
pub fn find_shortest_substring_match_in_select(
    value: &[u16],
    ignore_whitespace: bool,
    field_options: &[SelectOption],
    text: &dyn TextServices,
) -> Option<usize> {
    let mut best_match: Option<usize> = None;
    let value_stripped = if ignore_whitespace {
        remove_whitespace(value)
    } else {
        value.to_vec()
    };
    for (i, option) in field_options.iter().enumerate() {
        let option_value = if ignore_whitespace {
            remove_whitespace(&option.value)
        } else {
            option.value.clone()
        };
        let option_text = if ignore_whitespace {
            remove_whitespace(&option.text)
        } else {
            option.text.clone()
        };
        if text
            .string_search_ignoring_case_and_accents(&value_stripped, &option_value)
            .is_some()
            || text
                .string_search_ignoring_case_and_accents(&value_stripped, &option_text)
                .is_some()
        {
            // The C++ compares the unstripped `value` sizes.
            let is_shorter = match best_match {
                None => true,
                Some(best) => field_options
                    .get(best)
                    .is_some_and(|best_option| best_option.value.len() > option.value.len()),
            };
            if is_shorter {
                best_match = Some(i);
            }
        }
    }
    best_match
}

/// `LowercaseAndTokenizeAttributeString(attribute)`: lower-cases `attribute` with
/// ASCII rules, and splits it at ASCII whitespace. Empty tokens are dropped.
pub fn lowercase_and_tokenize_attribute_string(attribute: &[u8]) -> Vec<Vec<u8>> {
    attribute
        .to_ascii_lowercase()
        .split(|byte| matches!(byte, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' '))
        .filter(|token| !token.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// `RemoveWhitespace(value)`: `value` without any whitespace.
pub fn remove_whitespace(value: &[u16]) -> Vec<u16> {
    remove_chars(value, is_unicode_whitespace)
}

/// `SanitizeCreditCardFieldValue(value)`: the credit card field value, trimmed of
/// whitespace and of the invisible right-to-left and left-to-right marks, and
/// without the `-` and `_` separators that some sites put in their fields.
pub fn sanitize_credit_card_field_value(value: &[u16]) -> Vec<u16> {
    const RIGHT_TO_LEFT_MARK: u16 = 0x200F;
    const LEFT_TO_RIGHT_MARK: u16 = 0x200E;
    let trimmed = trim_all(value, is_unicode_whitespace);
    let trimmed = trim_all(trimmed, |c| {
        c == RIGHT_TO_LEFT_MARK || c == LEFT_TO_RIGHT_MARK
    });
    remove_chars(trimmed, |c| c == u16::from(b'-') || c == u16::from(b'_'))
}

/// `SanitizedFieldIsEmpty(value)`: true if `value` has no character other than
/// the formatting characters. Such a value is a formatting string entered by
/// the website, not a value entered by the user.
pub fn sanitized_field_is_empty(value: &[u16]) -> bool {
    const RIGHT_TO_LEFT_MARK: u16 = 0x200F;
    const LEFT_TO_RIGHT_MARK: u16 = 0x200E;
    value.iter().all(|&c| {
        matches!(
            char::from_u32(u32::from(c)),
            Some('-' | '_' | '(' | ')' | '/')
        ) || c == RIGHT_TO_LEFT_MARK
            || c == LEFT_TO_RIGHT_MARK
            || is_unicode_whitespace(c)
    })
}

/// `IsFillable(focused_field_type)`.
pub fn is_fillable(focused_field_type: FocusedFieldType) -> bool {
    match focused_field_type {
        FocusedFieldType::kFillableTextArea
        | FocusedFieldType::kFillableSearchField
        | FocusedFieldType::kFillableNonSearchField
        | FocusedFieldType::kFillableUsernameField
        | FocusedFieldType::kFillablePasswordField
        | FocusedFieldType::kFillableWebauthnTaggedField
        | FocusedFieldType::kContenteditableField => true,
        FocusedFieldType::kUnfillableElement | FocusedFieldType::kUnknown => false,
    }
}

/// `ToSubmissionIndicatorEvent(source)`.
pub fn to_submission_indicator_event(source: SubmissionSource) -> SubmissionIndicatorEvent {
    match source {
        SubmissionSource::NONE => SubmissionIndicatorEvent::NONE,
        SubmissionSource::SAME_DOCUMENT_NAVIGATION => {
            SubmissionIndicatorEvent::SAME_DOCUMENT_NAVIGATION
        }
        SubmissionSource::XHR_SUCCEEDED => SubmissionIndicatorEvent::XHR_SUCCEEDED,
        SubmissionSource::FRAME_DETACHED => SubmissionIndicatorEvent::FRAME_DETACHED,
        SubmissionSource::PROBABLY_FORM_SUBMITTED => {
            SubmissionIndicatorEvent::PROBABLE_FORM_SUBMISSION
        }
        SubmissionSource::FORM_SUBMISSION => SubmissionIndicatorEvent::HTML_FORM_SUBMISSION,
        SubmissionSource::DOM_MUTATION_AFTER_AUTOFILL => {
            SubmissionIndicatorEvent::DOM_MUTATION_AFTER_AUTOFILL
        }
    }
}

/// `GURL::ReplaceComponents` with the given clears. The URL is replaced in its
/// possibly invalid spec, as the C++ does, and an invalid URL gives an empty one.
fn replace_components_clearing(gurl: &GURL, clear_query_and_ref: bool) -> GURL {
    let mut replacements = Replacements::new(
        gurl.possibly_invalid_spec(),
        gurl.parsed_for_possibly_invalid_spec(),
    );
    replacements.clear_username();
    replacements.clear_password();
    if clear_query_and_ref {
        replacements.clear_query();
        replacements.clear_ref();
    }
    gurl.replace_components(&Url::default(), &replacements)
}

/// `StripAuth(gurl)`: `gurl` without the username and password.
pub fn strip_auth(gurl: &GURL) -> GURL {
    replace_components_clearing(gurl, false)
}

/// `StripAuthAndParams(gurl)`: `gurl` without the username, the password, the
/// query and the reference.
pub fn strip_auth_and_params(gurl: &GURL) -> GURL {
    replace_components_clearing(gurl, true)
}

/// `IsPasswordsAutofillManuallyTriggered(trigger_source)`: whether the user
/// triggered password autofill manually through the context menu.
pub fn is_passwords_autofill_manually_triggered(
    trigger_source: AutofillSuggestionTriggerSource,
) -> IsPasswordRequestManuallyTriggered {
    IsPasswordRequestManuallyTriggered(
        trigger_source == AutofillSuggestionTriggerSource::kManualFallbackPasswords,
    )
}

/// `IsPaymentsFieldSwappingEnabled()`.
pub fn is_payments_field_swapping_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&features::AUTOFILL_PAYMENTS_FIELD_SWAPPING)
}

/// `GetButtonTitlesString(titles_list)`: the titles separated by commas.
pub fn get_button_titles_string(titles_list: &ButtonTitleList) -> Vec<u16> {
    let mut joined = Vec::new();
    for (index, (title, _)) in titles_list.iter().enumerate() {
        if index > 0 {
            joined.push(u16::from(b','));
        }
        joined.extend_from_slice(title);
    }
    joined
}

/// `IsFormDataPerfectlyFilled(form)`: true if the user did not have to type into
/// any field that Autofill did not assist with.
pub fn is_form_data_perfectly_filled(form: &FormData) -> bool {
    !form.fields().iter().any(|field: &FormFieldData| {
        (field.properties_mask() & field_properties_flags::USER_TYPED) != 0
            && !field.is_autofilled_according_to_renderer()
    })
}

/// `LikelyAugmentedPhoneCountryCode(field)`: true if `field` is a `<select>`
/// that appears to be a `PHONE_HOME_COUNTRY_CODE` field, by looking at the
/// contents of its options. The options may hold more than the code, as in
/// "Germany (+49)".
pub fn likely_augmented_phone_country_code(
    field: &FormFieldData,
    engine: &dyn RegexEngine,
) -> bool {
    // The limits for the number of options of a select field in between which
    // the field may be a phone country code field.
    const MIN_OPTIONS: usize = 5;
    const MAX_OPTIONS: usize = K_MAX_SELECT_OPTIONS_FOR_COUNTRY_CODE;
    // Minimum percentage of matching options required (details below).
    const MIN_PERCENTAGE: usize = 90;
    // Number of options up to which `MIN_PERCENTAGE` does not apply.
    const THRESHOLD_LOW_RANGE: usize = 10;

    // There are no heuristics for fields that are not <select> elements.
    if field.form_control_type() != FormControlType::kSelectOne {
        return false;
    }

    // Too few or too many options: not a phone country code.
    let option_count = field.options().len();
    if !(MIN_OPTIONS..MAX_OPTIONS).contains(&option_count) {
        return false;
    }

    let matching_options = field
        .options()
        .iter()
        .filter(|option| {
            matches_regex_static!(
                engine,
                &option.text,
                AUGMENTED_PHONE_COUNTRY_CODE_PARSING_RE,
                None
            )
        })
        .count();

    // (1) Low range: all options or all but one option should match.
    if option_count <= THRESHOLD_LOW_RANGE {
        return matching_options + 1 >= option_count;
    }
    // (2) High range: at least `MIN_PERCENTAGE`% of the options should match.
    matching_options * 100 >= option_count * MIN_PERCENTAGE
}

/// `TruncateUtf16View(str, max_length)`: `str` cut to `max_length` code units.
/// With `kBetterValidationForStringsFromRenderer` the cut does not split a
/// surrogate pair.
fn truncate_utf16_view<'a>(
    str: &'a [u16],
    max_length: usize,
    feature_list: &FeatureList,
) -> &'a [u16] {
    if feature_list.is_enabled(&features::BETTER_VALIDATION_FOR_STRINGS_FROM_RENDERER) {
        truncate_utf16_to_code_unit_size(str, max_length)
    } else {
        str.get(..max_length).unwrap_or(str)
    }
}

/// `base::i18n::TruncateUTF16ToCodeUnitSize(str, max_code_units)`: moves the
/// cut back in front of a lead surrogate whose trail surrogate would be cut.
fn truncate_utf16_to_code_unit_size(str: &[u16], max_code_units: usize) -> &[u16] {
    if str.len() <= max_code_units {
        return str;
    }
    let mut end = max_code_units;
    let is_trail = |c: Option<&u16>| c.is_some_and(|c| (0xDC00..=0xDFFF).contains(c));
    let is_lead = |c: Option<&u16>| c.is_some_and(|c| (0xD800..=0xDBFF).contains(c));
    if end > 0 && is_trail(str.get(end)) && is_lead(str.get(end - 1)) {
        end -= 1;
    }
    str.get(..end).unwrap_or_default()
}

/// `SafeUtf16Substring(str, max_length)` for a string that is only borrowed.
pub fn safe_utf16_substring(
    str: &[u16],
    max_length: usize,
    feature_list: &FeatureList,
) -> U16String {
    truncate_utf16_view(str, max_length, feature_list).to_vec()
}

/// `SafeUtf16Substring(std::u16string&& str, max_length)`: `str` truncated in
/// place, and returned.
pub fn safe_utf16_substring_owned(
    mut str: U16String,
    max_length: usize,
    feature_list: &FeatureList,
) -> U16String {
    let new_len = truncate_utf16_view(&str, max_length, feature_list).len();
    str.truncate(new_len);
    str
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s8::form_field_data::SelectOption;
    use third_party_api::icu::WordSegment;

    /// A test double of ICU's search, which folds ASCII case and the accents of
    /// the test strings. It is not ICU.
    struct FoldingText;

    fn fold(c: u16) -> u16 {
        let folded = match char::from_u32(u32::from(c)) {
            Some('É' | 'é') => 'e',
            Some('À' | 'à') => 'a',
            Some(other) => other.to_ascii_lowercase(),
            None => '\u{fffd}',
        };
        u16::try_from(u32::from(folded)).unwrap_or(0)
    }

    impl TextServices for FoldingText {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            text.iter().map(|&c| fold(c)).collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            find_this: &[u16],
            in_this: &[u16],
        ) -> Option<(usize, usize)> {
            let needle = self.to_lower(find_this);
            let hay = self.to_lower(in_this);
            if needle.is_empty() {
                return Some((0, 0));
            }
            hay.windows(needle.len())
                .position(|window| window == needle.as_slice())
                .map(|index| (index, needle.len()))
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn option(text: &str) -> SelectOption {
        SelectOption {
            value: utf16(text),
            text: utf16(text),
        }
    }

    #[test]
    fn prefix_ending_on_token_boundary() {
        let cases = [
            ("ab@cd.b", "a", false),
            ("ab@cd.b", "b", false),
            ("ab@cd.b", "Ab", false),
            ("ab@cd.b", "cd", false),
            ("ab@cd.b", "d", false),
            ("ab@cd.b", "b@", false),
            ("ab@cd.b", "cd.b", false),
            ("ab@cd.b", "b@cd", false),
            ("ab@cd.b", "ab@c", false),
            ("ba.a.ab", "a.a", false),
            ("", "ab", false),
            ("ab@c", "ab@", false),
            ("ab@cd@g", "ab", true),
            ("ab@cd@g", "ab@cd", true),
            ("abc", "abc", false),
            ("ab", "", false),
            ("ab@cd.b", "ab", true),
        ];
        for (suggestion, contents, expected) in cases {
            assert_eq!(
                is_prefix_of_email_ending_with_at_sign(&utf16(suggestion), &utf16(contents)),
                expected,
                "suggestion = {suggestion}, contents = {contents}"
            );
        }
    }

    #[test]
    fn lowercase_and_tokenize_attribute_string_cases() {
        let cases: [(&str, Vec<&str>); 8] = [
            ("foo bar baz", vec!["foo", "bar", "baz"]),
            (" foo bar baz ", vec!["foo", "bar", "baz"]),
            ("foo\tbar baz ", vec!["foo", "bar", "baz"]),
            ("foo\nbar baz ", vec!["foo", "bar", "baz"]),
            ("FOO BAR BAZ", vec!["foo", "bar", "baz"]),
            ("foO baR bAz", vec!["foo", "bar", "baz"]),
            ("  \t\t\n\n   ", vec![]),
            ("foO    baR bAz", vec!["foo", "bar", "baz"]),
        ];
        for (attribute, tokens) in cases {
            let expected: Vec<Vec<u8>> = tokens.iter().map(|t| t.as_bytes().to_vec()).collect();
            assert_eq!(
                lowercase_and_tokenize_attribute_string(attribute.as_bytes()),
                expected,
                "attribute = {attribute:?}"
            );
        }
    }

    #[test]
    fn sanitize_credit_card_field_value_test() {
        assert_eq!(
            sanitize_credit_card_field_value(&utf16(" 123-123-1111 ")),
            utf16("1231231111")
        );
    }

    #[test]
    fn sanitized_field_is_empty_cases() {
        assert!(sanitized_field_is_empty(&utf16("____-____")));
        assert!(sanitized_field_is_empty(&utf16("(___)-___-____")));
        assert!(sanitized_field_is_empty(&[]));
        assert!(!sanitized_field_is_empty(&utf16("_1_")));
    }

    #[test]
    fn find_shortest_substring_match_in_select_cases() {
        let options = [option("États-Unis"), option("Canada")];
        let text = FoldingText;
        // Exact match.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("Canada"), false, &options, &text),
            Some(1)
        );
        // Case-insensitive.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("CANADA"), false, &options, &text),
            Some(1)
        );
        // Proper substring.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("États"), false, &options, &text),
            Some(0)
        );
        // Accent-insensitive.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("Etats-Unis"), false, &options, &text),
            Some(0)
        );
        // Whitespace-insensitive.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("Ca na da"), true, &options, &text),
            Some(1)
        );
        // No match, whitespace-sensitive.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("Ca Na Da"), false, &options, &text),
            None
        );
        // No match, not present.
        assert_eq!(
            find_shortest_substring_match_in_select(&utf16("Canadia"), true, &options, &text),
            None
        );
    }

    #[test]
    fn safe_substring_cuts_code_units_without_the_feature() {
        let features = FeatureList::default();
        let text = utf16("abcdef");
        assert_eq!(safe_utf16_substring(&text, 3, &features), utf16("abc"));
        assert_eq!(safe_utf16_substring(&text, 10, &features), text);
        assert_eq!(
            safe_utf16_substring_owned(text.clone(), 2, &features),
            utf16("ab")
        );
    }

    #[test]
    fn truncate_keeps_surrogate_pairs_with_the_feature() {
        let mut features = FeatureList::default();
        features.set_enabled(&features::BETTER_VALIDATION_FOR_STRINGS_FROM_RENDERER, true);
        // U+1F600 is the surrogate pair D83D DE00.
        let text = utf16("a\u{1F600}b");
        assert_eq!(safe_utf16_substring(&text, 2, &features), utf16("a"));
        assert_eq!(
            safe_utf16_substring(&text, 3, &features),
            utf16("a\u{1F600}")
        );
    }

    #[test]
    fn remove_whitespace_removes_all_unicode_spaces() {
        assert_eq!(remove_whitespace(&utf16(" a\u{3000}b\tc ")), utf16("abc"));
    }

    #[test]
    fn perfectly_filled_form() {
        let mut form = FormData::default();
        let mut field = FormFieldData::default();
        field.set_properties_mask(field_properties_flags::USER_TYPED);
        form.set_fields(vec![field.clone()]);
        assert!(!is_form_data_perfectly_filled(&form));
        field.set_is_autofilled_according_to_renderer(true);
        form.set_fields(vec![field]);
        assert!(is_form_data_perfectly_filled(&form));
    }

    #[test]
    fn strip_auth_and_params_strips_all() {
        let url = url_parse_s1::gurl("https://login:password@example.com/login/?param=value#ref");
        assert_eq!(
            strip_auth_and_params(&url),
            url_parse_s1::gurl("https://example.com/login/")
        );
    }
}
