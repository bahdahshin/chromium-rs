// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/html_field_types.h` and `.cc`.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    HtmlFieldMode, HtmlFieldType,
};

/// Returns a string describing `type`.
///
/// The returned string is intentionally kept in the old constant style
/// ("HTML_TYPE_FOO" rather than "kFoo" or "HtmlFieldType::kFoo") because
/// external tools may depend on it.
pub fn field_type_to_string_view(r#type: HtmlFieldType) -> &'static str {
    match r#type {
        HtmlFieldType::kUnspecified => "HTML_TYPE_UNSPECIFIED",
        HtmlFieldType::kName => "HTML_TYPE_NAME",
        HtmlFieldType::kHonorificPrefix => "HTML_TYPE_HONORIFIC_PREFIX",
        HtmlFieldType::kGivenName => "HTML_TYPE_GIVEN_NAME",
        HtmlFieldType::kAdditionalName => "HTML_TYPE_ADDITIONAL_NAME",
        HtmlFieldType::kFamilyName => "HTML_TYPE_FAMILY_NAME",
        HtmlFieldType::kOrganization => "HTML_TYPE_ORGANIZATION",
        HtmlFieldType::kStreetAddress => "HTML_TYPE_STREET_ADDRESS",
        HtmlFieldType::kAddressLine1 => "HTML_TYPE_ADDRESS_LINE1",
        HtmlFieldType::kAddressLine2 => "HTML_TYPE_ADDRESS_LINE2",
        HtmlFieldType::kAddressLine3 => "HTML_TYPE_ADDRESS_LINE3",
        HtmlFieldType::kAddressLevel1 => "HTML_TYPE_ADDRESS_LEVEL1",
        HtmlFieldType::kAddressLevel2 => "HTML_TYPE_ADDRESS_LEVEL2",
        HtmlFieldType::kAddressLevel3 => "HTML_TYPE_ADDRESS_LEVEL3",
        HtmlFieldType::kCountryCode => "HTML_TYPE_COUNTRY_CODE",
        HtmlFieldType::kCountryName => "HTML_TYPE_COUNTRY_NAME",
        HtmlFieldType::kPostalCode => "HTML_TYPE_POSTAL_CODE",
        HtmlFieldType::kCreditCardNameFull => "HTML_TYPE_CREDIT_CARD_NAME_FULL",
        HtmlFieldType::kCreditCardNameFirst => "HTML_TYPE_CREDIT_CARD_NAME_FIRST",
        HtmlFieldType::kCreditCardNameLast => "HTML_TYPE_CREDIT_CARD_NAME_LAST",
        HtmlFieldType::kCreditCardNumber => "HTML_TYPE_CREDIT_CARD_NUMBER",
        HtmlFieldType::kCreditCardExp => "HTML_TYPE_CREDIT_CARD_EXP",
        HtmlFieldType::kCreditCardExpMonth => "HTML_TYPE_CREDIT_CARD_EXP_MONTH",
        HtmlFieldType::kCreditCardExpYear => "HTML_TYPE_CREDIT_CARD_EXP_YEAR",
        HtmlFieldType::kCreditCardVerificationCode => "HTML_TYPE_CREDIT_CARD_VERIFICATION_CODE",
        HtmlFieldType::kCreditCardType => "HTML_TYPE_CREDIT_CARD_TYPE",
        HtmlFieldType::kTel => "HTML_TYPE_TEL",
        HtmlFieldType::kTelCountryCode => "HTML_TYPE_TEL_COUNTRY_CODE",
        HtmlFieldType::kTelNational => "HTML_TYPE_TEL_NATIONAL",
        HtmlFieldType::kTelAreaCode => "HTML_TYPE_TEL_AREA_CODE",
        HtmlFieldType::kTelLocal => "HTML_TYPE_TEL_LOCAL",
        HtmlFieldType::kTelLocalPrefix => "HTML_TYPE_TEL_LOCAL_PREFIX",
        HtmlFieldType::kTelLocalSuffix => "HTML_TYPE_TEL_LOCAL_SUFFIX",
        HtmlFieldType::kTelExtension => "HTML_TYPE_TEL_EXTENSION",
        HtmlFieldType::kEmail => "HTML_TYPE_EMAIL",
        HtmlFieldType::kBirthdateDay => "HTML_TYPE_BIRTHDATE_DAY",
        HtmlFieldType::kBirthdateMonth => "HTML_TYPE_BIRTHDATE_MONTH",
        HtmlFieldType::kBirthdateYear => "HTML_TYPE_BIRTHDATE_YEAR",
        HtmlFieldType::kTransactionAmount => "HTML_TYPE_TRANSACTION_AMOUNT",
        HtmlFieldType::kTransactionCurrency => "HTML_TYPE_TRANSACTION_CURRENCY",
        HtmlFieldType::kAdditionalNameInitial => "HTML_TYPE_ADDITIONAL_NAME_INITIAL",
        HtmlFieldType::kCreditCardExpDate2DigitYear => {
            "HTML_TYPE_CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR"
        }
        HtmlFieldType::kCreditCardExpDate4DigitYear => {
            "HTML_TYPE_CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR"
        }
        HtmlFieldType::kCreditCardExp2DigitYear => "HTML_TYPE_CREDIT_CARD_EXP_2_DIGIT_YEAR",
        HtmlFieldType::kCreditCardExp4DigitYear => "HTML_TYPE_CREDIT_CARD_EXP_4_DIGIT_YEAR",
        HtmlFieldType::kOneTimeCode => "HTML_TYPE_ONE_TIME_CODE",
        HtmlFieldType::kMerchantPromoCode => "HTML_TYPE_MERCHANT_PROMO_CODE",
        HtmlFieldType::kIban => "HTML_TYPE_IBAN",
        HtmlFieldType::kUnrecognized => "HTML_TYPE_UNRECOGNIZED",
    }
}

