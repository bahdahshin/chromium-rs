// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/power/ml/recent_events_counter.{h,cc}`: counts the
//! events of the last `duration` with a ring of buckets.
//!
//! ## Differences from the C++
//! - The `CHECK`s become `assert!`s, with a `# Panics` note on each method.
//! - `TimeDelta` has no division, remainder or multiplication by an integer
//!   in `chromium_base::time`: the operations are written here, with the
//!   C++ rules (truncating integer division, remainder with the sign of the
//!   dividend, and the ratio of two deltas as `f64`).

use chromium_base::time::TimeDelta;

/// `TimeDelta / int`: truncating division of the microseconds.
fn divide_by_count(delta: TimeDelta, count: i64) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros() / count)
}

/// `TimeDelta % TimeDelta`: the remainder with the sign of the dividend.
fn remainder(delta: TimeDelta, divisor: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros() % divisor.in_micros())
}

/// `base::ClampFloor(TimeDelta / TimeDelta)`: the ratio of two deltas as a
/// floor, saturated to `int`.
fn clamp_floor_ratio(numerator: TimeDelta, denominator: TimeDelta) -> i32 {
    let ratio = numerator.in_micros() as f64 / denominator.in_micros() as f64;
    // `as` saturates, and maps NaN to 0, as `base::ClampFloor` does.
    ratio.floor() as i32
}

/// `RecentEventsCounter`.
pub struct RecentEventsCounter {
    /// The length of time that events should be recorded.
    duration: TimeDelta,
    /// The number of buckets to use to record the events.
    num_buckets: i32,
    /// The number of events in each bucket.
    event_count: Vec<i32>,
    /// The index of the first bucket. `event_count` is a circular array.
    first_bucket_index: i32,
    /// The starting time of the first bucket.
    first_bucket_time: TimeDelta,
    /// The duration of each bucket.
    bucket_duration: TimeDelta,
    /// The latest timedelta that has been logged.
    latest: TimeDelta,
}

impl RecentEventsCounter {
    /// Counts events for a time period of length `duration` using
    /// `num_buckets` buckets.
    ///
    /// # Panics
    ///
    /// Panics unless `num_buckets` is positive and `duration` is exactly
    /// `num_buckets` buckets long.
    pub fn new(duration: TimeDelta, num_buckets: i32) -> Self {
        assert!(num_buckets > 0, "num_buckets must be positive");
        let bucket_duration = divide_by_count(duration, i64::from(num_buckets));
        assert!(
            duration == bucket_duration.mul(i64::from(num_buckets)),
            "duration must be a whole number of buckets"
        );
        Self {
            duration,
            num_buckets,
            event_count: vec![0; num_buckets as usize],
            first_bucket_index: 0,
            first_bucket_time: TimeDelta::default(),
            bucket_duration,
            latest: TimeDelta::default(),
        }
    }

    /// Logs an event at `timestamp`. Events before the first bucket are
    /// dropped. `timestamp` cannot be negative.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is negative.
    pub fn log(&mut self, timestamp: TimeDelta) {
        if timestamp < self.first_bucket_time {
            // This event is too old to log.
            return;
        }

        self.latest = self.latest.max(timestamp);

        let bucket_index = self.get_bucket_index(timestamp);

        if timestamp < self.first_bucket_time + self.duration {
            // The event is within the current time window so increment the
            // bucket.
            self.event_count[bucket_index as usize] += 1;
            return;
        }

        if timestamp >= self.first_bucket_time + self.duration.mul(2) {
            // The event is later than the current window for the existing
            // data, by MORE than `duration`: zero all the buckets.
            self.event_count.iter_mut().for_each(|count| *count = 0);
        } else {
            // The event is later than the current window for the existing
            // data, by LESS than `duration`: zero the buckets between the old
            // `first_bucket_index` and this event's `bucket_index`.
            let mut i = self.first_bucket_index;
            while i != bucket_index {
                self.event_count[i as usize] = 0;
                i = (i + 1) % self.num_buckets;
            }
        }

        self.event_count[bucket_index as usize] = 1;
        self.first_bucket_index = (bucket_index + 1) % self.num_buckets;

        // Move the first bucket time such that `bucket_index` is the last
        // bucket in the period [first_bucket_time, first_bucket_time +
        // duration).
        self.first_bucket_time = timestamp - remainder(timestamp, self.bucket_duration)
            + self.bucket_duration
            - self.duration;
    }

    /// Returns the count of events reported in the `duration` preceding `now`.
    /// `now` must be at least as late as any timestamp passed to `log`.
    ///
    /// # Panics
    ///
    /// Panics if `now` is earlier than the latest logged timestamp.
    pub fn get_total(&self, now: TimeDelta) -> i32 {
        assert!(
            now >= self.latest,
            "now must not be before the latest event"
        );

        if now >= self.first_bucket_time + self.duration.mul(2) {
            return 0;
        }

        let mut total = 0;
        let start = self
            .first_bucket_time
            .max(now - self.duration + self.bucket_duration);
        let end = now.min(self.first_bucket_time + self.duration - self.bucket_duration);
        let end_index = self.get_bucket_index(end);
        let mut i = self.get_bucket_index(start);
        while i != end_index {
            total += self.event_count[i as usize];
            i = (i + 1) % self.num_buckets;
        }
        total += self.event_count[end_index as usize];
        total
    }

