// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/surface_observer.h`: the observer of exo surfaces.
//!
//! The header has no `.cc`. `exo::Surface` is not in any crate, so the trait
//! takes it as an associated type. `OverlayPriority` is declared in
//! `components/exo/surface.h`, which no crate ports, so the enum is here.

use ui_gfx_s2::geometry::rect::Rect;

/// `exo::OverlayPriority`, from `components/exo/surface.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPriority {
    Low = 0,
    Regular = 1,
    Required = 2,
}

/// Observers of the events of a surface. All methods except
/// [`SurfaceObserver::on_surface_destroying`] do nothing by default.
pub trait SurfaceObserver {
    /// `exo::Surface`.
    type Surface: ?Sized;

    /// Called at the top of the surface's destructor, to give observers a chance
    /// to remove themselves.
    fn on_surface_destroying(&self, surface: &Self::Surface);

    /// Called when the scale factor of the surface changes.
    fn on_scale_factor_changed(
        &self,
        _surface: &Self::Surface,
        _old_scale_factor: f32,
        _new_scale_factor: f32,
    ) {
    }

    /// Called when the occlusion of the aura window corresponding to the
    /// surface changes.
    fn on_window_occlusion_changed(&self, _surface: &Self::Surface) {}

    /// Called when the frame is locked to normal state or unlocked from a
    /// previously locked state.
    fn on_frame_locking_changed(&self, _surface: &Self::Surface, _lock: bool) {}

    /// Called on each commit.
    fn on_commit(&self, _surface: &Self::Surface) {}

    /// Called when the desk state of the window changes. `state` is the index
    /// of the desk which the window moved to, or -1 for a window assigned to all
    /// desks.
    fn on_desk_changed(&self, _surface: &Self::Surface, _state: i32) {}

    /// Called when the display of this surface has changed. Only called after
    /// sub-surfaces are updated successfully.
    fn on_display_changed(&self, _surface: &Self::Surface, _old_display: i64, _new_display: i64) {}

    /// Starts or ends throttling.
    fn throttle_frame_rate(&self, _on: bool) {}

    /// Called when a tooltip is shown. `bounds` is relative to the surface.
    fn on_tooltip_shown(&self, _surface: &Self::Surface, _text: &[u16], _bounds: &Rect) {}

    /// Called when a tooltip is hidden.
    fn on_tooltip_hidden(&self, _surface: &Self::Surface) {}

    /// Called when the fullscreen state changes.
    fn on_fullscreen_state_changed(&self, _fullscreen: bool) {}

    /// Called when the overlay priority hint changes.
    fn on_overlay_priority_hint_changed(&self, _overlay_priority_hint: OverlayPriority) {}
}
