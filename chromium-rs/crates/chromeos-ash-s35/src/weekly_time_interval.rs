// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/weekly_time/weekly_time_interval.h`
//! and `weekly_time_interval.cc`.
//!
//! [`WeeklyTimeInterval`] is a half-open interval of the week, from a start to
//! an end. The week is cyclic, so the end may be before the start.

use chromeos_ash_s30::weekly_time::WeeklyTime;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::policy::proto::chrome_device_policy::WeeklyTimeIntervalProto;

/// `WeeklyTimeInterval`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyTimeInterval {
    start: WeeklyTime,
    end: WeeklyTime,
}

impl WeeklyTimeInterval {
    /// `kStart`: the key of the start in the dictionary form.
    pub const START_KEY: &'static str = "start";
    /// `kEnd`: the key of the end in the dictionary form.
    pub const END_KEY: &'static str = "end";

    /// `IntervalsOverlap`: whether two intervals have any time in common.
    /// Intervals are half-open, so the start is included and the end is not.
    pub fn intervals_overlap(interval_a: &Self, interval_b: &Self) -> bool {
        interval_a.contains(&interval_b.start()) || interval_b.contains(&interval_a.start())
    }

    /// `ExtractFromProto`: the interval of a proto, or `None` when the proto is
    /// not a valid interval.
    pub fn extract_from_proto(
        container: &WeeklyTimeIntervalProto,
        timezone_offset: Option<i32>,
    ) -> Option<Self> {
        if !container.has_start() || !container.has_end() {
            // The C++ logs with LOG(WARNING).
            return None;
        }
        let start = WeeklyTime::extract_from_proto(container.start(), timezone_offset);
        let end = WeeklyTime::extract_from_proto(container.end(), timezone_offset);
        let (Some(start), Some(end)) = (start, end) else {
            // The C++ logs with LOG(WARNING).
            return None;
        };
        if start.get_duration_to(&end) <= TimeDelta::ZERO {
            // The C++ logs with LOG(WARNING).
            return None;
        }
        Some(Self::new(start, end))
    }

    /// `ExtractFromDict`: the interval of a dictionary with the keys `start` and
    /// `end`, or `None` when it is not a valid interval.
    ///
    /// A value of `start` or `end` that is not a dictionary gives `None`.
    pub fn extract_from_dict(dict: &Dict, timezone_offset: Option<i32>) -> Option<Self> {
        let Some(start_value) = dict.get(Self::START_KEY) else {
            // The C++ logs with LOG(WARNING).
            return None;
        };
        let Some(end_value) = dict.get(Self::END_KEY) else {
            // The C++ logs with LOG(WARNING).
            return None;
        };
        let start =
            dict_of(start_value).and_then(|d| WeeklyTime::extract_from_dict(d, timezone_offset));
        let end =
            dict_of(end_value).and_then(|d| WeeklyTime::extract_from_dict(d, timezone_offset));
        let (Some(start), Some(end)) = (start, end) else {
            // The C++ logs with LOG(WARNING).
            return None;
        };
        if start.get_duration_to(&end) <= TimeDelta::ZERO {
            // The C++ logs with LOG(WARNING).
            return None;
        }
        Some(Self::new(start, end))
    }

    /// The constructor of the C++ class. `start` must be before `end`, in the
    /// same time zone.
    pub fn new(start: WeeklyTime, end: WeeklyTime) -> Self {
        debug_assert!(start.get_duration_to(&end) > TimeDelta::ZERO);
        debug_assert!(start.timezone_offset() == end.timezone_offset());
        Self { start, end }
    }

    /// The start of the interval.
    pub fn start(&self) -> WeeklyTime {
        self.start
    }

    /// The end of the interval.
    pub fn end(&self) -> WeeklyTime {
        self.end
    }

    /// `ToValue`: the dictionary form, `{start: WeeklyTime, end: WeeklyTime}`.
    pub fn to_value(&self) -> Value {
        let mut interval = Dict::new();
        interval.insert(Self::START_KEY.to_string(), self.start.to_value());
        interval.insert(Self::END_KEY.to_string(), self.end.to_value());
        Value::Dict(interval)
    }

