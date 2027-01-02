// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/system/scheduled_feature/schedule_utils.h` and `.cc`.
//!
//! The schedule is built from the times of day of the feature. The day
//! boundaries are the multiples of one day from the origin of
//! [`chromium_base::time::Time`]. The debug output of the C++ (`DVLOG`) is not
//! ported.

use ash_public_s3::schedule_enums::{ScheduleCheckpoint, ScheduleType};
use chromium_base::time::{Time, TimeDelta};

/// `ash::schedule_utils::Position`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// The most recent `ScheduleCheckpoint` that was hit.
    pub current_checkpoint: ScheduleCheckpoint,
    /// The next `ScheduleCheckpoint` that will be hit.
    pub next_checkpoint: ScheduleCheckpoint,
    /// Time from now until the `next_checkpoint`.
    pub time_until_next_checkpoint: TimeDelta,
}

/// `kOneDay`.
const ONE_DAY: TimeDelta = TimeDelta::from_days(1);

/// Pairs together a `ScheduleCheckpoint` and the time at which it's hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    checkpoint: ScheduleCheckpoint,
    time: Time,
}

/// `base::TimeDelta::magnitude()`.
fn magnitude(delta: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros().saturating_abs())
}

/// `base::TimeDelta::FloorToMultiple()`.
fn floor_to_multiple(delta: TimeDelta, interval: TimeDelta) -> TimeDelta {
    if delta.is_infinite() || interval.in_micros() == 0 {
        return delta;
    }
    let remainder = TimeDelta::from_micros(delta.in_micros() % interval.in_micros());
    if delta.in_micros() < 0 {
        if remainder.in_micros() == 0 {
            delta
        } else {
            delta - remainder - magnitude(interval)
        }
    } else {
        delta - remainder
    }
}

/// `base::TimeDelta::CeilToMultiple()`.
fn ceil_to_multiple(delta: TimeDelta, interval: TimeDelta) -> TimeDelta {
    if delta.is_infinite() || interval.in_micros() == 0 {
        return delta;
    }
    let remainder = TimeDelta::from_micros(delta.in_micros() % interval.in_micros());
    if delta.in_micros() < 0 {
        delta - remainder
    } else if remainder.in_micros() == 0 {
        delta
    } else {
        delta - remainder + magnitude(interval)
    }
}

/// `ToString()`: the checkpoints and times of a schedule, one per line.
fn schedule_to_string(schedule: &[Slot]) -> String {
    let mut out = String::from("\n");
    for slot in schedule {
        out.push_str(&format!("{}: {:?}\n", slot.checkpoint, slot.time));
    }
    out
}

/// `IsValidTimestamp()`: null and infinite times are invalid.
fn is_valid_timestamp(time: Time) -> bool {
    !time.is_null() && !time.since_origin().is_infinite()
}

/// Returns the schedule as one `Slot` per `ScheduleCheckpoint`, sorted by
/// time. The slot after the last one is the first slot, a day later.
///
/// # Panics
///
/// Panics for `ScheduleType::None`, as `NOTREACHED()` does in the C++ code.
fn build_schedule(
    now: Time,
    mut start_time: Time,
    mut end_time: Time,
    schedule_type: ScheduleType,
) -> Vec<Slot> {
    debug_assert!(!now.is_null());
    // `end_time` is shifted by whole days such that `end_time` <= `now` <
    // `end_time + ONE_DAY`.
    let amount_to_advance_end_time = floor_to_multiple(now - end_time, ONE_DAY);
    end_time = end_time + amount_to_advance_end_time;
    // Shift `start_time` such that `end_time` <= `start_time` < `end_time +
    // ONE_DAY`.
    start_time = shift_within_one_day_from(end_time, start_time);

    match schedule_type {
        ScheduleType::Custom => vec![
            Slot {
                checkpoint: ScheduleCheckpoint::Disabled,
                time: end_time,
            },
            Slot {
                checkpoint: ScheduleCheckpoint::Enabled,
                time: start_time,
            },
        ],
        ScheduleType::SunsetToSunrise => {
            let daylight_duration = start_time - end_time;
            debug_assert!(daylight_duration >= TimeDelta::ZERO);
            let third = TimeDelta::from_micros(daylight_duration.in_micros() / 3);
            let five_sixths = TimeDelta::from_micros(daylight_duration.mul(5).in_micros() / 6);
            vec![
                Slot {
                    checkpoint: ScheduleCheckpoint::Sunrise,
                    time: end_time,
                },
                Slot {
                    checkpoint: ScheduleCheckpoint::Morning,
                    time: end_time + third,
                },
                Slot {
                    checkpoint: ScheduleCheckpoint::LateAfternoon,
                    time: end_time + five_sixths,
                },
                Slot {
                    checkpoint: ScheduleCheckpoint::Sunset,
                    time: start_time,
                },
            ]
        }
        ScheduleType::None => {
            panic!("kNone ScheduleType does not support any automatic feature changes")
        }
    }
}

