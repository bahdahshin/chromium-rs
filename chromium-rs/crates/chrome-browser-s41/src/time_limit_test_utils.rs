// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limit_test_utils.{h,cc}`:
//! builders of the UsageTimeLimit policy for the tests, and the time zones that
//! the tests use in place of `icu::TimeZone`.
//!
//! `TimeFromString` is `base::Time::FromUTCString`. It follows the NSPR parser
//! of `base/third_party/nspr/prtime.cc` for the forms the tests use: a month
//! name, a day, a year, a time of day, and an optional zone name. Words that the
//! NSPR parser does not know are skipped, and without a known zone the time is
//! GMT.

use chrome_browser_s12::time_limit_override::{Action, TimeLimitOverride};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

use crate::usage_time_limit_processor::IcuTimeZone;

/// The weekday names of the policy, as the tests pass them.
pub const MONDAY: &str = "MONDAY";
pub const TUESDAY: &str = "TUESDAY";
pub const WEDNESDAY: &str = "WEDNESDAY";
pub const THURSDAY: &str = "THURSDAY";
pub const FRIDAY: &str = "FRIDAY";
pub const SATURDAY: &str = "SATURDAY";
pub const SUNDAY: &str = "SUNDAY";

const TIME_LIMIT_LAST_UPDATED_AT: &str = "last_updated_millis";
const TIME_WINDOW_LIMIT: &str = "time_window_limit";
const TIME_USAGE_LIMIT: &str = "time_usage_limit";
const USAGE_LIMIT_RESET_AT: &str = "reset_at";
const USAGE_LIMIT_USAGE_QUOTA: &str = "usage_quota_mins";
const WINDOW_LIMIT_ENTRIES: &str = "entries";
const WINDOW_LIMIT_ENTRY_EFFECTIVE_DAY: &str = "effective_day";
const WINDOW_LIMIT_ENTRY_ENDS_AT: &str = "ends_at";
const WINDOW_LIMIT_ENTRY_STARTS_AT: &str = "starts_at";
const WINDOW_LIMIT_ENTRY_TIME_HOUR: &str = "hour";
const WINDOW_LIMIT_ENTRY_TIME_MINUTE: &str = "minute";

const MICROS_PER_SECOND: i64 = 1_000_000;
const SECONDS_PER_DAY: i64 = 86_400;

/// Days from 1970-01-01 to the given civil date (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The month number (1 to 12) of a name, case-insensitive, as NSPR matches it.
fn month_from_name(word: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let lower = word.to_ascii_lowercase();
    MONTHS
        .iter()
        .position(|name| *name == lower.as_str())
        .and_then(|index| i64::try_from(index + 1).ok())
}

/// The offset of a zone name from GMT, in minutes, and whether it is known.
fn zone_offset_minutes(word: &str) -> Option<i64> {
    match word.to_ascii_uppercase().as_str() {
        "GMT" | "UT" | "UTC" => Some(0),
        "PST" => Some(-8 * 60),
        "PDT" => Some(-7 * 60),
        "MST" => Some(-7 * 60),
        "MDT" => Some(-6 * 60),
        "CST" => Some(-6 * 60),
        "CDT" => Some(-5 * 60),
        "EST" => Some(-5 * 60),
        "EDT" => Some(-4 * 60),
        _ => None,
    }
}

/// `GMT+hhmm`, `GMT-h` and the like: the offset in minutes.
fn numeric_zone_offset(word: &str) -> Option<i64> {
    let upper = word.to_ascii_uppercase();
    let rest = upper.strip_prefix("GMT")?;
    let mut chars = rest.chars();
    let sign = match chars.next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let digits: String = chars.collect();
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let value: i64 = digits.parse().ok()?;
    let minutes = match digits.len() {
        4 => (value / 100) * 60 + value % 100,
        2 | 1 => value * 60,
        _ => return None,
    };
    Some(sign * minutes)
}

/// `utils::TimeFromString`: parses a date and time in UTC. The zone name is
/// read as in NSPR, so that a zone the parser does not know is GMT.
pub fn time_from_string(time_string: &str) -> Time {
    parse_utc_string(time_string).unwrap_or_default()
}

