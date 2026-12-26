// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/
//! credit_card_unittest.cc`, with the test helpers of
//! `components/autofill/core/browser/test_utils/autofill_test_util.cc` that the
//! tests use.
//!
//! The fake [`TestDeps`] stands in for the ICU library, the string resources
//! and the data quality functions. Its English strings are the texts that the
//! tests expect. The real `components_strings.grd` is not in the source tree.
//! Dates are read as UTC, since the tests use the current date only to make
//! cards that are in the future.

use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use autofill_core_browser_data_model_addresses_3::verification_status::VerificationStatus;
use chromium_base::feature::Feature;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::components::autofill::core::browser::data_model::payments::enum_types::{
    BenefitSource, CardCreationSource, CardInfoRetrievalEnrollmentState, Issuer,
};
use components_autofill_s1::autofill_clock::AutofillClock;
use components_autofill_s1::autofill_regexes::{RegexEngine, RegexPattern};
use components_autofill_s2::data_model_util::{DataModelUtilDeps, MonthContext, MonthWidth};
use components_autofill_s2::payments::payments_metadata::PaymentsMetadata;
use components_autofill_s3::autofill_constants::K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA;
use components_autofill_s4::credit_card_network_identifiers::{
    AMERICAN_EXPRESS_CARD, DINERS_CARD, DISCOVER_CARD, ELO_CARD, JCB_CARD, MASTER_CARD, MIR_CARD,
    TROY_CARD, UNION_PAY, VERVE_CARD, VISA_CARD,
};
use components_autofill_s4::field_types::{FieldType, FieldTypeSet};
use components_autofill_s5::credit_card_number_validation::CardNumberIcu;

use crate::credit_card::labels::should_use_new_fop_display;
use crate::credit_card::{
    get_benefit_source_string_from_enum, get_enum_from_benefit_source_string,
    get_midline_ellipsis_dots, get_obfuscated_string_for_card_digits, icon_resource_id,
    icon_resource_id_from_str, is_nickname_valid, CreditCard, CreditCardDeps, NameParts,
    RecordType,
};
use crate::resources::{ImageResourceId, StringId};
use crate::suggestion_icon::Icon;

/// Lower-cases `c` and removes the accents of the letters in the French month
/// names. Other characters are kept.
fn fold_char(c: char) -> Vec<char> {
    let lower = c.to_lowercase().next().unwrap_or(c);
    let folded = match lower {
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'à' | 'â' => 'a',
        'ô' => 'o',
        'î' | 'ï' => 'i',
        'û' | 'ù' => 'u',
        'ç' => 'c',
        other => other,
    };
    vec![folded]
}

/// The fake of the ICU library, the string resources and the data quality
/// functions. It has no regular expressions: `compile` gives `None`, so a
/// pattern never matches. The `is_expiration_*` functions use the UTC date.
#[derive(Default)]
struct TestDeps {
    histograms: Mutex<Vec<(String, i64)>>,
    next_guid: AtomicU32,
}

impl RegexEngine for TestDeps {
    fn compile(&self, _pattern: &str, _flags: u32) -> Option<Arc<dyn RegexPattern>> {
        None
    }
}

impl CardNumberIcu for TestDeps {
    fn has_dash_property(&self, c: u32) -> bool {
        // Hyphen-minus, the dashes U+2010 to U+2015, and the minus sign.
        matches!(c, 0x002D | 0x2010..=0x2015 | 0x2212)
    }

    fn is_format_char(&self, c: u32) -> bool {
        // Soft hyphen, zero width space, left-to-right mark and byte order mark.
        matches!(c, 0x00AD | 0x200B | 0x200E | 0xFEFF)
    }

    fn char_digit_value(&self, c: u32) -> Option<u32> {
        match c {
            0x0030..=0x0039 => Some(c - 0x0030),
            0x0660..=0x0669 => Some(c - 0x0660),
            0xFF10..=0xFF19 => Some(c - 0xFF10),
            _ => None,
        }
    }
}

impl DataModelUtilDeps for TestDeps {
    fn is_enabled(&self, feature: &Feature) -> bool {
        // The tests run with the default state of each feature.
        feature.enabled_by_default
    }

    fn month_names(
        &self,
        locale: &str,
        _context: MonthContext,
        width: MonthWidth,
    ) -> Option<Vec<String>> {
        let names: &[&str] = match (locale, width) {
            ("en-US", MonthWidth::Wide) => &[
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ],
            ("en-US", MonthWidth::Abbreviated) => &[
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ],
            ("fr-FR", MonthWidth::Wide) => &[
                "janvier",
                "février",
                "mars",
                "avril",
                "mai",
                "juin",
                "juillet",
                "août",
                "septembre",
                "octobre",
                "novembre",
                "décembre",
            ],
            ("fr-FR", MonthWidth::Abbreviated) => &[
                "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
                "nov.", "déc.",
            ],
            _ => return None,
        };
        Some(names.iter().map(|name| name.to_string()).collect())
    }

    fn find_ignoring_case_and_accents(&self, pattern: &str, text: &str) -> Option<(usize, usize)> {
        // Folds each character to lower case without accents, keeping its byte
        // range in `text`.
        let folded: Vec<(char, usize, usize)> = text
            .char_indices()
            .flat_map(|(start, c)| {
                let end = start + c.len_utf8();
                fold_char(c).into_iter().map(move |f| (f, start, end))
            })
            .collect();
        let pattern: Vec<char> = pattern.chars().flat_map(fold_char).collect();
        if pattern.is_empty() {
            return None;
        }
        for first in 0..folded.len() {
            let matched = folded.len() - first >= pattern.len()
                && pattern
                    .iter()
                    .enumerate()
                    .all(|(k, &p)| folded[first + k].0 == p);
            if matched {
                let start = folded[first].1;
                let end = folded[first + pattern.len() - 1].2;
                return Some((start, end));
            }
        }
        None
    }
}

impl CreditCardDeps for TestDeps {
    fn get_string(&self, id: StringId) -> String {
        match id {
            StringId::AutofillCcAmex => "American Express",
            StringId::AutofillCcAmexShort => "Amex",
            StringId::AutofillCcDiners => "Diners Club",
            StringId::AutofillCcDiscover => "Discover",
            StringId::AutofillCcElo => "Elo",
            StringId::AutofillCcGeneric => "Card",
            StringId::AutofillCcJcb => "JCB",
            StringId::AutofillCcMastercard => "Mastercard",
            StringId::AutofillCcMir => "Mir",
            StringId::AutofillCcTroy => "Troy",
            StringId::AutofillCcUnionPay => "UnionPay",
            StringId::AutofillCcVerve => "Verve",
            StringId::AutofillCcVisa => "Visa",
            other => panic!("no test string for {other:?}"),
        }
        .to_string()
    }

    fn get_string_f(&self, id: StringId, subs: &[String]) -> String {
        // The templates are not checked by these tests. They only put the
        // arguments in order.
        let template = match id {
            StringId::AutofillCreditCardTwoLineLabelFromName => "$1, $2",
            StringId::AutofillCreditCardTwoLineLabelFromCardNumber => "Expires on $1",
            StringId::AutofillCreditCardExpirationDateAbbr => "Exp: $1/$2",
            StringId::AutofillCreditCardExpirationDateAbbrV2 => "$1/$2",
            other => panic!("no test template for {other:?}"),
        };
        let mut text = template.to_string();
        for (index, sub) in subs.iter().enumerate() {
            text = text.replace(&format!("${}", index + 1), sub);
        }
        text
    }

    fn random_uuid(&self) -> String {
        let n = self.next_guid.fetch_add(1, Ordering::Relaxed) + 1;
        format!("00000000-0000-4000-8000-{n:012}")
    }

    fn record_histogram_counts_1000(&self, name: &str, sample: i64) {
        self.histograms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((name.to_string(), sample));
    }

    fn split_name(&self, name: &str) -> NameParts {
        // The test inputs have one or two words: the first is the given name,
        // the rest is the family name.
        let mut words = name.splitn(2, ' ');
        let given = words.next().unwrap_or_default().to_string();
        let family = words.next().unwrap_or_default().to_string();
        NameParts {
            given,
            middle: String::new(),
            family,
        }
    }

