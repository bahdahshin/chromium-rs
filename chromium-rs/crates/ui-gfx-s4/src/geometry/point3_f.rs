// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/point3_f.h` and `point3_f.cc`.
//!
//! The C++ overloads of `Scale`, `ScalePoint` and `operator+=` are `scale`,
//! `scale_xyz`, `scale_point`, `scale_point_by`, `scale_point_uniform` and
//! `add_assign`.

use std::ops::{Add, AddAssign, Sub, SubAssign};

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s2::printf::format_g;

use crate::geometry::vector3d_f::Vector3dF;

/// `gfx::Point3F`: a point in three-dimensional space, with float coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point3F {
    x: f32,
    y: f32,
    z: f32,
}

impl Point3F {
    /// `Point3F(float x, float y, float z)`.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// `explicit Point3F(const PointF&)`: z is zero.
    pub fn from_point_f(point: PointF) -> Self {
        Self {
            x: point.x(),
            y: point.y(),
            z: 0.0,
        }
    }

    /// Scales all coordinates by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xyz(scale, scale, scale);
    }

    /// Scales each coordinate by its own factor.
    pub fn scale_xyz(&mut self, x_scale: f32, y_scale: f32, z_scale: f32) {
        let (x, y, z) = (self.x * x_scale, self.y * y_scale, self.z * z_scale);
        self.set_point(x, y, z);
    }

    pub const fn x(&self) -> f32 {
        self.x
    }

    pub const fn y(&self) -> f32 {
        self.y
    }

    pub const fn z(&self) -> f32 {
        self.z
    }

    pub fn set_x(&mut self, x: f32) {
        self.x = x;
    }

    pub fn set_y(&mut self, y: f32) {
        self.y = y;
    }

    pub fn set_z(&mut self, z: f32) {
        self.z = z;
    }

    pub fn set_point(&mut self, x: f32, y: f32, z: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
    }

    pub fn is_origin(&self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.z == 0.0
    }

    /// Returns the squared euclidean distance between two points.
    pub fn squared_distance_to(&self, other: &Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        dx * dx + dy * dy + dz * dz
    }

    /// The x and y coordinates, as a `PointF`.
    pub fn as_point_f(&self) -> PointF {
        PointF::new(self.x, self.y)
    }

    /// The vector from the origin to this point.
    pub fn offset_from_origin(&self) -> Vector3dF {
        Vector3dF::new(self.x, self.y, self.z)
    }

    /// `ToString`: the coordinates separated by commas, each with `%g`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "{},{},{}",
            format_g(f64::from(self.x)),
            format_g(f64::from(self.y)),
            format_g(f64::from(self.z))
        )
    }
}

impl AddAssign<Vector3dF> for Point3F {
    /// Offsets the point by the given vector.
    fn add_assign(&mut self, v: Vector3dF) {
        self.x += v.x();
        self.y += v.y();
        self.z += v.z();
    }
}

impl SubAssign<Vector3dF> for Point3F {
    /// Offsets the point by the given vector's inverse.
    fn sub_assign(&mut self, v: Vector3dF) {
        self.x -= v.x();
        self.y -= v.y();
        self.z -= v.z();
    }
}

impl Add<Vector3dF> for Point3F {
    type Output = Self;

    fn add(self, rhs: Vector3dF) -> Self {
        Self::new(self.x + rhs.x(), self.y + rhs.y(), self.z + rhs.z())
    }
}

impl Sub<Vector3dF> for Point3F {
    type Output = Self;

    fn sub(self, rhs: Vector3dF) -> Self {
        Self::new(self.x - rhs.x(), self.y - rhs.y(), self.z - rhs.z())
    }
}

impl Sub for Point3F {
    type Output = Vector3dF;

