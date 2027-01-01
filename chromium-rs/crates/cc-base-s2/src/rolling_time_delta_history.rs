// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/rolling_time_delta_history.h` and `.cc`.
//!
//! The C++ keeps the samples in a `std::multiset` and remembers the iterator
//! of each sample in a deque. Here the multiset is a map from the value to
//! its count. Equal values are interchangeable, so removing the oldest
//! sample by value removes the same value the C++ erases.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

use chromium_base::time::TimeDelta;

/// `cc::RollingTimeDeltaHistory`: the most recent `max_size` samples, with
/// percentiles over them.
#[derive(Debug)]
pub struct RollingTimeDeltaHistory {
    /// The samples, sorted, with the number of times each one occurs.
    sample_set: BTreeMap<TimeDelta, usize>,
    /// The number of samples in `sample_set`.
    sample_count: usize,
    /// The samples in the order they were inserted.
    chronological_sample_deque: VecDeque<TimeDelta>,
    max_size: usize,
    /// Percentile results, cleared by `insert_sample` and `clear`. It is
    /// not cleared by `remove_oldest_sample`, as in the C++.
    percentile_cache: RefCell<Vec<(f64, TimeDelta)>>,
}

impl RollingTimeDeltaHistory {
    pub fn new(max_size: usize) -> Self {
        Self {
            sample_set: BTreeMap::new(),
            sample_count: 0,
            chronological_sample_deque: VecDeque::new(),
            max_size,
            percentile_cache: RefCell::new(Vec::new()),
        }
    }

    /// `InsertSample`. Nothing is stored when `max_size` is zero. When the
    /// history is full, the oldest sample is dropped first.
    pub fn insert_sample(&mut self, time: TimeDelta) {
        if self.max_size == 0 {
            return;
        }
        if self.sample_count == self.max_size {
            self.remove_oldest_sample();
        }
        self.add_to_set(time);
        self.chronological_sample_deque.push_back(time);
        self.percentile_cache.get_mut().clear();
    }

    /// `RemoveOldestSample`. It does not clear the percentile cache.
    pub fn remove_oldest_sample(&mut self) {
        if self.sample_count > 0 {
            if let Some(oldest) = self.chronological_sample_deque.pop_front() {
                self.remove_from_set(oldest);
            }
        }
    }

    /// `sample_count()`.
    pub const fn sample_count(&self) -> usize {
        self.sample_count
    }

    /// `Clear`.
    pub fn clear(&mut self) {
        self.chronological_sample_deque.clear();
        self.sample_set.clear();
        self.sample_count = 0;
        self.percentile_cache.get_mut().clear();
    }

    /// `Percentile`: the smallest sample that is greater than or equal to the
    /// given percent of the samples. With no samples, the result is zero.
    pub fn percentile(&self, percent: f64) -> TimeDelta {
        if let Some((_, cached)) = self
            .percentile_cache
            .borrow()
            .iter()
            .find(|(key, _)| *key == percent)
        {
            return *cached;
        }
        let value = self.compute_percentile(percent);
        self.percentile_cache.borrow_mut().push((percent, value));
        value
    }

    fn add_to_set(&mut self, time: TimeDelta) {
        *self.sample_set.entry(time).or_insert(0) += 1;
        self.sample_count += 1;
    }

    fn remove_from_set(&mut self, time: TimeDelta) {
        if let Some(count) = self.sample_set.get_mut(&time) {
            *count -= 1;
            if *count == 0 {
                self.sample_set.remove(&time);
            }
            self.sample_count -= 1;
        }
    }

    /// `ComputePercentile`.
    fn compute_percentile(&self, percent: f64) -> TimeDelta {
        if self.sample_count == 0 {
            return TimeDelta::ZERO;
        }

        let fraction = percent / 100.0;
        if fraction <= 0.0 {
            return self.nth_sample(0);
        }
        if fraction >= 1.0 {
            return self.nth_sample(self.sample_count - 1);
        }

        // With 0 < fraction < 1 the ceiling is at least 1, so this does not
        // underflow. A NaN percent converts to 0 here, so it gives index 0,
        // the smallest sample.
        let num_smaller_samples =
            ((fraction * self.sample_count as f64).ceil() as usize).saturating_sub(1);
        // The C++ walks from the other end when that is shorter. Both walks
        // reach the same value, so only the ascending walk is used here.
        self.nth_sample(num_smaller_samples)
    }