    fn is_valid_credit_card_expiration_date(&self, year: i32, month: i32, now: Time) -> bool {
        // validation.cc: a month in 1 to 12, and a year that is this year and a
        // month that is not before this month, or a later year.
        if !(1..=12).contains(&month) {
            return false;
        }
        let (now_year, now_month) = utc_year_month(now);
        // A two digit year is in the current century.
        let year = if year < 100 {
            year + (now_year / 100) * 100
        } else {
            year
        };
        year > now_year || (year == now_year && month >= now_month)
    }

    fn is_valid_credit_card_expiration_year(&self, year: i32, now: Time) -> bool {
        // validation.cc: the year is not before this year.
        let (now_year, _) = utc_year_month(now);
        year >= now_year
    }

    fn form_group_get_matching_types(
        &self,
        _text: &str,
        _app_locale: Option<&str>,
        _matching_types: &mut FieldTypeSet,
    ) {
        // `FormGroup::GetMatchingTypes` is not in any crate. The tests of the
        // matching types that need it are not ported, see lib.rs.
    }
}

/// The year and the month of `time`, in UTC.
fn utc_year_month(time: Time) -> (i32, i32) {
    let days = time.to_time_t().div_euclid(86_400);
    // Civil date from a day count since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year as i32, month as i32)
}

fn next_month(deps: &TestDeps) -> String {
    let _ = deps;
    let (_, month) = utc_year_month(AutofillClock::now());
    format!("{:02}", month % 12 + 1)
}

fn next_year() -> String {
    let (year, _) = utc_year_month(AutofillClock::now());
    (year + 1).to_string()
}

fn new_card(deps: &TestDeps) -> CreditCard {
    CreditCard::new(deps)
}

/// `test::SetCreditCardInfo`: sets the name, number, month, year and billing
/// address ID. An empty string leaves its field unset. The CVC is not changed.
fn set_credit_card_info(
    card: &mut CreditCard,
    deps: &TestDeps,
    name_on_card: &str,
    card_number: &str,
    expiration_month: &str,
    expiration_year: &str,
    billing_address_id: &str,
) {
    set_credit_card_info_with_cvc(
        card,
        deps,
        name_on_card,
        card_number,
        expiration_month,
        expiration_year,
        billing_address_id,
        "",
    );
}

#[allow(clippy::too_many_arguments)]
fn set_credit_card_info_with_cvc(
    card: &mut CreditCard,
    deps: &TestDeps,
    name_on_card: &str,
    card_number: &str,
    expiration_month: &str,
    expiration_year: &str,
    billing_address_id: &str,
    cvc: &str,
) {
    let check_and_set = |card: &mut CreditCard, field_type: FieldType, value: &str| {
        if !value.is_empty() {
            card.set_raw_info_with_verification_status(
                deps,
                field_type,
                value,
                VerificationStatus::Observed,
            );
        }
    };
    check_and_set(card, FieldType::CREDIT_CARD_NAME_FULL, name_on_card);
    check_and_set(card, FieldType::CREDIT_CARD_NUMBER, card_number);
    check_and_set(card, FieldType::CREDIT_CARD_EXP_MONTH, expiration_month);
    check_and_set(
        card,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        expiration_year,
    );
    card.set_cvc(cvc);
    card.set_billing_address_id(billing_address_id);
}

/// `test::CreateCreditCardWithInfo`.
fn create_credit_card_with_info(
    deps: &TestDeps,
    name_on_card: &str,
    card_number: &str,
    expiration_month: &str,
    expiration_year: &str,
    billing_address_id: &str,
) -> CreditCard {
    let mut card = new_card(deps);
    set_credit_card_info(
        &mut card,
        deps,
        name_on_card,
        card_number,
        expiration_month,
        expiration_year,
        billing_address_id,
    );
    card
}

/// `test::GetCreditCard`.
fn get_credit_card(deps: &TestDeps) -> CreditCard {
    create_credit_card_with_info(
        deps,
        "Test User",
        "4111111111111111",
        &next_month(deps),
        &next_year(),
        "1",
    )
}

/// `test::GetMaskedServerCard`.
fn get_masked_server_card(deps: &TestDeps) -> CreditCard {
    let mut card = CreditCard::with_server_id(deps, RecordType::MaskedServerCard, "a123");
    set_credit_card_info(
        &mut card,
        deps,
        "Bonnie Parker",
        "2109",
        &next_month(deps),
        &next_year(),
        "1",
    );
    card.set_network_for_masked_card(MASTER_CARD);
    card.set_instrument_id(1);
    card
}

/// `test::GetFullServerCard`.
fn get_full_server_card(deps: &TestDeps) -> CreditCard {
    let mut card = CreditCard::with_server_id(deps, RecordType::FullServerCard, "c123");
    set_credit_card_info(
        &mut card,
        deps,
        "Full Carter",
        "4111111111111111",
        &next_month(deps),
        &next_year(),
        "1",
    );
    card
}

/// `test::GetMaskedServerCardVisa`.
fn get_masked_server_card_visa(deps: &TestDeps) -> CreditCard {
    let mut card = CreditCard::with_server_id(deps, RecordType::MaskedServerCard, "a123");
    set_credit_card_info(
        &mut card,
        deps,
        "Bonnie Parker",
        "1111",
        &next_month(deps),
        &next_year(),
        "1",
    );
    card.set_network_for_masked_card(VISA_CARD);
    card
}

/// `test::ObfuscatedCardDigitsAsUTF8(str, obfuscation_length)`.
fn obfuscated_card_digits(digits: &str, obfuscation_length: usize) -> String {
    get_obfuscated_string_for_card_digits(obfuscation_length, digits)
}

/// The time `seconds` after the Unix epoch, as `FromSecondsSinceUnixEpoch`.
fn time_from_seconds(seconds: i64) -> Time {
    Time::from_time_t(seconds)
}

/// The `kValidNumbers` and `kInvalidNumbers` lists of the test.
const VALID_NUMBERS: [&str; 20] = [
    "378282246310005",
    "3714 4963 5398 431",
    "3787-3449-3671-000",
    "5610591081018250",
    "3056 9309 0259 04",
    "3852-0000-0232-37",
    "6011111111111117",
    "6011 0009 9013 9424",
    "3530-1113-3330-0000",
    "3566002020360505",
    "5555 5555 5555 4444",
    "5105-1051-0510-5100",
    "4111111111111111",
    "4012 8888 8888 1881",
    "4222-2222-2222-2",
    "5019717010103742",
    "6331101999990016",
    "6247130048162403",
    "4532261615476013542",
    "6362970000457013",
];

#[test]
fn obfuscated_string_for_card_digits_test() {
    let digits = "1235";
    let expected = format!("\u{202A}{}{}\u{202C}", get_midline_ellipsis_dots(4), digits);
    assert_eq!(expected, get_obfuscated_string_for_card_digits(4, digits));
}

/// `LabelSummary` returns early when the new FOP display is used, which Linux
/// does. The rest of the test is kept, as in C++.
#[test]
fn label_summary() {
    let deps = TestDeps::default();
    if should_use_new_fop_display() {
        // Tests for New FOP display have been covered by *LabelPieces_WithNickname
        // and *LabelPieces_WithoutNickname tests. Skip here.
        return;
    }
    let valid_nickname = "My Visa Card";

    // Case 0: empty credit card.
    let credit_card0 = new_card(&deps);
    assert_eq!(credit_card0.label(&deps), "");

    // Case 00: Empty credit card with empty strings.
    let mut credit_card00 = new_card(&deps);
    set_credit_card_info(&mut credit_card00, &deps, "John Dillinger", "", "", "", "");
    assert_eq!(credit_card00.label(&deps), "John Dillinger");

    // Case 1: No credit card number.
    let mut credit_card1 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card1,
        &deps,
        "John Dillinger",
        "",
        "01",
        "2010",
        "1",
    );
    assert_eq!(credit_card1.label(&deps), "John Dillinger");

    // Case 1.1: No credit card number, but has nickname.
    let mut credit_card11 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card11,
        &deps,
        "John Dillinger",
        "",
        "01",
        "2010",
        "1",
    );
    credit_card11.set_nickname(valid_nickname);
    assert_eq!(valid_nickname, credit_card11.label(&deps));

    // Case 2: No month.
    let mut credit_card2 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card2,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card2.label(&deps),
        format!(
            "Mastercard  {}, John Dillinger",
            obfuscated_card_digits("5100", 4)
        )
    );

    // Case 3: No year.
    let mut credit_card3 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card3,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "",
        "1",
    );
    assert_eq!(
        credit_card3.label(&deps),
        format!(
            "Mastercard  {}, John Dillinger",
            obfuscated_card_digits("5100", 4)
        )
    );

    // Case 4: Have everything except nickname.
    let mut credit_card4 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card4,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card4.label(&deps),
        format!(
            "Mastercard  {}, John Dillinger",
            obfuscated_card_digits("5100", 4)
        )
    );

    // Case 5: Very long credit card
    let mut credit_card5 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card5,
        &deps,
        "John Dillinger",
        "0123456789 0123456789 0123456789 5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card5.label(&deps),
        format!(
            "Card  {}, John Dillinger",
            obfuscated_card_digits("5100", 4)
        )
    );

    // Case 6: Have everything including nickname.
    let mut credit_card6 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card6,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    credit_card6.set_nickname(valid_nickname);
    assert_eq!(
        format!(
            "{valid_nickname}  {}, John Dillinger",
            obfuscated_card_digits("5100", 4)
        ),
        credit_card6.label(&deps)
    );
}

