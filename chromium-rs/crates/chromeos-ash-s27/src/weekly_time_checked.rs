// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/weekly_time/weekly_time_checked.cc`.

use chromeos_ash_s12::time_utils::Exploded;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Dict;

use crate::local_time::LocalTimeZone;

/// Key of the day of the week in a dict. `WeeklyTimeChecked::kDayOfWeek`.
pub const DAY_OF_WEEK: &str = "day_of_week";
/// Key of the time in a dict. `WeeklyTimeChecked::kMillisecondsSinceMidnight`.
pub const MILLISECONDS_SINCE_MIDNIGHT: &str = "milliseconds_since_midnight";
/// The names of the days, Monday first. `WeeklyTimeChecked::kWeekDays`.
pub const WEEK_DAYS: [&str; 7] = [
    "MONDAY",
    "TUESDAY",
    "WEDNESDAY",
    "THURSDAY",
    "FRIDAY",
    "SATURDAY",
    "SUNDAY",
];

/// `base::Time::kMillisecondsPerDay`.
const MILLISECONDS_PER_DAY: i32 = 86_400_000;

/// The days of the week, with Monday = 1 as in `common_schemas.yaml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Day {
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6,
    Sunday = 7,
}

/// All days, Monday first. Index `n - 1` is the day with number `n`.
const DAYS: [Day; 7] = [
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];

impl Day {
    /// The day with number `number` (1 to 7), or `None`.
    pub fn from_number(number: i32) -> Option<Day> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        DAYS.get(index).copied()
    }

    /// The name of the day, as in the policy, for example "MONDAY".
    pub fn name(self) -> &'static str {
        WEEK_DAYS[self as usize - 1]
    }
}

/// `WeeklyTimeChecked`: a day of the week and a time of that day, in local time
/// without a time zone. It is checked when it is made, so the time is always in
/// `[0, 1 day)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyTimeChecked {
    day_of_week: Day,
    milliseconds_since_midnight: i32,
}

impl WeeklyTimeChecked {
    /// `WeeklyTimeChecked::NextDay()`.
    pub fn next_day(day: Day) -> Day {
        // Monday is index 0, Sunday is index 6. The day after Sunday is Monday.
        DAYS[day as usize % 7]
    }

    pub fn new(day_of_week: Day, milliseconds_since_midnight: i32) -> Self {
        Self {
            day_of_week,
            milliseconds_since_midnight,
        }
    }

    /// Constructs from a dict:
    /// `{ "day_of_week": string, "milliseconds_since_midnight": int }`.
    /// Returns `None` if a key is missing or has a bad value. Value types are
    /// checked as in `base::Value::FindString` and `FindInt`.
    pub fn from_dict(dict: &Dict) -> Option<Self> {
        let day_of_week_str = dict.get(DAY_OF_WEEK)?.as_str()?;
        let index = WEEK_DAYS.iter().position(|name| *name == day_of_week_str)?;
        let day_of_week = DAYS.get(index).copied()?;

        let milliseconds = dict.get(MILLISECONDS_SINCE_MIDNIGHT)?.as_int()?;
        if !(0..MILLISECONDS_PER_DAY).contains(&milliseconds) {
            return None;
        }

        Some(Self::new(day_of_week, milliseconds))
    }

    /// Constructs from exploded calendar fields. Sunday is 0 in
    /// `Exploded::day_of_week` and becomes 7; 7 is also accepted as Sunday.
    /// Returns `None` if `day_of_week` is not in 0 to 7. Explode gives only
    /// 0 to 6.
    pub fn from_exploded(exploded: &Exploded) -> Option<Self> {
        let day_of_week = if exploded.day_of_week == 0 {
            7
        } else {
            exploded.day_of_week
        };
        let day = Day::from_number(day_of_week)?;
        let milliseconds = exploded
            .hour
            .wrapping_mul(3_600_000)
            .wrapping_add(exploded.minute.wrapping_mul(60_000))
            .wrapping_add(exploded.second.wrapping_mul(1_000))
            .wrapping_add(exploded.millisecond);
        Some(Self::new(day, milliseconds))
    }

