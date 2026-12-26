// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `FormGroup` methods of `CreditCard`: the typed getters and setters, the
//! matching of text to card fields, and the expiration setters.
//!
//! `FormGroup` itself is a C++ base class that is not ported in a crate. Its
//! methods that `CreditCard` uses are here: the non-virtual methods are ported as
//! they are in `form_group.cc`, and the base `GetMatchingTypes` is the
//! [`CreditCardDeps::form_group_get_matching_types`] method.

use autofill_core_browser_data_model_addresses_3::verification_status::VerificationStatus;
use components_autofill_s2::data_model_util::{
    get_expiration_month, get_expiration_year, parse_expiration_date, parse_month_from_string,
    parse_year_from_string,
};
use components_autofill_s4::field_types::{
    group_type_of_field_type, FieldType, FieldTypeGroup, FieldTypeGroupSet, FieldTypeSet,
};
use components_autofill_s5::credit_card_number_validation::{
    is_valid_credit_card_number, strip_separators_and_normalize_digits,
};

use crate::credit_card::{
    from_u16, get_last_four_digits, string_to_int_output, to_u16, CreditCard, CreditCardDeps,
};

impl CreditCard {
    /// `FormGroup::GetSupportedTypes()`: the types that `GetInfo` and
    /// `GetRawInfo` cover for a credit card.
    pub fn get_supported_types() -> FieldTypeSet {
        FieldTypeSet::from_values([
            FieldType::CREDIT_CARD_NAME_FULL,
            FieldType::CREDIT_CARD_NAME_FIRST,
            FieldType::CREDIT_CARD_NAME_LAST,
            FieldType::CREDIT_CARD_NUMBER,
            FieldType::CREDIT_CARD_TYPE,
            FieldType::CREDIT_CARD_EXP_MONTH,
            FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR,
            FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
            FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
            FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR,
        ])
    }

    /// `IsSettableType(type)`: the types that the setters accept. Unlike the
    /// supported types, these include the CVCs, and exclude `CREDIT_CARD_TYPE`.
    pub fn is_settable_type(field_type: FieldType) -> bool {
        matches!(
            field_type,
            FieldType::CREDIT_CARD_NAME_FULL
                | FieldType::CREDIT_CARD_NAME_FIRST
                | FieldType::CREDIT_CARD_NAME_LAST
                | FieldType::CREDIT_CARD_NUMBER
                | FieldType::CREDIT_CARD_EXP_MONTH
                | FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR
                | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR
                | FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
                | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR
                | FieldType::CREDIT_CARD_VERIFICATION_CODE
                | FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE
        )
    }

    /// `GetRawInfo(type)`: the stored value of `type`, without canonicalization.
    /// Returns an empty string for a type that a credit card does not have.
    pub fn get_raw_info(&self, deps: &dyn CreditCardDeps, field_type: FieldType) -> String {
        match field_type {
            FieldType::CREDIT_CARD_NAME_FULL => self.name_on_card().to_string(),
            FieldType::CREDIT_CARD_NAME_FIRST => {
                let (first, _) = self.temp_names();
                if !first.is_empty() {
                    return first.to_string();
                }
                deps.split_name(self.name_on_card()).given
            }
            FieldType::CREDIT_CARD_NAME_LAST => {
                let (_, last) = self.temp_names();
                if !last.is_empty() {
                    return last.to_string();
                }
                deps.split_name(self.name_on_card()).family
            }
            FieldType::CREDIT_CARD_EXP_MONTH => self.expiration_2digit_month_as_string(),
            FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR => self.expiration_2digit_year_as_string(),
            FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR => self.expiration_4digit_year_as_string(),
            FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR => {
                let month = self.expiration_2digit_month_as_string();
                let year = self.expiration_2digit_year_as_string();
                if !month.is_empty() && !year.is_empty() {
                    format!("{month}/{year}")
                } else {
                    String::new()
                }
            }
            FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR => {
                let month = self.expiration_2digit_month_as_string();
                let year = self.expiration_4digit_year_as_string();
                if !month.is_empty() && !year.is_empty() {
                    format!("{month}/{year}")
                } else {
                    String::new()
                }
            }
            FieldType::CREDIT_CARD_TYPE => self.network_for_fill(deps),
            FieldType::CREDIT_CARD_NUMBER => self.number().to_string(),
            FieldType::CREDIT_CARD_VERIFICATION_CODE
            | FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE => self.cvc().to_string(),
            // ComputeDataPresentForArray will hit this repeatedly.
            _ => String::new(),
        }
    }

