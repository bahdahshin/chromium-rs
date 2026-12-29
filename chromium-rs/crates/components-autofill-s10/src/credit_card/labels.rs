// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The display functions of `CreditCard`: the labels, the obfuscated numbers,
//! the icons and the expiration strings of `credit_card.cc`.
//!
//! The new FOP display is used, as on Linux and ChromeOS. The Android-only
//! `CardIdentifierStringForManualFilling` is not ported.

use components_autofill_s2::data_model_util::{
    expiration_2digit_month_as_string, expiration_2digit_year_as_string,
    expiration_4digit_year_as_string,
};
use components_autofill_s4::field_types::FieldType;
use components_autofill_s5::credit_card_number_validation::get_formatted_card_number_for_display;

use crate::credit_card::{
    from_u16, get_last_four_digits, get_obfuscated_string_for_card_digits, network_for_display,
    network_for_fill, to_u16, CreditCard, CreditCardDeps, MIDLINE_ELLIPSIS_PLAIN_DOT,
};
use crate::resources::StringId;
use crate::suggestion_icon::Icon;

/// Whether the new FOP display is used. It is on for Linux and ChromeOS, and off
/// for iOS and Android in the C++ code.
pub(crate) fn should_use_new_fop_display() -> bool {
    true
}

impl CreditCard {
    /// `LabelPieces()`: the card preview, in two pieces.
    pub fn label_pieces(&self, deps: &dyn CreditCardDeps) -> (String, String) {
        if self.number().is_empty() {
            // No CC number. If a valid nickname is present, return the nickname
            // only. Otherwise return the cardholder name only.
            if self.has_non_empty_valid_nickname() {
                return (self.nickname().to_string(), String::new());
            }
            return (self.name_on_card().to_string(), String::new());
        }
        if should_use_new_fop_display() {
            if let Some(identifier) = self.card_identifier_for_autofill_display("") {
                return (identifier, self.network_and_last_four_digits(deps, 2));
            }
            return (self.network_and_last_four_digits(deps, 2), String::new());
        }
        (
            self.card_name_and_last_four_digits(deps, "", 4),
            self.name_on_card().to_string(),
        )
    }

    /// `Label()`: the two pieces of [`CreditCard::label_pieces`], joined with a
    /// comma when both are present.
    pub fn label(&self, deps: &dyn CreditCardDeps) -> String {
        let (first, second) = self.label_pieces(deps);
        if first.is_empty() || second.is_empty() {
            return first + &second;
        }
        format!("{first}, {second}")
    }

    /// `LastFourDigits()`: the last four digits of the number, or fewer.
    pub fn last_four_digits(&self, deps: &dyn CreditCardDeps) -> String {
        get_last_four_digits(deps, self.number())
    }

    /// `FullDigitsForDisplay()`: the number with spaces between the groups.
    pub fn full_digits_for_display(&self, deps: &dyn CreditCardDeps) -> String {
        from_u16(&get_formatted_card_number_for_display(
            deps,
            &to_u16(self.number()),
        ))
    }

    /// `NetworkForDisplay()`: the user-visible network of this card.
    pub fn display_network(&self, deps: &dyn CreditCardDeps) -> String {
        network_for_display(deps, self.network())
    }

    /// `ObfuscatedNumberWithVisibleLastFourDigits(obfuscation_length)`.
    pub fn obfuscated_number_with_visible_last_four_digits(
        &self,
        deps: &dyn CreditCardDeps,
        obfuscation_length: usize,
    ) -> String {
        get_obfuscated_string_for_card_digits(obfuscation_length, &self.last_four_digits(deps))
    }

    /// `ObfuscatedNumberWithVisibleLastFourDigitsForSplitFields()`: for split
    /// number fields, twelve plain dots and the last four digits, without LTR
    /// formatting.
    pub fn obfuscated_number_with_visible_last_four_digits_for_split_fields(
        &self,
        deps: &dyn CreditCardDeps,
    ) -> String {
        let mut text: String = std::iter::repeat_n(MIDLINE_ELLIPSIS_PLAIN_DOT, 12).collect();
        text.push_str(&self.last_four_digits(deps));
        text
    }

    /// `CardIconForAutofillSuggestion()`: the icon of the network.
    pub fn card_icon_for_autofill_suggestion(&self) -> Icon {
        crate::credit_card::convert_card_network_into_icon(self.network())
    }

    /// `NetworkAndLastFourDigits(obfuscation_length)`: `Network  ••••2345`.
    pub fn network_and_last_four_digits(
        &self,
        deps: &dyn CreditCardDeps,
        obfuscation_length: usize,
    ) -> String {
        let network = self.display_network(deps);
        let obfuscated_last_four =
            self.obfuscated_number_with_visible_last_four_digits(deps, obfuscation_length);
        let separator = if network.is_empty() || obfuscated_last_four.is_empty() {
            ""
        } else {
            "  "
        };
        format!("{network}{separator}{obfuscated_last_four}")
    }

    /// `CardNameAndLastFourDigits(customized_nickname, obfuscation_length)`:
    /// `CardName  ••••2345`.
    pub fn card_name_and_last_four_digits(
        &self,
        deps: &dyn CreditCardDeps,
        customized_nickname: &str,
        obfuscation_length: usize,
    ) -> String {
        let card_name = self.card_name_for_autofill_display(deps, customized_nickname);
        let obfuscated_last_four =
            self.obfuscated_number_with_visible_last_four_digits(deps, obfuscation_length);
        let separator = if card_name.is_empty() || obfuscated_last_four.is_empty() {
            ""
        } else {
            "  "
        };
        format!("{card_name}{separator}{obfuscated_last_four}")
    }

