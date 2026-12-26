// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The histograms that the store records.
//!
//! Port of the `base::UmaHistogram*` calls in this slice. The C++ records into
//! a process-wide sink. Here each thread has its own sink, which is the same
//! for the code of one thread and lets tests read what was recorded.

use chromium_base::metrics::Histograms;
use std::cell::RefCell;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The sink of the current thread.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}
