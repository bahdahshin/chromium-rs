// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gin/time_clamper.h` and `gin/time_clamper.cc`.
//!
//! `TimeClamper` reduces the precision of times that JavaScript can read. Each
//! interval of `RESOLUTION_MICROS` has a pseudo-random threshold, so that a
//! time is reported either as the start of its interval or as the next one.
//!
//! ## Differences from the C++
//!
//! - `RESOLUTION_MICROS` is 5, the value for Linux and ChromeOS. The Android
//!   value of 100 is not ported.
//! - The secret of `TimeClamper::new()` comes from the standard library's
//!   `RandomState`, not from `base::RandUint64`.
//! - The arithmetic saturates at the ends of `i64`, so the Rust never panics.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use chromium_base::time::Time;

/// The resolution of the clamped times, in microseconds. `TimeClamper::kResolutionMicros`
/// on Linux and ChromeOS.
pub const RESOLUTION_MICROS: i64 = 5;

/// Clamps times to a coarser resolution, with a per-process secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeClamper {
    secret: u64,
}

impl Default for TimeClamper {
    fn default() -> Self {
        Self::new()
    }
}

impl TimeClamper {
    /// Creates a clamper with a random secret.
    pub fn new() -> Self {
        let secret = RandomState::new().build_hasher().finish();
        Self { secret }
    }

    /// Creates a clamper with a given secret. The C++ uses this only in tests.
    pub fn with_secret(secret: u64) -> Self {
        Self { secret }
    }

    /// Clamps a time to millisecond precision. The result is in milliseconds
    /// since the Unix epoch, which is what JavaScript uses.
    pub fn clamp_to_millis(&self, time: Time) -> i64 {
        // Adding jitter is non-trivial, only use it if necessary.
        let now_micros = (time - Time::UNIX_EPOCH).in_micros();
        let micros = now_micros % 1000;
        // `abs` is necessary for devices with times before the Unix epoch.
        if micros.saturating_abs() + RESOLUTION_MICROS < 1000 {
            return now_micros / 1000;
        }
        self.clamp_time_resolution(now_micros) / 1000
    }

    /// Clamps the time, with microsecond precision. The result is in
    /// milliseconds since the Unix epoch.
    pub fn clamp_to_millis_high_resolution(&self, now: Time) -> f64 {
        let clamped_time = self.clamp_time_resolution((now - Time::UNIX_EPOCH).in_micros());
        clamped_time as f64 / 1000.0
    }

    fn clamp_time_resolution(&self, time_micros: i64) -> i64 {
        if time_micros < 0 {
            return self
                .clamp_time_resolution_positive_value(time_micros.saturating_neg())
                .saturating_neg();
        }
        self.clamp_time_resolution_positive_value(time_micros)
    }

    fn clamp_time_resolution_positive_value(&self, time_micros: i64) -> i64 {
        // For each clamped time interval, compute a pseudo-random transition
        // threshold. The reported time is either the start of the interval or
        // the next one, depending on which side of the threshold the time is.
        let interval = time_micros / RESOLUTION_MICROS;
        let clamped_time_micros = interval * RESOLUTION_MICROS;
        let tick_threshold = self.threshold_for(clamped_time_micros);
        if time_micros - clamped_time_micros < tick_threshold {
            return clamped_time_micros;
        }
        clamped_time_micros.saturating_add(RESOLUTION_MICROS)
    }

    fn threshold_for(&self, clamped_time: i64) -> i64 {
        // A random value between 0 and RESOLUTION_MICROS. The distribution is
        // not necessarily equal, but it is good enough. The division avoids
        // floating-point arithmetic and integer overflow.
        let random_value = murmur_hash3((clamped_time as u64) ^ self.secret);
        let divisor = u64::MAX / RESOLUTION_MICROS as u64;
        // `random_value / divisor` is at most RESOLUTION_MICROS, so the cast
        // cannot wrap.
        let quotient = (random_value / divisor) as i64;
        quotient.min(RESOLUTION_MICROS)
    }
}

fn murmur_hash3(mut value: u64) -> u64 {
    value ^= value >> 33;
    value = value.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    value ^= value >> 33;
    value = value.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    value ^= value >> 33;
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn epoch_plus(delta: TimeDelta) -> Time {
        Time::UNIX_EPOCH + delta
    }

    #[test]
    fn current_clock_time_milliseconds() {
        let clamper = TimeClamper::with_secret(1);
        assert_eq!(0, clamper.clamp_to_millis(Time::UNIX_EPOCH));
        // 1 us after the Unix epoch should round to 0.
        let time = epoch_plus(TimeDelta::from_micros(1));
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time =
            epoch_plus(TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS - 1));
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time = epoch_plus(TimeDelta::from_millis(1));
        assert_eq!(1, clamper.clamp_to_millis(time));
    }

    #[test]
    fn current_clock_time_milliseconds_threshold() {
        // This test assumes a time clamp of 5. If the clamp changes the time
        // values will need to be adjusted.
        assert_eq!(5, RESOLUTION_MICROS);
        let clamper = TimeClamper::with_secret(1);
        let time =
            epoch_plus(TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS));
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time = epoch_plus(
            TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS)
                + TimeDelta::from_micros(1),
        );
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time = epoch_plus(
            TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS)
                + TimeDelta::from_micros(2),
        );
        assert_eq!(1, clamper.clamp_to_millis(time));
    }

    #[test]
    fn current_clock_time_milliseconds_threshold_negative() {
        // This test assumes a time clamp of 5. If the clamp changes the time
        // values will need to be adjusted.
        assert_eq!(5, RESOLUTION_MICROS);
        let clamper = TimeClamper::with_secret(1);
        let time =
            epoch_plus(TimeDelta::from_millis(-1) + TimeDelta::from_micros(RESOLUTION_MICROS));
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time = epoch_plus(
            TimeDelta::from_millis(-1) + TimeDelta::from_micros(RESOLUTION_MICROS)
                - TimeDelta::from_micros(1),
        );
        assert_eq!(0, clamper.clamp_to_millis(time));
        let time = epoch_plus(
            TimeDelta::from_millis(-1) + TimeDelta::from_micros(RESOLUTION_MICROS)
                - TimeDelta::from_micros(2),
        );
        assert_eq!(-1, clamper.clamp_to_millis(time));
    }

    #[test]
    fn current_clock_time_milliseconds_high_resolution() {
        let clamper = TimeClamper::with_secret(1);
        assert_eq!(
            0.0,
            clamper.clamp_to_millis_high_resolution(Time::UNIX_EPOCH)
        );
        let time = epoch_plus(TimeDelta::from_micros(1));
        assert_eq!(0.0, clamper.clamp_to_millis_high_resolution(time));
        let time = epoch_plus(TimeDelta::from_micros(RESOLUTION_MICROS));
        assert_eq!(0.005, clamper.clamp_to_millis_high_resolution(time));
        let time =
            epoch_plus(TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS - 1));
        assert_eq!(0.995, clamper.clamp_to_millis_high_resolution(time));
        let time =
            epoch_plus(TimeDelta::from_millis(1) - TimeDelta::from_micros(RESOLUTION_MICROS - 3));
        assert_eq!(1.0, clamper.clamp_to_millis_high_resolution(time));
        let time = epoch_plus(TimeDelta::from_millis(1));
        assert_eq!(1.0, clamper.clamp_to_millis_high_resolution(time));
        let time = epoch_plus(TimeDelta::from_millis(1) + TimeDelta::from_micros(1));
        assert_eq!(1.005, clamper.clamp_to_millis_high_resolution(time));
    }
}