#[test]
fn network_and_last_four_digits() {
    let deps = TestDeps::default();
    let valid_nickname = "My Visa Card";

    // Case 0: empty credit card.
    let credit_card0 = new_card(&deps);
    assert_eq!(credit_card0.network_and_last_four_digits(&deps, 4), "Card");

    // Case 00: Empty credit card with empty strings.
    let mut credit_card00 = new_card(&deps);
    set_credit_card_info(&mut credit_card00, &deps, "John Dillinger", "", "", "", "");
    assert_eq!(credit_card00.network_and_last_four_digits(&deps, 4), "Card");

    let mut credit_card1 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card1,
        &deps,
        "John Dillinger",
        "",
        "01",
        "2010",
        "1",
    );
    assert_eq!(credit_card1.network_and_last_four_digits(&deps, 4), "Card");

    let mut credit_card11 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card11,
        &deps,
        "John Dillinger",
        "",
        "01",
        "2010",
        "1",
    );
    credit_card11.set_nickname(valid_nickname);
    assert_eq!(credit_card11.network_and_last_four_digits(&deps, 4), "Card");

    let mut credit_card2 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card2,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card2.network_and_last_four_digits(&deps, 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );

    let mut credit_card3 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card3,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "",
        "1",
    );
    assert_eq!(
        credit_card3.network_and_last_four_digits(&deps, 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );

    let mut credit_card4 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card4,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card4.network_and_last_four_digits(&deps, 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );

    let mut credit_card5 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card5,
        &deps,
        "John Dillinger",
        "0123456789 0123456789 0123456789 5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    assert_eq!(
        credit_card5.network_and_last_four_digits(&deps, 4),
        format!("Card  {}", obfuscated_card_digits("5100", 4))
    );

    let mut credit_card6 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card6,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2010",
        "1",
    );
    credit_card6.set_nickname(valid_nickname);
    assert_eq!(
        credit_card6.network_and_last_four_digits(&deps, 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );
}

