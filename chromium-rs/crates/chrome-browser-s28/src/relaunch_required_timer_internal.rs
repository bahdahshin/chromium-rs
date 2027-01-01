// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/relaunch_notification/relaunch_required_timer_internal.h`
//! and `.cc`.

use chromium_base::time::TimeDelta;

/// `base::Minutes(47 * 60 + 30)`: at or above this, the title shows days.
const MIN_DAYS_DELTA: TimeDelta = TimeDelta::from_minutes(47 * 60 + 30);
/// `base::Seconds(59 * 60 + 30)`: at or above this, the title shows hours.
const MIN_HOURS_DELTA: TimeDelta = TimeDelta::from_secs(59 * 60 + 30);
/// `base::Milliseconds(59 * 1000 + 500)`: at or above this, the title shows
/// minutes.
const MIN_MINUTES_DELTA: TimeDelta = TimeDelta::from_millis(59 * 1000 + 500);

/// `relaunch_notification::ComputeDeadlineDelta()`: the time that the title of
/// the notification shows, rounded to the nearest day, hour, minute or second.
pub fn compute_deadline_delta(deadline_offset: TimeDelta) -> TimeDelta {
    // If the deadline is in the past or right now, clamp it to a zero delta so
    // the dialog doesn't display negative time remaining.
    if deadline_offset <= TimeDelta::ZERO {
        return TimeDelta::ZERO;
    }
    // Round deadline_offset to the nearest second for the computations below.
    let deadline_offset = TimeDelta::from_secs_f64(deadline_offset.in_secs_f64().round());

    // Round based on the time scale.
    if deadline_offset >= MIN_DAYS_DELTA {
        return TimeDelta::from_days((deadline_offset + TimeDelta::from_hours(12)).in_days());
    }
    if deadline_offset >= MIN_HOURS_DELTA {
        return TimeDelta::from_hours((deadline_offset + TimeDelta::from_minutes(30)).in_hours());
    }
    if deadline_offset >= MIN_MINUTES_DELTA {
        return TimeDelta::from_minutes((deadline_offset + TimeDelta::from_secs(30)).in_minutes());
    }
    TimeDelta::from_secs((deadline_offset + TimeDelta::from_millis(500)).in_secs())
}

/// `relaunch_notification::ComputeNextRefreshDelta()`: the delay until the title
/// must switch to its next value.
pub fn compute_next_refresh_delta(deadline_offset: TimeDelta) -> TimeDelta {
    // What would be in the title now?
    let rounded_offset = compute_deadline_delta(deadline_offset);

    // Compute the refresh moment to bring `rounded_offset` down to the next value
    // to be displayed.
    const MIN_DAYS: TimeDelta = TimeDelta::from_days(2);
    const MIN_HOURS: TimeDelta = TimeDelta::from_hours(1);
    const MIN_MINUTES: TimeDelta = TimeDelta::from_minutes(1);
    const MIN_SECONDS: TimeDelta = TimeDelta::from_secs(1);

    let delta = if rounded_offset > MIN_DAYS {
        TimeDelta::from_days(rounded_offset.in_days() - 1)
    } else if rounded_offset > MIN_HOURS {
        TimeDelta::from_hours(rounded_offset.in_hours() - 1)
    } else if rounded_offset > MIN_MINUTES {
        TimeDelta::from_minutes(rounded_offset.in_minutes() - 1)
    } else if rounded_offset > MIN_SECONDS {
        TimeDelta::from_secs(rounded_offset.in_secs() - 1)
    } else {
        TimeDelta::ZERO
    };
    deadline_offset - delta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_deadline_delta_rounds() {
        // A tiny bit over three days: round to three days.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_days(3) + TimeDelta::from_secs_f64(0.1)),
            TimeDelta::from_days(3)
        );
        // Exactly three days: three days.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_days(3)),
            TimeDelta::from_days(3)
        );
        // Almost three days: round to three days.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_days(3) - TimeDelta::from_hours(1)),
            TimeDelta::from_days(3)
        );
        // Just shy of two days: round up to two days.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_days(2) - TimeDelta::from_minutes(1)),
            TimeDelta::from_days(2)
        );
        // A bit over 47 hours: round down to 47 hours.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_days(2) - TimeDelta::from_minutes(45)),
            TimeDelta::from_hours(47)
        );
        // Less than one and a half hours: round down to one hour.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_hours(1) + TimeDelta::from_minutes(23)),
            TimeDelta::from_hours(1)
        );
        // Exactly one hour: one hour.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_hours(1)),
            TimeDelta::from_hours(1)
        );
        // A bit over three minutes: round down to three minutes.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_minutes(3) + TimeDelta::from_secs(12)),
            TimeDelta::from_minutes(3)
        );
        // Exactly two minutes: two minutes.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_minutes(2)),
            TimeDelta::from_minutes(2)
        );
        // Nearly one minute: one minute.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_millis(60 * 1000 - 250)),
            TimeDelta::from_minutes(1)
        );
        // Just over two seconds: two seconds.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_millis(2 * 1000 + 250)),
            TimeDelta::from_secs(2)
        );
        // Exactly one second: one second.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_secs(1)),
            TimeDelta::from_secs(1)
        );
        // Next to nothing: zero.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_millis(250)),
            TimeDelta::ZERO
        );
        // Deadline passed (negative offset): zero.
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_secs(-5)),
            TimeDelta::ZERO
        );
        assert_eq!(
            compute_deadline_delta(TimeDelta::from_hours(-1)),
            TimeDelta::ZERO
        );
    }

    #[test]
    fn compute_next_refresh_delta_aligns_to_the_next_value() {
        // Over three days: align to the next smallest day boundary.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_days(3) + TimeDelta::from_secs_f64(0.1)),
            TimeDelta::from_days(1) + TimeDelta::from_secs_f64(0.1)
        );
        // Exactly three days: align to the next smallest day boundary.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_days(3)),
            TimeDelta::from_days(1)
        );
        // Almost three days: align to two days.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_days(3) - TimeDelta::from_hours(1)),
            TimeDelta::from_hours(23)
        );
        // A bit over two days: align to 47 hours.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_days(2) + TimeDelta::from_hours(1)),
            TimeDelta::from_hours(2)
        );
        // Exactly two days: align to 47 hours.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_days(2)),
            TimeDelta::from_hours(1)
        );
        // Less than one and a half hours: align to 59 minutes.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_hours(1) + TimeDelta::from_minutes(23)),
            TimeDelta::from_minutes(24)
        );
        // Exactly one hour: align to 59 minutes.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_hours(1)),
            TimeDelta::from_minutes(1)
        );
        // Between one and two minutes: align to 59 seconds.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_minutes(1) + TimeDelta::from_secs(12)),
            TimeDelta::from_secs(13)
        );
        // Exactly one minute: align to 59 seconds.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_minutes(1)),
            TimeDelta::from_secs(1)
        );
        // One and a half seconds: align to 1 second.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_secs_f64(1.5)),
            TimeDelta::from_secs_f64(0.5)
        );
        // Just over one second: align to 0 seconds.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_secs_f64(1.1)),
            TimeDelta::from_secs_f64(1.1)
        );
        // Exactly one second: align to 0 seconds.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_secs(1)),
            TimeDelta::from_secs(1)
        );
        // Less than one second: align to 0 seconds.
        assert_eq!(
            compute_next_refresh_delta(TimeDelta::from_secs_f64(0.1)),
            TimeDelta::from_secs_f64(0.1)
        );
    }
}
