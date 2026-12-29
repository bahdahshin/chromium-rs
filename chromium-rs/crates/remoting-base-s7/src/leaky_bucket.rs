// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/leaky_bucket.h` and `remoting/base/leaky_bucket.cc`.
//!
//! A bucket of water that drains at a fixed rate. Drops are added with
//! [`LeakyBucket::refill_or_spill`] and the bucket is refused when it would
//! overflow.
//!
//! The C++ constructor reads `base::TimeTicks::Now()`. This port has no global
//! monotonic clock in `chromium-base`, so [`ticks_now`] reads
//! [`std::time::Instant`] from a fixed origin, which gives the same kind of
//! value.
//!
//! Differences from the C++:
//!
//! - The level is an `i32`, as in C++. The sum of the level and the drops in
//!   [`LeakyBucket::refill_or_spill`] saturates at `i32::MAX`, so it never
//!   wraps around.
//! - The drainage is computed in `i64`, as in C++. The product of the rate and
//!   the elapsed microseconds saturates at the bounds of `i64`.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The monotonic time of this process, with the origin at the first call.
fn ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    let elapsed = origin.elapsed();
    let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// Microseconds in one second, `base::TimeTicks::kMicrosecondsPerSecond`.
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

/// A bucket that drains at a fixed rate. `remoting::LeakyBucket`.
#[derive(Debug)]
pub struct LeakyBucket {
    depth: i32,
    rate: i32,
    // Water level at `level_updated_time`. Updated in `update_level`, which is
    // called by `refill_or_spill` and `update_rate`.
    current_level: i32,
    level_updated_time: TimeTicks,
}

impl LeakyBucket {
    /// `kUnlimitedDepth`: the bucket never refuses drops.
    pub const UNLIMITED_DEPTH: i32 = -1;

    /// `depth` is the depth of the bucket in drops, or [`Self::UNLIMITED_DEPTH`].
    /// `rate` is in drops per second.
    pub fn new(depth: i32, rate: i32) -> Self {
        Self {
            depth,
            rate,
            current_level: 0,
            level_updated_time: ticks_now(),
        }
    }

    /// If the bucket can fit `drops`, adds them and returns true. Otherwise
    /// returns false.
    pub fn refill_or_spill(&mut self, drops: i32, now: TimeTicks) -> bool {
        self.update_level(now);
        let new_level = self.current_level.saturating_add(drops);
        if self.depth >= 0 && new_level > self.depth {
            return false;
        }
        self.current_level = new_level;
        true
    }

    /// Updates the rate.
    pub fn update_rate(&mut self, new_rate: i32, now: TimeTicks) {
        self.update_level(now);
        self.rate = new_rate;
    }

    /// Returns the time when the bucket will be empty. The value may be in the
    /// past. If the rate is zero, the bucket is treated as empty one minute
    /// from its last update, so that the consumer never sees `TimeDelta::MAX`.
    pub fn get_empty_time(&self) -> TimeTicks {
        let time_to_empty = if self.rate != 0 {
            TimeDelta::from_micros(
                MICROSECONDS_PER_SECOND * i64::from(self.current_level) / i64::from(self.rate),
            )
        } else {
            TimeDelta::from_minutes(1)
        };
        self.level_updated_time + time_to_empty
    }

    /// The rate, in drops per second. `int rate()` in C++.
    pub fn rate(&self) -> i32 {
        self.rate
    }

    fn update_level(&mut self, now: TimeTicks) {
        let elapsed_micros = (now - self.level_updated_time).in_micros();
        let drainage_amount =
            i64::from(self.rate).saturating_mul(elapsed_micros) / MICROSECONDS_PER_SECOND;
        let level = i64::from(self.current_level);
        if level < drainage_amount {
            self.current_level = 0;
        } else {
            // With a positive rate the result is not above the old level, so it
            // fits in `i32`. A negative rate can make it larger, and then the
            // value is truncated to 32 bits, as the C++ conversion does.
            self.current_level = (level - drainage_amount) as i32;
        }
        self.level_updated_time = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_time_delta_bucket_is_empty() {
        // A large (but reasonable) time skip must leave the bucket empty, and
        // the empty time must not be in the far future.
        let mut now = ticks_now();
        let rate = 1_000_000;
        let mut bucket = LeakyBucket::new(LeakyBucket::UNLIMITED_DEPTH, rate);

        // Small random amount, should empty very quickly.
        bucket.refill_or_spill(123, now);

        // The amount of drainage is 3000 * rate = 3e9, which overflows a signed
        // 32-bit int. This would be subtracted from the current level, under the
        // old implementation.
        now = now + TimeDelta::from_secs(3000);
        bucket.update_rate(rate, now);

        let empty_time = bucket.get_empty_time();
        assert!(empty_time <= now);
    }

    #[test]
    fn refill_is_refused_when_it_would_overflow_depth() {
        let mut bucket = LeakyBucket::new(10, 0);
        let now = ticks_now();
        assert!(bucket.refill_or_spill(6, now));
        assert!(!bucket.refill_or_spill(5, now));
        assert!(bucket.refill_or_spill(4, now));
    }

    #[test]
    fn unlimited_depth_accepts_any_drops() {
        let mut bucket = LeakyBucket::new(LeakyBucket::UNLIMITED_DEPTH, 0);
        let now = ticks_now();
        assert!(bucket.refill_or_spill(1_000_000, now));
        assert!(bucket.refill_or_spill(1_000_000, now));
    }

    #[test]
    fn empty_time_is_one_minute_when_rate_is_zero() {
        let bucket = LeakyBucket::new(LeakyBucket::UNLIMITED_DEPTH, 0);
        let start = bucket.level_updated_time;
        assert_eq!(bucket.get_empty_time(), start + TimeDelta::from_minutes(1));
    }

    #[test]
    fn empty_time_is_level_over_rate_after_last_update() {
        let mut bucket = LeakyBucket::new(LeakyBucket::UNLIMITED_DEPTH, 100);
        let now = bucket.level_updated_time;
        assert!(bucket.refill_or_spill(250, now));
        let expected = now + TimeDelta::from_secs(2) + TimeDelta::from_micros(500_000);
        assert_eq!(bucket.get_empty_time(), expected);
    }

    #[test]
    fn drains_at_rate_per_second() {
        let mut bucket = LeakyBucket::new(100, 10);
        let start = bucket.level_updated_time;
        assert!(bucket.refill_or_spill(100, start));
        assert!(!bucket.refill_or_spill(1, start));
        // One second later, 10 drops have drained.
        let later = start + TimeDelta::from_secs(1);
        assert!(bucket.refill_or_spill(10, later));
        assert!(!bucket.refill_or_spill(1, later));
    }

    #[test]
    fn update_rate_changes_rate_and_reports_it() {
        let mut bucket = LeakyBucket::new(LeakyBucket::UNLIMITED_DEPTH, 5);
        assert_eq!(bucket.rate(), 5);
        let now = bucket.level_updated_time;
        bucket.update_rate(42, now);
        assert_eq!(bucket.rate(), 42);
    }
}
