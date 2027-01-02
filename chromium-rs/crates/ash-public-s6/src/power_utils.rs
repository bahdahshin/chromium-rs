// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/power_utils.h` and `.cc`.

use chromium_base::time::TimeDelta;

/// `ash::ShouldDisplayBatteryTime`: battery times from one minute to one day
/// are shown. Shorter or longer estimates are not, because near zero current
/// the estimate can become very large.
pub fn should_display_battery_time(time: TimeDelta) -> bool {
    time >= TimeDelta::from_minutes(1) && time <= TimeDelta::from_days(1)
}

/// `ash::GetRoundedBatteryPercent`: rounds to the nearest whole percent, and
/// never shows less than 1 percent. `base::ClampRound` saturates at the limits
/// of `int` and maps NaN to 0.
pub fn get_rounded_battery_percent(battery_percent: f64) -> i32 {
    // Minimum battery percentage rendered in UI.
    const MIN_BATTERY_PERCENT: i32 = 1;
    MIN_BATTERY_PERCENT.max(battery_percent.round() as i32)
}

/// `ash::SplitTimeIntoHoursAndMinutes`: returns `(hours, minutes)`. The minutes
/// are rounded to the nearest minute, and are less than 60 in magnitude.
pub fn split_time_into_hours_and_minutes(time: TimeDelta) -> (i32, i32) {
    let one_minute = TimeDelta::from_minutes(1).in_micros() as f64;
    let total_minutes = (time.in_micros() as f64 / one_minute).round() as i32;
    (total_minutes / 60, total_minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ports of the tests of power_utils_unittest.cc, with the same inputs and
    // expected values.

    #[test]
    fn split_time_into_hours_and_minutes_cases() {
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(0)),
            (0, 0)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(60)),
            (0, 1)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(3600)),
            (1, 0)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(3600 + 60)),
            (1, 1)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(7 * 3600 + 23 * 60)),
            (7, 23)
        );
        // Minutes are rounded.
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(2 * 3600 + 3 * 60 + 30)),
            (2, 4)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs(2 * 3600 + 3 * 60 + 29)),
            (2, 3)
        );
        // Times close to an hour boundary do not display 60 minutes (crbug.com/368261).
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs_f64(3599.9)),
            (1, 0)
        );
        assert_eq!(
            split_time_into_hours_and_minutes(TimeDelta::from_secs_f64(3600.1)),
            (1, 0)
        );
    }

    #[test]
    fn should_display_battery_time_bounds() {
        assert!(!should_display_battery_time(TimeDelta::from_secs(-1)));
        assert!(!should_display_battery_time(TimeDelta::from_secs(0)));
        assert!(!should_display_battery_time(TimeDelta::from_secs(59)));
        assert!(should_display_battery_time(TimeDelta::from_secs(60)));
        assert!(should_display_battery_time(TimeDelta::from_secs(600)));
        assert!(should_display_battery_time(TimeDelta::from_secs(3600)));
        // Matches the constant in power_utils.rs.
        let max_displayed_battery_time = TimeDelta::from_days(1);
        assert!(should_display_battery_time(max_displayed_battery_time));
        assert!(!should_display_battery_time(
            max_displayed_battery_time + TimeDelta::from_secs(1)
        ));
    }

    // Cases of the port that the C++ tests do not have.

    #[test]
    fn rounded_battery_percent() {
        assert_eq!(get_rounded_battery_percent(0.0), 1);
        assert_eq!(get_rounded_battery_percent(0.4), 1);
        assert_eq!(get_rounded_battery_percent(1.6), 2);
        assert_eq!(get_rounded_battery_percent(99.4), 99);
        assert_eq!(get_rounded_battery_percent(100.0), 100);
        assert_eq!(get_rounded_battery_percent(f64::NAN), 1);
        assert_eq!(get_rounded_battery_percent(1e20), i32::MAX);
    }
}
