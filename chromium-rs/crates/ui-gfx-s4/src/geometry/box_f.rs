// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/box_f.h` and `box_f.cc`.
//!
//! Neither file is in a slice, so they are ported here, because `Transform`
//! maps boxes.

use std::ops::AddAssign;

use crate::geometry::point3_f::Point3F;
use crate::geometry::quaternion::format_f;
use crate::geometry::vector3d_f::Vector3dF;

/// `std::min(a, b)`: `b` only when it is less than `a`.
fn cc_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max(a, b)`: `b` only when `a` is less than it.
fn cc_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `gfx::BoxF`: an axis-aligned box in three dimensions, with float values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxF {
    origin: Point3F,
    width: f32,
    height: f32,
    depth: f32,
}

impl BoxF {
    /// `BoxF(float width, float height, float depth)`: at the origin.
    pub fn from_size(width: f32, height: f32, depth: f32) -> Self {
        Self::new(0.0, 0.0, 0.0, width, height, depth)
    }

    /// `BoxF(float x, float y, float z, float width, float height, float depth)`.
    pub fn new(x: f32, y: f32, z: f32, width: f32, height: f32, depth: f32) -> Self {
        Self::from_origin(Point3F::new(x, y, z), width, height, depth)
    }

    /// `BoxF(const Point3F& origin, float width, float height, float depth)`.
    /// Negative sizes become zero.
    pub fn from_origin(origin: Point3F, width: f32, height: f32, depth: f32) -> Self {
        Self {
            origin,
            width: if width >= 0.0 { width } else { 0.0 },
            height: if height >= 0.0 { height } else { 0.0 },
            depth: if depth >= 0.0 { depth } else { 0.0 },
        }
    }

    /// `Scale(scale)`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xyz(scale, scale, scale);
    }

    /// `Scale(x_scale, y_scale, z_scale)`.
    pub fn scale_xyz(&mut self, x_scale: f32, y_scale: f32, z_scale: f32) {
        self.origin.scale_xyz(x_scale, y_scale, z_scale);
        let (w, h, d) = (
            self.width * x_scale,
            self.height * y_scale,
            self.depth * z_scale,
        );
        self.set_size(w, h, d);
    }

    /// `IsEmpty()`: at least two of the sizes are zero.
    pub fn is_empty(&self) -> bool {
        (self.width == 0.0 && self.height == 0.0)
            || (self.width == 0.0 && self.depth == 0.0)
            || (self.height == 0.0 && self.depth == 0.0)
    }

    /// `Union(const BoxF& box)`.
    pub fn union(&mut self, box_f: &BoxF) {
        if self.is_empty() {
            *self = *box_f;
            return;
        }
        if box_f.is_empty() {
            return;
        }
        self.expand_to_box(box_f);
    }

    /// `ToString`: the origin, then the sizes, with `%f`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "{} {}x{}x{}",
            self.origin.to_string_cc(),
            format_f(f64::from(self.width)),
            format_f(f64::from(self.height)),
            format_f(f64::from(self.depth))
        )
    }

    pub fn x(&self) -> f32 {
        self.origin.x()
    }

    pub fn set_x(&mut self, x: f32) {
        self.origin.set_x(x);
    }

    pub fn y(&self) -> f32 {
        self.origin.y()
    }

    pub fn set_y(&mut self, y: f32) {
        self.origin.set_y(y);
    }

    pub fn z(&self) -> f32 {
        self.origin.z()
    }

    pub fn set_z(&mut self, z: f32) {
        self.origin.set_z(z);
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = if width < 0.0 { 0.0 } else { width };
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn set_height(&mut self, height: f32) {
        self.height = if height < 0.0 { 0.0 } else { height };
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    pub fn set_depth(&mut self, depth: f32) {
        self.depth = if depth < 0.0 { 0.0 } else { depth };
    }

    pub fn right(&self) -> f32 {
        self.x() + self.width()
    }

    pub fn bottom(&self) -> f32 {
        self.y() + self.height()
    }

    pub fn front(&self) -> f32 {
        self.z() + self.depth()
    }

    /// `set_size(width, height, depth)`. Negative sizes become zero.
    pub fn set_size(&mut self, width: f32, height: f32, depth: f32) {
        self.width = if width < 0.0 { 0.0 } else { width };
        self.height = if height < 0.0 { 0.0 } else { height };
        self.depth = if depth < 0.0 { 0.0 } else { depth };
    }

    pub fn origin(&self) -> &Point3F {
        &self.origin
    }

    pub fn set_origin(&mut self, origin: Point3F) {
        self.origin = origin;
    }

    /// `ExpandTo(const Point3F& point)`.
    pub fn expand_to(&mut self, point: &Point3F) {
        self.expand_to_range(point, point);
    }

    /// `ExpandTo(const BoxF& box)`.
    pub fn expand_to_box(&mut self, box_f: &BoxF) {
        let max = Point3F::new(box_f.right(), box_f.bottom(), box_f.front());
        self.expand_to_range(box_f.origin(), &max);
    }

    /// `ExpandTo(const Point3F& min, const Point3F& max)`.
    fn expand_to_range(&mut self, min: &Point3F, max: &Point3F) {
        let min_x = cc_min(self.x(), min.x());
        let min_y = cc_min(self.y(), min.y());
        let min_z = cc_min(self.z(), min.z());
        let max_x = cc_max(self.right(), max.x());
        let max_y = cc_max(self.bottom(), max.y());
        let max_z = cc_max(self.front(), max.z());
        self.origin.set_point(min_x, min_y, min_z);
        self.width = max_x - min_x;
        self.height = max_y - min_y;
        self.depth = max_z - min_z;
    }
}

impl AddAssign<Vector3dF> for BoxF {
    /// Moves the origin by `offset`.
    fn add_assign(&mut self, offset: Vector3dF) {
        self.origin += offset;
    }
}

/// `UnionBoxes(a, b)`.
pub fn union_boxes(a: &BoxF, b: &BoxF) -> BoxF {
    let mut result = *a;
    result.union(b);
    result
}

/// `ScaleBox(b, x_scale, y_scale, z_scale)`.
pub fn scale_box(b: &BoxF, x_scale: f32, y_scale: f32, z_scale: f32) -> BoxF {
    BoxF::new(
        b.x() * x_scale,
        b.y() * y_scale,
        b.z() * z_scale,
        b.width() * x_scale,
        b.height() * y_scale,
        b.depth() * z_scale,
    )
}

/// `ScaleBox(b, scale)`.
pub fn scale_box_uniform(b: &BoxF, scale: f32) -> BoxF {
    scale_box(b, scale, scale, scale)
}

/// `operator+(const BoxF& b, const Vector3dF& v)`.
pub fn box_plus_vector(b: &BoxF, v: &Vector3dF) -> BoxF {
    BoxF::new(
        b.x() + v.x(),
        b.y() + v.y(),
        b.z() + v.z(),
        b.width(),
        b.height(),
        b.depth(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_sizes_become_zero() {
        let b = BoxF::from_size(-1.0, 2.0, -3.0);
        assert_eq!(b.width(), 0.0);
        assert_eq!(b.depth(), 0.0);
        assert!(b.is_empty());
    }

    #[test]
    fn expand_to_point_grows_the_box() {
        let mut b = BoxF::new(1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        b.expand_to(&Point3F::new(0.0, 3.0, 1.5));
        assert_eq!(b, BoxF::new(0.0, 1.0, 1.0, 2.0, 2.0, 1.0));
    }
}
