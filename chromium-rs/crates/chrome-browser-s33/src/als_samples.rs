// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/auto_screen_brightness/als_samples.{h,cc}`.
//!
//! The buffer keeps the ambient light samples that are younger than a horizon.
//! The time of each call is passed in as `now`, as in the C++.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The average and the standard deviation of the ambient light, in lux.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AlsAvgStdDev {
    pub avg: f64,
    pub stddev: f64,
}

/// One ambient light sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub lux: f64,
    pub sample_time: TimeTicks,
}

/// A buffer of the samples younger than `horizon`.
#[derive(Debug)]
pub struct AmbientLightSampleBuffer {
    horizon: TimeDelta,
    samples: VecDeque<Sample>,
}

impl AmbientLightSampleBuffer {
    /// Constructs a buffer that keeps samples younger than `horizon`.
    ///
    /// # Panics
    ///
    /// Panics if `horizon` is zero, as the C++ CHECK does.
    pub fn new(horizon: TimeDelta) -> Self {
        assert!(
            horizon.in_micros() != 0,
            "the horizon of the ALS samples is zero"
        );
        Self {
            horizon,
            samples: VecDeque::new(),
        }
    }

    /// Adds `sample` and discards the samples that are now too old.
    pub fn save_to_buffer(&mut self, sample: Sample) {
        self.samples.push_back(sample);
        self.prune(sample.sample_time);
    }

    /// Clears all the samples.
    pub fn clear_buffer(&mut self) {
        self.samples.clear();
    }

    /// The average and the standard deviation of the samples, after discarding
    /// the old ones. `None` if there are no valid samples.
    pub fn average_ambient_with_std_dev(&mut self, now: TimeTicks) -> Option<AlsAvgStdDev> {
        self.prune(now);
        if self.samples.is_empty() {
            return None;
        }
        let count = self.samples.len() as f64;
        let mut avg = 0.0;
        let mut stddev = 0.0;
        for sample in &self.samples {
            avg += sample.lux;
            stddev += sample.lux * sample.lux;
        }
        avg /= count;
        Some(AlsAvgStdDev {
            avg,
            stddev: (stddev / count - avg * avg).sqrt(),
        })
    }

    /// The number of samples within the horizon of `now`.
    pub fn number_of_samples(&mut self, now: TimeTicks) -> usize {
        self.prune(now);
        self.samples.len()
    }

    /// The number of samples, without pruning.
    pub fn number_of_samples_for_testing(&self) -> usize {
        self.samples.len()
    }

