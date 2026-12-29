// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/file_manager/speedometer.{h,cc}`.
//!
//! [`Speedometer`] estimates the time that a file operation still needs, from
//! samples of the bytes that were processed. The C++ reads `TimeTicks::Now()`
//! globally; here the clock is a parameter, so that the tests can move it.
//!
//! The C++ `base::RingBuffer<Sample, 20>` keeps the 20 most recent samples in
//! time order. This port keeps the same samples in a `VecDeque` with the same
//! capacity, which gives the same iteration order and sample count.

use std::collections::VecDeque;

use chromeos_ash_s11::default_clock::DefaultClock;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `Speedometer::kMaxSamples` in the C++ `RingBuffer<Sample, 20>`.
const MAX_SAMPLES: usize = 20;

/// The minimum time between two samples that are kept, in seconds.
const MIN_SAMPLE_INTERVAL_SECS: i64 = 3;

/// `Speedometer::Sample`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    /// Time when the sample was created.
    time: TimeTicks,
    /// Total bytes processed up to this point in time.
    bytes: i64,
}

/// `file_manager::Speedometer`, generic over its clock.
#[derive(Debug)]
pub struct Speedometer<C: Clock = DefaultClock> {
    clock: C,
    /// The expected total number of bytes, which will be reached when the task
    /// finishes.
    total_bytes: i64,
    /// The 20 most recent samples, the oldest first.
    samples: VecDeque<Sample>,
}

