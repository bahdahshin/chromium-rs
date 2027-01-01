// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/pointer_delegate.h`.
//!
//! `exo::Pointer` and `exo::Surface` are in no crate. The delegate sees them
//! only as the identities [`PointerId`] and [`SurfaceId`], which the caller
//! gives out.

use std::rc::Weak;

use chromium_base::time::TimeTicks;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;

/// An `exo::Pointer`, as the caller identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointerId(pub usize);

/// An `exo::Surface`, as the caller identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SurfaceId(pub usize);

/// `exo::PointerDelegate`: receives the events of a pointer.
pub trait PointerDelegate {
    /// Called at the top of the pointer's destructor, to let observers remove
    /// themselves.
    fn on_pointer_destroying(&mut self, pointer: PointerId);

    /// Returns true if `surface` is a valid target for this pointer, for
    /// example if the surface belongs to the same client as the pointer.
    fn can_accept_pointer_events_for_surface(&self, surface: SurfaceId) -> bool;

    /// Called when the pointer enters a new valid target surface. `location` is
    /// relative to the origin of the surface, and `pressed_button_flags` holds
    /// all buttons that are pressed.
    fn on_pointer_enter(&mut self, surface: SurfaceId, location: PointF, pressed_button_flags: i32);

    /// Called when the pointer leaves a valid target surface.
    fn on_pointer_leave(&mut self, surface: SurfaceId);

    /// Called when the pointer moves within the current target surface.
    fn on_pointer_motion(&mut self, time_stamp: TimeTicks, location: PointF);

    /// Called when the state of the pointer buttons changes.
    /// `changed_button_flags` holds all buttons that changed, and `pressed` is
    /// true if they entered the pressed state.
    fn on_pointer_button(
        &mut self,
        time_stamp: TimeTicks,
        changed_button_flags: i32,
        pressed: bool,
    );

    /// Called when the pointer scrolls. `offset` holds the direction and the
    /// distance of the change. `discrete` is true if a discrete device, such as
    /// a scroll wheel, caused the scrolling.
    fn on_pointer_scroll(&mut self, time_stamp: TimeTicks, offset: Vector2dF, discrete: bool);

    /// Called to end a sequence of continuous finger scroll events, for example
    /// when the fingers are lifted from the touchpad.
    fn on_finger_scroll_stop(&mut self, time_stamp: TimeTicks);

    /// Called after all pointer information of this frame is set, and the
    /// client evaluates the new state. No events are sent before this call.
    fn on_pointer_frame(&mut self);

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<dyn PointerDelegate>;
}
