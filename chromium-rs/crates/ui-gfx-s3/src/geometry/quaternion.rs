// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/quaternion.h` and `quaternion.cc`.
//!
//! Neither file is in a slice of its own, so they are ported here, because
//! `DecomposedTransform` and `Transform` need them. The C++ constructors that
//! take vectors are `from_vector_and_angle` and `from_vectors`.

use std::ops::{Add, Div, Mul};

use crate::geometry::vector3d_f::{cross_product, dot_product, Vector3dF};

/// `kEpsilon` in `quaternion.cc`.
const K_EPSILON: f64 = 1e-5;

/// `%f` of a double, as the C library prints it with six decimals.
pub fn format_f(value: f64) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        };
    }
    if value.is_infinite() {
        return if value < 0.0 {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    format!("{value:.6}")
}

/// `gfx::Quaternion`: a rotation, as x, y, z and w with doubles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quaternion {
    x: f64,
    y: f64,
    z: f64,
    w: f64,
}

impl Default for Quaternion {
    /// The identity rotation, with w 1.
    fn default() -> Self {
        Self::new(0.0, 0.0, 0.0, 1.0)
    }
}

impl Quaternion {
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }

    /// `Quaternion(const Vector3dF& axis, double angle)`. When the axis is too
    /// short, the result is the default identity rotation.
    pub fn from_vector_and_angle(axis: &Vector3dF, theta: f64) -> Self {
        let length = axis.length();
        if f64::from(length.abs()) < K_EPSILON {
            return Self::default();
        }
        let mut normalized = *axis;
        normalized.inv_scale(length);
        let theta = theta * 0.5;
        let s = theta.sin();
        Self::new(
            f64::from(normalized.x()) * s,
            f64::from(normalized.y()) * s,
            f64::from(normalized.z()) * s,
            theta.cos(),
        )
    }

    /// `Quaternion(const Vector3dF& from, const Vector3dF& to)`: the rotation
    /// from `from` to `to`.
    pub fn from_vectors(from: &Vector3dF, to: &Vector3dF) -> Self {
        let dot = f64::from(dot_product(from, to));
        let norm = (from.length_squared() * to.length_squared()).sqrt();
        let mut real = norm + dot;
        let axis = if real < K_EPSILON * norm {
            real = 0.0;
            if from.x().abs() > from.z().abs() {
                Vector3dF::new(-from.y(), from.x(), 0.0)
            } else {
                Vector3dF::new(0.0, -from.z(), from.y())
            }
        } else {
            cross_product(from, to)
        };
        Self::new(
            f64::from(axis.x()),
            f64::from(axis.y()),
            f64::from(axis.z()),
            real,
        )
        .normalized()
    }

    /// `FromAxisAngle`.
    pub fn from_axis_angle(x: f64, y: f64, z: f64, angle: f64) -> Self {
        let length = (x * x + y * y + z * z).sqrt();
        if length.abs() < K_EPSILON {
            return Self::new(0.0, 0.0, 0.0, 1.0);
        }
        let scale = (0.5 * angle).sin() / length;
        Self::new(scale * x, scale * y, scale * z, (0.5 * angle).cos())
    }

    pub const fn x(&self) -> f64 {
        self.x
    }

    pub fn set_x(&mut self, x: f64) {
        self.x = x;
    }

    pub const fn y(&self) -> f64 {
        self.y
    }

    pub fn set_y(&mut self, y: f64) {
        self.y = y;
    }

    pub const fn z(&self) -> f64 {
        self.z
    }

    pub fn set_z(&mut self, z: f64) {
        self.z = z;
    }

    pub const fn w(&self) -> f64 {
        self.w
    }

    pub fn set_w(&mut self, w: f64) {
        self.w = w;
    }

    /// The conjugate, with the vector part negated.
    pub fn inverse(&self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// The same rotation, with every component negated.
    pub fn flip(&self) -> Self {
        Self::new(-self.x, -self.y, -self.z, -self.w)
    }

    /// Spherical linear interpolation towards `to` by `t`.
    pub fn slerp(&self, to: &Self, t: f64) -> Self {
        let mut from = *self;
        let mut cos_half_angle = from.x * to.x + from.y * to.y + from.z * to.z + from.w * to.w;
        if cos_half_angle < 0.0 {
            from = from.flip();
            cos_half_angle = -cos_half_angle;
        }
        if cos_half_angle > 1.0 {
            cos_half_angle = 1.0;
        }
        let sin_half_angle = (1.0 - cos_half_angle * cos_half_angle).sqrt();
        if sin_half_angle < K_EPSILON {
            return *self;
        }
        let half_angle = cos_half_angle.acos();
        let scale_a = ((1.0 - t) * half_angle).sin() / sin_half_angle;
        let scale_b = (t * half_angle).sin() / sin_half_angle;
        (scale_a * from) + (scale_b * *to)
    }

    /// Linear interpolation towards `q` by `t`, then normalized.
    pub fn lerp(&self, q: &Self, t: f64) -> Self {
        (((1.0 - t) * *self) + (t * *q)).normalized()
    }

    /// C++ `Length()`: this is the squared length of the four components, and
    /// not its square root. Callers rely on that.
    pub fn length(&self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w
    }

    /// The quaternion divided by its length. Short quaternions are returned
    /// unchanged.
    pub fn normalized(&self) -> Self {
        let length = self.length();
        if length < K_EPSILON {
            return *self;
        }
        *self / length.sqrt()
    }

    /// `ToString`.
    pub fn to_string_cc(&self) -> String {
        let abs_theta = (self.w.acos() * 2.0) as f32;
        let scale = (1.0 / (f64::from(abs_theta) * 0.5).sin()) as f32;
        let mut v = Vector3dF::new(self.x as f32, self.y as f32, self.z as f32);
        v.scale(scale);
        let theta_over_pi = abs_theta / std::f32::consts::PI;
        format!(
            "[{} {} {} {}], v:{}, \u{3b8}:{}\u{3c0}",
            format_f(self.x),
            format_f(self.y),
            format_f(self.z),
            format_f(self.w),
            v.to_string_cc(),
            format_f(f64::from(theta_over_pi)),
        )
    }
}