    /// `CardNameForAutofillDisplay(customized_nickname)`: the nickname if it is
    /// available, else the product description, else the network.
    pub fn card_name_for_autofill_display(
        &self,
        deps: &dyn CreditCardDeps,
        customized_nickname: &str,
    ) -> String {
        if self.has_non_empty_valid_nickname() || !customized_nickname.is_empty() {
            return if customized_nickname.is_empty() {
                self.nickname().to_string()
            } else {
                customized_nickname.to_string()
            };
        }
        if !self.product_description().is_empty() {
            return self.product_description().to_string();
        }
        self.display_network(deps)
    }

    /// `CardIdentifierStringAndDescriptiveExpiration(app_locale,
    /// customized_nickname)`.
    pub fn card_identifier_string_and_descriptive_expiration(
        &self,
        deps: &dyn CreditCardDeps,
        app_locale: Option<&str>,
        customized_nickname: &str,
    ) -> String {
        let card_name = self.card_name_and_last_four_digits(deps, customized_nickname, 4);
        let expiration = self.get_info(
            deps,
            FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
            app_locale,
        );
        deps.get_string_f(
            StringId::AutofillCreditCardTwoLineLabelFromName,
            &[card_name, expiration],
        )
    }

    /// `CardIdentifierForAutofillDisplay(customized_nickname)`: the custom
    /// nickname, else the nickname, else the product description, else `None`.
    pub fn card_identifier_for_autofill_display(
        &self,
        customized_nickname: &str,
    ) -> Option<String> {
        if !customized_nickname.is_empty() {
            return Some(customized_nickname.to_string());
        }
        if self.has_non_empty_valid_nickname() {
            return Some(self.nickname().to_string());
        }
        if !self.product_description().is_empty() {
            return Some(self.product_description().to_string());
        }
        None
    }

    /// `DescriptiveExpiration(app_locale)`: `Expires on MM/YY`.
    pub fn descriptive_expiration(
        &self,
        deps: &dyn CreditCardDeps,
        app_locale: Option<&str>,
    ) -> String {
        let expiration = self.get_info(
            deps,
            FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
            app_locale,
        );
        deps.get_string_f(
            StringId::AutofillCreditCardTwoLineLabelFromCardNumber,
            &[expiration],
        )
    }

    /// `AbbreviatedExpirationDateForDisplay(with_prefix)`: `Exp: 06/17` if
    /// `with_prefix`, else `06/17`. Empty if the month or the year is missing.
    pub fn abbreviated_expiration_date_for_display(
        &self,
        deps: &dyn CreditCardDeps,
        with_prefix: bool,
    ) -> String {
        let month = self.expiration_2digit_month_as_string();
        let year = self.expiration_2digit_year_as_string();
        if month.is_empty() || year.is_empty() {
            return String::new();
        }
        let id = if with_prefix {
            StringId::AutofillCreditCardExpirationDateAbbr
        } else {
            StringId::AutofillCreditCardExpirationDateAbbrV2
        };
        deps.get_string_f(id, &[month, year])
    }

    /// `ExpirationDateForDisplay()`: `MM/YYYY`.
    pub fn expiration_date_for_display(&self) -> String {
        format!(
            "{}/{}",
            self.expiration_2digit_month_as_string(),
            self.expiration_4digit_year_as_string()
        )
    }

    /// `Expiration2DigitMonthAsString()`.
    pub fn expiration_2digit_month_as_string(&self) -> String {
        expiration_2digit_month_as_string(self.expiration_month())
    }

    /// `Expiration2DigitYearAsString()`.
    pub fn expiration_2digit_year_as_string(&self) -> String {
        expiration_2digit_year_as_string(self.expiration_year())
    }

    /// `Expiration4DigitYearAsString()`.
    pub fn expiration_4digit_year_as_string(&self) -> String {
        expiration_4digit_year_as_string(self.expiration_year())
    }

    /// `NicknameAndLastFourDigits(customized_nickname, obfuscation_length)`:
    /// `Nickname  ••••2345`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if there is no valid nickname and no customized
    /// nickname, as the C++ `DCHECK` does.
    pub fn nickname_and_last_four_digits(
        &self,
        deps: &dyn CreditCardDeps,
        customized_nickname: &str,
        obfuscation_length: usize,
    ) -> String {
        debug_assert!(self.has_non_empty_valid_nickname() || !customized_nickname.is_empty());
        let obfuscated_last_four =
            self.obfuscated_number_with_visible_last_four_digits(deps, obfuscation_length);
        let nickname = if customized_nickname.is_empty() {
            self.nickname()
        } else {
            customized_nickname
        };
        if obfuscated_last_four.is_empty() {
            nickname.to_string()
        } else {
            format!("{nickname}  {obfuscated_last_four}")
        }
    }

    /// `NicknameAndLastFourDigitsForTesting()`.
    pub fn nickname_and_last_four_digits_for_testing(&self, deps: &dyn CreditCardDeps) -> String {
        self.nickname_and_last_four_digits(deps, "", 4)
    }

    /// `NetworkForFill()`: the network to fill into a page.
    pub fn network_for_fill(&self, deps: &dyn CreditCardDeps) -> String {
        network_for_fill(deps, self.network())
    }
}