/// Like [`time_from_string`], but fails the test when the string does not
/// parse, as `ASSERT_TRUE(base::Time::FromString(...))` does in the C++ tests.
pub fn strict_time_from_string(time_string: &str) -> Time {
    parse_utc_string(time_string)
        .unwrap_or_else(|| panic!("wrong time string format: {time_string}"))
}

fn parse_utc_string(text: &str) -> Option<Time> {
    let mut month: Option<i64> = None;
    let mut day: Option<i64> = None;
    let mut year: Option<i64> = None;
    let mut time_of_day: Option<(i64, i64, i64)> = None;
    let mut zone_minutes: Option<i64> = None;

    for token in text.split(|c: char| c.is_whitespace() || c == ',') {
        if token.is_empty() {
            continue;
        }
        if token.contains(':') {
            let mut parts = token.split(':');
            let hour: i64 = parts.next()?.parse().ok()?;
            let minute: i64 = parts.next()?.parse().ok()?;
            let second: i64 = match parts.next() {
                Some(s) => s.split('.').next()?.parse().ok()?,
                None => 0,
            };
            time_of_day = Some((hour, minute, second));
        } else if token.chars().all(|c| c.is_ascii_digit()) {
            let value: i64 = token.parse().ok()?;
            if token.len() >= 3 || value > 31 {
                year = Some(value);
            } else if day.is_none() {
                day = Some(value);
            } else {
                year = Some(value);
            }
        } else if let Some(offset) = numeric_zone_offset(token) {
            zone_minutes = Some(offset);
        } else if let Some(m) = month_from_name(token) {
            month = Some(m);
        } else if let Some(offset) = zone_offset_minutes(token) {
            zone_minutes = Some(offset);
        }
        // Any other word, such as a weekday or a zone that the parser does not
        // know, is skipped.
    }

    let (hour, minute, second) = time_of_day.unwrap_or((0, 0, 0));
    let days = days_from_civil(year?, month?, day?);
    let local_seconds = days * SECONDS_PER_DAY + hour * 3600 + minute * 60 + second;
    // The zone offset moves the local time to GMT. No zone means GMT.
    let gmt_seconds = local_seconds - zone_minutes.unwrap_or(0) * 60;
    Some(Time::UNIX_EPOCH + TimeDelta::from_micros(gmt_seconds * MICROS_PER_SECOND))
}

/// `CreatePolicyTimestamp(time)`: the milliseconds since the Unix epoch.
pub fn create_policy_timestamp_of(time: Time) -> String {
    (time - Time::UNIX_EPOCH).in_millis().to_string()
}

/// `CreatePolicyTimestamp(time_string)`.
pub fn create_policy_timestamp(time_string: &str) -> String {
    create_policy_timestamp_of(time_from_string(time_string))
}

/// `CreateTime(hour, minute)`: the distance from midnight.
pub fn create_time(hour: i64, minute: i64) -> TimeDelta {
    debug_assert!((0..24).contains(&hour));
    debug_assert!((0..60).contains(&minute));
    TimeDelta::from_minutes(hour * 60 + minute)
}

/// `CreatePolicyTime(time)`: the time of day as the policy dictionary.
pub fn create_policy_time(time: TimeDelta) -> Dict {
    let hour = time.in_hours();
    let minute = time.in_minutes() - time.in_hours() * 60;
    let mut policy_time = Dict::new();
    policy_time.insert(
        WINDOW_LIMIT_ENTRY_TIME_HOUR.to_string(),
        Value::Int(i32::try_from(hour).unwrap_or(0)),
    );
    policy_time.insert(
        WINDOW_LIMIT_ENTRY_TIME_MINUTE.to_string(),
        Value::Int(i32::try_from(minute).unwrap_or(0)),
    );
    policy_time
}

/// `CreateTimeWindow`: one entry of the time window limit.
pub fn create_time_window(
    day: &str,
    start_time: TimeDelta,
    end_time: TimeDelta,
    last_updated: Time,
) -> Dict {
    let mut time_window = Dict::new();
    time_window.insert(
        WINDOW_LIMIT_ENTRY_EFFECTIVE_DAY.to_string(),
        Value::from(day),
    );
    time_window.insert(
        WINDOW_LIMIT_ENTRY_STARTS_AT.to_string(),
        Value::Dict(create_policy_time(start_time)),
    );
    time_window.insert(
        WINDOW_LIMIT_ENTRY_ENDS_AT.to_string(),
        Value::Dict(create_policy_time(end_time)),
    );
    time_window.insert(
        TIME_LIMIT_LAST_UPDATED_AT.to_string(),
        Value::from(create_policy_timestamp_of(last_updated)),
    );
    time_window
}

