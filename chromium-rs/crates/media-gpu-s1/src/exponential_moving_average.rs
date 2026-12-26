// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/exponential_moving_average.h`: a moving average of values that
//! arrive at irregular times.

use chromium_base::time::TimeDelta;

use crate::cpp::clamp_cpp;
use crate::cpp::in_milliseconds_f;
use crate::cpp::min_cpp;

/// `static_cast<float>(value)`, for the values that `AddValue` takes.
pub trait AsF32 {
    fn to_f32(self) -> f32;
}

macro_rules! impl_as_f32 {
    ($($t:ty),*) => {
        $(impl AsF32 for $t {
            fn to_f32(self) -> f32 {
                self as f32
            }
        })*
    };
}

impl_as_f32!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

/// `ExponentialMovingAverage`.
#[derive(Clone, Debug)]
pub struct ExponentialMovingAverage {
    /// Mean of values.
    mean: f32,
    /// Mean of squared values.
    mean_square: f32,
    /// Effective window size.
    curr_window_size: TimeDelta,
    /// Max window size.
    max_window_size: TimeDelta,
}

impl ExponentialMovingAverage {
    pub fn new(max_window_size: TimeDelta) -> Self {
        Self {
            mean: 0.0,
            mean_square: 0.0,
            curr_window_size: TimeDelta::default(),
            max_window_size,
        }
    }

    pub fn curr_window_size(&self) -> TimeDelta {
        self.curr_window_size
    }

    pub fn max_window_size(&self) -> TimeDelta {
        self.max_window_size
    }

    pub fn mean(&self) -> f32 {
        self.mean
    }

    pub fn update_max_window_size(&mut self, max_window_size: TimeDelta) {
        self.max_window_size = max_window_size;
    }

    /// Adds a value. `elapsed_time` is the time since the previous sample.
    pub fn add_value<T: AsF32>(&mut self, value: T, elapsed_time: TimeDelta) {
        let float_value = value.to_f32();
        // The minimum window size is 1 ms. This avoids division by zero.
        self.curr_window_size = clamp_cpp(
            self.curr_window_size + elapsed_time,
            TimeDelta::from_millis(1),
            self.max_window_size,
        );
        let alpha = min_cpp(
            in_milliseconds_f(elapsed_time) / in_milliseconds_f(self.curr_window_size),
            1.0,
        ) as f32;
        self.mean += alpha * (float_value - self.mean);
        self.mean_square += alpha * (float_value * float_value - self.mean_square);
    }

    pub fn get_std_deviation(&self) -> f32 {
        let variance = crate::cpp::max_cpp(self.mean_square - self.mean.powf(2.0), 0.0);
        variance.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn run_basic_moving_average_test() {
        let mut moving_average = ExponentialMovingAverage::new(ms(100));
        assert_eq!(TimeDelta::default(), moving_average.curr_window_size());
        assert_eq!(ms(100), moving_average.max_window_size());

        let mut timestamp = TimeDelta::from_micros(0);
        for (value, step) in [
            (100, 0),
            (120, 10),
            (90, 8),
            (115, 12),
            (95, 11),
            (100, 9),
            (120, 10),
            (115, 11),
            (90, 7),
            (85, 11),
            (95, 8),
        ] {
            timestamp += ms(step);
            moving_average.add_value(value, timestamp);
        }
        assert!(94.73 < moving_average.mean());
        assert!(94.74 > moving_average.mean());
        assert!(1.72 < moving_average.get_std_deviation());
        assert!(1.73 > moving_average.get_std_deviation());

        moving_average.update_max_window_size(ms(200));
        assert_eq!(ms(100), moving_average.curr_window_size());
        assert_eq!(ms(200), moving_average.max_window_size());

        moving_average.add_value(105, timestamp);
        for (value, step) in [(90, 11), (100, 11), (100, 8), (105, 10)] {
            timestamp += ms(step);
            moving_average.add_value(value, timestamp);
        }
        assert!(103.16 < moving_average.mean());
        assert!(103.17 > moving_average.mean());
        assert!(3.19 < moving_average.get_std_deviation());
        assert!(3.20 > moving_average.get_std_deviation());
    }
}
