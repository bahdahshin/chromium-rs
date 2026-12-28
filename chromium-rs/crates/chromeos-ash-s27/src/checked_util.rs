// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/weekly_time/checked_util.cc`.

use chromeos_ash_s12::time_utils::{explode_utc, from_utc_exploded};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::List;

use crate::local_time::{has_valid_values, LocalTimeZone};
use crate::weekly_time_checked::WeeklyTimeChecked;
use crate::weekly_time_interval_checked::WeeklyTimeIntervalChecked;

/// `UTCToLocal()`: the local time of `utc`, as a `Time` whose UTC fields are the
/// local fields. `None` if the fields are invalid.
fn utc_to_local(zone: &dyn LocalTimeZone, utc: Time) -> Option<Time> {
    let local_fields = zone.local_explode(utc);
    if !has_valid_values(&local_fields) {
        return None;
    }
    from_utc_exploded(&local_fields)
}

/// `LocalToUTC()`: the UTC time whose local fields are the UTC fields of `local`.
/// `None` if the fields are invalid or do not exist in the local zone.
fn local_to_utc(zone: &dyn LocalTimeZone, local: Time) -> Option<Time> {
    let fields = explode_utc(local);
    if !has_valid_values(&fields) {
        return None;
    }
    zone.time_from_local_exploded(&fields)
}

/// Extracts a list of intervals from a list with the format of
/// `chromeos::prefs::kDeviceRestrictionSchedule`. Returns `None` on error.
///
/// The C++ calls `GetDict()` on each value after it checked `is_dict()`, so
/// the same values are accepted here.
pub fn extract_intervals_from_list(list: &List) -> Option<Vec<WeeklyTimeIntervalChecked>> {
    let mut intervals = Vec::new();

    for interval_value in list {
        let interval_dict = interval_value.as_dict()?;
        let interval = WeeklyTimeIntervalChecked::from_dict(interval_dict)?;
        intervals.push(interval);
    }

    Some(intervals)
}

/// Whether any of `intervals` contains `time`.
pub fn intervals_contain_time(
    intervals: &[WeeklyTimeIntervalChecked],
    time: &WeeklyTimeChecked,
) -> bool {
    intervals.iter().any(|interval| interval.contains(time))
}

/// The weekly time of the first start or end of an interval after `time`, or
/// `None` if `intervals` is empty.
///
/// An event at exactly `time` is ignored, and the one after it is used.
pub fn get_next_event(
    intervals: &[WeeklyTimeIntervalChecked],
    time: &WeeklyTimeChecked,
) -> Option<WeeklyTimeChecked> {
    let mut next_event = None;
    // Sentinel value set to the maximum, which is one week.
    let mut min_duration = TimeDelta::from_days(7);
    for interval in intervals {
        for event in [interval.start(), interval.end()] {
            let duration = WeeklyTimeIntervalChecked::new(*time, event).duration();
            if duration < min_duration {
                min_duration = duration;
                next_event = Some(event);
            }
        }
    }
    next_event
}

/// The time from `time` until the first start or end of an interval, or `None`
/// if `intervals` is empty. The result is always positive.
pub fn get_duration_to_next_event(
    intervals: &[WeeklyTimeIntervalChecked],
    time: &WeeklyTimeChecked,
) -> Option<TimeDelta> {
    let next_event = get_next_event(intervals, time)?;
    Some(WeeklyTimeIntervalChecked::new(*time, next_event).duration())
}

