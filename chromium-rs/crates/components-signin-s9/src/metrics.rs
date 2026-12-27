// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The histograms that this crate records, in place of `base::UmaHistogram*`.
//!
//! The samples are thread-local, as in `components-signin-s2`. [`histograms`]
//! returns a handle that shares them, so that a test can read what the code
//! under test recorded. Record the value that C++ records: the numeric value of
//! an enum, 0 or 1 for a boolean, and milliseconds for a time.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `base::UmaHistogram*`: records `sample` under `name`.
pub(crate) fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}
