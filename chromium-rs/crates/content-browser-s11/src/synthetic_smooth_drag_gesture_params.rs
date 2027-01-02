// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_smooth_drag_gesture_params.h` and
//! `.cc`.

use content_common_s1::synthetic_gesture_params::{
    GestureType, SyntheticGestureParams, SyntheticGestureParamsBase,
    DEFAULT_SPEED_IN_PIXELS_PER_SEC,
};
use std::any::Any;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;

/// `content::SyntheticSmoothDragGestureParams`. The C++ base class is the
/// `base` field.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticSmoothDragGestureParams {
    pub base: SyntheticGestureParamsBase,
    pub start_point: PointF,
    pub distances: Vec<Vector2dF>,
    pub speed_in_pixels_s: f32,
}

impl SyntheticSmoothDragGestureParams {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self {
            base: SyntheticGestureParamsBase::new(),
            start_point: PointF::default(),
            distances: Vec::new(),
            speed_in_pixels_s: DEFAULT_SPEED_IN_PIXELS_PER_SEC as f32,
        }
    }
}

impl Default for SyntheticSmoothDragGestureParams {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntheticGestureParams for SyntheticSmoothDragGestureParams {
    fn base(&self) -> &SyntheticGestureParamsBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SyntheticGestureParamsBase {
        &mut self.base
    }

    /// `GetGestureType()`: `SMOOTH_DRAG_GESTURE`.
    fn gesture_type(&self) -> GestureType {
        GestureType::SmoothDrag
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
