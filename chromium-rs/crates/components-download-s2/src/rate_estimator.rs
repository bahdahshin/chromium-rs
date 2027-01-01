// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/common/rate_estimator.h` and
//! `components/download/internal/common/rate_estimator.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::system_clock::now_ticks;

const DEFAULT_BUCKET_TIME_SECONDS: i64 = 1;
const DEFAULT_NUM_BUCKETS: usize = 10;

/// `download::RateEstimator`: counts per second over a window of buckets.
#[derive(Debug, Clone)]
pub struct RateEstimator {
    history: Vec<u32>,
    bucket_time: TimeDelta,
    oldest_index: usize,
    bucket_count: usize,
    oldest_time: TimeTicks,
}

impl Default for RateEstimator {
    fn default() -> Self {
        Self::new()
    }
}

impl RateEstimator {
    /// `RateEstimator()`: ten buckets of one second, starting now.
    pub fn new() -> Self {
        Self::with_buckets(
            TimeDelta::from_secs(DEFAULT_BUCKET_TIME_SECONDS),
            DEFAULT_NUM_BUCKETS,
            now_ticks(),
        )
    }

    /// `RateEstimator(bucket_time, num_buckets, now)`.
    ///
    /// # Panics
    ///
    /// Panics if `bucket_time` is less than one second, or if `num_buckets` is
    /// zero. The C++ divides by these values, so it cannot work with them.
    pub fn with_buckets(bucket_time: TimeDelta, num_buckets: usize, now: TimeTicks) -> Self {
        assert!(
            bucket_time.in_secs() > 0,
            "bucket_time must be at least one second"
        );
        assert!(num_buckets > 0, "num_buckets must be positive");
        let mut estimator = Self {
            history: vec![0; num_buckets],
            bucket_time,
            oldest_index: 0,
            bucket_count: 1,
            oldest_time: now,
        };
        estimator.reset_buckets(now);
        estimator
    }

    /// `Increment(count)`: adds `count` at the current time.
    pub fn increment(&mut self, count: u32) {
        self.increment_at(count, now_ticks());
    }

    /// `Increment(count, now)`: adds `count` at the time `now`.
    pub fn increment_at(&mut self, count: u32, now: TimeTicks) {
        self.clear_old_buckets(now);
        let seconds_since_oldest = (now - self.oldest_time).in_secs();
        debug_assert!(seconds_since_oldest >= 0);
        let delta_buckets = seconds_since_oldest / self.bucket_time.in_secs();
        debug_assert!(delta_buckets >= 0);
        let len = self.history.len();
        let current_index = (self.oldest_index + delta_buckets as usize) % len;
        if let Some(bucket) = self.history.get_mut(current_index) {
            *bucket = bucket.wrapping_add(count);
        }
    }

    /// `GetCountPerSecond()`: the rate at the current time.
    pub fn get_count_per_second(&mut self) -> u64 {
        self.get_count_per_second_at(now_ticks())
    }

    /// `GetCountPerSecond(now)`. It takes `&mut self` because the C++ const
    /// method clears the old buckets, which changes the state.
    pub fn get_count_per_second_at(&mut self, now: TimeTicks) -> u64 {
        self.clear_old_buckets(now);
        // The total is not checked for overflow. If it wraps, the estimate is
        // off, but it is still valid.
        let len = self.history.len();
        let mut total_count: u64 = 0;
        for i in 0..self.bucket_count {
            let index = (self.oldest_index + i) % len;
            total_count += u64::from(self.history.get(index).copied().unwrap_or(0));
        }
        let bucket_seconds = self.bucket_time.in_secs() as u64;
        // The C++ divides here too. The divisor is at least one, unless the
        // product wraps around to zero, which gives no estimate.
        let divisor = (self.bucket_count as u64).wrapping_mul(bucket_seconds);
        total_count.checked_div(divisor).unwrap_or(0)
    }

    fn clear_old_buckets(&mut self, now: TimeTicks) {
        let seconds_since_oldest = (now - self.oldest_time).in_secs();
        let delta_buckets = seconds_since_oldest / self.bucket_time.in_secs();

        // It is possible, although unlikely, for TimeTicks to roll over. If so,
        // reset the history.
        if delta_buckets < 0 {
            self.reset_buckets(now);
            return;
        }

        let len = self.history.len();
        let delta_index = delta_buckets as usize;

        // Within the current window: keep the existing data.
        if delta_index < len {
            self.bucket_count = delta_index + 1;
            return;
        }

        // All history is too stale: clear all the buckets.
        let extra_buckets = delta_index - len + 1;
        if extra_buckets > len {
            self.reset_buckets(now);
            return;
        }

        // Clear out the stale buckets of the history.
        self.bucket_count = len;
        for _ in 0..extra_buckets {
            if let Some(bucket) = self.history.get_mut(self.oldest_index) {
                *bucket = 0;
            }
            self.oldest_index = (self.oldest_index + 1) % len;
            self.oldest_time = self.oldest_time + self.bucket_time;
        }
    }

    fn reset_buckets(&mut self, now: TimeTicks) {
        self.history.iter_mut().for_each(|bucket| *bucket = 0);
        self.oldest_index = 0;
        self.bucket_count = 1;
        self.oldest_time = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_secs(seconds))
    }

    #[test]
    fn counts_within_one_bucket() {
        let mut estimator = RateEstimator::with_buckets(TimeDelta::from_secs(1), 4, at(0));
        estimator.increment_at(10, at(0));
        estimator.increment_at(5, at(0));
        assert_eq!(estimator.get_count_per_second_at(at(0)), 15);
    }

    #[test]
    fn averages_over_the_buckets_in_the_window() {
        let mut estimator = RateEstimator::with_buckets(TimeDelta::from_secs(1), 4, at(0));
        estimator.increment_at(10, at(0));
        estimator.increment_at(30, at(1));
        // Two buckets in the window: 40 counts over two seconds.
        assert_eq!(estimator.get_count_per_second_at(at(1)), 20);
    }

    #[test]
    fn stale_buckets_are_dropped() {
        let mut estimator = RateEstimator::with_buckets(TimeDelta::from_secs(1), 2, at(0));
        estimator.increment_at(100, at(0));
        // Far beyond the window: everything is cleared.
        assert_eq!(estimator.get_count_per_second_at(at(100)), 0);
    }

    #[test]
    fn time_going_backwards_resets_the_history() {
        let mut estimator = RateEstimator::with_buckets(TimeDelta::from_secs(1), 3, at(10));
        estimator.increment_at(7, at(10));
        assert_eq!(estimator.get_count_per_second_at(at(5)), 0);
    }

    #[test]
    fn default_has_ten_one_second_buckets() {
        let estimator = RateEstimator::new();
        assert_eq!(estimator.history.len(), 10);
        assert_eq!(estimator.bucket_time, TimeDelta::from_secs(1));
    }

    #[test]
    #[should_panic]
    fn bucket_time_under_a_second_panics() {
        let _ = RateEstimator::with_buckets(TimeDelta::from_millis(500), 4, at(0));
    }
}
