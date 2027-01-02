// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/time/time_of_day.{h,cc}`.

use crate::local_time_converter::{get_default_instance, LocalTimeConverter};
use crate::time_now;
use chromium_base::time::{Clock, Time};
use google_apis_common_s1::time_util::{explode, Exploded, UtcLocalTimeZone};
use std::fmt;

const MAX_OFFSET_MINUTES: i32 = 24 * 60;

/// The time of the day as a number of minutes since 00:00, regardless of the
/// date or the time zone. It can be stored as an integer user pref.
#[derive(Clone, Copy)]
pub struct TimeOfDay<'a> {
    offset_minutes_from_zero_hour: i32,
    /// Overrides the time of "now" in tests. Not owned.
    clock: Option<&'a dyn Clock>,
    /// Simulates the failures of local time operations in tests. Not owned.
    local_time_converter: Option<&'a dyn LocalTimeConverter>,
}

impl<'a> TimeOfDay<'a> {
    /// `offset_minutes` is the number of minutes since 00:00. An offset of 24
    /// hours is stored as 0, which is 12:00 AM.
    pub fn new(offset_minutes: i32) -> Self {
        debug_assert!(offset_minutes <= MAX_OFFSET_MINUTES);
        let offset_minutes_from_zero_hour = if offset_minutes == MAX_OFFSET_MINUTES {
            0
        } else {
            offset_minutes
        };
        Self {
            offset_minutes_from_zero_hour,
            clock: None,
            local_time_converter: None,
        }
    }

    /// Converts to a minutes offset from `time`, dropping the seconds and
    /// milliseconds.
    pub fn from_time(time: Time) -> Self {
        let exploded = explode(time, Some(&UtcLocalTimeZone));
        Self::new(exploded.hour * 60 + exploded.minute)
    }

    pub fn offset_minutes_from_zero_hour(&self) -> i32 {
        self.offset_minutes_from_zero_hour
    }

    /// Sets the clock that gives "now". The clock is not owned.
    pub fn set_clock(mut self, clock: &'a dyn Clock) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Sets the converter for local time operations. The converter is not owned.
    pub fn set_local_time_converter(
        mut self,
        local_time_converter: &'a dyn LocalTimeConverter,
    ) -> Self {
        self.local_time_converter = Some(local_time_converter);
        self
    }

    /// Converts to a point in time today. Returns `None` if the local time
    /// conversion fails.
    pub fn to_time_today(&self) -> Option<Time> {
        let mut now = Exploded::default();
        self.get_local_time_converter()
            .local_explode(self.get_now(), &mut now);

        // The `LocalExplode()` API: on failure the output has invalid values.
        if !now.has_valid_values() {
            return None;
        }

        now.hour = (self.offset_minutes_from_zero_hour / 60) % 24;
        now.minute = self.offset_minutes_from_zero_hour % 60;
        now.second = 0;
        now.millisecond = 0;

        let mut result = Time::default();
        if self
            .get_local_time_converter()
            .time_from_local_exploded(&now, &mut result)
        {
            Some(result)
        } else {
            // Known failure: on the day that daylight saving time starts, some
            // times such as 2:30 AM do not exist, and the conversion fails.
            None
        }
    }

    /// The text of the `operator<<` of the C++: the number of seconds, then " s".
    pub fn stream_text(&self) -> String {
        format!("{} s", f64::from(self.offset_minutes_from_zero_hour) * 60.0)
    }

    fn get_now(&self) -> Time {
        match self.clock {
            Some(clock) => clock.now(),
            None => time_now(),
        }
    }

    fn get_local_time_converter(&self) -> &dyn LocalTimeConverter {
        match self.local_time_converter {
            Some(converter) => converter,
            None => get_default_instance(),
        }
    }
}

impl PartialEq for TimeOfDay<'_> {
    fn eq(&self, rhs: &Self) -> bool {
        self.offset_minutes_from_zero_hour == rhs.offset_minutes_from_zero_hour
    }
}

impl Eq for TimeOfDay<'_> {}

impl fmt::Debug for TimeOfDay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TimeOfDay")
            .field(
                "offset_minutes_from_zero_hour",
                &self.offset_minutes_from_zero_hour,
            )
            .finish()
    }
}

