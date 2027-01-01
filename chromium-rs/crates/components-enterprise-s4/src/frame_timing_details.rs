// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/frame_timing_details.h` and `.cc`: the timing
//! of a compositor frame, as viz reports it.

use chromium_base::time::TimeTicks;
use components_viz_s2::begin_frame_args::BeginFrameId;
use ui_gfx_s1::presentation_feedback::PresentationFeedback;
use ui_gfx_s3::swap_result::SwapTimings;

/// `viz::FrameTimingDetails`. The default has every time unset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameTimingDetails {
    /// When viz received the frame from the client. For a frame of a non-root
    /// surface, it is not drawn until a parent surface references it.
    pub received_compositor_frame_timestamp: TimeTicks,
    /// When a parent surface embedded the frame. It may equal
    /// `received_compositor_frame_timestamp` for the root surface.
    pub embedded_frame_timestamp: TimeTicks,
    pub draw_start_timestamp: TimeTicks,
    pub swap_timings: SwapTimings,
    pub presentation_feedback: PresentationFeedback,
    pub frame_id: BeginFrameId,
    /// The TreesInViz timing details.
    pub start_update_display_tree: TimeTicks,
    pub start_prepare_to_draw: TimeTicks,
    pub start_draw_layers: TimeTicks,
    pub submit_compositor_frame: TimeTicks,
}