/// Adds `offset` to `utc`, but does the calculation in local time:
/// `result = UTC(Local(utc) + offset)`. This handles changes of the clock.
///
/// If the local time cannot be computed, or the result does not exist in the
/// local time zone (for example 02:30 on the day the clock moves forward), the
/// calculation is done in UTC instead.
pub fn add_offset_in_local_time(zone: &dyn LocalTimeZone, utc: Time, offset: TimeDelta) -> Time {
    let Some(local) = utc_to_local(zone, utc) else {
        return utc + offset;
    };

    let local_with_offset = local + offset;

    let Some(utc_with_offset) = local_to_utc(zone, local_with_offset) else {
        return utc + offset;
    };

    utc_with_offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weekly_time_checked::Day;
    use crate::weekly_time_test_support::{build_intervals, build_list, time_from_string, Berlin};

    const INTERVALS_JSON: &str = r#"[
  {
    "start": {
        "day_of_week": "WEDNESDAY",
        "milliseconds_since_midnight": 43200000
    },
    "end": {
        "day_of_week": "WEDNESDAY",
        "milliseconds_since_midnight": 75600000
    }
  },
  {
    "start": {
        "day_of_week": "FRIDAY",
        "milliseconds_since_midnight": 64800000
    },
    "end": {
        "day_of_week": "MONDAY",
        "milliseconds_since_midnight": 21600000
    }
  }
]"#;

    fn day_time(day: Day, millis: i32) -> WeeklyTimeChecked {
        WeeklyTimeChecked::new(day, millis)
    }

    #[test]
    fn extract_intervals_from_list() {
        let list = build_list(INTERVALS_JSON);
        let result = super::extract_intervals_from_list(&list).expect("valid");
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn extract_intervals_from_list_not_a_dict() {
        let list = build_list("[123]");
        assert_eq!(super::extract_intervals_from_list(&list), None);
    }

    #[test]
    fn extract_intervals_from_list_invalid_interval() {
        let list = build_list(
            r#"[
    {
      "foobarbaz": {
          "day_of_week": "WEDNESDAY",
          "milliseconds_since_midnight": 43200000
      },
      "end": {
          "day_of_week": "WEDNESDAY",
          "milliseconds_since_midnight": 75600000
      }
    }
  ]"#,
        );
        assert_eq!(super::extract_intervals_from_list(&list), None);
    }

    #[test]
    fn test_intervals_contain_time() {
        let intervals = build_intervals(INTERVALS_JSON);
        // Saturday is fully included in the second interval.
        assert!(intervals_contain_time(
            &intervals,
            &day_time(Day::Saturday, 1234)
        ));
        // Tuesday is not even partially included in any of the intervals.
        assert!(!intervals_contain_time(
            &intervals,
            &day_time(Day::Tuesday, 1234)
        ));
        assert!(!intervals_contain_time(&[], &day_time(Day::Monday, 1234)));
    }

    #[test]
    fn test_get_next_event() {
        let cases = [
            // One day before the start of the first interval.
            (
                Day::Tuesday,
                43_200_000,
                day_time(Day::Wednesday, 43_200_000),
            ),
            // Start of the first interval.
            (
                Day::Wednesday,
                43_200_000,
                day_time(Day::Wednesday, 75_600_000),
            ),
            // Inside first interval.
            (
                Day::Wednesday,
                57_600_000,
                day_time(Day::Wednesday, 75_600_000),
            ),
            // End of first interval.
            (
                Day::Wednesday,
                75_600_000,
                day_time(Day::Friday, 64_800_000),
            ),
            // One hour before the second interval.
            (Day::Friday, 61_200_000, day_time(Day::Friday, 64_800_000)),
        ];
        let intervals = build_intervals(INTERVALS_JSON);
        for (day, millis, expected) in cases {
            let next = super::get_next_event(&intervals, &day_time(day, millis));
            assert_eq!(next, Some(expected), "day {day:?}, millis {millis}");
        }
    }

    #[test]
    fn get_next_event_empty() {
        assert_eq!(
            super::get_next_event(&[], &day_time(Day::Monday, 1234)),
            None
        );
    }

    #[test]
    fn test_get_duration_to_next_event() {
        let intervals = build_intervals(INTERVALS_JSON);
        let cases = [
            // One day before the start of the first interval.
            (Day::Tuesday, 43_200_000, TimeDelta::from_days(1)),
            // Start of the first interval: until the end of the first interval.
            (Day::Wednesday, 43_200_000, TimeDelta::from_hours(9)),
            // Inside first interval.
            (Day::Wednesday, 57_600_000, TimeDelta::from_hours(5)),
            // End of first interval.
            (
                Day::Wednesday,
                75_600_000,
                TimeDelta::from_days(2) - TimeDelta::from_hours(3),
            ),
            // One hour before the second interval.
            (Day::Friday, 61_200_000, TimeDelta::from_hours(1)),
        ];
        for (index, (day, millis, expected)) in cases.into_iter().enumerate() {
            let duration = super::get_duration_to_next_event(&intervals, &day_time(day, millis));
            assert_eq!(duration, Some(expected), "Failed test case #{index}");
        }
    }

    #[test]
    fn get_duration_to_next_event_empty() {
        assert_eq!(
            super::get_duration_to_next_event(&[], &day_time(Day::Monday, 1234)),
            None
        );
    }

    #[test]
    fn test_add_offset_in_local_time() {
        // All times are in local time (Europe/Berlin).
        // DST starts on Sun, 31 Mar 2024 when the clock moves from 2:00 to 3:00.
        // DST ends   on Sun, 27 Oct 2024 when the clock moves from 3:00 to 2:00.
        let cases: &[(&str, TimeDelta, &str)] = &[
            // Positive offset.
            (
                "Fri 22 Mar 2024 19:00",
                TimeDelta::from_secs(1),
                "Fri 22 Mar 2024 19:00:01",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                TimeDelta::from_minutes(1),
                "Fri 22 Mar 2024 19:01",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                TimeDelta::from_hours(1),
                "Fri 22 Mar 2024 20:00",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                TimeDelta::from_days(1),
                "Sat 23 Mar 2024 19:00",
            ),
            // One year, crosses a double DST-boundary.
            (
                "Fri 22 Mar 2024 19:00",
                TimeDelta::from_days(365),
                "Sat 22 Mar 2025 19:00",
            ),
            // Negative offset.
            (
                "Fri 22 Mar 2024 19:00",
                -TimeDelta::from_secs(1),
                "Fri 22 Mar 2024 18:59:59",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                -TimeDelta::from_minutes(1),
                "Fri 22 Mar 2024 18:59",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                -TimeDelta::from_hours(1),
                "Fri 22 Mar 2024 18:00",
            ),
            (
                "Fri 22 Mar 2024 19:00",
                -TimeDelta::from_days(1),
                "Thu 21 Mar 2024 19:00",
            ),
            // One (leap) year, crosses a double DST-boundary.
            (
                "Fri 22 Mar 2024 19:00",
                -TimeDelta::from_days(366),
                "Wed 22 Mar 2023 19:00",
            ),
            // Positive offset crossing DST-boundary Winter -> Summer (2:00 -> 3:00).
            (
                "Sun 31 Mar 2024 1:00",
                TimeDelta::from_hours(2),
                "Sun 31 Mar 2024 3:00",
            ),
            (
                "Sun 31 Mar 2024 0:00",
                TimeDelta::from_hours(4),
                "Sun 31 Mar 2024 4:00",
            ),
            // Normal result time does not exist in local time, so UTC is used.
            (
                "Sun 31 Mar 2024 1:59",
                TimeDelta::from_minutes(1),
                "Sun 31 Mar 2024 3:00",
            ),
            (
                "Sun 31 Mar 2024 1:20",
                TimeDelta::from_hours(1),
                "Sun 31 Mar 2024 3:20",
            ),
            // Negative offset crossing DST-boundary Winter -> Summer.
            (
                "Sun 31 Mar 2024 3:00",
                -TimeDelta::from_hours(2),
                "Sun 31 Mar 2024 1:00",
            ),
            // Positive offset crossing DST-boundary Summer -> Winter (3:00 -> 2:00).
            (
                "Sat 26 Oct 2024 22:00",
                TimeDelta::from_days(1),
                "Sun 27 Oct 2024 22:00",
            ),
            // Negative offset crossing DST-boundary Summer -> Winter.
            (
                "Sun 27 Oct 2024 3:30",
                -TimeDelta::from_hours(2),
                "Sun 27 Oct 2024 1:30",
            ),
            // The same wall clock time on the next day, across the DST changes.
            (
                "Sat 30 Mar 2024 12:00",
                TimeDelta::from_days(1),
                "Sun 31 Mar 2024 12:00",
            ),
            (
                "Sun 27 Oct 2024 12:00",
                TimeDelta::from_days(1),
                "Mon 28 Oct 2024 12:00",
            ),
        ];
        for &(time_str, offset, result_str) in cases {
            let time = time_from_string(time_str);
            let result = add_offset_in_local_time(&Berlin, time, offset);
            let expected = time_from_string(result_str);
            assert_eq!(
                expected, result,
                "time: {time_str}, offset: {offset:?}, result: {result_str}"
            );
        }
    }
}
