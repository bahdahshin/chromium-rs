// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The histograms that this slice records.
//!
//! The C++ records UMA histograms through global functions. Here each thread
//! has its own [`Histograms`] stub from chromium-base, so that the tests do
//! not see each other's samples. Each test runs on its own thread.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms recorded on this thread. The handle shares the samples, so
/// the tests can read what the code recorded.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Starts this thread with no samples, as a new `HistogramTester` does.
#[cfg(test)]
pub fn reset_histograms_for_testing() {
    HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}

/// Lower bounds of the buckets of the cache eviction histograms. The C++ uses
/// a custom histogram with these ranges. A sample lands in the bucket whose
/// lower bound is the largest range value that is not above it. Samples below
/// 1 land in the bucket with lower bound 0.
const CACHE_EVICTION_RANGES: [i64; 7] = [1, 10, 100, 1000, 10000, 100000, 1000000];

/// The lower bound of the bucket that `sample` falls into.
///
/// The stub keeps no buckets, so the cache eviction histograms record this
/// lower bound instead of the sample. The counts per bucket are the same.
pub fn cache_eviction_bucket(sample: i64) -> i64 {
    CACHE_EVICTION_RANGES
        .iter()
        .rev()
        .find(|&&range| sample >= range)
        .copied()
        .unwrap_or(0)
}
