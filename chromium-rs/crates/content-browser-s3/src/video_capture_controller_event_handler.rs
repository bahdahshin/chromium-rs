// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/media/video_capture_controller_event_handler.{h,cc}`.
//!
//! [`VideoCaptureControllerEventHandler`] is the interface of the objects that
//! receive the events of a video capture controller: a buffer that is ready,
//! a frame that is dropped, the end of the session, and so on. [`ReadyBuffer`]
//! is the buffer that a ready event carries.
//!
//! The C++ `media::VideoCaptureError` and `media::VideoCaptureFrameDropReason`
//! are the values of the mojom enums of `media/capture/mojom/video_capture_types`,
//! which are used here.

use chromium_base::token::UnguessableToken;
use chromium_mojom::media::capture::mojom::video_capture_buffer::{
    VideoBufferHandle, VideoFrameInfo,
};
use chromium_mojom::media::capture::mojom::video_capture_types::{
    VideoCaptureError, VideoCaptureFrameDropReason,
};
use media_base_s3::capture_version::CaptureVersion;

/// `VideoCaptureControllerID`, the id of a capture controller.
pub type VideoCaptureControllerID = UnguessableToken;

/// `content::ReadyBuffer`: a buffer that a captured frame was written to, with
/// its frame info. The C++ class is move only, and a move leaves the source
/// without a frame info. Moving a Rust value does the same.
#[derive(Debug)]
pub struct ReadyBuffer {
    pub buffer_id: i32,
    /// `media::mojom::VideoFrameInfoPtr`, which may be null.
    pub frame_info: Option<Box<VideoFrameInfo>>,
}

impl ReadyBuffer {
    /// `ReadyBuffer(int buffer_id, media::mojom::VideoFrameInfoPtr frame_info)`.
    pub fn new(buffer_id: i32, frame_info: Option<Box<VideoFrameInfo>>) -> Self {
        Self {
            buffer_id,
            frame_info,
        }
    }
}

/// `content::VideoCaptureControllerEventHandler`: the events of one capture
/// controller. The C++ destructor is protected, so only the implementation
/// owns the object, and the trait has no destructor of its own.
pub trait VideoCaptureControllerEventHandler {
    /// `OnCaptureConfigurationChanged`.
    fn on_capture_configuration_changed(&self, id: &VideoCaptureControllerID);
    /// `OnError`: an error has occurred in the `VideoCaptureDevice`.
    fn on_error(&self, id: &VideoCaptureControllerID, error: VideoCaptureError);
    /// `OnNewBuffer`.
    fn on_new_buffer(
        &self,
        id: &VideoCaptureControllerID,
        buffer_handle: Option<Box<VideoBufferHandle>>,
        buffer_id: i32,
    );
    /// `OnBufferDestroyed`: a previously created buffer has been freed and will
    /// no longer be used.
    fn on_buffer_destroyed(&self, id: &VideoCaptureControllerID, buffer_id: i32);
    /// `OnBufferReady`: a buffer, and optionally scaled versions of it, has been
    /// filled with a captured `VideoFrame`.
    fn on_buffer_ready(&self, id: &VideoCaptureControllerID, buffer: &ReadyBuffer);
    /// `OnFrameDropped`: a frame was dropped, and `OnBufferReady` was never
    /// called for it.
    fn on_frame_dropped(&self, id: &VideoCaptureControllerID, reason: VideoCaptureFrameDropReason);
    /// `OnNewCaptureVersion`: all subsequent buffers have a capture version of
    /// at least `capture_version`.
    fn on_new_capture_version(
        &self,
        id: &VideoCaptureControllerID,
        capture_version: CaptureVersion,
    );
    /// `OnFrameWithEmptyRegionCapture`.
    fn on_frame_with_empty_region_capture(&self, id: &VideoCaptureControllerID);
    /// `OnEnded`: the capture session has ended, and no more frames are sent.
    fn on_ended(&self, id: &VideoCaptureControllerID);
    /// `OnStarted`: the `VideoCaptureDevice` has started the device.
    fn on_started(&self, id: &VideoCaptureControllerID);
    /// `OnStartedUsingGpuDecode`.
    fn on_started_using_gpu_decode(&self, id: &VideoCaptureControllerID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_buffer_keeps_its_id_and_frame_info() {
        let buffer = ReadyBuffer::new(7, None);
        assert_eq!(buffer.buffer_id, 7);
        assert!(buffer.frame_info.is_none());
    }

    #[test]
    fn the_handler_is_object_safe() {
        fn takes_dyn(_handler: &dyn VideoCaptureControllerEventHandler) {}
        let _ = takes_dyn;
    }
}
