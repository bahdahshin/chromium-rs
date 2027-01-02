// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `xr_velocity.rs`, ported from
//! `third_party/blink/renderer/modules/xr/xr_velocity_test.cc`.

use ui_gfx_s3::geometry::vector3d_f::Vector3dF;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::transform::Transform;

use super::{relative_xr_velocity, xr_velocity_from_mojo, XrVelocity, XrVelocityMojo};

const EPSILON: f32 = 1e-5;

fn expect_near(actual: Vector3dF, expected: Vector3dF) {
    assert!(
        (actual.x() - expected.x()).abs() < EPSILON,
        "{actual:?} != {expected:?}"
    );
    assert!(
        (actual.y() - expected.y()).abs() < EPSILON,
        "{actual:?} != {expected:?}"
    );
    assert!(
        (actual.z() - expected.z()).abs() < EPSILON,
        "{actual:?} != {expected:?}"
    );
}

fn point(x: f32, y: f32, z: f32) -> Point3F {
    Point3F::new(x, y, z)
}

fn velocity(linear: Vector3dF, angular: Vector3dF) -> XrVelocity {
    XrVelocity { linear, angular }
}

#[test]
fn at() {
    // A body spinning about z at 1 rad/s, with its origin moving along x.
    let body = velocity(Vector3dF::new(1.0, 0.0, 0.0), Vector3dF::new(0.0, 0.0, 1.0));
    let at_point = body.at(point(1.0, 2.0, 0.0), point(1.0, 1.0, 0.0));
    expect_near(at_point.linear, Vector3dF::new(0.0, 0.0, 0.0));
    expect_near(at_point.angular, Vector3dF::new(0.0, 0.0, 1.0));

    let at_origin = body.at(point(1.0, 1.0, 0.0), point(1.0, 1.0, 0.0));
    expect_near(at_origin.linear, Vector3dF::new(1.0, 0.0, 0.0));
}

#[test]
fn from_mojo_needs_both_velocities() {
    assert_eq!(xr_velocity_from_mojo(None), None);

    let mut mojo_velocity = XrVelocityMojo {
        linear: Some(Vector3dF::new(1.0, 2.0, 3.0)),
        angular: None,
    };
    assert_eq!(xr_velocity_from_mojo(Some(&mojo_velocity)), None);

    mojo_velocity.angular = Some(Vector3dF::new(4.0, 5.0, 6.0));
    let converted = xr_velocity_from_mojo(Some(&mojo_velocity));
    assert_eq!(
        converted,
        Some(velocity(
            Vector3dF::new(1.0, 2.0, 3.0),
            Vector3dF::new(4.0, 5.0, 6.0)
        ))
    );
}

#[test]
fn relative_to_stationary_body() {
    let body = velocity(Vector3dF::new(1.0, 2.0, 3.0), Vector3dF::new(4.0, 5.0, 6.0));
    let relative = relative_xr_velocity(
        point(1.0, 1.0, 1.0),
        &body,
        point(-2.0, 0.0, 5.0),
        &XrVelocity::default(),
        &Transform::default(),
    );
    expect_near(relative.linear, body.linear);
    expect_near(relative.angular, body.angular);
}

#[test]
fn relative_to_rotated_body_uses_its_coordinates() {
    let mut body_from_mojo = Transform::default();
    body_from_mojo.rotate_about_y_axis(90.0);
    let relative = relative_xr_velocity(
        point(0.0, 0.0, 0.0),
        &velocity(Vector3dF::new(1.0, 0.0, 0.0), Vector3dF::new(1.0, 0.0, 0.0)),
        point(0.0, 0.0, 0.0),
        &XrVelocity::default(),
        &body_from_mojo,
    );
    expect_near(relative.linear, Vector3dF::new(0.0, 0.0, -1.0));
    expect_near(relative.angular, Vector3dF::new(0.0, 0.0, -1.0));
}

#[test]
fn point_moving_with_the_body_is_still_relative_to_it() {
    let body_origin = point(0.0, 1.0, 0.0);
    let body_velocity = velocity(Vector3dF::new(1.0, 0.0, 0.0), Vector3dF::new(0.0, 2.0, 0.0));
    let target = point(0.0, 1.0, -1.0);
    let relative = relative_xr_velocity(
        target,
        &body_velocity.at(target, body_origin),
        body_origin,
        &body_velocity,
        &Transform::default(),
    );
    expect_near(relative.linear, Vector3dF::new(0.0, 0.0, 0.0));
    expect_near(relative.angular, Vector3dF::new(0.0, 0.0, 0.0));
}

#[test]
fn stationary_point_relative_to_spinning_body() {
    // Seen from a body spinning about y, a stationary point one meter in front
    // of it sweeps around the other way.
    let relative = relative_xr_velocity(
        point(0.0, 0.0, -1.0),
        &XrVelocity::default(),
        point(0.0, 0.0, 0.0),
        &velocity(Vector3dF::new(0.0, 0.0, 0.0), Vector3dF::new(0.0, 2.0, 0.0)),
        &Transform::default(),
    );
    expect_near(relative.linear, Vector3dF::new(2.0, 0.0, 0.0));
    expect_near(relative.angular, Vector3dF::new(0.0, -2.0, 0.0));
}
