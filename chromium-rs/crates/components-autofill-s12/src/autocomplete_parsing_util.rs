// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autocomplete_parsing_util.h` and
//! `.cc`.
//!
//! The struct `AutocompleteParsingResult` is in `components-autofill-s8`, with
//! its `ToString()` as `Display`.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    HtmlFieldMode, HtmlFieldType,
};
use components_autofill_s3::html_field_types::html_field_mode_to_string_view;
use components_autofill_s8::autocomplete_parsing_result::AutocompleteParsingResult;
use components_autofill_s9::autofill_util::lowercase_and_tokenize_attribute_string;

/// `kMaxAutocompleteLengthToCheckForWellIntendedUsage`.
const MAX_AUTOCOMPLETE_LENGTH_TO_CHECK_FOR_WELL_INTENDED_USAGE: usize = 70;

/// `kWellIntendedAutocompleteValuesKeywords`.
const WELL_INTENDED_AUTOCOMPLETE_VALUES_KEYWORDS: &[&[u8]] = &[
    b"street",
    b"password",
    b"address",
    b"bday",
    b"cc-",
    b"family",
    b"name",
    b"country",
    b"tel",
    b"phone",
    b"transaction",
    b"code",
    b"zip",
    b"state",
    b"city",
    b"shipping",
    b"billing",
];

/// `kNegativeMatchWellIntendedAutocompleteValuesKeywords`.
const NEGATIVE_MATCH_WELL_INTENDED_AUTOCOMPLETE_VALUES_KEYWORDS: &[&[u8]] = &[
    b"off",
    b"disabled",
    b"nope",
    b"noop",
    b"fake",
    b"false",
    b"new",
];

/// `IsContactTypeHint()`: whether `token` is a type hint for a contact field.
/// "fax" and "pager" are intentionally ignored, as Chrome does not support
/// filling either type of information.
fn is_contact_type_hint(token: &[u8]) -> bool {
    token == b"home" || token == b"work" || token == b"mobile"
}

/// Whether `field_type` is one of the telephone field types, `kTel` to
/// `kTelLocalSuffix`.
fn is_tel_field_type(field_type: HtmlFieldType) -> bool {
    field_type >= HtmlFieldType::kTel && field_type <= HtmlFieldType::kTelLocalSuffix
}

/// `ContactTypeHintMatchesFieldType()`: whether the type hint `token` is
/// appropriate for a field of `field_type`.
fn contact_type_hint_matches_field_type(token: &[u8], field_type: HtmlFieldType) -> bool {
    // The "home" and "work" type hints are only appropriate for email and phone
    // number field types.
    if token == b"home" || token == b"work" {
        return field_type == HtmlFieldType::kEmail || is_tel_field_type(field_type);
    }
    // The "mobile" type hint is only appropriate for phone number field types.
    if token == b"mobile" {
        return is_tel_field_type(field_type);
    }
    false
}

