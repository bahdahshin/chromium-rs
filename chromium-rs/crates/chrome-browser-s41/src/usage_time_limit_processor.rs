// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/usage_time_limit_processor.{h,cc}`.
//!
//! The processor decides the current state of a child's session from the
//! UsageTimeLimit policy, the override of the policy, a local override and the
//! time used today. [`get_state`] is the entry point of the C++ `GetState`.
//! The C++ `UsageTimeLimitProcessor` class is the private
//! [`UsageTimeLimitProcessor`] of this module.
//!
//! The time zone is the trait [`IcuTimeZone`]: ICU is not a crate of this tree.

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use chrome_browser_s12::time_limit_override::{TimeLimitOverride, OVERRIDES_DICT_KEY};
use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

/// The calls of `icu::TimeZone` that the processor makes.
///
/// The processor always asks for the offset of a local time (`local = true`
/// in the C++ `getOffset`). `date_ms` is milliseconds since the Unix epoch.
pub trait IcuTimeZone {
    /// `getOffset(date, true, raw, dst, status)`. Returns the raw and the
    /// daylight saving offsets in milliseconds, or the ICU error code of
    /// `status` when it is a failure.
    fn get_offset(&self, date_ms: f64) -> Result<(i32, i32), i32>;

    /// `getRawOffset()`: the offset in milliseconds without daylight saving.
    fn get_raw_offset(&self) -> i32;
}

/// The keys of the UsageTimeLimit policy.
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
const TIME_LIMIT_WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

/// Defaults to midnight.
const DEFAULT_USAGE_LIMIT_RESET_TIME: TimeDelta = TimeDelta::ZERO;

/// Returns `true` when `now` is inside the window `[start, end)`.
fn contains_time(start: Time, end: Time, now: Time) -> bool {
    now >= start && now < end
}

/// Returns `true` when `a < b`. When `b` is null, this returns `true`.
fn is_before(a: Time, b: Time) -> bool {
    b.is_null() || a < b
}

/// `UTCMidnight()`: the start of the UTC day of `time`.
fn utc_midnight(time: Time) -> Time {
    const DAY_MICROS: i64 = 86_400_000_000;
    let micros = time.since_origin().in_micros();
    Time::from_origin(TimeDelta::from_micros(
        micros - micros.rem_euclid(DAY_MICROS),
    ))
}

/// The day of the week of the UTC day of `time`, with Sunday as 0. The
/// origin of `Time` (1601-01-01) is a Monday.
fn utc_day_of_week(time: Time) -> i32 {
    const DAY_MICROS: i64 = 86_400_000_000;
    let days = time.since_origin().in_micros().div_euclid(DAY_MICROS);
    // 1601-01-01 is a Monday, which is day 1 of the week.
    i32::try_from((days + 1).rem_euclid(7)).unwrap_or(0)
}

/// `base::Time::Now()`.
fn now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Returns the value of `key` when it is a string.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// Returns the value of `key` when it is an integer.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// Returns the value of `key` when it is a dictionary.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        Some(Value::Dict(value)) => Some(value),
        _ => None,
    }
}

/// Returns the value of `key` when it is a list.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    match dict.get(key) {
        Some(Value::List(value)) => Some(value),
        _ => None,
    }
}

/// Transforms the time dictionary sent on the UsageTimeLimit policy to a
/// TimeDelta, that represents the distance from midnight. Returns `None` when
/// the hour or the minute is missing.
fn dict_to_time_delta(policy_time: &Dict) -> Option<TimeDelta> {
    let hour = find_int(policy_time, WINDOW_LIMIT_ENTRY_TIME_HOUR)?;
    let minute = find_int(policy_time, WINDOW_LIMIT_ENTRY_TIME_MINUTE)?;
    Some(TimeDelta::from_minutes(
        i64::from(hour) * 60 + i64::from(minute),
    ))
}

/// Transforms weekday strings into the Weekday enum. Unknown names are Sunday.
fn get_weekday(weekday: &str) -> internal::Weekday {
    match TIME_LIMIT_WEEKDAYS
        .iter()
        .position(|name| weekday.eq_ignore_ascii_case(name))
    {
        Some(index) => internal::weekday_from_index(index),
        None => internal::Weekday::Sunday,
    }
}

/// Parses an `int64` the way `base::StringToInt64` does.
fn parse_i64(text: &str) -> Option<i64> {
    string_to_int::<i64>(text)
}

/// Returns the usage limit reset time, or the default when `time_usage_limit`
/// is absent.
fn get_usage_limit_reset_time(time_usage_limit: Option<&internal::TimeUsageLimit>) -> TimeDelta {
    match time_usage_limit {
        Some(limit) => limit.resets_at,
        None => DEFAULT_USAGE_LIMIT_RESET_TIME,
    }
}

/// Entries and types of the policy, as in the C++ `internal` namespace.
pub mod internal {
    use std::collections::HashMap;

    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::{Dict, Value};

    use super::{
        dict_to_time_delta, find_dict, find_int, find_list, find_str, get_weekday, parse_i64,
        TIME_LIMIT_LAST_UPDATED_AT, TIME_LIMIT_WEEKDAYS, USAGE_LIMIT_RESET_AT,
        USAGE_LIMIT_USAGE_QUOTA, WINDOW_LIMIT_ENTRIES, WINDOW_LIMIT_ENTRY_EFFECTIVE_DAY,
        WINDOW_LIMIT_ENTRY_ENDS_AT, WINDOW_LIMIT_ENTRY_STARTS_AT,
    };