/// `CreateTimeUsage`: the usage quota of one day.
pub fn create_time_usage(usage_quota: TimeDelta, last_updated: Time) -> Dict {
    let mut time_usage = Dict::new();
    time_usage.insert(
        USAGE_LIMIT_USAGE_QUOTA.to_string(),
        Value::Int(i32::try_from(usage_quota.in_minutes()).unwrap_or(0)),
    );
    time_usage.insert(
        TIME_LIMIT_LAST_UPDATED_AT.to_string(),
        Value::from(create_policy_timestamp_of(last_updated)),
    );
    time_usage
}

/// `CreateTimeLimitPolicy(reset_time)`: a policy with only the reset time of
/// the time usage limit.
pub fn create_time_limit_policy(reset_time: TimeDelta) -> Dict {
    let mut time_usage_limit = Dict::new();
    time_usage_limit.insert(
        USAGE_LIMIT_RESET_AT.to_string(),
        Value::Dict(create_policy_time(reset_time)),
    );
    let mut time_limit = Dict::new();
    time_limit.insert(TIME_USAGE_LIMIT.to_string(), Value::Dict(time_usage_limit));
    time_limit
}

/// Returns the dictionary of the key `key` of `dict`, replacing the value with
/// an empty dictionary when the key is missing or holds another type.
fn ensure_dict<'a>(dict: &'a mut Dict, key: &str) -> &'a mut Dict {
    if !matches!(dict.get(key), Some(Value::Dict(_))) {
        dict.insert(key.to_string(), Value::Dict(Dict::new()));
    }
    match dict.get_mut(key) {
        Some(Value::Dict(inner)) => inner,
        _ => unreachable!("the key was just set to a dictionary"),
    }
}

/// Returns the list of the key `key` of `dict`, replacing the value with an
/// empty list when the key is missing or holds another type.
fn ensure_list<'a>(dict: &'a mut Dict, key: &str) -> &'a mut List {
    if !matches!(dict.get(key), Some(Value::List(_))) {
        dict.insert(key.to_string(), Value::List(List::new()));
    }
    match dict.get_mut(key) {
        Some(Value::List(inner)) => inner,
        _ => unreachable!("the key was just set to a list"),
    }
}

/// `AddTimeUsageLimit`: adds the usage quota of `day` to the policy.
pub fn add_time_usage_limit(policy: &mut Dict, day: &str, quota: TimeDelta, last_updated: Time) {
    let time_usage_limit = ensure_dict(policy, TIME_USAGE_LIMIT);
    time_usage_limit.insert(
        day.to_ascii_lowercase(),
        Value::Dict(create_time_usage(quota, last_updated)),
    );
}

/// `AddTimeWindowLimit`: appends a window limit entry to the policy.
pub fn add_time_window_limit(
    policy: &mut Dict,
    day: &str,
    start_time: TimeDelta,
    end_time: TimeDelta,
    last_updated: Time,
) {
    let time_window_limit = ensure_dict(policy, TIME_WINDOW_LIMIT);
    let window_limit_entries = ensure_list(time_window_limit, WINDOW_LIMIT_ENTRIES);
    window_limit_entries.push(Value::Dict(create_time_window(
        day,
        start_time,
        end_time,
        last_updated,
    )));
}

/// The override dictionary of `action` created at `created_at`, without a
/// duration.
fn override_value(action: Action, created_at: Time, duration: Option<TimeDelta>) -> Value {
    Value::Dict(TimeLimitOverride::new(action, created_at, duration).to_dictionary())
}

/// `AddOverride`: appends an override without a duration.
pub fn add_override(policy: &mut Dict, action: Action, created_at: Time) {
    let overrides = ensure_list(
        policy,
        chrome_browser_s12::time_limit_override::OVERRIDES_DICT_KEY,
    );
    overrides.push(override_value(action, created_at, None));
}

