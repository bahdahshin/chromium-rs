// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The UMA calls of `base/metrics` that this crate uses: histograms and user
//! actions. The C++ writes them to a process-wide recorder. Here each thread
//! has its own, and [`histograms`] returns a handle that shares its samples.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The histograms of this thread. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|current| current.borrow().clone())
}

/// `UmaHistogramEnumeration(name, sample)`. The enumerator is recorded as its
/// number.
pub fn uma_histogram_enumeration(name: &str, sample: i64) {
    HISTOGRAMS.with(|current| current.borrow().record(name, sample));
}

/// `UmaHistogramExactLinear(name, sample, exclusive_max)`. A histogram of this
/// kind has one bucket per value from 1 to `exclusive_max - 1`, an underflow
/// bucket for values below 1 and an overflow bucket at `exclusive_max`. The
/// sample is recorded in the bucket it falls into.
pub fn uma_histogram_exact_linear(name: &str, sample: i64, exclusive_max: i64) {
    uma_histogram_enumeration(name, sample.clamp(0, exclusive_max));
}

/// `base::RecordAction(base::UserMetricsAction(name))` on this thread.
pub fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// The user actions recorded by this thread, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}
