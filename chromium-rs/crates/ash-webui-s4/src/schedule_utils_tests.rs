// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `schedule_utils`, ported from `schedule_utils_unittest.cc`.
//!
//! `BuildTime` in the C++ test parses "23 Dec 2021" in local time. Here the
//! date is 23 December 2021 at UTC midnight, and the times of day are added to
//! it. The schedule only depends on times of day, so the results are the same.

use ash_public_s3::schedule_enums::{ScheduleCheckpoint, ScheduleType};
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};

use super::{floor_to_multiple, get_current_position, shift_within_one_day_from, Position};

/// 2021-12-23 00:00 UTC, as an offset from the origin of `Time`.
const DAY_BASE: TimeDelta = TimeDelta::from_secs(13_284_691_200);
const ONE_DAY: TimeDelta = TimeDelta::from_days(1);

/// `BuildTime()`: "HH:MM:SS" on the fixed date.
fn build_time(time_of_day: &str) -> Time {
    let parts: Vec<i64> = time_of_day
        .split(':')
        .map(|part| part.parse().expect("test time of day"))
        .collect();
    let (h, m, s) = (parts[0], parts[1], parts[2]);
    let offset = TimeDelta::from_hours(h) + TimeDelta::from_minutes(m) + TimeDelta::from_secs(s);
    Time::from_origin(DAY_BASE + offset)
}

/// `AdvanceClockTo()`: moves the clock to the time of day, on the same day
/// boundary as the clock.
fn advance_clock_to(clock: &TestClock, time_of_day: &str) {
    let target_time = build_time(time_of_day);
    let target_time_adjustment = floor_to_multiple(target_time - clock.now(), ONE_DAY);
    clock.set_now(target_time - target_time_adjustment);
}

/// A fixture like `ScheduleUtilsTest`: the clock starts at 00:00:00.
fn new_clock() -> TestClock {
    let clock = TestClock::default();
    clock.set_now(build_time("00:00:00"));
    clock
}

fn position(current: ScheduleCheckpoint, next: ScheduleCheckpoint, until: TimeDelta) -> Position {
    Position {
        current_checkpoint: current,
        next_checkpoint: next,
        time_until_next_checkpoint: until,
    }
}

#[test]
fn sunset_to_sunrise_detects_all_checkpoints() {
    // Sunrise: 6 AM, Morning: 10 AM, LateAfternoon: 4 PM, Sunset: 6 PM.
    let clock = new_clock();
    let sunrise_time = build_time("06:00:00");
    let sunset_time = build_time("18:00:00");
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "05:59:59");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunset,
            ScheduleCheckpoint::Sunrise,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "06:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Morning,
            TimeDelta::from_hours(4)
        )
    );

    advance_clock_to(&clock, "09:59:59");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Morning,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "10:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Morning,
            ScheduleCheckpoint::LateAfternoon,
            TimeDelta::from_hours(6)
        )
    );

    advance_clock_to(&clock, "15:59:59");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Morning,
            ScheduleCheckpoint::LateAfternoon,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "16:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::LateAfternoon,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_hours(2)
        )
    );

    advance_clock_to(&clock, "17:59:59");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::LateAfternoon,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "18:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunset,
            ScheduleCheckpoint::Sunrise,
            TimeDelta::from_hours(12)
        )
    );
}

#[test]
fn sunset_to_sunrise_sunset_just_after_sunrise() {
    // Sunrise: 12:00 PM, Morning: 12:30 PM, LateAfternoon: 1:15 PM,
    // Sunset: 1:30 PM.
    let clock = new_clock();
    let sunrise_time = build_time("12:00:00");
    let sunset_time = build_time("13:30:00");
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "12:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Morning,
            TimeDelta::from_minutes(30)
        )
    );

    advance_clock_to(&clock, "12:30:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Morning,
            ScheduleCheckpoint::LateAfternoon,
            TimeDelta::from_minutes(45)
        )
    );

    advance_clock_to(&clock, "13:15:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::LateAfternoon,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_minutes(15)
        )
    );

    advance_clock_to(&clock, "13:30:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunset,
            ScheduleCheckpoint::Sunrise,
            ONE_DAY - TimeDelta::from_minutes(90)
        )
    );
}

