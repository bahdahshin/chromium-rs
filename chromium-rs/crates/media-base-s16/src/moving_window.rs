// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `MovingMax` of `base/moving_window.h`.
//!
//! `MovingMax` keeps the maximum of the last `window_size` samples. It keeps
//! only the samples that can still become the maximum: a queue of values that
//! never increases from the oldest to the newest entry.

use std::collections::VecDeque;

/// The maximum of the last `window_size` samples that were added.
#[derive(Debug, Clone)]
pub struct MovingMax<T> {
    window_size: u64,
    // (value, number of samples added up to and including this one). The
    // values never increase from the front to the back.
    candidates: VecDeque<(T, u64)>,
    // The number of samples added since the last reset.
    total_added: u64,
}

impl<T: Copy + PartialOrd> MovingMax<T> {
    /// Creates an empty window of `window_size` samples.
    ///
    /// # Panics
    ///
    /// Panics when `window_size` is zero, as the C++ window of zero samples
    /// cannot hold a value.
    pub fn new(window_size: usize) -> Self {
        assert!(
            window_size > 0,
            "MovingMax needs a window of at least one sample"
        );
        Self {
            window_size: window_size as u64,
            candidates: VecDeque::new(),
            total_added: 0,
        }
    }

    /// Adds a sample to the window, as `MovingWindow::AddSample`.
    pub fn add_sample(&mut self, value: T) {
        self.total_added += 1;
        // Drop the samples that have left the window.
        while let Some(&(_, added_at)) = self.candidates.front() {
            if added_at + self.window_size <= self.total_added {
                self.candidates.pop_front();
            } else {
                break;
            }
        }
        // A smaller sample can never become the maximum while `value` is in
        // the window, so drop it.
        while let Some(&(back, _)) = self.candidates.back() {
            if back < value {
                self.candidates.pop_back();
            } else {
                break;
            }
        }
        self.candidates.push_back((value, self.total_added));
    }

    /// The maximum of the samples in the window.
    ///
    /// # Panics
    ///
    /// Panics when no sample was added since the last reset.
    pub fn max(&self) -> T {
        match self.candidates.front() {
            Some(&(value, _)) => value,
            None => panic!("MovingMax::max called without samples"),
        }
    }

    /// The number of samples added since the last reset, as `Count()`.
    pub fn count(&self) -> u64 {
        self.total_added
    }

    /// Removes all samples, as `Reset()`.
    pub fn reset(&mut self) {
        self.candidates.clear();
        self.total_added = 0;
    }
}
