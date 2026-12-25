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
pub(crate) fn format_f(value: f64) -> String {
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

    #[test]
    fn default_is_identity() {
        assert_eq!(Quaternion::default(), Quaternion::new(0.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn length_is_the_squared_length() {
        assert_eq!(Quaternion::new(1.0, 2.0, 2.0, 0.0).length(), 9.0);
    }
}
