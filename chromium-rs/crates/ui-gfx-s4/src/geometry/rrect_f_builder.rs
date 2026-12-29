// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/rrect_f_builder.h` and `rrect_f_builder.cc`.

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

use crate::geometry::rrect_f::RRectF;

/// `gfx::RRectFBuilder`: sets the parts of an `RRectF` one at a time. Each
/// setter takes the builder by value and returns it, as the C++ setters do
/// with `RRectFBuilder&&`.
///
/// The C++ overloads have different names here: `set_origin_point` for a
/// `PointF`, `set_size_f` for a `SizeF`, and `set_radius_xy` for a radius in
/// x and y.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RRectFBuilder {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    upper_left_x: f32,
    upper_left_y: f32,
    upper_right_x: f32,
    upper_right_y: f32,
    lower_right_x: f32,
    lower_right_y: f32,
    lower_left_x: f32,
    lower_left_y: f32,
}

impl RRectFBuilder {
    /// `RRectFBuilder()`: everything is zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set_origin(float x, float y)`.
    pub fn set_origin(mut self, x: f32, y: f32) -> Self {
        self.x = x;
        self.y = y;
        self
    }

    /// `set_origin(const PointF& origin)`.
    pub fn set_origin_point(self, origin: &PointF) -> Self {
        self.set_origin(origin.x(), origin.y())
    }

    /// `set_size(float width, float height)`.
    pub fn set_size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// `set_size(const SizeF& size)`.
    pub fn set_size_f(self, size: &SizeF) -> Self {
        self.set_size(size.width(), size.height())
    }

    /// `set_rect(const gfx::RectF& rect)`.
    pub fn set_rect(self, rect: &RectF) -> Self {
        self.set_origin(rect.x(), rect.y())
            .set_size(rect.width(), rect.height())
    }

    /// `set_radius(float radius)`: the same radius for all x and y radii.
    pub fn set_radius(self, radius: f32) -> Self {
        self.set_radius_xy(radius, radius)
    }

    /// `set_radius(float x_rad, float y_rad)`.
    pub fn set_radius_xy(self, x_rad: f32, y_rad: f32) -> Self {
        self.set_upper_left(x_rad, y_rad)
            .set_upper_right(x_rad, y_rad)
            .set_lower_right(x_rad, y_rad)
            .set_lower_left(x_rad, y_rad)
    }

    /// `set_upper_left(float upper_left_x, float upper_left_y)`.
    pub fn set_upper_left(mut self, upper_left_x: f32, upper_left_y: f32) -> Self {
        self.upper_left_x = upper_left_x;
        self.upper_left_y = upper_left_y;
        self
    }

    /// `set_upper_right(float upper_right_x, float upper_right_y)`.
    pub fn set_upper_right(mut self, upper_right_x: f32, upper_right_y: f32) -> Self {
        self.upper_right_x = upper_right_x;
        self.upper_right_y = upper_right_y;
        self
    }

    /// `set_lower_right(float lower_right_x, float lower_right_y)`.
    pub fn set_lower_right(mut self, lower_right_x: f32, lower_right_y: f32) -> Self {
        self.lower_right_x = lower_right_x;
        self.lower_right_y = lower_right_y;
        self
    }

    /// `set_lower_left(float lower_left_x, float lower_left_y)`.
    pub fn set_lower_left(mut self, lower_left_x: f32, lower_left_y: f32) -> Self {
        self.lower_left_x = lower_left_x;
        self.lower_left_y = lower_left_y;
        self
    }

    /// `set_corners(const gfx::RoundedCornersF& corners)`: each corner has the
    /// same x and y radius.
    pub fn set_corners(self, corners: &RoundedCornersF) -> Self {
        self.set_upper_left(corners.upper_left(), corners.upper_left())
            .set_upper_right(corners.upper_right(), corners.upper_right())
            .set_lower_right(corners.lower_right(), corners.lower_right())
            .set_lower_left(corners.lower_left(), corners.lower_left())
    }

    /// `Build()`.
    pub fn build(&self) -> RRectF {
        RRectF::from_xywh_corners(
            self.x,
            self.y,
            self.width,
            self.height,
            self.upper_left_x,
            self.upper_left_y,
            self.upper_right_x,
            self.upper_right_y,
            self.lower_right_x,
            self.lower_right_y,
            self.lower_left_x,
            self.lower_left_y,
        )
    }
}