    /// `SetRawInfoWithVerificationStatus(type, value, status)`: stores `value`
    /// for `type`, without canonicalization. The verification status is not
    /// kept, as in C++.
    ///
    /// # Panics
    ///
    /// Panics for a type that a credit card does not set, as the C++
    /// `NOTREACHED` does. Also panics in a debug build if `type` is not in the
    /// credit card or standalone CVC groups.
    pub fn set_raw_info_with_verification_status(
        &mut self,
        deps: &dyn CreditCardDeps,
        field_type: FieldType,
        value: &str,
        _status: VerificationStatus,
    ) {
        debug_assert!(FieldTypeGroupSet::from_values([
            FieldTypeGroup::CreditCard,
            FieldTypeGroup::StandaloneCvcField,
        ])
        .contains(group_type_of_field_type(field_type)));
        match field_type {
            FieldType::CREDIT_CARD_NAME_FULL => {
                self.set_name_on_card(value);
                self.clear_temp_names();
            }
            FieldType::CREDIT_CARD_NAME_FIRST => {
                self.set_temp_first_name(value);
                if !self.temp_names().1.is_empty() {
                    self.set_name_on_card_from_separate_parts();
                }
            }
            FieldType::CREDIT_CARD_NAME_LAST => {
                self.set_temp_last_name(value);
                if !self.temp_names().0.is_empty() {
                    self.set_name_on_card_from_separate_parts();
                }
            }
            FieldType::CREDIT_CARD_EXP_MONTH => {
                self.set_expiration_month_from_string(deps, value, None);
            }
            FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR => {
                self.set_expiration_year_from_string(value);
            }
            FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
            | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR => {
                self.set_expiration_date_from_string(value);
            }
            // This is a read-only attribute, determined by the credit card
            // number.
            FieldType::CREDIT_CARD_TYPE => {}
            FieldType::CREDIT_CARD_NUMBER => {
                // Don't change the real value if the input is an obfuscated
                // string.
                if value.chars().next().is_some_and(|c| c != '*') {
                    self.set_number(deps, value);
                }
            }
            FieldType::CREDIT_CARD_VERIFICATION_CODE
            | FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE => {
                self.set_cvc(value);
            }
            _ => panic!("NOTREACHED: attempting to set unknown info-type {field_type:?}"),
        }
    }

    /// `SetRawInfo(type, value)`: as [`CreditCard::set_raw_info_with_verification_status`]
    /// with `VerificationStatus::kNoStatus`.
    pub fn set_raw_info(&mut self, deps: &dyn CreditCardDeps, field_type: FieldType, value: &str) {
        self.set_raw_info_with_verification_status(
            deps,
            field_type,
            value,
            VerificationStatus::NoStatus,
        );
    }

    /// `HasRawInfo(type)`: whether the raw value of `type` is not empty.
    pub fn has_raw_info(&self, deps: &dyn CreditCardDeps, field_type: FieldType) -> bool {
        !self.get_raw_info(deps, field_type).is_empty()
    }

    /// `GetInfo(type, app_locale)`: the value to fill for `type`. For the number,
    /// a masked card gives its network and last four digits, and a full card gives
    /// the number without separators.
    pub fn get_info(
        &self,
        deps: &dyn CreditCardDeps,
        field_type: FieldType,
        _app_locale: Option<&str>,
    ) -> String {
        if field_type == FieldType::CREDIT_CARD_NUMBER {
            // Web pages should never actually be filled by a masked server card,
            // but this function is used at the preview stage.
            if self.record_type() == crate::credit_card::RecordType::MaskedServerCard {
                return self.network_and_last_four_digits(deps, 4);
            }
            return from_u16(&strip_separators_and_normalize_digits(
                deps,
                &to_u16(self.number()),
            ));
        }
        self.get_raw_info(deps, field_type)
    }

