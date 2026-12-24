// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of cookie_util::ParseCookieExpirationTime() from
//! net/cookies/cookie_util.cc.
//!
//! The C++ parser builds a `base::Time::Exploded` from the fields it finds,
//! then calls `base::Time::FromUTCExploded()`. On 64-bit POSIX that call
//! succeeds only when the fields form a canonical calendar date and time, so
//! this port checks the canonical form directly.

/// Delimiters that split the date string into tokens. NUL is not one of them.
const DELIMITERS: &[u8] = b"\t !\"#$%&'()*+,-./;<=>?@[\\]^_`{|}~";

/// Month name prefixes. A token matches a month when it starts with one of
/// these, ignoring ASCII case, so "January" and "Jan" both match.
const MONTHS: [&[u8]; 12] = [
    b"jan", b"feb", b"mar", b"apr", b"may", b"jun", b"jul", b"aug", b"sep", b"oct", b"nov", b"dec",
];

const SECONDS_PER_DAY: i64 = 86_400;

/// Parses a cookie expiration date and returns it as Unix seconds.
///
/// The parser is lenient. The month must appear as a name whose first three
/// letters match, and the time must be `hh:mm:ss`. The day of month and the
/// year can appear in any order, and everything else is ignored, including
/// time zone names. A two-digit year from 70 to 99 is read as 19xx, and one
/// from 00 to 69 as 20xx. A year is at most five characters, a day at most
/// two.
///
/// Returns `None` when a field is missing, or when the date is not a
/// canonical calendar date: a day past the end of the month, an hour above
/// 23, a minute or second above 59, and a second of 60 are all rejected.
///
/// Example: `Sat, 15-Apr-17 21:01:22 GMT` gives `Some(1492290082)`.
pub fn parse_cookie_expiration_time(time_string: &[u8]) -> Option<i64> {
    let mut month: u32 = 0;
    let mut day: i32 = 0;
    let mut year: i32 = 0;
    let mut hour: u32 = 0;
    let mut minute: u32 = 0;
    let mut second: u32 = 0;
    let mut found_month = false;
    let mut found_day = false;
    let mut found_year = false;
    let mut found_time = false;

    // Empty tokens are skipped.
    for token in time_string
        .split(|c| DELIMITERS.contains(c))
        .filter(|token| !token.is_empty())
    {
        let numerical = token.first().is_some_and(u8::is_ascii_digit);
        if !numerical {
            // Only the first month name counts. Other words, such as the
            // weekday or a zone name, are ignored.
            if !found_month {
                if let Some(found) = month_from_prefix(token) {
                    month = found;
                    found_month = true;
                }
            }
        } else if token.contains(&b':') {
            // Only the first time-like field counts. A later one is ignored
            // even if the first one turns out to be invalid.
            if !found_time {
                if let Some((h, m, s)) = parse_time(token) {
                    hour = h;
                    minute = m;
                    second = s;
                    found_time = true;
                }
            }
        } else if !found_day && token.len() <= 2 {
            if let Some(d) = parse_int(token) {
                day = d;
                found_day = true;
            }
        } else if !found_year && token.len() <= 5 {
            if let Some(y) = parse_int(token) {
                year = y;
                found_year = true;
            }
        }
        // Any other numeric field is ignored.
    }

    if !(found_day && found_month && found_time && found_year) {
        return None;
    }

    if (70..=99).contains(&year) {
        year += 1900;
    }
    if (0..=69).contains(&year) {
        year += 2000;
    }

    canonical_unix_seconds(
        i64::from(year),
        i64::from(month),
        i64::from(day),
        c_int(hour),
        c_int(minute),
        c_int(second),
    )
}

/// The C++ code stores the time fields in an `int`. The conversion from
/// `unsigned int` wraps, so large values can become negative. This mirrors
/// that wrap, and any negative result is then rejected as non-canonical.
fn c_int(value: u32) -> i64 {
    i64::from(value as i32)
}

/// Returns the month number for a token that starts with a month name.
fn month_from_prefix(token: &[u8]) -> Option<u32> {
    MONTHS
        .iter()
        .position(|prefix| {
            token
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        })
        .and_then(|i| u32::try_from(i).ok())
        .map(|i| i + 1)
}

/// Parses `hh:mm:ss`. Exactly three numbers are required, and each must be a
/// valid unsigned integer. Empty parts are rejected.
fn parse_time(token: &[u8]) -> Option<(u32, u32, u32)> {
    let mut parts = token.split(|&c| c == b':');
    let hour = parse_uint(parts.next()?)?;
    let minute = parse_uint(parts.next()?)?;
    let second = parse_uint(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((hour, minute, second))
}

/// Parses a token that consists only of ASCII digits and fits in `i32`.
fn parse_int(token: &[u8]) -> Option<i32> {
    i32::try_from(parse_uint(token)?).ok()
}

/// Parses a non-empty run of ASCII digits. Returns `None` on any other byte
/// or on overflow.
///
/// Tokens here never contain `+`, `-` or ASCII blanks, because those are
/// delimiters, so no sign or whitespace handling is needed.
fn parse_uint(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() {
        return None;
    }
    let mut value: u32 = 0;
    for &c in digits {
        if !c.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u32::from(c - b'0'))?;
    }
    Some(value)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> Option<i64> {
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => return None,
    })
}

/// Days from 1970-01-01 to the given proleptic Gregorian date. The month must
/// be 1-12 and the day must be valid for that month.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Returns the Unix time for a canonical date and time, or `None` if the
/// fields are not canonical.
fn canonical_unix_seconds(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<i64> {
    let month_days = days_in_month(year, month)?;
    if !(1..=month_days).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    days.checked_mul(SECONDS_PER_DAY)?
        .checked_add(hour * 3600 + minute * 60 + second)
}