/// Returns a string describing `type`, see [`field_type_to_string_view`].
pub fn field_type_to_string(r#type: HtmlFieldType) -> String {
    field_type_to_string_view(r#type).to_string()
}

/// Maps `HtmlFieldMode::kBilling` and `HtmlFieldMode::kShipping` to their
/// string view constants, as specified in the autocomplete standard.
pub fn html_field_mode_to_string_view(mode: HtmlFieldMode) -> &'static str {
    match mode {
        HtmlFieldMode::kNone => "",
        HtmlFieldMode::kBilling => "billing",
        HtmlFieldMode::kShipping => "shipping",
    }
}

/// Maps `HtmlFieldMode::kBilling` and `HtmlFieldMode::kShipping` to their
/// string constants, as specified in the autocomplete standard.
pub fn html_field_mode_to_string(mode: HtmlFieldMode) -> String {
    html_field_mode_to_string_view(mode).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_type_names_keep_the_old_constant_style() {
        assert_eq!(
            field_type_to_string_view(HtmlFieldType::kUnspecified),
            "HTML_TYPE_UNSPECIFIED"
        );
        assert_eq!(
            field_type_to_string_view(HtmlFieldType::kIban),
            "HTML_TYPE_IBAN"
        );
        assert_eq!(
            field_type_to_string(HtmlFieldType::kCreditCardExp2DigitYear),
            "HTML_TYPE_CREDIT_CARD_EXP_2_DIGIT_YEAR"
        );
    }

    #[test]
    fn every_type_has_a_distinct_name() {
        let mut names: Vec<&str> = HtmlFieldType::ALL
            .iter()
            .map(|t| field_type_to_string_view(*t))
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(names.iter().all(|n| n.starts_with("HTML_TYPE_")));
    }

    #[test]
    fn field_mode_names() {
        assert_eq!(html_field_mode_to_string_view(HtmlFieldMode::kNone), "");
        assert_eq!(
            html_field_mode_to_string(HtmlFieldMode::kBilling),
            "billing"
        );
        assert_eq!(
            html_field_mode_to_string(HtmlFieldMode::kShipping),
            "shipping"
        );
    }
}