#[test]
fn nickname_and_last_four_digits_strings() {
    let deps = TestDeps::default();
    let valid_nickname = "My Visa Card";

    let mut credit_card1 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card1,
        &deps,
        "John Dillinger",
        "",
        "01",
        "2020",
        "1",
    );
    credit_card1.set_nickname(valid_nickname);
    assert_eq!(
        valid_nickname,
        credit_card1.nickname_and_last_four_digits_for_testing(&deps)
    );

    let mut credit_card2 = new_card(&deps);
    set_credit_card_info(
        &mut credit_card2,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card2.set_nickname(valid_nickname);
    assert_eq!(
        format!("{valid_nickname}  {}", obfuscated_card_digits("5100", 4)),
        credit_card2.nickname_and_last_four_digits_for_testing(&deps)
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_no_nickname_no_product_description() {
    let deps = TestDeps::default();
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    assert!(!credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        credit_card.card_name_and_last_four_digits(&deps, "", 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_invalid_nickname_no_product_description() {
    let deps = TestDeps::default();
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname("Nickname length exceeds 25 characters");
    assert!(!credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        credit_card.card_name_and_last_four_digits(&deps, "", 4),
        format!("Mastercard  {}", obfuscated_card_digits("5100", 4))
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_no_nickname_with_product_description() {
    let deps = TestDeps::default();
    let product_description = "ABC bank XYZ card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_product_description(product_description);
    assert!(!credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        format!(
            "{product_description}  {}",
            obfuscated_card_digits("5100", 4)
        ),
        credit_card.card_name_and_last_four_digits(&deps, "", 4)
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_invalid_nickname_with_product_description() {
    let deps = TestDeps::default();
    let product_description = "ABC bank XYZ card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname("Nickname length exceeds 25 characters");
    credit_card.set_product_description(product_description);
    assert!(!credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        format!(
            "{product_description}  {}",
            obfuscated_card_digits("5100", 4)
        ),
        credit_card.card_name_and_last_four_digits(&deps, "", 4)
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_with_valid_nickname() {
    let deps = TestDeps::default();
    let valid_nickname = "My Visa Card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname(valid_nickname);
    credit_card.set_product_description("ABC bank XYZ card");
    assert!(credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        format!("{valid_nickname}  {}", obfuscated_card_digits("5100", 4)),
        credit_card.card_name_and_last_four_digits(&deps, "", 4)
    );
}

#[test]
fn card_identifier_strings_for_autofill_display_with_customized_nickname() {
    let deps = TestDeps::default();
    let customized_nickname = "My grocery shopping Visa card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname("My Visa Card");
    credit_card.set_product_description("ABC bank XYZ card");
    assert!(credit_card.has_non_empty_valid_nickname());
    assert_eq!(
        format!(
            "{customized_nickname}  {}",
            obfuscated_card_digits("5100", 4)
        ),
        credit_card.card_name_and_last_four_digits(&deps, customized_nickname, 4)
    );
}

#[test]
fn card_identifier_for_autofill_display_with_customized_nickname() {
    let deps = TestDeps::default();
    let nickname = "My Visa Card";
    let customized_nickname = "Unique name";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname(nickname);
    credit_card.set_product_description("Amex card");
    assert_eq!(
        Some(customized_nickname.to_string()),
        credit_card.card_identifier_for_autofill_display(customized_nickname)
    );
}

#[test]
fn card_identifier_for_autofill_display_with_nickname() {
    let deps = TestDeps::default();
    let nickname = "My Visa Card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname(nickname);
    credit_card.set_product_description("Amex card");
    assert_eq!(
        Some(nickname.to_string()),
        credit_card.card_identifier_for_autofill_display("")
    );
}

#[test]
fn card_identifier_for_autofill_display_with_product_description() {
    let deps = TestDeps::default();
    let product_description = "Amex card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_product_description(product_description);
    assert_eq!(
        Some(product_description.to_string()),
        credit_card.card_identifier_for_autofill_display("")
    );
}

#[test]
fn card_identifier_for_autofill_display_invalid_nickname_and_product_description() {
    let deps = TestDeps::default();
    let product_description = "Amex card";
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    credit_card.set_nickname("Nickname length exceeds 25 characters");
    credit_card.set_product_description(product_description);
    assert_eq!(
        Some(product_description.to_string()),
        credit_card.card_identifier_for_autofill_display("")
    );
}

#[test]
fn card_identifier_for_autofill_display_no_nickname_and_product_description() {
    let deps = TestDeps::default();
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    assert_eq!(None, credit_card.card_identifier_for_autofill_display(""));
}

#[test]
fn card_identifier_strings_for_autofill_display_with_obfuscation_length() {
    let deps = TestDeps::default();
    let obfuscation_length = 2;
    let mut credit_card = new_card(&deps);
    set_credit_card_info(
        &mut credit_card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    assert_eq!(
        format!(
            "Mastercard  {}",
            obfuscated_card_digits("5100", obfuscation_length)
        ),
        credit_card.card_name_and_last_four_digits(&deps, "", obfuscation_length)
    );
}

#[test]
fn get_metadata() {
    let deps = TestDeps::default();
    let mut local_card = get_credit_card(&deps);
    local_card.usage_history_mut().set_use_count(2);
    local_card
        .usage_history_mut()
        .set_use_date(Some(time_from_seconds(25)), 1);
    local_card.set_billing_address_id("123");
    let local_metadata = local_card.get_metadata();
    assert_eq!(local_card.guid(), local_metadata.id);
    assert_eq!(
        local_card.billing_address_id(),
        local_metadata.billing_address_id
    );
    assert_eq!(
        local_card.usage_history().use_count(),
        local_metadata.use_count
    );
    assert_eq!(
        local_card.usage_history().use_date(),
        local_metadata.use_date
    );

    let mut masked_card = get_masked_server_card(&deps);
    masked_card.usage_history_mut().set_use_count(4);
    masked_card
        .usage_history_mut()
        .set_use_date(Some(time_from_seconds(50)), 1);
    masked_card.set_billing_address_id("abc");
    let masked_metadata = masked_card.get_metadata();
    assert_eq!(masked_card.server_id(), masked_metadata.id);
    assert_eq!(
        masked_card.billing_address_id(),
        masked_metadata.billing_address_id
    );
    assert_eq!(
        masked_card.usage_history().use_count(),
        masked_metadata.use_count
    );
    assert_eq!(
        masked_card.usage_history().use_date(),
        masked_metadata.use_date
    );

    let mut full_card = get_full_server_card(&deps);
    full_card.usage_history_mut().set_use_count(6);
    full_card
        .usage_history_mut()
        .set_use_date(Some(time_from_seconds(100)), 1);
    full_card.set_billing_address_id("xyz");
    let full_metadata = full_card.get_metadata();
    assert_eq!(full_card.server_id(), full_metadata.id);
    assert_eq!(
        full_card.billing_address_id(),
        full_metadata.billing_address_id
    );
    assert_eq!(
        full_card.usage_history().use_count(),
        full_metadata.use_count
    );
    assert_eq!(full_card.usage_history().use_date(), full_metadata.use_date);
}

#[test]
fn set_metadata_matching_id() {
    let deps = TestDeps::default();
    let mut local_card = get_credit_card(&deps);
    let local_metadata = PaymentsMetadata {
        id: local_card.guid().to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(local_card.set_metadata(&local_metadata));
    assert_eq!(local_metadata.id, local_card.guid());
    assert_eq!(
        local_metadata.billing_address_id,
        local_card.billing_address_id()
    );
    assert_eq!(
        local_metadata.use_count,
        local_card.usage_history().use_count()
    );
    assert_eq!(
        local_metadata.use_date,
        local_card.usage_history().use_date()
    );

    let mut masked_card = get_masked_server_card(&deps);
    let masked_metadata = PaymentsMetadata {
        id: masked_card.server_id().to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(masked_card.set_metadata(&masked_metadata));
    assert_eq!(masked_metadata.id, masked_card.server_id());
    assert_eq!(
        masked_metadata.billing_address_id,
        masked_card.billing_address_id()
    );
    assert_eq!(
        masked_metadata.use_count,
        masked_card.usage_history().use_count()
    );
    assert_eq!(
        masked_metadata.use_date,
        masked_card.usage_history().use_date()
    );

    let mut full_card = get_full_server_card(&deps);
    let full_metadata = PaymentsMetadata {
        id: full_card.server_id().to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(full_card.set_metadata(&full_metadata));
    assert_eq!(full_metadata.id, full_card.server_id());
    assert_eq!(
        full_metadata.billing_address_id,
        full_card.billing_address_id()
    );
    assert_eq!(
        full_metadata.use_count,
        full_card.usage_history().use_count()
    );
    assert_eq!(full_metadata.use_date, full_card.usage_history().use_date());
}

#[test]
fn set_metadata_not_matching_id() {
    let deps = TestDeps::default();
    let mut local_card = get_credit_card(&deps);
    let local_metadata = PaymentsMetadata {
        id: "WrongId".to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(!local_card.set_metadata(&local_metadata));
    assert_ne!(local_metadata.id, local_card.guid());
    assert_ne!(
        local_metadata.billing_address_id,
        local_card.billing_address_id()
    );
    assert_ne!(
        local_metadata.use_count,
        local_card.usage_history().use_count()
    );
    assert_ne!(
        local_metadata.use_date,
        local_card.usage_history().use_date()
    );

    let mut masked_card = get_masked_server_card(&deps);
    let masked_metadata = PaymentsMetadata {
        id: "WrongId".to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(!masked_card.set_metadata(&masked_metadata));
    assert_ne!(masked_metadata.id, masked_card.server_id());
    assert_ne!(
        masked_metadata.billing_address_id,
        masked_card.billing_address_id()
    );
    assert_ne!(
        masked_metadata.use_count,
        masked_card.usage_history().use_count()
    );
    assert_ne!(
        masked_metadata.use_date,
        masked_card.usage_history().use_date()
    );

    let mut full_card = get_full_server_card(&deps);
    let full_metadata = PaymentsMetadata {
        id: "WrongId".to_string(),
        use_count: 100,
        use_date: time_from_seconds(50),
        billing_address_id: "billId1".to_string(),
    };
    assert!(!full_card.set_metadata(&full_metadata));
    assert_ne!(full_metadata.id, full_card.server_id());
    assert_ne!(
        full_metadata.billing_address_id,
        full_card.billing_address_id()
    );
    assert_ne!(
        full_metadata.use_count,
        full_card.usage_history().use_count()
    );
    assert_ne!(full_metadata.use_date, full_card.usage_history().use_date());
}

#[test]
fn has_same_number_as() {
    let deps = TestDeps::default();
    let mut local_card = get_credit_card(&deps);
    let masked_server_card = get_masked_server_card_visa(&deps);
    let mut full_server_card = get_full_server_card(&deps);

    assert!(local_card.has_same_number_as(&deps, &local_card));
    assert!(local_card.has_same_number_as(&deps, &masked_server_card));
    assert!(local_card.has_same_number_as(&deps, &full_server_card));
    assert!(masked_server_card.has_same_number_as(&deps, &masked_server_card));
    assert!(masked_server_card.has_same_number_as(&deps, &full_server_card));
    assert!(full_server_card.has_same_number_as(&deps, &full_server_card));

    local_card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111 1111 0006 1111");
    full_server_card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111 1111 2226 1111");
    assert!(local_card.has_same_number_as(&deps, &masked_server_card));
    assert!(!local_card.has_same_number_as(&deps, &full_server_card));
    assert!(masked_server_card.has_same_number_as(&deps, &full_server_card));
}

#[test]
fn has_same_expiration_date_as() {
    let deps = TestDeps::default();
    let mut card_1 = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card_1,
        &deps,
        "John Dillinger",
        "4111 1111 1111 1111",
        "09",
        "2017",
        "1",
    );
    let mut card_2 = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card_2,
        &deps,
        "John Dillinger",
        "4111 1111 1111 1111",
        "09",
        "2017",
        "1",
    );
    assert!(card_1.has_same_expiration_date_as(&card_2));

    set_credit_card_info(
        &mut card_2,
        &deps,
        "John Dillinger",
        "4111 1111 1111 1111",
        "09",
        "2018",
        "1",
    );
    assert!(!card_1.has_same_expiration_date_as(&card_2));

    set_credit_card_info(
        &mut card_2,
        &deps,
        "John Dillinger",
        "4111 1111 1111 1111",
        "01",
        "2017",
        "1",
    );
    assert!(!card_1.has_same_expiration_date_as(&card_2));

    set_credit_card_info(
        &mut card_2,
        &deps,
        "John Dillinger",
        "4111 1111 1111 1111",
        "01",
        "2018",
        "1",
    );
    assert!(!card_1.has_same_expiration_date_as(&card_2));
}

/// `SetExpirationYearFromStringTest`: the parameterized cases.
#[test]
fn set_expiration_year_from_string() {
    let deps = TestDeps::default();
    let cases: [(&str, i32); 7] = [
        ("2040", 2040),
        ("45", 2045),
        ("045", 2045),
        ("9", 2009),
        ("052045", 0),
        ("123", 0),
        ("y2045", 0),
    ];
    for (expiration_year, expected_year) in cases {
        let mut card = CreditCard::new(&deps);
        card.set_expiration_year_from_string(expiration_year);
        assert_eq!(
            card.expiration_year(),
            expected_year,
            "{expiration_year} {expected_year}"
        );
    }
}

/// `SetExpirationDateFromStringTest`: the parameterized cases.
#[test]
fn set_expiration_date_from_string() {
    let deps = TestDeps::default();
    let cases: [(&str, i32, i32); 22] = [
        ("10", 0, 0),
        ("1020451", 0, 0),
        ("105", 0, 0),
        ("0545", 5, 2045),
        ("52045", 0, 0),
        ("052045", 5, 2045),
        ("05/45", 5, 2045),
        ("5/2045", 5, 2045),
        ("05/2045", 5, 2045),
        ("05 / 45", 5, 2045),
        ("05 / 2045", 5, 2045),
        ("05-45", 5, 2045),
        ("5-2045", 5, 2045),
        ("05-2045", 5, 2045),
        ("05|45", 5, 2045),
        ("5|2045", 5, 2045),
        ("05|2045", 5, 2045),
        ("13/2016", 0, 2016),
        ("16/13", 0, 2013),
        ("May-2015", 0, 0),
        ("05-/2045", 0, 0),
        ("05_2045", 0, 0),
    ];
    for (expiration_date, expected_month, expected_year) in cases {
        let mut card = CreditCard::new(&deps);
        card.set_expiration_date_from_string(expiration_date);
        assert_eq!(card.expiration_month(), expected_month, "{expiration_date}");
        assert_eq!(card.expiration_year(), expected_year, "{expiration_date}");
    }
}

/// `SetExpirationDateFromString` with a month that has a trailing space: the
/// regular expression accepts "1 2045" and splits it into "1 " and "2045", with
/// no separator. `base::StringToInt("1 ")` writes 1 to its output, and the C++
/// code uses that value, so the month is 1.
#[test]
fn set_expiration_date_from_string_keeps_partial_month_value() {
    let deps = TestDeps::default();
    let mut card = new_card(&deps);
    card.set_expiration_date_from_string("1 2045");
    assert_eq!(card.expiration_month(), 1);
    assert_eq!(card.expiration_year(), 2045);
}

/// `CreditCard::Compare` orders `server_id_` as a `std::string`, by bytes. U+1F600
/// is `F0 9F 98 80` in UTF-8 and U+FF5E is `EF BD 9E`, so the bytes put U+1F600
/// after U+FF5E. As UTF-16 units they would come before it.
#[test]
fn compare_std_string_fields_by_bytes() {
    let deps = TestDeps::default();
    let mut supplementary = new_card(&deps);
    supplementary.set_server_id("\u{1F600}");
    let mut bmp = new_card(&deps);
    bmp.set_server_id("\u{FF5E}");
    assert_eq!(supplementary.compare(&deps, &bmp), 1);
    assert_eq!(bmp.compare(&deps, &supplementary), -1);
}

#[test]
fn copy() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    set_credit_card_info_with_cvc(
        &mut a,
        &deps,
        "John Dillinger",
        "123456789012",
        "01",
        "2010",
        &deps.random_uuid(),
        "",
    );
    let b = a.clone();
    assert!(a.equals(&deps, &b));
}

struct IsLocalOrServerDuplicateOfTestCase {
    first_card_record_type: RecordType,
    first_card_name: &'static str,
    first_card_number: &'static str,
    first_card_exp_mo: &'static str,
    first_card_exp_yr: &'static str,
    first_billing_address_id: &'static str,
    second_card_record_type: RecordType,
    second_card_name: &'static str,
    second_card_number: &'static str,
    second_card_exp_mo: &'static str,
    second_card_exp_yr: &'static str,
    second_billing_address_id: &'static str,
    second_card_issuer_network: Option<&'static str>,
    is_local_or_server_duplicate: bool,
}

#[test]
fn is_local_or_server_duplicate_of() {
    use RecordType::{FullServerCard as FULL, LocalCard as LOCAL, MaskedServerCard as MASKED};
    let cases = [
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "",
            first_card_number: "",
            first_card_exp_mo: "",
            first_card_exp_yr: "",
            first_billing_address_id: "",
            second_card_record_type: LOCAL,
            second_card_name: "",
            second_card_number: "",
            second_card_exp_mo: "",
            second_card_exp_yr: "",
            second_billing_address_id: "",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: false,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "",
            first_card_number: "",
            first_card_exp_mo: "",
            first_card_exp_yr: "",
            first_billing_address_id: "",
            second_card_record_type: FULL,
            second_card_name: "",
            second_card_number: "",
            second_card_exp_mo: "",
            second_card_exp_yr: "",
            second_billing_address_id: "",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: FULL,
            first_card_name: "",
            first_card_number: "",
            first_card_exp_mo: "",
            first_card_exp_yr: "",
            first_billing_address_id: "",
            second_card_record_type: FULL,
            second_card_name: "",
            second_card_number: "",
            second_card_exp_mo: "",
            second_card_exp_yr: "",
            second_billing_address_id: "",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: false,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "John Dillinger",
            first_card_number: "423456789012",
            first_card_exp_mo: "01",
            first_card_exp_yr: "2010",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "J Dillinger",
            first_card_number: "423456789012",
            first_card_exp_mo: "01",
            first_card_exp_yr: "2010",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: false,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "",
            first_card_number: "423456789012",
            first_card_exp_mo: "01",
            first_card_exp_yr: "2010",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "",
            first_card_number: "423456789012",
            first_card_exp_mo: "",
            first_card_exp_yr: "",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "",
            first_card_number: "423456789012",
            first_card_exp_mo: "",
            first_card_exp_yr: "",
            first_billing_address_id: "1",
            second_card_record_type: MASKED,
            second_card_name: "John Dillinger",
            second_card_number: "9012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: Some(VISA_CARD),
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "John Dillinger",
            first_card_number: "4234-5678-9012",
            first_card_exp_mo: "01",
            first_card_exp_yr: "2010",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "1",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: true,
        },
        IsLocalOrServerDuplicateOfTestCase {
            first_card_record_type: LOCAL,
            first_card_name: "John Dillinger",
            first_card_number: "4234-5678-9012",
            first_card_exp_mo: "01",
            first_card_exp_yr: "2010",
            first_billing_address_id: "1",
            second_card_record_type: FULL,
            second_card_name: "John Dillinger",
            second_card_number: "423456789012",
            second_card_exp_mo: "01",
            second_card_exp_yr: "2010",
            second_billing_address_id: "2",
            second_card_issuer_network: None,
            is_local_or_server_duplicate: false,
        },
    ];
    for test_case in cases {
        let deps = TestDeps::default();
        let mut a = CreditCard::new(&deps);
        a.set_record_type(test_case.first_card_record_type);
        set_credit_card_info(
            &mut a,
            &deps,
            test_case.first_card_name,
            test_case.first_card_number,
            test_case.first_card_exp_mo,
            test_case.first_card_exp_yr,
            test_case.first_billing_address_id,
        );
        let mut b = CreditCard::new(&deps);
        b.set_record_type(test_case.second_card_record_type);
        set_credit_card_info(
            &mut b,
            &deps,
            test_case.second_card_name,
            test_case.second_card_number,
            test_case.second_card_exp_mo,
            test_case.second_card_exp_yr,
            test_case.second_billing_address_id,
        );
        if test_case.second_card_record_type == RecordType::MaskedServerCard {
            if let Some(network) = test_case.second_card_issuer_network {
                b.set_network_for_masked_card(network);
            }
        }
        assert_eq!(
            a.is_local_or_server_duplicate_of(&deps, &b),
            test_case.is_local_or_server_duplicate,
            "when comparing cards {} and {}",
            a.label(&deps),
            b.label(&deps)
        );
        assert_eq!(
            b.is_local_or_server_duplicate_of(&deps, &a),
            test_case.is_local_or_server_duplicate,
            "when comparing cards {} and {}",
            b.label(&deps),
            a.label(&deps)
        );
    }
}

/// `BenefitSourceConversionTest`: each enum value with its string.
#[test]
fn benefit_source_conversion() {
    let cases = [
        (BenefitSource::kSourceUnknown, ""),
        (
            BenefitSource::kSourceAmex,
            crate::constants::AMEX_CARD_BENEFIT_SOURCE,
        ),
        (
            BenefitSource::kSourceBmo,
            crate::constants::BMO_CARD_BENEFIT_SOURCE,
        ),
        (
            BenefitSource::kSourceCurinos,
            crate::constants::CURINOS_CARD_BENEFIT_SOURCE,
        ),
    ];
    for (benefit_source_enum, benefit_source_string) in cases {
        assert_eq!(
            benefit_source_string,
            get_benefit_source_string_from_enum(benefit_source_enum)
        );
        assert_eq!(
            benefit_source_enum,
            get_enum_from_benefit_source_string(benefit_source_string)
        );
    }
}

#[test]
fn matching_card_details() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    let mut b = CreditCard::new(&deps);
    assert!(a.matching_card_details(&deps, &b));
    assert!(b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::LocalCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    assert!(a.matching_card_details(&deps, &b));
    assert!(b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::LocalCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111222222221111");
    assert!(!a.matching_card_details(&deps, &b));
    assert!(!b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::FullServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111222222221111");
    assert!(!a.matching_card_details(&deps, &b));
    assert!(!b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::MaskedServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4331111111111111");
    assert!(a.matching_card_details(&deps, &b));
    assert!(b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::MaskedServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_record_type(RecordType::FullServerCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4331111111111111");
    assert!(a.matching_card_details(&deps, &b));
    assert!(b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::MaskedServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "01");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2025");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "");
    assert!(a.matching_card_details(&deps, &b));
    assert!(b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::MaskedServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "01");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "03");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "");
    assert!(!a.matching_card_details(&deps, &b));
    assert!(!b.matching_card_details(&deps, &a));

    a.set_record_type(RecordType::MaskedServerCard);
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "");
    a.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2025");
    b.set_record_type(RecordType::LocalCard);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2026");
    assert!(!a.matching_card_details(&deps, &b));
    assert!(!b.matching_card_details(&deps, &a));
}

/// `GetYearInTheFuture()`: the year four years from now, as a string.
fn get_year_in_the_future() -> String {
    let (year, _) = utc_year_month(AutofillClock::now());
    (year + 4).to_string()
}

#[test]
fn icon_resource_id_test() {
    assert_eq!(
        icon_resource_id(Icon::CardAmericanExpress),
        ImageResourceId::AutofillMetadataCcAmexNew
    );
    assert_eq!(
        icon_resource_id(Icon::CardDiners),
        ImageResourceId::AutofillMetadataCcDiners
    );
    assert_eq!(
        icon_resource_id(Icon::CardDiscover),
        ImageResourceId::AutofillMetadataCcDiscover
    );
    assert_eq!(
        icon_resource_id(Icon::CardElo),
        ImageResourceId::AutofillMetadataCcElo
    );
    assert_eq!(
        icon_resource_id(Icon::CardJcb),
        ImageResourceId::AutofillMetadataCcJcb
    );
    assert_eq!(
        icon_resource_id(Icon::CardMasterCard),
        ImageResourceId::AutofillMetadataCcMastercard
    );
    assert_eq!(
        icon_resource_id(Icon::CardMir),
        ImageResourceId::AutofillMetadataCcMir
    );
    assert_eq!(
        icon_resource_id(Icon::CardTroy),
        ImageResourceId::AutofillMetadataCcTroy
    );
    assert_eq!(
        icon_resource_id(Icon::CardUnionPay),
        ImageResourceId::AutofillMetadataCcUnionpay
    );
    assert_eq!(
        icon_resource_id(Icon::CardVerve),
        ImageResourceId::AutofillMetadataCcVerve
    );
    assert_eq!(
        icon_resource_id(Icon::CardVisa),
        ImageResourceId::AutofillMetadataCcVisa
    );
}

#[test]
fn icon_resource_id_from_string() {
    assert_eq!(
        icon_resource_id_from_str(AMERICAN_EXPRESS_CARD),
        ImageResourceId::AutofillMetadataCcAmexNew
    );
    assert_eq!(
        icon_resource_id_from_str(DINERS_CARD),
        ImageResourceId::AutofillMetadataCcDiners
    );
    assert_eq!(
        icon_resource_id_from_str(DISCOVER_CARD),
        ImageResourceId::AutofillMetadataCcDiscover
    );
    assert_eq!(
        icon_resource_id_from_str(ELO_CARD),
        ImageResourceId::AutofillMetadataCcElo
    );
    assert_eq!(
        icon_resource_id_from_str(JCB_CARD),
        ImageResourceId::AutofillMetadataCcJcb
    );
    assert_eq!(
        icon_resource_id_from_str(MASTER_CARD),
        ImageResourceId::AutofillMetadataCcMastercard
    );
    assert_eq!(
        icon_resource_id_from_str(MIR_CARD),
        ImageResourceId::AutofillMetadataCcMir
    );
    assert_eq!(
        icon_resource_id_from_str(TROY_CARD),
        ImageResourceId::AutofillMetadataCcTroy
    );
    assert_eq!(
        icon_resource_id_from_str(UNION_PAY),
        ImageResourceId::AutofillMetadataCcUnionpay
    );
    assert_eq!(
        icon_resource_id_from_str(VERVE_CARD),
        ImageResourceId::AutofillMetadataCcVerve
    );
    assert_eq!(
        icon_resource_id_from_str(VISA_CARD),
        ImageResourceId::AutofillMetadataCcVisa
    );
}

#[test]
fn update_from_imported_card_updated_with_name_and_expiration_date() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(!a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "J. Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "08"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        year_in_future
    );
}

#[test]
fn update_from_imported_card_updated_with_name_and_invalid_expiration_date_month() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "0");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(!a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "J. Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_updated_with_name_and_invalid_expiration_date_year() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "09");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(!a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "J. Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_updated_with_empty_name_and_valid_expiration_date() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(!a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "08"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        year_in_future
    );
}

#[test]
fn update_from_imported_card_verified_card_not_updated_with_empty_expiration_date_month() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    a.set_is_user_confirmed(true);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "0");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_verified_card_not_updated_with_empty_expiration_date_year() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    a.set_is_user_confirmed(true);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "09");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "0");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_verified_card_not_updated_with_different_name() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    a.set_is_user_confirmed(true);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2017");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_expired_verified_card_not_updated_with_different_name() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    a.set_is_user_confirmed(true);
    a.set_expiration_year(2010);
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "J. Dillinger");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2010"
    );
}

const INVALID_NUMBERS: [&str; 4] = [
    "4111 1111 112",
    "41111111111111111115",
    "4111-1111-1111-1110",
    "3056 9309 0259 04aa",
];

const VALID_NICKNAMES: [&str; 5] = [
    "Grocery Card",
    "Two percent Cashback",
    "Mastercard \u{1F4B3}",
    "\u{634}\u{63a}\u{645}\u{688}",
    "\u{434}\u{444}\u{431}\u{44A}",
];

const INVALID_NICKNAMES: [&str; 4] = [
    "Nickname length exceeds 25 characters",
    "\t\r\n  ",
    "CVC: 123",
    "1% cashback",
];

const EMPTY_NICKNAME: &str = "";

/// Sets the clock that [`AutofillClock::now`] reads, and restores the previous
/// one when dropped.
struct TestClockGuard {
    previous: Option<Rc<dyn Clock>>,
}

impl TestClockGuard {
    fn install(clock: &TestClock) -> Self {
        let previous = AutofillClock::set_test_clock_for_test(Some(Rc::new(clock.clone())));
        Self { previous }
    }
}

impl Drop for TestClockGuard {
    fn drop(&mut self) {
        AutofillClock::set_test_clock_for_test(self.previous.take());
    }
}

#[test]
fn compare() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    let mut b = CreditCard::new(&deps);
    // Empty cards are the same.
    assert_eq!(a.compare(&deps, &b), 0);
    // GUIDs don't count.
    a.set_guid(&deps.random_uuid());
    b.set_guid(&deps.random_uuid());
    assert_eq!(a.compare(&deps, &b), 0);
    // Different types of server cards don't count.
    a.set_record_type(RecordType::MaskedServerCard);
    b.set_record_type(RecordType::FullServerCard);
    assert_eq!(a.compare(&deps, &b), 0);
    // Difference in nickname counts.
    a.set_nickname("My Visa Card");
    b.set_nickname("Grocery Cashback Card");
    assert!(a.compare(&deps, &b) > 0);
    a.set_nickname("");
    b.set_nickname("");
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_record_type(RecordType::LocalCard);
    b.set_record_type(RecordType::FullServerCard);
    assert!(a.compare(&deps, &b) < 0);
    a.set_record_type(RecordType::MaskedServerCard);
    b.set_record_type(RecordType::LocalCard);
    assert!(a.compare(&deps, &b) > 0);
    a.set_record_type(RecordType::MaskedServerCard);
    b.set_record_type(RecordType::MaskedServerCard);
    a.set_card_issuer(Issuer::kIssuerUnknown);
    b.set_card_issuer(Issuer::kGoogle);
    assert!(a.compare(&deps, &b) < 0);
    a.set_card_issuer(Issuer::kIssuerUnknown);
    b.set_card_issuer(Issuer::kExternalIssuer);
    assert!(a.compare(&deps, &b) < 0);
    a.set_card_issuer(Issuer::kExternalIssuer);
    b.set_card_issuer(Issuer::kExternalIssuer);
    a.set_benefit_source("bmo");
    b.set_benefit_source("amex");
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_benefit_source("bmo");
    b.set_benefit_source("bmo");
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_issuer_id("amex");
    b.set_issuer_id("capitalone");
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_issuer_id("");
    b.set_issuer_id("");
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_cvc("1234");
    b.set_cvc("987");
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_cvc("1234");
    b.set_cvc("");
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_cvc("");
    b.set_cvc("");
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_cvc("123");
    b.set_cvc("123");
    assert_eq!(a.compare(&deps, &b), 0);
    set_credit_card_info(&mut a, &deps, "Jimmy", "", "", "", "");
    set_credit_card_info(&mut b, &deps, "Ringo", "", "", "", "");
    assert!(a.compare(&deps, &b) < 0);
    assert!(b.compare(&deps, &a) > 0);
}

#[test]
fn compare_card_info_retrieval_enrollment_state() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    let mut b = CreditCard::new(&deps);
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalUnenrolledAndNotEligible,
    );
    b.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalEnrolled,
    );
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalUnspecified,
    );
    b.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalEnrolled,
    );
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalUnspecified,
    );
    b.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalUnspecified,
    );
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalEnrolled,
    );
    b.set_card_info_retrieval_enrollment_state(
        CardInfoRetrievalEnrollmentState::kRetrievalEnrolled,
    );
    assert_eq!(a.compare(&deps, &b), 0);
}

