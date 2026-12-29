// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The histograms of this thread. The C++ `UMA_HISTOGRAM_*` macros write to a
//! process-wide registry; here each thread has its own samples, as the other
//! ports do, so that tests can check them without a registry.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    /// The samples recorded by this thread.
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms of this thread. Clones share the samples.
pub(crate) fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Starts this thread with no samples, as a new `HistogramTester` does.
#[cfg(test)]
pub(crate) fn reset_histograms_for_testing() {
    HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}