    fn sub(self, rhs: Self) -> Vector3dF {
        Vector3dF::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// `PointAtOffsetFromOrigin`.
pub fn point_at_offset_from_origin(offset: &Vector3dF) -> Point3F {
    Point3F::new(offset.x(), offset.y(), offset.z())
}

/// `ScalePoint(p, x_scale, y_scale, z_scale)`.
pub fn scale_point(p: &Point3F, x_scale: f32, y_scale: f32, z_scale: f32) -> Point3F {
    Point3F::new(p.x() * x_scale, p.y() * y_scale, p.z() * z_scale)
}

/// `ScalePoint(p, v)`: each coordinate is scaled by the component of `v`.
pub fn scale_point_by(p: &Point3F, v: &Vector3dF) -> Point3F {
    Point3F::new(p.x() * v.x(), p.y() * v.y(), p.z() * v.z())
}

/// `ScalePoint(p, scale)`: every coordinate is scaled by `scale`.
pub fn scale_point_uniform(p: &Point3F, scale: f32) -> Point3F {
    scale_point(p, scale, scale, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_arithmetic() {
        let a = Point3F::new(1.6, 5.1, 3.2);
        let v1 = Vector3dF::new(3.1, -3.2, 9.3);
        let v2 = Vector3dF::new(-8.1, 1.2, 3.3);
        let tests = [
            (Point3F::new(4.7, 1.9, 12.5), a + v1),
            (Point3F::new(-1.5, 8.3, -6.1), a - v1),
            (a, a - v1 + v1),
            (a, a + v1 - v1),
            (a, a + Vector3dF::default()),
            (Point3F::new(12.8, 0.7, 9.2), a + v1 - v2),
            (Point3F::new(-9.6, 9.5, -2.8), a - v1 + v2),
        ];
        for (expected, actual) in tests {
            assert_eq!(expected.to_string_cc(), actual.to_string_cc());
        }
        let mut a = a;
        a += v1;
        assert_eq!(
            Point3F::new(4.7, 1.9, 12.5).to_string_cc(),
            a.to_string_cc()
        );
        a -= v2;
        assert_eq!(
            Point3F::new(12.8, 0.7, 9.2).to_string_cc(),
            a.to_string_cc()
        );
    }

    #[test]
    fn vector_from_points() {
        let a = Point3F::new(1.6, 5.2, 3.2);
        let v1 = Vector3dF::new(3.1, -3.2, 9.3);
        let b = a + v1;
        assert_eq!((b - a).to_string_cc(), v1.to_string_cc());
    }

    #[test]
    fn scale() {
        assert_eq!(
            Point3F::default().to_string_cc(),
            scale_point_uniform(&Point3F::default(), 2.0).to_string_cc()
        );
        assert_eq!(
            Point3F::default().to_string_cc(),
            scale_point(&Point3F::default(), 2.0, 2.0, 2.0).to_string_cc()
        );
        assert_eq!(
            Point3F::new(2.0, -2.0, 4.0).to_string_cc(),
            scale_point_uniform(&Point3F::new(1.0, -1.0, 2.0), 2.0).to_string_cc()
        );
        assert_eq!(
            Point3F::new(2.0, -3.0, 8.0).to_string_cc(),
            scale_point(&Point3F::new(1.0, -1.0, 2.0), 2.0, 3.0, 4.0).to_string_cc()
        );
        let mut zero = Point3F::default();
        zero.scale(2.0);
        zero.scale_xyz(6.0, 3.0, 1.5);
        assert_eq!(Point3F::default().to_string_cc(), zero.to_string_cc());
        let mut point = Point3F::new(1.0, -1.0, 2.0);
        point.scale(2.0);
        point.scale_xyz(6.0, 3.0, 1.5);
        assert_eq!(
            Point3F::new(12.0, -6.0, 6.0).to_string_cc(),
            point.to_string_cc()
        );
    }

    #[test]
    fn is_origin() {
        assert!(Point3F::default().is_origin());
        assert!(!Point3F::new(0.0, 0.0, 0.1).is_origin());
        assert!(!Point3F::new(0.0, 0.1, 0.0).is_origin());
        assert!(!Point3F::new(0.1, 0.0, 0.0).is_origin());
        assert!(!Point3F::new(0.0, 0.0, -0.1).is_origin());
        assert!(!Point3F::new(0.0, -0.1, 0.0).is_origin());
        assert!(!Point3F::new(-0.1, 0.0, 0.0).is_origin());
    }

    #[test]
    fn offset_from_origin() {
        assert_eq!(
            Vector3dF::new(1.25, 2.5, -3.75),
            Point3F::new(1.25, 2.5, -3.75).offset_from_origin()
        );
    }

    #[test]
    fn to_string() {
        assert_eq!(
            "1.03125,2.5,-3",
            Point3F::new(1.03125, 2.5, -3.0).to_string_cc()
        );
    }
}