/// Formats as the "3:07 PM" pattern of en-US, with U+202F before the AM or PM.
/// This is the `ToString()` of the C++, which is only for debugging.
impl fmt::Display for TimeOfDay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_time_today() {
            Some(time) => {
                let exploded = explode(time, Some(&UtcLocalTimeZone));
                let hour12 = match exploded.hour % 12 {
                    0 => 12,
                    hour => hour,
                };
                let meridiem = if exploded.hour < 12 { "AM" } else { "PM" };
                write!(f, "{}:{:02}\u{202f}{}", hour12, exploded.minute, meridiem)
            }
            None => f.write_str("unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use google_apis_common_s1::time_util::from_exploded;

    /// `FailingLocalTimeConverter` of `ash/test/failing_local_time_converter.h`.
    struct FailingLocalTimeConverter;

    impl LocalTimeConverter for FailingLocalTimeConverter {
        fn time_from_local_exploded(&self, _exploded: &Exploded, time: &mut Time) -> bool {
            *time = Time::default();
            false
        }

        fn local_explode(&self, _time: Time, exploded: &mut Exploded) {
            // The values of a failed `LocalExplode()`.
            *exploded = Exploded {
                year: -1,
                month: -1,
                day_of_week: -1,
                day_of_month: -1,
                hour: -1,
                minute: -1,
                second: -1,
                millisecond: -1,
            };
        }
    }

    fn utc(exploded: Exploded) -> Time {
        match from_exploded(&exploded, Some(&UtcLocalTimeZone)) {
            Some(time) => time,
            None => panic!("test date is not valid"),
        }
    }

    #[test]
    fn test_equality() {
        // Two TimeOfDay objects with equal offsets are equal.
        let time1 = TimeOfDay::new(18 * 60 + 32); // 6:32 PM.
        let time2 = TimeOfDay::new(18 * 60 + 32); // 6:32 PM.
        assert_eq!(time1, time2);

        let time3 = time1;
        assert_eq!(time1, time3);
        assert_eq!(time2, time3);

        let time4 = TimeOfDay::new(9 * 60 + 59); // 9:59 AM.
        assert!(time1 != time4);
        let mut time5 = time1;
        assert_eq!(time5, time1);
        time5 = time4;
        assert_eq!(time5, time4);
    }

    #[test]
    fn test_several_offsets() {
        // 6:32 PM is 18:32.
        assert_eq!(TimeOfDay::new(18 * 60 + 32).to_string(), "6:32\u{202f}PM");
        // 9:59 AM.
        assert_eq!(TimeOfDay::new(9 * 60 + 59).to_string(), "9:59\u{202f}AM");
        // Border times: 00:00 and 24:00 are both 12:00 AM.
        assert_eq!(TimeOfDay::new(0).to_string(), "12:00\u{202f}AM");
        assert_eq!(TimeOfDay::new(24 * 60).to_string(), "12:00\u{202f}AM");
    }

    #[test]
    fn test_from_time() {
        // "Now" today and "now" tomorrow have the same minutes offset from 00:00.
        // Assume that "now" is Tuesday May 23, 2017 at 10:30 AM.
        let now_today = utc(Exploded {
            year: 2017,
            month: 5,
            day_of_week: 2,
            day_of_month: 23,
            hour: 10,
            minute: 30,
            second: 0,
            millisecond: 0,
        });
        let now_tomorrow = now_today + TimeDelta::from_days(1);
        assert_eq!(
            TimeOfDay::from_time(now_today),
            TimeOfDay::from_time(now_tomorrow)
        );
    }

    // Tests that if the clock is set the date today follows the clock date.
    #[test]
    fn set_clock() {
        let clock = TestClock::default();
        clock.set_now(utc(Exploded {
            year: 2021,
            month: 12,
            day_of_week: 4,
            day_of_month: 23,
            hour: 12,
            ..Exploded::default()
        }));
        let test_time = TimeOfDay::new(2 * 60).set_clock(&clock);
        let expected_time = utc(Exploded {
            year: 2021,
            month: 12,
            day_of_week: 4,
            day_of_month: 23,
            hour: 2,
            ..Exploded::default()
        });
        assert_eq!(test_time.to_time_today(), Some(expected_time));
    }

    #[test]
    fn returns_null_time_when_local_time_fails() {
        let failing = FailingLocalTimeConverter;
        let time_of_day = TimeOfDay::new(12 * 60).set_local_time_converter(&failing);
        assert!(time_of_day.to_time_today().is_none());
    }
}
