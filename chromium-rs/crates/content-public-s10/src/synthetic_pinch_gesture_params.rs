// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_pinch_gesture_params.h` and its
//! `.cc`.

use std::any::Any;

use content_common_s1::synthetic_gesture_params::{
    GestureType, SyntheticGestureParams, SyntheticGestureParamsBase,
};
use ui_gfx_s1::geometry::PointF;

/// `content::SyntheticPinchGestureParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticPinchGestureParams {
    /// The base class data.
    pub base: SyntheticGestureParamsBase,
    pub scale_factor: f32,
    pub anchor: PointF,
    pub relative_pointer_speed_in_pixels_s: f32,
}

impl Default for SyntheticPinchGestureParams {
    /// The default constructor: `scale_factor` is 1, and the pointer speed
    /// is 500 pixels per second.
    fn default() -> Self {
        Self {
            base: SyntheticGestureParamsBase::new(),
            scale_factor: 1.0,
            anchor: PointF::default(),
            relative_pointer_speed_in_pixels_s: 500.0,
        }
    }
}

impl SyntheticGestureParams for SyntheticPinchGestureParams {
    fn base(&self) -> &SyntheticGestureParamsBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SyntheticGestureParamsBase {
        &mut self.base
    }

    /// `GetGestureType()`: `PINCH_GESTURE`.
    fn gesture_type(&self) -> GestureType {
        GestureType::Pinch
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let params = SyntheticPinchGestureParams::default();
        assert_eq!(params.scale_factor, 1.0);
        assert_eq!(params.relative_pointer_speed_in_pixels_s, 500.0);
        assert_eq!(params.anchor, PointF::new(0.0, 0.0));
        assert_eq!(params.base, SyntheticGestureParamsBase::new());
    }

    #[test]
    fn gesture_type_is_pinch() {
        let params = SyntheticPinchGestureParams::default();
        assert_eq!(params.gesture_type(), GestureType::Pinch);
    }

    #[test]
    fn copy_keeps_every_field() {
        let params = SyntheticPinchGestureParams {
            scale_factor: 2.5,
            anchor: PointF::new(10.0, 20.0),
            ..SyntheticPinchGestureParams::default()
        };
        let copy = params.clone();
        assert_eq!(copy, params);
        let any: &dyn Any = copy.as_any();
        let back = any.downcast_ref::<SyntheticPinchGestureParams>();
        assert_eq!(back.map(|p| p.scale_factor), Some(2.5));
    }
}
