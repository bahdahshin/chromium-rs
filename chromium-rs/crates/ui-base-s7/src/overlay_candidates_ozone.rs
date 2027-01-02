// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::OverlayCandidatesOzone`: answers questions about the possible overlay
//! configurations of one output device.

use std::collections::BTreeSet;

use components_viz_s1::shared_image_format::SharedImageFormat;
use ui_gfx_s3::swap_result::SwapResult;
use ui_gfx_s4::overlay_type::OverlayType;

use crate::hardware_capabilities::HardwareCapabilitiesCallback;
use crate::overlay_surface_candidate::OverlaySurfaceCandidate;

/// `ui::OverlayCandidatesOzone`. An instance is obtained from the surface
/// factory of the platform for an accelerated widget.
pub trait OverlayCandidatesOzone {
    /// `CheckOverlaySupport(surfaces)`: gets the candidates that can go into a
    /// separate plane, and marks them with `overlay_handled`. The
    /// implementation must also snap `display_rect` of each such candidate to
    /// integer coordinates when needed. The C++ default is `NOTREACHED()`, so
    /// there is no default body here: every implementation must provide this
    /// method.
    fn check_overlay_support(&self, surfaces: &mut Vec<OverlaySurfaceCandidate>);

    /// `ObserveHardwareCapabilities(receive_callback)`: registers the callback
    /// that gets the latest hardware capabilities whenever displays are
    /// configured. The callback may run once after this object is dropped when
    /// a callback is in flight, so it should hold a weak reference.
    fn observe_hardware_capabilities(&self, receive_callback: HardwareCapabilitiesCallback) {
        let _ = receive_callback;
    }

    /// `RegisterOverlayRequirement(requires_overlay)`: called during overlay
    /// processing to say whether a candidate needs an overlay.
    fn register_overlay_requirement(&self, requires_overlay: bool) {
        let _ = requires_overlay;
    }

    /// `OnSwapBuffersComplete(swap_result)`: called on each swap completion.
    fn on_swap_buffers_complete(&self, swap_result: SwapResult) {
        let _ = swap_result;
    }

    /// `SetSupportedSharedImageFormats(supported_formats)`: called once the
    /// hardware capabilities are received, so that the overlay manager can
    /// decide early whether a candidate can be an overlay.
    fn set_supported_shared_image_formats(&self, supported_formats: BTreeSet<SharedImageFormat>) {
        let _ = supported_formats;
    }

    /// `NotifyOverlayPromotion(promoted_overlay_types)`: the candidates that
    /// were actually promoted to overlays. The list can be empty.
    fn notify_overlay_promotion(&self, promoted_overlay_types: Vec<OverlayType>) {
        let _ = promoted_overlay_types;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// An implementation that marks every candidate as handled and records
    /// the notifications it gets.
    #[derive(Default)]
    struct MarkAll {
        promotions: RefCell<Vec<OverlayType>>,
    }

    impl OverlayCandidatesOzone for MarkAll {
        fn check_overlay_support(&self, surfaces: &mut Vec<OverlaySurfaceCandidate>) {
            for surface in surfaces.iter_mut() {
                surface.overlay_handled = true;
            }
        }

        fn notify_overlay_promotion(&self, promoted_overlay_types: Vec<OverlayType>) {
            *self.promotions.borrow_mut() = promoted_overlay_types;
        }
    }

    #[test]
    fn the_implementation_marks_the_candidates_it_takes() {
        let candidates = MarkAll::default();
        let mut surfaces = vec![OverlaySurfaceCandidate::default()];
        candidates.check_overlay_support(&mut surfaces);
        assert!(surfaces[0].overlay_handled);
    }

    #[test]
    fn default_notifications_do_nothing() {
        let candidates = MarkAll::default();
        candidates.register_overlay_requirement(true);
        candidates.on_swap_buffers_complete(SwapResult::SwapAck);
        candidates.set_supported_shared_image_formats(BTreeSet::new());
        candidates.notify_overlay_promotion(vec![OverlayType::Simple]);
        assert_eq!(*candidates.promotions.borrow(), vec![OverlayType::Simple]);
    }
}
