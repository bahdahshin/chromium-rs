// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/modules/xr/xr_velocity.h` and `.cc`.
//!
//! The linear and angular velocity of a body that is tracked by XR.
//!
//! The C++ `XRVelocityFromMojo` reads `device::mojom::blink::XRVelocity`,
//! which is not in this tree. [`XrVelocityMojo`] has the same two optional
//! fields, and the function takes it instead.

use ui_gfx_s3::geometry::vector3d_f::{cross_product, Vector3dF};
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::transform::Transform;

/// `blink::XRVelocity`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XrVelocity {
    /// In meters per second.
    pub linear: Vector3dF,
    /// In radians per second about each axis.
    pub angular: Vector3dF,
}

/// The fields of `device::mojom::blink::XRVelocity`. A field that the mojo
/// message did not set is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XrVelocityMojo {
    pub linear: Option<Vector3dF>,
    pub angular: Option<Vector3dF>,
}

impl XrVelocity {
    /// Velocities of `point` when this point is at `origin`, both moving with
    /// the same body.
    pub fn at(&self, point: Point3F, origin: Point3F) -> XrVelocity {
        let offset = point_difference(point, origin);
        XrVelocity {
            linear: self.linear + cross_product(&self.angular, &offset),
            angular: self.angular,
        }
    }
}

/// `XRVelocityFromMojo`. Returns `None` unless both fields are set, as in
/// C++. `None` for `velocity` gives `None`.
pub fn xr_velocity_from_mojo(velocity: Option<&XrVelocityMojo>) -> Option<XrVelocity> {
    let velocity = velocity?;
    Some(XrVelocity {
        linear: velocity.linear?,
        angular: velocity.angular?,
    })
}

/// `RelativeXRVelocity`: the velocity of body `a` as seen in the space of body
/// `b`, whose space is `b_space_from_mojo` away from the mojo space.
pub fn relative_xr_velocity(
    a: Point3F,
    a_velocity: &XrVelocity,
    b: Point3F,
    b_velocity: &XrVelocity,
    b_space_from_mojo: &Transform,
) -> XrVelocity {
    // The velocity of b's body at a.
    let b_velocity_at_a = b_velocity.at(a, b);
    XrVelocity {
        linear: b_space_from_mojo.map_vector(a_velocity.linear - b_velocity_at_a.linear),
        angular: b_space_from_mojo.map_vector(a_velocity.angular - b_velocity.angular),
    }
}

/// `point - origin` as a vector, since `Point3F` has no such operator here.
fn point_difference(point: Point3F, origin: Point3F) -> Vector3dF {
    Vector3dF::new(
        point.x() - origin.x(),
        point.y() - origin.y(),
        point.z() - origin.z(),
    )
}

#[cfg(test)]
#[path = "xr_velocity_tests.rs"]
mod tests;