    /// The sample at `index` in ascending order, or zero when there is none.
    fn nth_sample(&self, index: usize) -> TimeDelta {
        let mut seen = 0usize;
        for (value, count) in &self.sample_set {
            seen += count;
            if index < seen {
                return *value;
            }
        }
        TimeDelta::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::RollingTimeDeltaHistory;
    use chromium_base::time::TimeDelta;

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn empty_history() {
        let mut empty_history = RollingTimeDeltaHistory::new(0);
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(100.0));

        empty_history.insert_sample(ms(10));
        empty_history.insert_sample(ms(15));
        empty_history.insert_sample(ms(20));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(100.0));

        empty_history.clear();
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, empty_history.percentile(100.0));
    }

    #[test]
    fn size_one_history() {
        let mut size_one_history = RollingTimeDeltaHistory::new(1);
        let sample1 = ms(10);
        let sample2 = ms(20);

        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(100.0));

        size_one_history.insert_sample(sample1);
        assert_eq!(sample1, size_one_history.percentile(0.0));
        assert_eq!(sample1, size_one_history.percentile(50.0));
        assert_eq!(sample1, size_one_history.percentile(100.0));

        size_one_history.insert_sample(sample2);
        assert_eq!(sample2, size_one_history.percentile(0.0));
        assert_eq!(sample2, size_one_history.percentile(50.0));
        assert_eq!(sample2, size_one_history.percentile(100.0));

        size_one_history.clear();
        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, size_one_history.percentile(100.0));
    }

    #[test]
    fn large_history() {
        let mut large_history = RollingTimeDeltaHistory::new(100);
        let sample1 = ms(150);
        let sample2 = ms(250);
        let sample3 = ms(200);

        large_history.insert_sample(sample1);
        large_history.insert_sample(sample2);
        assert_eq!(sample1, large_history.percentile(0.0));
        assert_eq!(sample1, large_history.percentile(25.0));
        assert_eq!(sample2, large_history.percentile(75.0));
        assert_eq!(sample2, large_history.percentile(100.0));

        large_history.insert_sample(sample3);
        assert_eq!(sample1, large_history.percentile(0.0));
        assert_eq!(sample1, large_history.percentile(25.0));
        assert_eq!(sample3, large_history.percentile(50.0));
        assert_eq!(sample2, large_history.percentile(100.0));

        // Fill the history.
        for i in 1..=97 {
            large_history.insert_sample(ms(i));
        }
        assert_eq!(ms(1), large_history.percentile(0.0));
        for i in 1..=97 {
            assert_eq!(ms(i), large_history.percentile(i as f64 - 0.5));
        }
        assert_eq!(sample1, large_history.percentile(97.5));
        assert_eq!(sample3, large_history.percentile(98.5));
        assert_eq!(sample2, large_history.percentile(99.5));

        // Continue inserting samples, causing the oldest samples to be discarded.
        let sample4 = ms(100);
        let sample5 = ms(102);
        let sample6 = ms(104);
        large_history.insert_sample(sample4);
        large_history.insert_sample(sample5);
        large_history.insert_sample(sample6);
        assert_eq!(sample4, large_history.percentile(97.5));
        assert_eq!(sample5, large_history.percentile(98.5));
        assert_eq!(sample6, large_history.percentile(99.5));

        large_history.clear();
        assert_eq!(TimeDelta::ZERO, large_history.percentile(0.0));
        assert_eq!(TimeDelta::ZERO, large_history.percentile(50.0));
        assert_eq!(TimeDelta::ZERO, large_history.percentile(100.0));
    }

    #[test]
    fn remove_oldest_sample_keeps_the_cached_percentile() {
        let mut history = RollingTimeDeltaHistory::new(10);
        history.insert_sample(ms(1));
        history.insert_sample(ms(5));
        assert_eq!(ms(5), history.percentile(100.0));
        history.remove_oldest_sample();
        assert_eq!(1, history.sample_count());
        // The C++ does not clear its cache here, so the old value is returned.
        assert_eq!(ms(5), history.percentile(100.0));
        assert_eq!(ms(5), history.percentile(0.0));
        history.insert_sample(ms(7));
        assert_eq!(ms(7), history.percentile(100.0));
    }
}
