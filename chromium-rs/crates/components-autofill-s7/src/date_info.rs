// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/autofill_ai/date_info.h`
//! and `.cc`.
//!
//! `GetIcuDate` formats with ICU through `base::i18n::IcuBridge`. That is
//! [`IcuDateFormatter`], which the caller supplies. The C++ `LanguageTag` is
//! the locale tag string.

use components_autofill_s2::data_model_util::{
    format_date, is_valid_date_for_format, is_valid_date_format, parse_date, Date,
};

/// The ICU part of `DateInfo::GetIcuDate`: `IcuBridge::GetInstance()
/// .date_time_formatter(locale).Format(time, MD::Medium() with GMT)`.
pub trait IcuDateFormatter {
    /// Formats the UTC midnight of the given date in `locale`, with the medium
    /// month and day pattern (`base::i18n::datetime_options::MD::Medium()`) in
    /// the GMT time zone. The caller has already checked that the date is
    /// valid.
    fn format_medium_gmt(&self, locale: &str, year: i32, month: i32, day: i32) -> String;
}

/// `base::Time::FromUTCExploded` for a date with no time of day, on a 64-bit
/// Linux build. The year range is the whole `int` range, as `Time` has it on
/// that platform. The month and the day must be in range for that month.
/// The date must also fit in the microseconds that `Time` keeps, counted from
/// 1601-01-01.
fn is_representable_utc_date(year: i32, month: i32, day: i32) -> bool {
    if !(1..=12).contains(&month) {
        return false;
    }
    if day < 1 || day > days_in_month(year, month) {
        return false;
    }
    // Days from 1601-01-01 to the start of `year`, as `Time` counts them.
    let days = days_from_civil(i64::from(year), i64::from(month), i64::from(day))
        - days_from_civil(1601, 1, 1);
    days.checked_mul(86_400_000_000).is_some()
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`), so that differences of dates can be taken.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `autofill::DateInfo`: stores a year, month, day tuple.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateInfo {
    date: Date,
}

impl DateInfo {
    /// `DateInfo()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetDate(date, format)`. Changes the date. Incremental formats only lead
    /// to incremental changes: `SetDate("16", "DD")`, then `SetDate("12",
    /// "MM")`, then `SetDate("2022", "YYYY")` lead to `GetDate("DD/MM/YYYY")`
    /// of "16/12/2022".
    ///
    /// If `date` does not parse, the date is reset to empty.
    pub fn set_date(&mut self, date: &str, format: &str) {
        let mut d = self.date;
        let mut wildcard_instance = None;
        if !parse_date(date, format, &mut d, &mut wildcard_instance) {
            d = Date::default();
        }
        self.date = d;
    }

    /// `GetDate(format)`: the date in `format`, or "" if the format is invalid
    /// or the date does not fit it.
    pub fn get_date(&self, format: &str) -> String {
        if !is_valid_date_format(format) || !is_valid_date_for_format(&self.date, format) {
            return String::new();
        }
        format_date(self.date, format)
    }

    /// `GetIcuDate(locale)`: the date formatted by ICU in `locale`, with the
    /// medium month and day pattern. "" if the date is partially set (for
    /// example the day is not set) or invalid.
    pub fn get_icu_date(&self, formatter: &impl IcuDateFormatter, locale: &str) -> String {
        if self.date.day == 0 || self.date.month == 0 || self.date.year == 0 {
            return String::new();
        }
        if !is_representable_utc_date(self.date.year, self.date.month, self.date.day) {
            return String::new();
        }
        formatter.format_medium_gmt(locale, self.date.year, self.date.month, self.date.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for ICU. It formats only the month and day in English, which
    /// is enough for the checks of the partial and invalid dates. The tests that
    /// compare the output with ICU's text for other locales are not ported.
    struct EnglishOnlyFormatter;

    impl IcuDateFormatter for EnglishOnlyFormatter {
        fn format_medium_gmt(&self, _locale: &str, _year: i32, month: i32, day: i32) -> String {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            format!("{} {}", MONTHS[(month - 1) as usize], day)
        }
    }

    #[test]
    fn set_date_incrementally() {
        let mut info = DateInfo::new();
        assert_eq!(info.get_date("YYYY-MM-DD"), "");
        info.set_date("12/2022", "MM/YYYY");
        assert_eq!(info.get_date("YYYY-MM"), "2022-12");
        assert_eq!(info.get_date("YYYY-MM-DD"), ""); // Because `info` has no day.
        info.set_date("16", "DD");
        assert_eq!(info.get_date(""), "");
        assert_eq!(info.get_date("YYYY-MM-DD"), "2022-12-16");
    }

    #[test]
    fn set_date_or_reset() {
        let mut info = DateInfo::new();
        assert_eq!(info.get_date("YYYY-MM-DD"), "");
        info.set_date("16/12/2022", "DD/MM/YYYY");
        assert_eq!(info.get_date("YYYY-MM-DD"), "2022-12-16");
        info.set_date("foobar", "DD/MM/YYYY");
        assert_eq!(info.get_date(""), "");
    }

    #[test]
    fn invalid_date_format_returns_empty() {
        let mut info = DateInfo::new();
        info.set_date("16/12/2022", "DD/MM/YYYY");
        assert_eq!(info.get_date("YYYY-MM-DD"), "2022-12-16");
        assert_eq!(info.get_date(""), "");
        assert_eq!(info.get_date("-4"), "");
        assert_eq!(info.get_date("N"), "");
        assert_eq!(info.get_date("invalid"), "");
        assert_eq!(info.get_date("YYYY/MM-DD"), "");
    }

    #[test]
    fn get_icu_date_incremental_set() {
        let mut info = DateInfo::new();
        assert_eq!(info.get_date("YYYY-MM-DD"), "");
        info.set_date("12/2022", "MM/YYYY");
        assert_eq!(info.get_icu_date(&EnglishOnlyFormatter, "en-US"), "");
        info.set_date("16", "DD");
        assert_eq!(info.get_icu_date(&EnglishOnlyFormatter, "en-US"), "Dec 16");
    }

    #[test]
    fn get_icu_date_rejects_invalid_dates() {
        let mut info = DateInfo::new();
        info.set_date("31/02/2022", "DD/MM/YYYY");
        assert_eq!(info.get_date("YYYY-MM-DD"), "");
        assert_eq!(info.get_icu_date(&EnglishOnlyFormatter, "en-US"), "");
    }

    #[test]
    fn leap_day_is_valid_only_in_leap_years() {
        assert!(is_representable_utc_date(2024, 2, 29));
        assert!(!is_representable_utc_date(2023, 2, 29));
        assert!(is_representable_utc_date(2000, 2, 29));
        assert!(!is_representable_utc_date(1900, 2, 29));
    }

    #[test]
    fn days_from_civil_matches_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1601, 1, 1), -134_774);
        assert_eq!(
            days_from_civil(2000, 3, 1) - days_from_civil(2000, 2, 1),
            29
        );
    }
}
