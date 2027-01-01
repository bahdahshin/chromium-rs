// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/video_capture/video_capturer_source.{h,cc}`.

use crate::video_capture::VideoCaptureCallbacks;
use ash_system_s1::video_capture_types::{VideoCaptureFormats, VideoCaptureParams};
use media_capture_s1::video_capture_feedback::{VideoCaptureFeedback, VideoCaptureFeedbackCB};
use std::rc::Rc;

/// `blink::VideoCaptureRunState`: whether the capture device runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum VideoCaptureRunState {
    Running = 0,
    Stopped = 1,
    SystemPermissionsError = 2,
    CameraBusyError = 3,
    StartTimeoutError = 4,
}

/// `VideoCapturerSource::VideoCaptureRunningCallbackCB`.
pub type VideoCaptureRunningCallbackCB = Rc<dyn Fn(VideoCaptureRunState)>;

/// `blink::VideoCapturerSource`: the source of captured video. An
/// implementation calls the frame callback with new frames.
pub trait VideoCapturerSource {
    /// Returns the formats that are preferred and can be used now. The list
    /// may be empty when no formats are known.
    fn get_preferred_formats(&mut self) -> VideoCaptureFormats;

    /// Starts capturing with `params`. `running_callback` is called with true
    /// once capturing started, and with false when it fails to start or stops
    /// because of an external event. Implementations may reject the call by
    /// calling it with false.
    fn start_capture(
        &mut self,
        params: &VideoCaptureParams,
        video_capture_callbacks: VideoCaptureCallbacks,
        running_callback: VideoCaptureRunningCallbackCB,
    );

    /// Returns a callback that receives the feedback of the consumer. The C++
    /// returns `base::DoNothing()`, which is the default here.
    fn get_feedback_callback(&self) -> VideoCaptureFeedbackCB {
        Rc::new(|_: &VideoCaptureFeedback| {})
    }

    /// Asks the source for a refresh frame. The default does nothing, and a
    /// source need not honour the request.
    fn request_refresh_frame(&mut self) {}

    /// Optionally suspends frame delivery. The source need not honour it.
    fn maybe_suspend(&mut self) {}

    /// Resumes frame delivery if it was suspended. Otherwise it does nothing.
    fn resume(&mut self) {}

    /// Stops capturing and clears all callbacks.
    fn stop_capture(&mut self);

    /// Hints that an alpha channel can be ignored and discarded.
    fn set_can_discard_alpha(&mut self, _can_discard_alpha: bool) {}

    /// Sends a log message to the source.
    fn on_log(&mut self, _message: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NullSource;

    impl VideoCapturerSource for NullSource {
        fn get_preferred_formats(&mut self) -> VideoCaptureFormats {
            Vec::new()
        }

        fn start_capture(
            &mut self,
            _params: &VideoCaptureParams,
            _video_capture_callbacks: VideoCaptureCallbacks,
            running_callback: VideoCaptureRunningCallbackCB,
        ) {
            running_callback(VideoCaptureRunState::Running);
        }

        fn stop_capture(&mut self) {}
    }

    #[test]
    fn run_state_values() {
        assert_eq!(0, VideoCaptureRunState::Running as i32);
        assert_eq!(4, VideoCaptureRunState::StartTimeoutError as i32);
    }

    #[test]
    fn feedback_callback_does_nothing_by_default() {
        let source = NullSource;
        let callback = source.get_feedback_callback();
        let feedback = VideoCaptureFeedback {
            resource_utilization: 0.5,
            max_framerate_fps: 30.0,
            max_pixels: 1920 * 1080,
            require_mapped_frame: false,
            frame_id: None,
        };
        callback(&feedback);
    }
}