    /// `Weekday`. Sunday is 0.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Weekday {
        Sunday = 0,
        Monday,
        Tuesday,
        Wednesday,
        Thursday,
        Friday,
        Saturday,
        /// `kCount`: the number of days in a week.
        Count,
    }

    /// Returns the weekday of `index` (`0` is Sunday). Indexes out of the week
    /// are reduced modulo 7 by the callers, so this is only used with values
    /// from 0 to 6.
    pub(crate) fn weekday_from_index(index: usize) -> Weekday {
        match index {
            0 => Weekday::Sunday,
            1 => Weekday::Monday,
            2 => Weekday::Tuesday,
            3 => Weekday::Wednesday,
            4 => Weekday::Thursday,
            5 => Weekday::Friday,
            _ => Weekday::Saturday,
        }
    }

    /// `WeekdayShift`: shifts `current_day` forward for a positive `shift` and
    /// backwards for a negative one, wrapping around the week.
    pub(crate) fn weekday_shift(current_day: Weekday, shift: i32) -> Weekday {
        let days = i32::try_from(WEEK_DAYS).unwrap_or(7);
        let index = (current_day as i32 + shift).rem_euclid(days);
        weekday_from_index(usize::try_from(index).unwrap_or(0))
    }

    /// The number of days in a week, `kCount`.
    pub(crate) const WEEK_DAYS: usize = 7;

    /// `TimeWindowLimitBoundaries`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TimeWindowLimitBoundaries {
        pub starts: Time,
        pub ends: Time,
    }

    /// `TimeWindowLimitEntry`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TimeWindowLimitEntry {
        /// Start time of time window limit. This is the distance from midnight.
        pub starts_at: TimeDelta,
        /// End time of time window limit. This is the distance from midnight.
        pub ends_at: TimeDelta,
        /// Last time this entry was updated.
        pub last_updated: Time,
    }

    impl TimeWindowLimitEntry {
        /// Whether the time window limit entry ends on the following day from
        /// its start.
        pub fn is_overnight(&self) -> bool {
            self.ends_at < self.starts_at
        }

        /// Returns the timestamps for the start and the end of the time window
        /// limit. `start_day_midnight` is the UTC midnight of the start day.
        pub fn get_limits(&self, start_day_midnight: Time) -> TimeWindowLimitBoundaries {
            let days = if self.is_overnight() { 1 } else { 0 };
            TimeWindowLimitBoundaries {
                starts: start_day_midnight + self.starts_at,
                ends: start_day_midnight + TimeDelta::from_days(days) + self.ends_at,
            }
        }
    }

    /// `TimeWindowLimit`: one window limit entry for each weekday.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TimeWindowLimit {
        /// Only the days that have an entry are stored.
        pub entries: HashMap<Weekday, Option<TimeWindowLimitEntry>>,
    }

    impl TimeWindowLimit {
        /// Reads the `time_window_limit` value of the policy. Entries that are
        /// not dictionaries or lack a field are ignored.
        pub fn new(window_limit_val: &Value) -> Self {
            let mut limit = Self::default();
            let Value::Dict(window_limit_dict) = window_limit_val else {
                return limit;
            };
            let Some(entries) = find_list(window_limit_dict, WINDOW_LIMIT_ENTRIES) else {
                return limit;
            };

            for entry_val in entries {
                let Value::Dict(entry_dict) = entry_val else {
                    continue;
                };
                let effective_day = find_str(entry_dict, WINDOW_LIMIT_ENTRY_EFFECTIVE_DAY);
                let starts_at = find_dict(entry_dict, WINDOW_LIMIT_ENTRY_STARTS_AT);
                let ends_at = find_dict(entry_dict, WINDOW_LIMIT_ENTRY_ENDS_AT);
                let last_updated_value = find_str(entry_dict, TIME_LIMIT_LAST_UPDATED_AT);

                let (Some(effective_day), Some(starts_at), Some(ends_at), Some(last_updated_value)) =
                    (effective_day, starts_at, ends_at, last_updated_value)
                else {
                    // Missing information, so this entry will be ignored.
                    continue;
                };

                let Some(last_updated) = parse_i64(last_updated_value) else {
                    // Cannot process entry without a valid last updated.
                    continue;
                };

                let (Some(starts_at), Some(ends_at)) =
                    (dict_to_time_delta(starts_at), dict_to_time_delta(ends_at))
                else {
                    continue;
                };

                let entry = TimeWindowLimitEntry {
                    starts_at,
                    ends_at,
                    last_updated: Time::UNIX_EPOCH + TimeDelta::from_millis(last_updated),
                };

                let weekday = get_weekday(effective_day);
                // Only one time window limit per day is supported. If more than
                // one is sent, the latest updated is used.
                let replace = match limit.entries.get(&weekday) {
                    Some(Some(existing)) => existing.last_updated < entry.last_updated,
                    _ => true,
                };
                if replace {
                    limit.entries.insert(weekday, Some(entry));
                }
            }
            limit
        }

        /// The entry of `weekday`, if the policy has one.
        pub fn entry(&self, weekday: Weekday) -> Option<TimeWindowLimitEntry> {
            self.entries.get(&weekday).copied().flatten()
        }
    }

    /// `TimeUsageLimitEntry`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TimeUsageLimitEntry {
        pub usage_quota: TimeDelta,
        pub last_updated: Time,
    }

    /// `TimeUsageLimit`: the usage quota for each weekday, and the time of
    /// day when the quota is reset.
    #[derive(Clone, Debug, PartialEq)]
    pub struct TimeUsageLimit {
        /// Only the days that have an entry are stored.
        pub entries: HashMap<Weekday, Option<TimeUsageLimitEntry>>,
        pub resets_at: TimeDelta,
    }

    impl TimeUsageLimit {
        /// Reads the `time_usage_limit` dictionary of the policy. A day without
        /// a valid last-updated time or usage quota is ignored.
        pub fn new(usage_limit_dict: &Dict) -> Self {
            // Default reset time is midnight.
            let mut resets_at = TimeDelta::from_minutes(0);
            if let Some(resets_at_value) = find_dict(usage_limit_dict, USAGE_LIMIT_RESET_AT) {
                if let Some(parsed) = dict_to_time_delta(resets_at_value) {
                    resets_at = parsed;
                }
            }

            let mut entries = HashMap::new();
            for weekday_key in TIME_LIMIT_WEEKDAYS {
                let Some(entry_dict) = find_dict(usage_limit_dict, weekday_key) else {
                    continue;
                };
                let usage_quota = find_int(entry_dict, USAGE_LIMIT_USAGE_QUOTA);
                let Some(last_updated_value) = find_str(entry_dict, TIME_LIMIT_LAST_UPDATED_AT)
                else {
                    // Cannot process entry without a valid last updated.
                    continue;
                };
                let Some(last_updated) = parse_i64(last_updated_value) else {
                    continue;
                };
                let Some(usage_quota) = usage_quota else {
                    continue;
                };

                let weekday = get_weekday(weekday_key);
                let entry = TimeUsageLimitEntry {
                    usage_quota: TimeDelta::from_minutes(i64::from(usage_quota)),
                    last_updated: Time::UNIX_EPOCH + TimeDelta::from_millis(last_updated),
                };
                entries.insert(weekday, Some(entry));
            }
            Self { entries, resets_at }
        }

        /// The entry of `weekday`, if the policy has one.
        pub fn entry(&self, weekday: Weekday) -> Option<TimeUsageLimitEntry> {
            self.entries.get(&weekday).copied().flatten()
        }
    }
}

use internal::{
    TimeUsageLimit, TimeUsageLimitEntry, TimeWindowLimit, TimeWindowLimitEntry, Weekday,
};

