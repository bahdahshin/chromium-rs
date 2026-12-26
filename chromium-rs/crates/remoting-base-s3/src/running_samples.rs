// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/running_samples.h` and `.cc`.
//!
//! The C++ `SequenceChecker` checks are left out. The sample window is owned
//! by one value, so it is used from one place at a time.

use std::collections::VecDeque;

/// Keeps the `window_size` most recent samples, and their sum.
#[derive(Debug, Clone)]
pub struct RunningSamples {
    /// The desired window size. Its `usize` form is compared with the length
    /// of `data_points`.
    window_size: usize,
    /// The `window_size` most recently recorded samples.
    data_points: VecDeque<i64>,
    /// The sum of the samples in `data_points`.
    sum: i64,
}

impl RunningSamples {
    /// Creates a helper that stores the `window_size` most recent samples.
    ///
    /// # Panics
    ///
    /// Panics if `window_size` is not positive. This is a `DCHECK` in C++, and
    /// is checked here as well, because a window of 0 would never store a sample.
    pub fn new(window_size: i32) -> Self {
        assert!(window_size > 0, "window_size must be positive");
        Self {
            window_size: window_size as usize,
            data_points: VecDeque::new(),
            sum: 0,
        }
    }

    /// Records a point sample. The sum wraps on overflow.
    pub fn record(&mut self, value: i64) {
        self.data_points.push_back(value);
        self.sum = self.sum.wrapping_add(value);

        if self.data_points.len() > self.window_size {
            if let Some(front) = self.data_points.pop_front() {
                self.sum = self.sum.wrapping_sub(front);
            }
        }
    }

    /// Returns the average over up to `window_size` of the most recent samples.
    /// Returns 0 if there is no sample.
    pub fn average(&self) -> f64 {
        if self.data_points.is_empty() {
            return 0.0;
        }
        self.sum as f64 / self.data_points.len() as f64
    }

    /// Returns the maximum over up to `window_size` of the most recent samples.
    /// Returns 0 if there is no sample.
    pub fn max(&self) -> i64 {
        self.data_points.iter().copied().max().unwrap_or(0)
    }

    /// Returns whether there is at least one record.
    pub fn is_empty(&self) -> bool {
        self.data_points.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_VALUES: [i64; 7] = [10, 20, 30, 10, 25, 16, 15];

    /// Records each test value and calls `check(i, samples)` after each one.
    fn test_framework(window_size: i32, check: impl Fn(usize, &RunningSamples)) {
        let mut samples = RunningSamples::new(window_size);
        assert_eq!(samples.average(), 0.0);
        assert_eq!(samples.max(), 0);

        for (i, &value) in TEST_VALUES.iter().enumerate() {
            samples.record(value);
            check(i, &samples);
        }
    }

    fn value_at(i: usize) -> i64 {
        TEST_VALUES.get(i).copied().unwrap_or(0)
    }

    #[test]
    fn average_one_element_window() {
        test_framework(1, |i, samples| {
            assert_eq!(samples.average(), value_at(i) as f64);
        });
    }

    #[test]
    fn average_two_element_window() {
        test_framework(2, |i, samples| {
            let mut expected = value_at(i) as f64;
            if i > 0 {
                expected = (expected + value_at(i - 1) as f64) / 2.0;
            }
            assert_eq!(samples.average(), expected);
        });
    }

    #[test]
    fn average_long_window() {
        test_framework(TEST_VALUES.len() as i32 + 1, |i, samples| {
            let mut expected = 0.0;
            for j in 0..=i {
                expected += value_at(j) as f64;
            }
            expected /= (i + 1) as f64;
            assert_eq!(samples.average(), expected);
        });
    }

    #[test]
    fn max_one_element_window() {
        test_framework(1, |i, samples| {
            assert_eq!(samples.max(), value_at(i));
        });
    }

    #[test]
    fn max_two_element_window() {
        test_framework(2, |i, samples| {
            let mut expected = value_at(i);
            if i > 0 {
                expected = expected.max(value_at(i - 1));
            }
            assert_eq!(samples.max(), expected);
        });
    }

    #[test]
    fn max_long_window() {
        test_framework(TEST_VALUES.len() as i32 + 1, |i, samples| {
            let mut expected = -1;
            for j in 0..=i {
                expected = expected.max(value_at(j));
            }
            assert_eq!(samples.max(), expected);
        });
    }

    #[test]
    fn is_empty_after_record() {
        let mut samples = RunningSamples::new(3);
        assert!(samples.is_empty());
        samples.record(5);
        assert!(!samples.is_empty());
    }
}
