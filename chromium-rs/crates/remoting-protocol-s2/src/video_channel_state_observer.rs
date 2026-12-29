// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/video_channel_state_observer.h`.
//!
//! `webrtc::EncodedImageCallback::Result` is not in the source tree. Its values
//! are typed from memory, and were not compared with the WebRTC headers.

use remoting_codec_s1::webrtc_video_encoder::EncodedFrame;

/// `webrtc::EncodedImageCallback::Result::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodedImageCallbackError {
    Ok,
    ErrorSendFailed,
}

/// `webrtc::EncodedImageCallback::Result`: the outcome of sending a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodedImageCallbackResult {
    pub error: EncodedImageCallbackError,
    /// The frame ID that WebRTC assigned, when the frame was sent.
    pub frame_id: u32,
    pub drop_next_frame: bool,
}

/// `VideoChannelStateObserver`: told when an encoded frame has been sent.
pub trait VideoChannelStateObserver {
    /// Called after the encoded frame is sent through the WebRTC registered
    /// callback. It is only called if the encoder returned a non-null frame.
    fn on_encoded_frame_sent(&mut self, result: EncodedImageCallbackResult, frame: &EncodedFrame);
}
