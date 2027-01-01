// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/media/video_capture.h`.
//!
//! Callbacks are `Rc<dyn Fn>`, as `base::RepeatingCallback` is copyable and
//! shared. A null C++ callback is `None`.

use ash_system_s1::video_capture_types::VideoCaptureFrameDropReason;
use chromium_base::time::TimeTicks;
use media_base_s3::capture_version::CaptureVersion;
use media_base_s7::video_frame::VideoFrame;
use media_capture_s1::video_capture_feedback::VideoCaptureFeedbackCB;
use std::rc::Rc;

/// `blink::VideoCaptureDeliverFrameCB`. `estimated_capture_time` is the local
/// time at which the frame was generated, or the time it is due to play out.
/// Its presentation timestamp is `video_frame.timestamp()`.
pub type VideoCaptureDeliverFrameCB = Rc<dyn Fn(Rc<VideoFrame>, TimeTicks)>;

/// `blink::VideoCaptureNotifyFrameDroppedCB`, for the MediaStreamTrack
/// statistics.
pub type VideoCaptureNotifyFrameDroppedCB = Rc<dyn Fn(VideoCaptureFrameDropReason)>;

/// `blink::VideoCaptureVersionCB`: called when a new capture version applies.
pub type VideoCaptureVersionCB = Rc<dyn Fn(CaptureVersion)>;

/// `blink::VideoCaptureDeviceFormatsCB`, a `base::OnceCallback`.
pub type VideoCaptureDeviceFormatsCB =
    Box<dyn FnOnce(&ash_system_s1::video_capture_types::VideoCaptureFormats)>;

/// `blink::VideoCaptureFeedbackCB`, which is `media::VideoCaptureFeedbackCB`.
pub type VideoCaptureFeedbackCallback = VideoCaptureFeedbackCB;

/// `blink::VideoCaptureState`: the state of the capture device, as the browser
/// process reports it to the renderer. The values are sent over Mojo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum VideoCaptureState {
    Starting = 0,
    Started = 1,
    Paused = 2,
    Resumed = 3,
    Stopping = 4,
    Stopped = 5,
    Error = 6,
    ErrorSystemPermissionsDenied = 7,
    ErrorCameraBusy = 8,
    Ended = 9,
    ErrorStartTimeout = 10,
}

impl VideoCaptureState {
    /// `VIDEO_CAPTURE_STATE_LAST`, which is `VIDEO_CAPTURE_STATE_ERROR_START_TIMEOUT`.
    pub const LAST: Self = Self::ErrorStartTimeout;
}

/// `blink::VideoCaptureStateUpdateCB`.
pub type VideoCaptureStateUpdateCB = Rc<dyn Fn(VideoCaptureState)>;

/// `blink::VideoCaptureCallbacks`: the callbacks that deliver frames to a
/// MediaStreamVideoTrack for screen content capture. A missing callback is
/// `None`, which is the C++ null callback.
#[derive(Clone, Default)]
pub struct VideoCaptureCallbacks {
    /// Called when a new video frame is available.
    pub deliver_frame_cb: Option<VideoCaptureDeliverFrameCB>,
    /// Called when a video frame is dropped.
    pub frame_dropped_cb: Option<VideoCaptureNotifyFrameDroppedCB>,
    /// Called when the capture version is updated.
    pub capture_version_cb: Option<VideoCaptureVersionCB>,
    /// Called when the capturer state is updated.
    pub state_update_cb: Option<VideoCaptureStateUpdateCB>,
}
