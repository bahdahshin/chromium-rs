// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/credit_card_cloud_token_data.h`
//! and `.cc`.

use crate::data_model_util::{
    expiration_2digit_month_as_string, expiration_2digit_year_as_string,
    expiration_4digit_year_as_string, parse_month_from_string, parse_year_from_string,
    DataModelUtilDeps,
};

/// The cloud tokenization data of a server credit card. `CreditCardCloudTokenData`
/// in C++.
#[derive(Clone, Debug, Default)]
pub struct CreditCardCloudTokenData {
    /// The id assigned by the server to uniquely identify this card.
    pub masked_card_id: String,
    /// The last 4-5 digits of the Cloud Primary Account Number (CPAN).
    pub suffix: String,
    /// The expiration month of the CPAN.
    pub exp_month: i32,
    /// The 4-digit expiration year of the CPAN.
    pub exp_year: i32,
    /// The URL of the card art to be displayed.
    pub card_art_url: String,
    /// The opaque identifier for the cloud token associated with the card.
    pub instrument_token: String,
}

impl CreditCardCloudTokenData {
    /// `ExpirationMonthAsString()`.
    pub fn expiration_month_as_string(&self) -> String {
        expiration_2digit_month_as_string(self.exp_month)
    }

    /// `Expiration2DigitYearAsString()`.
    pub fn expiration_2digit_year_as_string(&self) -> String {
        expiration_2digit_year_as_string(self.exp_year)
    }

    /// `Expiration4DigitYearAsString()`.
    pub fn expiration_4digit_year_as_string(&self) -> String {
        expiration_4digit_year_as_string(self.exp_year)
    }

    /// `SetExpirationMonthFromString()`: the month is changed only if it parses.
    pub fn set_expiration_month_from_string<D: DataModelUtilDeps + ?Sized>(
        &mut self,
        deps: &D,
        month: &str,
    ) {
        if let Some(parsed_month) = parse_month_from_string(deps, month, None) {
            self.exp_month = parsed_month;
        }
    }

    /// `SetExpirationYearFromString()`: the year is changed only if it parses.
    pub fn set_expiration_year_from_string(&mut self, year: &str) {
        if let Some(parsed_year) = parse_year_from_string(year) {
            self.exp_year = parsed_year;
        }
    }

    /// `Compare()`: compares the fields in order, and returns -1, 0 or 1. The
    /// expiration is compared as the strings of its digits. The C++ fields
    /// that are `std::string` are compared by their bytes, the `std::u16string`
    /// fields by their UTF-16 code units.
    pub fn compare(&self, other: &Self) -> i32 {
        let comparisons = [
            compare_bytes(
                self.masked_card_id.as_bytes(),
                other.masked_card_id.as_bytes(),
            ),
            compare_strings(&self.suffix, &other.suffix),
            compare_strings(
                &self.expiration_2digit_year_as_string(),
                &other.expiration_2digit_year_as_string(),
            ),
            compare_strings(
                &self.expiration_month_as_string(),
                &other.expiration_month_as_string(),
            ),
            compare_bytes(self.card_art_url.as_bytes(), other.card_art_url.as_bytes()),
            compare_bytes(
                self.instrument_token.as_bytes(),
                other.instrument_token.as_bytes(),
            ),
        ];
        comparisons.into_iter().find(|c| *c != 0).unwrap_or(0)
    }
}

/// `operator==` of the C++ struct is `Compare() == 0`: the expiration is
/// compared as its digit strings, so months 0 and 13 are equal, as are the
/// years 2030 and 2130.
impl PartialEq for CreditCardCloudTokenData {
    fn eq(&self, other: &Self) -> bool {
        self.compare(other) == 0
    }
}

/// `std::u16string::compare()` in the sign form of [`CreditCardCloudTokenData::compare`].
/// The C++ compares UTF-16 code units, so the order is the one of the UTF-16
/// encodings, which differs from the UTF-8 byte order for characters above
/// U+FFFF.
fn compare_strings(a: &str, b: &str) -> i32 {
    sign(a.encode_utf16().cmp(b.encode_utf16()))
}

/// `std::string::compare()` in the sign form of [`CreditCardCloudTokenData::compare`].
/// The C++ compares the bytes, which are the UTF-8 bytes of the Rust strings.
fn compare_bytes(a: &[u8], b: &[u8]) -> i32 {
    sign(a.cmp(b))
}

fn sign(ordering: std::cmp::Ordering) -> i32 {
    match ordering {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_orders_by_the_fields_in_turn() {
        let base = CreditCardCloudTokenData {
            masked_card_id: "id".to_string(),
            suffix: "1234".to_string(),
            exp_month: 3,
            exp_year: 2030,
            card_art_url: "url".to_string(),
            instrument_token: "token".to_string(),
        };
        assert_eq!(base.compare(&base), 0);
        assert!(base == base.clone());
        // The expiration is compared as digit strings, as in C++: the months 0
        // and 13 are both empty, so they are equal. Month 3 is not.
        let mut zero = base.clone();
        zero.exp_month = 0;
        let mut thirteen = zero.clone();
        thirteen.exp_month = 13;
        assert!(zero == thirteen);
        assert!(base != zero);
        let mut other = base.clone();
        other.masked_card_id = "idz".to_string();
        assert_eq!(base.compare(&other), -1);
        assert_eq!(other.compare(&base), 1);
        let mut other = base.clone();
        other.instrument_token = "tokem".to_string();
        assert_eq!(base.compare(&other), 1);
        assert!(base != other);
    }

    #[test]
    fn compare_orders_strings_by_utf16_code_units() {
        // U+1F600 is D83D DE00 in UTF-16, which is below U+FFFD, but its UTF-8
        // bytes are above those of U+FFFD. The C++ compares UTF-16.
        assert_eq!(compare_strings("\u{1F600}", "\u{FFFD}"), -1);
        assert_eq!(compare_strings("\u{FFFD}", "\u{1F600}"), 1);
        assert_eq!(compare_strings("a", "a"), 0);
    }

    #[test]
    fn compare_orders_std_string_fields_by_bytes() {
        // The C++ `std::string` fields compare their bytes, so U+1F600 (F0 9F
        // 98 80) is above U+FFFD (EF BF BD), unlike the UTF-16 order above.
        assert_eq!(
            compare_bytes("\u{1F600}".as_bytes(), "\u{FFFD}".as_bytes()),
            1
        );
        assert_eq!(
            compare_bytes("\u{FFFD}".as_bytes(), "\u{1F600}".as_bytes()),
            -1
        );
        assert_eq!(compare_bytes(b"a", b"a"), 0);

        let base = CreditCardCloudTokenData {
            masked_card_id: "\u{FFFD}".to_string(),
            ..Default::default()
        };
        let other = CreditCardCloudTokenData {
            masked_card_id: "\u{1F600}".to_string(),
            ..Default::default()
        };
        assert_eq!(base.compare(&other), -1);
        assert_eq!(other.compare(&base), 1);
        assert!(base != other);
    }

    #[test]
    fn expiration_strings_come_from_the_fields() {
        let data = CreditCardCloudTokenData {
            exp_month: 3,
            exp_year: 2030,
            ..Default::default()
        };
        assert_eq!(data.expiration_month_as_string(), "03");
        assert_eq!(data.expiration_2digit_year_as_string(), "30");
        assert_eq!(data.expiration_4digit_year_as_string(), "2030");
    }
}
