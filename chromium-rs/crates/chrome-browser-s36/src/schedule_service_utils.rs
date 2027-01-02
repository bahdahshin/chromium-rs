// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Time windows for notifications. Port of
//! `chrome/browser/notifications/scheduler/public/schedule_service_utils.{h,cc}`.
//!
//! The C++ uses `base::Time::LocalExplode` and `FromLocalExploded`. The crate
//! has no time zone database, so those two calls are the `LocalCalendar` trait.
//! `UtcCalendar` is the calendar of the tests and of a UTC machine.

use chromium_base::time::{Clock, Time, TimeDelta};

/// A time window as a pair of times.
pub type TimePair = (Time, Time);
/// A time window as offsets from the start of a day.
pub type TimeDeltaPair = (TimeDelta, TimeDelta);

/// `base::Time::Exploded`: calendar fields. Months are 1 to 12 and days of the
/// month 1 to 31, as in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exploded {
    pub year: i32,
    pub month: i32,
    pub day_of_month: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub millisecond: i32,
}

/// Converts between times and calendar fields in the local time zone.
pub trait LocalCalendar {
    /// `Time::LocalExplode`.
    fn local_explode(&self, time: Time) -> Exploded;
    /// `Time::FromLocalExploded`. `None` if the fields are not a valid time.
    #[allow(clippy::wrong_self_convention)]
    fn from_local_exploded(&self, exploded: &Exploded) -> Option<Time>;
}

/// Calendar in UTC. Its times are the proleptic Gregorian calendar.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcCalendar;

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian calendar).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date (year, month, day) of a count of days since 1970-01-01.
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

impl LocalCalendar for UtcCalendar {
    fn local_explode(&self, time: Time) -> Exploded {
        let secs = time.to_time_t();
        let micros_left = (time - Time::from_time_t(secs)).in_millis();
        let days = secs.div_euclid(86_400);
        let secs_of_day = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        Exploded {
            year: year as i32,
            month: month as i32,
            day_of_month: day as i32,
            hour: (secs_of_day / 3600) as i32,
            minute: ((secs_of_day % 3600) / 60) as i32,
            second: (secs_of_day % 60) as i32,
            millisecond: micros_left as i32,
        }
    }

    fn from_local_exploded(&self, exploded: &Exploded) -> Option<Time> {
        let year = i64::from(exploded.year);
        let month = i64::from(exploded.month);
        let day = i64::from(exploded.day_of_month);
        if !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
            || !(0..=23).contains(&exploded.hour)
            || !(0..=59).contains(&exploded.minute)
            || !(0..=59).contains(&exploded.second)
            || !(0..=999).contains(&exploded.millisecond)
        {
            return None;
        }
        let days = days_from_civil(year, month, day);
        let secs = days * 86_400
            + i64::from(exploded.hour) * 3600
            + i64::from(exploded.minute) * 60
            + i64::from(exploded.second);
        Some(Time::from_time_t(secs) + TimeDelta::from_millis(i64::from(exploded.millisecond)))
    }
}

/// `ValidateTimeWindow`: shorter than 12 hours, and the end is not before the
/// start.
fn validate_time_window(window: &TimeDeltaPair) -> bool {
    window.1 - window.0 < TimeDelta::from_hours(12) && window.1 >= window.0
}

/// Given suggested `morning` and `evening` windows together with the current time
/// of `clock`, calculates the window `out` in which to deliver.
/// Both windows duration should be within 12 hours, and start of `evening`
/// should be later than end of `morning`. Returns false if the inputs are
/// invalid.
/// `[begining_of_today, morning_window_end]` => deliver on today morning.
/// `(morning_window_end, evening_window_end]` => deliver on today evening.
/// `(evening_window_end, end_of_today]` => deliver on tomorrow morning.
pub fn next_time_window(
    calendar: &dyn LocalCalendar,
    clock: &dyn Clock,
    morning: &TimeDeltaPair,
    evening: &TimeDeltaPair,
    out: &mut TimePair,
) -> bool {
    let now = clock.now();
    // Verify the inputs.
    let mut beginning_of_today = Time::default();
    if !to_local_hour(calendar, 0, now, 0, &mut beginning_of_today)
        || !validate_time_window(morning)
        || !validate_time_window(evening)
        || morning.1 > evening.0
    {
        return false;
    }

    let today_morning_window = (
        beginning_of_today + morning.0,
        beginning_of_today + morning.1,
    );
    if now <= today_morning_window.1 {
        *out = today_morning_window;
        return true;
    }

    let today_evening_window = (
        beginning_of_today + evening.0,
        beginning_of_today + evening.1,
    );
    if now <= today_evening_window.1 {
        *out = today_evening_window;
        return true;
    }

    // Tomorrow morning window.
    *out = (
        beginning_of_today + TimeDelta::from_days(1) + morning.0,
        beginning_of_today + TimeDelta::from_days(1) + morning.1,
    );
    true
}