impl Add for Quaternion {
    type Output = Self;

    fn add(self, q: Self) -> Self {
        Self::new(q.x + self.x, q.y + self.y, q.z + self.z, q.w + self.w)
    }
}

impl Mul for Quaternion {
    type Output = Self;

    fn mul(self, q: Self) -> Self {
        Self::new(
            self.w * q.x + self.x * q.w + self.y * q.z - self.z * q.y,
            self.w * q.y - self.x * q.z + self.y * q.w + self.z * q.x,
            self.w * q.z + self.x * q.y - self.y * q.x + self.z * q.w,
            self.w * q.w - self.x * q.x - self.y * q.y - self.z * q.z,
        )
    }
}

impl Mul<f64> for Quaternion {
    type Output = Self;

    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s, self.w * s)
    }
}

impl Mul<Quaternion> for f64 {
    type Output = Quaternion;

    fn mul(self, q: Quaternion) -> Quaternion {
        Quaternion::new(q.x * self, q.y * self, q.z * self, q.w * self)
    }
}

impl Div<f64> for Quaternion {
    type Output = Self;

    fn div(self, s: f64) -> Self {
        let inv = 1.0 / s;
        self * inv
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// `EXPECT_FLOAT_EQ` on doubles: both values are cast to float, and they
    /// must be within four units in the last place.
    fn float_eq(expected: f64, actual: f64) -> bool {
        fn key(x: f32) -> i64 {
            let bits = x.to_bits() as i32;
            if bits < 0 {
                i64::from(i32::MIN - bits)
            } else {
                i64::from(bits)
            }
        }
        let (e, a) = (expected as f32, actual as f32);
        if e.is_nan() || a.is_nan() {
            return false;
        }
        (key(e) - key(a)).abs() <= 4
    }

    /// `CompareQuaternions`.
    fn compare_quaternions(a: Quaternion, b: Quaternion) {
        assert!(float_eq(a.x(), b.x()), "x: {a:?} {b:?}");
        assert!(float_eq(a.y(), b.y()), "y: {a:?} {b:?}");
        assert!(float_eq(a.z(), b.z()), "z: {a:?} {b:?}");
        assert!(float_eq(a.w(), b.w()), "w: {a:?} {b:?}");
    }

    /// `EXPECT_QUATERNION`: each component is within 1e-7.
    fn expect_quaternion(expected: Quaternion, actual: Quaternion) {
        const EPSILON: f64 = 1e-7;
        assert!((expected.x() - actual.x()).abs() <= EPSILON, "{actual:?}");
        assert!((expected.y() - actual.y()).abs() <= EPSILON, "{actual:?}");
        assert!((expected.z() - actual.z()).abs() <= EPSILON, "{actual:?}");
        assert!((expected.w() - actual.w()).abs() <= EPSILON, "{actual:?}");
    }

    #[test]
    fn default_is_identity() {
        assert_eq!(Quaternion::default(), Quaternion::new(0.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn length_is_the_squared_length() {
        assert_eq!(Quaternion::new(1.0, 2.0, 2.0, 0.0).length(), 9.0);
    }

    #[test]
    fn default_construction() {
        compare_quaternions(Quaternion::new(0.0, 0.0, 0.0, 1.0), Quaternion::default());
    }

    #[test]
    fn axis_angle_common() {
        let radians = 0.5;
        let q = Quaternion::from_vector_and_angle(&Vector3dF::new(1.0, 0.0, 0.0), radians);
        compare_quaternions(
            Quaternion::new((radians / 2.0).sin(), 0.0, 0.0, (radians / 2.0).cos()),
            q,
        );
    }

    #[test]
    fn vector_to_vector_rotation() {
        let q = Quaternion::from_vectors(
            &Vector3dF::new(1.0, 0.0, 0.0),
            &Vector3dF::new(0.0, 1.0, 0.0),
        );
        let r = Quaternion::from_vector_and_angle(
            &Vector3dF::new(0.0, 0.0, 1.0),
            f64::from(std::f32::consts::PI / 2.0),
        );
        assert!(float_eq(r.x(), q.x()));
        assert!(float_eq(r.y(), q.y()));
        assert!(float_eq(r.z(), q.z()));
        assert!(float_eq(r.w(), q.w()));
    }

    #[test]
    fn axis_angle_with_zero_length_axis() {
        let q = Quaternion::from_vector_and_angle(&Vector3dF::new(0.0, 0.0, 0.0), 0.5);
        // If the axis has zero length, the default values are used.
        compare_quaternions(q, Quaternion::default());
    }

    #[test]
    fn addition() {
        for t in [0.0, 1.0, 100.0] {
            let a = Quaternion::new(t, 2.0 * t, 3.0 * t, 4.0 * t);
            let b = Quaternion::new(5.0 * t, 4.0 * t, 3.0 * t, 2.0 * t);
            let sum = a + b;
            compare_quaternions(Quaternion::new(t, t, t, t) * 6.0, sum);
        }
    }

    #[test]
    fn multiplication() {
        let cases = [
            (
                Quaternion::new(1.0, 0.0, 0.0, 0.0),
                Quaternion::new(1.0, 0.0, 0.0, 0.0),
                Quaternion::new(0.0, 0.0, 0.0, -1.0),
            ),
            (
                Quaternion::new(0.0, 1.0, 0.0, 0.0),
                Quaternion::new(0.0, 1.0, 0.0, 0.0),
                Quaternion::new(0.0, 0.0, 0.0, -1.0),
            ),
            (
                Quaternion::new(0.0, 0.0, 1.0, 0.0),
                Quaternion::new(0.0, 0.0, 1.0, 0.0),
                Quaternion::new(0.0, 0.0, 0.0, -1.0),
            ),
            (
                Quaternion::new(0.0, 0.0, 0.0, 1.0),
                Quaternion::new(0.0, 0.0, 0.0, 1.0),
                Quaternion::new(0.0, 0.0, 0.0, 1.0),
            ),
            (
                Quaternion::new(1.0, 2.0, 3.0, 4.0),
                Quaternion::new(5.0, 6.0, 7.0, 8.0),
                Quaternion::new(24.0, 48.0, 48.0, -6.0),
            ),
            (
                Quaternion::new(5.0, 6.0, 7.0, 8.0),
                Quaternion::new(1.0, 2.0, 3.0, 4.0),
                Quaternion::new(32.0, 32.0, 56.0, -6.0),
            ),
        ];
        for (a, b, expected) in cases {
            compare_quaternions(expected, a * b);
        }
    }

    #[test]
    fn scaling() {
        for s in [0.0, 10.0, 100.0] {
            let q = Quaternion::new(1.0, 2.0, 3.0, 4.0);
            let expected = Quaternion::new(s, 2.0 * s, 3.0 * s, 4.0 * s);
            compare_quaternions(expected, q * s);
            compare_quaternions(expected, s * q);
            if s > 0.0 {
                compare_quaternions(expected, q / (1.0 / s));
            }
        }
    }

    #[test]
    fn normalization() {
        let mut q = Quaternion::new(1.0, -1.0, 1.0, -1.0);
        assert!((q.length() - 4.0).abs() <= 1e-7);
        q = q.normalized();
        assert!((q.length() - 1.0).abs() <= 1e-7);
        assert!((q.x() - 0.5).abs() <= 1e-7);
        assert!((q.y() + 0.5).abs() <= 1e-7);
        assert!((q.z() - 0.5).abs() <= 1e-7);
        assert!((q.w() + 0.5).abs() <= 1e-7);
    }

    #[test]
    fn lerp() {
        for i in 1..100 {
            let a = Quaternion::new(0.0, 0.0, 0.0, 0.0);
            let b = Quaternion::new(1.0, 2.0, 3.0, 4.0);
            let t = i as f32 / 100.0;
            let interpolated = a.lerp(&b, f64::from(t));
            let s = 1.0 / 30.0_f64.sqrt();
            compare_quaternions(Quaternion::new(1.0, 2.0, 3.0, 4.0) * s, interpolated);
        }
        let a = Quaternion::new(4.0, 3.0, 2.0, 1.0);
        let b = Quaternion::new(1.0, 2.0, 3.0, 4.0);
        compare_quaternions(a.normalized(), a.lerp(&b, 0.0));
        compare_quaternions(b.normalized(), a.lerp(&b, 1.0));
        compare_quaternions(
            Quaternion::new(1.0, 1.0, 1.0, 1.0).normalized(),
            a.lerp(&b, 0.5),
        );
    }

    #[test]
    fn slerp() {
        let axis = Vector3dF::new(1.0, 1.0, 1.0);
        let start_radians = -0.5;
        let stop_radians = 0.5;
        let start = Quaternion::from_vector_and_angle(&axis, start_radians);
        let stop = Quaternion::from_vector_and_angle(&axis, stop_radians);
        for i in 0..100 {
            let t = i as f32 / 100.0;
            let radians = (1.0 - f64::from(t)) * start_radians + f64::from(t) * stop_radians;
            let expected = Quaternion::from_vector_and_angle(&axis, radians);
            let interpolated = start.slerp(&stop, f64::from(t));
            expect_quaternion(expected, interpolated);
        }
    }

    #[test]
    fn slerp_opposite_angles() {
        let axis = Vector3dF::new(1.0, 1.0, 1.0);
        let start_radians = -PI / 2.0;
        let stop_radians = PI / 2.0;
        let start = Quaternion::from_vector_and_angle(&axis, start_radians);
        let stop = Quaternion::from_vector_and_angle(&axis, stop_radians);
        // When the quaternions point in fully opposite directions, the result is
        // ambiguous. It rotates as in https://www.w3.org/TR/css-transforms-1/.
        let expected = Quaternion::from_vector_and_angle(&axis, 0.0);
        let interpolated = start.slerp(&stop, 0.5);
        expect_quaternion(expected, interpolated);
    }

    #[test]
    fn slerp_rotate_x_rotate_y() {
        let start = Quaternion::from_vector_and_angle(&Vector3dF::new(1.0, 0.0, 0.0), PI / 2.0);
        let stop = Quaternion::from_vector_and_angle(&Vector3dF::new(0.0, 1.0, 0.0), PI / 2.0);
        let interpolated = start.slerp(&stop, 0.5);
        let expected_angle = (1.0_f64 / 3.0).acos();
        let xy = (0.5 * expected_angle).sin() / 2.0_f64.sqrt();
        let expected = Quaternion::new(xy, xy, 0.0, (0.5 * expected_angle).cos());
        expect_quaternion(expected, interpolated);
    }

    #[test]
    fn slerp_360() {
        // A 360 degree rotation.
        let start = Quaternion::new(0.0, 0.0, 0.0, -1.0);
        let stop = Quaternion::from_vector_and_angle(&Vector3dF::new(0.0, 0.0, 1.0), PI / 2.0);
        let interpolated = start.slerp(&stop, 0.5);
        let expected_half_angle = PI / 8.0;
        let expected = Quaternion::new(
            0.0,
            0.0,
            expected_half_angle.sin(),
            expected_half_angle.cos(),
        );
        expect_quaternion(expected, interpolated);
    }

    #[test]
    fn slerp_equivalent_quaternions() {
        let start = Quaternion::from_vector_and_angle(&Vector3dF::new(1.0, 0.0, 0.0), PI / 3.0);
        let stop = start.flip();
        let interpolated = start.slerp(&stop, 0.5);
        expect_quaternion(start, interpolated);
    }

    #[test]
    fn slerp_quaternion_with_inverse() {
        let start = Quaternion::from_vector_and_angle(&Vector3dF::new(1.0, 0.0, 0.0), PI / 3.0);
        let stop = start.inverse();
        let interpolated = start.slerp(&stop, 0.5);
        let expected = Quaternion::new(0.0, 0.0, 0.0, 1.0);
        expect_quaternion(expected, interpolated);
    }

    #[test]
    fn slerp_obtuse_angle() {
        let start = Quaternion::from_vector_and_angle(&Vector3dF::new(1.0, 1.0, 0.0), PI / 2.0);
        let stop =
            Quaternion::from_vector_and_angle(&Vector3dF::new(0.0, 1.0, -1.0), 3.0 * PI / 2.0);
        let interpolated = start.slerp(&stop, 0.5);
        let expected_half_angle = -(0.5_f64).atan();
        let xz = expected_half_angle.sin() / 2.0_f64.sqrt();
        let expected = Quaternion::new(xz, 0.0, xz, -expected_half_angle.cos());
        expect_quaternion(expected, interpolated);
    }

    #[test]
    fn equals() {
        assert!(Quaternion::default() == Quaternion::default());
        assert!(Quaternion::default() == Quaternion::new(0.0, 0.0, 0.0, 1.0));
        assert!(Quaternion::new(1.0, 5.2, -8.5, 222.2) == Quaternion::new(1.0, 5.2, -8.5, 222.2));
        assert!(Quaternion::default() != Quaternion::new(1.0, 0.0, 0.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(0.0, 1.0, 0.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(0.0, 0.0, 1.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(1.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn not_equals() {
        assert!(!(Quaternion::default() != Quaternion::default()));
        assert!(
            !(Quaternion::new(1.0, 5.2, -8.5, 222.2) != Quaternion::new(1.0, 5.2, -8.5, 222.2))
        );
        assert!(Quaternion::default() != Quaternion::new(1.0, 0.0, 0.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(0.0, 1.0, 0.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(0.0, 0.0, 1.0, 0.0));
        assert!(Quaternion::default() != Quaternion::new(1.0, 0.0, 0.0, 1.0));
    }
}