#[test]
fn compare_card_creation_source() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    let mut b = CreditCard::new(&deps);
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_card_creation_source(CardCreationSource::kCreationSourceChromePayments);
    b.set_card_creation_source(CardCreationSource::kCreationSourceNonChromePayments);
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_card_creation_source(CardCreationSource::kCreationSourceUnspecified);
    b.set_card_creation_source(CardCreationSource::kCreationSourceChromePayments);
    assert_ne!(a.compare(&deps, &b), 0);
    a.set_card_creation_source(CardCreationSource::kCreationSourceUnspecified);
    b.set_card_creation_source(CardCreationSource::kCreationSourceUnspecified);
    assert_eq!(a.compare(&deps, &b), 0);
    a.set_card_creation_source(CardCreationSource::kCreationSourceChromePayments);
    b.set_card_creation_source(CardCreationSource::kCreationSourceChromePayments);
    assert_eq!(a.compare(&deps, &b), 0);
}

#[test]
fn update_from_imported_card_expired_verified_card_updated_with_same_name() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    a.set_is_user_confirmed(true);
    a.set_expiration_year(2010);
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "08"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        year_in_future
    );
}

#[test]
fn update_from_imported_card_expired_original_card_verified_updated_with_expired_card() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    a.set_is_user_confirmed(true);
    a.set_expiration_year(2010);
    b.set_guid(&deps.random_uuid());
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2009");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2010"
    );
}

