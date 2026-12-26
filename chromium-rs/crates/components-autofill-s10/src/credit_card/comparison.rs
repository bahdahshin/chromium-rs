// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The comparisons of `CreditCard`: `Compare` for Sync, the duplicate checks,
//! the import merge and the equality operator.

use std::cmp::Ordering;

use components_autofill_s1::autofill_clock::AutofillClock;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s5::credit_card_number_validation::strip_separators_and_normalize_digits;

use crate::credit_card::{compare_u16, from_u16, to_u16, CreditCard, CreditCardDeps, RecordType};

/// The sign of the comparison of two enum values, given as their `repr(i32)`
/// values, as the C++ `<` and `>` on the enum give.
fn compare_enum(a: i32, b: i32) -> i32 {
    match a.cmp(&b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

impl CreditCard {
    /// `UpdateFromImportedCard(imported_card, app_locale)`: if the card numbers
    /// match, copies the data of `imported_card` that may overwrite this card.
    /// Returns whether the numbers match.
    ///
    /// A user-confirmed card is not overwritten, except that an expired card may
    /// get a new expiration date, CVC and name.
    pub fn update_from_imported_card(
        &mut self,
        deps: &dyn CreditCardDeps,
        imported_card: &CreditCard,
        app_locale: Option<&str>,
    ) -> bool {
        if self.get_info(deps, FieldType::CREDIT_CARD_NUMBER, app_locale)
            != imported_card.get_info(deps, FieldType::CREDIT_CARD_NUMBER, app_locale)
        {
            return false;
        }

        // Heuristically aggregated data should never overwrite user-confirmed
        // data, with the exception of expired user-confirmed cards.
        //
        // The card number is intentionally not updated, so as to preserve any
        // formatting (i.e. separator characters). Since the card number is not
        // updated, there is no reason to update the card type, either.
        let now = AutofillClock::now();
        let may_update_all = !self.is_user_confirmed() || imported_card.is_user_confirmed();
        let may_update_expired_fields = may_update_all
            || (self.is_expired(deps, now)
                && !imported_card.is_expired(deps, now)
                && self.name_on_card() == imported_card.name_on_card());

        if may_update_all {
            self.set_is_user_confirmed(imported_card.is_user_confirmed());
        }
        if may_update_all && !imported_card.name_on_card().is_empty() {
            self.set_name_on_card(imported_card.name_on_card());
        }
        if may_update_expired_fields
            && imported_card.expiration_month() != 0
            && imported_card.expiration_year() != 0
        {
            self.set_expiration_month_raw(imported_card.expiration_month());
            self.set_expiration_year_raw(imported_card.expiration_year());
        }
        if may_update_expired_fields && !imported_card.cvc().is_empty() {
            self.set_cvc(imported_card.cvc());
        }
        true
    }

    /// `Compare(credit_card)` for Sync: `0` if the card is the same as this card,
    /// and a negative or positive value if it is different. The sign gives the
    /// order. The GUIDs, origins, labels and unique IDs are not compared. A full
    /// card is equivalent to its masked card.
    pub fn compare(&self, deps: &dyn CreditCardDeps, credit_card: &CreditCard) -> i32 {
        // The CreditCard field types that are stored in the WebDB, so matching is
        // limited to these.
        let types = [
            FieldType::CREDIT_CARD_NAME_FULL,
            FieldType::CREDIT_CARD_EXP_MONTH,
            FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        ];
        for field_type in types {
            let comparison = compare_u16(
                &self.get_raw_info(deps, field_type),
                &credit_card.get_raw_info(deps, field_type),
            );
            if comparison != 0 {
                return comparison;
            }
        }

        if !self.matching_card_details(deps, credit_card) {
            return compare_u16(self.number(), credit_card.number());
        }

        // `server_id_`, `billing_address_id_`, `issuer_id_` and `benefit_source_`
        // are `std::string` in C++, so they compare by bytes, not by UTF-16 units.
        let comparison = compare_bytes(
            self.server_id().as_bytes(),
            credit_card.server_id().as_bytes(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_bytes(
            self.billing_address_id().as_bytes(),
            credit_card.billing_address_id().as_bytes(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_u16(self.nickname(), credit_card.nickname());
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_u16(
            self.product_description(),
            credit_card.product_description(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_u16(self.cvc(), credit_card.cvc());
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_enum(self.card_issuer() as i32, credit_card.card_issuer() as i32);
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_bytes(
            self.issuer_id().as_bytes(),
            credit_card.issuer_id().as_bytes(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_enum(
            self.virtual_card_enrollment_state() as i32,
            credit_card.virtual_card_enrollment_state() as i32,
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_enum(
            self.virtual_card_enrollment_type() as i32,
            credit_card.virtual_card_enrollment_type() as i32,
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_bytes(
            self.card_art_url().spec(),
            credit_card.card_art_url().spec(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_bytes(
            self.product_terms_url().spec(),
            credit_card.product_terms_url().spec(),
        );
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_bytes(
            self.benefit_source().as_bytes(),
            credit_card.benefit_source().as_bytes(),
        );
        if comparison != 0 {
            return comparison;
        }

        // Do not distinguish masked server cards from full server cards as this
        // is not needed and not desired. The aim is to identify a masked server
        // card from sync with the (potential) full server card stored locally.
        if self.record_type() == RecordType::LocalCard
            && credit_card.record_type() != RecordType::LocalCard
        {
            return -1;
        }
        if self.record_type() != RecordType::LocalCard
            && credit_card.record_type() == RecordType::LocalCard
        {
            return 1;
        }

        let comparison = compare_enum(
            self.card_info_retrieval_enrollment_state() as i32,
            credit_card.card_info_retrieval_enrollment_state() as i32,
        );
        if comparison != 0 {
            return comparison;
        }
        compare_enum(
            self.card_creation_source() as i32,
            credit_card.card_creation_source() as i32,
        )
    }

    /// `IsLocalOrServerDuplicateOf(other)`: whether this card and `other` are
    /// probably the same card, one stored locally and one on the server. Fields
    /// that are missing on either card match.
    pub fn is_local_or_server_duplicate_of(
        &self,
        deps: &dyn CreditCardDeps,
        other: &CreditCard,
    ) -> bool {
        if self.record_type() == other.record_type() {
            return false;
        }

        // If `self` or `other` is only a partial card, i.e. some fields are
        // missing, assume those fields match.
        let name_on_card_differs = !self.name_on_card().is_empty()
            && !other.name_on_card().is_empty()
            && !self
                .name_on_card()
                .eq_ignore_ascii_case(other.name_on_card());
        let expiration_month_differs = self.expiration_month() != 0
            && other.expiration_month() != 0
            && self.expiration_month() != other.expiration_month();
        let expiration_year_differs = self.expiration_year() != 0
            && other.expiration_year() != 0
            && self.expiration_year() != other.expiration_year();
        let billing_address_differs = !self.billing_address_id().is_empty()
            && !other.billing_address_id().is_empty()
            && self.billing_address_id() != other.billing_address_id();
        if name_on_card_differs
            || expiration_month_differs
            || expiration_year_differs
            || billing_address_differs
        {
            return false;
        }

        if self.number().is_empty() || other.number().is_empty() {
            return true;
        }
        self.matching_card_details(deps, other)
    }

    /// `MatchingCardDetails(other)`: whether the two cards have the same number,
    /// and for masked cards, the same last four digits, with the expiration
    /// dates matching where both have one.
    pub fn matching_card_details(&self, deps: &dyn CreditCardDeps, other: &CreditCard) -> bool {
        // Masked cards are considered to have the same number if their last four
        // digits match and if any expiration date information available for both
        // cards matches.
        if self.record_type() == RecordType::MaskedServerCard
            || other.record_type() == RecordType::MaskedServerCard
        {
            let last_four_digits_match = self.has_same_number_as(deps, other);
            let months_match = self.expiration_month() == other.expiration_month()
                || self.expiration_month() == 0
                || other.expiration_month() == 0;
            let years_match = self.expiration_year() == other.expiration_year()
                || self.expiration_year() == 0
                || other.expiration_year() == 0;
            return last_four_digits_match && months_match && years_match;
        }
        self.has_same_number_as(deps, other)
    }

    /// `HasSameNumberAs(other)`: the last four digits match when either card is
    /// masked. Otherwise the numbers match after the separators are stripped.
    pub fn has_same_number_as(&self, deps: &dyn CreditCardDeps, other: &CreditCard) -> bool {
        if self.record_type() == RecordType::MaskedServerCard
            || other.record_type() == RecordType::MaskedServerCard
        {
            return self.last_four_digits(deps) == other.last_four_digits(deps);
        }
        from_u16(&strip_separators_and_normalize_digits(
            deps,
            &to_u16(self.number()),
        )) == from_u16(&strip_separators_and_normalize_digits(
            deps,
            &to_u16(other.number()),
        ))
    }

    /// `HasSameExpirationDateAs(other)`: the month and the year are equal.
    pub fn has_same_expiration_date_as(&self, other: &CreditCard) -> bool {
        self.expiration_month() == other.expiration_month()
            && self.expiration_year() == other.expiration_year()
    }

    /// `operator==`: the GUIDs, the user-confirmation status and the record types
    /// are equal, and [`CreditCard::compare`] gives 0. Usage data is not compared.
    pub fn equals(&self, deps: &dyn CreditCardDeps, credit_card: &CreditCard) -> bool {
        self.guid() == credit_card.guid()
            && self.is_user_confirmed() == credit_card.is_user_confirmed()
            && self.record_type() == credit_card.record_type()
            && self.compare(deps, credit_card) == 0
    }
}

/// The sign of `a` compared with `b` as bytes, like `std::string::compare`.
fn compare_bytes(a: &[u8], b: &[u8]) -> i32 {
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_enum_gives_sign() {
        assert_eq!(compare_enum(1, 2), -1);
        assert_eq!(compare_enum(2, 2), 0);
        assert_eq!(compare_enum(3, 2), 1);
    }
}
