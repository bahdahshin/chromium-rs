// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `base::MovingAverageDeviation<base::TimeDelta>` form of
//! `base/moving_window.h`.
//!
//! The C++ template has many features. The one used by the video renderer is
//! the mean and the deviation of a `TimeDelta` over a sliding window. Its sum
//! is a `TimeDelta` and its sum of squares is a `double` of seconds, as in
//! `MovingWindow<TimeDelta, Mean<TimeDelta>, Deviation<double>>`.

use crate::time_util::{div_count, seconds};
use chromium_base::time::TimeDelta;

/// `base::MovingAverageDeviation<base::TimeDelta>`: the mean and the deviation
/// of the last `window_size` samples.
#[derive(Clone, Debug)]
pub struct MovingAverageDeviation {
    /// The circular buffer of samples. Unfilled slots hold `TimeDelta()`.
    values: Vec<TimeDelta>,
    /// Where the next sample is written, and the oldest sample once full.
    cur_idx: usize,
    /// The number of samples added so far, which may be more than the window.
    total_added: usize,
    /// The sum of the samples in the window.
    sum: TimeDelta,
    /// The sum of the squares of the samples in the window, in seconds squared.
    sum_sq: f64,
}

impl MovingAverageDeviation {
    /// `MovingWindow(window_size)`.
    pub fn new(window_size: usize) -> Self {
        Self {
            values: vec![TimeDelta::ZERO; window_size],
            cur_idx: 0,
            total_added: 0,
            sum: TimeDelta::ZERO,
            sum_sq: 0.0,
        }
    }

    /// `AddSample(sample)`.
    pub fn add_sample(&mut self, sample: TimeDelta) {
        self.total_added += 1;
        let replaced = self
            .values
            .get(self.cur_idx)
            .copied()
            .unwrap_or(TimeDelta::ZERO);
        // The C++ `MovingMeanBase` and `MovingDeviationBase` are the
        // non-floating variants, so these are plain sums.
        self.sum += sample - replaced;
        self.sum_sq += square(sample) - square(replaced);
        if let Some(slot) = self.values.get_mut(self.cur_idx) {
            *slot = sample;
        }
        self.cur_idx += 1;
        if self.cur_idx >= self.values.len() {
            self.cur_idx = 0;
        }
    }

    /// `Count()`: the samples added so far.
    pub fn count(&self) -> usize {
        self.total_added
    }

    /// `Mean()`: the mean of the window, or zero if there are no samples.
    pub fn mean(&self) -> TimeDelta {
        let count = self.total_added.min(self.values.len());
        if count == 0 {
            return TimeDelta::ZERO;
        }
        div_count(self.sum, count as i64)
    }

    /// `Deviation()`: the standard deviation of the window, or zero if there
    /// are no samples.
    pub fn deviation(&self) -> TimeDelta {
        let count = self.total_added.min(self.values.len());
        if count == 0 {
            return TimeDelta::ZERO;
        }
        let count = count as f64;
        let square_of_sum = square(self.sum);
        seconds(((self.sum_sq - square_of_sum / count) / count).sqrt())
    }

    /// `Reset()`: an empty window of the same size.
    pub fn reset(&mut self) {
        self.values.fill(TimeDelta::ZERO);
        self.cur_idx = 0;
        self.total_added = 0;
        self.sum = TimeDelta::ZERO;
        self.sum_sq = 0.0;
    }
}

/// `SquareInternal<TimeDelta, double>`: the square of the value in seconds.
fn square(sample: TimeDelta) -> f64 {
    let seconds = sample.in_secs_f64();
    seconds * seconds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_util::milliseconds;

    #[test]
    fn empty_window_is_zero() {
        let window = MovingAverageDeviation::new(4);
        assert_eq!(window.count(), 0);
        assert_eq!(window.mean(), TimeDelta::ZERO);
        assert_eq!(window.deviation(), TimeDelta::ZERO);
    }

    #[test]
    fn mean_of_partial_window() {
        let mut window = MovingAverageDeviation::new(4);
        window.add_sample(milliseconds(10));
        window.add_sample(milliseconds(20));
        assert_eq!(window.count(), 2);
        assert_eq!(window.mean(), milliseconds(15));
    }

    #[test]
    fn window_slides() {
        let mut window = MovingAverageDeviation::new(2);
        window.add_sample(milliseconds(10));
        window.add_sample(milliseconds(20));
        window.add_sample(milliseconds(40));
        // The window holds 20 and 40.
        assert_eq!(window.count(), 3);
        assert_eq!(window.mean(), milliseconds(30));
    }

    #[test]
    fn deviation_of_constant_samples_is_zero() {
        let mut window = MovingAverageDeviation::new(4);
        for _ in 0..4 {
            window.add_sample(milliseconds(16));
        }
        assert_eq!(window.deviation(), TimeDelta::ZERO);
    }

    #[test]
    fn deviation_of_two_samples() {
        let mut window = MovingAverageDeviation::new(4);
        window.add_sample(milliseconds(10));
        window.add_sample(milliseconds(20));
        // The mean is 15 ms, and each sample is 5 ms from it.
        assert_eq!(window.deviation(), milliseconds(5));
    }

    #[test]
    fn reset_empties_the_window() {
        let mut window = MovingAverageDeviation::new(2);
        window.add_sample(milliseconds(10));
        window.reset();
        assert_eq!(window.count(), 0);
        assert_eq!(window.mean(), TimeDelta::ZERO);
        window.add_sample(milliseconds(4));
        assert_eq!(window.mean(), milliseconds(4));
    }
}
