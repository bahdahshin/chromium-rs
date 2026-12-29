// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/binary_data_histogram.{h,cc}`.
//!
//! [`OutlierDetector`] finds outliers in a list of doubles with Chauvenet's
//! criterion. [`BinaryDataHistogram`] scores the similarity of two binaries by
//! the histogram of their 2-byte sequences.
//!
//! ## Differences from the C++
//!
//! - `RenderStats()` writes NaN as `NaN`, where `printf` writes `nan`.
//! - `DCHECK`s are `debug_assert!`s. [`BinaryDataHistogram::distance`] panics
//!   on an invalid histogram, in debug and release builds alike.

use components_signin_s1::buffer_view::ConstBufferView;

/// A class to detect outliers in a list of doubles using Chauvenet's criterion:
/// Compute mean and standard deviation of observations, then determine whether
/// a query value lies beyond a fixed number of standard deviations (sigmas) from
/// the mean. The purpose of this test is to reduce the chance of false-positive
/// ensemble matches.
#[derive(Clone, Debug, Default)]
pub struct OutlierDetector {
    n: usize,
    sum: f64,
    sum_of_squares: f64,
    mean: f64,
    standard_deviation: f64,
}

impl OutlierDetector {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Incorporates `sample` into the mean and the standard deviation.
    pub fn add(&mut self, sample: f64) {
        self.n += 1;
        self.sum += sample;
        self.sum_of_squares += sample * sample;
    }

    /// Prepares basic statistics for [`Self::decide_outlier`] calls. Should be
    /// called after all samples have been added.
    pub fn prepare(&mut self) {
        if self.n > 0 {
            self.mean = self.sum / self.n as f64;
            let divisor = std::cmp::max(1, self.n - 1) as f64;
            self.standard_deviation =
                ((self.sum_of_squares - self.sum * self.mean) / divisor).sqrt();
        }
    }

    /// Renders the current statistics as a string for logging.
    pub fn render_stats(&self) -> String {
        format!(
            "Mean = {:.5}, StdDev = {:.5} over {} samples",
            self.mean, self.standard_deviation, self.n
        )
    }

    /// Heuristically decides whether `sample` is an outlier. Returns 1 if
    /// `sample` is "too high", 0 if `sample` is "normal", and -1 if `sample` is
    /// "too low". Must be called after [`Self::prepare`].
    pub fn decide_outlier(&self, sample: f64) -> i32 {
        // Lower bound to avoid divide-by-zero and penalizing tight clusters.
        const MIN_TOLERANCE: f64 = 0.1;
        // Number of standard deviations away from mean for value to become
        // outlier.
        const SIGMA_BOUND: f64 = 1.9;
        if self.n <= 1 {
            return 0;
        }
        // The same as std::max(kMinTolerance, standard_deviation_): the second
        // argument is taken only when it is greater.
        let tolerance = if MIN_TOLERANCE < self.standard_deviation {
            self.standard_deviation
        } else {
            MIN_TOLERANCE
        };
        let num_sigma = (sample - self.mean) / tolerance;
        if num_sigma > SIGMA_BOUND {
            1
        } else if num_sigma < -SIGMA_BOUND {
            -1
        } else {
            0
        }
    }
}

/// The number of bins of the histogram: one for each 2-byte sequence.
const NUM_BINS: usize = 1 << (std::mem::size_of::<u16>() * 8);

/// A class to compute a similarity score between binary data. The heuristic
/// here preprocesses input data to a size-65536 histogram, counting the
/// frequency of consecutive 2-byte sequences. Therefore data with lengths < 2
/// are considered invalid -- but this is okay for Zucchini's use case.
#[derive(Clone, Debug, Default)]
pub struct BinaryDataHistogram {
    // Size, in bytes, of the data over which the histogram was computed.
    size: usize,
    // 2^16 buckets holding counts of all 2-byte sequences in the data. The
    // counts are signed values to simplify computing the distance between two
    // histograms. Empty if the histogram is not computed.
    histogram: Vec<i32>,
}

impl BinaryDataHistogram {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attempts to compute the histogram. Returns true if successful.
    pub fn compute(&mut self, region: ConstBufferView<'_>) -> bool {
        debug_assert!(self.histogram.is_empty());
        // Binary data with size < 2 are invalid.
        if region.size() < std::mem::size_of::<u16>() {
            return false;
        }
        debug_assert!(region.size() <= i32::MAX as usize);

        let mut histogram = vec![0i32; NUM_BINS];
        self.size = region.size();
        // Number of 2-byte intervals fully contained in |region|.
        let bound = self.size - std::mem::size_of::<u16>() + 1;
        for i in 0..bound {
            let bin = usize::from(region.read::<u16>(i));
            // The counts are signed and wrap, as they would overflow only for
            // data larger than the C++ can count.
            histogram[bin] = histogram[bin].wrapping_add(1);
        }
        self.histogram = histogram;
        true
    }

    /// Whether the histogram is computed.
    pub fn is_valid(&self) -> bool {
        !self.histogram.is_empty()
    }

    /// Returns the distance to another histogram (heuristics). If two binaries
    /// are identical then their histogram distance is 0. However, the converse
    /// is not true in general. For example, "aba" and "bab" are different, but
    /// their histogram distance is 0 (both histograms are {"ab": 1, "ba": 1}).
    ///
    /// # Panics
    ///
    /// Panics if either histogram is not valid (`DCHECK` in C++).
    pub fn distance(&self, other: &BinaryDataHistogram) -> f64 {
        assert!(self.is_valid() && other.is_valid());
        // Compute Manhattan (L1) distance between respective histograms.
        let mut total_diff = 0.0f64;
        for (&a, &b) in self.histogram.iter().zip(other.histogram.iter()) {
            total_diff += (i64::from(a) - i64::from(b)).abs() as f64;
        }
        // Normalize by total size, so result lies in [0, 1].
        total_diff / (self.size + other.size) as f64
    }
}

#[cfg(test)]
mod tests;