    /// Returns the index of the bucket that contains `timestamp`.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is negative.
    fn get_bucket_index(&self, timestamp: TimeDelta) -> i32 {
        assert!(
            timestamp >= TimeDelta::default(),
            "timestamp must not be negative"
        );
        let index = clamp_floor_ratio(remainder(timestamp, self.duration), self.bucket_duration);
        assert!(
            index >= 0 && index < self.num_buckets,
            "bucket index out of range"
        );
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `base::Minutes(x)` for a fractional count, with the C++ rule that a
    /// `double` times a `TimeDelta` truncates the product.
    fn minutes(x: f64) -> TimeDelta {
        TimeDelta::from_micros((60_000_000.0 * x) as i64)
    }

    fn minute() -> TimeDelta {
        TimeDelta::from_minutes(1)
    }

    #[test]
    fn time_test() {
        let minute = minute();
        let mut counter = RecentEventsCounter::new(TimeDelta::from_hours(1), 60);
        assert_eq!(counter.get_total(minute), 0);
        counter.log(minute.mul(5));
        assert_eq!(counter.get_total(minute.mul(10)), 1);
        counter.log(minute.mul(5));
        assert_eq!(counter.get_total(minute.mul(10)), 2);
        counter.log(minutes(25.4));
        assert_eq!(counter.get_total(minute.mul(30)), 3);
        assert_eq!(counter.get_total(minute.mul(70)), 1);
        // Event at 25.4 minutes is counted 59 minutes later.
        assert_eq!(counter.get_total(minutes(84.4)), 1);
        // Event at 25.4 minutes is not counted 59.7 minutes later at 85.1
        // minutes. An event logged at 85.1 minutes would wipe out the event at
        // 25.4 minutes, so the event at 25.4 minutes cannot be counted to
        // ensure consistency.
        assert_eq!(counter.get_total(minutes(85.1)), 0);
        counter.log(minute.mul(75));
        assert_eq!(counter.get_total(minute.mul(80)), 2);
        assert_eq!(counter.get_total(minute.mul(90)), 1);
        // Overwrite the 25.4 minute logging.
        counter.log(minutes(85.1));
        assert_eq!(counter.get_total(minute.mul(90)), 2);
        counter.log(minute.mul(200));
        assert_eq!(counter.get_total(minute.mul(210)), 1);
        assert_eq!(counter.get_total(minute.mul(300)), 0);
    }

    #[test]
    fn time_test_consecutive_minutes() {
        let minute = minute();
        let mut counter = RecentEventsCounter::new(TimeDelta::from_hours(1), 60);
        for i in 0..59 {
            counter.log(minute.mul(i));
            assert_eq!(counter.get_total(minute.mul(i)), i as i32 + 1);
            assert_eq!(counter.get_total(minutes(i as f64 + 0.5)), i as i32 + 1);
            assert_eq!(counter.get_total(minute.mul(i + 1)), i as i32 + 1);
        }
        for i in 59..122 {
            counter.log(minute.mul(i));
            assert_eq!(counter.get_total(minute.mul(i)), 60);
            assert_eq!(counter.get_total(minutes(i as f64 + 0.5)), 60);
            assert_eq!(counter.get_total(minute.mul(i + 1)), 59);
        }
    }

    #[test]
    fn some_buckets_stale() {
        let minute = minute();
        let mut counter = RecentEventsCounter::new(TimeDelta::from_hours(1), 60);
        // Start with 60 buckets covering [0, 60), with 1 event per bucket.
        for i in 0..60 {
            counter.log(minute.mul(i));
        }
        assert_eq!(counter.get_total(minutes(59.5)), 60);
        // Logging an event at 64 should advance this to [5, 65), with:
        // * 55 buckets covering [5, 60) with 1 event each
        // * 4 buckets covering [60, 64) with 0 events each
        // * 1 bucket covering [64, 65) with 1 event each
        // Total: 56
        counter.log(minute.mul(64));
        assert_eq!(counter.get_total(minutes(64.5)), 56);
    }

    #[test]
    fn all_buckets_stale() {
        let minute = minute();
        let mut counter = RecentEventsCounter::new(TimeDelta::from_hours(1), 60);
        // Start with 60 buckets covering [0, 60), with 1 event per bucket.
        for i in 0..60 {
            counter.log(minute.mul(i));
        }
        assert_eq!(counter.get_total(minutes(59.5)), 60);
        // Logging an event at 124 should advance this to [65, 125), with:
        // * 59 buckets covering [65, 124) with 0 events each
        // * 1 bucket covering [124, 125) with 1 event each
        // Total: 1
        counter.log(minute.mul(124));
        assert_eq!(counter.get_total(minutes(124.5)), 1);
    }
}
