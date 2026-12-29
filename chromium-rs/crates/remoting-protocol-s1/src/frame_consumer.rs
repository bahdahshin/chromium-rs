// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/frame_consumer.h`.

/// The pixel formats that the platforms need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// Used by the Pepper plugin.
    Bgra,
    /// Used for Android's Bitmap class.
    Rgba,
}

/// Receives the frames of a session. `Frame` is the `webrtc::DesktopFrame`
/// of the C++ interface, which is not ported. A size is `(width, height)`.
pub trait FrameConsumer {
    type Frame;

    /// Allocates a frame of the given size.
    fn allocate_frame(&mut self, size: (i32, i32)) -> Self::Frame;

    /// Draws `frame`, then calls `done` when the frame is no longer used.
    fn draw_frame(&mut self, frame: Self::Frame, done: Box<dyn FnOnce()>);

    /// Returns the preferred pixel encoding for the platform.
    fn get_pixel_format(&mut self) -> PixelFormat;
}