    /// Removes the samples whose time is at most `now` minus the horizon.
    fn prune(&mut self, now: TimeTicks) {
        while let Some(front) = self.samples.front() {
            if now - front.sample_time < self.horizon {
                return;
            }
            self.samples.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock that starts at the origin and moves only when the test says so,
    /// as `base::SimpleTestTickClock`.
    struct TestTickClock {
        now: TimeTicks,
    }

    impl TestTickClock {
        fn new() -> Self {
            Self {
                now: TimeTicks::default(),
            }
        }
        fn advance(&mut self, delta: TimeDelta) {
            self.now = self.now + delta;
        }
        fn now_ticks(&self) -> TimeTicks {
            self.now
        }
    }

    /// `EXPECT_DOUBLE_EQ`: equal within 4 units in the last place.
    fn assert_double_eq(actual: f64, expected: f64) {
        // Maps the bit pattern of a double to an integer that is ordered like
        // the doubles, so that the distance between two of them counts units
        // in the last place.
        fn ordered(value: f64) -> i64 {
            let bits = value.to_bits() as i64;
            if bits < 0 {
                i64::MIN - bits
            } else {
                bits
            }
        }
        assert!(
            ordered(actual).abs_diff(ordered(expected)) <= 4,
            "{actual} is not equal to {expected}"
        );
    }

    /// `CheckAverageAndStdDev`: the same arithmetic as the C++.
    fn check_average_and_std_dev(result: AlsAvgStdDev, expected_data: &[f64]) {
        let count = expected_data.len();
        assert_ne!(count, 0);
        let mut expected_avg = 0.0;
        let mut expected_stddev = 0.0;
        for i in expected_data {
            expected_avg += i;
            expected_stddev += i * i;
        }
        expected_avg /= count as f64;
        expected_stddev = (expected_stddev / count as f64 - expected_avg * expected_avg).sqrt();
        assert_double_eq(result.avg, expected_avg);
        assert_double_eq(result.stddev, expected_stddev);
    }

    fn sample(lux: f64, clock: &TestTickClock) -> Sample {
        Sample {
            lux,
            sample_time: clock.now_ticks(),
        }
    }

    /// `AmbientLightSampleBufferTest.Basic`.
    #[test]
    fn basic() {
        let mut clock = TestTickClock::new();
        let mut buffer = AmbientLightSampleBuffer::new(TimeDelta::from_secs(5));
        let mut expected_data = Vec::new();
        for i in 1..6 {
            clock.advance(TimeDelta::from_secs(1));
            buffer.save_to_buffer(sample(f64::from(i), &clock));
            expected_data.push(f64::from(i));
            assert_eq!(buffer.number_of_samples_for_testing(), i as usize);
            let avg_std = buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap();
            check_average_and_std_dev(avg_std, &expected_data);
            assert_eq!(buffer.number_of_samples_for_testing(), i as usize);
        }

        // Add another two items that will push out the oldest.
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(10.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 5);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[2.0, 3.0, 4.0, 5.0, 10.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 5);

        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(20.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 5);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[3.0, 4.0, 5.0, 10.0, 20.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 5);

        // Add another item but it doesn't push out the oldest.
        clock.advance(TimeDelta::from_millis(1));
        buffer.save_to_buffer(sample(100.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 6);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[3.0, 4.0, 5.0, 10.0, 20.0, 100.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 6);
    }

    /// `AmbientLightSampleBufferTest.LargeSampleTimeGap`.
    #[test]
    fn large_sample_time_gap() {
        let mut clock = TestTickClock::new();
        let mut buffer = AmbientLightSampleBuffer::new(TimeDelta::from_secs(5));
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(10.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 1);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[10.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 1);

        // Another sample arrives late enough that the first one is pushed out.
        clock.advance(TimeDelta::from_secs(5));
        buffer.save_to_buffer(sample(20.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 1);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[20.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 1);
    }

    /// `AmbientLightSampleBufferTest.AverageTimeTooLate`.
    #[test]
    fn average_time_too_late() {
        let mut clock = TestTickClock::new();
        let mut buffer = AmbientLightSampleBuffer::new(TimeDelta::from_secs(5));
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(10.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 1);
        check_average_and_std_dev(
            buffer
                .average_ambient_with_std_dev(clock.now_ticks())
                .unwrap(),
            &[10.0],
        );
        assert_eq!(buffer.number_of_samples_for_testing(), 1);

        // When the average is calculated, all samples are too old, so it is None.
        clock.advance(TimeDelta::from_secs(5));
        assert_eq!(buffer.number_of_samples_for_testing(), 1);
        assert_eq!(None, buffer.average_ambient_with_std_dev(clock.now_ticks()));
        assert_eq!(buffer.number_of_samples_for_testing(), 0);
    }

    /// `AmbientLightSampleBufferTest.BufferCleared`.
    #[test]
    fn buffer_cleared() {
        let mut clock = TestTickClock::new();
        let mut buffer = AmbientLightSampleBuffer::new(TimeDelta::from_secs(5));

        // Save two data points and verify.
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(10.0, &clock));
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(20.0, &clock));
        assert_eq!(buffer.number_of_samples_for_testing(), 2);
        let avg_std = buffer
            .average_ambient_with_std_dev(clock.now_ticks())
            .unwrap();
        check_average_and_std_dev(avg_std, &[10.0, 20.0]);

        // Clear the buffer and verify.
        buffer.clear_buffer();
        assert_eq!(buffer.number_of_samples_for_testing(), 0);
        assert_eq!(None, buffer.average_ambient_with_std_dev(clock.now_ticks()));

        // Save two more data points and verify.
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(30.0, &clock));
        clock.advance(TimeDelta::from_secs(1));
        buffer.save_to_buffer(sample(40.0, &clock));
        let avg_std = buffer
            .average_ambient_with_std_dev(clock.now_ticks())
            .unwrap();
        check_average_and_std_dev(avg_std, &[30.0, 40.0]);
    }
}