    /// `SetInfo(type, value, app_locale)`: as
    /// [`CreditCard::set_info_with_verification_status`] with `kNoStatus`.
    pub fn set_info(
        &mut self,
        deps: &dyn CreditCardDeps,
        field_type: FieldType,
        value: &str,
        app_locale: Option<&str>,
    ) -> bool {
        self.set_info_with_verification_status(
            deps,
            field_type,
            value,
            app_locale,
            VerificationStatus::NoStatus,
        )
    }

    /// `SetInfoWithVerificationStatus(type, value, app_locale, status)`: the
    /// month is parsed in `app_locale`, and the number is stripped of its
    /// separators first. Returns whether the value was accepted.
    pub fn set_info_with_verification_status(
        &mut self,
        deps: &dyn CreditCardDeps,
        field_type: FieldType,
        value: &str,
        app_locale: Option<&str>,
        status: VerificationStatus,
    ) -> bool {
        if field_type == FieldType::CREDIT_CARD_EXP_MONTH {
            return self.set_expiration_month_from_string(deps, value, app_locale);
        }
        if field_type == FieldType::CREDIT_CARD_NUMBER {
            let stripped = from_u16(&strip_separators_and_normalize_digits(deps, &to_u16(value)));
            self.set_raw_info_with_verification_status(deps, field_type, &stripped, status);
        } else {
            self.set_raw_info_with_verification_status(deps, field_type, value, status);
        }
        true
    }

    /// `GetVerificationStatus(type)`: a credit card has no verification status.
    pub fn get_verification_status(&self, _field_type: FieldType) -> VerificationStatus {
        VerificationStatus::NoStatus
    }

    /// `FormGroup::GetNonEmptyTypes(app_locale, non_empty_types)`: adds the
    /// supported types whose `GetInfo` is not empty.
    pub fn get_non_empty_types(
        &self,
        deps: &dyn CreditCardDeps,
        app_locale: Option<&str>,
        non_empty_types: &mut FieldTypeSet,
    ) {
        for field_type in Self::get_supported_types().iter() {
            if !self.get_info(deps, field_type, app_locale).is_empty() {
                let _ = non_empty_types.insert(field_type);
            }
        }
    }

    /// `GetMatchingTypes(text, app_locale, matching_types)`: the base class
    /// matches are added first. Then the number matches when `text` is a valid
    /// number and equals the card number (or its last four digits, for a masked
    /// card). The expiration month matches when `text` parses to it.
    pub fn get_matching_types(
        &self,
        deps: &dyn CreditCardDeps,
        text: &str,
        app_locale: Option<&str>,
        matching_types: &mut FieldTypeSet,
    ) {
        deps.form_group_get_matching_types(text, app_locale, matching_types);

        let card_number = self.get_info(deps, FieldType::CREDIT_CARD_NUMBER, app_locale);
        if !card_number.is_empty() && is_valid_credit_card_number(deps, &to_u16(text)) {
            // Only the last four digits are known for masked cards, so match
            // against those.
            let numbers_match = if self.record_type()
                == crate::credit_card::RecordType::MaskedServerCard
            {
                get_last_four_digits(deps, text) == self.last_four_digits(deps)
            } else {
                from_u16(&strip_separators_and_normalize_digits(deps, &to_u16(text))) == card_number
            };
            if numbers_match {
                let _ = matching_types.insert(FieldType::CREDIT_CARD_NUMBER);
            }
        }

        if let Some(parsed_month) = parse_month_from_string(deps, text, app_locale) {
            if parsed_month == self.expiration_month() {
                let _ = matching_types.insert(FieldType::CREDIT_CARD_EXP_MONTH);
            }
        }
    }