/// `AddOverrideWithDuration`: appends an override with a duration.
pub fn add_override_with_duration(
    policy: &mut Dict,
    action: Action,
    created_at: Time,
    duration: TimeDelta,
) {
    let overrides = ensure_list(
        policy,
        chrome_browser_s12::time_limit_override::OVERRIDES_DICT_KEY,
    );
    overrides.push(override_value(action, created_at, Some(duration)));
}

/// `PolicyToString`: the policy as JSON, or the empty text.
pub fn policy_to_string(policy: &Dict) -> String {
    Value::Dict(policy.clone()).to_json()
}

/// A time zone with a fixed offset from GMT and no daylight saving time.
pub struct FixedOffsetZone {
    offset_ms: i32,
}

impl FixedOffsetZone {
    pub fn new(offset_ms: i32) -> Self {
        Self { offset_ms }
    }
}

impl IcuTimeZone for FixedOffsetZone {
    fn get_offset(&self, _date_ms: f64) -> Result<(i32, i32), i32> {
        Ok((self.offset_ms, 0))
    }

    fn get_raw_offset(&self) -> i32 {
        self.offset_ms
    }
}

const HOUR_MS: i32 = 3_600_000;
const DAY_MS: f64 = 86_400_000.0;

/// The days since the Unix epoch of the given civil date. `month` is 1 to 12.
fn civil_day(year: i64, month: i64, day: i64) -> i64 {
    days_from_civil(year, month, day)
}

/// The Pacific time zone of ICU (`PST`, America/Los_Angeles): -8 hours from
/// GMT, with the United States daylight saving rules since 2007. The rules are
/// applied to the local time that the processor passes.
pub struct PacificZone;

impl PacificZone {
    /// Whether the local wall time `date_ms` (milliseconds since the Unix epoch)
    /// is in daylight saving time.
    fn is_daylight(date_ms: f64) -> bool {
        // The year of the local time. Times before 1970 are not used by the
        // tests, so the floor of the day count is enough.
        let days = (date_ms / DAY_MS).floor();
        let (year, _, _) = civil_from_days(days as i64);
        // Daylight saving starts on the second Sunday of March at 02:00 local
        // standard time, and ends on the first Sunday of November at 02:00
        // daylight time (01:00 standard time).
        let march_first = civil_day(year, 3, 1);
        let first_sunday_march = march_first + (-weekday_of_days(march_first)).rem_euclid(7);
        let start_day = first_sunday_march + 7;
        let november_first = civil_day(year, 11, 1);
        let end_day = november_first + (-weekday_of_days(november_first)).rem_euclid(7);
        let start_ms = start_day as f64 * DAY_MS + 2.0 * f64::from(HOUR_MS);
        let end_ms = end_day as f64 * DAY_MS + 1.0 * f64::from(HOUR_MS);
        date_ms >= start_ms && date_ms < end_ms
    }
}

/// The day of the week of a day count since the Unix epoch, with Sunday as 0.
/// 1970-01-01 was a Thursday, which is 4.
fn weekday_of_days(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

/// The civil date of a day count since the Unix epoch.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

impl IcuTimeZone for PacificZone {
    fn get_offset(&self, date_ms: f64) -> Result<(i32, i32), i32> {
        let dst = if Self::is_daylight(date_ms) {
            HOUR_MS
        } else {
            0
        };
        Ok((-8 * HOUR_MS, dst))
    }

    fn get_raw_offset(&self) -> i32 {
        -8 * HOUR_MS
    }
}

/// `icu::TimeZone::createTimeZone(id)` for the IDs that the tests use. ICU
/// gives the GMT zone for an ID that it does not know, and that is what this
/// returns for the rest.
pub fn create_time_zone(id: &str) -> Box<dyn IcuTimeZone> {
    match id {
        "GMT+0300" => Box::new(FixedOffsetZone::new(3 * HOUR_MS)),
        "GMT+0800" => Box::new(FixedOffsetZone::new(8 * HOUR_MS)),
        "EST" => Box::new(FixedOffsetZone::new(-5 * HOUR_MS)),
        "PST" => Box::new(PacificZone),
        _ => Box::new(FixedOffsetZone::new(0)),
    }
}