    /// Constructs from `time` in local time, in the zone `zone`.
    pub fn from_time_as_local_time(zone: &dyn LocalTimeZone, time: Time) -> Option<Self> {
        Self::from_exploded(&zone.local_explode(time))
    }

    /// Constructs from `time_delta`, the opposite of [`Self::to_time_delta`].
    /// The delta is taken modulo one week, and a negative one wraps forward.
    pub fn from_time_delta(time_delta: TimeDelta) -> Self {
        const WEEK_MICROS: i64 = 7 * 86_400 * 1_000_000;
        const DAY_MICROS: i64 = 86_400 * 1_000_000;

        let mut micros = time_delta.in_micros() % WEEK_MICROS;
        if micros < 0 {
            micros += WEEK_MICROS;
        }
        let day = micros / DAY_MICROS;
        let millis = (micros - day * DAY_MICROS) / 1_000;

        // Monday starts at 1, not at 0.
        let day_of_week =
            Day::from_number(i32::try_from(day).unwrap_or(0) + 1).unwrap_or(Day::Monday);
        Self::new(day_of_week, i32::try_from(millis).unwrap_or(0))
    }

    /// Converts to a time delta from Monday 0:00. (Monday, 0) = 0,
    /// (Monday, 5h) = 5h, (Tuesday, 0) = 1d, (Tuesday, 5m) = 1d + 5m, and so on.
    pub fn to_time_delta(&self) -> TimeDelta {
        TimeDelta::from_days(self.day_of_week as i64 - 1)
            + TimeDelta::from_millis(i64::from(self.milliseconds_since_midnight))
    }

    pub fn day_of_week(&self) -> Day {
        self.day_of_week
    }

