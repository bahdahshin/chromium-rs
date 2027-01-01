// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/util/sliding_average.h` and its `.cc`.

use crate::sample_queue::SampleQueue;
use chromium_base::time::TimeDelta;

/// `device::SlidingAverage`: the average of the last `window_size` samples.
#[derive(Debug)]
pub struct SlidingAverage {
    values: SampleQueue,
}

impl SlidingAverage {
    /// `SlidingAverage(size_t window_size)`.
    pub fn new(window_size: usize) -> Self {
        Self {
            values: SampleQueue::new(window_size),
        }
    }

    /// `AddSample(int64_t)`.
    pub fn add_sample(&mut self, value: i64) {
        self.values.add_sample(value);
    }

    /// `GetAverageOrDefault(int64_t)`: the default when no sample is kept.
    pub fn get_average_or_default(&self, default_value: i64) -> i64 {
        let count = self.values.get_count();
        if count == 0 {
            return default_value;
        }
        // `values_.GetSum() / values_.GetCount()`: the C++ sum is `int64_t` and
        // the count is `size_t`, so the division is unsigned and the result is
        // converted back to `int64_t`.
        ((self.values.get_sum() as u64) / (count as u64)) as i64
    }

    /// `GetAverage()`: the average, or 0 when there is no sample.
    pub fn get_average(&self) -> i64 {
        self.get_average_or_default(0)
    }

    /// `GetCount()`.
    pub fn get_count(&self) -> usize {
        self.values.get_count()
    }
}

/// `device::SlidingTimeDeltaAverage`: the average of the last `window_size`
/// time deltas, computed in microseconds.
#[derive(Debug)]
pub struct SlidingTimeDeltaAverage {
    sample_microseconds: SlidingAverage,
}

impl SlidingTimeDeltaAverage {
    /// `SlidingTimeDeltaAverage(size_t window_size)`.
    pub fn new(window_size: usize) -> Self {
        Self {
            sample_microseconds: SlidingAverage::new(window_size),
        }
    }

    /// `AddSample(base::TimeDelta)`.
    pub fn add_sample(&mut self, value: TimeDelta) {
        self.sample_microseconds.add_sample(value.in_micros());
    }

    /// `GetAverageOrDefault(base::TimeDelta)`.
    pub fn get_average_or_default(&self, default_value: TimeDelta) -> TimeDelta {
        TimeDelta::from_micros(
            self.sample_microseconds
                .get_average_or_default(default_value.in_micros()),
        )
    }

    /// `GetAverage()`: the average, or a zero time delta.
    pub fn get_average(&self) -> TimeDelta {
        self.get_average_or_default(TimeDelta::from_micros(0))
    }

    /// `GetCount()`.
    pub fn get_count(&self) -> usize {
        self.sample_microseconds.get_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        let mut meter = SlidingAverage::new(5);
        assert_eq!(42, meter.get_average_or_default(42));
        assert_eq!(0, meter.get_average());
        meter.add_sample(100);
        assert_eq!(100, meter.get_average_or_default(42));
        assert_eq!(100, meter.get_average());
        meter.add_sample(200);
        assert_eq!(150, meter.get_average());
        meter.add_sample(10);
        assert_eq!(103, meter.get_average());
        meter.add_sample(10);
        assert_eq!(80, meter.get_average());
        meter.add_sample(10);
        assert_eq!(66, meter.get_average());
        meter.add_sample(10);
        assert_eq!(48, meter.get_average());
        meter.add_sample(10);
        assert_eq!(10, meter.get_average());
        meter.add_sample(110);
        assert_eq!(30, meter.get_average());
    }

    #[test]
    fn negative_sum_is_divided_as_unsigned() {
        // As in the C++: sum -10 over count 2 gives (2^64 - 10) / 2 = 2^63 - 5.
        let mut meter = SlidingAverage::new(3);
        meter.add_sample(-10);
        meter.add_sample(0);
        assert_eq!(9_223_372_036_854_775_803, meter.get_average());
    }

    #[test]
    fn time_delta_basics() {
        let mut meter = SlidingTimeDeltaAverage::new(5);
        assert_eq!(
            TimeDelta::from_secs(42),
            meter.get_average_or_default(TimeDelta::from_secs(42))
        );
        assert_eq!(TimeDelta::from_micros(0), meter.get_average());
        meter.add_sample(TimeDelta::from_secs(100));
        assert_eq!(
            TimeDelta::from_secs(100),
            meter.get_average_or_default(TimeDelta::from_secs(42))
        );
        assert_eq!(TimeDelta::from_secs(100), meter.get_average());
        meter.add_sample(TimeDelta::from_millis(200_000));
        assert_eq!(TimeDelta::from_secs(150), meter.get_average());
        assert_eq!(2, meter.get_count());
    }
}