#[test]
fn update_from_imported_card_verified_card_updated_with_verified_card() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    a.set_is_user_confirmed(true);
    b.set_guid(&deps.random_uuid());
    b.set_is_user_confirmed(true);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "08"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        year_in_future
    );
}

#[test]
fn update_from_imported_card_verified_card_not_updated_with_different_card() {
    let deps = TestDeps::default();
    let year_in_future = get_year_in_the_future();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    a.set_is_user_confirmed(true);
    b.set_guid(&deps.random_uuid());
    b.set_is_user_confirmed(true);
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    b.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "08");
    b.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &year_in_future,
    );
    assert!(!a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
}

#[test]
fn update_from_imported_card_update_empty_cvc() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info_with_cvc(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
        "",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_cvc("123");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
    assert_eq!(a.cvc(), "123");
}

#[test]
fn update_from_imported_card_update_existing_cvc() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info_with_cvc(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
        "123",
    );
    let mut a = original_card.clone();
    let mut b = a.clone();
    b.set_guid(&deps.random_uuid());
    b.set_cvc("456");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
    assert_eq!(a.cvc(), "456");
}

#[test]
fn update_from_imported_card_verified_card_not_updated_with_cvc() {
    let deps = TestDeps::default();
    let mut original_card = CreditCard::new(&deps);
    set_credit_card_info_with_cvc(
        &mut original_card,
        &deps,
        "John Dillinger",
        "123456789012",
        "09",
        "2017",
        "1",
        "123",
    );
    let mut a = original_card.clone();
    a.set_is_user_confirmed(true);
    let mut b = a.clone();
    b.set_is_user_confirmed(false);
    b.set_guid(&deps.random_uuid());
    b.set_cvc("789");
    assert!(a.update_from_imported_card(&deps, &b, Some("en-US")));
    assert!(a.is_user_confirmed());
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL),
        "John Dillinger"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "09"
    );
    assert_eq!(
        a.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR),
        "2017"
    );
    assert_eq!(a.cvc(), "123");
}

