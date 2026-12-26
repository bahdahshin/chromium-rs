// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/vector3d_f.h` and `vector3d_f.cc`.
//!
//! The C++ overloads of `Scale`, `InvScale` and `ScaleVector3d` are
//! `scale`, `scale_xyz`, `inv_scale`, `inv_scale_xyz`, `scale_vector3d`,
//! `scale_vector3d_by` and `scale_vector3d_uniform`.

use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::printf::format_g;

/// `kEpsilon` in `vector3d_f.cc`.
const K_EPSILON: f64 = 1.0e-6;

/// `gfx::Vector3dF`: a three-dimensional vector of floats.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3dF {
    x: f32,
    y: f32,
    z: f32,
}

impl Vector3dF {
    /// `Vector3dF(float x, float y, float z)`.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// `explicit Vector3dF(const Vector2dF&)`: z is zero.
    pub fn from_vector2d(other: Vector2dF) -> Self {
        Self {
            x: other.x(),
            y: other.y(),
            z: 0.0,
        }
    }

    pub const fn x(&self) -> f32 {
        self.x
    }

    pub fn set_x(&mut self, x: f32) {
        self.x = x;
    }

    pub const fn y(&self) -> f32 {
        self.y
    }

    pub fn set_y(&mut self, y: f32) {
        self.y = y;
    }

    pub const fn z(&self) -> f32 {
        self.z
    }

    pub fn set_z(&mut self, z: f32) {
        self.z = z;
    }

    /// True if all components of the vector are 0.
    pub fn is_zero(&self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.z == 0.0
    }

    /// Adds the components of `other` to this vector.
    pub fn add_vector(&mut self, other: &Self) {
        self.x += other.x;
        self.y += other.y;
        self.z += other.z;
    }

    /// Subtracts the components of `other` from this vector.
    pub fn subtract_vector(&mut self, other: &Self) {
        self.x -= other.x;
        self.y -= other.y;
        self.z -= other.z;
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.x = if self.x <= other.x { self.x } else { other.x };
        self.y = if self.y <= other.y { self.y } else { other.y };
        self.z = if self.z <= other.z { self.z } else { other.z };
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.x = if self.x >= other.x { self.x } else { other.x };
        self.y = if self.y >= other.y { self.y } else { other.y };
        self.z = if self.z >= other.z { self.z } else { other.z };
    }

    /// The square of the diagonal length of the vector.
    pub fn length_squared(&self) -> f64 {
        f64::from(self.x) * f64::from(self.x)
            + f64::from(self.y) * f64::from(self.y)
            + f64::from(self.z) * f64::from(self.z)
    }

    /// The diagonal length of the vector.
    pub fn length(&self) -> f32 {
        self.length_squared().sqrt() as f32
    }

    /// Scales all components of the vector by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xyz(scale, scale, scale);
    }

    /// Scales each component of the vector by its own factor.
    pub fn scale_xyz(&mut self, x_scale: f32, y_scale: f32, z_scale: f32) {
        self.x *= x_scale;
        self.y *= y_scale;
        self.z *= z_scale;
    }

    /// Divides all components of the vector by `inv_scale`.
    pub fn inv_scale(&mut self, inv_scale: f32) {
        self.inv_scale_xyz(inv_scale, inv_scale, inv_scale);
    }

    /// Divides each component of the vector by its own factor.
    pub fn inv_scale_xyz(&mut self, inv_x_scale: f32, inv_y_scale: f32, inv_z_scale: f32) {
        self.x /= inv_x_scale;
        self.y /= inv_y_scale;
        self.z /= inv_z_scale;
    }

    /// Takes the cross product of this vector with `other` and becomes the
    /// result.
    pub fn cross(&mut self, other: &Self) {
        let dx = f64::from(self.x);
        let dy = f64::from(self.y);
        let dz = f64::from(self.z);
        let x = (dy * f64::from(other.z) - dz * f64::from(other.y)) as f32;
        let y = (dz * f64::from(other.x) - dx * f64::from(other.z)) as f32;
        let z = (dx * f64::from(other.y) - dy * f64::from(other.x)) as f32;
        self.x = x;
        self.y = y;
        self.z = z;
    }

    /// Sets `out` to a unit-length vector in the direction of this vector, and
    /// returns true, if this vector is long enough. Otherwise `out` is set to
    /// this vector and the result is false.
    pub fn get_normalized(&self, out: &mut Self) -> bool {
        let length_squared = self.length_squared();
        *out = *self;
        if length_squared < K_EPSILON * K_EPSILON {
            return false;
        }
        out.inv_scale(length_squared.sqrt() as f32);
        true
    }

    /// `ToString`: `[x y z]`, each with `%g`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "[{} {} {}]",
            format_g(f64::from(self.x)),
            format_g(f64::from(self.y)),
            format_g(f64::from(self.z))
        )
    }
}

