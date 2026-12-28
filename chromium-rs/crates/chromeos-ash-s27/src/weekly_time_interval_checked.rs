// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/weekly_time/weekly_time_interval_checked.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::value::Dict;

use crate::weekly_time_checked::WeeklyTimeChecked;

/// Key of the start in a dict. `WeeklyTimeIntervalChecked::kStart`.
pub const START: &str = "start";
/// Key of the end in a dict. `WeeklyTimeIntervalChecked::kEnd`.
pub const END: &str = "end";

/// One week, the duration of an interval whose start and end are equal.
const WEEK: TimeDelta = TimeDelta::from_days(7);

/// `WeeklyTimeIntervalChecked`: a non-empty interval `[start, end)` between two
/// weekly times. It can wrap around the end of the week.
///
/// It is checked when it is made. Unlike `WeeklyTimeInterval`, it has no time
/// zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyTimeIntervalChecked {
    start: WeeklyTimeChecked,
    end: WeeklyTimeChecked,
}

impl WeeklyTimeIntervalChecked {
    pub fn new(start: WeeklyTimeChecked, end: WeeklyTimeChecked) -> Self {
        Self { start, end }
    }

    /// Whether the intervals `a` and `b` overlap in time. Intervals are
    /// half-open: the start is included, the end is not.
    pub fn intervals_overlap(a: &Self, b: &Self) -> bool {
        a.contains(&b.start) || b.contains(&a.start)
    }

    /// Constructs from a dict:
    /// `{ "start": WeeklyTimeChecked dict, "end": WeeklyTimeChecked dict }`.
    /// Returns `None` if a key is missing or invalid.
    ///
    /// The C++ calls `GetDict()` on the two values, which CHECKs that they are
    /// dicts. Here a value that is not a dict gives `None`.
    pub fn from_dict(dict: &Dict) -> Option<Self> {
        let start_dict = dict.get(START)?.as_dict()?;
        let end_dict = dict.get(END)?.as_dict()?;

        let start = WeeklyTimeChecked::from_dict(start_dict)?;
        let end = WeeklyTimeChecked::from_dict(end_dict)?;

        Some(Self::new(start, end))
    }

    /// Duration of the interval `[start, end)`. The duration of an interval whose
    /// start equals its end is one week, not zero.
    pub fn duration(&self) -> TimeDelta {
        let mut diff = self.end.to_time_delta() - self.start.to_time_delta();
        if diff.in_micros() <= 0 {
            diff += TimeDelta::from_days(7);
        }
        diff
    }

    /// Whether `w` is in `[start, end)`.
    pub fn contains(&self, w: &WeeklyTimeChecked) -> bool {
        if Self::new(self.start, *w).duration() == WEEK {
            return true;
        }
        Self::new(self.start, *w).duration() + Self::new(*w, self.end).duration() == self.duration()
    }

    pub fn start(&self) -> WeeklyTimeChecked {
        self.start
    }

    pub fn end(&self) -> WeeklyTimeChecked {
        self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weekly_time_checked::Day;
    use crate::weekly_time_test_support::{
        build_weekly_time_checked_dict, build_weekly_time_interval_checked_dict,
    };
    use chromium_base::value::{JsonOptions, Value};

    const MILLISECONDS_IN_MINUTE: i32 = 60_000;
    const MILLISECONDS_IN_HOUR: i32 = 3_600_000;
    const MILLISECONDS_IN_DAY: i32 = 86_400_000;
    const MINUTES_IN_HOUR: i32 = 60;

    fn dict_from_json(json: &str) -> Dict {
        match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(Value::Dict(dict)) => dict,
            _ => panic!("not a dict: {json}"),
        }
    }

    fn w(day: Day, millis: i32) -> WeeklyTimeChecked {
        WeeklyTimeChecked::new(day, millis)
    }

    #[test]
    fn equality() {
        let interval = WeeklyTimeIntervalChecked::new(w(Day::Friday, 111), w(Day::Saturday, 222));
        assert_eq!(interval, interval);

        let end = w(Day::Saturday, 222);
        let i1 = WeeklyTimeIntervalChecked::new(w(Day::Tuesday, 111), end);
        let i2 = WeeklyTimeIntervalChecked::new(w(Day::Friday, 111), end);
        assert_ne!(i1, i2);

        let start = w(Day::Saturday, 222);
        let i1 = WeeklyTimeIntervalChecked::new(start, w(Day::Wednesday, 111));
        let i2 = WeeklyTimeIntervalChecked::new(start, w(Day::Sunday, 111));
        assert_ne!(i1, i2);
    }

