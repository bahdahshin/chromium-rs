// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of the WebRTC library for the video tracks of a media stream:
//! traits and plain types with the WebRTC names in Rust style, as in
//! [`crate::webrtc_api`]. `WebrtcVideoRendererAdapter` of
//! `remoting-protocol-s6` uses them.

use std::rc::Weak;
use std::sync::Arc;

use remoting_protocol_s3::webrtc_video_track_source::VideoSinkInterface;

/// `webrtc::VideoTrackInterface`: the calls that the adapter makes on a track.
pub trait VideoTrack {
    /// `AddOrUpdateSink(sink, VideoSinkWants())`. The wants are the defaults.
    fn add_or_update_sink(&self, sink: Weak<dyn VideoSinkInterface<VideoFrame>>);

    /// `RemoveSink(sink)`. The sink is the one that was added, which the track
    /// compares by identity.
    fn remove_sink(&self, sink: &Weak<dyn VideoSinkInterface<VideoFrame>>);
}

/// `webrtc::PlanarYuv8Buffer`: the planes of an I420 or an I444 frame. A plane
/// is a slice that holds its rows, each `stride` bytes after the last.
pub trait PlanarYuv8Buffer: Send + Sync {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    fn chroma_width(&self) -> i32;
    fn chroma_height(&self) -> i32;
    fn data_y(&self) -> &[u8];
    fn stride_y(&self) -> i32;
    fn data_u(&self) -> &[u8];
    fn stride_u(&self) -> i32;
    fn data_v(&self) -> &[u8];
    fn stride_v(&self) -> i32;
}

/// `webrtc::VideoFrameBuffer::Type`, for the types that the adapter reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFrameBufferType {
    I420,
    I444,
    Native,
}

/// `webrtc::VideoFrameBuffer`. A buffer is read on the worker thread, so it is
/// `Send` and `Sync`.
pub trait VideoFrameBuffer: Send + Sync {
    fn buffer_type(&self) -> VideoFrameBufferType;
    fn width(&self) -> i32;
    fn height(&self) -> i32;

    /// `GetI444()`: the planes of an I444 buffer. Called only for those.
    fn get_i444(&self) -> Option<Arc<dyn PlanarYuv8Buffer>>;

    /// `ToI420()`: the planes of the buffer as I420, or `None` if the buffer
    /// cannot be converted.
    fn to_i420(&self) -> Option<Arc<dyn PlanarYuv8Buffer>>;
}

/// `webrtc::VideoFrame`, as far as the adapter reads it.
#[derive(Clone)]
pub struct VideoFrame {
    video_frame_buffer: Arc<dyn VideoFrameBuffer>,
    rtp_timestamp: u32,
    timestamp_us: i64,
}

impl VideoFrame {
    /// `VideoFrame::Builder()`.
    pub fn builder() -> VideoFrameBuilder {
        VideoFrameBuilder::default()
    }

    /// `video_frame_buffer()`.
    pub fn video_frame_buffer(&self) -> &Arc<dyn VideoFrameBuffer> {
        &self.video_frame_buffer
    }

    /// `rtp_timestamp()`.
    pub fn rtp_timestamp(&self) -> u32 {
        self.rtp_timestamp
    }

    /// `timestamp_us()`.
    pub fn timestamp_us(&self) -> i64 {
        self.timestamp_us
    }
}

/// `webrtc::VideoFrame::Builder`.
#[derive(Default)]
pub struct VideoFrameBuilder {
    video_frame_buffer: Option<Arc<dyn VideoFrameBuffer>>,
    rtp_timestamp: u32,
    timestamp_us: i64,
}

impl VideoFrameBuilder {
    /// `set_video_frame_buffer()`.
    pub fn set_video_frame_buffer(mut self, buffer: Arc<dyn VideoFrameBuffer>) -> Self {
        self.video_frame_buffer = Some(buffer);
        self
    }

    /// `set_rtp_timestamp()`.
    pub fn set_rtp_timestamp(mut self, rtp_timestamp: u32) -> Self {
        self.rtp_timestamp = rtp_timestamp;
        self
    }

    /// `set_timestamp_us()`.
    pub fn set_timestamp_us(mut self, timestamp_us: i64) -> Self {
        self.timestamp_us = timestamp_us;
        self
    }

    /// `build()`. Returns `None` if no buffer was set, which the C++ builder
    /// does not allow.
    pub fn build(self) -> Option<VideoFrame> {
        Some(VideoFrame {
            video_frame_buffer: self.video_frame_buffer?,
            rtp_timestamp: self.rtp_timestamp,
            timestamp_us: self.timestamp_us,
        })
    }
}
