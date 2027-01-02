// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_gesture_target.h`.
//!
//! An interface between the synthetic gesture controller and the
//! RenderWidgetHost. It has no code of its own. The event type is
//! `blink::WebInputEvent`, which no crate here has, so it is an associated type.

use crate::synthetic_gesture_params::{GestureSourceType, GestureType};
use chromium_base::time::{TimeDelta, TimeTicks};

/// `content::SyntheticGestureTarget`.
pub trait SyntheticGestureTarget {
    /// `blink::WebInputEvent`.
    type WebInputEvent;

    /// Inserts an input event at the highest level of input processing on the
    /// target platform (for example Java on Android), so that the event goes
    /// through the whole input processing stack.
    fn dispatch_input_event_to_platform(&mut self, event: &Self::WebInputEvent);

    /// The default gesture source type of the target.
    fn get_default_synthetic_gesture_source_type(&self) -> GestureSourceType;

    /// After how much time of inaction the target assumes that a pointer has
    /// stopped moving.
    fn pointer_assumed_stopped_time(&self) -> TimeDelta;

    /// The maximum number of DIPs a touch pointer can move without being
    /// considered moving by the platform.
    fn get_touch_slop_in_dips(&self) -> f32;

    /// The maximum change in span (distance between touch points) in DIPs
    /// before being considered a pinch-zoom gesture by the platform.
    fn get_span_slop_in_dips(&self) -> f32;

    /// The minimum number of DIPs two touch pointers have to be apart to
    /// perform a pinch-zoom.
    fn get_min_scaling_span_in_dips(&self) -> f32;

    /// If mouse wheels can only specify the number of ticks of some static
    /// multiplier constant, this returns that constant (in DIPs). If mouse
    /// wheels can specify an arbitrary delta this returns 0.
    fn get_mouse_wheel_minimum_granularity(&self) -> i32;

    /// Flushes and processes all input, then runs `callback`. This makes sure
    /// that all effects of a gesture have gone through the system before the
    /// next action.
    fn wait_for_target_ack(
        &self,
        gesture_type: GestureType,
        source: GestureSourceType,
        callback: Box<dyn FnOnce()>,
    );

    /// Sets the vsync timebase and interval that the target uses.
    fn get_vsync_parameters(&self, timebase: &mut TimeTicks, interval: &mut TimeDelta);
}
