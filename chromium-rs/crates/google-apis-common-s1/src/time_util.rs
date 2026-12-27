// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/time_util.{h,cc}`.
//!
//! `base::Time` has no calendar conversion in `chromium-base`, so the calendar
//! part is in this file: [`Exploded`] is `base::Time::Exploded`, and
//! [`from_exploded`] and [`explode`] are `FromUTCExploded`, `FromLocalExploded`,
//! `UTCExplode` and `LocalExplode`. Local time comes from a [`LocalTimeZone`],
//! because Rust has no system time zone. [`get_time_from_string`] uses
//! [`UtcLocalTimeZone`]. The `_in_zone` functions take the zone.

use chromium_base::time::{Time, TimeDelta};

/// Microseconds from 1601-01-01 (the `base::Time` origin) to 1970-01-01.
const UNIX_EPOCH_MICROS: i128 = 11_644_473_600_000_000;
const MICROS_PER_DAY: i128 = 86_400_000_000;

/// `base::Time::Exploded`: a calendar date and time. Day of the week is 0 for
/// Sunday.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exploded {
    pub year: i32,
    pub month: i32,
    pub day_of_week: i32,
    pub day_of_month: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub millisecond: i32,
}

impl Exploded {
    /// `Time::Exploded::HasValidValues`. A second of 60 is allowed, for a leap
    /// second.
    pub fn has_valid_values(&self) -> bool {
        (1..=12).contains(&self.month)
            && (0..=6).contains(&self.day_of_week)
            && (1..=31).contains(&self.day_of_month)
            && (0..=23).contains(&self.hour)
            && (0..=59).contains(&self.minute)
            && (0..=60).contains(&self.second)
            && (0..=999).contains(&self.millisecond)
    }
}

/// `Time::ExplodedMostlyEquals`: all fields except the day of the week.
fn exploded_mostly_equals(lhs: &Exploded, rhs: &Exploded) -> bool {
    (
        lhs.year,
        lhs.month,
        lhs.day_of_month,
        lhs.hour,
        lhs.minute,
        lhs.second,
        lhs.millisecond,
    ) == (
        rhs.year,
        rhs.month,
        rhs.day_of_month,
        rhs.hour,
        rhs.minute,
        rhs.second,
        rhs.millisecond,
    )
}

/// The offset of a local time zone from UTC, as `base::Time::LocalExplode`
/// uses it.
pub trait LocalTimeZone {
    /// The amount to add to `utc` to get the local wall-clock time.
    fn offset_at_utc(&self, utc: Time) -> TimeDelta;
}

/// The local time zone when the system has no zone to use: UTC.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcLocalTimeZone;

