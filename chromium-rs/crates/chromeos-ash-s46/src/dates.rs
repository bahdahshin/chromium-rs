// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_utils/dates.cc`: parses the date format of PDF files.
//!
//! Dates are parsed with the rules that the C++ uses. A date that is not valid
//! gives the null time. Offsets are applied to the result, which is UTC.
//! Leap seconds are rejected, as the C++ test expects.

use chromium_base::time::{Time, TimeDelta};

/// Days from 1970-01-01 to the given proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Whether the year is a leap year in the Gregorian calendar.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days in the month, for a month from 1 to 12.
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Whether the fields form a date that the calendar accepts, as
/// `Time::FromUTCExploded` does on Linux: the day must exist in the month, and
/// a leap second (60) is not accepted. A PDF year has four digits, so it is
/// from 0 to 9999, and year 0 is the proleptic Gregorian leap year.
fn is_valid_date(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> bool {
    (0..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && (0..=23).contains(&hour)
        && (0..=59).contains(&minute)
        && (0..=59).contains(&second)
}

/// `DateDeserializer`: pops fields from the front of a date string.
struct DateDeserializer<'a> {
    deserializing: &'a [u8],
    stopped: bool,
}

impl<'a> DateDeserializer<'a> {
    fn new(parsing: &'a [u8]) -> Self {
        Self {
            deserializing: parsing,
            stopped: false,
        }
    }

    /// Pops the first `num_digits` characters and converts them to a number if
    /// possible. Popping too many characters, or characters that are not
    /// digits, puts the deserializer in a stopped state.
    fn pop_digits(&mut self, num_digits: usize) -> Option<i64> {
        if self.stopped {
            return None;
        }
        // `base::StringToUint()` accepts a leading sign, so also check that the
        // front character is a digit.
        let digits = match self.deserializing.get(..num_digits) {
            Some(digits) if self.deserializing.first().is_some_and(u8::is_ascii_digit) => digits,
            _ => {
                self.stopped = true;
                return None;
            }
        };
        let mut value: i64 = 0;
        for &byte in digits {
            if !byte.is_ascii_digit() {
                self.stopped = true;
                return None;
            }
            value = value * 10 + i64::from(byte - b'0');
        }
        self.deserializing = self.deserializing.get(num_digits..).unwrap_or_default();
        Some(value)
    }

    /// Pops the front character if it is not a digit. Otherwise, does not change
    /// the state and returns `None`.
    fn try_pop_non_digit(&mut self) -> Option<u8> {
        if self.stopped {
            return None;
        }
        let (&front, rest) = self.deserializing.split_first()?;
        if front.is_ascii_digit() {
            return None;
        }
        self.deserializing = rest;
        Some(front)
    }

    /// Takes the deserializer out of a stopped state.
    fn unstop(&mut self) {
        self.stopped = false;
    }
}

/// Parses the time zone offset at the end of the date. UTC is assumed if there
/// is no time zone information.
fn parse_offset(deserializer: &mut DateDeserializer<'_>) -> TimeDelta {
    let mut offset = TimeDelta::ZERO;

    let sign = deserializer.try_pop_non_digit();
    let negative = match sign {
        Some(b'+') => false,
        Some(b'-') => true,
        _ => return offset,
    };

    offset += TimeDelta::from_hours(deserializer.pop_digits(2).unwrap_or(0));

    // The spec requires that the hours offset be followed by an apostrophe, but
    // the apostrophe is not required.
    if let Some(apostrophe) = deserializer.try_pop_non_digit() {
        if apostrophe != b'\'' {
            return if negative { -offset } else { offset };
        }
    }

    // Be lenient about anything that follows the minutes offset.
    offset += TimeDelta::from_minutes(deserializer.pop_digits(2).unwrap_or(0));

    if negative {
        -offset
    } else {
        offset
    }
}

/// `chrome_pdf::ParsePdfDate`. Returns the null time if the date is not valid.
pub fn parse_pdf_date(date: &[u8]) -> Time {
    // The prefix "D:" is required by the spec, but is not required here, as
    // earlier versions of the spec were not strict about it.
    let date = date.strip_prefix(b"D:").unwrap_or(date);

    let mut deserializer = DateDeserializer::new(date);

    // The year is the only required part of a valid date.
    let Some(year) = deserializer.pop_digits(4) else {
        return Time::default();
    };

    // The month and the day default to 1. The other parts default to 0.
    let month = deserializer.pop_digits(2).unwrap_or(1);
    let day = deserializer.pop_digits(2).unwrap_or(1);
    let hour = deserializer.pop_digits(2).unwrap_or(0);
    let minute = deserializer.pop_digits(2).unwrap_or(0);
    let second = deserializer.pop_digits(2).unwrap_or(0);

    if !is_valid_date(year, month, day, hour, minute, second) {
        return Time::default();
    }
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    let parsed = Time::UNIX_EPOCH + TimeDelta::from_secs(seconds);

    // `Time` is in UTC, so the result must be adjusted by the offset.
    deserializer.unstop();
    parsed - parse_offset(&mut deserializer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A time from the Unix timestamp in seconds. The values were computed
    /// with `date -u -d`.
    fn unix(seconds: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(seconds)
    }

    fn is_invalid_pdf_date(input: &[u8]) -> bool {
        parse_pdf_date(input).is_null()
    }

    #[test]
    fn parse_pdf_date_not_a_date() {
        assert!(is_invalid_pdf_date(b"NotADate"));
    }

    #[test]
    fn parse_pdf_date_invalid_date_values() {
        assert!(is_invalid_pdf_date(b"D:20202460909090"));
    }

    #[test]
    fn parse_pdf_date_leap_seconds() {
        assert!(is_invalid_pdf_date(b"D:20150630235960"));
    }

    #[test]
    fn parse_pdf_date_bad_prefix() {
        assert!(is_invalid_pdf_date(b"A:20200604214109"));
        assert!(is_invalid_pdf_date(b"D20200604214109"));
        assert!(is_invalid_pdf_date(b"D;20200604214109"));
    }

    #[test]
    fn parse_pdf_date_no_valid_year() {
        assert!(is_invalid_pdf_date(b""));
        assert!(is_invalid_pdf_date(b"D:"));
        assert!(is_invalid_pdf_date(b"D:999"));
    }

    #[test]
    fn parse_pdf_date_no_prefix() {
        assert_eq!(parse_pdf_date(b"20120330014752"), unix(1_333_072_072));
    }

    #[test]
    fn parse_pdf_date_no_time_offset() {
        assert_eq!(parse_pdf_date(b"D:1997"), unix(852_076_800));
        assert_eq!(parse_pdf_date(b"D:199812"), unix(912_470_400));
        assert_eq!(parse_pdf_date(b"D:20021012"), unix(1_034_380_800));
        assert_eq!(parse_pdf_date(b"D:2004081019"), unix(1_092_164_400));
        assert_eq!(parse_pdf_date(b"D:200703080652"), unix(1_173_336_720));
        assert_eq!(parse_pdf_date(b"D:20200604214109"), unix(1_591_306_869));
    }

    #[test]
    fn parse_pdf_date_with_utc_offset() {
        assert_eq!(parse_pdf_date(b"D:2020Z"), unix(1_577_836_800));
        assert_eq!(parse_pdf_date(b"D:20210102030405Z"), unix(1_609_556_645));
        assert_eq!(
            parse_pdf_date(b"D:20210102030405Z08'00"),
            unix(1_609_556_645)
        );
    }

    #[test]
    fn parse_pdf_date_with_time_offset() {
        assert_eq!(parse_pdf_date(b"D:20200604214120-08'"), unix(1_591_335_680));
        assert_eq!(parse_pdf_date(b"D:20200604214120+08'"), unix(1_591_278_080));
        assert_eq!(
            parse_pdf_date(b"D:20200604214120-11'30"),
            unix(1_591_348_280)
        );
        assert_eq!(
            parse_pdf_date(b"D:20200604214120+11'30"),
            unix(1_591_265_480)
        );
        assert_eq!(
            parse_pdf_date(b"D:20200604214120+06'45'"),
            unix(1_591_282_580)
        );
    }

    #[test]
    fn parse_pdf_date_truncated_offset() {
        assert_eq!(
            parse_pdf_date(b"D:20200604214120+6'45'"),
            unix(1_591_306_880)
        );
        assert_eq!(
            parse_pdf_date(b"D:20200604214120+06'4'"),
            unix(1_591_285_280)
        );
    }

    #[test]
    fn parse_pdf_date_with_seconds_offset() {
        // A seconds offset is not supported.
        assert_eq!(
            parse_pdf_date(b"D:20200604214120+06'45'56'"),
            unix(1_591_282_580)
        );
    }

    #[test]
    fn parse_pdf_date_with_time_offset_no_apostrophe() {
        assert_eq!(parse_pdf_date(b"D:2004081019-08"), unix(1_092_193_200));
        assert_eq!(parse_pdf_date(b"D:200703080652+08"), unix(1_173_307_920));
        assert_eq!(
            parse_pdf_date(b"D:20200604214109+1234"),
            unix(1_591_261_629)
        );
    }

    #[test]
    fn parse_pdf_date_with_time_offset_non_digit_delimiter() {
        assert_eq!(
            parse_pdf_date(b"D:20020115120000+01[23"),
            unix(1_011_092_400)
        );
        assert_eq!(
            parse_pdf_date(b"D:20020115120000-01]23"),
            unix(1_011_099_600)
        );
    }

    #[test]
    fn parse_pdf_date_truncated_fields() {
        assert_eq!(parse_pdf_date(b"D:19973"), unix(852_076_800));
    }

    #[test]
    fn parse_pdf_date_missing_fields() {
        assert_eq!(parse_pdf_date(b"D:1997"), unix(852_076_800));
        assert_eq!(parse_pdf_date(b"D:199812"), unix(912_470_400));
        assert_eq!(parse_pdf_date(b"D:20021012'"), unix(1_034_380_800));
        assert_eq!(parse_pdf_date(b"D:2004081019"), unix(1_092_164_400));
        assert_eq!(parse_pdf_date(b"D:200703080652"), unix(1_173_336_720));
        assert_eq!(parse_pdf_date(b"D:20200604214109"), unix(1_591_306_869));
    }

    #[test]
    fn parse_pdf_date_fields_with_leading_signs() {
        assert_eq!(parse_pdf_date(b"D:2007+3"), unix(1_167_609_600));
    }

    #[test]
    fn parse_pdf_date_non_numerical_fields() {
        assert_eq!(parse_pdf_date(b"D:199812abcd"), unix(912_470_400));
        assert_eq!(parse_pdf_date(b"D:20021012hello'"), unix(1_034_380_800));
        assert_eq!(parse_pdf_date(b"D:2004081019goodbye"), unix(1_092_164_400));
        assert_eq!(parse_pdf_date(b"D:200703080652john"), unix(1_173_336_720));
        assert_eq!(parse_pdf_date(b"D:20200604214109paul"), unix(1_591_306_869));
        assert_eq!(parse_pdf_date(b"D:2021FB20095906"), unix(1_609_459_200));
        assert_eq!(parse_pdf_date(b"D:2025073012+1234foo"), unix(1_753_831_560));
    }

    #[test]
    fn parse_pdf_date_year_zero_is_a_valid_date() {
        // The Linux `Time::FromUTCExploded` accepts year 0 of the proleptic
        // Gregorian calendar; the value is the one of `date -u -d`.
        assert_eq!(parse_pdf_date(b"D:0000"), unix(-62_167_219_200));
        assert_eq!(parse_pdf_date(b"D:00000301"), unix(-62_162_035_200));
    }

    #[test]
    fn parse_pdf_date_february_29_only_in_leap_years() {
        assert!(is_invalid_pdf_date(b"D:20210229000000"));
        assert!(!is_invalid_pdf_date(b"D:20200229000000"));
    }

    #[test]
    fn parse_pdf_date_bytes_that_are_not_utf8() {
        assert!(is_invalid_pdf_date(b"D:\xff\xfe"));
        assert_eq!(parse_pdf_date(b"D:2020\xff"), unix(1_577_836_800));
    }
}
