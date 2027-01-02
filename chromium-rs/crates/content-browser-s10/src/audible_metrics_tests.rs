// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/audible_metrics_unittest.cc`.
//!
//! The web contents are keys: a test makes one key for each C++ `TestWebContents`.
//! The four tests of `MediaWebContentsObserver` are not here: that class is in
//! `content/browser/media/media_web_contents_observer.cc`, which no crate has.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, TimeDelta};

use crate::audible_metrics::{
    AudibleMetrics, CONCURRENT_TABS_TIME_HISTOGRAM, CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM,
    MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM,
};

/// The fixture of `AudibleMetricsTest`: the metrics, the histograms they record
/// into, and a clock at 1 ms, so that the time it gives is initialized.
struct Fixture {
    audible_metrics: AudibleMetrics,
    histograms: Histograms,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let histograms = Histograms::default();
        let mut audible_metrics = AudibleMetrics::new(histograms.clone());
        let clock = TestClock::default();
        // Set the clock to a value different than 0 so the time it gives is
        // recognized as initialized.
        clock.advance(TimeDelta::from_millis(1));
        audible_metrics.set_clock_for_test(Rc::new(clock.clone()));
        Self {
            audible_metrics,
            histograms,
            clock,
        }
    }

    fn update(&mut self, web_contents: usize, audible: bool) {
        self.audible_metrics
            .update_audible_web_contents_state(web_contents, audible);
    }

    fn total(&self, name: &str) -> usize {
        self.histograms.total(name)
    }

    fn count(&self, name: &str, sample: i64) -> usize {
        self.histograms.count(name, sample)
    }
}

#[test]
fn create_and_kill_does_nothing() {
    let histograms = Histograms::default();
    {
        let _audible_metrics = AudibleMetrics::new(histograms.clone());
    }
    assert_eq!(0, histograms.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(
        0,
        histograms.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM)
    );
    assert_eq!(0, histograms.total(CONCURRENT_TABS_TIME_HISTOGRAM));
}

#[test]
fn audible_start() {
    let mut f = Fixture::new();
    f.update(0, true);
    assert_eq!(1, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
}

#[test]
fn audible_start_and_stop() {
    let mut f = Fixture::new();
    f.update(0, true);
    f.update(0, false);
    assert_eq!(1, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
}

#[test]
fn add_same_tab_is_no_op() {
    let mut f = Fixture::new();
    for _ in 0..5 {
        f.update(0, true);
    }
    assert_eq!(1, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
}

#[test]
fn remove_unknown_tab_is_no_op() {
    let mut f = Fixture::new();
    f.update(0, false);
    f.update(0, false);
    assert_eq!(0, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(0, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
}

#[test]
fn concurrent_tabs_in_session_is_incremental() {
    let mut f = Fixture::new();
    for tab in 0..4 {
        f.update(tab, true);
    }
    assert_eq!(4, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 2));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 3));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 4));
}

#[test]
fn concurrent_tabs_in_session_keep_track_of_removed_tabs() {
    let mut f = Fixture::new();
    f.update(0, true);
    f.update(0, false);
    f.update(1, true);
    f.update(2, true);
    f.update(1, false);
    f.update(2, false);
    f.update(3, true);
    assert_eq!(2, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 2));
}

#[test]
fn concurrent_tabs_in_session_is_not_counted_twice() {
    let mut f = Fixture::new();
    for tab in 0..4 {
        f.update(tab, true);
    }
    for tab in 0..4 {
        f.update(tab, false);
    }
    for tab in 0..4 {
        f.update(tab, true);
    }
    assert_eq!(4, f.total(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 1));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 2));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 3));
    assert_eq!(1, f.count(MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM, 4));
}

#[test]
fn concurrent_tabs_when_starting_added_per_tab() {
    let mut f = Fixture::new();
    f.update(0, true);
    f.update(1, true);
    assert_eq!(2, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 1));

    // Added again: ignored.
    f.update(0, true);
    f.update(1, true);
    assert_eq!(2, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 1));

    // Removing both.
    f.update(0, false);
    f.update(1, false);
    assert_eq!(2, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(1, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 1));

    // Adding both again.
    f.update(0, true);
    f.update(1, true);
    assert_eq!(4, f.total(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM));
    assert_eq!(2, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 0));
    assert_eq!(2, f.count(CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM, 1));
}

#[test]
fn concurrent_tabs_time_requires_two_audible_tabs() {
    let mut f = Fixture::new();
    f.update(0, true);
    f.update(1, true);
    f.clock.advance(TimeDelta::from_millis(1000));
    // No record because concurrent audible tabs still running.
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));

    // No longer concurrent.
    f.update(0, false);
    assert_eq!(1, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_TIME_HISTOGRAM, 1000));

    // Stopping the second tab is a no-op.
    f.update(1, false);
    assert_eq!(1, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_TIME_HISTOGRAM, 1000));
}

#[test]
fn concurrent_tabs_time_runs_as_long_as_two_audible_tabs() {
    let mut f = Fixture::new();
    f.update(0, true);
    f.update(1, true);
    f.clock.advance(TimeDelta::from_millis(1000));
    f.update(2, true);
    f.clock.advance(TimeDelta::from_millis(500));

    // Mutes one of the three audible tabs.
    f.update(1, false);
    // No record because concurrent audible tabs still running.
    assert_eq!(0, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));

    // Mutes the first audible tab.
    f.update(0, false);
    assert_eq!(1, f.total(CONCURRENT_TABS_TIME_HISTOGRAM));
    assert_eq!(1, f.count(CONCURRENT_TABS_TIME_HISTOGRAM, 1500));
}
