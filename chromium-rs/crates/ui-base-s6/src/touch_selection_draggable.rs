// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::TouchSelectionDraggable` and `ui::TouchSelectionDraggableClient`: the
//! drag of a touch selection handle or a long press. Port of
//! `ui/touch_selection/touch_selection_draggable.h`.
//!
//! The C++ `MotionEvent` is a class of `ui/events` that this crate does not
//! take, so it is an associated type of [`TouchSelectionDraggable`]. The C++
//! protected methods of the draggable are public trait methods here, since a
//! trait cannot have protected methods.

use ui_gfx_s1::geometry::{PointF, Vector2dF};

/// `TouchSelectionDraggable::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TouchSelectionDraggableType {
    /// Not draggable.
    #[default]
    None,
    /// A touch selection handle.
    TouchHandle,
    /// A long press.
    Longpress,
}

/// `ui::TouchSelectionDraggable`: an object that can be dragged by touch.
pub trait TouchSelectionDraggable {
    /// The touch event that the draggable is offered.
    type MotionEvent: ?Sized;

    /// Offers a touch sequence to the draggable target. Returns true if the
    /// event was consumed, in which case the caller ceases further handling.
    fn will_handle_touch_event(&mut self, event: &Self::MotionEvent) -> bool;

    /// Whether a drag is active or being detected for the current touch
    /// sequence.
    fn is_active(&self) -> bool;
}

/// `ui::TouchSelectionDraggableClient`: gets the drag events of a draggable.
pub trait TouchSelectionDraggableClient<D: TouchSelectionDraggable + ?Sized> {
    /// A drag started at `start_position`.
    fn on_drag_begin(&mut self, draggable: &D, start_position: PointF);

    /// The drag moved to `new_position`.
    fn on_drag_update(&mut self, draggable: &D, new_position: PointF);

    /// The drag ended.
    fn on_drag_end(&mut self, draggable: &D);

    /// Whether `delta` is within the slop of a tap.
    fn is_within_tap_slop(&self, delta: &Vector2dF) -> bool;
}
