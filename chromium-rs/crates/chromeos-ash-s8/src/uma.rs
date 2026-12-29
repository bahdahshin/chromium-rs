// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `UmaHistogram*` functions of `base/metrics`.
//!
//! They are global in C++. Here the samples of each thread go to a
//! [`Histograms`], which the caller can read with [`histograms`]. A thread
//! starts with an empty one, and [`set_histograms`] replaces it.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    /// The samples recorded by this thread.
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// Replaces the histograms of this thread, and returns the previous ones.
pub fn set_histograms(histograms: Histograms) -> Histograms {
    HISTOGRAMS.with(|current| std::mem::replace(&mut *current.borrow_mut(), histograms))
}

/// The histograms of this thread. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|current| current.borrow().clone())
}

/// `UmaHistogramEnumeration(name, sample)`. The enumerator is recorded as its
/// number. The `kMaxValue` boundary of the C++ template is not checked here.
pub fn uma_histogram_enumeration(name: &str, sample: i64) {
    HISTOGRAMS.with(|current| current.borrow().record(name, sample));
}

/// `UmaHistogramBoolean(name, sample)`, recorded as 0 or 1.
pub fn uma_histogram_boolean(name: &str, sample: bool) {
    uma_histogram_enumeration(name, i64::from(sample));
}

/// `UmaHistogramSparse(name, sample)`.
pub fn uma_histogram_sparse(name: &str, sample: i32) {
    uma_histogram_enumeration(name, i64::from(sample));
}
