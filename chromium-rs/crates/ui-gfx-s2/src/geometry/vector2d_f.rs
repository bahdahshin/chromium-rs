// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/vector2d_f.cc`. `Vector2dF` is in `ui-gfx-s1`, so its
//! functions are a trait here. Each method calls the `ui-gfx-s1` method of the
//! same behaviour.

use ui_gfx_s1::geometry::vector2d_f as s1;
use ui_gfx_s1::geometry::Vector2dF;

use crate::printf::format_g;
use crate::trace::TracedDictionary;

/// The functions of `vector2d_f.cc` on `Vector2dF`.
pub trait Vector2dFCc {
    /// `"[x y]"`, with `%g`.
    fn to_string_cc(&self) -> String;
    /// Writes `x` and `y` into the trace dictionary.
    fn write_into_trace(&self, dict: &mut dyn TracedDictionary);
    fn is_zero(&self) -> bool;
    fn add_vector(&mut self, other: &Vector2dF);
    fn subtract_vector(&mut self, other: &Vector2dF);
    fn length_squared(&self) -> f64;
    fn length(&self) -> f32;
    fn scale_xy(&mut self, x_scale: f32, y_scale: f32);
    fn inv_scale_xy(&mut self, inv_x_scale: f32, inv_y_scale: f32);
    fn slope_angle_radians(&self) -> f32;
}

impl Vector2dFCc for Vector2dF {
    fn to_string_cc(&self) -> String {
        format!(
            "[{} {}]",
            format_g(f64::from(self.x())),
            format_g(f64::from(self.y()))
        )
    }

    fn write_into_trace(&self, dict: &mut dyn TracedDictionary) {
        dict.add_float("x", self.x());
        dict.add_float("y", self.y());
    }

    fn is_zero(&self) -> bool {
        Vector2dF::is_zero(self)
    }

    fn add_vector(&mut self, other: &Vector2dF) {
        Vector2dF::add_vector(self, other);
    }

    fn subtract_vector(&mut self, other: &Vector2dF) {
        Vector2dF::subtract_vector(self, other);
    }

    fn length_squared(&self) -> f64 {
        Vector2dF::length_squared(self)
    }

    fn length(&self) -> f32 {
        Vector2dF::length(self)
    }

    fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        Vector2dF::scale_xy(self, x_scale, y_scale);
    }

    fn inv_scale_xy(&mut self, inv_x_scale: f32, inv_y_scale: f32) {
        Vector2dF::inv_scale_xy(self, inv_x_scale, inv_y_scale);
    }

    fn slope_angle_radians(&self) -> f32 {
        Vector2dF::slope_angle_radians(self)
    }
}

/// `CrossProduct` of `vector2d_f.cc`.
pub fn cross_product(lhs: &Vector2dF, rhs: &Vector2dF) -> f64 {
    s1::cross_product(lhs, rhs)
}

/// `DotProduct` of `vector2d_f.cc`.
pub fn dot_product(lhs: &Vector2dF, rhs: &Vector2dF) -> f64 {
    s1::dot_product(lhs, rhs)
}

/// `ScaleVector2d` of `vector2d_f.cc`.
pub fn scale_vector2d(v: &Vector2dF, x_scale: f32, y_scale: f32) -> Vector2dF {
    s1::scale_vector2d(v, x_scale, y_scale)
}
