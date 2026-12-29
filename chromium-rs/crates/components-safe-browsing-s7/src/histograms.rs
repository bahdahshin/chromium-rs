// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The histogram sink of the current thread.
//!
//! The C++ `base::UmaHistogram*` calls record into a process-wide sink. Here
//! each thread has its own [`Histograms`]. Clones share the samples, so a test
//! reads what the code of its thread recorded.

use chromium_base::metrics::Histograms;

thread_local! {
    /// The histograms of the thread. Tests read them through [`histograms`].
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms of the current thread. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}
