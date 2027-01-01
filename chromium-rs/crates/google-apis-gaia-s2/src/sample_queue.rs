// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/util/sample_queue.h` and its `.cc`.
//!
//! A fixed-size queue of samples with their current sum. When a sample is
//! added to a full queue, the oldest sample is replaced.

/// `device::SampleQueue`.
#[derive(Debug)]
pub struct SampleQueue {
    sum: i64,
    current_index: usize,
    window_size: usize,
    samples: Vec<i64>,
}

impl SampleQueue {
    /// `SampleQueue(size_t window_size)`.
    pub fn new(window_size: usize) -> Self {
        Self {
            sum: 0,
            current_index: 0,
            window_size,
            samples: Vec::with_capacity(window_size),
        }
    }

    /// `GetSum()`. Sums wrap around at the ends of the `i64` range.
    pub fn get_sum(&self) -> i64 {
        self.sum
    }

    /// `AddSample(int64_t)`. A sample that is not kept (window size 0) still
    /// changes the sum, as in the C++.
    pub fn add_sample(&mut self, value: i64) {
        self.sum = self.sum.wrapping_add(value);
        if self.samples.len() < self.window_size {
            self.samples.push(value);
        } else if let Some(old) = self.samples.get_mut(self.current_index) {
            self.sum = self.sum.wrapping_sub(*old);
            *old = value;
        }
        self.current_index += 1;
        if self.current_index >= self.window_size {
            self.current_index = 0;
        }
    }

    /// `GetCount()`: the number of samples kept.
    pub fn get_count(&self) -> usize {
        self.samples.len()
    }

    /// `GetWindowSize()`.
    pub fn get_window_size(&self) -> usize {
        self.window_size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_at_most_the_window_size() {
        let mut queue = SampleQueue::new(3);
        assert_eq!(0, queue.get_count());
        assert_eq!(3, queue.get_window_size());
        queue.add_sample(1);
        queue.add_sample(2);
        queue.add_sample(3);
        assert_eq!(3, queue.get_count());
        assert_eq!(6, queue.get_sum());
        queue.add_sample(10);
        assert_eq!(3, queue.get_count());
        assert_eq!(15, queue.get_sum());
        queue.add_sample(20);
        queue.add_sample(30);
        assert_eq!(3, queue.get_count());
        assert_eq!(60, queue.get_sum());
    }

    #[test]
    fn replaces_the_oldest_sample_first() {
        let mut queue = SampleQueue::new(2);
        queue.add_sample(5);
        queue.add_sample(7);
        queue.add_sample(-1);
        assert_eq!(2, queue.get_count());
        assert_eq!(6, queue.get_sum());
        queue.add_sample(0);
        assert_eq!(-1, queue.get_sum());
    }
}
