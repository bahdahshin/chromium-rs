// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Ports of data_model_util_unittest.cc. The locale data is the English data of
// ICU, which `TestDeps` gives for the `en` locales only. The cases that need the
// data of other locales are not ported, see lib.rs.

use super::*;
use chromium_base::feature::FeatureList;

const FULL_MONTHS: [&str; 12] = [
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
];

const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

// The en-GB abbreviation of September is "Sept" in CLDR.
const EN_GB_SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec",
];

// The French month names of CLDR.
const FR_FULL_MONTHS: [&str; 12] = [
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
];

const FR_SHORT_MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

// The month names of ICU for the locales of the tests, and a search that
// ignores case and accents.
struct TestDeps {
    features: FeatureList,
}

impl TestDeps {
    fn new() -> Self {
        Self {
            features: FeatureList::default(),
        }
    }
}

// The lowercase letter of `c` without its accent, for the Latin letters of the
// tests. Other characters are only lowercased.
fn fold_accent(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    match lower {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

impl DataModelUtilDeps for TestDeps {
    fn is_enabled(&self, feature: &Feature) -> bool {
        self.features.is_enabled(feature)
    }

    fn month_names(
        &self,
        locale: &str,
        _context: MonthContext,
        width: MonthWidth,
    ) -> Option<Vec<String>> {
        let names = match (locale, width) {
            ("fr" | "fr-FR", MonthWidth::Wide) => FR_FULL_MONTHS.as_slice(),
            ("fr" | "fr-FR", MonthWidth::Abbreviated) => FR_SHORT_MONTHS.as_slice(),
            ("en-GB", MonthWidth::Wide) => FULL_MONTHS.as_slice(),
            ("en-GB", MonthWidth::Abbreviated) => EN_GB_SHORT_MONTHS.as_slice(),
            (l, MonthWidth::Wide) if l == "en" || l.starts_with("en-") => FULL_MONTHS.as_slice(),
            (l, MonthWidth::Abbreviated) if l == "en" || l.starts_with("en-") => {
                SHORT_MONTHS.as_slice()
            }
            _ => return None,
        };
        Some(names.iter().map(|s| s.to_string()).collect())
    }

    fn is_combining_mark(&self, c: char) -> bool {
        // The combining diacritical marks block, which the tests use.
        ('\u{0300}'..='\u{036f}').contains(&c)
    }

    fn find_ignoring_case_and_accents(&self, pattern: &str, text: &str) -> Option<(usize, usize)> {
        if pattern.is_empty() {
            return None;
        }
        for (start, _) in text.char_indices() {
            let mut text_chars = text[start..].chars();
            let mut matched = true;
            let mut end = start;
            for p in pattern.chars() {
                match text_chars.next() {
                    Some(t) if fold_accent(t) == fold_accent(p) => {
                        end += t.len_utf8();
                    }
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                return Some((start, end));
            }
        }
        None
    }
}

fn parse(date: &str, format: &str) -> Option<Date> {
    let mut result = Date::default();
    let mut wildcard = None;
    if parse_date(date, format, &mut result, &mut wildcard) {
        Some(result)
    } else {
        None
    }
}

fn d(year: i32, month: i32, day: i32) -> Date {
    Date { year, month, day }
}

// Tests the constraints defined in the documentation of IsValidDateFormat().
#[test]
fn is_valid_date_format_test() {
    for valid in [
        "YYYY-MM-DD",
        "YYYY - MM - DD",
        "YYYY-MM",
        "YYYY",
        "DD.MM.YYYY",
        "DD . MM . YYYY",
        "DD/MM/YYYY",
        "DD / MM / YYYY",
        "MM/DD/YYYY",
        "MM / DD / YYYY",
        "YYYY MM DD",
        "YYYYMMDD",
        "YY.M.D",
        "D.M.YY",
        "YY.M.D",
        "YY-M",
        "D/M",
    ] {
        assert!(is_valid_date_format(valid), "{valid}");
    }
    for invalid in [
        "DD/MM-YYYY",
        " DD/MM/YYYY",
        "DD/MM/YYYY ",
        "DD_MM_YYYY ",
        "DDMM-YYYY",
        "DD-MMYYYY",
        "YYDDMMYY",
        "YYYYMMD",
        "DMMYYYY",
        "YYYYMDD",
        "YYMMD",
        "DMMYY",
        "YYMDD",
        "DDMYY",
        "YYD",
        "DYY",
        "YYM",
        "MYY",
        "YYYYD",
        "DYYYY",
        "YYYYM",
        "MYYYY",
        "D.MYYYY",
        "DM.YYYY",
        "D.MYY",
        "DM.YY",
        "DM",
        "YYY",
        "Y",
        "MMM",
        "DDD",
        "yyyy",
        "DD//YYYY",
        "/MM/YYYY",
        "DD/MM/",
        "/MM/",
        "//",
        "/",
        ".",
        "-",
        " / ",
        " . ",
        " - ",
        "",
        "_",
        " _ ",
        // "*" and "+" are wildcards in ParseDate() but not valid date formats.
        "DD*MM*YYYY",
        "DD+MM+YYYY",
    ] {
        assert!(!is_valid_date_format(invalid), "{invalid}");
    }
}

// Tests that ParseDate() extracts the right date from a format string.
#[test]
fn parse_date_test() {
    assert_eq!(parse("2025-12-11", "YYYY-MM-DD"), Some(d(2025, 12, 11)));
    assert_eq!(parse("2025-02-01", "YYYY-MM-DD"), Some(d(2025, 2, 1)));
    assert_eq!(parse("25-02-01", "YY-MM-DD"), Some(d(2025, 2, 1)));
    assert_eq!(parse("00-02-01", "YY-MM-DD"), Some(d(2000, 2, 1)));
    assert_eq!(parse("20250201", "YYYYMMDD"), Some(d(2025, 2, 1)));
    assert_eq!(parse("250201", "YYMMDD"), Some(d(2025, 2, 1)));
    assert_eq!(parse("12/11/2025", "MM/DD/YYYY"), Some(d(2025, 12, 11)));
    assert_eq!(parse("11.12.2025", "DD.MM.YYYY"), Some(d(2025, 12, 11)));
    assert_eq!(parse("1.2.2025", "D.M.YYYY"), Some(d(2025, 2, 1)));
    assert_eq!(parse("11.12.99", "D.M.YY"), Some(d(2099, 12, 11)));
    assert_eq!(parse("1.2.00", "D.M.YY"), Some(d(2000, 2, 1)));
    assert_eq!(parse("0000-00-00", "YYYY-MM-DD"), Some(d(0, 0, 0)));
    assert_eq!(parse("00-00-00", "YY-MM-DD"), Some(d(2000, 0, 0)));
    assert_eq!(parse("09/2025", "MM/YYYY"), Some(d(2025, 9, 0)));
    assert_eq!(parse("9/25", "M/YY"), Some(d(2025, 9, 0)));
    assert_eq!(parse("23.02.", "DD.MM."), Some(d(0, 2, 23)));
    assert_eq!(parse("23.2.", "D.M."), Some(d(0, 2, 23)));
    assert_eq!(parse("2025-12-10", "YYYY*MM*DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("20251210", "YYYY*MM*DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("2025-12-10", "YYYY+MM+DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("2025-12-10", "YYYY+MM*DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("2025-12-10", "YYYY*MM+DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("2025 / 12 / 10", "YYYY*MM*DD"), Some(d(2025, 12, 10)));
    assert_eq!(parse("2025", "YYYY"), Some(d(2025, 0, 0)));
    assert_eq!(parse("0001", "YYYY"), Some(d(1, 0, 0)));
    assert_eq!(parse("0000", "YYYY"), Some(d(0, 0, 0)));
    assert_eq!(parse("0123", "YYYY"), Some(d(123, 0, 0)));
    assert_eq!(parse("25", "YY"), Some(d(2025, 0, 0)));
    assert_eq!(parse("01", "YY"), Some(d(2001, 0, 0)));
    assert_eq!(parse("00", "YY"), Some(d(2000, 0, 0)));
    assert_eq!(parse("12", "MM"), Some(d(0, 12, 0)));
    assert_eq!(parse("00", "MM"), Some(d(0, 0, 0)));
    assert_eq!(parse("12", "M"), Some(d(0, 12, 0)));
    assert_eq!(parse("2", "M"), Some(d(0, 2, 0)));
    assert_eq!(parse("0", "M"), Some(d(0, 0, 0)));
    assert_eq!(parse("11", "DD"), Some(d(0, 0, 11)));
    assert_eq!(parse("11", "D"), Some(d(0, 0, 11)));
    assert_eq!(parse("00", "DD"), Some(d(0, 0, 0)));
    assert_eq!(parse("1", "D"), Some(d(0, 0, 1)));
    assert_eq!(parse("0", "D"), Some(d(0, 0, 0)));
    assert_eq!(parse("", ""), Some(d(0, 0, 0)));
    for (date, format) in [
        ("", "foo"),
        ("", "YYYY"),
        ("", "YY"),
        ("", "MM"),
        ("", "M"),
        ("", "DD"),
        ("", "D"),
        ("foo", "YYYY"),
        ("foo", ""),
        ("foo", "YY"),
        ("foo", "MM"),
        ("foo", "M"),
        ("foo", "DD"),
        ("foo", "D"),
        ("123", "YYYY"),
        ("001", "YYYY"),
        ("202", "YYYY"),
        ("2025", "YY"),
        ("123", "YY"),
        ("1", "YY"),
        ("7", "MM"),
        ("007", "MM"),
        ("07", "M"),
        ("007", "M"),
        ("7", "DD"),
        ("007", "DD"),
        ("07", "D"),
        ("007", "D"),
        ("-1", "YYYY"),
        ("-1", "YY"),
        ("-1", "MM"),
        ("-1", "M"),
        ("-1", "DD"),
        ("-1", "D"),
        ("2025-12-11", "YY-MM-DD"),
        ("25-12-11", "YYYY-MM-DD"),
        ("2025-02-11", "YYYY-M-DD"),
        ("2025-12-01", "YYYY-MM-D"),
        ("2025-2-11", "YYYY-MM-DD"),
        ("2025-12-1", "YYYY-MM-DD"),
        ("2025-12-10", "YYYY"),
        ("2025-12-10", "YY"),
        ("201", "YYYY"),
        ("2025", "YY"),
        ("2025-12-10", "MM"),
        ("2025-12-10", "M"),
        ("2025-12-10", "DD"),
        ("2025-12-10", "D"),
        ("20251210", "YYYY+MM+DD"),
    ] {
        assert_eq!(parse(date, format), None, "{date} {format}");
    }
}

#[test]
fn parse_date_outputs_the_wildcard_and_the_partial_result() {
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(parse_date(
            "2025-12-11",
            "YYYY-MM-DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 11));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = None;
        assert!(parse_date(
            "2025-12-10",
            "YYYY+MM+DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 10));
        assert_eq!(separator, Some("-"));
    }
    {
        let mut date = Date::default();
        let mut separator = None;
        assert!(parse_date(
            "2025-12-10",
            "YYYY*MM*DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 10));
        assert_eq!(separator, Some("-"));
    }
    {
        let mut date = Date::default();
        let mut separator = None;
        assert!(parse_date(
            "20251210",
            "YYYY*MM*DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 10));
        assert_eq!(separator, Some(""));
    }
    {
        let mut date = Date::default();
        let mut separator = None;
        assert!(!parse_date(
            "20251210",
            "YYYY+MM+DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 0, 0));
        assert_eq!(separator, Some(""));
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date(
            "2025-12-10",
            "YYYY-XX-DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 0, 0));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date(
            "202512-10",
            "YYYYMMDD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 0));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date("202521", "YYYYMD", &mut date, &mut separator));
        assert_eq!(date, d(2025, 21, 0));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date(
            "2025-12-11",
            "YYYY-MM",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 0));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date(
            "2025-12",
            "YYYY-MM-DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 12, 0));
        assert_eq!(separator, None);
    }
    {
        let mut date = Date::default();
        let mut separator = Some("whatever");
        assert!(!parse_date(
            "2025-12-10",
            "YYYY-ZZ-DD",
            &mut date,
            &mut separator
        ));
        assert_eq!(date, d(2025, 0, 0));
        assert_eq!(separator, None);
    }
}

#[test]
fn format_date_test() {
    assert_eq!(format_date(d(2025, 12, 11), "YYYY-MM-DD"), "2025-12-11");
    assert_eq!(format_date(d(2025, 12, 11), "DD / MM / YY"), "11 / 12 / 25");
    assert_eq!(format_date(d(2025, 2, 1), "DD.MM.YYYY"), "01.02.2025");
    assert_eq!(format_date(d(2000, 2, 1), "DD.MM.YY"), "01.02.00");
    assert_eq!(format_date(d(2000, 2, 1), "D.M.YY"), "1.2.00");
    assert_eq!(
        format_date(d(2000, 2, 1), "NONSENSE D.M.Y"),
        "NONSENSE 1.2.Y"
    );
}

#[test]
fn is_valid_date_for_format_test() {
    // Zero-values not requested by the format are OK.
    assert!(is_valid_date_for_format(&d(2025, 12, 16), "YYYY-MM-DD"));
    assert!(is_valid_date_for_format(&d(2025, 12, 0), "YYYY-MM"));
    assert!(is_valid_date_for_format(&d(2025, 0, 16), "YYYY-DD"));
    assert!(is_valid_date_for_format(&d(0, 12, 16), "MM-DD"));
    // Same as above with a different format.
    assert!(is_valid_date_for_format(&d(2025, 12, 16), "DD/MM/YYYY"));
    assert!(is_valid_date_for_format(&d(2025, 12, 0), "MM/YYYY"));
    assert!(is_valid_date_for_format(&d(2025, 0, 16), "DD/YYYY"));
    assert!(is_valid_date_for_format(&d(0, 12, 16), "DD/MM"));
    // Zero-values requested by the format aren't formattable.
    assert!(!is_valid_date_for_format(&d(0, 12, 16), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2025, 0, 16), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2025, 12, 0), "YYYY-MM-DD"));
    // Same as above with a different format.
    assert!(!is_valid_date_for_format(&d(0, 12, 16), "DD/MM/YYYY"));
    assert!(!is_valid_date_for_format(&d(2025, 0, 16), "DD/MM/YYYY"));
    assert!(!is_valid_date_for_format(&d(2025, 12, 0), "DD/MM/YYYY"));
    // Maximum years.
    assert!(is_valid_date_for_format(&d(9999, 12, 16), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(10000, 12, 16), "YYYY-MM-DD"));
    // Maximum months.
    assert!(is_valid_date_for_format(&d(2025, 12, 20), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2025, 13, 20), "YYYY-MM-DD"));
    // Maximum days.
    assert!(is_valid_date_for_format(&d(2025, 12, 31), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2025, 1, 32), "YYYY-MM-DD"));
    assert!(is_valid_date_for_format(&d(2025, 2, 28), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2025, 2, 29), "YYYY-MM-DD"));
    assert!(is_valid_date_for_format(&d(1900, 2, 28), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(1900, 2, 29), "YYYY-MM-DD"));
    assert!(is_valid_date_for_format(&d(2000, 2, 29), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2000, 2, 30), "YYYY-MM-DD"));
    assert!(is_valid_date_for_format(&d(2024, 2, 29), "YYYY-MM-DD"));
    assert!(!is_valid_date_for_format(&d(2024, 2, 30), "YYYY-MM-DD"));
    // The days of the other months, 30 and 31.
    for (month, last_day) in [
        (3, 31),
        (4, 30),
        (5, 31),
        (6, 30),
        (7, 31),
        (8, 31),
        (9, 30),
        (10, 31),
        (11, 30),
        (12, 31),
    ] {
        assert!(is_valid_date_for_format(
            &d(2025, month, last_day),
            "YYYY-MM-DD"
        ));
        assert!(!is_valid_date_for_format(
            &d(2025, month, last_day + 1),
            "YYYY-MM-DD"
        ));
    }
}

#[test]
fn is_valid_affix_format_test() {
    for valid in [
        "-8", "-7", "-6", "-5", "-4", "-3", "0", "3", "4", "5", "6", "7", "8",
    ] {
        assert!(is_valid_affix_format(valid, false), "{valid}");
    }
    assert!(is_valid_affix_format("0", false));
    for invalid in ["", "foo", "-100", "-9", "-2", "-1", "1", "2", "9", "100"] {
        assert!(!is_valid_affix_format(invalid, false), "{invalid}");
    }
    assert!(!is_valid_affix_format("0", true));
}

#[test]
fn is_valid_flight_number_format_test() {
    assert!(is_valid_flight_number_format("A", false));
    assert!(is_valid_flight_number_format("N", false));
    assert!(is_valid_flight_number_format("F", false));
    assert!(!is_valid_flight_number_format("B", false));
    assert!(!is_valid_flight_number_format("a", false));
    assert!(!is_valid_flight_number_format("Aa", false));
    assert!(!is_valid_flight_number_format("F", true));
}

#[test]
fn parse_month_from_string_test() {
    let deps = TestDeps::new();
    let en = Some("en-US");
    // Numeric months.
    assert_eq!(parse_month_from_string(&deps, "1", None), Some(1));
    assert_eq!(parse_month_from_string(&deps, "01", en), Some(1));
    assert_eq!(parse_month_from_string(&deps, "5", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "05", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "12", en), Some(12));
    assert_eq!(parse_month_from_string(&deps, " 05 ", en), Some(5));
    // Exact and word-bounded full and abbreviated month names.
    assert_eq!(parse_month_from_string(&deps, "January", en), Some(1));
    assert_eq!(parse_month_from_string(&deps, "jan", en), Some(1));
    assert_eq!(parse_month_from_string(&deps, "Jan.", en), Some(1));
    assert_eq!(parse_month_from_string(&deps, "May", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "may", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "  May  ", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "05 - May", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "May (05)", en), Some(5));
    assert_eq!(parse_month_from_string(&deps, "Feb (2)", en), Some(2));
    let fr = Some("fr-FR");
    assert_eq!(parse_month_from_string(&deps, "janv", fr), Some(1));
    assert_eq!(parse_month_from_string(&deps, "janv.", fr), Some(1));
    assert_eq!(parse_month_from_string(&deps, "janvier", fr), Some(1));
    assert_eq!(parse_month_from_string(&deps, "FÉVRIER", fr), Some(2));
    assert_eq!(parse_month_from_string(&deps, "fevrier", fr), Some(2));
    assert_eq!(parse_month_from_string(&deps, "févr.", fr), Some(2));
    assert_eq!(parse_month_from_string(&deps, "08 - AOÛT", fr), Some(8));
    assert_eq!(
        parse_month_from_string(&deps, "12 - DECEMBRE", fr),
        Some(12)
    );
    // Substring collisions inside words and invalid inputs.
    for input in [
        "MayTheForceBeWithYou",
        "SecretMay2026!",
        "SmartCookie!",
        "Janice",
        "Augment",
        "May2026",
        "",
        "   ",
        ".",
        "-1",
        "13",
    ] {
        assert_eq!(parse_month_from_string(&deps, input, en), None, "{input}");
    }
}

#[test]
fn parse_month_from_string_without_word_boundary() {
    // When the killswitch is disabled, unanchored substring matching is restored.
    let mut deps = TestDeps::new();
    deps.features
        .set_enabled(&AUTOFILL_PARSE_MONTH_FROM_STRING_BY_WORD_BOUNDARY, false);
    assert_eq!(
        parse_month_from_string(&deps, "MayTheForceBeWithYou", Some("en-US")),
        Some(5)
    );
    assert_eq!(
        parse_month_from_string(&deps, "SecretMay2026!", Some("en-US")),
        Some(5)
    );
}

#[test]
fn parse_month_from_string_localized_english_cases() {
    let mut deps = TestDeps::new();
    deps.features
        .set_enabled(&AUTOFILL_FIX_PARSE_MONTH_FROM_STRING, true);
    let en_us = Some("en-US");
    let cases: [(&str, Option<&str>, Option<i32>); 25] = [
        // Bare numeric strings, whitespace, and bounds.
        ("0", None, Some(0)),
        ("1", None, Some(1)),
        (" 05 ", None, Some(5)),
        ("-1", en_us, None),
        ("13", en_us, None),
        ("", en_us, None),
        ("January", None, Some(1)),
        ("05 - May", None, Some(5)),
        // The leading "06" is ignored, as the whole string is not a number.
        ("06 - May", None, Some(5)),
        ("MayTheForceBeWithYou", None, None),
        // Word-boundary rejections.
        ("MayTheForceBeWithYou", en_us, None),
        ("SecretMay2026!", en_us, None),
        ("SmartCookie!", en_us, None),
        ("Janice", en_us, None),
        ("Augment", en_us, None),
        ("May2026", en_us, None),
        // September is "Sep" in en-US.
        ("Sept.", en_us, None),
        // Longest-match preference regardless of month order.
        ("May - January", en_us, Some(1)),
        ("May - September", en_us, Some(9)),
        ("Sep - 09", en_us, Some(9)),
        // A non-BMP letter (U+10400) before the month name.
        ("\u{10400}May", en_us, None),
        ("\u{10400}May - May", en_us, Some(5)),
        // English fallback when `app_locale` is non-English.
        ("01 - Jan", Some("ja"), Some(1)),
        ("NotAMonth", en_us, None),
        ("NotAMonth", Some("ja"), None),
    ];
    for (input, locale, expected) in cases {
        assert_eq!(
            parse_month_from_string(&deps, input, locale),
            expected,
            "locale={locale:?} input={input:?}"
        );
    }
}

#[test]
fn parse_month_from_string_localized_french_and_en_gb_cases() {
    let mut deps = TestDeps::new();
    deps.features
        .set_enabled(&AUTOFILL_FIX_PARSE_MONTH_FROM_STRING, true);
    let cases: [(&str, Option<&str>, Option<i32>); 8] = [
        // "Sept" is the en-GB abbreviation of September, and "Sep" the en-US one.
        ("Sept.", Some("en-US"), None),
        ("Sept.", Some("en-GB"), Some(9)),
        // French, with periods, NFD marks and a non-BMP letter.
        ("févr. - 02", Some("fr"), Some(2)),
        ("02 - févr.", Some("fr"), Some(2)),
        ("de\u{0301}marche", Some("fr"), None),
        ("Sep - 09", Some("en-US"), Some(9)),
        ("\u{10400}May", Some("en-US"), None),
        ("\u{10400}May - May", Some("en-US"), Some(5)),
    ];
    for (input, locale, expected) in cases {
        assert_eq!(
            parse_month_from_string(&deps, input, locale),
            expected,
            "locale={locale:?} input={input:?}"
        );
    }
}

#[test]
fn parse_month_from_string_without_locale_is_not_a_named_month() {
    let deps = TestDeps::new();
    assert_eq!(parse_month_from_string(&deps, "January", None), None);
}

#[test]
fn parse_year_from_string_test() {
    assert_eq!(parse_year_from_string(""), Some(0));
    assert_eq!(parse_year_from_string("   "), Some(0));
    assert_eq!(parse_year_from_string("foo"), None);
    assert_eq!(parse_year_from_string("3000"), None);
    assert_eq!(parse_year_from_string("545"), None);
    assert_eq!(parse_year_from_string("1995"), None);
    assert_eq!(parse_year_from_string("2030"), Some(2030));
    assert_eq!(parse_year_from_string(" 30 "), Some(2030));
}

#[test]
fn expiration_strings() {
    assert_eq!(expiration_2digit_month_as_string(0), "");
    assert_eq!(expiration_2digit_month_as_string(1), "01");
    assert_eq!(expiration_2digit_month_as_string(12), "12");
    assert_eq!(expiration_2digit_month_as_string(13), "");
    assert_eq!(expiration_2digit_year_as_string(0), "");
    assert_eq!(expiration_2digit_year_as_string(2030), "30");
    assert_eq!(expiration_4digit_year_as_string(0), "");
    assert_eq!(expiration_4digit_year_as_string(2030), "2030");
}

#[test]
fn parse_expiration_date_test() {
    let mut month = String::new();
    let mut year = String::new();
    assert!(parse_expiration_date(
        "12/25",
        Some(&mut month),
        Some(&mut year)
    ));
    assert_eq!((month.as_str(), year.as_str()), ("12", "25"));
    assert!(parse_expiration_date(
        "1225",
        Some(&mut month),
        Some(&mut year)
    ));
    assert_eq!((month.as_str(), year.as_str()), ("12", "25"));
    assert!(parse_expiration_date(
        "12-2030",
        Some(&mut month),
        Some(&mut year)
    ));
    assert_eq!((month.as_str(), year.as_str()), ("12", "2030"));
    assert!(parse_expiration_date("12|25", None, None));
    assert!(!parse_expiration_date("", None, None));
    assert!(!parse_expiration_date("foo", None, None));
    assert!(!parse_expiration_date("1234567", None, None));
    assert!(!parse_expiration_date("1", None, None));
    assert!(!parse_expiration_date("12/2", None, None));
}

#[test]
fn find_possible_phone_country_code_test() {
    // Only non-digits may follow the code.
    assert_eq!(find_possible_phone_country_code("+49 - x"), "49");
    assert_eq!(find_possible_phone_country_code("0049 x"), "49");
    assert_eq!(find_possible_phone_country_code("+ 1 x"), "1");
    assert_eq!(find_possible_phone_country_code("+1234 x"), "1234");
    assert_eq!(find_possible_phone_country_code("+49 123"), "");
    assert_eq!(find_possible_phone_country_code("+12345 x"), "");
    assert_eq!(find_possible_phone_country_code("+0 x"), "");
    assert_eq!(find_possible_phone_country_code("123 456"), "");
    assert_eq!(find_possible_phone_country_code("no code 555"), "");
}

#[test]
fn get_expiration_year_and_month_bounds() {
    assert_eq!(get_expiration_month(0), Some(0));
    assert_eq!(get_expiration_month(12), Some(12));
    assert_eq!(get_expiration_month(13), None);
    assert_eq!(get_expiration_month(-1), None);
    assert_eq!(get_expiration_year(3000), None);
    assert_eq!(get_expiration_year(150), None);
    assert_eq!(get_expiration_year(2999), Some(2999));
}

#[test]
fn parse_month_from_string_localized_disabled() {
    // With the fix disabled, only the English month names of `TestDeps` are
    // known. The other locales in the C++ test have no data here.
    let mut deps = TestDeps::new();
    deps.features
        .set_enabled(&AUTOFILL_FIX_PARSE_MONTH_FROM_STRING, false);
    assert_eq!(parse_month_from_string(&deps, "05月", Some("ja")), None);
    assert_eq!(
        parse_month_from_string(&deps, "2025年11月", Some("ja")),
        None
    );
    assert_eq!(parse_month_from_string(&deps, "Wrzesień", Some("pl")), None);
    assert_eq!(parse_month_from_string(&deps, "Май", Some("ru")), None);
    assert_eq!(parse_month_from_string(&deps, "01 - Jan", Some("ja")), None);
    assert_eq!(parse_month_from_string(&deps, "January", None), None);
}
