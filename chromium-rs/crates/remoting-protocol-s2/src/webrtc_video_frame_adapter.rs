// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_video_frame_adapter.{h,cc}`.
//!
//! The adapter wraps a desktop frame as a WebRTC video frame buffer, so that
//! the encoder can read the frame without a copy. WebRTC is not ported, so
//! [`VideoFrame`] and [`UpdateRect`] are stand-ins with the fields and
//! operations that this file uses. The buffer of the frame is shared with
//! `Rc<RefCell<_>>`, and the encoder takes the desktop frame back out with
//! [`WebrtcVideoFrameAdapter::take_desktop_frame`].

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
use remoting_codec_s1::desktop_frame::DesktopFrame;
use remoting_codec_s1::desktop_region::{rect_height, rect_width};
use remoting_codec_s1::webrtc_video_encoder::FrameStats;

use crate::time_ticks_now;

/// `webrtc::VideoFrameBuffer::Type`. Only `kNative` is used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFrameBufferType {
    Native,
}

/// `webrtc::I420BufferInterface`. The adapter never returns one, because
/// `ToI420` is not implemented, so this type has no values.
#[derive(Debug)]
pub enum I420BufferInterface {}

/// `webrtc::VideoFrame::UpdateRect`: the part of a frame that has changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateRect {
    pub offset_x: i32,
    pub offset_y: i32,
    pub width: i32,
    pub height: i32,
}

impl UpdateRect {
    /// `IsEmpty()`: true if the width or the height is not positive.
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// `Union()`: the smallest rectangle that holds both rectangles. An empty
    /// rectangle adds nothing.
    pub fn union_with(&mut self, other: &UpdateRect) {
        if other.is_empty() {
            return;
        }
        if self.is_empty() {
            *self = *other;
            return;
        }

        let new_offset_x = self.offset_x.min(other.offset_x);
        let new_offset_y = self.offset_y.min(other.offset_y);
        let right = self
            .offset_x
            .saturating_add(self.width)
            .max(other.offset_x.saturating_add(other.width));
        let bottom = self
            .offset_y
            .saturating_add(self.height)
            .max(other.offset_y.saturating_add(other.height));
        self.offset_x = new_offset_x;
        self.offset_y = new_offset_y;
        self.width = right.saturating_sub(new_offset_x);
        self.height = bottom.saturating_sub(new_offset_y);
    }
}

/// A WebRTC video frame, which wraps an adapter.
#[derive(Clone)]
pub struct VideoFrame {
    video_frame_buffer: Rc<RefCell<WebrtcVideoFrameAdapter>>,
    update_rect: UpdateRect,
    timestamp_us: i64,
}

impl VideoFrame {
    /// `video_frame_buffer()`: the buffer that holds the desktop frame.
    pub fn video_frame_buffer(&self) -> &Rc<RefCell<WebrtcVideoFrameAdapter>> {
        &self.video_frame_buffer
    }

    /// `update_rect()`: the rectangle of the frame that changed.
    pub fn update_rect(&self) -> UpdateRect {
        self.update_rect
    }

    /// `timestamp_us()`: the time of the frame, in microseconds.
    pub fn timestamp_us(&self) -> i64 {
        self.timestamp_us
    }
}

/// The buffer of a video frame, which wraps a desktop frame.
pub struct WebrtcVideoFrameAdapter {
    /// `None` once the desktop frame has been taken.
    frame: Option<Box<dyn DesktopFrame>>,
    frame_size: DesktopSize,
    /// `None` once the statistics have been taken.
    frame_stats: Option<Box<FrameStats>>,
}

impl WebrtcVideoFrameAdapter {
    /// `WebrtcVideoFrameAdapter()`. The size is that of `frame`, read now.
    pub fn new(frame: Box<dyn DesktopFrame>, frame_stats: Option<Box<FrameStats>>) -> Self {
        let frame_size = frame.size();
        Self {
            frame: Some(frame),
            frame_size,
            frame_stats,
        }
    }

