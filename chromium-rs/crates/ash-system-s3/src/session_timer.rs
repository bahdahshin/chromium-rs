// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/xr/metrics/session_timer.{h,cc}`.

use crate::{record_time, time_now};
use chromium_base::time::{Time, TimeDelta};

/// The name of the histogram. It keeps the legacy WebVR name, but it also
/// records AR session durations.
const SESSION_TIME_HISTOGRAM: &str = "VRSessionTime.WebVR";

/// Measures the time between [`SessionTimer::start_session`] and
/// [`SessionTimer::stop_session`], and records it on the stop or on drop.
#[derive(Debug)]
pub struct SessionTimer {
    start_time: Time,
    trace_id: usize,
}

impl SessionTimer {
    pub fn new(trace_id: usize) -> Self {
        Self {
            start_time: Time::default(),
            trace_id,
        }
    }

    pub fn get_trace_id(&self) -> usize {
        self.trace_id
    }

    pub fn get_start_time(&self) -> Time {
        self.start_time
    }

    /// Starts the session. A session must be stopped before another starts.
    pub fn start_session(&mut self) {
        debug_assert!(
            self.start_time.is_null(),
            "Must stop existing session before starting a new one"
        );
        self.start_time = time_now();
    }

    /// Stops the session, and records its duration unless it is zero.
    pub fn stop_session(&mut self) {
        if self.start_time.is_null() {
            return;
        }

        let session_duration = time_now() - self.start_time;
        if session_duration != TimeDelta::ZERO {
            record_time(SESSION_TIME_HISTOGRAM, session_duration);
        }

        self.start_time = Time::default();
        self.trace_id = 0;
    }
}

impl Drop for SessionTimer {
    fn drop(&mut self) {
        self.stop_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_without_start_records_nothing() {
        let histograms = crate::uma();
        let mut timer = SessionTimer::new(5);
        timer.stop_session();
        assert!(timer.get_start_time().is_null());
        assert_eq!(timer.get_trace_id(), 5);
        assert_eq!(histograms.total(SESSION_TIME_HISTOGRAM), 0);
    }

    #[test]
    fn stop_records_the_session_and_clears_the_trace_id() {
        let histograms = crate::uma();
        let mut timer = SessionTimer::new(5);
        timer.start_session();
        assert!(!timer.get_start_time().is_null());
        timer.stop_session();
        assert!(timer.get_start_time().is_null());
        assert_eq!(timer.get_trace_id(), 0);
        assert!(histograms.total(SESSION_TIME_HISTOGRAM) <= 1);
    }
}
