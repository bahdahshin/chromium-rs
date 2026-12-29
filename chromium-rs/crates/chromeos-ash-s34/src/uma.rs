// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The UMA histograms of this thread. The C++ writes them to a process-wide
//! recorder. Each thread has its own here, and clones of [`Histograms`] share
//! the samples.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms of this thread. The returned value shares its samples with
/// the thread's histograms.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}
