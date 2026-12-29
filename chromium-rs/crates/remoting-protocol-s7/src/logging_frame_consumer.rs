// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/client/cli/logging_frame_consumer.{h,cc}`.

use remoting_protocol_s1::frame_consumer::{FrameConsumer, PixelFormat};

/// A frame that owns its pixels, like `webrtc::BasicDesktopFrame` with
/// `FOURCC_ARGB`: four bytes per pixel, rows without padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggingDesktopFrame {
    width: i32,
    height: i32,
    data: Vec<u8>,
}

impl LoggingDesktopFrame {
    /// Allocates a zeroed frame. A negative side is treated as zero.
    pub fn new(width: i32, height: i32) -> Self {
        let width = width.max(0);
        let height = height.max(0);
        let len = usize::try_from(width)
            .ok()
            .zip(usize::try_from(height).ok())
            .and_then(|(w, h)| w.checked_mul(h))
            .and_then(|pixels| pixels.checked_mul(4))
            .unwrap_or(0);
        Self {
            width,
            height,
            data: vec![0; len],
        }
    }

    /// The width of the frame, in pixels.
    pub fn width(&self) -> i32 {
        self.width
    }

    /// The height of the frame, in pixels.
    pub fn height(&self) -> i32 {
        self.height
    }

    /// The pixel bytes, in rows without padding.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

/// Implementation of the `FrameConsumer` interface which allocates memory and
/// logs frame info to the console.
#[derive(Debug, Default)]
pub struct LoggingFrameConsumer;

impl LoggingFrameConsumer {
    pub fn new() -> Self {
        Self
    }
}

impl FrameConsumer for LoggingFrameConsumer {
    type Frame = LoggingDesktopFrame;

    fn allocate_frame(&mut self, size: (i32, i32)) -> LoggingDesktopFrame {
        LoggingDesktopFrame::new(size.0, size.1)
    }

    /// The C++ logs the size with `CLIENT_LOG`. Logging is left out of the
    /// port, so this only drops the frame and runs `done`.
    fn draw_frame(&mut self, frame: LoggingDesktopFrame, done: Box<dyn FnOnce()>) {
        drop(frame);
        done();
    }

    fn get_pixel_format(&mut self) -> PixelFormat {
        PixelFormat::Bgra
    }
}