    pub fn milliseconds_since_midnight(&self) -> i32 {
        self.milliseconds_since_midnight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weekly_time_test_support::{
        build_weekly_time_checked_dict, day_to_string, time_from_string, Berlin,
    };
    use chromium_base::value::Value;

    const TIME_STRING: &str = "20 Aug 2024 10:00";
    const MILLISECONDS_IN_HOUR: i32 = 3_600_000;

    fn dict_from_json(json: &str) -> Dict {
        match Value::from_json_with(json, chromium_base::value::JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(Value::Dict(dict)) => dict,
            _ => panic!("not a dict: {json}"),
        }
    }

    #[test]
    fn next_day() {
        let cases = [
            (Day::Monday, Day::Tuesday),
            (Day::Tuesday, Day::Wednesday),
            (Day::Wednesday, Day::Thursday),
            (Day::Thursday, Day::Friday),
            (Day::Friday, Day::Saturday),
            (Day::Saturday, Day::Sunday),
            (Day::Sunday, Day::Monday),
        ];
        for (day, expected) in cases {
            assert_eq!(
                WeeklyTimeChecked::next_day(day),
                expected,
                "{}",
                day_to_string(day)
            );
        }
    }

    #[test]
    fn equality() {
        let w1 = WeeklyTimeChecked::new(Day::Monday, 111);
        assert_eq!(w1, WeeklyTimeChecked::new(Day::Monday, 111));
        assert_ne!(w1, WeeklyTimeChecked::new(Day::Tuesday, 111));
        assert_ne!(w1, WeeklyTimeChecked::new(Day::Monday, 222));
    }

    #[test]
    fn from_dict() {
        let dict = build_weekly_time_checked_dict(Day::Wednesday, 123_456);
        let result = WeeklyTimeChecked::from_dict(&dict).expect("valid");
        assert_eq!(result.day_of_week(), Day::Wednesday);
        assert_eq!(result.milliseconds_since_midnight(), 123_456);
    }

    #[test]
    fn from_dict_missing_day_of_week() {
        let dict = dict_from_json(r#"{"milliseconds_since_midnight": 1234}"#);
        assert_eq!(WeeklyTimeChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_invalid_day_of_week() {
        let dict =
            dict_from_json(r#"{"day_of_week": "FOOBAR", "milliseconds_since_midnight": 1234}"#);
        assert_eq!(WeeklyTimeChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_missing_milliseconds_since_midnight() {
        let dict = dict_from_json(r#"{"day_of_week": "MONDAY"}"#);
        assert_eq!(WeeklyTimeChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_invalid_milliseconds_since_midnight() {
        let dict =
            dict_from_json(r#"{"day_of_week": "MONDAY", "milliseconds_since_midnight": -1}"#);
        assert_eq!(WeeklyTimeChecked::from_dict(&dict), None);
        let dict =
            dict_from_json(r#"{"day_of_week": "MONDAY", "milliseconds_since_midnight": 86400000}"#);
        assert_eq!(WeeklyTimeChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_exploded() {
        let time = time_from_string(TIME_STRING);
        let exploded = Berlin.local_explode(time);
        let w = WeeklyTimeChecked::from_exploded(&exploded).expect("valid");
        assert_eq!(w.day_of_week(), Day::Tuesday);
        assert_eq!(w.milliseconds_since_midnight(), 10 * MILLISECONDS_IN_HOUR);
    }

    #[test]
    fn from_time_as_local_time() {
        let time = time_from_string(TIME_STRING);
        let w = WeeklyTimeChecked::from_time_as_local_time(&Berlin, time).expect("valid");
        assert_eq!(w.day_of_week(), Day::Tuesday);
        assert_eq!(w.milliseconds_since_midnight(), 10 * MILLISECONDS_IN_HOUR);
    }

    #[test]
    fn from_time_delta() {
        let cases: [(TimeDelta, Day, i32); 16] = [
            (TimeDelta::ZERO, Day::Monday, 0),
            (TimeDelta::from_millis(100), Day::Monday, 100),
            (TimeDelta::from_days(7), Day::Monday, 0),
            (TimeDelta::from_days(8), Day::Tuesday, 0),
            (TimeDelta::from_days(16), Day::Wednesday, 0),
            (
                TimeDelta::from_days(16) + TimeDelta::from_millis(100),
                Day::Wednesday,
                100,
            ),
            // Negative values.
            (-TimeDelta::from_days(1), Day::Sunday, 0),
            (-TimeDelta::from_days(2), Day::Saturday, 0),
            (-TimeDelta::from_days(3), Day::Friday, 0),
            (-TimeDelta::from_days(7), Day::Monday, 0),
            (-TimeDelta::from_days(8), Day::Sunday, 0),
            (
                -TimeDelta::from_days(1) - TimeDelta::from_hours(1),
                Day::Saturday,
                23 * MILLISECONDS_IN_HOUR,
            ),
            (
                -TimeDelta::from_days(1) - TimeDelta::from_hours(23),
                Day::Saturday,
                MILLISECONDS_IN_HOUR,
            ),
            (
                -TimeDelta::from_days(6) - TimeDelta::from_hours(1),
                Day::Monday,
                23 * MILLISECONDS_IN_HOUR,
            ),
            (
                -TimeDelta::from_days(6) - TimeDelta::from_hours(23),
                Day::Monday,
                MILLISECONDS_IN_HOUR,
            ),
            (
                -TimeDelta::from_days(6) - TimeDelta::from_hours(24),
                Day::Monday,
                0,
            ),
        ];
        for (index, (delta, day, millis)) in cases.into_iter().enumerate() {
            let actual = WeeklyTimeChecked::from_time_delta(delta);
            let expected = WeeklyTimeChecked::new(day, millis);
            assert_eq!(actual, expected, "Failed test case #{index}");
        }
    }

    #[test]
    fn to_time_delta() {
        let w = WeeklyTimeChecked::new(Day::Tuesday, 3 * MILLISECONDS_IN_HOUR);
        assert_eq!(
            w.to_time_delta(),
            TimeDelta::from_days(1) + TimeDelta::from_hours(3)
        );
    }
}
