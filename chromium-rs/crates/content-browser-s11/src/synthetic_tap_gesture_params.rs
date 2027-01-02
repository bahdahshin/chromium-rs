// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_tap_gesture_params.h` and `.cc`.

use content_common_s1::synthetic_gesture_params::{
    GestureType, SyntheticGestureParams, SyntheticGestureParamsBase,
};
use std::any::Any;
use ui_gfx_s1::geometry::point_f::PointF;

/// `content::SyntheticTapGestureParams`. The C++ base class is the `base`
/// field.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticTapGestureParams {
    pub base: SyntheticGestureParamsBase,
    pub position: PointF,
    pub duration_ms: f32,
}

impl SyntheticTapGestureParams {
    /// The C++ default constructor: `duration_ms` is 50.
    pub fn new() -> Self {
        Self {
            base: SyntheticGestureParamsBase::new(),
            position: PointF::default(),
            duration_ms: 50.0,
        }
    }
}

impl Default for SyntheticTapGestureParams {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntheticGestureParams for SyntheticTapGestureParams {
    fn base(&self) -> &SyntheticGestureParamsBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SyntheticGestureParamsBase {
        &mut self.base
    }

    /// `GetGestureType()`: `TAP_GESTURE`.
    fn gesture_type(&self) -> GestureType {
        GestureType::Tap
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