    #[test]
    fn from_dict() {
        let dict = build_weekly_time_interval_checked_dict(
            build_weekly_time_checked_dict(Day::Friday, 111),
            build_weekly_time_checked_dict(Day::Monday, 222),
        );
        let result = WeeklyTimeIntervalChecked::from_dict(&dict).expect("valid");
        assert_eq!(result.start().day_of_week(), Day::Friday);
        assert_eq!(result.start().milliseconds_since_midnight(), 111);
        assert_eq!(result.end().day_of_week(), Day::Monday);
        assert_eq!(result.end().milliseconds_since_midnight(), 222);
    }

    #[test]
    fn from_dict_missing_start() {
        let dict = dict_from_json(
            r#"{"end": {"day_of_week": "TUESDAY", "milliseconds_since_midnight": 321}}"#,
        );
        assert_eq!(WeeklyTimeIntervalChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_missing_end() {
        let dict = dict_from_json(
            r#"{"start": {"day_of_week": "MONDAY", "milliseconds_since_midnight": 123}}"#,
        );
        assert_eq!(WeeklyTimeIntervalChecked::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_invalid_start() {
        let dict = dict_from_json(
            r#"{"start": {"day_of_weeeek": "MONDAY", "milliseconds_since_midnight": 123},
                "end": {"day_of_week": "TUESDAY", "milliseconds_since_midnight": 321}}"#,
        );
        assert_eq!(WeeklyTimeIntervalChecked::from_dict(&dict), None);
    }

    #[test]
    fn duration_week() {
        let t = w(Day::Tuesday, 0);
        assert_eq!(
            WeeklyTimeIntervalChecked::new(t, t).duration(),
            TimeDelta::from_days(7)
        );
    }

    #[test]
    fn duration_shortest_and_longest() {
        let w1 = w(Day::Monday, 0);
        let w2 = w(Day::Sunday, MILLISECONDS_IN_DAY - 1);
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w1, w2).duration(),
            TimeDelta::from_days(7) - TimeDelta::from_millis(1)
        );
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w2, w1).duration(),
            TimeDelta::from_millis(1)
        );
    }

    #[test]
    fn duration_one_day() {
        let w1 = w(Day::Thursday, 0);
        let w2 = w(Day::Friday, 0);
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w1, w2).duration(),
            TimeDelta::from_days(1)
        );
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w2, w1).duration(),
            TimeDelta::from_days(6)
        );
    }

    #[test]
    fn duration_one_hour() {
        let w1 = w(Day::Saturday, 10 * MILLISECONDS_IN_HOUR);
        let w2 = w(Day::Saturday, 11 * MILLISECONDS_IN_HOUR);
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w1, w2).duration(),
            TimeDelta::from_hours(1)
        );
        assert_eq!(
            WeeklyTimeIntervalChecked::new(w2, w1).duration(),
            TimeDelta::from_days(7) - TimeDelta::from_hours(1)
        );
    }

    #[test]
    fn contains() {
        // (start day, start minutes, end day, end minutes, current day,
        //  current minutes, expected)
        let cases: [(Day, i32, Day, i32, Day, i32, bool); 10] = [
            // Longest interval.
            (
                Day::Monday,
                0,
                Day::Sunday,
                24 * MINUTES_IN_HOUR - 1,
                Day::Wednesday,
                10 * MINUTES_IN_HOUR,
                true,
            ),
            // Shortest intervals.
            (
                Day::Monday,
                0,
                Day::Monday,
                1,
                Day::Tuesday,
                9 * MINUTES_IN_HOUR,
                false,
            ),
            (Day::Monday, 0, Day::Monday, 1, Day::Monday, 1, false),
            (Day::Monday, 0, Day::Monday, 1, Day::Monday, 0, true),
            (
                Day::Sunday,
                24 * MINUTES_IN_HOUR - 1,
                Day::Monday,
                0,
                Day::Wednesday,
                10 * MINUTES_IN_HOUR,
                false,
            ),
            // Start of interval.
            (
                Day::Tuesday,
                10 * MINUTES_IN_HOUR + 30,
                Day::Friday,
                14 * MINUTES_IN_HOUR + 45,
                Day::Tuesday,
                10 * MINUTES_IN_HOUR + 30,
                true,
            ),
            // End of interval.
            (
                Day::Tuesday,
                10 * MINUTES_IN_HOUR + 30,
                Day::Friday,
                14 * MINUTES_IN_HOUR + 45,
                Day::Friday,
                14 * MINUTES_IN_HOUR + 45,
                false,
            ),
            // Wrap around intervals.
            (
                Day::Friday,
                17 * MINUTES_IN_HOUR + 60,
                Day::Monday,
                9 * MINUTES_IN_HOUR,
                Day::Sunday,
                14 * MINUTES_IN_HOUR,
                true,
            ),
            (
                Day::Friday,
                17 * MINUTES_IN_HOUR + 60,
                Day::Monday,
                9 * MINUTES_IN_HOUR,
                Day::Wednesday,
                14 * MINUTES_IN_HOUR,
                false,
            ),
            // Random interval.
            (
                Day::Monday,
                9 * MINUTES_IN_HOUR,
                Day::Friday,
                17 * MINUTES_IN_HOUR,
                Day::Sunday,
                14 * MINUTES_IN_HOUR,
                false,
            ),
        ];
        for (index, (sd, sm, ed, em, cd, cm, expected)) in cases.into_iter().enumerate() {
            let interval = WeeklyTimeIntervalChecked::new(
                w(sd, sm * MILLISECONDS_IN_MINUTE),
                w(ed, em * MILLISECONDS_IN_MINUTE),
            );
            let current = w(cd, cm * MILLISECONDS_IN_MINUTE);
            assert_eq!(
                interval.contains(&current),
                expected,
                "Failed test case #{index}"
            );
        }
    }

    #[test]
    fn intervals_overlap_false() {
        let a = WeeklyTimeIntervalChecked::new(
            w(Day::Monday, 18 * MILLISECONDS_IN_HOUR),
            w(Day::Tuesday, 8 * MILLISECONDS_IN_HOUR),
        );
        let b = WeeklyTimeIntervalChecked::new(
            w(Day::Friday, 8 * MILLISECONDS_IN_HOUR),
            w(Day::Saturday, 8 * MILLISECONDS_IN_HOUR),
        );
        let c = WeeklyTimeIntervalChecked::new(
            w(Day::Tuesday, 8 * MILLISECONDS_IN_HOUR),
            w(Day::Wednesday, 14 * MILLISECONDS_IN_HOUR),
        );
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&a, &b));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&b, &a));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&a, &c));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&c, &a));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&b, &c));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&c, &b));
    }

    #[test]
    fn intervals_overlap_true() {
        let a = WeeklyTimeIntervalChecked::new(
            w(Day::Monday, 18 * MILLISECONDS_IN_HOUR),
            w(Day::Thursday, 18 * MILLISECONDS_IN_HOUR),
        );
        let b = WeeklyTimeIntervalChecked::new(
            w(Day::Thursday, 6 * MILLISECONDS_IN_HOUR),
            w(Day::Friday, 13 * MILLISECONDS_IN_HOUR),
        );
        let c = WeeklyTimeIntervalChecked::new(
            w(Day::Tuesday, 8 * MILLISECONDS_IN_HOUR),
            w(Day::Wednesday, 14 * MILLISECONDS_IN_HOUR),
        );
        assert!(WeeklyTimeIntervalChecked::intervals_overlap(&a, &a));
        assert!(WeeklyTimeIntervalChecked::intervals_overlap(&a, &b));
        assert!(WeeklyTimeIntervalChecked::intervals_overlap(&b, &a));
        assert!(WeeklyTimeIntervalChecked::intervals_overlap(&a, &c));
        assert!(WeeklyTimeIntervalChecked::intervals_overlap(&c, &a));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&b, &c));
        assert!(!WeeklyTimeIntervalChecked::intervals_overlap(&c, &b));
    }
}