/// `ParseStandardizedAutocompleteAttribute()`: the fields that Chrome Autofill
/// supports from the list at http://is.gd/whatwg_autocomplete.
fn parse_standardized_autocomplete_attribute(value: &[u8]) -> Option<HtmlFieldType> {
    Some(match value {
        b"additional-name" => HtmlFieldType::kAdditionalName,
        b"address-level1" => HtmlFieldType::kAddressLevel1,
        b"address-level2" => HtmlFieldType::kAddressLevel2,
        b"address-level3" => HtmlFieldType::kAddressLevel3,
        b"address-line1" => HtmlFieldType::kAddressLine1,
        b"address-line2" => HtmlFieldType::kAddressLine2,
        b"address-line3" => HtmlFieldType::kAddressLine3,
        b"bday-day" => HtmlFieldType::kBirthdateDay,
        b"bday-month" => HtmlFieldType::kBirthdateMonth,
        b"bday-year" => HtmlFieldType::kBirthdateYear,
        b"cc-csc" => HtmlFieldType::kCreditCardVerificationCode,
        b"cc-exp" => HtmlFieldType::kCreditCardExp,
        b"cc-exp-month" => HtmlFieldType::kCreditCardExpMonth,
        b"cc-exp-year" => HtmlFieldType::kCreditCardExpYear,
        b"cc-family-name" => HtmlFieldType::kCreditCardNameLast,
        b"cc-given-name" => HtmlFieldType::kCreditCardNameFirst,
        b"cc-name" => HtmlFieldType::kCreditCardNameFull,
        b"cc-number" => HtmlFieldType::kCreditCardNumber,
        b"cc-type" => HtmlFieldType::kCreditCardType,
        b"country" => HtmlFieldType::kCountryCode,
        b"country-name" => HtmlFieldType::kCountryName,
        b"email" => HtmlFieldType::kEmail,
        b"family-name" => HtmlFieldType::kFamilyName,
        b"given-name" => HtmlFieldType::kGivenName,
        b"honorific-prefix" => HtmlFieldType::kHonorificPrefix,
        b"name" => HtmlFieldType::kName,
        b"one-time-code" => HtmlFieldType::kOneTimeCode,
        b"organization" => HtmlFieldType::kOrganization,
        b"postal-code" => HtmlFieldType::kPostalCode,
        b"street-address" => HtmlFieldType::kStreetAddress,
        b"tel-area-code" => HtmlFieldType::kTelAreaCode,
        b"tel-country-code" => HtmlFieldType::kTelCountryCode,
        b"tel-extension" => HtmlFieldType::kTelExtension,
        b"tel" => HtmlFieldType::kTel,
        b"tel-local" => HtmlFieldType::kTelLocal,
        b"tel-local-prefix" => HtmlFieldType::kTelLocalPrefix,
        b"tel-local-suffix" => HtmlFieldType::kTelLocalSuffix,
        b"tel-national" => HtmlFieldType::kTelNational,
        b"transaction-amount" => HtmlFieldType::kTransactionAmount,
        b"transaction-currency" => HtmlFieldType::kTransactionCurrency,
        _ => return None,
    })
}

/// `ParseProposedAutocompleteAttribute()`: values that Autofill has proposed
/// for the HTML autocomplete standard, but which are not standardized.
fn parse_proposed_autocomplete_attribute(value: &[u8]) -> Option<HtmlFieldType> {
    Some(match value {
        b"address" => HtmlFieldType::kStreetAddress,
        b"coupon-code" => HtmlFieldType::kMerchantPromoCode,
        // Investigate if this mapping makes sense (crbug.com/40234618).
        b"username" => HtmlFieldType::kEmail,
        _ => return None,
    })
}

/// `ParseNonStandardizedAutocompleteAttribute()`: "reasonable guesses" for
/// values that are not standardized.
fn parse_non_standardized_autocomplete_attribute(value: &[u8]) -> Option<HtmlFieldType> {
    Some(match value {
        b"company" => HtmlFieldType::kOrganization,
        b"first-name" => HtmlFieldType::kGivenName,
        b"gift-code" => HtmlFieldType::kMerchantPromoCode,
        b"iban" => HtmlFieldType::kIban,
        b"locality" => HtmlFieldType::kAddressLevel2,
        b"promo-code" => HtmlFieldType::kMerchantPromoCode,
        b"promotional-code" => HtmlFieldType::kMerchantPromoCode,
        b"promotion-code" => HtmlFieldType::kMerchantPromoCode,
        b"region" => HtmlFieldType::kAddressLevel1,
        b"tel-ext" => HtmlFieldType::kTelExtension,
        _ => return None,
    })
}

