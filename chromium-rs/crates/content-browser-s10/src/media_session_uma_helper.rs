// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/session/media_session_uma_helper.{h,cc}`.
//!
//! The helper measures how long a media session is active and how long
//! picture-in-picture is used in it, and records the times into UMA histograms.
//! The histograms go to the `Histograms` given to the constructor, and the
//! clock is a `Clock`, which `set_clock_for_test` can replace.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::audible_metrics::DefaultTickClock;

/// `Media.Session.EnterPictureInPictureV2`.
pub const ENTER_PICTURE_IN_PICTURE_HISTOGRAM: &str = "Media.Session.EnterPictureInPictureV2";
/// `Media.Session.ActiveTime`.
pub const ACTIVE_TIME_HISTOGRAM: &str = "Media.Session.ActiveTime";
/// `Media.Session.PictureInPicture.TotalTimeForSession`.
pub const PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_HISTOGRAM: &str =
    "Media.Session.PictureInPicture.TotalTimeForSession";
/// `Media.Session.PictureInPicture.TotalTimeForSessionV2`.
pub const PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_V2_HISTOGRAM: &str =
    "Media.Session.PictureInPicture.TotalTimeForSessionV2";

/// `MediaSessionUmaHelper::EnterPictureInPictureType`. These values are
/// persisted to logs. Entries should not be renumbered and numeric values
/// should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterPictureInPictureType {
    /// `EnterPictureInPicture` was called for the default handler provided by
    /// `MediaSessionImpl`.
    DefaultManual = 0,
    /// `EnterPictureInPicture` was called for an enterpictureinpicture handler
    /// provided by the website.
    RegisteredManual = 1,
    /// `EnterAutoPictureInPicture` was called for an enterpictureinpicture
    /// handler provided by the website.
    RegisteredAutomatic = 2,
    /// `EnterAutoPictureInPicture` was called for the default handler provided
    /// by `MediaSessionImpl`.
    DefaultAutomatic = 3,
}

impl EnterPictureInPictureType {
    /// `kMaxValue`, which is `kDefaultAutomatic`.
    pub const K_MAX_VALUE: Self = Self::DefaultAutomatic;
}

/// `MediaSessionUmaHelper`.
pub struct MediaSessionUmaHelper {
    total_active_time: TimeDelta,
    current_active_time: TimeTicks,
    current_enter_pip_time: Option<TimeTicks>,
    total_pip_time_for_session: Option<TimeDelta>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

impl MediaSessionUmaHelper {
    /// The constructor. Records into `histograms`, and reads the process clock.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            total_active_time: TimeDelta::default(),
            current_active_time: TimeTicks::default(),
            current_enter_pip_time: None,
            total_pip_time_for_session: None,
            clock: Rc::new(DefaultTickClock),
            histograms,
        }
    }

    /// `RecordEnterPictureInPicture`.
    pub fn record_enter_picture_in_picture(&self, type_: EnterPictureInPictureType) {
        self.histograms
            .record(ENTER_PICTURE_IN_PICTURE_HISTOGRAM, type_ as i64);
    }

    /// `OnSessionActive`.
    pub fn on_session_active(&mut self) {
        self.current_active_time = self.clock.now_ticks();
    }

    /// `OnSessionSuspended`.
    pub fn on_session_suspended(&mut self) {
        if self.current_active_time.is_null() {
            return;
        }
        self.total_active_time += self.clock.now_ticks() - self.current_active_time;
        self.current_active_time = TimeTicks::default();
    }

    /// `OnSessionInactive`.
    pub fn on_session_inactive(&mut self) {
        if !self.current_active_time.is_null() {
            self.total_active_time += self.clock.now_ticks() - self.current_active_time;
            self.current_active_time = TimeTicks::default();
        }
        if self.total_active_time == TimeDelta::default() {
            return;
        }
        // UMA_HISTOGRAM_LONG_TIMES records milliseconds.
        self.histograms
            .record(ACTIVE_TIME_HISTOGRAM, self.total_active_time.in_millis());
        self.total_active_time = TimeDelta::default();
    }

    /// `OnServiceDestroyed`: records the picture-in-picture time of the session,
    /// if there was any.
    pub fn on_service_destroyed(&mut self) {
        let Some(total) = self.total_pip_time_for_session else {
            return;
        };
        // UMA_HISTOGRAM_LONG_TIMES and UMA_HISTOGRAM_CUSTOM_TIMES record
        // milliseconds.
        self.histograms.record(
            PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_HISTOGRAM,
            total.in_millis(),
        );
        self.histograms.record(
            PICTURE_IN_PICTURE_TOTAL_TIME_FOR_SESSION_V2_HISTOGRAM,
            total.in_millis(),
        );
        self.total_pip_time_for_session = None;
    }

    /// `OnMediaPictureInPictureChanged`.
    pub fn on_media_picture_in_picture_changed(&mut self, is_picture_in_picture: bool) {
        if is_picture_in_picture {
            self.current_enter_pip_time = Some(self.clock.now_ticks());
            return;
        }
        let Some(enter_time) = self.current_enter_pip_time else {
            return;
        };
        let total_pip_time = self.clock.now_ticks() - enter_time;
        self.current_enter_pip_time = None;
        match self.total_pip_time_for_session.as_mut() {
            None => self.total_pip_time_for_session = Some(total_pip_time),
            Some(total) => *total += total_pip_time,
        }
    }

    /// `SetClockForTest`.
    pub fn set_clock_for_test(&mut self, testing_clock: Rc<dyn Clock>) {
        self.clock = testing_clock;
    }
}