/// `PolicyType`: which policy is responsible for a state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PolicyType {
    #[default]
    NoPolicy,
    /// An override, either a lock or an unlock.
    Override,
    /// Past bed time (ie, 9pm).
    FixedLimit,
    /// Too much time on screen (ie, 30 minutes per day).
    UsageLimit,
}

/// `State`: the state of the user session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Whether the device is currently locked.
    pub is_locked: bool,
    /// Which policy is responsible for the current state.
    /// If it is locked, one of [ Override, FixedLimit, UsageLimit ].
    /// If it is not locked, one of [ NoPolicy, Override ].
    pub active_policy: PolicyType,
    /// Whether time_usage_limit is currently active.
    pub is_time_usage_limit_enabled: bool,
    /// Remaining screen usage quota. Only available if
    /// is_time_usage_limit_enabled is true.
    pub remaining_usage: TimeDelta,
    /// When the time usage limit started being enforced. Only available when
    /// is_time_usage_limit_enabled is true and remaining_usage is 0.
    pub time_usage_limit_started: Time,
    /// Next epoch time that time limit state could change.
    pub next_state_change_time: Time,
    /// The policy that will be active in the next state.
    pub next_state_active_policy: PolicyType,
    /// The next time that the user's session will be unlocked. Only set when
    /// is_locked is true.
    pub next_unlock_time: Time,
}

/// The policy of one user, read once and used by the processor.
struct UsageTimeLimitProcessor<'a> {
    /// The policy time window limit object.
    time_window_limit: Option<TimeWindowLimit>,
    /// The policy time usage limit object.
    time_usage_limit: Option<TimeUsageLimit>,
    /// The policy override object, or the local override when it is newer.
    time_limit_override: Option<TimeLimitOverride>,
    /// How long the user has used the device.
    used_time: TimeDelta,
    /// When the used_time data was collected.
    usage_timestamp: Time,
    /// The current time, not necessarily equal to usage_timestamp.
    current_time: Time,
    /// The device's time zone.
    time_zone: &'a dyn IcuTimeZone,
    /// Current weekday, extracted from current time.
    current_weekday: Weekday,
    /// The previous state calculated by this class.
    previous_state: Option<&'a State>,
    /// The active time window limit.
    active_time_window_limit: Option<TimeWindowLimitEntry>,
    /// The active time usage limit.
    active_time_usage_limit: Option<TimeUsageLimitEntry>,
    /// The enabled time usage limit, active or not.
    enabled_time_usage_limit: Option<TimeUsageLimitEntry>,
    /// Whether there is a window limit overridden.
    overridden_window_limit: bool,
    /// Whether there is a usage limit overridden.
    overridden_usage_limit: bool,
}