/// `FieldTypeFromAutocompleteAttributeValue()`.
///
/// `value` is taken as bytes, because an attribute value comes from the page.
pub fn field_type_from_autocomplete_attribute_value(mut value: Vec<u8>) -> HtmlFieldType {
    if value.is_empty() {
        return HtmlFieldType::kUnspecified;
    }
    // Lenient: '_' is accepted instead of '-' as a separator. E.g. "given_name"
    // is treated like "given-name".
    for byte in value.iter_mut() {
        if *byte == b'_' {
            *byte = b'-';
        }
    }
    // "phone-country" is accepted instead of "tel-country".
    if value.starts_with(b"phone") {
        value.splice(0..5, *b"tel");
    }

    parse_standardized_autocomplete_attribute(&value)
        .or_else(|| parse_proposed_autocomplete_attribute(&value))
        .or_else(|| parse_non_standardized_autocomplete_attribute(&value))
        // `value` cannot be mapped to any HtmlFieldType. Autofill is then
        // effectively disabled for the field.
        .unwrap_or(HtmlFieldType::kUnrecognized)
}

/// `ShouldIgnoreAutocompleteAttribute()`: whether `autocomplete` is "on", "off"
/// or "false". These values are currently ignored by Autofill.
pub fn should_ignore_autocomplete_attribute(autocomplete: &[u8]) -> bool {
    autocomplete == b"on" || autocomplete == b"off" || autocomplete == b"false"
}

/// `AutocompleteParsingResult::ToString()`: the `Display` text of `result`.
pub fn autocomplete_parsing_result_to_string(result: &AutocompleteParsingResult) -> String {
    result.to_string()
}

/// `ParseAutocompleteAttribute()`.
///
/// Returns `None` if the attribute cannot be parsed, which happens if it is
/// empty, if it has more than five tokens, if a type hint does not match the
/// field type, or if `ShouldIgnoreAutocompleteAttribute()` is true.
///
/// The `section` is converted with `String::from_utf8_lossy`, because the
/// struct holds a `String`. A section that is not UTF-8 therefore gets U+FFFD
/// characters, where the C++ keeps the bytes.
pub fn parse_autocomplete_attribute(
    autocomplete_attribute: &[u8],
) -> Option<AutocompleteParsingResult> {
    let mut tokens = lowercase_and_tokenize_attribute_string(autocomplete_attribute);

    // The attribute is overloaded: it can specify a field type hint or whether
    // autocomplete should be enabled at all. The latter is ignored.
    if tokens.is_empty()
        || matches!(tokens.as_slice(), [only] if should_ignore_autocomplete_attribute(only))
    {
        return None;
    }

    let mut result = AutocompleteParsingResult::default();

    // The "webauthn", "webidentity" and "email-verification-token" tokens can
    // appear in any order at the end of the list.
    while let Some(last) = tokens.last() {
        match last.as_slice() {
            b"webauthn" => result.webauthn = true,
            b"webidentity" => result.webidentity = true,
            b"email-verification-token" => result.email_verification_token = true,
            _ => break,
        }
        tokens.pop();
    }
    let Some(field_type_token) = tokens.pop() else {
        return Some(result);
    };

    // (1) The final token must be the field type.
    result.field_type = field_type_from_autocomplete_attribute_value(field_type_token);

    // (2) The preceding token, if any, may be a type hint. It must match the
    // field type; otherwise the entire attribute is invalid.
    if let Some(last) = tokens.last() {
        if is_contact_type_hint(last) {
            if !contact_type_hint_matches_field_type(last, result.field_type) {
                return None;
            }
            // Chrome Autofill ignores these type hints.
            tokens.pop();
        }
    }

    // (3) The preceding token, if any, may be "shipping" or "billing".
    if let Some(last) = tokens.last() {
        for mode in [HtmlFieldMode::kBilling, HtmlFieldMode::kShipping] {
            if last.as_slice() == html_field_mode_to_string_view(mode).as_bytes() {
                result.mode = mode;
                tokens.pop();
                break;
            }
        }
    }

    // (4) The preceding token, if any, may be a named section.
    const SECTION_PREFIX: &[u8] = b"section-";
    if let Some(last) = tokens.last() {
        if let Some(section) = last.strip_prefix(SECTION_PREFIX) {
            result.section = String::from_utf8_lossy(section).into_owned();
            tokens.pop();
        }
    }

    // (5) No other tokens are allowed.
    if !tokens.is_empty() {
        return None;
    }
    Some(result)
}