#[test]
fn is_valid_card_number_and_expiry_date() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    let (year, month) = utc_year_month(AutofillClock::now());
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, &month.to_string());
    card.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        &(year - 1).to_string(),
    );
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111111111111111");
    assert!(!card.is_valid(&deps));
    assert!(!card.has_valid_expiration_date(&deps));
    assert!(card.has_valid_card_number(&deps));

    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "12");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, "2999");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "41111");
    assert!(!card.is_valid(&deps));

    for valid_number in VALID_NUMBERS {
        card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, valid_number);
        assert!(card.is_valid(&deps), "{valid_number}");
        assert!(card.has_valid_card_number(&deps), "{valid_number}");
        assert!(card.has_valid_expiration_date(&deps), "{valid_number}");
    }
    for invalid_number in INVALID_NUMBERS {
        card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, invalid_number);
        assert!(!card.is_valid(&deps), "{invalid_number}");
        assert!(card.has_valid_expiration_date(&deps), "{invalid_number}");
        assert!(!card.has_valid_card_number(&deps), "{invalid_number}");
    }
}

#[test]
fn has_non_empty_valid_nickname() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    for valid_nickname in VALID_NICKNAMES {
        card.set_nickname(valid_nickname);
        assert!(card.has_non_empty_valid_nickname(), "{valid_nickname}");
    }
    for invalid_nickname in INVALID_NICKNAMES {
        card.set_nickname(invalid_nickname);
        assert!(!card.has_non_empty_valid_nickname(), "{invalid_nickname}");
    }
    card.set_nickname(EMPTY_NICKNAME);
    assert!(!card.has_non_empty_valid_nickname());
}

#[test]
fn is_nickname_valid_test() {
    for valid_nickname in VALID_NICKNAMES {
        assert!(is_nickname_valid(valid_nickname), "{valid_nickname}");
    }
    assert!(is_nickname_valid(EMPTY_NICKNAME));
    for invalid_nickname in INVALID_NICKNAMES {
        assert!(!is_nickname_valid(invalid_nickname), "{invalid_nickname}");
    }
}

#[test]
fn set_raw_info_credit_card_number() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card,
        &deps,
        "Bob Dylan",
        "4321-5432-6543-xxxx",
        "07",
        "2013",
        "1",
    );
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER),
        "4321-5432-6543-xxxx"
    );
}

#[test]
fn set_expiration_month() {
    let deps = TestDeps::default();
    let en = Some("en-US");
    let mut card = CreditCard::new(&deps);
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "05");
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "05"
    );
    assert_eq!(card.expiration_month(), 5);
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "7");
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "07"
    );
    assert_eq!(card.expiration_month(), 7);
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "January");
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "07"
    );
    assert_eq!(card.expiration_month(), 7);
    card.set_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "January", en);
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "01"
    );
    assert_eq!(card.expiration_month(), 1);
    card.set_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH, "Apr", en);
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "04"
    );
    assert_eq!(card.expiration_month(), 4);
    card.set_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_MONTH,
        "FÉVRIER",
        Some("fr-FR"),
    );
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "02"
    );
    assert_eq!(card.expiration_month(), 2);
    card.set_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_MONTH,
        "MayTheForceBeWithYou",
        en,
    );
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "02"
    );
    assert_eq!(card.expiration_month(), 2);
    card.set_info(
        &deps,
        FieldType::CREDIT_CARD_EXP_MONTH,
        "SecretMay2026!",
        en,
    );
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_EXP_MONTH),
        "02"
    );
    assert_eq!(card.expiration_month(), 2);
}

