// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the weekly time code. They stand in for
//! `chromeos/ash/components/policy/weekly_time/test_support.{h,cc}`, which is
//! not in any crate, and for the `TZ=Europe/Berlin` setting of the C++ tests.

use chromeos_ash_s12::time_utils::{explode_utc, from_utc_exploded, Exploded};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, List, Value};

use crate::checked_util::extract_intervals_from_list;
use crate::local_time::LocalTimeZone;
use crate::weekly_time_checked::{Day, DAY_OF_WEEK, MILLISECONDS_SINCE_MIDNIGHT, WEEK_DAYS};
use crate::weekly_time_interval_checked::{WeeklyTimeIntervalChecked, END, START};

/// Central European time (CET, +1) with daylight saving time (CEST, +2), using
/// the European Union rules: DST starts at 01:00 UTC on the last Sunday of March
/// and ends at 01:00 UTC on the last Sunday of October.
#[derive(Clone, Copy, Debug, Default)]
pub struct Berlin;

/// The UTC instant of 01:00 (or `hour`) on the last Sunday of `month`.
fn last_sunday_at(year: i32, month: i32, hour: i32) -> Time {
    let mut day = 31;
    loop {
        let candidate = from_utc_exploded(&Exploded {
            year,
            month,
            day_of_month: day,
            hour,
            ..Exploded::default()
        })
        .expect("a valid date");
        if explode_utc(candidate).day_of_week == 0 {
            return candidate;
        }
        day -= 1;
    }
}

fn is_dst(utc: Time) -> bool {
    let year = explode_utc(utc).year;
    utc >= last_sunday_at(year, 3, 1) && utc < last_sunday_at(year, 10, 1)
}

/// The offset of local time from UTC at `utc`.
fn offset_at(utc: Time) -> TimeDelta {
    if is_dst(utc) {
        TimeDelta::from_hours(2)
    } else {
        TimeDelta::from_hours(1)
    }
}

impl LocalTimeZone for Berlin {
    fn local_explode(&self, time: Time) -> Exploded {
        explode_utc(time + offset_at(time))
    }

    fn time_from_local_exploded(&self, exploded: &Exploded) -> Option<Time> {
        let naive = from_utc_exploded(exploded)?;
        // A local time in the hour that repeats is taken as the DST one, which
        // comes first. A local time in the skipped hour has no candidate.
        for offset in [TimeDelta::from_hours(2), TimeDelta::from_hours(1)] {
            let utc = naive - offset;
            if offset_at(utc) == offset {
                return Some(utc);
            }
        }
        None
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `base::Time::FromString()` for the forms that the tests use: "[Weekday] D Mon
/// YYYY H:M[:S]", in local time (Berlin).
pub fn time_from_string(text: &str) -> Time {
    let mut tokens = text.split_whitespace().peekable();
    if let Some(first) = tokens.peek() {
        if !first.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            tokens.next();
        }
    }
    let day: i32 = tokens.next().and_then(|t| t.parse().ok()).expect("day");
    let month_name = tokens.next().expect("month");
    let month = MONTHS
        .iter()
        .position(|m| *m == month_name)
        .map(|i| i as i32 + 1)
        .expect("month name");
    let year: i32 = tokens.next().and_then(|t| t.parse().ok()).expect("year");
    let clock = tokens.next().expect("time");
    let mut parts = clock.split(':');
    let hour: i32 = parts.next().and_then(|t| t.parse().ok()).expect("hour");
    let minute: i32 = parts.next().and_then(|t| t.parse().ok()).expect("minute");
    let second: i32 = parts.next().map_or(0, |t| t.parse().expect("second"));
    let fields = Exploded {
        year,
        month,
        day_of_month: day,
        hour,
        minute,
        second,
        ..Exploded::default()
    };
    Berlin
        .time_from_local_exploded(&fields)
        .expect("a local time that exists")
}

/// `DayToString()`.
pub fn day_to_string(day: Day) -> &'static str {
    WEEK_DAYS[day as usize - 1]
}

/// `BuildWeeklyTimeCheckedDict(day, milliseconds)`.
pub fn build_weekly_time_checked_dict(day: Day, milliseconds: i32) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        DAY_OF_WEEK.to_string(),
        Value::String(day_to_string(day).to_string()),
    );
    dict.insert(
        MILLISECONDS_SINCE_MIDNIGHT.to_string(),
        Value::Int(milliseconds),
    );
    dict
}

/// `BuildWeeklyTimeIntervalCheckedDict(start, end)` with two dicts.
pub fn build_weekly_time_interval_checked_dict(start: Dict, end: Dict) -> Dict {
    let mut dict = Dict::new();
    dict.insert(START.to_string(), Value::Dict(start));
    dict.insert(END.to_string(), Value::Dict(end));
    dict
}

/// `BuildList(json)`: parses a JSON list with the Chromium extensions.
pub fn build_list(json: &str) -> List {
    match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::List(list)) => list,
        _ => panic!("JSON value not a list: {json}"),
    }
}

/// `BuildIntervals(json)`.
pub fn build_intervals(json: &str) -> Vec<WeeklyTimeIntervalChecked> {
    extract_intervals_from_list(&build_list(json)).expect("intervals parse")
}
