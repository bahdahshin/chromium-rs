// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/compositor/compositor_observer.h`: the observer of a compositor.
//!
//! The classes `ui::Compositor` and `viz::SurfaceInfo` are not in any slice that
//! is ported. They are the associated types [`CompositorObserver::Compositor`]
//! and [`CompositorObserver::SurfaceInfo`].

use std::collections::BTreeSet;

use chromium_base::time::TimeTicks;
use components_viz_s2::frame_sink_id::FrameSinkId;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::presentation_feedback::PresentationFeedback;

/// `ui::CompositorObserver`. Every method has an empty default body, as in
/// the C++ code.
pub trait CompositorObserver {
    /// `ui::Compositor`.
    type Compositor: ?Sized;
    /// `viz::SurfaceInfo`.
    type SurfaceInfo: ?Sized;

    /// A commit proxies information from the main thread to the compositor
    /// thread. It typically happens when some state changes that will require
    /// a composite. If the compositor is locked, it does not send this signal.
    fn on_compositing_did_commit(&mut self, _compositor: &Self::Compositor) {}

    /// Called when compositing started: it has taken all the layer changes into
    /// account and has issued the graphics commands.
    fn on_compositing_started(&mut self, _compositor: &Self::Compositor, _start_time: TimeTicks) {}

    /// An inaccurate signal that content was displayed. It maps to the removal
    /// of backpressure by the GPU. See [`CompositorObserver::on_did_present_compositor_frame`].
    fn on_compositing_ack_deprecated(&mut self, _compositor: &Self::Compositor) {}

    /// Called when a child of the compositor is resizing.
    fn on_compositing_child_resizing(&mut self, _compositor: &Self::Compositor) {}

    /// Called when a swap with a new size is completed. Built for Linux with
    /// Ozone X11 support.
    fn on_compositing_complete_swap_with_new_size(
        &mut self,
        _compositor: &Self::Compositor,
        _size: &Size,
    ) {
    }

    /// Called at the top of the compositor's destructor, to give observers a
    /// chance to remove themselves.
    fn on_compositing_shutting_down(&mut self, _compositor: &Self::Compositor) {}

    /// Called when the presentation feedback was received from viz.
    fn on_did_present_compositor_frame(
        &mut self,
        _compositor: &Self::Compositor,
        _frame_token: u32,
        _feedback: &PresentationFeedback,
    ) {
    }

    /// Called when the first animation observer was added to the compositor.
    fn on_first_animation_started(&mut self, _compositor: &Self::Compositor) {}

    /// Called on the first begin main frame after the last animation has
    /// finished, so that the "animations finished" event is reported only if a
    /// frame was painted without animations.
    fn on_first_non_animated_frame_started(&mut self, _compositor: &Self::Compositor) {}

    /// Called when the frame sinks to throttle change.
    fn on_frame_sinks_to_throttle_updated(&mut self, _ids: &BTreeSet<FrameSinkId>) {}

    /// Called at the end of the begin main frame.
    fn on_did_begin_main_frame(&mut self, _compositor: &Self::Compositor) {}

    /// Called when the compositor visibility is about to change, but before it
    /// is changed.
    fn on_compositor_visibility_changing(
        &mut self,
        _compositor: &Self::Compositor,
        _visible: bool,
    ) {
    }

    /// Called when the compositor visibility has changed.
    fn on_compositor_visibility_changed(&mut self, _compositor: &Self::Compositor, _visible: bool) {
    }

    /// Called when the compositor receives a new refresh rate preference.
    fn on_set_preferred_refresh_rate(
        &mut self,
        _compositor: &Self::Compositor,
        _refresh_rate: f32,
    ) {
    }

    /// Called when a compositor frame with a new surface id activates for the
    /// first time.
    fn on_first_surface_activation(
        &mut self,
        _compositor: &Self::Compositor,
        _surface_info: &Self::SurfaceInfo,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An observer that overrides nothing, so every default body runs.
    struct Empty;

    impl CompositorObserver for Empty {
        type Compositor = u32;
        type SurfaceInfo = u32;
    }

    #[test]
    fn default_methods_do_nothing() {
        let mut observer = Empty;
        let compositor = 1u32;
        observer.on_compositing_did_commit(&compositor);
        observer.on_compositing_started(&compositor, TimeTicks::default());
        observer.on_frame_sinks_to_throttle_updated(&BTreeSet::new());
        observer.on_first_surface_activation(&compositor, &2u32);
    }
}