impl AddAssign for Vector3dF {
    fn add_assign(&mut self, other: Self) {
        self.add_vector(&other);
    }
}

impl SubAssign for Vector3dF {
    fn sub_assign(&mut self, other: Self) {
        self.subtract_vector(&other);
    }
}

impl Neg for Vector3dF {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Add for Vector3dF {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        let mut result = self;
        result.add_vector(&rhs);
        result
    }
}

impl Sub for Vector3dF {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        let mut result = self;
        result.subtract_vector(&rhs);
        result
    }
}

/// `CrossProduct`.
pub fn cross_product(lhs: &Vector3dF, rhs: &Vector3dF) -> Vector3dF {
    let mut result = *lhs;
    result.cross(rhs);
    result
}

/// `DotProduct`.
pub fn dot_product(lhs: &Vector3dF, rhs: &Vector3dF) -> f32 {
    lhs.x() * rhs.x() + lhs.y() * rhs.y() + lhs.z() * rhs.z()
}

/// `ScaleVector3d(v, x_scale, y_scale, z_scale)`.
pub fn scale_vector3d(v: &Vector3dF, x_scale: f32, y_scale: f32, z_scale: f32) -> Vector3dF {
    let mut scaled_v = *v;
    scaled_v.scale_xyz(x_scale, y_scale, z_scale);
    scaled_v
}

/// `ScaleVector3d(v, s)`: each component is scaled by the component of `s`.
pub fn scale_vector3d_by(v: &Vector3dF, s: &Vector3dF) -> Vector3dF {
    scale_vector3d(v, s.x(), s.y(), s.z())
}

/// `ScaleVector3d(v, scale)`: every component is scaled by `scale`.
pub fn scale_vector3d_uniform(v: &Vector3dF, scale: f32) -> Vector3dF {
    scale_vector3d(v, scale, scale, scale)
}

/// `AngleBetweenVectorsInDegrees`. The cosine is clamped to [-1, 1], so that
/// floating-point error does not give NaN.
pub fn angle_between_vectors_in_degrees(base: &Vector3dF, other: &Vector3dF) -> f32 {
    let cosine = dot_product(base, other) / base.length() / other.length();
    cosine.clamp(-1.0, 1.0).acos() * (180.0 / std::f32::consts::PI)
}

