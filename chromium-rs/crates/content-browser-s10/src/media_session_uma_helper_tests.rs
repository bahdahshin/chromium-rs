// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/session/media_session_uma_helper_unittest.cc`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, TimeDelta};

use crate::media_session_uma_helper::{
    MediaSessionUmaHelper, ACTIVE_TIME_HISTOGRAM,
    PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_HISTOGRAM,
};

/// `MediaSessionUmaHelperTest`: the helper, the histograms it records into and a
/// test clock.
struct Fixture {
    helper: MediaSessionUmaHelper,
    histograms: Histograms,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let mut helper = MediaSessionUmaHelper::new(histograms.clone());
        helper.set_clock_for_test(Rc::new(clock.clone()));
        Self {
            helper,
            histograms,
            clock,
        }
    }

    fn advance(&self, ms: i64) {
        self.clock.advance(TimeDelta::from_millis(ms));
    }

    fn active_time_total(&self) -> usize {
        self.histograms.total(ACTIVE_TIME_HISTOGRAM)
    }

    fn active_time_count(&self, ms: i64) -> usize {
        self.histograms.count(ACTIVE_TIME_HISTOGRAM, ms)
    }

    fn pip_total(&self) -> usize {
        self.histograms
            .total(PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_HISTOGRAM)
    }

    fn pip_count(&self, ms: i64) -> usize {
        self.histograms
            .count(PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_HISTOGRAM, ms)
    }
}

#[test]
fn create_and_kill_does_nothing() {
    let histograms = Histograms::default();
    {
        let _helper = MediaSessionUmaHelper::new(histograms.clone());
    }
    assert_eq!(0, histograms.total(ACTIVE_TIME_HISTOGRAM));
}

#[test]
fn activation_not_terminated_does_not_commit() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    assert_eq!(0, f.active_time_total());
}

#[test]
fn suspend_activation_not_terminated_does_not_commit() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    assert_eq!(0, f.active_time_total());
}

#[test]
fn full_activation() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(1000));
}

#[test]
fn activation_cycle_with_suspend() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(2000));
}

#[test]
fn activation_cycle_with_multiple_suspend() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(3000));
}

#[test]
fn multiple_activations() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    assert_eq!(2, f.active_time_total());
    assert_eq!(1, f.active_time_count(2000));
    assert_eq!(1, f.active_time_count(3000));
}

#[test]
fn multiple_activation_calls() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_active();
    f.advance(2000);
    f.helper.on_session_active();
    f.advance(500);
    f.helper.on_session_inactive();
    // Calling OnSessionActive() multiple times reset the start time of the
    // session.
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(500));
}

#[test]
fn multiple_suspend_calls_while_suspended() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_suspended();
    f.advance(2000);
    f.helper.on_session_suspended();
    f.advance(500);
    f.helper.on_session_suspended();
    f.helper.on_session_inactive();
    // If the session is already suspended, OnSessionSuspended() calls are
    // ignored.
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(1000));
}

#[test]
fn multiple_suspend_calls_while_inactive() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(1000);
    f.helper.on_session_inactive();
    f.advance(2000);
    f.helper.on_session_suspended();
    f.advance(500);
    f.helper.on_session_suspended();
    f.helper.on_session_inactive();
    // If the session is already inactive, OnSessionSuspended() calls are
    // ignored.
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(1000));
}

#[test]
fn multiple_inactive_calls() {
    let mut f = Fixture::new();
    f.helper.on_session_active();
    f.advance(3000);
    f.helper.on_session_inactive();
    f.advance(2000);
    f.helper.on_session_inactive();
    f.advance(500);
    f.helper.on_session_inactive();
    // If the session is already inactive, OnSessionInactive() calls are
    // ignored.
    assert_eq!(1, f.active_time_total());
    assert_eq!(1, f.active_time_count(3000));
}

#[test]
fn on_service_destroyed_without_total_time_does_not_commit() {
    let mut f = Fixture::new();
    f.helper.on_service_destroyed();
    f.advance(1000);
    assert_eq!(0, f.pip_total());
}

#[test]
fn enter_and_close_pip_multiple_times_does_commit_total_pip_time() {
    let mut f = Fixture::new();
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(4000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(3000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(2000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_service_destroyed();
    assert_eq!(1, f.pip_total());
    assert_eq!(1, f.pip_count(9000));
}

#[test]
fn enter_and_close_pip_does_commit_total_pip_time() {
    let mut f = Fixture::new();
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(3000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_service_destroyed();
    assert_eq!(1, f.pip_total());
    assert_eq!(1, f.pip_count(3000));
}

#[test]
fn enter_and_repeatedly_close_pip_does_commit_total_pip_time() {
    let mut f = Fixture::new();
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(3000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.advance(2000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_service_destroyed();
    assert_eq!(1, f.pip_total());
    assert_eq!(1, f.pip_count(3000));
}

#[test]
fn close_and_repeatedly_enter_pip_does_not_commit_total_pip_time() {
    let mut f = Fixture::new();
    f.helper.on_media_picture_in_picture_changed(false);
    f.advance(3000);
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(2000);
    f.helper.on_media_picture_in_picture_changed(true);
    f.helper.on_service_destroyed();
    assert_eq!(0, f.pip_total());
}

#[test]
fn close_repeatedly_enter_then_close_pip_does_commit_total_pip_time() {
    let mut f = Fixture::new();
    f.helper.on_media_picture_in_picture_changed(false);
    f.advance(3000);
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(2000);
    f.helper.on_media_picture_in_picture_changed(true);
    f.advance(1000);
    f.helper.on_media_picture_in_picture_changed(false);
    f.helper.on_service_destroyed();
    assert_eq!(1, f.pip_total());
    assert_eq!(1, f.pip_count(1000));
}
