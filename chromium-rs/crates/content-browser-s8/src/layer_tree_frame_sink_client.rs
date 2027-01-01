// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/trees/layer_tree_frame_sink_client.h`: the interface that a
//! layer tree frame sink calls.

use std::rc::Weak;

use chromium_mojom::services::viz::public::mojom::compositing::frame_timing_details::FrameTimingDetails;
use chromium_mojom::services::viz::public::mojom::hit_test::hit_test_region_list::HitTestRegionList;
use components_viz_s2::local_surface_id::LocalSurfaceId;
use components_viz_s4::returned_resource::ReturnedResource;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s4::geometry::transform::Transform;

use crate::managed_memory_policy::ManagedMemoryPolicy;

/// `viz::BeginFrameSource`, from `components/viz/common/frame_sinks/
/// begin_frame_source.h`. That class is not ported: no crate has it
/// (`components-viz-s2` only has `begin_frame_args`). The client only keeps a
/// weak pointer to it, so the trait has no methods here. See `lib.rs`.
pub trait BeginFrameSource {}

/// `cc::LayerTreeFrameSinkClient`.
pub trait LayerTreeFrameSinkClient {
    /// Passes the begin frame source for the client to observe. The client does
    /// not own it. The frame sink calls this once after binding, and again with
    /// `None` while detaching.
    fn set_begin_frame_source(&mut self, source: Option<Weak<dyn BeginFrameSource>>);

    /// Builds a `HitTestRegionList` from the active tree. It is called during
    /// `submit_compositor_frame()`.
    fn build_hit_test_data(&mut self) -> Option<HitTestRegionList>;

    /// Returns resources sent to `submit_compositor_frame()` to be reused or
    /// freed.
    fn reclaim_resources(&mut self, resources: Vec<ReturnedResource>);

    /// If set, `callback` is called after each new tree activation, regardless
    /// of the compositor visibility or damage. `None` unregisters it.
    fn set_tree_activation_callback(&mut self, callback: Option<Box<dyn Fn()>>);

    /// Notification that the previous compositor frame has been processed, and
    /// that another frame can be submitted. This is the backpressure from the
    /// display compositor.
    fn did_receive_compositor_frame_ack(&mut self);

    /// See `components/viz/common/frame_timing_details.h`.
    fn did_present_compositor_frame(&mut self, frame_token: u32, details: &FrameTimingDetails);

    /// The frame sink is lost when the raster context providers held by it
    /// encounter an error. The frame sink must then be recreated.
    fn did_lose_layer_tree_frame_sink(&mut self);

    /// For the synchronous compositor (WebView): submit a new compositor frame
    /// synchronously.
    fn on_draw(
        &mut self,
        transform: &Transform,
        viewport: &Rect,
        resourceless_software_draw: bool,
        skip_draw: bool,
    );

    /// For the synchronous compositor (WebView): how much memory the compositor
    /// can use without changing visibility.
    fn set_memory_policy(&mut self, policy: &ManagedMemoryPolicy);

    /// For the synchronous compositor (WebView): changes which tiles are
    /// included in submitted frames, independently of the viewport.
    /// `viewport_rect` is in device viewport space. `transform` maps from device
    /// viewport space to screen space.
    fn set_external_tile_priority_constraints(
        &mut self,
        viewport_rect: &Rect,
        transform: &Transform,
    );

    /// For the synchronous compositor (WebView): how much of the embedder's top
    /// controls is visible, in physical pixels, in the next `on_draw()`.
    fn set_top_controls_visible_height(&mut self, _height: i32) {}

    /// Notification that the compositor frame transition directive has been
    /// processed.
    fn on_compositor_frame_transition_directive_processed(&mut self, _sequence_id: u32) {}

    fn on_surface_evicted(&mut self, _local_surface_id: &LocalSurfaceId) {}
}
