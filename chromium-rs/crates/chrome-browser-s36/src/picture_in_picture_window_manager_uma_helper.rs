// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histograms of Picture-in-Picture windows. Port of
//! `chrome/browser/picture_in_picture/picture_in_picture_window_manager_uma_helper.{h,cc}`.
//!
//! The C++ records into the global histogram system. Here the histograms are
//! passed in as `Histograms`, which tests can read.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Name of the histogram of the total time of a window.
pub const TOTAL_TIME_HISTOGRAM: &str = "Media.PictureInPicture.Window.TotalTime";
/// Name of the histogram of the total time of a window, for longer times.
pub const TOTAL_TIME_V2_HISTOGRAM: &str = "Media.PictureInPicture.Window.TotalTimeV2";
/// Name of the histogram of the Document Picture-in-Picture create results.
pub const DOCUMENT_PIP_CREATE_RESULT_HISTOGRAM: &str =
    "Media.DocumentPictureInPicture.CreateResult";

/// `base::DefaultTickClock`: the system clock. Ticks count from the first call.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultTickClock;

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let elapsed = START.get_or_init(Instant::now).elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `PictureInPictureWindowManagerUmaHelper::DocumentPipCreateResult`. The
/// values are persisted to logs and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DocumentPipCreateResult {
    /// A request reached Picture-in-Picture-specific browser-navigation validation.
    Attempt = 0,
    /// The window's first successful compositor presentation was observed.
    Success = 1,
    /// The opener's URL is not allowed to open Document Picture-in-Picture.
    UnsupportedOpenerUrl = 2,
    /// There is no usable opener.
    InvalidOpener = 3,
    /// The child WebContents has no Picture-in-Picture window options.
    MissingPipOptions = 4,
    /// Entering Picture-in-Picture failed after validation.
    EnterRejected = 5,
}

impl DocumentPipCreateResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EnterRejected;
}

/// Records the time that Picture-in-Picture windows are open.
pub struct PictureInPictureWindowManagerUmaHelper {
    current_enter_pip_time: Option<TimeTicks>,
    clock: Rc<dyn Clock>,
}

impl Default for PictureInPictureWindowManagerUmaHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl PictureInPictureWindowManagerUmaHelper {
    /// Uses the system clock.
    pub fn new() -> Self {
        Self {
            current_enter_pip_time: None,
            clock: Rc::new(DefaultTickClock),
        }
    }

    /// Records the total time spent in a Picture-in-Picture window, regardless of
    /// the window type (document or video) and the reason for closing it. Each
    /// call with `true` starts the time, and the first call with `false` after
    /// it records the time. Two histograms are recorded in milliseconds.
    pub fn maybe_record_picture_in_picture_changed(
        &mut self,
        is_picture_in_picture: bool,
        histograms: &Histograms,
    ) {
        if is_picture_in_picture {
            self.current_enter_pip_time = Some(self.clock.now_ticks());
            return;
        }

        let Some(enter_time) = self.current_enter_pip_time else {
            return;
        };
        let total_pip_time = self.clock.now_ticks() - enter_time;
        self.current_enter_pip_time = None;

        histograms.record(TOTAL_TIME_HISTOGRAM, total_pip_time.in_millis());
        histograms.record(TOTAL_TIME_V2_HISTOGRAM, total_pip_time.in_millis());
    }

    /// Replaces the clock with `clock`, for tests.
    pub fn set_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock;
    }

    /// Records an attempt or an outcome for a request that reaches Document
    /// Picture-in-Picture validation.
    pub fn record_document_pip_create_result(
        result: DocumentPipCreateResult,
        histograms: &Histograms,
    ) {
        histograms.record(DOCUMENT_PIP_CREATE_RESULT_HISTOGRAM, result as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// Creates a helper with a test clock that is moved by the test.
    fn helper_with_clock() -> (PictureInPictureWindowManagerUmaHelper, TestClock) {
        let clock = TestClock::default();
        let mut helper = PictureInPictureWindowManagerUmaHelper::new();
        helper.set_clock_for_test(Rc::new(clock.clone()));
        (helper, clock)
    }

    #[test]
    fn enter_and_close_pip_does_commit() {
        let (mut helper, clock) = helper_with_clock();
        let histograms = Histograms::default();
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(3000));
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        assert_eq!(1, histograms.total(TOTAL_TIME_HISTOGRAM));
        assert_eq!(1, histograms.count(TOTAL_TIME_HISTOGRAM, 3000));
    }

    #[test]
    fn enter_and_repeatedly_close_pip_does_commit() {
        let (mut helper, clock) = helper_with_clock();
        let histograms = Histograms::default();
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(3000));
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        clock.advance(TimeDelta::from_millis(2000));
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        assert_eq!(1, histograms.total(TOTAL_TIME_HISTOGRAM));
        assert_eq!(1, histograms.count(TOTAL_TIME_HISTOGRAM, 3000));
    }

    #[test]
    fn close_and_repeatedly_enter_pip_does_not_commit() {
        let (mut helper, clock) = helper_with_clock();
        let histograms = Histograms::default();
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        clock.advance(TimeDelta::from_millis(3000));
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(2000));
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        assert_eq!(0, histograms.total(TOTAL_TIME_HISTOGRAM));
    }

    #[test]
    fn close_repeatedly_enter_then_close_pip_does_commit() {
        let (mut helper, clock) = helper_with_clock();
        let histograms = Histograms::default();
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        clock.advance(TimeDelta::from_millis(3000));
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(2000));
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(1000));
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        assert_eq!(1, histograms.total(TOTAL_TIME_HISTOGRAM));
        assert_eq!(1, histograms.count(TOTAL_TIME_HISTOGRAM, 1000));
    }

    #[test]
    fn both_total_time_histograms_get_the_sample() {
        let (mut helper, clock) = helper_with_clock();
        let histograms = Histograms::default();
        helper.maybe_record_picture_in_picture_changed(true, &histograms);
        clock.advance(TimeDelta::from_millis(250));
        helper.maybe_record_picture_in_picture_changed(false, &histograms);
        assert_eq!(1, histograms.count(TOTAL_TIME_V2_HISTOGRAM, 250));
    }

    #[test]
    fn create_result_values() {
        let histograms = Histograms::default();
        PictureInPictureWindowManagerUmaHelper::record_document_pip_create_result(
            DocumentPipCreateResult::EnterRejected,
            &histograms,
        );
        assert_eq!(1, histograms.count(DOCUMENT_PIP_CREATE_RESULT_HISTOGRAM, 5));
        assert_eq!(5, DocumentPipCreateResult::MAX_VALUE as i64);
    }
}
