// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/weekly_time/weekly_time.{h,cc}`.
//!
//! [`WeeklyTime`] is a day of the week and a time of that day, in milliseconds.
//! Days are numbered 1 (Monday) to 7 (Sunday). The offset from GMT is optional:
//! without one, the time is taken in the system's local time zone.
//!
//! `WeeklyTime::GetLocalWeeklyTime` reads the system's local time zone in C++.
//! Here the caller gives the zone, as a [`LocalTimeZone`].

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::policy::proto::chrome_device_policy::{
    WeeklyTimeProto, WeeklyTimeProto_DayOfWeek,
};
use google_apis_common_s1::time_util::{explode, Exploded, LocalTimeZone};

/// `base::Days(7)` in milliseconds.
const MILLISECONDS_PER_WEEK: i64 = 7 * MILLISECONDS_PER_DAY;
/// `base::Time::kMillisecondsPerDay`.
const MILLISECONDS_PER_DAY: i64 = 86_400_000;

/// `WeeklyTime::kDayOfWeek`: the key of the day in a dictionary.
pub const DAY_OF_WEEK_KEY: &str = "day_of_week";
/// `WeeklyTime::kTime`: the key of the time in a dictionary.
pub const TIME_KEY: &str = "time";
/// `WeeklyTime::kTimezoneOffset`: the key of the offset in a dictionary.
pub const TIMEZONE_OFFSET_KEY: &str = "timezone_offset";
/// `WeeklyTime::kWeekDays`: the names of the days, with the unspecified day
/// first.
pub const WEEK_DAYS: [&str; 8] = [
    "UNSPECIFIED",
    "MONDAY",
    "TUESDAY",
    "WEDNESDAY",
    "THURSDAY",
    "FRIDAY",
    "SATURDAY",
    "SUNDAY",
];

/// `WeeklyTime`: a day of the week and a time of that day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyTime {
    /// Number of weekday (1 = Monday, 2 = Tuesday, etc.).
    day_of_week: i32,
    /// Time of day in milliseconds from the beginning of the day.
    milliseconds: i32,
    /// Offset from GMT in milliseconds. `None` is the system's local time
    /// zone, and `Some(0)` is GMT.
    timezone_offset: Option<i32>,
}

/// `GetWeeklyTimeFromExploded`: the weekly time of an exploded time.
pub fn get_weekly_time_from_exploded(
    exploded: &Exploded,
    timezone_offset: Option<i32>,
) -> WeeklyTime {
    let day_of_week = if exploded.day_of_week == 0 {
        7
    } else {
        exploded.day_of_week
    };
    let milliseconds = i64::from(exploded.hour) * 3_600_000
        + i64::from(exploded.minute) * 60_000
        + i64::from(exploded.second) * 1000
        + i64::from(exploded.millisecond);
    // The C++ code converts the sum to `int`.
    WeeklyTime::new(day_of_week, milliseconds as i32, timezone_offset)
}

impl WeeklyTime {
    /// The constructor. The C++ DCHECKs are `debug_assert!`s here.
    pub fn new(day_of_week: i32, milliseconds: i32, timezone_offset: Option<i32>) -> Self {
        debug_assert!(day_of_week > 0);
        debug_assert!(day_of_week <= 7);
        debug_assert!(milliseconds >= 0);
        debug_assert!(i64::from(milliseconds) < MILLISECONDS_PER_DAY);
        Self {
            day_of_week,
            milliseconds,
            timezone_offset,
        }
    }

