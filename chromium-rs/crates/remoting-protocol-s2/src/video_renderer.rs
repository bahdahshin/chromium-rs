// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/video_renderer.h`.
//!
//! The C++ `ClientContext`, `VideoStub` and `FrameConsumer` are not ported
//! here, so the renderer names them as associated types.

use std::cell::RefCell;
use std::rc::Weak;

use crate::frame_stats::FrameStatsConsumer;

/// `VideoRenderer`: draws the video stream that the host sends.
pub trait VideoRenderer {
    /// `ClientContext`, which is not ported.
    type ClientContext: ?Sized;
    /// `VideoStub`, which is not ported.
    type VideoStub: ?Sized;
    /// `FrameConsumer`.
    type FrameConsumer: ?Sized;

    /// Initializes the renderer, which may happen after it is constructed.
    /// Returns false if the initialization fails. A renderer that does not
    /// need this step returns true. `stats_consumer` must outlive the renderer.
    fn initialize(
        &mut self,
        client_context: &Self::ClientContext,
        stats_consumer: Weak<RefCell<dyn FrameStatsConsumer>>,
    ) -> bool;

    /// Returns the `VideoStub` of this renderer.
    fn get_video_stub(&mut self) -> &mut Self::VideoStub;

    /// Returns the `FrameConsumer` of this renderer.
    fn get_frame_consumer(&mut self) -> &mut Self::FrameConsumer;

    /// Returns the `FrameStatsConsumer` of this renderer.
    fn get_frame_stats_consumer(&mut self) -> &mut dyn FrameStatsConsumer;
}