    /// `IsEmpty(app_locale)`: whether no supported type has a value.
    pub fn is_empty(&self, deps: &dyn CreditCardDeps, app_locale: Option<&str>) -> bool {
        let mut types = FieldTypeSet::default();
        self.get_non_empty_types(deps, app_locale, &mut types);
        types.empty()
    }

    /// `HasInfo(type)`: whether the value of `type` is not empty. The locale is
    /// only a placeholder, as the C++ code uses `en-US`.
    pub fn has_info(&self, deps: &dyn CreditCardDeps, field_type: FieldType) -> bool {
        !self.get_info(deps, field_type, Some("en-US")).is_empty()
    }

    /// `SetInfoForMonthInputType(value)`: the HTML5 month input type gives
    /// `yyyy-mm`. Anything else is ignored.
    pub fn set_info_for_month_input_type(&mut self, value: &str) {
        // The C++ regex `^[0-9]{4}-[0-9]{1,2}$`, checked by hand.
        let Some((year_text, month_text)) = value.split_once('-') else {
            return;
        };
        let is_digits = |text: &str, min: usize, max: usize| {
            (min..=max).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
        };
        if !is_digits(year_text, 4, 4) || !is_digits(month_text, 1, 2) {
            return;
        }
        // The C++ `StringToInt` calls cannot fail for these digits.
        if let (Ok(year), Ok(month)) = (year_text.parse::<i32>(), month_text.parse::<i32>()) {
            self.set_expiration_year_raw_checked(year);
            self.set_expiration_month_checked(month);
        }
    }

    /// `SetExpirationMonth(expiration_month)`: stores the month when it is in
    /// range or zero. Otherwise the value is unchanged.
    pub fn set_expiration_month(&mut self, expiration_month: i32) {
        self.set_expiration_month_checked(expiration_month);
    }

    /// `SetExpirationYear(expiration_year)`: stores the year when it is valid,
    /// as [`CreditCard::set_expiration_month`].
    pub fn set_expiration_year(&mut self, expiration_year: i32) {
        self.set_expiration_year_raw_checked(expiration_year);
    }

    fn set_expiration_month_checked(&mut self, expiration_month: i32) {
        if let Some(parsed_month) = get_expiration_month(expiration_month) {
            self.set_expiration_month_raw(parsed_month);
        }
    }

    fn set_expiration_year_raw_checked(&mut self, expiration_year: i32) {
        if let Some(parsed_year) = get_expiration_year(expiration_year) {
            self.set_expiration_year_raw(parsed_year);
        }
    }

    /// `SetExpirationMonthFromString(text, app_locale)`: parses the month in
    /// `app_locale`. Returns whether it was recognized.
    pub fn set_expiration_month_from_string(
        &mut self,
        deps: &dyn CreditCardDeps,
        text: &str,
        app_locale: Option<&str>,
    ) -> bool {
        if let Some(parsed_month) = parse_month_from_string(deps, text, app_locale) {
            self.set_expiration_month_raw(parsed_month);
            return true;
        }
        false
    }

    /// `SetExpirationYearFromString(text)`: parses a two or four digit year.
    /// Returns whether it was recognized.
    pub fn set_expiration_year_from_string(&mut self, text: &str) -> bool {
        if let Some(parsed_year) = parse_year_from_string(text) {
            self.set_expiration_year_raw(parsed_year);
            return true;
        }
        false
    }

    /// `SetExpirationDateFromString(text)`: sets the month and the year from
    /// `mmyy`, `mmyyyy`, `mm-yyyy` and similar. Nothing changes if the text does
    /// not parse.
    pub fn set_expiration_date_from_string(&mut self, text: &str) {
        let mut month = String::new();
        let mut year = String::new();
        if !parse_expiration_date(text, Some(&mut month), Some(&mut year)) {
            return;
        }
        // The C++ `StringToInt` calls are checked with DCHECK only. The output of
        // `StringToInt` is used even when the parse fails, as the C++ code does in
        // builds where the DCHECK is off. A month such as "1 " gives 1.
        self.set_expiration_month(string_to_int_output(&month));
        self.set_expiration_year(string_to_int_output(&year));
    }
}