    /// `Contains`: whether `w` is in `[start, end)`. `w` must be in the same
    /// kind of time zone as the interval.
    pub fn contains(&self, w: &WeeklyTime) -> bool {
        // The C++ DCHECKs that both have a time zone offset, or neither has one.
        debug_assert_eq!(
            self.start.timezone_offset().is_some(),
            w.timezone_offset().is_some()
        );
        if w.get_duration_to(&self.end) == TimeDelta::ZERO {
            return false;
        }
        let interval_duration = self.start.get_duration_to(&self.end);
        self.start.get_duration_to(w) + w.get_duration_to(&self.end) == interval_duration
    }
}

/// The dictionary of a value, or `None` when the value is not a dictionary.
fn dict_of(value: &Value) -> Option<&Dict> {
    match value {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s30::weekly_time::{DAY_OF_WEEK_KEY, TIME_KEY, WEEK_DAYS};
    use chromium_proto::components::policy::proto::chrome_device_policy::{
        WeeklyTimeIntervalProto, WeeklyTimeProto, WeeklyTimeProto_DayOfWeek as Day,
    };

    const MONDAY: i32 = 1;
    const TUESDAY: i32 = 2;
    const WEDNESDAY: i32 = 3;
    const THURSDAY: i32 = 4;
    const FRIDAY: i32 = 5;
    const SATURDAY: i32 = 6;
    const SUNDAY: i32 = 7;
    const MINUTES_IN_HOUR: i32 = 60;
    /// `kMinute.InMilliseconds()`.
    const MINUTE_MS: i32 = 60_000;

    /// `kWeekdays`: the proto days, with the unspecified day first.
    const PROTO_WEEKDAYS: [Day; 8] = [
        Day::DAY_OF_WEEK_UNSPECIFIED,
        Day::MONDAY,
        Day::TUESDAY,
        Day::WEDNESDAY,
        Day::THURSDAY,
        Day::FRIDAY,
        Day::SATURDAY,
        Day::SUNDAY,
    ];

    /// The parameters of `SingleWeeklyTimeIntervalTest`:
    /// (start day, start time, end day, end time).
    const SINGLE_CASES: [(i32, i32, i32, i32); 3] = [
        (WEDNESDAY, MINUTES_IN_HOUR, WEDNESDAY, MINUTES_IN_HOUR + 1),
        (MONDAY, 0, SUNDAY, 24 * MINUTES_IN_HOUR - 1),
        (
            TUESDAY,
            10 * MINUTES_IN_HOUR,
            FRIDAY,
            14 * MINUTES_IN_HOUR + 15,
        ),
    ];

    /// The `ToValue` and `Contains` cases use the parameters as given.
    fn weekly_time_proto(day: i32, time: i32) -> WeeklyTimeProto {
        WeeklyTimeProto {
            day_of_week: Some(PROTO_WEEKDAYS[day as usize]),
            time: Some(time),
            ..Default::default()
        }
    }

    fn dict_with(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect()
    }

    /// A `WeeklyTime` dictionary: `{day_of_week: name, time: time}`.
    fn weekly_time_dict(day: i32, time: i32) -> Value {
        Value::Dict(dict_with(&[
            (
                DAY_OF_WEEK_KEY,
                Value::String(WEEK_DAYS[day as usize].to_string()),
            ),
            (TIME_KEY, Value::Int(time)),
        ]))
    }

    fn weekly_time_dict_with_day_name(name: &str, time: i32) -> Value {
        Value::Dict(dict_with(&[
            (DAY_OF_WEEK_KEY, Value::String(name.to_string())),
            (TIME_KEY, Value::Int(time)),
        ]))
    }

    fn interval_dict(start: Value, end: Value) -> Dict {
        dict_with(&[
            (WeeklyTimeInterval::START_KEY, start),
            (WeeklyTimeInterval::END_KEY, end),
        ])
    }

    fn proto_with(
        start: Option<WeeklyTimeProto>,
        end: Option<WeeklyTimeProto>,
    ) -> WeeklyTimeIntervalProto {
        WeeklyTimeIntervalProto {
            start,
            end,
            ..Default::default()
        }
    }

    #[test]
    fn constructor() {
        for (start_day, start_time, end_day, end_time) in SINGLE_CASES {
            let start = WeeklyTime::new(start_day, start_time * MINUTE_MS, Some(0));
            let end = WeeklyTime::new(end_day, end_time * MINUTE_MS, Some(0));
            let interval = WeeklyTimeInterval::new(start, end);
            assert_eq!(interval.start().day_of_week(), start_day);
            assert_eq!(interval.start().milliseconds(), start_time * MINUTE_MS);
            assert_eq!(interval.end().day_of_week(), end_day);
            assert_eq!(interval.end().milliseconds(), end_time * MINUTE_MS);
            assert_eq!(
                interval.start().timezone_offset(),
                interval.end().timezone_offset()
            );
            assert_eq!(interval.start().timezone_offset(), Some(0));
        }
    }

    #[test]
    fn to_value() {
        for (start_day, start_time, end_day, end_time) in SINGLE_CASES {
            let start = WeeklyTime::new(start_day, start_time, Some(0));
            let end = WeeklyTime::new(end_day, end_time, Some(0));
            let interval = WeeklyTimeInterval::new(start, end);
            let expected = Value::Dict(interval_dict(start.to_value(), end.to_value()));
            assert_eq!(interval.to_value(), expected);
        }
    }

    #[test]
    fn extract_from_proto_empty() {
        let result =
            WeeklyTimeInterval::extract_from_proto(&WeeklyTimeIntervalProto::default(), Some(0));
        assert!(result.is_none());
    }

    #[test]
    fn extract_from_proto_no_end() {
        for (start_day, start_time, _, _) in SINGLE_CASES {
            let proto = proto_with(
                Some(WeeklyTimeProto {
                    day_of_week: Some(PROTO_WEEKDAYS[start_day as usize]),
                    time: Some(start_time),
                    ..Default::default()
                }),
                None,
            );
            assert!(WeeklyTimeInterval::extract_from_proto(&proto, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_proto_no_start() {
        for (_, _, end_day, end_time) in SINGLE_CASES {
            let proto = proto_with(None, Some(weekly_time_proto(end_day, end_time)));
            assert!(WeeklyTimeInterval::extract_from_proto(&proto, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_proto_invalid_start() {
        for (_, start_time, end_day, end_time) in SINGLE_CASES {
            let proto = proto_with(
                Some(WeeklyTimeProto {
                    day_of_week: Some(PROTO_WEEKDAYS[0]),
                    time: Some(start_time),
                    ..Default::default()
                }),
                Some(weekly_time_proto(end_day, end_time)),
            );
            assert!(WeeklyTimeInterval::extract_from_proto(&proto, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_proto_invalid_end() {
        for (start_day, start_time, _, end_time) in SINGLE_CASES {
            let proto = proto_with(
                Some(weekly_time_proto(start_day, start_time)),
                Some(WeeklyTimeProto {
                    day_of_week: Some(PROTO_WEEKDAYS[0]),
                    time: Some(end_time),
                    ..Default::default()
                }),
            );
            assert!(WeeklyTimeInterval::extract_from_proto(&proto, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_proto_invalid_start_equals_end() {
        for (start_day, start_time, _, _) in SINGLE_CASES {
            let proto = proto_with(
                Some(weekly_time_proto(start_day, start_time)),
                Some(weekly_time_proto(start_day, start_time)),
            );
            assert!(WeeklyTimeInterval::extract_from_proto(&proto, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_proto_valid() {
        for (start_day, start_time, end_day, end_time) in SINGLE_CASES {
            let proto = proto_with(
                Some(weekly_time_proto(start_day, start_time)),
                Some(weekly_time_proto(end_day, end_time)),
            );
            let result = WeeklyTimeInterval::extract_from_proto(&proto, Some(0));
            let Some(result) = result else {
                panic!("a valid proto must give an interval");
            };
            assert_eq!(result.start().day_of_week(), start_day);
            assert_eq!(result.start().milliseconds(), start_time);
            assert_eq!(result.end().day_of_week(), end_day);
            assert_eq!(result.end().milliseconds(), end_time);
            assert_eq!(result.start().timezone_offset(), Some(0));
        }
    }

    #[test]
    fn extract_from_dict_empty() {
        assert!(WeeklyTimeInterval::extract_from_dict(&Dict::new(), Some(0)).is_none());
    }

    #[test]
    fn extract_from_dict_no_end() {
        for (start_day, start_time, _, _) in SINGLE_CASES {
            let dict = dict_with(&[(
                WeeklyTimeInterval::START_KEY,
                weekly_time_dict(start_day, start_time),
            )]);
            assert!(WeeklyTimeInterval::extract_from_dict(&dict, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_dict_no_start() {
        for (_, _, end_day, end_time) in SINGLE_CASES {
            let dict = dict_with(&[(
                WeeklyTimeInterval::END_KEY,
                weekly_time_dict(end_day, end_time),
            )]);
            assert!(WeeklyTimeInterval::extract_from_dict(&dict, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_dict_invalid_start() {
        for (_, start_time, end_day, end_time) in SINGLE_CASES {
            let dict = interval_dict(
                weekly_time_dict_with_day_name(WEEK_DAYS[0], start_time),
                weekly_time_dict(end_day, end_time),
            );
            assert!(WeeklyTimeInterval::extract_from_dict(&dict, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_dict_invalid_end() {
        for (start_day, start_time, _, end_time) in SINGLE_CASES {
            let dict = interval_dict(
                weekly_time_dict(start_day, start_time),
                weekly_time_dict_with_day_name(WEEK_DAYS[0], end_time),
            );
            assert!(WeeklyTimeInterval::extract_from_dict(&dict, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_dict_invalid_start_equals_end() {
        for (start_day, start_time, _, _) in SINGLE_CASES {
            let dict = interval_dict(
                weekly_time_dict(start_day, start_time),
                weekly_time_dict(start_day, start_time),
            );
            assert!(WeeklyTimeInterval::extract_from_dict(&dict, Some(0)).is_none());
        }
    }

    #[test]
    fn extract_from_dict_valid() {
        for (start_day, start_time, end_day, end_time) in SINGLE_CASES {
            let dict = interval_dict(
                weekly_time_dict(start_day, start_time),
                weekly_time_dict(end_day, end_time),
            );
            let result = WeeklyTimeInterval::extract_from_dict(&dict, Some(0));
            let Some(result) = result else {
                panic!("a valid dictionary must give an interval");
            };
            assert_eq!(result.start().day_of_week(), start_day);
            assert_eq!(result.start().milliseconds(), start_time);
            assert_eq!(result.end().day_of_week(), end_day);
            assert_eq!(result.end().milliseconds(), end_time);
            assert_eq!(result.start().timezone_offset(), Some(0));
        }
    }

    /// A `(day, minutes)` pair of a weekly time in a test.
    type DayMinutes = (i32, i32);

    /// The parameters of `WeeklyTimeIntervalAndWeeklyTimeTest`: the interval
    /// start (day, minutes), the interval end (day, minutes), the time to
    /// check (day, minutes) and whether it is contained.
    const CONTAINS_CASES: [(DayMinutes, DayMinutes, DayMinutes, bool); 9] = [
        (
            (MONDAY, 0),
            (SUNDAY, 24 * MINUTES_IN_HOUR - 1),
            (WEDNESDAY, 10 * MINUTES_IN_HOUR),
            true,
        ),
        (
            (SUNDAY, 24 * MINUTES_IN_HOUR - 1),
            (MONDAY, 0),
            (WEDNESDAY, 10 * MINUTES_IN_HOUR),
            false,
        ),
        (
            (MONDAY, 0),
            (MONDAY, 1),
            (TUESDAY, 9 * MINUTES_IN_HOUR),
            false,
        ),
        ((MONDAY, 0), (MONDAY, 1), (MONDAY, 1), false),
        ((MONDAY, 0), (MONDAY, 1), (MONDAY, 0), true),
        (
            (TUESDAY, 10 * MINUTES_IN_HOUR + 30),
            (FRIDAY, 14 * MINUTES_IN_HOUR + 45),
            (TUESDAY, 10 * MINUTES_IN_HOUR + 30),
            true,
        ),
        (
            (TUESDAY, 10 * MINUTES_IN_HOUR + 30),
            (FRIDAY, 14 * MINUTES_IN_HOUR + 45),
            (FRIDAY, 14 * MINUTES_IN_HOUR + 45),
            false,
        ),
        (
            (FRIDAY, 17 * MINUTES_IN_HOUR + 60),
            (MONDAY, 9 * MINUTES_IN_HOUR),
            (SUNDAY, 14 * MINUTES_IN_HOUR),
            true,
        ),
        (
            (MONDAY, 9 * MINUTES_IN_HOUR),
            (FRIDAY, 17 * MINUTES_IN_HOUR),
            (SUNDAY, 14 * MINUTES_IN_HOUR),
            false,
        ),
    ];

    #[test]
    fn interval_contains_weekly_time() {
        for (start, end, current, expected) in CONTAINS_CASES {
            let interval = WeeklyTimeInterval::new(
                WeeklyTime::new(start.0, start.1 * MINUTE_MS, Some(0)),
                WeeklyTime::new(end.0, end.1 * MINUTE_MS, Some(0)),
            );
            let weekly_time = WeeklyTime::new(current.0, current.1 * MINUTE_MS, Some(0));
            assert_eq!(interval.contains(&weekly_time), expected);
        }
    }

    #[test]
    fn no_overlap() {
        let hours = |h: i32| h * 3_600_000;
        let interval_a = WeeklyTimeInterval::new(
            WeeklyTime::new(MONDAY, hours(18), None),
            WeeklyTime::new(TUESDAY, hours(8), None),
        );
        let interval_b = WeeklyTimeInterval::new(
            WeeklyTime::new(FRIDAY, hours(8), None),
            WeeklyTime::new(SATURDAY, hours(8), None),
        );
        let interval_c = WeeklyTimeInterval::new(
            WeeklyTime::new(TUESDAY, hours(8), None),
            WeeklyTime::new(WEDNESDAY, hours(14), None),
        );
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_a,
            &interval_b
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_b,
            &interval_a
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_a,
            &interval_c
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_c,
            &interval_a
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_b,
            &interval_c
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_c,
            &interval_b
        ));
    }

    #[test]
    fn overlap() {
        let hours = |h: i32| h * 3_600_000;
        let interval_a = WeeklyTimeInterval::new(
            WeeklyTime::new(MONDAY, hours(18), None),
            WeeklyTime::new(THURSDAY, hours(18), None),
        );
        let interval_b = WeeklyTimeInterval::new(
            WeeklyTime::new(THURSDAY, hours(6), None),
            WeeklyTime::new(FRIDAY, hours(13), None),
        );
        let interval_c = WeeklyTimeInterval::new(
            WeeklyTime::new(TUESDAY, hours(8), None),
            WeeklyTime::new(WEDNESDAY, hours(14), None),
        );
        assert!(WeeklyTimeInterval::intervals_overlap(
            &interval_a,
            &interval_a
        ));
        assert!(WeeklyTimeInterval::intervals_overlap(
            &interval_a,
            &interval_b
        ));
        assert!(WeeklyTimeInterval::intervals_overlap(
            &interval_b,
            &interval_a
        ));
        assert!(WeeklyTimeInterval::intervals_overlap(
            &interval_a,
            &interval_c
        ));
        assert!(WeeklyTimeInterval::intervals_overlap(
            &interval_c,
            &interval_a
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_b,
            &interval_c
        ));
        assert!(!WeeklyTimeInterval::intervals_overlap(
            &interval_c,
            &interval_b
        ));
    }
}