#[test]
fn sunset_to_sunrise_sunrise_just_after_sunset() {
    // Sunrise: 2:00 PM, Morning: 9:20 PM, LateAfternoon: 8:20 AM,
    // Sunset: 12:00 PM.
    let clock = new_clock();
    let sunrise_time = build_time("14:00:00");
    let sunset_time = build_time("12:00:00");
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "14:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Morning,
            TimeDelta::from_hours(7) + TimeDelta::from_minutes(20)
        )
    );

    advance_clock_to(&clock, "21:20:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Morning,
            ScheduleCheckpoint::LateAfternoon,
            TimeDelta::from_hours(11)
        )
    );

    advance_clock_to(&clock, "08:20:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::LateAfternoon,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_hours(3) + TimeDelta::from_minutes(40)
        )
    );

    advance_clock_to(&clock, "12:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunset,
            ScheduleCheckpoint::Sunrise,
            TimeDelta::from_hours(2)
        )
    );
}

#[test]
fn sunset_to_sunrise_shifts_schedule_to_match_date() {
    // Sunrise: 6 AM, Morning: 10 AM, LateAfternoon: 4 PM, Sunset: 6 PM.
    let clock = new_clock();
    let sunrise_time = build_time("06:00:00");
    let sunset_time = build_time("18:00:00");
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    let test_all_checkpoints = |clock: &TestClock| {
        advance_clock_to(clock, "08:00:00");
        assert_eq!(
            get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
            position(
                ScheduleCheckpoint::Sunrise,
                ScheduleCheckpoint::Morning,
                TimeDelta::from_hours(2)
            )
        );

        advance_clock_to(clock, "12:00:00");
        assert_eq!(
            get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
            position(
                ScheduleCheckpoint::Morning,
                ScheduleCheckpoint::LateAfternoon,
                TimeDelta::from_hours(4)
            )
        );

        advance_clock_to(clock, "17:00:00");
        assert_eq!(
            get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
            position(
                ScheduleCheckpoint::LateAfternoon,
                ScheduleCheckpoint::Sunset,
                TimeDelta::from_hours(1)
            )
        );

        advance_clock_to(clock, "00:00:00");
        assert_eq!(
            get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
            position(
                ScheduleCheckpoint::Sunset,
                ScheduleCheckpoint::Sunrise,
                TimeDelta::from_hours(6)
            )
        );
    };

    // Set now to be 5 days earlier. The schedule should still hold.
    clock.set_now(build_time("00:00:00") - TimeDelta::from_days(5));
    test_all_checkpoints(&clock);

    // Set now to be 5 days later. The schedule should still hold.
    clock.set_now(build_time("00:00:00") + TimeDelta::from_days(5));
    test_all_checkpoints(&clock);
}

#[test]
fn sunset_to_sunrise_minimal_space_from_sunrise_to_sunset() {
    // 6 microseconds from sunrise to sunset.
    let clock = new_clock();
    let sunrise_time = build_time("00:00:00");
    let sunset_time = sunrise_time + TimeDelta::from_micros(6);
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "00:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Morning,
            TimeDelta::from_micros(2)
        )
    );

    clock.advance(TimeDelta::from_micros(2));
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Morning,
            ScheduleCheckpoint::LateAfternoon,
            TimeDelta::from_micros(3)
        )
    );

    clock.advance(TimeDelta::from_micros(3));
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::LateAfternoon,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_micros(1)
        )
    );

    clock.advance(TimeDelta::from_micros(1));
    let position = get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise);
    assert_eq!(position.current_checkpoint, ScheduleCheckpoint::Sunset);
}

#[test]
fn sunset_to_sunrise_sunrise_exactly_equals_sunset() {
    // Sunrise and sunset are equal. The current and next checkpoints are the
    // same, and the next one is a day later.
    let clock = new_clock();
    let sunrise_time = build_time("00:00:00");
    let sunset_time = sunrise_time;
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "00:00:00");
    let mut current_position =
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise);
    assert_eq!(
        current_position.current_checkpoint,
        current_position.next_checkpoint
    );
    assert_eq!(current_position.time_until_next_checkpoint, ONE_DAY);

    advance_clock_to(&clock, "12:00:00");
    current_position =
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise);
    assert_eq!(
        current_position.current_checkpoint,
        current_position.next_checkpoint
    );
    assert_eq!(
        current_position.time_until_next_checkpoint,
        TimeDelta::from_hours(12)
    );
}