/// `ClockwiseAngleBetweenVectorsInDegrees`.
pub fn clockwise_angle_between_vectors_in_degrees(
    base: &Vector3dF,
    other: &Vector3dF,
    normal: &Vector3dF,
) -> f32 {
    let mut angle = angle_between_vectors_in_degrees(base, other);
    let mut cross = *base;
    cross.cross(other);
    // If the dot product of this cross product is normal, the shortest angle
    // between base and other was counterclockwise with respect to the surface
    // that normal represents, so the angle must be reversed.
    if dot_product(&cross, normal) > 0.0 {
        angle = 360.0 - angle;
    }
    angle
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `EXPECT_FLOAT_EQ`: the values are within four units in the last place.
    fn float_eq(expected: f32, actual: f32) -> bool {
        fn key(x: f32) -> i64 {
            let bits = x.to_bits() as i32;
            if bits < 0 {
                i64::from(i32::MIN - bits)
            } else {
                i64::from(bits)
            }
        }
        if expected.is_nan() || actual.is_nan() {
            return false;
        }
        (key(expected) - key(actual)).abs() <= 4
    }

    #[test]
    fn is_zero() {
        assert!(Vector3dF::new(0.0, 0.0, 0.0).is_zero());
        assert!(!Vector3dF::new(0.1, -0.1, 0.1).is_zero());
    }

    #[test]
    fn add_and_subtract() {
        let f1 = Vector3dF::new(3.1, 5.1, 2.7);
        let f2 = Vector3dF::new(4.3, -1.3, 8.1);
        assert_eq!(
            (f1 + Vector3dF::default()).to_string_cc(),
            f1.to_string_cc()
        );
        assert_eq!(
            (f1 + f2).to_string_cc(),
            Vector3dF::new(3.1 + 4.3, 5.1 - 1.3, 2.7 + 8.1).to_string_cc()
        );
        assert_eq!(
            (f1 - f2).to_string_cc(),
            Vector3dF::new(3.1 - 4.3, 5.1 + 1.3, 2.7 - 8.1).to_string_cc()
        );
    }

    #[test]
    fn negative() {
        let cases = [
            ([-0.0, -0.0, -0.0], [0.0, 0.0, 0.0]),
            ([-0.3, -0.3, -0.3], [0.3, 0.3, 0.3]),
            ([0.3, 0.3, 0.3], [-0.3, -0.3, -0.3]),
            ([-0.3, 0.3, -0.3], [0.3, -0.3, 0.3]),
            ([0.3, -0.3, -0.3], [-0.3, 0.3, 0.3]),
            ([-0.3, -0.3, 0.3], [0.3, 0.3, -0.3]),
        ];
        for (expected, input) in cases {
            let v = Vector3dF::new(input[0], input[1], input[2]);
            assert_eq!(
                Vector3dF::new(expected[0], expected[1], expected[2]).to_string_cc(),
                (-v).to_string_cc()
            );
        }
    }

    #[test]
    fn scale() {
        // Each entry has six values. Missing trailing values are zero, as in
        // the C++ array initialisers.
        let triple_values: [[f32; 6]; 19] = [
            [4.5, 1.2, 1.8, 3.3, 5.6, 4.2],
            [4.5, -1.2, -1.8, 3.3, 5.6, 4.2],
            [4.5, 1.2, -1.8, 3.3, 5.6, 4.2],
            [4.5, -1.2 - 1.8, 3.3, 5.6, 4.2, 0.0],
            [4.5, 1.2, 1.8, 3.3, -5.6, -4.2],
            [4.5, 1.2, 1.8, -3.3, -5.6, -4.2],
            [4.5, 1.2, -1.8, 3.3, -5.6, -4.2],
            [4.5, 1.2, -1.8, -3.3, -5.6, -4.2],
            [-4.5, 1.2, 1.8, 3.3, 5.6, 4.2],
            [-4.5, 1.2, 1.8, 0.0, 5.6, 4.2],
            [-4.5, 1.2, -1.8, 3.3, 5.6, 4.2],
            [-4.5, 1.2, -1.8, 0.0, 5.6, 4.2],
            [-4.5, 1.2, 1.8, 3.3, 0.0, 4.2],
            [4.5, 0.0, 1.8, 3.3, 5.6, 4.2],
            [-4.5, 1.2, -1.8, 3.3, 0.0, 4.2],
            [4.5, 0.0, -1.8, 3.3, 5.6, 4.2],
            [-4.5, 1.2, 1.8, 3.3, 5.6, 0.0],
            [-4.5, 1.2, -1.8, 3.3, 5.6, 0.0],
            [0.0, 1.2, 0.0, 3.3, 5.6, 4.2],
        ];
        for t in triple_values {
            let mut v = Vector3dF::new(t[0], t[1], t[2]);
            v.scale_xyz(t[3], t[4], t[5]);
            assert_eq!(t[0] * t[3], v.x());
            assert_eq!(t[1] * t[4], v.y());
            assert_eq!(t[2] * t[5], v.z());
            let v2 = scale_vector3d(&Vector3dF::new(t[0], t[1], t[2]), t[3], t[4], t[5]);
            assert_eq!(t[0] * t[3], v2.x());
            assert_eq!(t[1] * t[4], v2.y());
            assert_eq!(t[2] * t[5], v2.z());
        }
        // Each entry has four values. Missing trailing values are zero.
        let single_values: [[f32; 4]; 14] = [
            [4.5, 1.2, 1.8, 3.3],
            [4.5, -1.2, 1.8, 3.3],
            [4.5, 1.2, -1.8, 3.3],
            [4.5, -1.2, -1.8, 3.3],
            [-4.5, 1.2, 3.3, 0.0],
            [-4.5, 1.2, 0.0, 0.0],
            [-4.5, 1.2, 1.8, 3.3],
            [-4.5, 1.2, 1.8, 0.0],
            [4.5, 0.0, 1.8, 3.3],
            [0.0, 1.2, 1.8, 3.3],
            [4.5, 0.0, 1.8, 3.3],
            [0.0, 1.2, 1.8, 3.3],
            [4.5, 1.2, 0.0, 3.3],
            [4.5, 1.2, 0.0, 3.3],
        ];
        for t in single_values {
            let mut v = Vector3dF::new(t[0], t[1], t[2]);
            v.scale(t[3]);
            assert_eq!(t[0] * t[3], v.x());
            assert_eq!(t[1] * t[3], v.y());
            assert_eq!(t[2] * t[3], v.z());
            let v2 = scale_vector3d_uniform(&Vector3dF::new(t[0], t[1], t[2]), t[3]);
            assert_eq!(t[0] * t[3], v2.x());
            assert_eq!(t[1] * t[3], v2.y());
            assert_eq!(t[2] * t[3], v2.z());
        }
    }

    #[test]
    fn length() {
        let values: [[f32; 3]; 14] = [
            [0.0, 0.0, 0.0],
            [10.5, 20.5, 8.5],
            [20.5, 10.5, 8.5],
            [8.5, 20.5, 10.5],
            [10.5, 8.5, 20.5],
            [-10.5, -20.5, -8.5],
            [-20.5, 10.5, -8.5],
            [-8.5, -20.5, -10.5],
            [-10.5, -8.5, -20.5],
            [10.5, -20.5, 8.5],
            [-10.5, 20.5, 8.5],
            [10.5, -20.5, -8.5],
            [-10.5, 20.5, -8.5],
            // A large vector that fails if Length does not use double precision.
            [
                1236278317862780234892374893213178027.12122348904204230,
                335890352589839028212313231225425134332.38123,
                27861786423846742743236423478236784678.236713617231,
            ],
        ];
        for t in values {
            let v0 = f64::from(t[0]);
            let v1 = f64::from(t[1]);
            let v2 = f64::from(t[2]);
            let length_squared = v0 * v0 + v1 * v1 + v2 * v2;
            let length = length_squared.sqrt();
            let vector = Vector3dF::new(t[0], t[1], t[2]);
            assert_eq!(length_squared, vector.length_squared());
            assert!(float_eq(length as f32, vector.length()));
        }
    }

    #[test]
    fn dot_product_values() {
        let tests = [
            (0.0, [1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
            (0.0, [0.0, 1.0, 0.0], [1.0, 0.0, 1.0]),
            (0.0, [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]),
            (3.0, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            (1.2, [1.2, -1.2, 1.2], [1.0, 1.0, 1.0]),
            (1.2, [1.0, 1.0, 1.0], [1.2, -1.2, 1.2]),
            (38.72, [1.1, 2.2, 3.3], [4.4, 5.5, 6.6]),
        ];
        for (expected, a, b) in tests {
            let actual = dot_product(
                &Vector3dF::new(a[0], a[1], a[2]),
                &Vector3dF::new(b[0], b[1], b[2]),
            );
            assert_eq!(expected as f32, actual);
        }
    }

    #[test]
    fn cross_product_values() {
        let tests = [
            ([0.0; 3], [0.0; 3], [1.0, 1.0, 1.0]),
            ([0.0; 3], [1.0, 1.0, 1.0], [0.0; 3]),
            ([0.0; 3], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            ([0.0; 3], [1.6, 10.6, -10.6], [1.6, 10.6, -10.6]),
            ([1.0, -1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
            ([-1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 0.0]),
            ([0.0, 1.0, -1.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0]),
            ([-1.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]),
            ([1.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0]),
            ([0.0, -1.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ];
        for (expected, a, b) in tests {
            let actual = cross_product(
                &Vector3dF::new(a[0], a[1], a[2]),
                &Vector3dF::new(b[0], b[1], b[2]),
            );
            assert_eq!(
                Vector3dF::new(expected[0], expected[1], expected[2]).to_string_cc(),
                actual.to_string_cc()
            );
        }
    }

    #[test]
    fn clamp_vector3d_f() {
        let mut a = Vector3dF::new(3.5, 5.5, 7.5);
        let check = |a: &Vector3dF, e: [f32; 3]| {
            assert_eq!(
                Vector3dF::new(e[0], e[1], e[2]).to_string_cc(),
                a.to_string_cc()
            );
        };
        check(&a, [3.5, 5.5, 7.5]);
        a.set_to_max(&Vector3dF::new(2.0, 4.5, 6.5));
        check(&a, [3.5, 5.5, 7.5]);
        a.set_to_max(&Vector3dF::new(3.5, 5.5, 7.5));
        check(&a, [3.5, 5.5, 7.5]);
        a.set_to_max(&Vector3dF::new(4.5, 2.0, 6.5));
        check(&a, [4.5, 5.5, 7.5]);
        a.set_to_max(&Vector3dF::new(3.5, 6.5, 6.5));
        check(&a, [4.5, 6.5, 7.5]);
        a.set_to_max(&Vector3dF::new(3.5, 5.5, 8.5));
        check(&a, [4.5, 6.5, 8.5]);
        a.set_to_max(&Vector3dF::new(8.5, 10.5, 12.5));
        check(&a, [8.5, 10.5, 12.5]);
        a.set_to_min(&Vector3dF::new(9.5, 11.5, 13.5));
        check(&a, [8.5, 10.5, 12.5]);
        a.set_to_min(&Vector3dF::new(8.5, 10.5, 12.5));
        check(&a, [8.5, 10.5, 12.5]);
        a.set_to_min(&Vector3dF::new(7.5, 11.5, 13.5));
        check(&a, [7.5, 10.5, 12.5]);
        a.set_to_min(&Vector3dF::new(9.5, 9.5, 13.5));
        check(&a, [7.5, 9.5, 12.5]);
        a.set_to_min(&Vector3dF::new(9.5, 11.5, 11.5));
        check(&a, [7.5, 9.5, 11.5]);
        a.set_to_min(&Vector3dF::new(3.5, 5.5, 7.5));
        check(&a, [3.5, 5.5, 7.5]);
    }

    #[test]
    fn angle_between_vectors_in_degrees_values() {
        let tests: [(f32, [f32; 3], [f32; 3]); 5] = [
            (0.0, [0.0, 1.0, 0.0], [0.0, 1.0, 0.0]),
            (90.0, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            (
                45.0,
                [0.0, 1.0, 0.0],
                [0.0, 0.707_106_77_f32, 0.707_106_77_f32],
            ),
            (180.0, [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]),
            // Close enough that acos needs the clamp, or it gives NaN.
            (
                0.0,
                [0.0, -0.990842, -0.003177],
                [0.0, -0.999995, -0.003124],
            ),
        ];
        for (expected, a, b) in tests {
            let va = Vector3dF::new(a[0], a[1], a[2]);
            let vb = Vector3dF::new(b[0], b[1], b[2]);
            assert!(float_eq(
                expected,
                angle_between_vectors_in_degrees(&va, &vb)
            ));
            assert!(float_eq(
                expected,
                angle_between_vectors_in_degrees(&vb, &va)
            ));
        }
    }

    #[test]
    fn clockwise_angle_between_vectors_in_degrees_values() {
        let tests: [(f32, [f32; 3], [f32; 3]); 5] = [
            (0.0, [0.0, 1.0, 0.0], [0.0, 1.0, 0.0]),
            (90.0, [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
            (
                45.0,
                [0.0, -1.0, 0.0],
                [0.0, -0.707_106_77_f32, 0.707_106_77_f32],
            ),
            (180.0, [0.0, -1.0, 0.0], [0.0, 1.0, 0.0]),
            (270.0, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ];
        let normal = Vector3dF::new(1.0, 0.0, 0.0);
        for (expected, a, b) in tests {
            let va = Vector3dF::new(a[0], a[1], a[2]);
            let vb = Vector3dF::new(b[0], b[1], b[2]);
            let actual = clockwise_angle_between_vectors_in_degrees(&va, &vb, &normal);
            assert!(float_eq(expected, actual));
            let mut actual = -clockwise_angle_between_vectors_in_degrees(&vb, &va, &normal);
            if actual < 0.0 {
                actual += 360.0;
            }
            assert!(float_eq(expected, actual));
        }
    }

    #[test]
    fn get_normalized() {
        let tiny = f32::MIN_POSITIVE;
        let tests = [
            (false, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            (false, [tiny, tiny, tiny], [tiny, tiny, tiny]),
            (true, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            (true, [f32::MAX, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ];
        for (expected, v, normalized) in tests {
            let mut n = Vector3dF::default();
            let result = Vector3dF::new(v[0], v[1], v[2]).get_normalized(&mut n);
            assert_eq!(expected, result);
            assert_eq!(
                Vector3dF::new(normalized[0], normalized[1], normalized[2]).to_string_cc(),
                n.to_string_cc()
            );
        }
    }

    #[test]
    fn to_string() {
        assert_eq!(
            "[1.03125 2.5 -3]",
            Vector3dF::new(1.03125, 2.5, -3.0).to_string_cc()
        );
    }
}
