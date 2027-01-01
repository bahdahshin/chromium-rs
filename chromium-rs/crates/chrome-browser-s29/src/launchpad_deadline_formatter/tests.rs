// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::{
    format_task_deadline, get_next_deadline_label_update_time, populate_deadline_labels,
    EnUsDeadlineLocale,
};
use chrome_browser_s25::launchpad_task::{
    DeadlineDate, LaunchpadTask, LocalTimeZone, TaskDeadline, TaskStatus, UtcLocalTime,
};
use chromeos_ash_s12::time_utils::Exploded;
use chromium_base::time::{Time, TimeDelta};

/// `America/New_York` with the United States daylight saving rules. The C++
/// test sets this zone through `ScopedLibcTimezoneOverride`.
#[derive(Clone, Copy, Debug)]
struct NewYork;

/// The UTC time of the given UTC calendar fields.
fn utc(year: i32, month: i32, day: i32, hour: i32) -> Time {
    let mut exploded = UtcLocalTime.local_explode(Time::from_time_t(0));
    exploded.year = year;
    exploded.month = month;
    exploded.day_of_month = day;
    exploded.hour = hour;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    UtcLocalTime.local_time_from_exploded(&exploded).unwrap()
}

/// The day of the month of the `n`th Sunday (from 1) of the month.
fn nth_sunday(year: i32, month: i32, n: i32) -> i32 {
    let first = UtcLocalTime.local_explode(utc(year, month, 1, 0));
    let first_sunday = 1 + (7 - first.day_of_week) % 7;
    first_sunday + 7 * (n - 1)
}

/// Whether the United States zone is on daylight time at the UTC instant
/// `time`. Daylight time runs from 2:00 EST on the second Sunday of March to
/// 2:00 EDT on the first Sunday of November.
fn is_daylight_time(time: Time) -> bool {
    let year = UtcLocalTime.local_explode(time).year;
    let start = utc(year, 3, nth_sunday(year, 3, 2), 7);
    let end = utc(year, 11, nth_sunday(year, 11, 1), 6);
    start <= time && time < end
}

impl LocalTimeZone for NewYork {
    fn local_explode(&self, time: Time) -> Exploded {
        let offset = if is_daylight_time(time) {
            TimeDelta::from_hours(-4)
        } else {
            TimeDelta::from_hours(-5)
        };
        UtcLocalTime.local_explode(time + offset)
    }

    fn local_time_from_exploded(&self, exploded: &Exploded) -> Option<Time> {
        let wall = UtcLocalTime.local_time_from_exploded(exploded)?;
        let daylight = wall + TimeDelta::from_hours(4);
        if is_daylight_time(daylight) {
            Some(daylight)
        } else {
            Some(wall + TimeDelta::from_hours(5))
        }
    }
}

/// `base::Time::FromLocalExploded()` of the given fields, in `zone`.
fn local<Z: LocalTimeZone>(zone: &Z, year: i32, month: i32, day: i32, hour: i32) -> Time {
    let mut exploded = zone.local_explode(Time::from_time_t(0));
    exploded.year = year;
    exploded.month = month;
    exploded.day_of_month = day;
    exploded.hour = hour;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    zone.local_time_from_exploded(&exploded).unwrap()
}

fn date(year: i32, month: i32, day: i32) -> TaskDeadline {
    TaskDeadline::Date(DeadlineDate { year, month, day })
}

fn at(time: Time) -> TaskDeadline {
    TaskDeadline::Time(time)
}

fn minutes(n: i64) -> TimeDelta {
    TimeDelta::from_minutes(n)
}

fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

fn hours(n: i64) -> TimeDelta {
    TimeDelta::from_hours(n)
}

fn micros(n: i64) -> TimeDelta {
    TimeDelta::from_micros(n)
}