#[test]
fn sunset_to_sunrise_no_space_for_morning_and_late_afternoon() {
    // Sunrise and sunset are 1 microsecond apart. Morning and late afternoon
    // are omitted.
    let clock = new_clock();
    let sunrise_time = build_time("00:00:00");
    let sunset_time = sunrise_time + TimeDelta::from_micros(1);
    let sunset_to_sunrise = ScheduleType::SunsetToSunrise;

    advance_clock_to(&clock, "00:00:00");
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunrise,
            ScheduleCheckpoint::Sunset,
            TimeDelta::from_micros(1)
        )
    );

    clock.advance(TimeDelta::from_micros(1));
    assert_eq!(
        get_current_position(clock.now(), sunset_time, sunrise_time, sunset_to_sunrise),
        position(
            ScheduleCheckpoint::Sunset,
            ScheduleCheckpoint::Sunrise,
            ONE_DAY - TimeDelta::from_micros(1)
        )
    );
}

#[test]
fn custom_detects_all_checkpoints() {
    // End: 6 AM, Start: 6 PM.
    let clock = new_clock();
    let end_time = build_time("06:00:00");
    let start_time = build_time("18:00:00");
    let custom = ScheduleType::Custom;

    advance_clock_to(&clock, "05:59:59");
    assert_eq!(
        get_current_position(clock.now(), start_time, end_time, custom),
        position(
            ScheduleCheckpoint::Enabled,
            ScheduleCheckpoint::Disabled,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "06:00:00");
    assert_eq!(
        get_current_position(clock.now(), start_time, end_time, custom),
        position(
            ScheduleCheckpoint::Disabled,
            ScheduleCheckpoint::Enabled,
            TimeDelta::from_hours(12)
        )
    );

    advance_clock_to(&clock, "17:59:59");
    assert_eq!(
        get_current_position(clock.now(), start_time, end_time, custom),
        position(
            ScheduleCheckpoint::Disabled,
            ScheduleCheckpoint::Enabled,
            TimeDelta::from_secs(1)
        )
    );

    advance_clock_to(&clock, "18:00:00");
    assert_eq!(
        get_current_position(clock.now(), start_time, end_time, custom),
        position(
            ScheduleCheckpoint::Enabled,
            ScheduleCheckpoint::Disabled,
            TimeDelta::from_hours(12)
        )
    );
}

#[test]
fn sunset_to_sunrise_get_time_until_next_event() {
    let origin = new_clock().now();

    // Event time is the same as now.
    assert_eq!(shift_within_one_day_from(origin, origin), origin);

    // Event time is ahead of now.
    assert_eq!(
        shift_within_one_day_from(origin, origin + TimeDelta::from_hours(6)),
        origin + TimeDelta::from_hours(6)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin + TimeDelta::from_hours(18)),
        origin + TimeDelta::from_hours(18)
    );
    assert_eq!(shift_within_one_day_from(origin, origin + ONE_DAY), origin);
    assert_eq!(
        shift_within_one_day_from(origin, origin + ONE_DAY + TimeDelta::from_hours(6)),
        origin + TimeDelta::from_hours(6)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin + ONE_DAY + TimeDelta::from_hours(18)),
        origin + TimeDelta::from_hours(18)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin + TimeDelta::from_days(2)),
        origin
    );

    // Event time is behind now.
    assert_eq!(
        shift_within_one_day_from(origin, origin - TimeDelta::from_hours(6)),
        origin + TimeDelta::from_hours(18)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin - TimeDelta::from_hours(18)),
        origin + TimeDelta::from_hours(6)
    );
    assert_eq!(shift_within_one_day_from(origin, origin - ONE_DAY), origin);
    assert_eq!(
        shift_within_one_day_from(origin, origin - ONE_DAY - TimeDelta::from_hours(6)),
        origin + TimeDelta::from_hours(18)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin - ONE_DAY - TimeDelta::from_hours(18)),
        origin + TimeDelta::from_hours(6)
    );
    assert_eq!(
        shift_within_one_day_from(origin, origin - TimeDelta::from_days(2)),
        origin
    );
}
