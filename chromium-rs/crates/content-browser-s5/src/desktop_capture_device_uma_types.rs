// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/media/capture/desktop_capture_device_uma_types`: the
//! counters of desktop capture, recorded in the `WebRTC.DesktopCaptureCounters`
//! histogram.

use chromium_base::metrics::Histograms;

/// The histogram that the counters go to.
pub const DESKTOP_CAPTURE_COUNTERS_HISTOGRAM: &str = "WebRTC.DesktopCaptureCounters";

/// `content::DesktopCaptureCounters`. The values are the C++ enum's values, in
/// the same order, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopCaptureCounters {
    ScreenCapturerCreated,
    WindowCapturerCreated,
    FirstScreenCaptureSucceeded,
    FirstScreenCaptureFailed,
    FirstWindowCaptureSucceeded,
    FirstWindowCaptureFailed,
    TabVideoCapturerCreated,
    TabAudioCapturerCreated,
    SystemLoopbackAudioCapturerCreated,
    ScreenCapturerCreatedWithAudio,
    ScreenCapturerCreatedWithoutAudio,
    TabVideoCapturerCreatedWithAudio,
    TabVideoCapturerCreatedWithoutAudio,
    ScreenCapturerPermanentError,
    WindowCapturerPermanentError,
    DesktopCaptureScreenlockStop,
    DesktopCaptureNotificationStop,
    DesktopCaptureNotificationChangeSource,
    DesktopCaptureCounterBoundary,
}

impl DesktopCaptureCounters {
    /// The value that is recorded for the counter.
    pub fn value(self) -> i64 {
        self as i64
    }
}

/// `content::IncrementDesktopCaptureCounter()`: records one sample of `counter`
/// in the `WebRTC.DesktopCaptureCounters` histogram. The histograms are passed in,
/// since there is no global histogram state.
pub fn increment_desktop_capture_counter(histograms: &Histograms, counter: DesktopCaptureCounters) {
    histograms.record(DESKTOP_CAPTURE_COUNTERS_HISTOGRAM, counter.value());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_cpp_enum() {
        assert_eq!(0, DesktopCaptureCounters::ScreenCapturerCreated.value());
        assert_eq!(1, DesktopCaptureCounters::WindowCapturerCreated.value());
        assert_eq!(
            13,
            DesktopCaptureCounters::ScreenCapturerPermanentError.value()
        );
        assert_eq!(
            17,
            DesktopCaptureCounters::DesktopCaptureNotificationChangeSource.value()
        );
        assert_eq!(
            18,
            DesktopCaptureCounters::DesktopCaptureCounterBoundary.value()
        );
    }

    #[test]
    fn increment_records_the_sample() {
        let histograms = Histograms::default();
        increment_desktop_capture_counter(
            &histograms,
            DesktopCaptureCounters::TabAudioCapturerCreated,
        );
        increment_desktop_capture_counter(
            &histograms,
            DesktopCaptureCounters::TabAudioCapturerCreated,
        );
        assert_eq!(2, histograms.count("WebRTC.DesktopCaptureCounters", 7));
        assert_eq!(2, histograms.total("WebRTC.DesktopCaptureCounters"));
    }
}