    /// `ToValue`: a dictionary with the day, the time and, when it is set, the
    /// offset.
    pub fn to_value(&self) -> Value {
        let mut dict = Dict::new();
        dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::Int(self.day_of_week));
        dict.insert(TIME_KEY.to_string(), Value::Int(self.milliseconds));
        if let Some(offset) = self.timezone_offset {
            dict.insert(TIMEZONE_OFFSET_KEY.to_string(), Value::Int(offset));
        }
        Value::Dict(dict)
    }

    /// `day_of_week()`.
    pub fn day_of_week(&self) -> i32 {
        self.day_of_week
    }

    /// `milliseconds()`.
    pub fn milliseconds(&self) -> i32 {
        self.milliseconds
    }

    /// `timezone_offset()`.
    pub fn timezone_offset(&self) -> Option<i32> {
        self.timezone_offset
    }

    /// `GetDurationTo`: the duration from this time to `other`, which is
    /// always after it in the week, as the week is cyclic.
    ///
    /// Both times must have the same kind of time zone: both have an offset,
    /// or neither has one.
    pub fn get_duration_to(&self, other: &WeeklyTime) -> TimeDelta {
        debug_assert_eq!(
            self.timezone_offset.is_some(),
            other.timezone_offset.is_some()
        );
        let other_converted = match self.timezone_offset {
            Some(offset) => other.convert_to_timezone(offset),
            None => *other,
        };
        let mut duration = i64::from(other_converted.day_of_week - self.day_of_week)
            * MILLISECONDS_PER_DAY
            + i64::from(other_converted.milliseconds)
            - i64::from(self.milliseconds);
        if duration < 0 {
            duration += MILLISECONDS_PER_WEEK;
        }
        TimeDelta::from_millis(duration)
    }

    /// `AddMilliseconds`: this time moved by `milliseconds`, which may be
    /// negative. The offset is kept.
    pub fn add_milliseconds(&self, milliseconds: i32) -> WeeklyTime {
        // The C++ code does the arithmetic in `int`. Here it is done in `i64`,
        // which gives the same values for every time of the week.
        let mut milliseconds = i64::from(milliseconds) % MILLISECONDS_PER_WEEK;
        // Make `milliseconds` positive for an easier evaluation.
        milliseconds += MILLISECONDS_PER_WEEK;
        let shifted_milliseconds = i64::from(self.milliseconds) + milliseconds;
        // Get milliseconds from the start of the day.
        let result_milliseconds = shifted_milliseconds % MILLISECONDS_PER_DAY;
        let day_offset = shifted_milliseconds / MILLISECONDS_PER_DAY;
        // The week is cyclic. The `- 1` and `+ 1` are because days are 1 to 7.
        let result_day_of_week = (i64::from(self.day_of_week) + day_offset - 1) % 7 + 1;
        // AddMilliseconds keeps the time zone.
        WeeklyTime::new(
            result_day_of_week as i32,
            result_milliseconds as i32,
            self.timezone_offset,
        )
    }

    /// `ConvertToTimezone`: the same moment in the time zone with `offset`.
    /// The time must have a time zone.
    ///
    /// # Panics
    ///
    /// Debug builds panic when this time has no time zone, as the C++ DCHECK
    /// does.
    pub fn convert_to_timezone(&self, timezone_offset: i32) -> WeeklyTime {
        debug_assert!(self.timezone_offset.is_some());
        let Some(current) = self.timezone_offset else {
            panic!("the weekly time has no time zone to convert from");
        };
        WeeklyTime::new(self.day_of_week, self.milliseconds, Some(timezone_offset))
            .add_milliseconds(timezone_offset - current)
    }

    /// `ExtractFromProto`: the weekly time of a policy proto. `None` when the
    /// day is absent or unspecified, the time is absent, or the time is out of
    /// the day.
    pub fn extract_from_proto(
        container: &WeeklyTimeProto,
        timezone_offset: Option<i32>,
    ) -> Option<WeeklyTime> {
        if !container.has_day_of_week()
            || container.day_of_week() == WeeklyTimeProto_DayOfWeek::DAY_OF_WEEK_UNSPECIFIED
        {
            return None;
        }
        if !container.has_time() {
            return None;
        }
        let time_of_day = container.time();
        if !(0..MILLISECONDS_PER_DAY as i32).contains(&time_of_day) {
            return None;
        }
        Some(WeeklyTime::new(
            container.day_of_week().0,
            time_of_day,
            timezone_offset,
        ))
    }

    /// `ExtractFromDict`: the weekly time of a dictionary with the day name and
    /// the time. `None` when the day is absent or not a day name, the time is
    /// absent or out of the day.
    pub fn extract_from_dict(dict: &Dict, timezone_offset: Option<i32>) -> Option<WeeklyTime> {
        let day_of_week = dict.get(DAY_OF_WEEK_KEY).and_then(Value::as_str)?;
        // `std::ranges::find(kWeekDays, ...) - begin()`: the index of the name.
        // A name that is not found gives 8, which is out of the days.
        let day_of_week_value = WEEK_DAYS
            .iter()
            .position(|name| *name == day_of_week)
            .unwrap_or(WEEK_DAYS.len()) as i32;
        if day_of_week_value <= 0 || day_of_week_value > 7 {
            return None;
        }
        let time_of_day = dict.get(TIME_KEY).and_then(Value::as_int)?;
        if !(0..MILLISECONDS_PER_DAY as i32).contains(&time_of_day) {
            return None;
        }
        Some(WeeklyTime::new(
            day_of_week_value,
            time_of_day,
            timezone_offset,
        ))
    }

    /// `GetGmtWeeklyTime`: the weekly time of `time` in GMT.
    pub fn get_gmt_weekly_time(time: Time) -> WeeklyTime {
        get_weekly_time_from_exploded(&explode(time, None), Some(0))
    }

    /// `GetLocalWeeklyTime`: the weekly time of `time` in the local time zone
    /// `zone`. The result has no offset.
    pub fn get_local_weekly_time(time: Time, zone: &dyn LocalTimeZone) -> WeeklyTime {
        get_weekly_time_from_exploded(&explode(time, Some(zone)), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::policy::proto::chrome_device_policy::WeeklyTimeProto_DayOfWeek as Day;
    use google_apis_common_s1::time_util::UtcLocalTimeZone;

    const MONDAY: i32 = 1;
    const TUESDAY: i32 = 2;
    const WEDNESDAY: i32 = 3;
    const THURSDAY: i32 = 4;
    const FRIDAY: i32 = 5;
    const SATURDAY: i32 = 6;
    const SUNDAY: i32 = 7;
    const MINUTES_IN_HOUR: i32 = 60;
    const MILLISECONDS_IN_HOUR: i32 = 3_600_000;
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 3_600_000;
    const WEEK: i64 = MILLISECONDS_PER_WEEK;

    /// The enum value of a day number, as the C++ `kWeekdays` table.
    fn proto_day(day: i32) -> Day {
        Day(day)
    }

    fn ms(minutes: i32) -> i32 {
        minutes * 60_000
    }

    fn millis(d: TimeDelta) -> i64 {
        d.in_millis()
    }

    /// `SingleWeeklyTimeTest` with each of its instantiations.
    fn single_cases() -> Vec<(i32, i32, Option<i32>)> {
        vec![
            (MONDAY, 0, None),
            (SUNDAY, 24 * MINUTES_IN_HOUR - 1, Some(0)),
            (WEDNESDAY, 15 * MINUTES_IN_HOUR + 30, Some(10)),
        ]
    }

    /// `Constructor` and `ToValue`.
    #[test]
    fn constructor_and_to_value() {
        for (day, minutes, offset) in single_cases() {
            let weekly_time = WeeklyTime::new(day, ms(minutes), offset);
            assert_eq!(weekly_time.day_of_week(), day);
            assert_eq!(weekly_time.milliseconds(), ms(minutes));
            assert_eq!(weekly_time.timezone_offset(), offset);

            let mut dict = Dict::new();
            dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::Int(day));
            dict.insert(TIME_KEY.to_string(), Value::Int(ms(minutes)));
            if let Some(offset) = offset {
                dict.insert(TIMEZONE_OFFSET_KEY.to_string(), Value::Int(offset));
            }
            assert_eq!(weekly_time.to_value(), Value::Dict(dict));
        }
    }

    /// `ExtractFromProto_InvalidDay`, `ExtractFromProto_InvalidTime` and
    /// `ExtractFromProto_Valid`.
    #[test]
    fn extract_from_proto() {
        for (day, minutes, offset) in single_cases() {
            let proto = WeeklyTimeProto {
                day_of_week: Some(proto_day(0)),
                time: Some(ms(minutes)),
                ..Default::default()
            };
            assert!(WeeklyTime::extract_from_proto(&proto, offset).is_none());

            let proto = WeeklyTimeProto {
                day_of_week: Some(proto_day(day)),
                time: Some(-1),
                ..Default::default()
            };
            assert!(WeeklyTime::extract_from_proto(&proto, offset).is_none());

            let proto = WeeklyTimeProto {
                day_of_week: Some(proto_day(day)),
                time: Some(ms(minutes)),
                ..Default::default()
            };
            let result = WeeklyTime::extract_from_proto(&proto, offset)
                .expect("a valid proto gives a weekly time");
            assert_eq!(result.day_of_week(), day);
            assert_eq!(result.milliseconds(), ms(minutes));
            assert_eq!(result.timezone_offset(), offset);
        }
    }

    /// `ExtractFromProto` with an absent day or time, and a time at the end of
    /// the day, which is out of it.
    #[test]
    fn extract_from_proto_absent_fields() {
        let no_day = WeeklyTimeProto {
            time: Some(0),
            ..Default::default()
        };
        assert!(WeeklyTime::extract_from_proto(&no_day, None).is_none());
        let no_time = WeeklyTimeProto {
            day_of_week: Some(proto_day(MONDAY)),
            ..Default::default()
        };
        assert!(WeeklyTime::extract_from_proto(&no_time, None).is_none());
        let end_of_day = WeeklyTimeProto {
            day_of_week: Some(proto_day(MONDAY)),
            time: Some(MILLISECONDS_IN_HOUR * 24),
            ..Default::default()
        };
        assert!(WeeklyTime::extract_from_proto(&end_of_day, None).is_none());
    }

    fn day_name(day: i32) -> &'static str {
        WEEK_DAYS[day as usize]
    }

    /// `ExtractFromDict_UnspecifiedDay`, `ExtractFromDict_InvalidDay`,
    /// `ExtractFromDict_InvalidTime` and `ExtractFromDict_Valid`.
    #[test]
    fn extract_from_dict() {
        for (day, minutes, offset) in single_cases() {
            let mut dict = Dict::new();
            dict.insert(TIME_KEY.to_string(), Value::Int(ms(minutes)));
            assert!(WeeklyTime::extract_from_dict(&dict, offset).is_none());

            let mut dict = Dict::new();
            dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::from(WEEK_DAYS[0]));
            dict.insert(TIME_KEY.to_string(), Value::Int(ms(minutes)));
            assert!(WeeklyTime::extract_from_dict(&dict, offset).is_none());
            dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::from(""));
            assert!(WeeklyTime::extract_from_dict(&dict, offset).is_none());

            let mut dict = Dict::new();
            dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::from(day_name(day)));
            dict.insert(TIME_KEY.to_string(), Value::Int(-1));
            assert!(WeeklyTime::extract_from_dict(&dict, offset).is_none());

            let mut dict = Dict::new();
            dict.insert(DAY_OF_WEEK_KEY.to_string(), Value::from(day_name(day)));
            dict.insert(TIME_KEY.to_string(), Value::Int(ms(minutes)));
            let result = WeeklyTime::extract_from_dict(&dict, offset)
                .expect("a valid dictionary gives a weekly time");
            assert_eq!(result.day_of_week(), day);
            assert_eq!(result.milliseconds(), ms(minutes));
            assert_eq!(result.timezone_offset(), offset);
        }
    }

    /// `GetDuration` with the cases of `TwoWeeklyTimesAndDurationTest`.
    #[test]
    fn get_duration_to() {
        let cases: Vec<(i32, i32, i32, i32, i64)> = vec![
            (WEDNESDAY, MINUTES_IN_HOUR, WEDNESDAY, MINUTES_IN_HOUR, 0),
            (MONDAY, 0, SUNDAY, 24 * MINUTES_IN_HOUR - 1, WEEK - MINUTE),
            (THURSDAY, 54, THURSDAY, MINUTES_IN_HOUR + 54, HOUR),
            (SUNDAY, 24 * MINUTES_IN_HOUR - 1, MONDAY, 0, MINUTE),
            (
                SATURDAY,
                15 * MINUTES_IN_HOUR + 30,
                FRIDAY,
                17 * MINUTES_IN_HOUR + 45,
                6 * 24 * HOUR + 2 * HOUR + 15 * MINUTE,
            ),
        ];
        for (day1, minutes1, day2, minutes2, expected) in cases {
            let weekly_time1 = WeeklyTime::new(day1, ms(minutes1), Some(0));
            let weekly_time2 = WeeklyTime::new(day2, ms(minutes2), Some(0));
            assert_eq!(
                millis(weekly_time1.get_duration_to(&weekly_time2)),
                expected
            );
        }
    }

    /// `ConvertToTimezone` through `GetDuration`, with the cases of
    /// `TwoWeeklyTimesAndDurationInDifferentTimezonesTest`.
    #[test]
    fn get_duration_to_in_different_timezones() {
        type Case = (i32, i32, Option<i32>, i32, i32, Option<i32>, i64);
        let cases: Vec<Case> = vec![
            (
                MONDAY,
                MINUTES_IN_HOUR,
                Some(MILLISECONDS_IN_HOUR),
                MONDAY,
                MINUTES_IN_HOUR,
                Some(5 * MILLISECONDS_IN_HOUR),
                WEEK - 4 * HOUR,
            ),
            (
                MONDAY,
                MINUTES_IN_HOUR,
                Some(5 * MILLISECONDS_IN_HOUR),
                MONDAY,
                MINUTES_IN_HOUR,
                Some(4 * MILLISECONDS_IN_HOUR),
                HOUR,
            ),
            (
                MONDAY,
                10 * MINUTES_IN_HOUR,
                None,
                TUESDAY,
                5 * MINUTES_IN_HOUR,
                None,
                19 * HOUR,
            ),
        ];
        for (day1, minutes1, offset1, day2, minutes2, offset2, expected) in cases {
            let weekly_time1 = WeeklyTime::new(day1, ms(minutes1), offset1);
            let weekly_time2 = WeeklyTime::new(day2, ms(minutes2), offset2);
            assert_eq!(
                millis(weekly_time1.get_duration_to(&weekly_time2)),
                expected
            );
        }
    }

    /// `AddMilliseconds` with the cases of `TwoWeeklyTimesAndOffsetTest`. The
    /// offset of the time is 10 in every case.
    #[test]
    fn add_milliseconds() {
        type Case = (i32, i32, i32, i32, i32);
        let cases: Vec<Case> = vec![
            (
                TUESDAY,
                15 * MINUTES_IN_HOUR + 30,
                0,
                TUESDAY,
                15 * MINUTES_IN_HOUR + 30,
            ),
            (
                WEDNESDAY,
                15 * MINUTES_IN_HOUR + 30,
                -13 * MINUTES_IN_HOUR,
                WEDNESDAY,
                2 * MINUTES_IN_HOUR + 30,
            ),
            (
                MONDAY,
                9 * MINUTES_IN_HOUR + 30,
                -13 * MINUTES_IN_HOUR,
                SUNDAY,
                20 * MINUTES_IN_HOUR + 30,
            ),
            (
                TUESDAY,
                10 * MINUTES_IN_HOUR + 30,
                13 * MINUTES_IN_HOUR,
                TUESDAY,
                23 * MINUTES_IN_HOUR + 30,
            ),
            (
                SUNDAY,
                21 * MINUTES_IN_HOUR + 30,
                13 * MINUTES_IN_HOUR,
                MONDAY,
                10 * MINUTES_IN_HOUR + 30,
            ),
            (
                WEDNESDAY,
                10 * MINUTES_IN_HOUR + 47,
                5 * MINUTES_IN_HOUR + 30,
                WEDNESDAY,
                16 * MINUTES_IN_HOUR + 17,
            ),
            (
                MONDAY,
                10 * MINUTES_IN_HOUR + 47,
                6 * MINUTES_IN_HOUR + 15,
                MONDAY,
                17 * MINUTES_IN_HOUR + 2,
            ),
            (
                THURSDAY,
                22 * MINUTES_IN_HOUR + 24,
                -7 * MINUTES_IN_HOUR,
                THURSDAY,
                15 * MINUTES_IN_HOUR + 24,
            ),
        ];
        for (day, minutes, offset_minutes, expected_day, expected_minutes) in cases {
            let weekly_time = WeeklyTime::new(day, ms(minutes), Some(10));
            let result = weekly_time.add_milliseconds(ms(offset_minutes));
            assert_eq!(result.day_of_week(), expected_day);
            assert_eq!(result.milliseconds(), ms(expected_minutes));
            assert_eq!(result.timezone_offset(), weekly_time.timezone_offset());
        }
    }

    /// `ConvertToTimezone` with the cases of `WeeklyTimeTimezoneConversionTest`.
    #[test]
    fn convert_to_timezone() {
        type Case = (i32, i32, i32, i32, i32, i32);
        let cases: Vec<Case> = vec![
            (
                MONDAY,
                10 * MINUTES_IN_HOUR,
                2 * MILLISECONDS_IN_HOUR,
                MONDAY,
                15 * MINUTES_IN_HOUR,
                7 * MILLISECONDS_IN_HOUR,
            ),
            (
                MONDAY,
                10 * MINUTES_IN_HOUR,
                4 * MILLISECONDS_IN_HOUR,
                MONDAY,
                6 * MINUTES_IN_HOUR,
                0,
            ),
            (
                MONDAY,
                10 * MINUTES_IN_HOUR,
                4 * MILLISECONDS_IN_HOUR,
                MONDAY,
                10 * MINUTES_IN_HOUR,
                4 * MILLISECONDS_IN_HOUR,
            ),
            (
                MONDAY,
                15 * MINUTES_IN_HOUR,
                2 * MILLISECONDS_IN_HOUR,
                MONDAY,
                9 * MINUTES_IN_HOUR,
                -4 * MILLISECONDS_IN_HOUR,
            ),
        ];
        for (day, minutes, offset, result_day, result_minutes, result_offset) in cases {
            let weekly_time = WeeklyTime::new(day, ms(minutes), Some(offset));
            let result = weekly_time.convert_to_timezone(result_offset);
            assert_eq!(result.day_of_week(), result_day);
            assert_eq!(result.milliseconds(), ms(result_minutes));
            assert_eq!(result.timezone_offset(), Some(result_offset));
        }
    }

    /// `CorrectFromExploded`: the GMT weekly time of a time is the weekly time
    /// of its exploded fields. C++ uses `Time::Now()`; fixed times are used
    /// here.
    #[test]
    fn correct_from_exploded() {
        for seconds in [0_i64, 1_700_000_000, 1_234_567_890, 951_782_400] {
            let time = Time::from_time_t(seconds);
            let exploded = explode(time, None);
            assert_eq!(
                WeeklyTime::get_gmt_weekly_time(time),
                get_weekly_time_from_exploded(&exploded, Some(0))
            );
        }
    }

    /// The local weekly time of a time in the UTC zone has no offset.
    #[test]
    fn local_weekly_time_has_no_offset() {
        let zone = UtcLocalTimeZone;
        let time = Time::from_time_t(1_700_000_000);
        let local = WeeklyTime::get_local_weekly_time(time, &zone);
        assert_eq!(local.timezone_offset(), None);
        assert_eq!(
            local,
            get_weekly_time_from_exploded(&explode(time, Some(&zone)), None)
        );
    }
}