impl<C: Clock> Speedometer<C> {
    /// The constructor, which takes the clock that [`Update`](Self::update)
    /// and [`get_remaining_time`](Self::get_remaining_time) read.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            total_bytes: 0,
            samples: VecDeque::with_capacity(MAX_SAMPLES),
        }
    }

    /// `SetTotalBytes`: sets the expected total number of bytes. A new value
    /// clears the samples.
    pub fn set_total_bytes(&mut self, total_bytes: i64) {
        if total_bytes != self.total_bytes {
            debug_assert!(total_bytes >= 0);
            // The goalposts are moving. Throw away the current samples.
            self.samples.clear();
            self.total_bytes = total_bytes;
        }
    }

    /// `GetSampleCount`: the number of samples currently kept.
    pub fn get_sample_count(&self) -> usize {
        self.samples.len()
    }

    /// `GetRemainingTime`: the projected remaining time. It can be negative,
    /// or [`TimeDelta::MAX`] when there are not enough samples yet.
    pub fn get_remaining_time(&self) -> TimeDelta {
        let Some(first) = self.samples.front().copied() else {
            return TimeDelta::MAX;
        };
        let n = self.samples.len();
        if n < 2 {
            return TimeDelta::MAX;
        }

        let mut average_bytes = 0.0_f64;
        let mut average_time = 0.0_f64;
        for sample in self.samples.iter().skip(1) {
            debug_assert!(sample.bytes >= first.bytes);
            average_bytes += (sample.bytes - first.bytes) as f64;
            debug_assert!(sample.time > first.time);
            average_time += (sample.time - first.time).in_secs_f64();
        }
        average_bytes /= n as f64;
        average_time /= n as f64;
        debug_assert!(average_bytes <= (self.total_bytes - first.bytes) as f64);

        let mut variance_time = 0.0_f64;
        let mut covariance_time_bytes = 0.0_f64;
        for sample in self.samples.iter() {
            let time_diff = (sample.time - first.time).in_secs_f64() - average_time;
            variance_time += time_diff * time_diff;
            covariance_time_bytes +=
                time_diff * ((sample.bytes - first.bytes) as f64 - average_bytes);
        }

        // Speed is the slope of the linear interpolation in bytes per second.
        let speed = covariance_time_bytes / variance_time;
        debug_assert!(
            speed.is_nan() || speed >= 0.0,
            "speed = {speed}, variance_time = {variance_time}, covariance_time_bytes = {covariance_time_bytes}"
        );
        if speed.is_nan() || speed <= 0.0 {
            return TimeDelta::MAX;
        }

        // The linear interpolation goes through (average_time, average_bytes).
        let end_time =
            ((self.total_bytes - first.bytes) as f64 - average_bytes) / speed + average_time;
        TimeDelta::from_secs_f64(end_time) - (self.clock.now_ticks() - first.time)
    }

    /// `Update`: adds a sample with the current time and `bytes`. Does nothing
    /// when the previous sample was received less than 3 seconds ago. Returns
    /// `true` when the sample was taken into account.
    pub fn update(&mut self, bytes: i64) -> bool {
        debug_assert!(bytes >= 0);
        if self.total_bytes < bytes {
            self.total_bytes = bytes;
        }

        let now = self.clock.now_ticks();
        if let Some(last) = self.samples.back().copied() {
            debug_assert!(now >= last.time);
            // Drop this sample if we received the previous one less than 3
            // seconds ago.
            if now - last.time < TimeDelta::from_secs(MIN_SAMPLE_INTERVAL_SECS) {
                return false;
            }
            if bytes < last.bytes {
                // Progress is going backwards. Throw away the previous samples.
                self.samples.clear();
            }
        }

        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { time: now, bytes });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn meter() -> (TestClock, Speedometer<TestClock>) {
        let clock = TestClock::default();
        (clock.clone(), Speedometer::new(clock))
    }

    fn secs(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    fn millis(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn remaining_time() {
        let (clock, mut meter) = meter();

        // Testing without setting the total bytes.
        assert_eq!(meter.get_sample_count(), 0);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        // Sets total number of bytes.
        meter.set_total_bytes(2000);
        assert_eq!(meter.get_sample_count(), 0);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        // 1st sample, but not enough to calculate the remaining time.
        clock.advance(secs(11));
        assert!(meter.update(100));
        assert_eq!(meter.get_sample_count(), 1);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        // A sample less than 3 seconds after the previous one is dropped.
        clock.advance(millis(2999));
        assert!(!meter.update(300));
        assert_eq!(meter.get_sample_count(), 1);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        // 2nd sample.
        clock.advance(millis(1));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 25);

        // 3rd sample.
        clock.advance(secs(3));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 3);
        assert_eq!(meter.get_remaining_time().in_secs(), 50);

        // 4th sample.
        clock.advance(secs(5));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 4);
        assert_eq!(meter.get_remaining_time().in_secs(), 109);

        // 5th sample.
        clock.advance(secs(3));
        assert!(meter.update(600));
        assert_eq!(meter.get_sample_count(), 5);
        assert_eq!(meter.get_remaining_time().in_secs(), 55);

        // Time passes without a sample.
        clock.advance(secs(12));
        assert_eq!(meter.get_remaining_time().in_secs(), 43);

        clock.advance(secs(60));
        assert_eq!(meter.get_remaining_time().in_secs(), -16);
    }

    #[test]
    fn samples() {
        let (clock, mut meter) = meter();
        const MAX_SAMPLES_TEST: usize = 20;

        meter.set_total_bytes(20000);

        // Slow speed of 100 bytes per second.
        let mut total_transferred: i64 = 0;
        for i in 0..MAX_SAMPLES_TEST {
            assert_eq!(meter.get_sample_count(), i);
            clock.advance(secs(3));
            total_transferred = i as i64 * 100;
            assert!(meter.update(total_transferred));
        }
        assert_eq!(meter.get_sample_count(), MAX_SAMPLES_TEST);
        assert_eq!(meter.get_remaining_time().in_secs(), 543);

        // +200 to make it compatible with the values in the unittest in the JS
        // version.
        let initial_transferred_bytes = total_transferred + 200;

        // Faster speed of 300 bytes per second.
        for i in 0..MAX_SAMPLES_TEST {
            // The buffer does not grow past the specified length.
            assert_eq!(meter.get_sample_count(), MAX_SAMPLES_TEST);
            clock.advance(secs(3));
            total_transferred = initial_transferred_bytes + (i as i64 * 300);
            assert!(meter.update(total_transferred));
            // The speed is accelerating, thus the remaining time decreases.
            assert!(meter.get_remaining_time().in_secs() < 543);
        }
        assert_eq!(meter.get_sample_count(), MAX_SAMPLES_TEST);
        assert_eq!(meter.get_remaining_time().in_secs(), 122);

        // Stalling.
        for _ in 0..MAX_SAMPLES_TEST {
            assert_eq!(meter.get_sample_count(), MAX_SAMPLES_TEST);
            clock.advance(secs(3));
            assert!(meter.update(total_transferred));
        }
        // When all samples have the same value the remaining time is infinite:
        // the interpolation is a horizontal line.
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);
    }

    #[test]
    fn progress_going_backwards() {
        let (clock, mut meter) = meter();

        // Sets total number of bytes and a couple of samples.
        meter.set_total_bytes(2000);
        assert!(meter.update(100));
        clock.advance(secs(5));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 42);

        // Progress going backwards clears the samples.
        clock.advance(secs(3));
        assert!(meter.update(200));
        assert_eq!(meter.get_sample_count(), 1);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        clock.advance(secs(5));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 85);
    }

    #[test]
    fn change_total_bytes() {
        let (clock, mut meter) = meter();

        // Sets total number of bytes and a couple of samples.
        meter.set_total_bytes(2000);
        assert!(meter.update(100));
        clock.advance(secs(5));
        assert!(meter.update(300));
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 42);

        // The same total does not change anything.
        meter.set_total_bytes(2000);
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 42);

        // A new total clears the samples.
        meter.set_total_bytes(3000);
        assert_eq!(meter.get_sample_count(), 0);
        assert_eq!(meter.get_remaining_time(), TimeDelta::MAX);

        clock.advance(secs(5));
        assert!(meter.update(3000));
        assert_eq!(meter.get_sample_count(), 1);

        // Go beyond the number of expected bytes.
        clock.advance(secs(5));
        assert!(meter.update(4000));
        assert_eq!(meter.get_sample_count(), 2);
        assert_eq!(meter.get_remaining_time().in_secs(), 0);
    }
}