impl<'a> UsageTimeLimitProcessor<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        time_window_limit: Option<TimeWindowLimit>,
        time_usage_limit: Option<TimeUsageLimit>,
        time_limit_override: Option<TimeLimitOverride>,
        local_time_limit_override: Option<TimeLimitOverride>,
        used_time: TimeDelta,
        usage_timestamp: Time,
        current_time: Time,
        time_zone: &'a dyn IcuTimeZone,
        previous_state: Option<&'a State>,
    ) -> Self {
        let mut processor = Self {
            time_window_limit,
            time_usage_limit,
            time_limit_override: None,
            used_time,
            usage_timestamp,
            current_time,
            time_zone,
            current_weekday: Weekday::Sunday,
            previous_state,
            active_time_window_limit: None,
            active_time_usage_limit: None,
            enabled_time_usage_limit: None,
            overridden_window_limit: false,
            overridden_usage_limit: false,
        };
        processor.current_weekday = processor.get_current_weekday();
        processor.enabled_time_usage_limit = processor.get_enabled_time_usage_limit();

        // Use the local override if it is newer than the policy override,
        // otherwise ignore the local override.
        let should_use_local_override = match (&local_time_limit_override, &time_limit_override) {
            (Some(local), Some(policy)) => local.created_at() > policy.created_at(),
            (Some(_), None) => true,
            (None, _) => false,
        };
        processor.time_limit_override = if should_use_local_override {
            local_time_limit_override
        } else {
            time_limit_override
        };

        // The overridden flags are set when the active limits are looked up.
        let (active_window, overridden_window) = processor.get_active_time_window_limit();
        processor.active_time_window_limit = active_window;
        processor.overridden_window_limit = overridden_window;

        let (active_usage, overridden_usage) = processor.get_active_time_usage_limit();
        processor.active_time_usage_limit = active_usage;
        processor.overridden_usage_limit = overridden_usage;

        processor
    }

    /// The window limit entry of `weekday`, if the policy has one.
    fn window_entry(&self, weekday: Weekday) -> Option<TimeWindowLimitEntry> {
        self.time_window_limit
            .as_ref()
            .and_then(|limit| limit.entry(weekday))
    }

    /// The usage limit entry of `weekday`, if the policy has one.
    fn usage_entry(&self, weekday: Weekday) -> Option<TimeUsageLimitEntry> {
        self.time_usage_limit
            .as_ref()
            .and_then(|limit| limit.entry(weekday))
    }

    fn get_expected_reset_time(&self) -> Time {
        let delta_from_midnight = self.current_time - self.local_midnight(self.current_time);
        let mut shift_in_days = 1;
        if delta_from_midnight < self.usage_limit_reset_time() {
            shift_in_days = 0;
        }
        self.convert_policy_time(self.usage_limit_reset_time(), shift_in_days)
    }

    fn get_remaining_time_usage(&self) -> Option<TimeDelta> {
        let enabled = self.enabled_time_usage_limit?;
        Some(std::cmp::max(
            enabled.usage_quota - self.used_time,
            TimeDelta::from_minutes(0),
        ))
    }

    fn get_state(&self) -> State {
        let is_locked = self.is_locked();
        let active_policy = self.get_active_policy();

        // Time usage limit is enabled if there is an entry for the current day
        // and it is not overridden.
        let mut is_time_usage_limit_enabled = false;
        let mut remaining_usage = TimeDelta::ZERO;
        if let Some(remaining) = self.get_remaining_time_usage() {
            is_time_usage_limit_enabled = true;
            remaining_usage = remaining;
        }

        let delta_zero = TimeDelta::from_minutes(0);
        let current_state_above_usage_limit =
            is_time_usage_limit_enabled && remaining_usage <= delta_zero;
        let previous = self.previous_state;
        let previous_state_below_usage_limit = previous
            .is_some_and(|p| p.is_time_usage_limit_enabled && p.remaining_usage > delta_zero);
        let previous_state_no_usage_limit =
            previous.is_some_and(|p| !p.is_time_usage_limit_enabled);
        let previous_state_above_usage_limit = previous
            .is_some_and(|p| p.is_time_usage_limit_enabled && p.remaining_usage <= delta_zero);

        let mut time_usage_limit_started = Time::default();
        if (previous_state_below_usage_limit || previous_state_no_usage_limit || previous.is_none())
            && current_state_above_usage_limit
        {
            // Time usage limit just started being enforced.
            time_usage_limit_started = self.usage_timestamp;
        } else if previous_state_above_usage_limit {
            // Time usage limit was already enforced.
            if let Some(p) = previous {
                time_usage_limit_started = p.time_usage_limit_started;
            }
        }

        let (next_state_change_time, next_state_active_policy) = self.get_next_state_change_time();
        let next_unlock_time = self.get_next_unlock_time();

        State {
            is_locked,
            active_policy,
            is_time_usage_limit_enabled,
            remaining_usage,
            time_usage_limit_started,
            next_state_change_time,
            next_state_active_policy,
            next_unlock_time,
        }
    }

    fn get_consecutive_time_window_limit_duration(&self, weekday: Weekday) -> TimeDelta {
        let mut duration = TimeDelta::from_minutes(0);
        let Some(current_day_entry) = self.window_entry(weekday) else {
            return duration;
        };

        // Iterate through the entries as long as they are consecutive or overlap.
        let mut last_entry_end = current_day_entry.starts_at;
        for i in 0..internal::WEEK_DAYS {
            let shift = i32::try_from(i).unwrap_or(0);
            let Some(window_limit_entry) =
                self.window_entry(internal::weekday_shift(weekday, shift))
            else {
                // It is not consecutive.
                break;
            };
            if window_limit_entry.starts_at > last_entry_end {
                break;
            }

            if window_limit_entry.is_overnight() {
                duration +=
                    (TimeDelta::from_hours(24) - last_entry_end) + window_limit_entry.ends_at;
            } else {
                duration += std::cmp::max(
                    window_limit_entry.ends_at - last_entry_end,
                    TimeDelta::from_minutes(0),
                );
                // This entry is not overnight, so the next one cannot be a
                // consecutive window.
                break;
            }
            last_entry_end = window_limit_entry.ends_at;
        }
        duration
    }

    fn is_window_limit_overridden(&self, weekday: Weekday) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if self.time_window_limit.is_none() || ovr.is_lock() {
            return false;
        }

        // If there's an override with duration, the window limit is overridden
        // only if the override is active and its duration is not over, since it
        // works as a lock override after the duration.
        if ovr.duration().is_some() {
            return self.has_active_override_with_duration()
                && !self.is_override_duration_finished();
        }

        if self.was_override_canceled_by_window_limit(weekday) {
            return false;
        }

        // The window limit entry of the weekday. The caller has checked that
        // the weekday has an entry, so a missing entry means no override.
        let Some(window_limit_entry) = self.window_entry(weekday) else {
            return false;
        };

        let mut days_behind = 0;
        for i in 0..internal::WEEK_DAYS {
            let shift = i32::try_from(i).unwrap_or(0);
            if internal::weekday_shift(weekday, shift) == self.current_weekday {
                days_behind = shift;
                break;
            }
        }

        let window_limit_start =
            self.convert_policy_time(window_limit_entry.starts_at, -days_behind);
        let window_limit_end =
            window_limit_start + self.get_consecutive_time_window_limit_duration(weekday);

        contains_time(window_limit_start, window_limit_end, ovr.created_at())
    }

    fn is_usage_limit_overridden(&self, weekday: Weekday) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if ovr.is_lock() {
            return false;
        }

        let Some(previous) = self.previous_state else {
            return false;
        };
        if self.time_usage_limit.is_none() {
            return false;
        }

        // If there's an override with duration, the usage limit is overridden
        // only if the override is active and its duration is not over, since it
        // works as a lock override after the duration.
        if ovr.duration().is_some() {
            return self.has_active_override_with_duration()
                && !self.is_override_duration_finished();
        }

        if self.was_override_canceled_by_usage_time_limit(weekday) {
            return false;
        }

        let last_reset_time = self.convert_policy_time(self.lock_override_reset_time(), 0);
        let usage_limit_enforced_previously = previous.is_time_usage_limit_enabled
            && previous.remaining_usage <= TimeDelta::from_minutes(0);
        let override_created_after_usage_limit_start = !previous.time_usage_limit_started.is_null()
            && ovr.created_at() > previous.time_usage_limit_started
            && ovr.created_at() >= last_reset_time;
        usage_limit_enforced_previously && override_created_after_usage_limit_start
    }

    fn was_override_canceled_by_usage_time_limit(&self, weekday: Weekday) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if self.time_usage_limit.is_none() {
            return false;
        }

        // If the time usage limit has been updated since the override, the
        // override is cancelled.
        self.usage_entry(weekday)
            .is_some_and(|entry| entry.last_updated > ovr.created_at())
    }

    fn was_override_canceled_by_window_limit(&self, weekday: Weekday) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if self.time_window_limit.is_none() {
            return false;
        }

        // If the window limit has been updated since the override, the override
        // is cancelled.
        self.window_entry(weekday)
            .is_some_and(|window_limit| window_limit.last_updated > ovr.created_at())
    }

    fn has_active_override_with_duration(&self) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if ovr.is_lock() || ovr.duration().is_none() {
            return false;
        }

        let current_usage_limit_day =
            if self.current_time > self.convert_policy_time(self.usage_limit_reset_time(), 0) {
                self.current_weekday
            } else {
                internal::weekday_shift(self.current_weekday, -1)
            };

        if self.current_time >= self.get_current_override_end_time()
            || self.was_override_canceled_by_usage_time_limit(current_usage_limit_day)
        {
            return false;
        }

        if self.time_window_limit.is_none() {
            return true;
        }

        let previous_weekday = internal::weekday_shift(self.current_weekday, -1);
        // Active time window limit that started on the previous day.
        if let Some(previous_day_entry) = self.window_entry(previous_weekday) {
            if previous_day_entry.is_overnight()
                && self.was_override_canceled_by_window_limit(previous_weekday)
            {
                return false;
            }
        }

        !self.was_override_canceled_by_window_limit(self.current_weekday)
    }

    /// Returns the active time window limit, and whether a window limit was
    /// overridden.
    fn get_active_time_window_limit(&self) -> (Option<TimeWindowLimitEntry>, bool) {
        if self.time_window_limit.is_none() {
            return (None, false);
        }
        let mut overridden = false;

        let previous_weekday = internal::weekday_shift(self.current_weekday, -1);
        // Active time window limit that started on the previous day.
        let mut previous_day_active_entry = None;
        if let Some(previous_day_entry) = self.window_entry(previous_weekday) {
            if previous_day_entry.is_overnight() {
                let limit_start = self.convert_policy_time(previous_day_entry.starts_at, -1);
                let limit_end = self.convert_policy_time(previous_day_entry.ends_at, 0);

                if contains_time(limit_start, limit_end, self.current_time) {
                    if self.is_window_limit_overridden(previous_weekday) {
                        overridden = true;
                    } else {
                        previous_day_active_entry = Some(previous_day_entry);
                    }
                }
            }
        }

        // Active time window limit that started today.
        let mut current_day_active_entry = None;
        if let Some(current_day_entry) = self.window_entry(self.current_weekday) {
            let limit_start = self.convert_policy_time(current_day_entry.starts_at, 0);
            let limit_end = self.convert_policy_time(
                current_day_entry.ends_at,
                if current_day_entry.is_overnight() {
                    1
                } else {
                    0
                },
            );

            if contains_time(limit_start, limit_end, self.current_time) {
                if self.is_window_limit_overridden(self.current_weekday) {
                    overridden = true;
                } else {
                    current_day_active_entry = Some(current_day_entry);
                }
            }
        }

        let active = match (current_day_active_entry, previous_day_active_entry) {
            (Some(current), Some(previous)) => {
                // If two windows overlap and are active now, the one that ends
                // later is returned.
                if current.is_overnight() || current.ends_at > previous.ends_at {
                    Some(current)
                } else {
                    Some(previous)
                }
            }
            (Some(current), None) => Some(current),
            (None, previous) => previous,
        };
        (active, overridden)
    }

    fn get_enabled_time_usage_limit(&self) -> Option<TimeUsageLimitEntry> {
        self.time_usage_limit.as_ref()?;
        let current_usage_limit_day =
            if self.current_time >= self.convert_policy_time(self.usage_limit_reset_time(), 0) {
                self.current_weekday
            } else {
                internal::weekday_shift(self.current_weekday, -1)
            };
        self.usage_entry(current_usage_limit_day)
    }

    /// Returns the active time usage limit, and whether a usage limit was
    /// overridden.
    fn get_active_time_usage_limit(&self) -> (Option<TimeUsageLimitEntry>, bool) {
        if self.time_usage_limit.is_none() {
            return (None, false);
        }

        let current_usage_limit_day =
            if self.current_time > self.convert_policy_time(self.usage_limit_reset_time(), 0) {
                self.current_weekday
            } else {
                internal::weekday_shift(self.current_weekday, -1)
            };

        let current_usage_limit = self.get_enabled_time_usage_limit();

        if self.is_usage_limit_overridden(current_usage_limit_day) {
            return (None, true);
        }

        if let Some(limit) = current_usage_limit {
            if self.used_time >= limit.usage_quota {
                return (Some(limit), false);
            }
        }
        (None, false)
    }

    fn is_override_duration_finished(&self) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if ovr.is_lock() {
            return false;
        }
        let Some(duration) = ovr.duration() else {
            return false;
        };

        let lock_time = ovr.created_at() + duration;
        if contains_time(ovr.created_at(), lock_time, self.current_time) {
            return false;
        }
        true
    }

    fn should_be_locked_by_override(&self) -> bool {
        let is_lock = self.time_limit_override.is_some_and(|ovr| ovr.is_lock());
        (self.has_active_override() && is_lock)
            || (self.has_active_override_with_duration() && self.is_override_duration_finished())
    }

    fn has_active_override(&self) -> bool {
        let Some(ovr) = self.time_limit_override else {
            return false;
        };
        if self.active_time_window_limit.is_some() || self.active_time_usage_limit.is_some() {
            return false;
        }

        if self.overridden_window_limit || self.overridden_usage_limit {
            return true;
        }

        if ovr.duration().is_some() {
            return self.has_active_override_with_duration();
        }

        let mut last_reset_time = self.convert_policy_time(self.lock_override_reset_time(), 0);
        if self.current_time < last_reset_time {
            last_reset_time = last_reset_time - TimeDelta::from_days(1);
        }

        let mut override_cancelled_by_window_limit = false;
        if self.time_window_limit.is_some() {
            // Check if yesterday's or today's window limit ended after the
            // override was created.
            for i in -1..=0 {
                let weekday = internal::weekday_shift(self.current_weekday, i);
                if let Some(window_limit) = self.window_entry(weekday) {
                    let window_limit_start = self.convert_policy_time(window_limit.starts_at, i);
                    let window_limit_end = window_limit_start
                        + self.get_consecutive_time_window_limit_duration(weekday);
                    if self.current_time >= window_limit_end && window_limit_end > ovr.created_at()
                    {
                        override_cancelled_by_window_limit = true;
                        break;
                    }
                }
            }
        }

        let has_valid_lock_override =
            ovr.created_at() > last_reset_time && !override_cancelled_by_window_limit;

        if !has_valid_lock_override {
            return false;
        }

        // Check if the usage time was increased before the override creation,
        // which invalidates it.
        if let Some(previous) = self.previous_state {
            if previous.is_time_usage_limit_enabled
                && previous.remaining_usage <= TimeDelta::from_minutes(0)
            {
                if let Some(enabled) = self.enabled_time_usage_limit {
                    if ovr.created_at() < enabled.last_updated {
                        return false;
                    }
                }
            }
        }

        true
    }

    fn is_locked(&self) -> bool {
        self.active_time_usage_limit.is_some()
            || self.active_time_window_limit.is_some()
            || self.should_be_locked_by_override()
    }

    fn get_active_policy(&self) -> PolicyType {
        // If there's an active override with duration, the active policy is
        // always the override.
        if self.has_active_override_with_duration() {
            return PolicyType::Override;
        }

        if self.active_time_window_limit.is_some() {
            return PolicyType::FixedLimit;
        }

        if self.active_time_usage_limit.is_some() {
            return PolicyType::UsageLimit;
        }

        if self.has_active_override() {
            return PolicyType::Override;
        }

        PolicyType::NoPolicy
    }

    /// Returns the time when the active time limit will end.
    fn get_active_time_limit_end_time(&self) -> Time {
        let Some(active_window) = self.active_time_window_limit else {
            return Time::default();
        };

        let today_active = self.is_today_time_window_limit_active();
        let window_limit_duration = if today_active {
            self.get_consecutive_time_window_limit_duration(self.current_weekday)
        } else {
            self.get_consecutive_time_window_limit_duration(internal::weekday_shift(
                self.current_weekday,
                -1,
            ))
        };
        self.convert_policy_time(active_window.starts_at, if today_active { 0 } else { -1 })
            + window_limit_duration
    }

    /// Returns the next time when the usage limit will reset.
    fn get_next_usage_limit_reset_time(&self) -> Time {
        let has_reset_today = (self.current_time - self.local_midnight(self.current_time))
            >= self.usage_limit_reset_time();
        self.convert_policy_time(
            self.usage_limit_reset_time(),
            if has_reset_today { 1 } else { 0 },
        )
    }

    /// Returns the time when the current override will end. If there is no
    /// override, returns the null time.
    fn get_current_override_end_time(&self) -> Time {
        let Some(ovr) = self.time_limit_override else {
            return Time::default();
        };

        let mut reset_time =
            self.local_midnight(ovr.created_at()) + self.lock_override_reset_time();

        if is_before(reset_time, ovr.created_at()) {
            reset_time = reset_time + TimeDelta::from_days(1);
        }

        reset_time
    }

    /// Returns the time when the lock override will end.
    fn get_lock_override_end_time(&self) -> Time {
        if !self.should_be_locked_by_override() {
            return Time::default();
        }
        self.get_current_override_end_time()
    }

    /// Returns the next time when the user session will be unlocked.
    fn get_next_unlock_time(&self) -> Time {
        if !self.is_locked() {
            return Time::default();
        }

        let mut unlock_time = Time::default();

        // When the current active time window limit ends.
        if self.active_time_window_limit.is_some() {
            unlock_time = std::cmp::max(unlock_time, self.get_active_time_limit_end_time());
        }

        // When the usage quota resets.
        if self.active_time_usage_limit.is_some() {
            let next_usage_limit_reset = self.get_next_usage_limit_reset_time();
            unlock_time = std::cmp::max(unlock_time, next_usage_limit_reset);
            // The usage limit could reset while a window limit is active. Check
            // the window limits of yesterday, today and tomorrow, and use the
            // end of a window limit that is active at the reset.
            if self.time_window_limit.is_some() {
                for i in -1..=1 {
                    let weekday = internal::weekday_shift(self.current_weekday, i);
                    if let Some(window_limit) = self.window_entry(weekday) {
                        let limits = window_limit.get_limits(
                            self.local_midnight(self.current_time)
                                + TimeDelta::from_days(i64::from(i)),
                        );
                        // Ignores the time window limit if it is overridden.
                        if self.overridden_window_limit
                            && contains_time(limits.starts, limits.ends, self.current_time)
                        {
                            continue;
                        }
                        if contains_time(limits.starts, limits.ends, next_usage_limit_reset) {
                            unlock_time = std::cmp::max(unlock_time, limits.ends);
                        }
                    }
                }
            }
        }

        // When a lock override will become inactive.
        if self.should_be_locked_by_override() {
            // The lock override ends either on the next reset time or when a
            // bedtime ends.
            let mut lock_override_ends = Time::default();
            if let Some(ovr) = self.time_limit_override {
                if self.time_window_limit.is_some() && !self.is_override_duration_finished() {
                    // Search a time window limit that could start before the lock
                    // override ends and retrieve its end time. It could be
                    // yesterday's, today's or tomorrow's time window limit.
                    for i in -1..=1 {
                        let weekday = internal::weekday_shift(self.current_weekday, i);
                        if let Some(window_limit) = self.window_entry(weekday) {
                            let window_limit_start =
                                self.convert_policy_time(window_limit.starts_at, i);

                            // The window limit starts after the end of the override.
                            if window_limit_start > self.get_lock_override_end_time() {
                                continue;
                            }

                            let window_limit_end = window_limit_start
                                + self.get_consecutive_time_window_limit_duration(weekday);

                            if window_limit_end > ovr.created_at()
                                && is_before(window_limit_end, lock_override_ends)
                            {
                                lock_override_ends = window_limit_end;
                            }
                        }
                    }
                }
            }
            // The override end is set to the default reset time when:
            // 1. No window limit starts before the reset time;
            // 2. A window limit starts and ends before the reset time, and an
            //    unlock with duration is active. An unlock with duration must
            //    lock the device at least until the reset time.
            if lock_override_ends.is_null() || self.is_override_duration_finished() {
                lock_override_ends =
                    std::cmp::max(lock_override_ends, self.get_lock_override_end_time());
            }
            unlock_time = std::cmp::max(unlock_time, lock_override_ends);
        }

        unlock_time
    }

    /// Returns the expected time when the state will change, and the policy
    /// that will be active then.
    fn get_next_state_change_time(&self) -> (Time, PolicyType) {
        let mut next_change = Time::default();
        let mut out_next_active = PolicyType::NoPolicy;

        let active_time_window_limit_ends = self.get_active_time_limit_end_time();
        let next_usage_quota_reset = self.get_next_usage_limit_reset_time();

        // Check when the next time window limit starts.
        if self.time_window_limit.is_some() && self.active_time_window_limit.is_none() {
            let mut start_day = internal::weekday_shift(self.current_weekday, 1);
            let delta_from_midnight = self.current_time - self.local_midnight(self.current_time);
            let todays_time_limit_not_started = self
                .window_entry(self.current_weekday)
                .is_some_and(|entry| entry.starts_at > delta_from_midnight);
            // If today's time limit has not started yet, the search starts today.
            if todays_time_limit_not_started {
                start_day = self.current_weekday;
            }

            // Search a time window limit in the next following days.
            for i in 0..internal::WEEK_DAYS {
                let days = i32::try_from(i).unwrap_or(0);
                if let Some(entry) = self.window_entry(internal::weekday_shift(start_day, days)) {
                    let shift = if start_day == self.current_weekday {
                        0
                    } else {
                        1
                    };
                    let start_time = self.convert_policy_time(entry.starts_at, days + shift);
                    if is_before(start_time, next_change) {
                        next_change = start_time;
                        out_next_active = PolicyType::FixedLimit;
                    }
                    break;
                }
            }
        }

        // Minimum time when the current time usage quota could end. Not
        // calculated when the time usage limit has already finished.
        if self.time_usage_limit.is_some()
            && self.active_time_usage_limit.is_none()
            && !self.overridden_usage_limit
            && self.active_time_window_limit.is_none()
        {
            // If there is an active time usage, look when it would lock the
            // session if the user keeps using it.
            if let Some(enabled) = self.enabled_time_usage_limit {
                let quota_ends = self.current_time + (enabled.usage_quota - self.used_time);
                if is_before(quota_ends, next_change) {
                    next_change = quota_ends;
                    out_next_active = PolicyType::UsageLimit;
                }
            }
        }

        // Look for the next time usage, and calculate the minimum time when it
        // could end.
        if self.time_usage_limit.is_some() {
            for i in 1..internal::WEEK_DAYS {
                let days = i32::try_from(i).unwrap_or(0);
                if let Some(usage_limit_entry) =
                    self.usage_entry(internal::weekday_shift(self.current_weekday, days))
                {
                    let quota_ends = self.convert_policy_time(self.usage_limit_reset_time(), days)
                        + usage_limit_entry.usage_quota;
                    if is_before(quota_ends, next_change) {
                        next_change = quota_ends;
                        out_next_active = PolicyType::UsageLimit;
                    }
                    break;
                }
            }
        }

        // When the current active time window limit ends.
        if self.active_time_window_limit.is_some()
            && is_before(active_time_window_limit_ends, next_change)
        {
            next_change = active_time_window_limit_ends;
            let usage_is_exhausted = match self.active_time_usage_limit {
                Some(active_usage) => {
                    self.used_time >= active_usage.usage_quota
                        && active_time_window_limit_ends < next_usage_quota_reset
                }
                None => false,
            };
            if usage_is_exhausted {
                out_next_active = PolicyType::UsageLimit;
            } else {
                out_next_active = PolicyType::NoPolicy;
            }
        }

        // When the usage quota resets. Only calculated if there is an enforced
        // time usage limit, and when it ends no other policy would be active.
        let window_ends_before_reset = match self.active_time_window_limit {
            Some(window) => window.ends_at < self.usage_limit_reset_time(),
            None => true,
        };
        if self.active_time_usage_limit.is_some()
            && window_ends_before_reset
            && is_before(next_usage_quota_reset, next_change)
        {
            next_change = next_usage_quota_reset;
            out_next_active = PolicyType::NoPolicy;
        }

        // When a lock override will become inactive. Lock overrides are disabled
        // at the same time as the time usage limit resets.
        let is_lock_override = self.time_limit_override.is_some_and(|ovr| ovr.is_lock());
        if self.has_active_override() && is_lock_override {
            let lock_end = self.get_lock_override_end_time();

            if is_before(lock_end, next_change) {
                next_change = lock_end;
                if self.active_time_window_limit.is_some()
                    && active_time_window_limit_ends > next_usage_quota_reset
                {
                    out_next_active = PolicyType::FixedLimit;
                } else {
                    out_next_active = PolicyType::NoPolicy;
                }
            }
        }

        // When an override with duration will change the state. It changes
        // either when the duration is over (then the next state works as a lock
        // override) or at the same time as the time usage limit resets.
        if self.has_active_override_with_duration() {
            if let Some(ovr) = self.time_limit_override {
                if let Some(duration) = ovr.duration() {
                    let lock_time = ovr.created_at() + duration;
                    if !self.is_override_duration_finished() {
                        next_change = lock_time;
                        out_next_active = PolicyType::Override;
                    } else {
                        next_change = self.get_lock_override_end_time();
                        out_next_active = PolicyType::NoPolicy;

                        if self.time_window_limit.is_some() {
                            // Check yesterday's, today's and tomorrow's window
                            // limits, since these can end after the next change
                            // time, or start at the next change time. If so, the
                            // next active policy is a fixed limit.
                            for i in -1..=1 {
                                let weekday = internal::weekday_shift(self.current_weekday, i);
                                if let Some(window_limit) = self.window_entry(weekday) {
                                    let window_start =
                                        self.convert_policy_time(window_limit.starts_at, i);
                                    let window_end = window_start
                                        + self.get_consecutive_time_window_limit_duration(weekday);

                                    if contains_time(window_start, window_end, next_change)
                                        || next_change == window_start
                                    {
                                        out_next_active = PolicyType::FixedLimit;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        (next_change, out_next_active)
    }

    fn is_today_time_window_limit_active(&self) -> bool {
        if self.time_window_limit.is_none() {
            return false;
        }

        let yesterday_window_limit =
            self.window_entry(internal::weekday_shift(self.current_weekday, -1));
        let delta_from_midnight = self.current_time - self.local_midnight(self.current_time);

        if self.active_time_window_limit.is_some() || self.overridden_window_limit {
            let yesterday_ends_before_now = match yesterday_window_limit {
                None => true,
                Some(yesterday) => {
                    !yesterday.is_overnight() || yesterday.ends_at < delta_from_midnight
                }
            };
            return yesterday_ends_before_now;
        }
        false
    }

    fn usage_limit_reset_time(&self) -> TimeDelta {
        get_usage_limit_reset_time(self.time_usage_limit.as_ref())
    }

    fn lock_override_reset_time(&self) -> TimeDelta {
        // The default behaviour is to stop enforcing the lock override at the
        // same time as the time usage limit resets.
        self.usage_limit_reset_time()
    }

    /// Returns the UTC midnight of the local day of `time`.
    fn local_midnight(&self, time: Time) -> Time {
        let time_zone_offset = self.get_time_zone_offset(time);
        utc_midnight(time + time_zone_offset) - time_zone_offset
    }

    fn get_current_weekday(&self) -> Weekday {
        let time_zone_offset = self.get_time_zone_offset(self.current_time);
        let midnight_delta = self.current_time - utc_midnight(self.current_time);
        // Shift in days due to the time zone.
        let time_zone_shift = if midnight_delta + time_zone_offset < TimeDelta::from_hours(0) {
            -1
        } else if midnight_delta + time_zone_offset >= TimeDelta::from_hours(24) {
            1
        } else {
            0
        };

        let day_of_week = utc_day_of_week(self.current_time);
        internal::weekday_shift(
            internal::weekday_from_index(usize::try_from(day_of_week).unwrap_or(0)),
            time_zone_shift,
        )
    }

    /// Returns the offset of the time zone at `time`, with daylight saving.
    fn get_time_zone_offset(&self, time: Time) -> TimeDelta {
        let date_ms = (time - Time::UNIX_EPOCH).in_secs_f64() * 1000.0;
        match self.time_zone.get_offset(date_ms) {
            Ok((raw_offset, dst_offset)) => {
                TimeDelta::from_millis(i64::from(raw_offset) + i64::from(dst_offset))
            }
            // The fallback is the raw offset of the time zone, without daylight
            // saving time.
            Err(_) => TimeDelta::from_millis(i64::from(self.time_zone.get_raw_offset())),
        }
    }

    /// Converts the policy time, a distance from midnight, to a timestamp. The
    /// day is the day of the current time shifted by `shift_in_days`.
    fn convert_policy_time(&self, policy_time: TimeDelta, shift_in_days: i32) -> Time {
        self.local_midnight(self.current_time)
            + TimeDelta::from_days(i64::from(shift_in_days))
            + policy_time
    }
}

/// `TimeWindowLimitFromPolicy`.
pub fn time_window_limit_from_policy(time_limit: &Dict) -> Option<TimeWindowLimit> {
    time_limit.get(TIME_WINDOW_LIMIT).map(TimeWindowLimit::new)
}

/// `TimeUsageLimitFromPolicy`. A `time_usage_limit` that is not a dictionary
/// gives `None`.
pub fn time_usage_limit_from_policy(time_limit: &Dict) -> Option<TimeUsageLimit> {
    match time_limit.get(TIME_USAGE_LIMIT)? {
        Value::Dict(usage_limit) => Some(TimeUsageLimit::new(usage_limit)),
        _ => None,
    }
}

/// `OverrideFromPolicy`: the most recent override of the policy.
pub fn override_from_policy(time_limit: &Dict) -> Option<TimeLimitOverride> {
    TimeLimitOverride::most_recent_from_list(find_list(time_limit, OVERRIDES_DICT_KEY))
}

/// Returns the current state of the user session with the given usage time
/// limit policy.
///
/// `time_limit` is the dictionary with the UsageTimeLimit policy data.
/// `local_override` is the dictionary with the data of the last local override
/// (authorized by parent access code). `used_time` is the time used in the
/// current day. `usage_timestamp` is when `used_time` was collected. It usually
/// differs from `current_time` by milliseconds. `previous_state` is the state
/// previously returned by this function.
pub fn get_state(
    time_limit: &Dict,
    local_override: Option<&Dict>,
    used_time: TimeDelta,
    usage_timestamp: Time,
    current_time: Time,
    time_zone: &dyn IcuTimeZone,
    previous_state: Option<&State>,
) -> State {
    let _ = usage_timestamp;
    let time_window_limit = time_window_limit_from_policy(time_limit);
    let time_usage_limit = time_usage_limit_from_policy(time_limit);
    let time_limit_override = override_from_policy(time_limit);
    let local_time_limit_override = TimeLimitOverride::from_dictionary(local_override);
    // The C++ GetState ignores `usage_timestamp` and passes `current_time` to
    // the processor twice: `used_time, current_time, current_time, time_zone,
    // previous_state`. This port does the same.
    UsageTimeLimitProcessor::new(
        time_window_limit,
        time_usage_limit,
        time_limit_override,
        local_time_limit_override,
        used_time,
        current_time,
        current_time,
        time_zone,
        previous_state,
    )
    .get_state()
}

/// Returns the expected time that the used time stored should be reset.
///
/// `time_limit` is the dictionary with the UsageTimeLimit policy data.
/// `local_override` is the dictionary with the data of the last local override.
pub fn get_expected_reset_time(
    time_limit: &Dict,
    local_override: Option<&Dict>,
    current_time: Time,
    time_zone: &dyn IcuTimeZone,
) -> Time {
    let time_window_limit = time_window_limit_from_policy(time_limit);
    let time_usage_limit = time_usage_limit_from_policy(time_limit);
    let time_limit_override = override_from_policy(time_limit);
    let local_time_limit_override = TimeLimitOverride::from_dictionary(local_override);
    UsageTimeLimitProcessor::new(
        time_window_limit,
        time_usage_limit,
        time_limit_override,
        local_time_limit_override,
        TimeDelta::from_minutes(0),
        Time::default(),
        current_time,
        time_zone,
        None,
    )
    .get_expected_reset_time()
}

/// Returns the remaining time usage if the time usage limit is enabled.
///
/// `time_limit` is the dictionary with the UsageTimeLimit policy data.
/// `local_override` is the dictionary with the data of the last local override.
/// `used_time` is the time used in the current day.
pub fn get_remaining_time_usage(
    time_limit: &Dict,
    local_override: Option<&Dict>,
    current_time: Time,
    used_time: TimeDelta,
    time_zone: &dyn IcuTimeZone,
) -> Option<TimeDelta> {
    let time_window_limit = time_window_limit_from_policy(time_limit);
    let time_usage_limit = time_usage_limit_from_policy(time_limit);
    let time_limit_override = override_from_policy(time_limit);
    let local_time_limit_override = TimeLimitOverride::from_dictionary(local_override);
    UsageTimeLimitProcessor::new(
        time_window_limit,
        time_usage_limit,
        time_limit_override,
        local_time_limit_override,
        used_time,
        Time::default(),
        current_time,
        time_zone,
        None,
    )
    .get_remaining_time_usage()
}

/// Returns the time of the day when the TimeUsageLimit policy is reset, as the
/// distance from midnight.
pub fn get_time_usage_limit_reset_time(time_limit: &Dict) -> TimeDelta {
    get_usage_limit_reset_time(time_usage_limit_from_policy(time_limit).as_ref())
}

/// Compares two Usage Time Limit policy dictionaries and returns which
/// PolicyTypes changed between the two versions. Changes on simple overrides are
/// not reported, but changes on overrides with durations are, because this
/// function is intended for notifications, and the former does not trigger
/// those while the latter does.
pub fn updated_policy_types(old_policy: &Dict, new_policy: &Dict) -> BTreeSet<PolicyType> {
    let mut updated_policies = BTreeSet::new();
    if time_usage_limit_from_policy(old_policy) != time_usage_limit_from_policy(new_policy) {
        updated_policies.insert(PolicyType::UsageLimit);
    }
    if time_window_limit_from_policy(old_policy) != time_window_limit_from_policy(new_policy) {
        updated_policies.insert(PolicyType::FixedLimit);
    }

    let old_override = override_from_policy(old_policy);
    let new_override = override_from_policy(new_policy);
    // Override changes are added only when the new override has a duration.
    if old_override != new_override {
        if let Some(new) = new_override {
            if new.duration().is_some() {
                updated_policies.insert(PolicyType::Override);
            }
        }
    }
    updated_policies
}

/// Returns the active time limit policies in `time_limit_prefs`.
/// `time_limit_prefs` is the value of the usage time limit preference of a user.
pub fn get_enabled_time_limit_policies(time_limit_prefs: &Dict) -> BTreeSet<PolicyType> {
    let mut enabled_policies = BTreeSet::new();

    if let Some(time_window_limit) = time_window_limit_from_policy(time_limit_prefs) {
        if !time_window_limit.entries.is_empty() {
            enabled_policies.insert(PolicyType::FixedLimit);
        }
    }

    if let Some(time_usage_limit) = time_usage_limit_from_policy(time_limit_prefs) {
        if !time_usage_limit.entries.is_empty() {
            enabled_policies.insert(PolicyType::UsageLimit);
        }
    }

    if let Some(time_limit_override) = override_from_policy(time_limit_prefs) {
        let current = now();
        // Ignores the override time limit that is not created within one day.
        if current > time_limit_override.created_at()
            && current - time_limit_override.created_at() < TimeDelta::from_days(1)
        {
            enabled_policies.insert(PolicyType::Override);
        }
    }

    enabled_policies
}