    /// `CreateVideoFrame()`: a video frame that wraps `desktop_frame`. The
    /// update rectangle is the bounding box of the updated region, so WebRTC
    /// sees only a rectangle, not the region.
    pub fn create_video_frame(
        desktop_frame: Box<dyn DesktopFrame>,
        frame_stats: Option<Box<FrameStats>>,
    ) -> VideoFrame {
        // The rectangle is empty when nothing changed. It must be set
        // explicitly, since an unset rectangle means the whole frame.
        let mut video_update_rect = UpdateRect::default();
        for rect in desktop_frame.updated_region().iter() {
            video_update_rect.union_with(&UpdateRect {
                offset_x: rect.left,
                offset_y: rect.top,
                width: rect_width(&rect),
                height: rect_height(&rect),
            });
        }

        let adapter = Rc::new(RefCell::new(WebrtcVideoFrameAdapter::new(
            desktop_frame,
            frame_stats,
        )));

        VideoFrame {
            video_frame_buffer: adapter,
            update_rect: video_update_rect,
            // WebRTC needs timestamps that increase from one frame to the next.
            timestamp_us: time_ticks_now().since_origin().in_micros(),
        }
    }

    /// `TakeDesktopFrame()`: the desktop frame, which the encoder now owns. The
    /// adapter no longer has it.
    pub fn take_desktop_frame(&mut self) -> Option<Box<dyn DesktopFrame>> {
        self.frame.take()
    }

    /// `TakeFrameStats()`: the statistics of the frame. The encoder moves them
    /// into the encoded frame, and sets the encode times.
    pub fn take_frame_stats(&mut self) -> Option<Box<FrameStats>> {
        self.frame_stats.take()
    }

    /// `type()`: always native.
    pub fn buffer_type(&self) -> VideoFrameBufferType {
        VideoFrameBufferType::Native
    }

    /// `width()`.
    pub fn width(&self) -> i32 {
        self.frame_size.width
    }

    /// `height()`.
    pub fn height(&self) -> i32 {
        self.frame_size.height
    }

    /// `ToI420()`. The C++ code does not implement it, so the result is always
    /// null. The encoder does not need a fallback: it already uses libvpx.
    pub fn to_i420(&mut self) -> Option<I420BufferInterface> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{size, BasicDesktopFrame};
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopRect;

    /// The address of the frame, which identifies it.
    fn address(frame: &dyn DesktopFrame) -> *const () {
        std::ptr::from_ref(frame).cast()
    }

    #[test]
    fn create_video_frame_wraps_desktop_frame() {
        let desktop_frame: Box<dyn DesktopFrame> = Box::new(BasicDesktopFrame::new(size(100, 200)));
        let desktop_frame_address = address(desktop_frame.as_ref());
        let frame_stats = Box::new(FrameStats::default());

        let video_frame =
            WebrtcVideoFrameAdapter::create_video_frame(desktop_frame, Some(frame_stats));

        let wrapped = video_frame
            .video_frame_buffer()
            .borrow_mut()
            .take_desktop_frame();
        assert_eq!(wrapped.as_deref().map(address), Some(desktop_frame_address));
    }

    #[test]
    fn adapter_has_correct_size() {
        let desktop_frame: Box<dyn DesktopFrame> = Box::new(BasicDesktopFrame::new(size(100, 200)));
        let adapter =
            WebrtcVideoFrameAdapter::new(desktop_frame, Some(Box::new(FrameStats::default())));

        assert_eq!(adapter.width(), 100);
        assert_eq!(adapter.height(), 200);
    }

    #[test]
    fn empty_update_region_gives_frame_with_empty_update_rect() {
        let desktop_frame: Box<dyn DesktopFrame> = Box::new(BasicDesktopFrame::new(size(100, 200)));
        let video_frame = WebrtcVideoFrameAdapter::create_video_frame(
            desktop_frame,
            Some(Box::new(FrameStats::default())),
        );

        assert!(video_frame.update_rect().is_empty());
    }

    #[test]
    fn video_update_rect_spans_desktop_update_region() {
        let mut frame = BasicDesktopFrame::new(size(100, 200));
        frame.mutable_updated_region().add_rect(&DesktopRect {
            left: 10,
            top: 20,
            right: 30,
            bottom: 40,
        });
        frame.mutable_updated_region().add_rect(&DesktopRect {
            left: 50,
            top: 60,
            right: 70,
            bottom: 80,
        });
        let desktop_frame: Box<dyn DesktopFrame> = Box::new(frame);

        let video_frame = WebrtcVideoFrameAdapter::create_video_frame(
            desktop_frame,
            Some(Box::new(FrameStats::default())),
        );

        assert_eq!(
            video_frame.update_rect(),
            UpdateRect {
                offset_x: 10,
                offset_y: 20,
                width: 60,
                height: 60,
            }
        );
    }
}
