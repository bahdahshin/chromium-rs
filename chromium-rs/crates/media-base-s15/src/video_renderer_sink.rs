// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_renderer_sink.h`: the interface of a sink that
//! draws video frames.

use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s7::video_frame::VideoFrame;

/// The mode in which `RenderCallback::render` is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderingMode {
    /// Normal operation.
    Normal,
    /// `render` is requested during `start`.
    Startup,
    /// `render` is driven by a background timer.
    Background,
}

/// `VideoRendererSink::RenderCallback`: the client of a sink, which supplies
/// the frames.
///
/// The methods take `&self`, as the audio sink callback does, so the
/// implementation keeps its state in cells.
pub trait RenderCallback {
    /// Returns a frame to display within the presentation interval
    /// [`deadline_min`, `deadline_max`]. Returns `None` when no frame, or no
    /// new frame since the last `render` call, is available in the interval.
    /// Intervals are expected to be regular, contiguous and increasing.
    ///
    /// When `rendering_mode` is `Background`, the sink calls this at a lower
    /// frequency than normal, and the result may not be used.
    fn render(
        &self,
        deadline_min: TimeTicks,
        deadline_max: TimeTicks,
        rendering_mode: RenderingMode,
    ) -> Option<Rc<VideoFrame>>;

    /// Called by the sink when a frame that `render` returned was not rendered.
    /// It is called before the next `render` call.
    fn on_frame_dropped(&self);

    /// Returns the interval at which the sink expects new frames from the
    /// client.
    fn get_preferred_render_interval(&self) -> TimeDelta;
}

/// `VideoRendererSink`: draws the frames that a `RenderCallback` supplies.
pub trait VideoRendererSink {
    /// Starts rendering. `render` is called on `callback`, which must be ready
    /// to receive calls before `start` is called, because the calls may begin
    /// at once.
    fn start(&mut self, callback: Rc<dyn RenderCallback>);

    /// Stops rendering. When this returns, no new calls to the callback are
    /// made. The sink may stop to save power, so the client should call this
    /// whenever no new frames are expected.
    fn stop(&mut self);

    /// Paints one frame without the render loop, for example a poster image or
    /// a hole frame. Clients may mix this with `render`-driven painting.
    fn paint_single_frame(&mut self, frame: Rc<VideoFrame>, repaint_duplicate_frame: bool);
}
