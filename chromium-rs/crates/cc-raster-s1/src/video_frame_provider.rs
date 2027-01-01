// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/layers/video_frame_provider.h`. It has no code of its own: it
//! is the interface between a video layer and its source.
//!
//! `media::VideoFrame` is the associated type [`VideoFrameProvider::Frame`]. The
//! media crates are not a dependency of this one.

use std::rc::Weak;
use std::sync::Arc;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `VideoFrameProvider::Client`: the layer that uses the provider.
///
/// The provider may call these from any thread, so they take `&self`.
pub trait VideoFrameProviderClient {
    /// The provider tells the client to stop using it. It may be called from any
    /// thread. The client blocks until it has put any outstanding frames back.
    fn stop_using_provider(&self);

    /// Tells the client to make regular `update_current_frame` calls to the
    /// provider.
    fn start_rendering(&self);

    /// Tells the client to stop the regular calls. No further
    /// `update_current_frame` calls follow the return of this method.
    fn stop_rendering(&self);

    /// Tells the client that `get_current_frame` returns new data.
    fn did_receive_frame(&self);

    /// True if and only if the client is actively driving frame updates.
    fn is_driving_frame_updates(&self) -> bool;
}

/// `cc::VideoFrameProvider`: a source of video frames.
pub trait VideoFrameProvider {
    /// `media::VideoFrame`.
    type Frame;

    /// Sets the client. `None` clears it. The provider does not own the client.
    fn set_video_frame_provider_client(&self, client: Option<Weak<dyn VideoFrameProviderClient>>);

    /// Called by the client on a regular interval. Returns true if a new frame
    /// will be available from `get_current_frame` for the interval
    /// `[deadline_min, deadline_max]`.
    fn update_current_frame(&mut self, deadline_min: TimeTicks, deadline_max: TimeTicks) -> bool;

    /// True if `get_current_frame` returns a frame. Apart from thread locks, the
    /// state does not change.
    fn has_current_frame(&mut self) -> bool;

    /// Returns the current frame. `None` if there is none. Call
    /// `put_current_frame` after it if the frame is expected to be rendered.
    fn get_current_frame(&mut self) -> Option<Arc<Self::Frame>>;

    /// Called after `get_current_frame` when the frame was considered for
    /// rendering. The absence of this call lets the provider see that a frame
    /// missed its deadline.
    fn put_current_frame(&mut self);

    /// Called when feedback about a presented frame becomes known. Does nothing
    /// by default.
    fn on_frame_presented(
        &mut self,
        _display_time: TimeTicks,
        _capture_begin_time: Option<TimeTicks>,
        _rtp_timestamp: Option<u32>,
    ) {
    }

    /// The interval at which the provider expects new frames.
    fn get_preferred_render_interval(&mut self) -> TimeDelta;

    /// The context is lost. The provider resets the current frame if it is invalid.
    fn on_context_lost(&mut self);
}
