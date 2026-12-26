// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/util/progress_sampler.h` and `progress_sampler.cc`.
//!
//! `AddSample(value)` reads the wall clock in C++. Here the same is done by
//! `add_sample`, and `add_sample_at` takes the timestamp, as the private C++
//! overload does.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

/// The wall-clock time, as `base::Time::Now()`, with microsecond precision.
fn wall_clock_now() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_unix_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `ProgressSampler::Sample`: a value of the progress at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    timestamp: Time,
    value: i64,
}

/// `updater::ProgressSampler`: estimates the time that is left, from the
/// progress samples that are in the sampled time range.
#[derive(Debug)]
pub struct ProgressSampler {
    sample_time_range: TimeDelta,
    minimum_range_required: TimeDelta,
    samples: VecDeque<Sample>,
}

impl ProgressSampler {
    /// `ProgressSampler(sample_time_range, minimum_range_required)`.
    ///
    /// # Panics
    ///
    /// Panics if `minimum_range_required` is not positive, as the `CHECK` in
    /// C++ does.
    pub fn new(sample_time_range: TimeDelta, minimum_range_required: TimeDelta) -> Self {
        assert!(
            minimum_range_required > TimeDelta::ZERO,
            "minimum_range_required must be positive"
        );
        Self {
            sample_time_range,
            minimum_range_required,
            samples: VecDeque::new(),
        }
    }

    /// `AddSample(sample_value)`, with the current time.
    pub fn add_sample(&mut self, sample_value: i64) {
        self.add_sample_at(wall_clock_now(), sample_value);
    }

    /// `GetRemainingTime(total)`: the time until the progress reaches `total`,
    /// or `None` if there is not enough data, or `total` is zero.
    pub fn get_remaining_time(&mut self, total: i64) -> Option<TimeDelta> {
        if total == 0 || !self.has_enough_samples() {
            return None;
        }
        let current = self.samples.back()?.value;
        if total < current {
            return None;
        }
        if total == current {
            return Some(TimeDelta::ZERO);
        }
        let per_ms = self.get_average_speed_per_ms()?;
        if per_ms <= 0.0 {
            return None;
        }
        // The C++ converts the double with `base::Milliseconds(double)`, which
        // truncates to microseconds.
        let remaining_ms = ((total - current) as f64 + per_ms - 1.0) / per_ms;
        Some(TimeDelta::from_micros((remaining_ms * 1000.0) as i64))
    }

    /// `AddSample(timestamp, sample_value)`. A sample that goes back in value or
    /// time clears the samples, and is not kept.
    fn add_sample_at(&mut self, timestamp: Time, sample_value: i64) {
        if let Some(last) = self.samples.back() {
            if sample_value < last.value || timestamp < last.timestamp {
                self.reset();
                return;
            }
        }
        self.samples.push_back(Sample {
            timestamp,
            value: sample_value,
        });
        while let (Some(back), Some(front)) = (self.samples.back(), self.samples.front()) {
            if back.timestamp - front.timestamp > self.sample_time_range && self.samples.len() > 2 {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }

    fn has_enough_samples(&self) -> bool {
        if self.samples.len() < 2 {
            return false;
        }
        match (self.samples.back(), self.samples.front()) {
            (Some(back), Some(front)) => {
                back.timestamp - front.timestamp > self.minimum_range_required
            }
            _ => false,
        }
    }

    /// The average speed in value per millisecond, if there are enough samples.
    fn get_average_speed_per_ms(&self) -> Option<f64> {
        if !self.has_enough_samples() {
            return None;
        }
        let back = self.samples.back()?;
        let front = self.samples.front()?;
        let time_diff = back.timestamp - front.timestamp;
        Some((back.value - front.value) as f64 / time_diff.in_millis() as f64)
    }

    fn reset(&mut self) {
        self.samples.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples() {
        // Create a sampler that keep samples within last 500ms and calculates
        // average progress only if minimum time range 100ms is reached.
        let mut progress_sampler =
            ProgressSampler::new(TimeDelta::from_millis(500), TimeDelta::from_millis(100));
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(15000).is_none());

        let start_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        progress_sampler.add_sample_at(start_time, 100);
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(15000).is_none());

        // Minimum time range 100ms has not been reached yet.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_millis(20), 200);
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(15000).is_none());

        // Samples in queue: [(0, 100), (20, 200), (200, 300)].
        // Average speed: (300-100) / (200-0) = 1.
        // Time remaining: (15000-300)/1 = 14700.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_millis(200), 300);
        assert!(progress_sampler.has_enough_samples());
        assert_eq!(progress_sampler.get_average_speed_per_ms(), Some(1.0));
        assert_eq!(
            progress_sampler
                .get_remaining_time(15000)
                .map(TimeDelta::in_millis),
            Some(14700)
        );

        // The first sample value was added at timeline 0 is now out of
        // range (500ms) and thus discarded.
        // Samples in queue now: [(20, 200), (200, 300), (520, 1200)].
        // Average speed: (1200-200) / (520-20) = 2.
        // Time remaining: (15000-1200)/2 = 6900.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_millis(520), 1200);
        assert_eq!(progress_sampler.get_average_speed_per_ms(), Some(2.0));
        assert_eq!(
            progress_sampler
                .get_remaining_time(15000)
                .map(TimeDelta::in_millis),
            Some(6900)
        );
    }

    #[test]
    fn percentage_range() {
        // Create a sampler that keep samples within last 5s and calculates average
        // progress only if minimum time range 1s is reached.
        let mut progress_sampler =
            ProgressSampler::new(TimeDelta::from_secs(5), TimeDelta::from_secs(1));
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(100).is_none());

        let start_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        progress_sampler.add_sample_at(start_time, 25);
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(100).is_none());

        // Minimum time range 1s has not been reached yet.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_secs_f64(0.2), 30);
        assert!(!progress_sampler.has_enough_samples());
        assert!(progress_sampler.get_remaining_time(100).is_none());

        // Samples in queue: [(0, 25), (200, 30), (2000, 35)].
        // Average speed: (35-25) / (2000-0) = 0.005.
        // Time remaining: (100-35+0.005-1) / 0.005 = 12800.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_secs(2), 35);
        assert!(progress_sampler.has_enough_samples());
        assert_eq!(progress_sampler.get_average_speed_per_ms(), Some(0.005));
        assert_eq!(
            progress_sampler
                .get_remaining_time(100)
                .map(TimeDelta::in_millis),
            Some(12800)
        );

        // The first sample value was added at timeline 0 is now out of range (5s) and
        // thus discarded. Samples in queue now: [(200, 30), (2000, 35), (5200, 60)].
        // Average speed: (60-30) / (5200-200) = 0.006.
        // Time remaining: (100-60+0.006-1) / 0.006 = 6501.
        progress_sampler.add_sample_at(start_time + TimeDelta::from_secs_f64(5.2), 60);
        assert_eq!(progress_sampler.get_average_speed_per_ms(), Some(0.006));
        assert_eq!(
            progress_sampler
                .get_remaining_time(100)
                .map(TimeDelta::in_millis),
            Some(6501)
        );
    }
}