impl LocalTimeZone for UtcLocalTimeZone {
    fn offset_at_utc(&self, _utc: Time) -> TimeDelta {
        TimeDelta::ZERO
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// algorithm). The month is 1 to 12 and the day is 1 to 31; the result is
/// valid for any other day, as in `timegm`.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day count since 1970-01-01: (year, month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The local wall-clock time of `time`, as microseconds since 1970-01-01 in
/// the given zone (`None` is UTC).
fn wall_clock_micros(time: Time, zone: Option<&dyn LocalTimeZone>) -> i128 {
    let utc = i128::from(time.since_origin().in_micros()) - UNIX_EPOCH_MICROS;
    match zone {
        Some(zone) => utc + i128::from(zone.offset_at_utc(time).in_micros()),
        None => utc,
    }
}

/// `Time::UTCExplode` (zone `None`) and `Time::LocalExplode` (a zone).
pub fn explode(time: Time, zone: Option<&dyn LocalTimeZone>) -> Exploded {
    let micros = wall_clock_micros(time, zone);
    let days = micros.div_euclid(MICROS_PER_DAY);
    let rest = micros.rem_euclid(MICROS_PER_DAY);
    let (year, month, day) = civil_from_days(days as i64);
    let millis_of_day = rest / 1000;
    Exploded {
        year: year as i32,
        month: month as i32,
        // 1970-01-01 was a Thursday, which is 4 for Sunday = 0.
        day_of_week: (days + 4).rem_euclid(7) as i32,
        day_of_month: day as i32,
        hour: (millis_of_day / 3_600_000) as i32,
        minute: ((millis_of_day / 60_000) % 60) as i32,
        second: ((millis_of_day / 1000) % 60) as i32,
        millisecond: (millis_of_day % 1000) as i32,
    }
}

/// The time with the wall-clock value `micros` (since 1970-01-01, in the zone),
/// or `None` if it does not fit in a `Time`.
fn time_from_wall_clock_micros(micros: i128, zone: Option<&dyn LocalTimeZone>) -> Option<Time> {
    let utc = match zone {
        // The offset is taken at the guessed time, then at the corrected time.
        Some(zone) => {
            let guess = micros
                - i128::from(
                    zone.offset_at_utc(time_from_unix_micros(micros)?)
                        .in_micros(),
                );
            let guess_time = time_from_unix_micros(guess)?;
            micros - i128::from(zone.offset_at_utc(guess_time).in_micros())
        }
        None => micros,
    };
    time_from_unix_micros(utc)
}

/// A `Time` from microseconds since 1970-01-01 UTC, or `None` on overflow.
fn time_from_unix_micros(micros: i128) -> Option<Time> {
    let origin = micros.checked_add(UNIX_EPOCH_MICROS)?;
    let origin = i64::try_from(origin).ok()?;
    Some(Time::from_origin(TimeDelta::from_micros(origin)))
}

/// `Time::FromUTCExploded` (zone `None`) and `Time::FromLocalExploded` (a
/// zone). A date that does not exist, such as February 30, gives `None`, as in
/// C++, which compares the result with the input.
pub fn from_exploded(exploded: &Exploded, zone: Option<&dyn LocalTimeZone>) -> Option<Time> {
    // A month out of range is normalized by C++ `timegm`, so the round trip
    // below would reject it. It is rejected here.
    if !(1..=12).contains(&exploded.month) {
        return None;
    }
    // Days are counted from the input, so an out of range day moves into the
    // next month, and the round trip below rejects it.
    let days = days_from_civil(
        i64::from(exploded.year),
        i64::from(exploded.month),
        i64::from(exploded.day_of_month),
    );
    let micros = i128::from(days) * MICROS_PER_DAY
        + i128::from(exploded.hour) * 3_600_000_000
        + i128::from(exploded.minute) * 60_000_000
        + i128::from(exploded.second) * 1_000_000
        + i128::from(exploded.millisecond) * 1000;
    let time = time_from_wall_clock_micros(micros, zone)?;
    if exploded_mostly_equals(&explode(time, zone), exploded) {
        Some(time)
    } else {
        None
    }
}

/// `UTCMidnight`: the start of the UTC day of `time`.
pub fn utc_midnight(time: Time) -> Time {
    let origin = i128::from(time.since_origin().in_micros());
    let day_start = origin.div_euclid(MICROS_PER_DAY) * MICROS_PER_DAY;
    // Both values are inside the range of the i64 origin: the day start is
    // never after the time.
    Time::from_origin(TimeDelta::from_micros(day_start as i64))
}

/// Splits `input` at each `separator`, and drops the empty parts, as
/// `base::SplitStringPiece` with `SPLIT_WANT_NONEMPTY` does.
fn split_nonempty(input: &str, separator: char) -> Vec<&str> {
    input
        .split(separator)
        .filter(|part| !part.is_empty())
        .collect()
}

/// `base::StringToInt` with the result type of the C++ call site.
fn parse_int(text: &str) -> Option<i32> {
    chromium_base::strings::string_to_int::<i32>(text)
}

/// `GetTimeFromString` in the local time zone `zone`.
///
/// Accepts `YYYY-MM-DDThh:mm:ss[.mmm]` followed by `Z`, `+hh[:mm]` or
/// `-hh[:mm]`. Without a suffix the time is local.
pub fn get_time_from_string_in_zone(raw_value: &str, zone: &dyn LocalTimeZone) -> Option<Time> {
    get_time_from_string_impl(raw_value, Some(zone))
}

/// `GetTimeFromString` in UTC, which is the zone of [`UtcLocalTimeZone`].
pub fn get_time_from_string(raw_value: &str) -> Option<Time> {
    get_time_from_string_impl(raw_value, Some(&UtcLocalTimeZone))
}

fn get_time_from_string_impl(raw_value: &str, zone: Option<&dyn LocalTimeZone>) -> Option<Time> {
    // Split the input into "date" and "time" parts.
    let parts = split_nonempty(raw_value, 'T');
    let [date, time] = parts.as_slice() else {
        return None;
    };
    let mut time: &str = time;

    // Parse the timezone suffix, if available.
    let mut has_timezone = false;
    let mut timezone_offset = TimeDelta::ZERO;
    if let Some(stripped) = time.strip_suffix('Z') {
        // Timezone is 'Z' (UTC).
        has_timezone = true;
        time = stripped;
    } else {
        let mut ahead = true;
        let mut parts = split_nonempty(time, '+');
        if parts.len() != 2 {
            ahead = false;
            parts = split_nonempty(time, '-');
        }
        if let [time_part, tz] = parts.as_slice() {
            // Timezone is "+/-hh:mm".
            let tz_parts = split_nonempty(tz, ':');
            let hour = parse_int(tz_parts.first()?)?;
            let minute = match tz_parts.get(1) {
                Some(minute) => parse_int(minute)?,
                None => 0,
            };
            has_timezone = true;
            time = *time_part;
            let offset =
                TimeDelta::from_hours(i64::from(hour)) + TimeDelta::from_minutes(i64::from(minute));
            timezone_offset = if ahead { offset } else { -offset };
        }
    }

    // Parse the date.
    let mut exploded = Exploded::default();
    {
        let parts = split_nonempty(date, '-');
        let [year, month, day] = parts.as_slice() else {
            return None;
        };
        exploded.year = parse_int(year)?;
        exploded.month = parse_int(month)?;
        exploded.day_of_month = parse_int(day)?;
    }

    // Parse the time.
    {
        let parts = split_nonempty(time, ':');
        let [hour, minute, seconds] = parts.as_slice() else {
            return None;
        };
        exploded.hour = parse_int(hour)?;
        exploded.minute = parse_int(minute)?;

        let seconds_parts = split_nonempty(seconds, '.');
        if seconds_parts.len() >= 3 {
            return None;
        }
        // Seconds that are only "." have no first part, and give no time.
        let first = seconds_parts.first()?;
        exploded.second = parse_int(first)?;
        // Only milliseconds with three digits are read. Any other fraction is
        // ignored, and so is its value.
        if let Some(fraction) = seconds_parts.get(1) {
            if fraction.len() == 3 {
                exploded.millisecond = parse_int(fraction)?;
            }
        }
    }

    // Convert back to a `base::Time`.
    if !exploded.has_valid_values() {
        return None;
    }
    let parsed = if has_timezone {
        from_exploded(&exploded, None)?
    } else {
        from_exploded(&exploded, zone)?
    };
    Some(parsed - timezone_offset)
}

/// `GetDateOnlyFromString`: `YYYY-MM-DD`, at the UTC midnight of that day.
pub fn get_date_only_from_string(raw_value: &str) -> Option<Time> {
    let parts = split_nonempty(raw_value, '-');
    let [year, month, day] = parts.as_slice() else {
        return None;
    };
    let exploded = Exploded {
        year: parse_int(year)?,
        month: parse_int(month)?,
        day_of_month: parse_int(day)?,
        ..Exploded::default()
    };
    let time = from_exploded(&exploded, None)?;
    Some(utc_midnight(time))
}

/// `FormatTimeAsString`: ISO 8601 in UTC with milliseconds, such as
/// `2012-07-19T15:59:13.123Z`. A null time gives `null`.
pub fn format_time_as_string(time: Time) -> String {
    if time.is_null() {
        return "null".to_string();
    }
    let e = explode(time, None);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        e.year, e.month, e.day_of_month, e.hour, e.minute, e.second, e.millisecond
    )
}

/// `FormatTimeAsStringLocaltime` in the local zone `zone`: ISO 8601 with
/// milliseconds and no offset, such as `2012-07-19T15:59:13.123`. A null time
/// gives `null`.
pub fn format_time_as_string_localtime_in_zone(time: Time, zone: &dyn LocalTimeZone) -> String {
    if time.is_null() {
        return "null".to_string();
    }
    let e = explode(time, Some(zone));
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        e.year, e.month, e.day_of_month, e.hour, e.minute, e.second, e.millisecond
    )
}

/// `FormatTimeAsStringLocaltime` in UTC, which is the zone of
/// [`UtcLocalTimeZone`].
pub fn format_time_as_string_localtime(time: Time) -> String {
    format_time_as_string_localtime_in_zone(time, &UtcLocalTimeZone)
}

#[cfg(test)]
mod tests;