#[test]
fn format_task_deadline_test() {
    let locale = EnUsDeadlineLocale::new(UtcLocalTime);
    let now = local(&locale, 2026, 6, 15, 10);
    let format = |deadline: TaskDeadline, now: Time| format_task_deadline(&locale, &deadline, now);

    // Expired or invalid -> empty string.
    assert_eq!("", format(at(now), now));
    assert_eq!("", format(at(Time::default()), now));
    assert_eq!("", format(at(Time::MAX), now));
    assert_eq!("", format(date(2026, 6, 14), now));
    assert_eq!("", format(date(2026, 2, 30), now));

    // Date-only deadlines. (2026-06-15 is Monday.)
    assert_eq!("Due today", format(date(2026, 6, 15), now));
    assert_eq!("Due tomorrow", format(date(2026, 6, 16), now));
    assert_eq!("Due Saturday", format(date(2026, 6, 20), now));
    assert_eq!("Due Jun 25, 2026", format(date(2026, 6, 25), now));

    // Timed deadlines.
    assert_eq!("Due in 15 min", format(at(now + minutes(15)), now));
    assert_eq!("Due in 1 min", format(at(now + seconds(1)), now));
    assert_eq!(
        "Due in 60 min",
        format(at(now + minutes(59) + seconds(30)), now)
    );
    assert_eq!("Due in 1 hour", format(at(now + hours(1)), now));
    assert_eq!(
        "Due in 1 hour",
        format(at(now + hours(1) + minutes(30)), now)
    );
    assert_eq!("Due in 6 hours", format(at(now + hours(6)), now));
    assert_eq!("Due in 12 hours", format(at(now + hours(12)), now));
    assert!(format(at(now + hours(12) + seconds(1)), now).starts_with("Due at "));

    // Timed deadline tomorrow within 12 hours still formats as "Due in N hours".
    let late_now = local(&locale, 2026, 6, 15, 22);
    assert_eq!("Due in 4 hours", format(at(late_now + hours(4)), late_now));
    assert!(format(at(late_now + hours(13)), late_now).starts_with("Due tomorrow at "));
    assert!(format(at(now + hours(13)), now).starts_with("Due at "));
    assert!(format(at(now + TimeDelta::from_days(1)), now).starts_with("Due tomorrow at "));
    assert_eq!(
        "Due Saturday",
        format(at(now + TimeDelta::from_days(5)), now)
    );
    assert_eq!(
        "Due Jun 25, 2026",
        format(at(now + TimeDelta::from_days(10)), now)
    );
}

#[test]
fn get_next_deadline_label_update_time_test() {
    let locale = EnUsDeadlineLocale::new(UtcLocalTime);
    let now = local(&locale, 2026, 6, 15, 10);
    let next_midnight = local(&locale, 2026, 6, 16, 0);
    let next = |deadline: TaskDeadline, now: Time| {
        get_next_deadline_label_update_time(&locale, &deadline, now)
    };
    let one_micro = micros(1);

    assert_eq!(None, next(at(now), now));
    assert_eq!(None, next(at(Time::default()), now));
    assert_eq!(None, next(at(Time::MAX), now));
    assert_eq!(None, next(date(2026, 2, 30), now));

    // "Due today" and <= 1 min timed deadlines do not change labels before
    // expiration.
    assert_eq!(None, next(date(2026, 6, 15), now));
    assert_eq!(None, next(at(now + seconds(30)), now));
    assert_eq!(None, next(at(now + minutes(1)), now));

    // "Due tomorrow" updates at local midnight.
    assert_eq!(Some(next_midnight), next(date(2026, 6, 16), now));
    assert_eq!(
        Some(now + seconds(30)),
        next(at(now + minutes(5) + seconds(30)), now)
    );
    assert_eq!(Some(now + minutes(1)), next(at(now + minutes(15)), now));
    assert_eq!(Some(now + one_micro), next(at(now + hours(1)), now));
    assert_eq!(
        "Due in 60 min",
        format_task_deadline(&locale, &at(now + hours(1)), now + one_micro)
    );
    assert_eq!(Some(now + one_micro), next(at(now + hours(2)), now));
    assert_eq!(
        "Due in 1 hour",
        format_task_deadline(&locale, &at(now + hours(2)), now + one_micro)
    );
    assert_eq!(
        Some(now + minutes(15) + one_micro),
        next(at(now + hours(2) + minutes(15)), now)
    );
    assert_eq!(
        "Due in 1 hour",
        format_task_deadline(
            &locale,
            &at(now + hours(2) + minutes(15)),
            now + minutes(15) + one_micro
        )
    );
    assert_eq!(Some(now + one_micro), next(at(now + hours(12)), now));
    assert_eq!(
        "Due in 11 hours",
        format_task_deadline(&locale, &at(now + hours(12)), now + one_micro)
    );
    assert_eq!(
        Some(now + seconds(1)),
        next(at(now + hours(12) + seconds(1)), now)
    );
    assert_eq!(Some(now + hours(1)), next(at(now + hours(13)), now));
    assert_eq!(Some(next_midnight), next(date(2026, 6, 25), now));
    assert_eq!(
        Some(next_midnight),
        next(at(now + TimeDelta::from_days(5)), now)
    );

    // Timed deadline tomorrow within 12 hours steps hour-by-hour rather than
    // waking at local midnight.
    let late_now = local(&locale, 2026, 6, 15, 22);
    assert_eq!(
        Some(late_now + one_micro),
        next(at(late_now + hours(4)), late_now)
    );
    assert_eq!(
        "Due in 3 hours",
        format_task_deadline(&locale, &at(late_now + hours(4)), late_now + one_micro)
    );
    assert_eq!(
        Some(late_now + hours(1)),
        next(at(late_now + hours(13)), late_now)
    );
    assert_eq!(
        "Due in 12 hours",
        format_task_deadline(&locale, &at(late_now + hours(13)), late_now + hours(1))
    );
    assert_eq!(
        Some(late_now + one_micro),
        next(at(late_now + hours(2)), late_now)
    );
    assert_eq!(
        Some(late_now + hours(1) + one_micro),
        next(at(late_now + hours(2)), late_now + hours(1))
    );
    assert_eq!(
        "Due in 60 min",
        format_task_deadline(
            &locale,
            &at(late_now + hours(2)),
            late_now + hours(1) + one_micro
        )
    );
}