/// Retrieves the time stamp of `hour` (0 to 23) at a certain day from `today`.
/// `day_delta` is the difference between the output date and `today`. Returns
/// false if the conversion fails. `out` is set only on success.
///
/// # Panics
///
/// Panics if `hour` is outside 0 to 23 (`CHECK_GE` and `CHECK_LE`).
pub fn to_local_hour(
    calendar: &dyn LocalCalendar,
    hour: i32,
    today: Time,
    day_delta: i32,
    out: &mut Time,
) -> bool {
    assert!((0..=23).contains(&hour), "hour must be in [0, 23]: {hour}");

    // Gets the local time at `hour` on the day `day_delta` from `today`.
    let another_day = today + TimeDelta::from_days(i64::from(day_delta));
    let mut exploded = calendar.local_explode(another_day);
    exploded.hour = hour;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;

    // Converts the local exploded time to a time stamp.
    match calendar.from_local_exploded(&exploded) {
        Some(time) => {
            *out = time;
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// Parses `MM/DD/YY hh:mm:ss AM|PM` as UTC, as `Time::FromString` does for
    /// the test inputs.
    fn time_from_string(text: &str) -> Time {
        let (date, rest) = text.split_once(' ').expect("date and time");
        let (time, meridiem) = rest.split_once(' ').expect("time and AM or PM");
        let mut date_parts = date.split('/').map(|p| p.parse::<i32>().expect("date"));
        let (month, day, year) = (
            date_parts.next().expect("month"),
            date_parts.next().expect("day"),
            date_parts.next().expect("year"),
        );
        let mut time_parts = time.split(':').map(|p| p.parse::<i32>().expect("time"));
        let mut hour = time_parts.next().expect("hour");
        let minute = time_parts.next().expect("minute");
        let second = time_parts.next().expect("second");
        if meridiem == "PM" && hour < 12 {
            hour += 12;
        } else if meridiem == "AM" && hour == 12 {
            hour = 0;
        }
        let exploded = Exploded {
            year: 2000 + year,
            month,
            day_of_month: day,
            hour,
            minute,
            second,
            millisecond: 0,
        };
        UtcCalendar
            .from_local_exploded(&exploded)
            .expect("valid test time")
    }

    struct TestCaseInput {
        fake_now: Time,
        expected: TimePair,
    }

    impl TestCaseInput {
        fn new(now: &str, start: &str, end: &str) -> Self {
            Self {
                fake_now: time_from_string(now),
                expected: (time_from_string(start), time_from_string(end)),
            }
        }
    }

    /// Fixed suggested time window, and different faked current times, to
    /// verify the next actual deliver time window.
    #[test]
    fn next_time_window_cases() {
        let morning_window_input = (TimeDelta::from_hours(5), TimeDelta::from_hours(7));
        let evening_window_input = (TimeDelta::from_hours(18), TimeDelta::from_hours(20));
        let test_cases = [
            TestCaseInput::new(
                "03/24/19 04:05:55 AM",
                "03/24/19 05:00:00 AM",
                "03/24/19 07:00:00 AM",
            ),
            TestCaseInput::new(
                "03/24/19 11:45:22 AM",
                "03/24/19 06:00:00 PM",
                "03/24/19 08:00:00 PM",
            ),
            TestCaseInput::new(
                "03/24/19 11:45:22 PM",
                "03/25/19 05:00:00 AM",
                "03/25/19 07:00:00 AM",
            ),
        ];
        for test_case in &test_cases {
            let clock = TestClock::default();
            clock.set_now(test_case.fake_now);
            let mut actual_output = (Time::default(), Time::default());
            assert!(next_time_window(
                &UtcCalendar,
                &clock,
                &morning_window_input,
                &evening_window_input,
                &mut actual_output,
            ));
            assert_eq!(actual_output, test_case.expected);
        }
    }

    #[test]
    fn invalid_windows_are_rejected() {
        let clock = TestClock::default();
        clock.set_now(time_from_string("03/24/19 04:05:55 AM"));
        let mut out = (Time::default(), Time::default());
        // The morning window ends after the evening window starts.
        assert!(!next_time_window(
            &UtcCalendar,
            &clock,
            &(TimeDelta::from_hours(5), TimeDelta::from_hours(19)),
            &(TimeDelta::from_hours(18), TimeDelta::from_hours(20)),
            &mut out,
        ));
        // A window of 12 hours or more is invalid.
        assert!(!next_time_window(
            &UtcCalendar,
            &clock,
            &(TimeDelta::from_hours(0), TimeDelta::from_hours(12)),
            &(TimeDelta::from_hours(18), TimeDelta::from_hours(20)),
            &mut out,
        ));
    }

    #[test]
    fn to_local_hour_moves_by_days() {
        let today = time_from_string("03/24/19 11:45:22 AM");
        let mut out = Time::default();
        assert!(to_local_hour(&UtcCalendar, 7, today, -1, &mut out));
        assert_eq!(out, time_from_string("03/23/19 07:00:00 AM"));
        assert!(to_local_hour(&UtcCalendar, 23, today, 1, &mut out));
        assert_eq!(out, time_from_string("03/25/19 11:00:00 PM"));
    }

    #[test]
    fn calendar_round_trip_across_leap_day() {
        let time = time_from_string("02/29/20 23:59:59 PM");
        let exploded = UtcCalendar.local_explode(time);
        assert_eq!(
            exploded,
            Exploded {
                year: 2020,
                month: 2,
                day_of_month: 29,
                hour: 23,
                minute: 59,
                second: 59,
                millisecond: 0,
            }
        );
        assert_eq!(UtcCalendar.from_local_exploded(&exploded), Some(time));
        let invalid = Exploded {
            day_of_month: 30,
            ..exploded
        };
        assert_eq!(UtcCalendar.from_local_exploded(&invalid), None);
    }
}
