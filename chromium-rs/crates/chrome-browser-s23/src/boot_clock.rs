// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/power/ml/boot_clock.{h,cc}`: the time since the system
//! booted.
//!
//! The C++ reads the global time overrides and `clock_gettime(CLOCK_BOOTTIME)`.
//! Here the caller passes the tick clock, whether time is mocked, and the
//! source of the boot time: [`BootTimeSource`]. [`ProcUptime`] is the source
//! for Linux, read from `/proc/uptime`.
//!
//! ## Differences from the C++
//! - `/proc/uptime` has a precision of 10 ms, where `CLOCK_BOOTTIME` has a
//!   precision of 1 ns. The value is read as microseconds rounded down to the
//!   10 ms that the file shows.
//! - The `DCHECK` that the time overrides do not change during the lifetime
//!   of the clock is not needed: the flag is a value, set once in `new`.
//! - The `CHECK` on `clock_gettime` gives `None` instead: see
//!   [`BootClock::get_time_since_boot`].

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// The source of the time since boot: `clock_gettime(CLOCK_BOOTTIME)`.
pub trait BootTimeSource {
    /// The time since boot, or `None` if the source cannot be read.
    fn time_since_boot(&self) -> Option<TimeDelta>;
}

/// `CLOCK_BOOTTIME` on Linux, read from `/proc/uptime`.
pub struct ProcUptime;

impl BootTimeSource for ProcUptime {
    fn time_since_boot(&self) -> Option<TimeDelta> {
        let text = std::fs::read_to_string("/proc/uptime").ok()?;
        parse_uptime(&text)
    }
}

/// Parses the first field of `/proc/uptime`, "seconds.hundredths", into a
/// delta. Any other form gives `None`.
fn parse_uptime(text: &str) -> Option<TimeDelta> {
    let field = text.split_whitespace().next()?;
    let (seconds, hundredths) = match field.split_once('.') {
        Some((seconds, fraction)) => (seconds, fraction),
        None => (field, ""),
    };
    let seconds: i64 = seconds.parse().ok()?;
    if seconds < 0 || hundredths.len() > 2 || !hundredths.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut fraction_micros: i64 = 0;
    for digit in hundredths.bytes().take(2) {
        fraction_micros = fraction_micros * 10 + i64::from(digit - b'0');
    }
    if hundredths.len() == 1 {
        fraction_micros *= 10;
    }
    Some(TimeDelta::from_micros(
        seconds.checked_mul(1_000_000)? + fraction_micros * 10_000,
    ))
}

/// `BootClock`.
pub struct BootClock {
    /// `None` unless time is mocked. When time is mocked, this pretends that
    /// boot happened 5 minutes before the creation of this `BootClock`.
    mock_boot_time: Option<TimeTicks>,
}

impl BootClock {
    /// `BootClock()`. `time_overrides_active` is the C++
    /// `ScopedTimeClockOverrides::overrides_active()`, and `clock` is
    /// `TimeTicks::Now()`.
    pub fn new(clock: &dyn Clock, time_overrides_active: bool) -> Self {
        let mock_boot_time = if time_overrides_active {
            Some(clock.now_ticks() - TimeDelta::from_minutes(5))
        } else {
            None
        };
        Self { mock_boot_time }
    }

    /// `GetTimeSinceBoot()`. With mocked time, it is the time since the mock
    /// boot. Otherwise it is read from `boot_time`, and `None` means that the
    /// source could not be read.
    pub fn get_time_since_boot(
        &self,
        clock: &dyn Clock,
        boot_time: &dyn BootTimeSource,
    ) -> Option<TimeDelta> {
        if let Some(mock_boot_time) = self.mock_boot_time {
            return Some(clock.now_ticks() - mock_boot_time);
        }
        boot_time.time_since_boot()
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use chromium_base::time::TestClock;

    use super::*;

    #[test]
    fn parse_uptime_reads_hundredths() {
        assert_eq!(
            parse_uptime("12345.67 9876.54\n"),
            Some(TimeDelta::from_micros(12_345_670_000))
        );
        assert_eq!(
            parse_uptime("12.5 0.0"),
            Some(TimeDelta::from_micros(12_500_000))
        );
        assert_eq!(
            parse_uptime("3 0.0"),
            Some(TimeDelta::from_micros(3_000_000))
        );
        assert_eq!(parse_uptime("x.y"), None);
        assert_eq!(parse_uptime(""), None);
    }

    #[test]
    fn basic() {
        // The real boot-time source, with a real sleep, as the C++ test.
        let clock = TestClock::default();
        let boot_clock = BootClock::new(&clock, false);
        let sleep_duration = TimeDelta::from_millis(10);
        let init_time_since_boot = boot_clock
            .get_time_since_boot(&clock, &ProcUptime)
            .expect("boot time");
        assert!(init_time_since_boot >= TimeDelta::default());
        let expected_end_time_since_boot = init_time_since_boot + sleep_duration;
        thread::sleep(Duration::from_millis(10));
        let end = boot_clock
            .get_time_since_boot(&clock, &ProcUptime)
            .expect("boot time");
        assert!(end >= expected_end_time_since_boot);
    }

    #[test]
    fn under_mock_time() {
        let clock = TestClock::default();
        let boot_clock = BootClock::new(&clock, true);
        let mock_sleep_duration = TimeDelta::from_secs(200);
        let init_time_since_boot = boot_clock
            .get_time_since_boot(&clock, &ProcUptime)
            .expect("mocked time");
        assert!(init_time_since_boot >= TimeDelta::default());
        let expected_end_time_since_boot = init_time_since_boot + mock_sleep_duration;
        clock.advance(mock_sleep_duration);
        assert_eq!(
            boot_clock.get_time_since_boot(&clock, &ProcUptime),
            Some(expected_end_time_since_boot)
        );
    }
}