/// Accounts for the fact that the schedule is cyclic: after the last slot, the
/// next slot is the first slot a day later. A slot whose time equals the time
/// of the current slot is skipped.
fn get_next_slot(current_idx: usize, schedule: &[Slot]) -> Slot {
    debug_assert!(!schedule.is_empty());
    if let Some(current) = schedule.get(current_idx) {
        for next in schedule.iter().skip(current_idx + 1) {
            if next.time > current.time {
                return *next;
            }
        }
    }
    match schedule.first() {
        Some(first) => Slot {
            checkpoint: first.checkpoint,
            time: first.time + ONE_DAY,
        },
        None => Slot {
            checkpoint: ScheduleCheckpoint::Disabled,
            time: Time::default(),
        },
    }
}

/// `GetCurrentPosition()`: the position in a schedule where the feature is
/// enabled from `start_time` until `end_time`, for `schedule_type`.
///
/// Only the times of day of `start_time` and `end_time` are used.
///
/// # Panics
///
/// Panics if `now`, `start_time` or `end_time` is null or infinite, and for
/// `ScheduleType::None`.
pub fn get_current_position(
    now: Time,
    start_time: Time,
    end_time: Time,
    schedule_type: ScheduleType,
) -> Position {
    assert!(is_valid_timestamp(now));
    assert!(is_valid_timestamp(start_time));
    assert!(is_valid_timestamp(end_time));

    let schedule = build_schedule(now, start_time, end_time, schedule_type);
    debug_assert!(!schedule.is_empty());
    if let Some(first) = schedule.first() {
        debug_assert!(now >= first.time);
        debug_assert!(now - first.time < ONE_DAY);
    }

    for (idx, slot) in schedule.iter().enumerate() {
        let next_slot = get_next_slot(idx, &schedule);
        if now >= slot.time && now < next_slot.time {
            return Position {
                current_checkpoint: slot.checkpoint,
                next_checkpoint: next_slot.checkpoint,
                time_until_next_checkpoint: next_slot.time - now,
            };
        }
    }
    panic!(
        "Failed to find ScheduleCheckpoint for now={now:?} schedule:\n{}",
        schedule_to_string(&schedule)
    );
}

/// `ShiftWithinOneDayFrom()`: shifts `time_in` by a whole number of days such
/// that `origin` <= output < `origin` + 24 hours.
///
/// # Panics
///
/// Panics if `origin` or `time_in` is null or infinite.
pub fn shift_within_one_day_from(origin: Time, time_in: Time) -> Time {
    assert!(is_valid_timestamp(origin));
    assert!(is_valid_timestamp(time_in));
    let amount_to_advance_time_in = ceil_to_multiple(origin - time_in, ONE_DAY);
    time_in + amount_to_advance_time_in
}

#[cfg(test)]
#[path = "schedule_utils_tests.rs"]
mod tests;