#[test]
fn get_next_deadline_label_update_time_across_dst_transitions() {
    let zone = EnUsDeadlineLocale::new(NewYork);
    let next = |deadline: TaskDeadline, now: Time| {
        get_next_deadline_label_update_time(&zone, &deadline, now)
    };

    // Anchor before the 02:00 DST transition so the next local midnight
    // crosses the 23-hour day, and pick a timed deadline more than 12 hours
    // after the next midnight.
    let spring_now = local(&zone, 2026, 3, 8, 1);
    let spring_expected_midnight = local(&zone, 2026, 3, 9, 0);
    assert_eq!(
        Some(spring_expected_midnight),
        next(date(2026, 3, 9), spring_now)
    );
    assert_eq!(
        Some(spring_expected_midnight),
        next(at(spring_now + hours(36)), spring_now)
    );

    let fall_now = local(&zone, 2026, 11, 1, 1);
    let fall_expected_midnight = local(&zone, 2026, 11, 2, 0);
    assert_eq!(
        Some(fall_expected_midnight),
        next(date(2026, 11, 2), fall_now)
    );
    assert_eq!(
        Some(fall_expected_midnight),
        next(at(fall_now + hours(38)), fall_now)
    );
}

#[test]
fn populate_deadline_labels_test() {
    let locale = EnUsDeadlineLocale::new(UtcLocalTime);
    let now = local(&locale, 2026, 6, 15, 10);

    let active_valid = LaunchpadTask {
        id: "active_valid".to_owned(),
        deadline: Some(date(2026, 6, 15)),
        ..LaunchpadTask::default()
    };
    let completed = LaunchpadTask {
        id: "completed".to_owned(),
        status: TaskStatus::Completed,
        deadline: Some(at(now + hours(2))),
        deadline_label: "stale".to_owned(),
        ..LaunchpadTask::default()
    };
    let dismissed = LaunchpadTask {
        id: "dismissed".to_owned(),
        status: TaskStatus::Dismissed,
        deadline: Some(at(now + hours(2))),
        deadline_label: "stale".to_owned(),
        ..LaunchpadTask::default()
    };
    let active_expired = LaunchpadTask {
        id: "active_expired".to_owned(),
        deadline: Some(at(now - minutes(1))),
        deadline_label: "stale".to_owned(),
        ..LaunchpadTask::default()
    };
    let active_invalid = LaunchpadTask {
        id: "active_invalid".to_owned(),
        deadline: Some(date(2026, 2, 30)),
        deadline_label: "stale".to_owned(),
        ..LaunchpadTask::default()
    };
    let active_unset = LaunchpadTask {
        id: "active_unset".to_owned(),
        deadline_label: "stale".to_owned(),
        ..LaunchpadTask::default()
    };

    let mut tasks = vec![
        active_valid,
        completed,
        dismissed,
        active_expired,
        active_invalid,
        active_unset,
    ];
    populate_deadline_labels(&locale, &mut tasks, now);

    assert_eq!(tasks[0].deadline_label, "Due today");
    assert_eq!(tasks[1].deadline_label, "");
    assert_eq!(tasks[2].deadline_label, "");
    assert_eq!(tasks[3].deadline_label, "");
    assert_eq!(tasks[4].deadline_label, "");
    assert_eq!(tasks[5].deadline_label, "");
}