/// Whether `haystack` contains `needle`, as `std::string_view::find`.
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `IsAutocompleteTypeWrongButWellIntended()`: whether `autocomplete_attribute`
/// is not a recognized type, but was nonetheless found to be well intended, for
/// example "first-name", "last-name" and "password".
pub fn is_autocomplete_type_wrong_but_well_intended(autocomplete_attribute: &[u8]) -> bool {
    if autocomplete_attribute.len() >= MAX_AUTOCOMPLETE_LENGTH_TO_CHECK_FOR_WELL_INTENDED_USAGE {
        return false;
    }
    let mut tokens = lowercase_and_tokenize_attribute_string(autocomplete_attribute);

    if tokens.is_empty()
        || matches!(tokens.as_slice(), [only] if should_ignore_autocomplete_attribute(only))
    {
        return false;
    }

    // Parse the "webauthn" token.
    if matches!(tokens.last(), Some(last) if last.as_slice() == b"webauthn") {
        tokens.pop();
        if tokens.is_empty() {
            return false;
        }
    }

    // Parse the "webidentity" token.
    if matches!(tokens.last(), Some(last) if last.as_slice() == b"webidentity") {
        tokens.pop();
        if tokens.is_empty() {
            return false;
        }
    }

    let Some(field_type_token) = tokens.last() else {
        return false;
    };

    // Autofill does not recognize password inputs, so they are checked here.
    let is_field_type_password = field_type_token.as_slice() == b"new-password"
        || field_type_token.as_slice() == b"current-password";
    if is_field_type_password
        || field_type_from_autocomplete_attribute_value(field_type_token.clone())
            != HtmlFieldType::kUnrecognized
    {
        return false;
    }

    let token_is_wrong_but_has_well_intended_usage_keyword =
        WELL_INTENDED_AUTOCOMPLETE_VALUES_KEYWORDS
            .iter()
            .any(|keyword| contains_bytes(field_type_token, keyword));
    let developer_likely_tried_to_disable_autofill =
        NEGATIVE_MATCH_WELL_INTENDED_AUTOCOMPLETE_VALUES_KEYWORDS
            .iter()
            .any(|keyword| contains_bytes(field_type_token, keyword));
    token_is_wrong_but_has_well_intended_usage_keyword
        && !developer_likely_tried_to_disable_autofill
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected result of a test case, as in the C++ `AutocompleteParsingResult`
    /// initializers.
    fn result(
        section: &str,
        mode: HtmlFieldMode,
        field_type: HtmlFieldType,
    ) -> AutocompleteParsingResult {
        AutocompleteParsingResult {
            section: section.to_string(),
            mode,
            field_type,
            ..Default::default()
        }
    }

    /// Each case is `(autocomplete, expected result)`.
    fn cases() -> Vec<(&'static str, Option<AutocompleteParsingResult>)> {
        use HtmlFieldMode::{kBilling, kNone, kShipping};
        use HtmlFieldType::{
            kCountryCode, kEmail, kName, kTel, kTelLocal, kUnrecognized, kUnspecified,
        };
        let mut webauthn = result("", kNone, kName);
        webauthn.webauthn = true;
        let mut tel_webauthn = result("one", kShipping, kTel);
        tel_webauthn.webauthn = true;
        let mut webauthn_only = result("", kNone, kUnspecified);
        webauthn_only.webauthn = true;
        let mut name_webauthn_webidentity = result("", kNone, kName);
        name_webauthn_webidentity.webauthn = true;
        name_webauthn_webidentity.webidentity = true;
        let mut webauthn_webidentity = result("", kNone, kUnspecified);
        webauthn_webidentity.webauthn = true;
        webauthn_webidentity.webidentity = true;
        let mut webidentity = result("", kNone, kUnspecified);
        webidentity.webidentity = true;
        let mut name_evt = result("", kNone, kName);
        name_evt.email_verification_token = true;
        let mut tel_evt = result("one", kShipping, kTel);
        tel_evt.email_verification_token = true;
        let mut evt_only = result("", kNone, kUnspecified);
        evt_only.email_verification_token = true;
        let mut all_four = result("", kNone, kName);
        all_four.webauthn = true;
        all_four.webidentity = true;
        all_four.email_verification_token = true;

        vec![
            ("name", Some(result("", kNone, kName))),
            ("autofill", Some(result("", kNone, kUnrecognized))),
            ("off", None),
            ("home email", Some(result("", kNone, kEmail))),
            ("work email", Some(result("", kNone, kEmail))),
            ("work cc-number", None),
            ("unrecognized_type_hint email", None),
            ("billing country", Some(result("", kBilling, kCountryCode))),
            (
                "shipping country",
                Some(result("", kShipping, kCountryCode)),
            ),
            (
                "billing unrecognized",
                Some(result("", kBilling, kUnrecognized)),
            ),
            (
                "shipping work tel-local",
                Some(result("", kShipping, kTelLocal)),
            ),
            ("unrecognized_mode country", None),
            ("unrecognized_mode unrecognized", None),
            ("section-one tel", Some(result("one", kNone, kTel))),
            (
                "section-one shipping tel",
                Some(result("one", kShipping, kTel)),
            ),
            (
                "section-one shipping home tel",
                Some(result("one", kShipping, kTel)),
            ),
            ("section- tel", Some(result("", kNone, kTel))),
            ("section tel", None),
            ("no_section tel", None),
            ("no_section work tel", None),
            ("section-random", Some(result("", kNone, kUnrecognized))),
            ("name webauthn", Some(webauthn)),
            ("section-one shipping home tel webauthn", Some(tel_webauthn)),
            ("webauthn", Some(webauthn_only)),
            (
                "name webauthn webidentity",
                Some(name_webauthn_webidentity.clone()),
            ),
            ("name webidentity webauthn", Some(name_webauthn_webidentity)),
            ("webauthn webidentity", Some(webauthn_webidentity)),
            ("webidentity", Some(webidentity)),
            ("name email-verification-token", Some(name_evt)),
            (
                "section-one shipping home tel email-verification-token",
                Some(tel_evt),
            ),
            ("email-verification-token", Some(evt_only)),
            (
                "name webauthn webidentity email-verification-token",
                Some(all_four),
            ),
            ("hello section-one shipping home tel webauthn", None),
        ]
    }

    #[test]
    fn parse_autocomplete_attribute_cases() {
        for (autocomplete, expected) in cases() {
            assert_eq!(
                parse_autocomplete_attribute(autocomplete.as_bytes()),
                expected,
                "autocomplete=\"{autocomplete}\""
            );
        }
    }

    #[test]
    fn is_autocomplete_type_wrong_but_well_intended_false_on_ignored_values() {
        assert!(!is_autocomplete_type_wrong_but_well_intended(b"on"));
        assert!(!is_autocomplete_type_wrong_but_well_intended(b"off"));
        assert!(!is_autocomplete_type_wrong_but_well_intended(b"false"));
    }

    #[test]
    fn is_autocomplete_type_wrong_but_well_intended_false_on_substring_match_with_known_value() {
        assert!(!is_autocomplete_type_wrong_but_well_intended(
            b"new-password"
        ));
        assert!(!is_autocomplete_type_wrong_but_well_intended(
            b"one-time-code"
        ));
    }

    #[test]
    fn is_autocomplete_type_wrong_but_well_intended_true_on_possible_typo() {
        assert!(is_autocomplete_type_wrong_but_well_intended(b"familyname"));
    }

    #[test]
    fn is_autocomplete_type_wrong_but_well_intended_false_on_disable_keyword_found() {
        assert!(!is_autocomplete_type_wrong_but_well_intended(
            b"off-familyname"
        ));
    }
}