#[test]
fn set_nickname_test() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    card.set_nickname("Grocery card");
    assert_eq!(card.nickname(), "Grocery card");
    card.set_nickname("  Grocery card  ");
    assert_eq!(card.nickname(), "Grocery card");
    card.set_nickname("\r\n Grocery\ncard \r\n");
    assert_eq!(card.nickname(), "Grocery card");
    card.set_nickname(" \tGrocery\t card\t ");
    assert_eq!(card.nickname(), "Grocery  card");
    card.set_nickname("\n\t Grocery \tcard \n \r\n");
    assert_eq!(card.nickname(), "Grocery  card");
}

#[test]
fn credit_card_type() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_TYPE, "Visa");
    assert_eq!(card.get_raw_info(&deps, FieldType::CREDIT_CARD_TYPE), "");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4111 1111 1111 1111");
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_TYPE),
        "Visa"
    );
}

#[test]
fn credit_card_verification_code() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_VERIFICATION_CODE, "999");
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_VERIFICATION_CODE),
        "999"
    );
    assert_eq!(card.cvc(), "999");
    card.set_raw_info(
        &deps,
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
        "999",
    );
    assert_eq!(
        card.get_raw_info(&deps, FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE),
        "999"
    );
    assert_eq!(card.cvc(), "999");
}

#[test]
fn is_settable_type() {
    assert!(CreditCard::is_settable_type(
        FieldType::CREDIT_CARD_NAME_FULL
    ));
    assert!(CreditCard::is_settable_type(FieldType::CREDIT_CARD_NUMBER));
    assert!(CreditCard::is_settable_type(
        FieldType::CREDIT_CARD_EXP_MONTH
    ));
    assert!(CreditCard::is_settable_type(
        FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR
    ));
    assert!(CreditCard::is_settable_type(
        FieldType::CREDIT_CARD_VERIFICATION_CODE
    ));
    assert!(CreditCard::is_settable_type(
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE
    ));
    assert!(!CreditCard::is_settable_type(FieldType::CREDIT_CARD_TYPE));
    assert!(!CreditCard::is_settable_type(FieldType::NAME_FULL));
}

#[test]
fn is_deletable() {
    let deps = TestDeps::default();
    let arbitrary_time = Time::from_time_t(1_000_000_000);
    let clock = TestClock::default();
    clock.set_now(
        arbitrary_time + K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA + TimeDelta::from_days(1),
    );
    let _guard = TestClockGuard::install(&clock);

    let mut card = CreditCard::new(&deps);
    card.usage_history_mut()
        .set_use_date(Some(arbitrary_time), 1);
    let (now_year, _) = utc_year_month(AutofillClock::now());
    card.set_expiration_year(now_year - 5);
    card.set_expiration_month(1);
    assert!(card.is_expired(
        &deps,
        AutofillClock::now() - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA
    ));
    assert!(card.is_deletable(&deps));

    card.set_expiration_year(now_year + 5);
    assert!(!card.is_expired(
        &deps,
        AutofillClock::now() - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA
    ));
    assert!(!card.is_deletable(&deps));
}

#[test]
fn label_pieces_with_nickname() {
    if !should_use_new_fop_display() {
        return;
    }
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    card.set_nickname("Nickname");
    let network_and_last_four = format!("Mastercard  {}", obfuscated_card_digits("5100", 2));
    assert_eq!(card.label_pieces(&deps).0, "Nickname");
    assert_eq!(card.label_pieces(&deps).1, network_and_last_four);
}

#[test]
fn label_pieces_without_nickname() {
    if !should_use_new_fop_display() {
        return;
    }
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    set_credit_card_info(
        &mut card,
        &deps,
        "John Dillinger",
        "5105 1051 0510 5100",
        "01",
        "2020",
        "1",
    );
    let network_and_last_four = format!("Mastercard  {}", obfuscated_card_digits("5100", 2));
    assert_eq!(card.label_pieces(&deps).0, network_and_last_four);
    assert_eq!(card.label_pieces(&deps).1, "");
}

#[test]
fn last_four_digits() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    assert_eq!(card.last_four_digits(&deps), "");
    assert_eq!(
        get_obfuscated_string_for_card_digits(4, ""),
        card.obfuscated_number_with_visible_last_four_digits(&deps, 4)
    );
    set_credit_card_info(
        &mut card,
        &deps,
        "Baby Face Nelson",
        "5212341234123489",
        "01",
        "2010",
        "1",
    );
    assert_eq!(card.last_four_digits(&deps), "3489");
    assert_eq!(
        get_obfuscated_string_for_card_digits(4, "3489"),
        card.obfuscated_number_with_visible_last_four_digits(&deps, 4)
    );
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "3489");
    assert_eq!(card.last_four_digits(&deps), "3489");
    assert_eq!(
        get_obfuscated_string_for_card_digits(4, "3489"),
        card.obfuscated_number_with_visible_last_four_digits(&deps, 4)
    );
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "489");
    assert_eq!(card.last_four_digits(&deps), "489");
    assert_eq!(
        get_obfuscated_string_for_card_digits(4, "489"),
        card.obfuscated_number_with_visible_last_four_digits(&deps, 4)
    );
}

#[test]
fn full_digits_for_display() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    assert_eq!(card.full_digits_for_display(&deps), "");
    set_credit_card_info(
        &mut card,
        &deps,
        "Baby Face Nelson",
        "5212341234123489",
        "01",
        "2010",
        "1",
    );
    assert_eq!(card.full_digits_for_display(&deps), "5212 3412 3412 3489");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "5212-3412-3412-3489");
    assert_eq!(card.full_digits_for_display(&deps), "5212 3412 3412 3489");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "378282246310005");
    assert_eq!(card.full_digits_for_display(&deps), "3782 822463 10005");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "3782822463100052");
    assert_eq!(card.full_digits_for_display(&deps), "3782 8224 6310 0052");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "998282246310005");
    assert_eq!(card.full_digits_for_display(&deps), "998282246310005");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "4532261615476013542");
    assert_eq!(card.full_digits_for_display(&deps), "4532261615476013542");
    card.set_raw_info(&deps, FieldType::CREDIT_CARD_NUMBER, "3489");
    assert_eq!(card.full_digits_for_display(&deps), "3489");
}

#[test]
fn is_bnpl_card() {
    let deps = TestDeps::default();
    let mut card = CreditCard::new(&deps);
    assert!(!card.is_bnpl_card());
    card.set_is_bnpl_card(true);
    assert!(card.is_bnpl_card());
    card.set_is_bnpl_card(false);
    assert!(!card.is_bnpl_card());
}

/// `ShouldUpdateExpirationTest`: the parameterized cases.
#[test]
fn should_update_expiration() {
    let deps = TestDeps::default();
    let one_year = TimeDelta::from_days(365);
    let one_month = TimeDelta::from_days(31);
    let current = TimeDelta::from_days(0);
    use RecordType::{FullServerCard as FULL, LocalCard as LOCAL, MaskedServerCard as MASKED};
    let cases: [(bool, TimeDelta, RecordType); 15] = [
        (true, -one_year, LOCAL),
        (true, -one_year, FULL),
        (true, -one_year, MASKED),
        (true, -one_month, LOCAL),
        (true, -one_month, FULL),
        (true, -one_month, MASKED),
        (false, current, LOCAL),
        (false, current, FULL),
        (false, current, MASKED),
        (false, one_month, LOCAL),
        (false, one_month, MASKED),
        (false, one_month, FULL),
        (false, one_year, LOCAL),
        (false, one_year, MASKED),
        (false, one_year, FULL),
    ];
    for (expected, delta, record_type) in cases {
        let (year, month) = utc_year_month(AutofillClock::now() + delta);
        let mut card = CreditCard::new(&deps);
        card.set_expiration_month(month);
        card.set_expiration_year(year);
        card.set_record_type(record_type);
        assert_eq!(
            card.should_update_expiration(&deps),
            expected,
            "{record_type:?} {delta:?}"
        );
    }
}

#[test]
fn assignment_operator() {
    let deps = TestDeps::default();
    let mut a = CreditCard::new(&deps);
    set_credit_card_info(
        &mut a,
        &deps,
        "John Dillinger",
        "123456789012",
        "01",
        "2010",
        "1",
    );
    // Result of assignment should be logically equal to the original profile.
    let b = a.clone();
    assert!(a.equals(&deps, &b));
    // Assignment to self should not change the profile value.
    a = a.clone();
    assert!(a.equals(&deps, &b));
}
