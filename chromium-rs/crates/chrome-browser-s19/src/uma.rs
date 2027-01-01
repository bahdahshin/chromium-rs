// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The recorder for `base::UmaHistogram*` and `base::RecordAction`.
//!
//! C++ records into one process-wide recorder. Here each thread has its own
//! recorder, so tests that run on different threads do not see each other's
//! samples. Histogram samples are stored as `i64`, as given by the caller.

use chromium_base::metrics::Histograms;
use std::cell::RefCell;

thread_local! {
    static HISTOGRAMS: Histograms = Histograms::default();
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Records one sample in the histogram `name`.
pub fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.record(name, sample));
}

/// `base::RecordAction(base::UserMetricsAction(action))`.
pub fn record_action(action: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(action.to_owned()));
}

/// The samples recorded on this thread, for checks in tests.
#[cfg(test)]
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// The user actions recorded on this thread, in order.
#[cfg(test)]
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}
