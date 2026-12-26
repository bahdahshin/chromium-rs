// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/transform_unittest.cc`.

mod common;

use common::*;
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::decomposed_transform::DecomposedTransform;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s3::geometry::vector3d_f::{cross_product, Vector3dF};
use ui_gfx_s4::geometry::box_f::BoxF;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::quad_f::QuadF;
use ui_gfx_s4::geometry::transform::Transform;

/// `Transform::RowMajor`: the sixteen values are given in row order.
fn rm(v: [f64; 16]) -> Transform {
    Transform::row_major(
        v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13],
        v[14], v[15],
    )
}

/// `Transform::ColMajor`: the sixteen values are given in column order.
fn cm(v: [f64; 16]) -> Transform {
    Transform::col_major(&v)
}

/// `EXPECT_ROWn_EQ(a, b, c, d, transform)`.
macro_rules! expect_row_eq {
    ($row:expr, $a:expr, $b:expr, $c:expr, $d:expr, $t:expr) => {
        assert_float_eq($a, $t.rc($row, 0));
        assert_float_eq($b, $t.rc($row, 1));
        assert_float_eq($c, $t.rc($row, 2));
        assert_float_eq($d, $t.rc($row, 3));
    };
}

/// `EXPECT_ROWn_NEAR(a, b, c, d, transform, error)`.
macro_rules! expect_row_near {
    ($row:expr, $a:expr, $b:expr, $c:expr, $d:expr, $t:expr, $err:expr) => {
        assert_near($a, $t.rc($row, 0), $err);
        assert_near($b, $t.rc($row, 1), $err);
        assert_near($c, $t.rc($row, 2), $err);
        assert_near($d, $t.rc($row, 3), $err);
    };
}

/// Two points are nearly equal when `PointsAreNearlyEqual` says so.
trait NearlyEqualPoint {
    fn nearly_equal(&self, other: &Self) -> bool;
}

impl NearlyEqualPoint for PointF {
    fn nearly_equal(&self, other: &Self) -> bool {
        self.is_within_distance(other, 0.01)
    }
}

impl NearlyEqualPoint for Point3F {
    fn nearly_equal(&self, other: &Self) -> bool {
        self.squared_distance_to(other) < 0.0001
    }
}

fn points_are_nearly_equal<P: NearlyEqualPoint>(lhs: P, rhs: P) -> bool {
    lhs.nearly_equal(&rhs)
}

fn matrices_are_nearly_equal(lhs: &Transform, rhs: &Transform) -> bool {
    let epsilon = 0.0001;
    for row in 0..4 {
        for col in 0..4 {
            if (lhs.rc(row, col) - rhs.rc(row, col)).abs() > epsilon {
                return false;
            }
        }
    }
    true
}

fn get_test_matrix1() -> Transform {
    let transform = cm([
        10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 21.0, 22.0, 23.0, 24.0,
        25.0,
    ]);
    expect_row_eq!(0, 10.0, 14.0, 18.0, 22.0, transform);
    expect_row_eq!(1, 11.0, 15.0, 19.0, 23.0, transform);
    expect_row_eq!(2, 12.0, 16.0, 20.0, 24.0, transform);
    expect_row_eq!(3, 13.0, 17.0, 21.0, 25.0, transform);
    transform
}

fn get_test_matrix2() -> Transform {
    let transform = rm([
        30.0, 34.0, 38.0, 42.0, 31.0, 35.0, 39.0, 43.0, 32.0, 36.0, 40.0, 44.0, 33.0, 37.0, 41.0,
        45.0,
    ]);
    expect_row_eq!(0, 30.0, 34.0, 38.0, 42.0, transform);
    expect_row_eq!(1, 31.0, 35.0, 39.0, 43.0, transform);
    expect_row_eq!(2, 32.0, 36.0, 40.0, 44.0, transform);
    expect_row_eq!(3, 33.0, 37.0, 41.0, 45.0, transform);
    transform
}

fn approx_identity_matrix(error: f64) -> Transform {
    cm([
        1.0 - error,
        error,
        error,
        error, //
        error,
        1.0 - error,
        error,
        error, //
        error,
        error,
        1.0 - error,
        error, //
        error,
        error,
        error,
        1.0 - error,
    ])
}

const K_ERROR_THRESHOLD: f64 = 1e-7;

/// `Point3F::Scale(x, y, z)`.
fn scale3(p: Point3F, x: f32, y: f32, z: f32) -> Point3F {
    Point3F::new(p.x() * x, p.y() * y, p.z() * z)
}

#[test]
fn x_form_test_pre_post_operations() {
    let mut m1 = Transform::affine(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
    let mut m2 = m1;
    m1.translate(10.0, 20.0);
    m2.pre_concat(&Transform::make_translation(10.0, 20.0));
    assert!(m1 == m2);
    m1.post_translate(11.0, 22.0);
    m2.post_concat(&Transform::make_translation(11.0, 22.0));
    assert!(m1 == m2);
    m1.scale(3.0, 4.0);
    m2.pre_concat(&Transform::make_scale(3.0, 4.0));
    assert!(m1 == m2);
    m1.post_scale(5.0, 6.0);
    m2.post_concat(&Transform::make_scale(5.0, 6.0));
    assert!(m1 == m2);
}

#[test]
fn x_form_test_basic_operations() {
    let m = cm([
        2.0, 3.0, 5.0, 0.0, 7.0, 11.0, 13.0, 0.0, 17.0, 19.0, 23.0, 0.0, 29.0, 31.0, 37.0, 1.0,
    ]);
    let p = Point3F::new(41.0, 43.0, 47.0);
    assert_eq!(Point3F::new(1211.0, 1520.0, 1882.0), m.map_point3d(p));
    {
        let mut n = Transform::default();
        n.scale_uniform(2.0);
        assert_eq!(Point3F::new(82.0, 86.0, 47.0), n.map_point3d(p));
        let mut mn = m;
        mn.scale_uniform(2.0);
        assert_eq!(mn.map_point3d(p), m.map_point3d(n.map_point3d(p)));
    }
    {
        let mut n = Transform::default();
        n.scale(2.0, 3.0);
        assert_eq!(Point3F::new(82.0, 129.0, 47.0), n.map_point3d(p));
        let mut mn = m;
        mn.scale(2.0, 3.0);
        assert_eq!(mn.map_point3d(p), m.map_point3d(n.map_point3d(p)));
    }
    {
        let mut n = Transform::default();
        n.scale3d(2.0, 3.0, 4.0);
        assert_eq!(Point3F::new(82.0, 129.0, 188.0), n.map_point3d(p));
        let mut mn = m;
        mn.scale3d(2.0, 3.0, 4.0);
        assert_eq!(mn.map_point3d(p), m.map_point3d(n.map_point3d(p)));
    }
    {
        let mut n = Transform::default();
        n.rotate(90.0);
        assert_float_eq(
            0.0,
            (Point3F::new(-43.0, 41.0, 47.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.rotate(90.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = Transform::default();
        n.rotate_about(10.0, 10.0, 10.0, 120.0);
        assert_float_eq(
            0.0,
            (Point3F::new(47.0, 41.0, 43.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.rotate_about(10.0, 10.0, 10.0, 120.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = Transform::default();
        n.translate(5.0, 6.0);
        assert_eq!(Point3F::new(46.0, 49.0, 47.0), n.map_point3d(p));
        let mut mn = m;
        mn.translate(5.0, 6.0);
        assert_eq!(mn.map_point3d(p), m.map_point3d(n.map_point3d(p)));
    }
    {
        let mut n = Transform::default();
        n.translate3d(5.0, 6.0, 7.0);
        assert_eq!(Point3F::new(46.0, 49.0, 54.0), n.map_point3d(p));
        let mut mn = m;
        mn.translate3d(5.0, 6.0, 7.0);
        assert_eq!(mn.map_point3d(p), m.map_point3d(n.map_point3d(p)));
    }
    {
        let mut nm = m;
        nm.post_translate(5.0, 6.0);
        assert_eq!(
            nm.map_point3d(p),
            m.map_point3d(p) + Vector3dF::new(5.0, 6.0, 0.0)
        );
    }
    {
        let mut nm = m;
        nm.post_translate3d(5.0, 6.0, 7.0);
        assert_eq!(
            nm.map_point3d(p),
            m.map_point3d(p) + Vector3dF::new(5.0, 6.0, 7.0)
        );
    }
    {
        let mut n = Transform::default();
        n.skew(45.0, -45.0);
        assert_float_eq(
            0.0,
            (Point3F::new(84.0, 2.0, 47.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.skew(45.0, -45.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = Transform::default();
        n.skew_x(45.0);
        assert_float_eq(
            0.0,
            (Point3F::new(84.0, 43.0, 47.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.skew_x(45.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = Transform::default();
        n.skew_y(45.0);
        assert_float_eq(
            0.0,
            (Point3F::new(41.0, 84.0, 47.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.skew_y(45.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = Transform::default();
        n.apply_perspective_depth(94.0);
        assert_float_eq(
            0.0,
            (Point3F::new(82.0, 86.0, 94.0) - n.map_point3d(p)).length(),
        );
        let mut mn = m;
        mn.apply_perspective_depth(94.0);
        assert_float_eq(
            0.0,
            (mn.map_point3d(p) - m.map_point3d(n.map_point3d(p))).length(),
        );
    }
    {
        let mut n = m;
        n.zoom(2.0);
        let mut expectation = p;
        expectation = scale3(expectation, 0.5, 0.5, 0.5);
        expectation = m.map_point3d(expectation);
        expectation = scale3(expectation, 2.0, 2.0, 2.0);
        assert_eq!(expectation, n.map_point3d(p));
    }
}

#[test]
fn x_form_test_equality() {
    let mut lhs = Transform::default();
    let rhs = get_test_matrix1();
    let mut interpolated = lhs;
    for i in 0..=100 {
        for row in 0..4 {
            for col in 0..4 {
                let a = lhs.rc(row, col);
                let b = rhs.rc(row, col);
                let t = i as f64 / 100.0;
                interpolated.set_rc(row, col, a + (b - a) * t);
            }
        }
        if i == 100 {
            assert!(rhs == interpolated);
        } else {
            assert!(rhs != interpolated);
        }
    }
    lhs = Transform::default();
    let mut rhs = Transform::default();
    for i in 1..100 {
        lhs.make_identity();
        rhs.make_identity();
        lhs.translate(i as f32, i as f32);
        rhs.translate(-i as f32, -i as f32);
        assert!(lhs != rhs);
        rhs.translate(2.0 * i as f32, 2.0 * i as f32);
        assert!(lhs == rhs);
    }
}

#[test]
fn x_form_test_concat_translate() {
    struct TestCase {
        x1: i32,
        y1: i32,
        tx: f32,
        ty: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 0,
            y1: 0,
            tx: 10.0,
            ty: 20.0,
            x2: 10,
            y2: 20,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: -10.0,
            ty: -20.0,
            x2: 0,
            y2: 0,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: -10.0,
            ty: -20.0,
            x2: -10,
            y2: -20,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: f32::NAN,
            ty: f32::NAN,
            x2: 10,
            y2: 20,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut translation = Transform::default();
        translation.translate(value.tx, value.ty);
        xform = translation * xform;
        let p1 = xform.map_point3d(Point3F::new(value.x1 as f32, value.y1 as f32, 0.0));
        let p2 = Point3F::new(value.x2 as f32, value.y2 as f32, 0.0);
        if !value.tx.is_nan() && !value.ty.is_nan() {
            assert!(points_are_nearly_equal(p1, p2));
        }
    }
}

#[test]
fn x_form_test_concat_scale() {
    struct TestCase {
        before: i32,
        scale: f32,
        after: i32,
    }
    let test_cases = [
        TestCase {
            before: 1,
            scale: 10.0,
            after: 10,
        },
        TestCase {
            before: 1,
            scale: 0.1,
            after: 1,
        },
        TestCase {
            before: 1,
            scale: 100.0,
            after: 100,
        },
        TestCase {
            before: 1,
            scale: -1.0,
            after: -100,
        },
        TestCase {
            before: 1,
            scale: f32::NAN,
            after: 1,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut scale = Transform::default();
        scale.scale(value.scale, value.scale);
        xform = scale * xform;
        let p1 = xform.map_point3d(Point3F::new(value.before as f32, value.before as f32, 0.0));
        let p2 = Point3F::new(value.after as f32, value.after as f32, 0.0);
        if !value.scale.is_nan() {
            assert!(points_are_nearly_equal(p1, p2));
        }
    }
}

#[test]
fn x_form_test_concat_rotate() {
    struct TestCase {
        x1: i32,
        y1: i32,
        degrees: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 90.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: -90.0,
            x2: 1,
            y2: 0,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 90.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 360.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 0.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: f32::NAN,
            x2: 1,
            y2: 0,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut rotation = Transform::default();
        rotation.rotate(value.degrees as f64);
        xform = rotation * xform;
        let p1 = xform.map_point3d(Point3F::new(value.x1 as f32, value.y1 as f32, 0.0));
        let p2 = Point3F::new(value.x2 as f32, value.y2 as f32, 0.0);
        if !value.degrees.is_nan() {
            assert_point3f_float_near(p1, p2, 0.0001);
        }
    }
}

#[test]
fn x_form_test_concat_self() {
    let mut a = cm([
        2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0,
    ]);
    let mut expected_a_times_a = cm([
        132.0, 146.0, 160.0, 174.0, 260.0, 290.0, 320.0, 350.0, 388.0, 434.0, 480.0, 526.0, 516.0,
        578.0, 640.0, 702.0,
    ]);
    let copy = a;
    a.pre_concat(&copy);
    assert_eq!(expected_a_times_a, a);
    a = Transform::affine(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
    expected_a_times_a = Transform::affine(16.0, 21.0, 28.0, 37.0, 46.0, 60.0);
    let copy = a;
    a.pre_concat(&copy);
    assert!(a.is_2d_transform());
    assert_eq!(expected_a_times_a, a);
}

#[test]
fn x_form_test_translate() {
    struct TestCase {
        x1: i32,
        y1: i32,
        tx: f32,
        ty: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 0,
            y1: 0,
            tx: 10.0,
            ty: 20.0,
            x2: 10,
            y2: 20,
        },
        TestCase {
            x1: 10,
            y1: 20,
            tx: 10.0,
            ty: 20.0,
            x2: 20,
            y2: 40,
        },
        TestCase {
            x1: 10,
            y1: 20,
            tx: 0.0,
            ty: 0.0,
            x2: 10,
            y2: 20,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: f32::NAN,
            ty: f32::NAN,
            x2: 0,
            y2: 0,
        },
    ];
    for value in &test_cases {
        for k in 0..3 {
            let mut xform = Transform::default();
            let (mut p1, p2) = match k {
                0 => {
                    xform.translate(value.tx, 0.0);
                    (
                        Point3F::new(value.x1 as f32, 0.0, 0.0),
                        Point3F::new(value.x2 as f32, 0.0, 0.0),
                    )
                }
                1 => {
                    xform.translate(0.0, value.ty);
                    (
                        Point3F::new(0.0, value.y1 as f32, 0.0),
                        Point3F::new(0.0, value.y2 as f32, 0.0),
                    )
                }
                _ => {
                    xform.translate(value.tx, value.ty);
                    (
                        Point3F::new(value.x1 as f32, value.y1 as f32, 0.0),
                        Point3F::new(value.x2 as f32, value.y2 as f32, 0.0),
                    )
                }
            };
            let p0 = p1;
            p1 = xform.map_point3d(p1);
            if !value.tx.is_nan() && !value.ty.is_nan() {
                assert!(points_are_nearly_equal(p1, p2));
                let transformed_p1 = xform.inverse_map_point3d(p1);
                assert!(transformed_p1.is_some());
                assert!(points_are_nearly_equal(
                    transformed_p1.unwrap_or_default(),
                    p0
                ));
            }
        }
    }
}

#[test]
fn x_form_test_scale() {
    struct TestCase {
        before: i32,
        s: f32,
        after: i32,
    }
    let test_cases = [
        TestCase {
            before: 1,
            s: 10.0,
            after: 10,
        },
        TestCase {
            before: 1,
            s: 1.0,
            after: 1,
        },
        TestCase {
            before: 1,
            s: 0.0,
            after: 0,
        },
        TestCase {
            before: 0,
            s: 10.0,
            after: 0,
        },
        TestCase {
            before: 1,
            s: f32::NAN,
            after: 0,
        },
    ];
    for value in &test_cases {
        for k in 0..3 {
            let mut xform = Transform::default();
            let (mut p1, p2) = match k {
                0 => {
                    xform.scale(value.s, 1.0);
                    (
                        Point3F::new(value.before as f32, 0.0, 0.0),
                        Point3F::new(value.after as f32, 0.0, 0.0),
                    )
                }
                1 => {
                    xform.scale(1.0, value.s);
                    (
                        Point3F::new(0.0, value.before as f32, 0.0),
                        Point3F::new(0.0, value.after as f32, 0.0),
                    )
                }
                _ => {
                    xform.scale(value.s, value.s);
                    (
                        Point3F::new(value.before as f32, value.before as f32, 0.0),
                        Point3F::new(value.after as f32, value.after as f32, 0.0),
                    )
                }
            };
            let p0 = p1;
            p1 = xform.map_point3d(p1);
            if !value.s.is_nan() {
                assert!(points_are_nearly_equal(p1, p2));
                if value.s != 0.0 {
                    let transformed_p1 = xform.inverse_map_point3d(p1);
                    assert!(transformed_p1.is_some());
                    assert!(points_are_nearly_equal(
                        transformed_p1.unwrap_or_default(),
                        p0
                    ));
                }
            }
        }
    }
}

#[test]
fn x_form_test_set_rotate() {
    struct SetRotateCase {
        x: i32,
        y: i32,
        degree: f32,
        xprime: i32,
        yprime: i32,
    }
    let set_rotate_cases = [
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 90.0,
            xprime: 0,
            yprime: 100,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: 90.0,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 100,
            degree: 90.0,
            xprime: -100,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 1,
            degree: -90.0,
            xprime: 1,
            yprime: 0,
        },
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 0.0,
            xprime: 100,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: 0.0,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: f32::NAN,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 360.0,
            xprime: 100,
            yprime: 0,
        },
    ];
    for value in &set_rotate_cases {
        let mut p1 = Point3F::new(value.x as f32, value.y as f32, 0.0);
        let p2 = Point3F::new(value.xprime as f32, value.yprime as f32, 0.0);
        let p0 = p1;
        let mut xform = Transform::default();
        xform.rotate(value.degree as f64);
        if !value.degree.is_nan() {
            p1 = xform.map_point3d(p1);
            assert!(points_are_nearly_equal(p1, p2));
            let transformed_p1 = xform.inverse_map_point3d(p1);
            assert!(transformed_p1.is_some());
            assert!(points_are_nearly_equal(
                transformed_p1.unwrap_or_default(),
                p0
            ));
        }
    }
}

#[test]
fn x_form_test_concat_translate2d() {
    struct TestCase {
        x1: i32,
        y1: i32,
        tx: f32,
        ty: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 0,
            y1: 0,
            tx: 10.0,
            ty: 20.0,
            x2: 10,
            y2: 20,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: -10.0,
            ty: -20.0,
            x2: 0,
            y2: 0,
        },
        TestCase {
            x1: 0,
            y1: 0,
            tx: -10.0,
            ty: -20.0,
            x2: -10,
            y2: -20,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut translation = Transform::default();
        translation.translate(value.tx, value.ty);
        xform = translation * xform;
        let p1 = xform.map_point_int(Point::new(value.x1, value.y1));
        let p2 = Point::new(value.x2, value.y2);
        if !value.tx.is_nan() && !value.ty.is_nan() {
            assert_eq!(p1.x(), p2.x());
            assert_eq!(p1.y(), p2.y());
        }
    }
}

#[test]
fn x_form_test_concat_scale2d() {
    struct TestCase {
        before: i32,
        scale: f32,
        after: i32,
    }
    let test_cases = [
        TestCase {
            before: 1,
            scale: 10.0,
            after: 10,
        },
        TestCase {
            before: 1,
            scale: 0.1,
            after: 1,
        },
        TestCase {
            before: 1,
            scale: 100.0,
            after: 100,
        },
        TestCase {
            before: 1,
            scale: -1.0,
            after: -100,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut scale = Transform::default();
        scale.scale(value.scale, value.scale);
        xform = scale * xform;
        let p1 = xform.map_point_int(Point::new(value.before, value.before));
        let p2 = Point::new(value.after, value.after);
        if !value.scale.is_nan() {
            assert_eq!(p1.x(), p2.x());
            assert_eq!(p1.y(), p2.y());
        }
    }
}

#[test]
fn x_form_test_concat_rotate2d() {
    struct TestCase {
        x1: i32,
        y1: i32,
        degrees: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 90.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: -90.0,
            x2: 1,
            y2: 0,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 90.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 360.0,
            x2: 0,
            y2: 1,
        },
        TestCase {
            x1: 1,
            y1: 0,
            degrees: 0.0,
            x2: 0,
            y2: 1,
        },
    ];
    let mut xform = Transform::default();
    for value in &test_cases {
        let mut rotation = Transform::default();
        rotation.rotate(value.degrees as f64);
        xform = rotation * xform;
        let p1 = xform.map_point_int(Point::new(value.x1, value.y1));
        let p2 = Point::new(value.x2, value.y2);
        if !value.degrees.is_nan() {
            assert_eq!(p1.x(), p2.x());
            assert_eq!(p1.y(), p2.y());
        }
    }
}

#[test]
fn x_form_test_set_translate2d() {
    struct TestCase {
        x1: i32,
        y1: i32,
        tx: f32,
        ty: f32,
        x2: i32,
        y2: i32,
    }
    let test_cases = [
        TestCase {
            x1: 0,
            y1: 0,
            tx: 10.0,
            ty: 20.0,
            x2: 10,
            y2: 20,
        },
        TestCase {
            x1: 10,
            y1: 20,
            tx: 10.0,
            ty: 20.0,
            x2: 20,
            y2: 40,
        },
        TestCase {
            x1: 10,
            y1: 20,
            tx: 0.0,
            ty: 0.0,
            x2: 10,
            y2: 20,
        },
    ];
    for value in &test_cases {
        for j in -1..2 {
            for k in 0..3 {
                let epsilon = 0.0001_f32;
                let mut xform = Transform::default();
                let (p1, p2) = match k {
                    0 => {
                        xform.translate(value.tx + j as f32 * epsilon, 0.0);
                        (Point::new(value.x1, 0), Point::new(value.x2, 0))
                    }
                    1 => {
                        xform.translate(0.0, value.ty + j as f32 * epsilon);
                        (Point::new(0, value.y1), Point::new(0, value.y2))
                    }
                    _ => {
                        xform.translate(
                            value.tx + j as f32 * epsilon,
                            value.ty + j as f32 * epsilon,
                        );
                        (
                            Point::new(value.x1, value.y1),
                            Point::new(value.x2, value.y2),
                        )
                    }
                };
                let p0 = p1;
                let p1 = xform.map_point_int(p1);
                if !value.tx.is_nan() && !value.ty.is_nan() {
                    assert_eq!(p1.x(), p2.x());
                    assert_eq!(p1.y(), p2.y());
                    let transformed_p1 = xform.inverse_map_point_int(p1);
                    assert!(transformed_p1.is_some());
                    let transformed_p1 = transformed_p1.unwrap_or_default();
                    assert_eq!(transformed_p1.x(), p0.x());
                    assert_eq!(transformed_p1.y(), p0.y());
                }
            }
        }
    }
}

#[test]
fn x_form_test_set_scale2d() {
    struct TestCase {
        before: i32,
        s: f32,
        after: i32,
    }
    let test_cases = [
        TestCase {
            before: 1,
            s: 10.0,
            after: 10,
        },
        TestCase {
            before: 1,
            s: 1.0,
            after: 1,
        },
        TestCase {
            before: 1,
            s: 0.0,
            after: 0,
        },
        TestCase {
            before: 0,
            s: 10.0,
            after: 0,
        },
    ];
    for value in &test_cases {
        for j in -1..2 {
            for k in 0..3 {
                let epsilon = 0.0001_f32;
                let mut xform = Transform::default();
                let (p1, p2) = match k {
                    0 => {
                        xform.scale(value.s + j as f32 * epsilon, 1.0);
                        (Point::new(value.before, 0), Point::new(value.after, 0))
                    }
                    1 => {
                        xform.scale(1.0, value.s + j as f32 * epsilon);
                        (Point::new(0, value.before), Point::new(0, value.after))
                    }
                    _ => {
                        xform.scale(value.s + j as f32 * epsilon, value.s + j as f32 * epsilon);
                        (
                            Point::new(value.before, value.before),
                            Point::new(value.after, value.after),
                        )
                    }
                };
                let p0 = p1;
                let p1 = xform.map_point_int(p1);
                if !value.s.is_nan() {
                    assert_eq!(p1.x(), p2.x());
                    assert_eq!(p1.y(), p2.y());
                    if value.s != 0.0 {
                        let transformed_p1 = xform.inverse_map_point_int(p1);
                        assert!(transformed_p1.is_some());
                        let transformed_p1 = transformed_p1.unwrap_or_default();
                        assert_eq!(transformed_p1.x(), p0.x());
                        assert_eq!(transformed_p1.y(), p0.y());
                    }
                }
            }
        }
    }
}

#[test]
fn x_form_test_set_rotate2d() {
    struct SetRotateCase {
        x: i32,
        y: i32,
        degree: f32,
        xprime: i32,
        yprime: i32,
    }
    let set_rotate_cases = [
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 90.0,
            xprime: 0,
            yprime: 100,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: 90.0,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 100,
            degree: 90.0,
            xprime: -100,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 1,
            degree: -90.0,
            xprime: 1,
            yprime: 0,
        },
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 0.0,
            xprime: 100,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: 0.0,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 0,
            y: 0,
            degree: f32::NAN,
            xprime: 0,
            yprime: 0,
        },
        SetRotateCase {
            x: 100,
            y: 0,
            degree: 360.0,
            xprime: 100,
            yprime: 0,
        },
    ];
    for value in &set_rotate_cases {
        for j in (-1..=1).rev() {
            let epsilon = 0.1_f32;
            let mut pt = Point::new(value.x, value.y);
            let mut xform = Transform::default();
            xform.rotate((value.degree + j as f32 * epsilon) as f64);
            if !value.degree.is_nan() {
                pt = xform.map_point_int(pt);
                assert_eq!(value.xprime, pt.x());
                assert_eq!(value.yprime, pt.y());
                let transformed_pt = xform.inverse_map_point_int(pt);
                assert!(transformed_pt.is_some());
                let transformed_pt = transformed_pt.unwrap_or_default();
                assert_eq!(transformed_pt.x(), value.x);
                assert_eq!(transformed_pt.y(), value.y);
            }
        }
    }
}

#[test]
fn x_form_test_map_point_with_extreme_perspective() {
    let point = Point3F::new(1.0, 1.0, 1.0);
    let mut perspective = Transform::default();
    perspective.apply_perspective_depth(1.0);
    let mut transformed = perspective.map_point3d(point);
    assert_eq!(point.to_string_cc(), transformed.to_string_cc());
    perspective.make_identity();
    perspective.apply_perspective_depth(1.1);
    transformed = perspective.map_point3d(point);
    assert_float_eq(11.0, transformed.x());
    assert_float_eq(11.0, transformed.y());
    assert_float_eq(11.0, transformed.z());
}

#[test]
fn x_form_test_blend_translate() {
    let from = Transform::default();
    for i in -5..15 {
        let mut to = Transform::default();
        to.translate3d(1.0, 1.0, 1.0);
        let t = i as f64 / 9.0;
        assert!(to.blend(&from, t));
        assert_float_eq(t, to.rc(0, 3));
        assert_float_eq(t, to.rc(1, 3));
        assert_float_eq(t, to.rc(2, 3));
    }
}

#[test]
fn x_form_test_blend_rotate() {
    let axes = [
        Vector3dF::new(1.0, 0.0, 0.0),
        Vector3dF::new(0.0, 1.0, 0.0),
        Vector3dF::new(0.0, 0.0, 1.0),
        Vector3dF::new(1.0, 1.0, 1.0),
    ];
    let from = Transform::default();
    for axis in &axes {
        for i in -5..15 {
            let mut to = Transform::default();
            to.rotate_about_vector(axis, 90.0);
            let t = i as f64 / 9.0;
            assert!(to.blend(&from, t));
            let mut expected = Transform::default();
            expected.rotate_about_vector(axis, 90.0 * t);
            assert!(matrices_are_nearly_equal(&expected, &to));
        }
    }
}

#[test]
fn x_form_test_can_blend180_degree_rotation() {
    let axes = [
        Vector3dF::new(1.0, 0.0, 0.0),
        Vector3dF::new(0.0, 1.0, 0.0),
        Vector3dF::new(0.0, 0.0, 1.0),
        Vector3dF::new(1.0, 1.0, 1.0),
    ];
    let from = Transform::default();
    for axis in &axes {
        for i in -5..15 {
            let mut to = Transform::default();
            to.rotate_about_vector(axis, 180.0);
            let t = i as f64 / 9.0;
            assert!(to.blend(&from, t));
            let mut expected1 = Transform::default();
            expected1.rotate_about_vector(axis, 180.0 * t);
            let mut expected2 = Transform::default();
            expected2.rotate_about_vector(axis, -180.0 * t);
            assert!(
                matrices_are_nearly_equal(&expected1, &to)
                    || matrices_are_nearly_equal(&expected2, &to),
                "to: {}expected1: {}expected2: {}axis: {:?}, i: {}",
                to.to_string_cc(),
                expected1.to_string_cc(),
                expected2.to_string_cc(),
                axis,
                i
            );
        }
    }
}

#[test]
fn x_form_test_blend_scale() {
    let from = Transform::default();
    for i in -5..15 {
        let mut to = Transform::default();
        to.scale3d(5.0, 4.0, 3.0);
        let s1 = i as f64 / 9.0;
        let s2 = 1.0 - s1;
        assert!(to.blend(&from, s1));
        assert_float_eq(5.0 * s1 + s2, to.rc(0, 0));
        assert_float_eq(4.0 * s1 + s2, to.rc(1, 1));
        assert_float_eq(3.0 * s1 + s2, to.rc(2, 2));
    }
}

#[test]
fn x_form_test_blend_skew() {
    let from = Transform::default();
    for i in 0..2 {
        let mut to = Transform::default();
        to.skew(10.0, 5.0);
        let t = i as f64;
        let mut expected = Transform::default();
        expected.skew(t * 10.0, t * 5.0);
        assert!(to.blend(&from, t));
        assert!(
            matrices_are_nearly_equal(&expected, &to),
            "{}\n{}",
            expected.to_string_cc(),
            to.to_string_cc()
        );
    }
}

#[test]
fn x_form_test_extrapolate_skew() {
    let from = Transform::default();
    for i in -1..2 {
        let mut to = Transform::default();
        to.skew(20.0, 0.0);
        let t = i as f64;
        let mut expected = Transform::default();
        expected.skew(t * 20.0, t * 0.0);
        assert!(to.blend(&from, t));
        assert!(matrices_are_nearly_equal(&expected, &to));
    }
}

#[test]
fn x_form_test_blend_perspective() {
    let mut from = Transform::default();
    from.apply_perspective_depth(200.0);
    for i in -1..3 {
        let mut to = Transform::default();
        to.apply_perspective_depth(800.0);
        let t = i as f64;
        let depth = 1.0 / ((1.0 / 200.0) * (1.0 - t) + (1.0 / 800.0) * t);
        let mut expected = Transform::default();
        expected.apply_perspective_depth(depth);
        assert!(to.blend(&from, t));
        assert!(matrices_are_nearly_equal(&expected, &to));
    }
}

#[test]
fn x_form_test_blend_identity() {
    let from = Transform::default();
    let mut to = Transform::default();
    assert!(to.blend(&from, 0.5));
    assert_eq!(to, from);
}

#[test]
fn x_form_test_cannot_blend_singular_matrix() {
    let from = Transform::default();
    let mut to = Transform::default();
    to.set_rc(1, 1, 0.0);
    let original_to = to;
    assert!(!to.blend(&from, 0.25));
    assert_eq!(original_to, to);
    assert!(!to.blend(&from, 0.75));
    assert_eq!(original_to, to);
}

#[test]
fn x_form_test_verify_blend_for_translation() {
    let mut from = Transform::default();
    from.translate3d(100.0, 200.0, 100.0);
    let mut to = Transform::default();
    to.translate3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    to = Transform::default();
    to.translate3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.25);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 125.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 175.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 150.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.translate3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.5);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 150.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 150.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 200.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.translate3d(200.0, 100.0, 300.0);
    to.blend(&from, 1.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 200.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 100.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 300.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_verify_blend_for_scale() {
    let mut from = Transform::default();
    from.scale3d(100.0, 200.0, 100.0);
    let mut to = Transform::default();
    to.scale3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    to = Transform::default();
    to.scale3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.25);
    expect_row_eq!(0, 125.0, 0.0, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 175.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 150.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.scale3d(200.0, 100.0, 300.0);
    to.blend(&from, 0.5);
    expect_row_eq!(0, 150.0, 0.0, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 150.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 200.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.scale3d(200.0, 100.0, 300.0);
    to.blend(&from, 1.0);
    expect_row_eq!(0, 200.0, 0.0, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 100.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 300.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_verify_blend_for_skew() {
    let mut from = Transform::default();
    from.skew(0.0, 0.0);
    let mut to = Transform::default();
    to.skew(45.0, 0.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    to = Transform::default();
    to.skew(45.0, 0.0);
    to.blend(&from, 0.5);
    expect_row_eq!(0, 1.0, 0.5, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.skew(45.0, 0.0);
    to.blend(&from, 0.25);
    expect_row_eq!(0, 1.0, 0.25, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.skew(45.0, 0.0);
    to.blend(&from, 1.0);
    expect_row_eq!(0, 1.0, 1.0, 0.0, 0.0, to);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    from = Transform::default();
    from.skew(0.0, 0.0);
    to = Transform::default();
    to.skew(0.0, 45.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    to = Transform::default();
    to.skew(0.0, 45.0);
    to.blend(&from, 0.25);
    assert!(1.0 < to.rc(0, 0));
    assert!(1.5 > to.rc(0, 0));
    assert!(0.0 < to.rc(0, 1));
    assert!(0.5 > to.rc(0, 1));
    assert_float_eq(0.0, to.rc(0, 2));
    assert_float_eq(0.0, to.rc(0, 3));
    assert!(0.0 < to.rc(1, 0));
    assert!(0.5 > to.rc(1, 0));
    assert!(0.0 < to.rc(1, 1));
    assert!(1.0 > to.rc(1, 1));
    assert_float_eq(0.0, to.rc(1, 2));
    assert_float_eq(0.0, to.rc(1, 3));
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.skew(0.0, 45.0);
    to.blend(&from, 0.5);
    assert!(1.0 < to.rc(0, 0));
    assert!(1.5 > to.rc(0, 0));
    assert!(0.0 < to.rc(0, 1));
    assert!(0.5 > to.rc(0, 1));
    assert_float_eq(0.0, to.rc(0, 2));
    assert_float_eq(0.0, to.rc(0, 3));
    assert!(0.0 < to.rc(1, 0));
    assert!(1.0 > to.rc(1, 0));
    assert!(0.0 < to.rc(1, 1));
    assert!(1.0 > to.rc(1, 1));
    assert_float_eq(0.0, to.rc(1, 2));
    assert_float_eq(0.0, to.rc(1, 3));
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.skew(0.0, 45.0);
    to.blend(&from, 1.0);
    expect_row_near!(0, 1.0, 0.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_near!(1, 1.0, 1.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_blend_for_rotation_about_x() {
    let mut from = Transform::default();
    from.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 0.0);
    let mut to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 90.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    let mut expected_rotation_angle = 22.5_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 90.0);
    to.blend(&from, 0.25);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, to);
    expect_row_near!(
        1,
        0.0,
        expected_rotation_angle.cos(),
        -expected_rotation_angle.sin(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        2,
        0.0,
        expected_rotation_angle.sin(),
        expected_rotation_angle.cos(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    expected_rotation_angle = 45.0_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 90.0);
    to.blend(&from, 0.5);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, to);
    expect_row_near!(
        1,
        0.0,
        expected_rotation_angle.cos(),
        -expected_rotation_angle.sin(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        2,
        0.0,
        expected_rotation_angle.sin(),
        expected_rotation_angle.cos(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 90.0);
    to.blend(&from, 1.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, to);
    expect_row_near!(1, 0.0, 0.0, -1.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_near!(2, 0.0, 1.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_blend_for_rotation_about_y() {
    let mut from = Transform::default();
    from.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 0.0);
    let mut to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 90.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    let mut expected_rotation_angle = 22.5_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 90.0);
    to.blend(&from, 0.25);
    expect_row_near!(
        0,
        expected_rotation_angle.cos(),
        0.0,
        expected_rotation_angle.sin(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_near!(
        2,
        -expected_rotation_angle.sin(),
        0.0,
        expected_rotation_angle.cos(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    expected_rotation_angle = 45.0_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 90.0);
    to.blend(&from, 0.5);
    expect_row_near!(
        0,
        expected_rotation_angle.cos(),
        0.0,
        expected_rotation_angle.sin(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_near!(
        2,
        -expected_rotation_angle.sin(),
        0.0,
        expected_rotation_angle.cos(),
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 90.0);
    to.blend(&from, 1.0);
    expect_row_near!(0, 0.0, 0.0, 1.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, to);
    expect_row_near!(2, -1.0, 0.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_blend_for_rotation_about_z() {
    let mut from = Transform::default();
    from.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 0.0);
    let mut to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 90.0);
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    let mut expected_rotation_angle = 22.5_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 90.0);
    to.blend(&from, 0.25);
    expect_row_near!(
        0,
        expected_rotation_angle.cos(),
        -expected_rotation_angle.sin(),
        0.0,
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        1,
        expected_rotation_angle.sin(),
        expected_rotation_angle.cos(),
        0.0,
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    expected_rotation_angle = 45.0_f64.to_radians();
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 90.0);
    to.blend(&from, 0.5);
    expect_row_near!(
        0,
        expected_rotation_angle.cos(),
        -expected_rotation_angle.sin(),
        0.0,
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        1,
        expected_rotation_angle.sin(),
        expected_rotation_angle.cos(),
        0.0,
        0.0,
        to,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
    to = Transform::default();
    to.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 90.0);
    to.blend(&from, 1.0);
    expect_row_near!(0, 0.0, -1.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_near!(1, 1.0, 0.0, 0.0, 0.0, to, K_ERROR_THRESHOLD);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, to);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, to);
}

#[test]
fn x_form_test_composite_blend() {
    let from = Transform::default();
    let mut expected_end_of_animation = Transform::default();
    expected_end_of_animation.apply_perspective_depth(1.0);
    expected_end_of_animation.translate3d(10.0, 20.0, 30.0);
    expected_end_of_animation.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 25.0);
    expected_end_of_animation.skew(0.0, 45.0);
    expected_end_of_animation.scale3d(6.0, 7.0, 8.0);
    let mut to = expected_end_of_animation;
    to.blend(&from, 0.0);
    assert_eq!(from, to);
    to = expected_end_of_animation;
    to.blend(&from, 0.99999);
    let mut normalized_expected_end_of_animation = expected_end_of_animation;
    let mut normalization_matrix = Transform::default();
    let inv_w = 1.0 / expected_end_of_animation.rc(3, 3);
    normalization_matrix.set_rc(0, 0, inv_w);
    normalization_matrix.set_rc(1, 1, inv_w);
    normalization_matrix.set_rc(2, 2, inv_w);
    normalization_matrix.set_rc(3, 3, inv_w);
    normalized_expected_end_of_animation.pre_concat(&normalization_matrix);
    assert!(matrices_are_nearly_equal(
        &normalized_expected_end_of_animation,
        &to
    ));
}

#[test]
fn x_form_test_blend2d_x_flip() {
    let from = Transform::affine(1.0, 0.0, 0.0, 1.0, 100.0, 150.0);
    let to = Transform::affine(-1.0, 0.0, 0.0, 1.0, 400.0, 150.0);
    assert!(from.is_2d_transform());
    assert!(to.is_2d_transform());
    let mut result = to;
    assert!(result.blend(&from, 0.5));
    let expected = Transform::affine(0.0, 0.0, 0.0, 1.0, 250.0, 150.0);
    assert_transform_float_equal(&expected, &result);
}

#[test]
fn x_form_test_blend2d_rotation_direction() {
    let from = Transform::affine(-0.5, 0.86602575498, -0.86602575498, -0.5, 0.0, 0.0);
    let to = Transform::affine(-0.5, -0.86602575498, 0.86602575498, -0.5, 0.0, 0.0);
    let mut result = to;
    assert!(result.blend(&from, 0.5));
    let expected = Transform::affine(-1.0, 0.0, 0.0, -1.0, 0.0, 0.0);
    assert_transform_float_equal(&expected, &result);
    result = from;
    assert!(result.blend(&to, 0.5));
    assert_transform_float_equal(&expected, &result);
}

fn get_rotation_decomp(x: f64, y: f64, z: f64, w: f64) -> DecomposedTransform {
    DecomposedTransform {
        quaternion: Quaternion::new(x, y, z, w),
        ..Default::default()
    }
}

#[test]
fn x_form_test_quaternion_from_rotation_matrix() {
    let sin30 = 0.5;
    let cos30 = 30.0_f64.to_radians().cos();
    let mut m = Transform::default();
    m.rotate_about(1.0, 0.0, 0.0, 60.0);
    let mut decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(sin30, 0.0, 0.0, cos30),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(0.0, 1.0, 0.0, 60.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, sin30, 0.0, cos30),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(0.0, 0.0, 1.0, 60.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, 0.0, sin30, cos30),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(1.0, 1.0, 0.0, 60.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(
            sin30 / std::f64::consts::SQRT_2,
            sin30 / std::f64::consts::SQRT_2,
            0.0,
            cos30,
        ),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(1.0, 0.0, 0.0, 180.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(1.0, 0.0, 0.0, 0.0),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(0.0, 1.0, 0.0, 180.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, 1.0, 0.0, 0.0),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(0.0, 0.0, 1.0, 180.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, 0.0, 1.0, 0.0),
        1e-6,
    );
    m.make_identity();
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, 0.0, 0.0, 1.0),
        1e-6,
    );
    m.make_identity();
    m.rotate_about(0.0, 0.0, 1.0, 360.0);
    decomp = m.decompose();
    assert!(decomp.is_some());
    assert_quaternion_float_near(
        &decomp.unwrap_or_default().quaternion,
        &Quaternion::new(0.0, 0.0, 0.0, 1.0),
        1e-6,
    );
}

#[test]
fn x_form_test_quaternion_to_rotation_matrix_test() {
    let sin30 = 0.5;
    let cos30 = 30.0_f64.to_radians().cos();
    let mut rotate_x_60deg = Transform::default();
    rotate_x_60deg.rotate_about_x_axis(60.0);
    assert_transform_float_equal(
        &rotate_x_60deg,
        &Transform::compose(&get_rotation_decomp(sin30, 0.0, 0.0, cos30)),
    );
    let mut rotate_y_60deg = Transform::default();
    rotate_y_60deg.rotate_about_y_axis(60.0);
    assert_transform_float_equal(
        &rotate_y_60deg,
        &Transform::compose(&get_rotation_decomp(0.0, sin30, 0.0, cos30)),
    );
    let mut rotate_z_60deg = Transform::default();
    rotate_z_60deg.rotate_about_z_axis(60.0);
    assert_transform_float_equal(
        &rotate_z_60deg,
        &Transform::compose(&get_rotation_decomp(0.0, 0.0, sin30, cos30)),
    );
    let mut rotate_xy_60deg = Transform::default();
    rotate_xy_60deg.rotate_about(1.0, 1.0, 0.0, 60.0);
    assert_transform_float_equal(
        &rotate_xy_60deg,
        &Transform::compose(&get_rotation_decomp(
            sin30 / std::f64::consts::SQRT_2,
            sin30 / std::f64::consts::SQRT_2,
            0.0,
            cos30,
        )),
    );
    let rotate_z_180deg = Transform::affine(-1.0, 0.0, 0.0, -1.0, 0.0, 0.0);
    assert_transform_float_equal(
        &rotate_z_180deg,
        &Transform::compose(&get_rotation_decomp(0.0, 0.0, 1.0, 0.0)),
    );
}

#[test]
fn x_form_test_quaternion_interpolation() {
    let from_matrix0 = Transform::default();
    let mut to_matrix = Transform::default();
    to_matrix.rotate_about(0.0, 0.0, 1.0, 120.0);
    to_matrix.blend(&from_matrix0, 0.5);
    let mut rotate_z_60 = Transform::default();
    rotate_z_60.rotate(60.0);
    assert_transform_float_equal(&rotate_z_60, &to_matrix);
    let mut from_matrix = Transform::default();
    from_matrix.make_identity();
    from_matrix.rotate_about(0.0, 0.0, 1.0, 120.0);
    to_matrix.make_identity();
    assert!(to_matrix.blend(&from_matrix, 0.5));
    assert_transform_float_equal(&rotate_z_60, &to_matrix);
    from_matrix.make_identity();
    from_matrix.rotate_about(1.0, 1.0, 0.0, 45.0);
    to_matrix.make_identity();
    from_matrix.rotate_about(1.0, 1.0, 0.0, 135.0);
    assert!(to_matrix.blend(&from_matrix, 0.5));
    let mut rotate_xy_90 = Transform::default();
    rotate_xy_90.rotate_about(1.0, 1.0, 0.0, 90.0);
    assert_transform_float_near(&rotate_xy_90, &to_matrix, 1e-15);
    from_matrix.make_identity();
    from_matrix.rotate_about(1.0, 0.0, 0.0, 90.0);
    to_matrix.make_identity();
    to_matrix.rotate_about(0.0, 0.0, 1.0, 90.0);
    assert!(to_matrix.blend(&from_matrix, 0.5));
    let mut expected = Transform::default();
    expected.rotate_about(
        1.0 / std::f64::consts::SQRT_2,
        0.0,
        1.0 / std::f64::consts::SQRT_2,
        70.528778372,
    );
    assert_transform_float_equal(&expected, &to_matrix);
}

#[test]
fn x_form_test_compose_identity() {
    let decomp = DecomposedTransform::default();
    for i in 0..3 {
        assert_eq!(0.0, decomp.translate[i]);
        assert_eq!(1.0, decomp.scale[i]);
        assert_eq!(0.0, decomp.skew[i]);
        assert_eq!(0.0, decomp.perspective[i]);
    }
    assert_eq!(1.0, decomp.perspective[3]);
    assert_eq!(0.0, decomp.quaternion.x());
    assert_eq!(0.0, decomp.quaternion.y());
    assert_eq!(0.0, decomp.quaternion.z());
    assert_eq!(1.0, decomp.quaternion.w());
    assert!(Transform::compose(&decomp).is_identity());
}

#[test]
fn x_form_test_decompose_translate_rotate_scale() {
    for degrees in 0..180 {
        let mut transform = Transform::default();
        transform.translate((degrees * 2) as f32, (-degrees * 3) as f32);
        transform.rotate(degrees as f64);
        transform.scale((degrees + 1) as f32, (2 * degrees + 1) as f32);
        let decomp = transform.decompose();
        assert!(decomp.is_some());
        let decomp = decomp.unwrap_or_default();
        assert_float_eq((degrees * 2) as f64, decomp.translate[0]);
        assert_float_eq((-degrees * 3) as f64, decomp.translate[1]);
        let mut rotation = (decomp.quaternion.w().acos() * 2.0).to_degrees();
        while rotation < 0.0 {
            rotation += 360.0;
        }
        while rotation > 360.0 {
            rotation -= 360.0;
        }
        let epsilon = 0.00015;
        assert_near(degrees as f64, rotation, epsilon);
        assert_near((degrees + 1) as f64, decomp.scale[0], epsilon);
        assert_near((2 * degrees + 1) as f64, decomp.scale[1], epsilon);
    }
}

#[test]
fn x_form_test_decompose_scale_transform() {
    let mut scale = 0.001_f32;
    while scale < 2.0 {
        let transform = Transform::make_scale_uniform(scale);
        let decomp = transform.decompose();
        assert!(decomp.is_some());
        let compose_transform = Transform::compose(&decomp.unwrap_or_default());
        assert!(compose_transform.preserves_2d_axis_alignment());
        assert_eq!(transform, compose_transform);
        scale += 0.001;
    }
}

fn decomp_of(
    translate: [f64; 3],
    scale: [f64; 3],
    skew: [f64; 3],
    perspective: [f64; 4],
    quaternion: [f64; 4],
) -> DecomposedTransform {
    DecomposedTransform {
        translate,
        scale,
        skew,
        perspective,
        quaternion: Quaternion::new(quaternion[0], quaternion[1], quaternion[2], quaternion[3]),
    }
}

#[test]
fn x_form_test_decompose2d() {
    let decomp_flip_x = Transform::make_scale(-2.0, 2.0)
        .decompose()
        .unwrap_or_default();
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [0.0, 0.0, 0.0],
            [-2.0, 2.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ),
        &decomp_flip_x,
    );
    let decomp_flip_y = Transform::make_scale(2.0, -2.0)
        .decompose()
        .unwrap_or_default();
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [0.0, 0.0, 0.0],
            [2.0, -2.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ),
        &decomp_flip_y,
    );
    let decomp_rotate_180 = Transform::make_180deg_rotation()
        .decompose()
        .unwrap_or_default();
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
        ),
        &decomp_rotate_180,
    );
    let decomp_rotate_90 = Transform::make_90deg_rotation()
        .decompose()
        .unwrap_or_default();
    let half_sqrt2 = 1.0 / std::f64::consts::SQRT_2;
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, half_sqrt2, half_sqrt2],
        ),
        &decomp_rotate_90,
    );
    let translate_rotate_90 =
        Transform::make_translation(-1.0, 1.0) * Transform::make_90deg_rotation();
    let decomp_translate_rotate_90 = translate_rotate_90.decompose().unwrap_or_default();
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [-1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, half_sqrt2, half_sqrt2],
        ),
        &decomp_translate_rotate_90,
    );
    let decomp_skew_rotate = Transform::affine(1.0, 1.0, 1.0, 0.0, 0.0, 0.0)
        .decompose()
        .unwrap_or_default();
    assert_decomposed_transform_float_equal(
        &decomp_of(
            [0.0, 0.0, 0.0],
            [std::f64::consts::SQRT_2, -half_sqrt2, 1.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [
                0.0,
                0.0,
                (std::f64::consts::PI / 8.0).sin(),
                (std::f64::consts::PI / 8.0).cos(),
            ],
        ),
        &decomp_skew_rotate,
    );
}

fn compute_decomp_recomp_error(transform: &Transform) -> f64 {
    let decomp = transform.decompose().unwrap_or_default();
    let composed = Transform::compose(&decomp);
    let mut expected = [0.0_f32; 16];
    let mut actual = [0.0_f32; 16];
    transform.get_col_major_f(&mut expected);
    composed.get_col_major_f(&mut actual);
    let mut sse = 0.0;
    for i in 0..16 {
        let diff = (expected[i] - actual[i]) as f64;
        sse += diff * diff;
    }
    sse
}

#[test]
fn x_form_test_decompose_and_compose() {
    assert_near(
        0.0,
        compute_decomp_recomp_error(&Transform::make_90deg_rotation()),
        1e-20,
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&Transform::make_180deg_rotation())
    );
    assert_near(
        0.0,
        compute_decomp_recomp_error(&rm([
            0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ])),
        1e-20,
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&Transform::affine(1.0, 1.0, 1.0, 0.0, 0.0, 0.0))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&Transform::make_scale(-1.0, 1.0))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&Transform::make_scale(1.0, -1.0))
    );
    let mut flip_z = Transform::default();
    flip_z.scale3d(1.0, 1.0, -1.0);
    assert_eq!(0.0, compute_decomp_recomp_error(&flip_z));
    let transform = |sx: f32, sy: f32, sz: f32, skew_r: usize, skew_c: usize| {
        let mut t = Transform::default();
        t.scale3d(sx, sy, sz);
        t.set_rc(skew_r, skew_c, 1.0);
        t.set_rc(skew_c, skew_r, 1.0);
        t
    };
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(1.0, -1.0, -1.0, 0, 1))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(1.0, -1.0, -1.0, 0, 2))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(-1.0, 1.0, -1.0, 0, 1))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(-1.0, 1.0, -1.0, 1, 2))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(-1.0, -1.0, 1.0, 0, 2))
    );
    assert_eq!(
        0.0,
        compute_decomp_recomp_error(&transform(-1.0, -1.0, 1.0, 1, 2))
    );
}

#[test]
fn x_form_test_is_identity_or2d_translation() {
    assert!(Transform::default().is_identity_or_2d_translation());
    assert!(Transform::make_translation(10.0, 0.0).is_identity_or_2d_translation());
    assert!(Transform::make_translation(0.0, -20.0).is_identity_or_2d_translation());
    let mut transform = Transform::default();
    transform.translate3d(0.0, 0.0, 1.0);
    assert!(!transform.is_identity_or_2d_translation());
    transform.make_identity();
    transform.rotate(40.0);
    assert!(!transform.is_identity_or_2d_translation());
    transform.make_identity();
    transform.skew_x(30.0);
    assert!(!transform.is_identity_or_2d_translation());
}

#[test]
fn x_form_test_integer_translation() {
    let mut transform = Transform::default();
    assert!(transform.is_identity_or_integer_translation());
    transform.translate3d(1.0, 2.0, 3.0);
    assert!(transform.is_identity_or_integer_translation());
    transform.make_identity();
    transform.translate3d(-1.0, -2.0, -3.0);
    assert!(transform.is_identity_or_integer_translation());
    transform.make_identity();
    transform.translate3d(4.5, 0.0, 0.0);
    assert!(!transform.is_identity_or_integer_translation());
    transform.make_identity();
    transform.translate3d(0.0, -6.7, 0.0);
    assert!(!transform.is_identity_or_integer_translation());
    transform.make_identity();
    transform.translate3d(0.0, 0.0, 8.9);
    assert!(!transform.is_identity_or_integer_translation());
    let max_int = i32::MAX as f32;
    transform.make_identity();
    transform.translate3d(0.0, 0.0, max_int + 1000.5);
    assert!(!transform.is_identity_or_integer_translation());
    let max_float = f32::MAX;
    transform.make_identity();
    transform.translate3d(0.0, 0.0, max_float - 0.5);
    assert!(!transform.is_identity_or_integer_translation());
}

#[test]
fn x_form_test_integer2d_translation() {
    assert!(Transform::default().is_identity_or_integer_2d_translation());
    assert!(Transform::make_translation(1.0, 2.0).is_identity_or_integer_2d_translation());
    assert!(!Transform::make_translation(1.00001, 2.0).is_identity_or_integer_2d_translation());
    assert!(!Transform::make_translation(1.0, 2.00002).is_identity_or_integer_2d_translation());
    assert!(!Transform::make_90deg_rotation().is_identity_or_integer_2d_translation());
    let mut transform = Transform::default();
    transform.translate3d(1.0, 2.0, 3.0);
    assert!(!transform.is_identity_or_integer_2d_translation());
}

#[test]
fn x_form_test_inverse() {
    {
        let identity = Transform::default();
        let mut inverse_identity = Transform::default();
        assert!(identity.get_inverse(&mut inverse_identity));
        assert_eq!(identity, inverse_identity);
        assert_eq!(identity, identity.inverse_or_identity());
    }
    {
        let mut translation = Transform::default();
        translation.translate3d(2.0, 3.0, 4.0);
        assert!(translation.is_invertible());
        let mut inverse_translation = Transform::default();
        let is_invertible = translation.get_inverse(&mut inverse_translation);
        assert!(is_invertible);
        expect_row_eq!(0, 1.0, 0.0, 0.0, -2.0, inverse_translation);
        expect_row_eq!(1, 0.0, 1.0, 0.0, -3.0, inverse_translation);
        expect_row_eq!(2, 0.0, 0.0, 1.0, -4.0, inverse_translation);
        expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, inverse_translation);
        assert_eq!(inverse_translation, translation.inverse_or_identity());
        let source = translation;
        assert!(source.get_inverse(&mut translation));
        assert_eq!(translation, inverse_translation);
    }
    {
        let mut scale = Transform::default();
        scale.scale3d(4.0, 10.0, 100.0);
        assert!(scale.is_invertible());
        let mut inverse_scale = Transform::default();
        let is_invertible = scale.get_inverse(&mut inverse_scale);
        assert!(is_invertible);
        expect_row_eq!(0, 0.25, 0.0, 0.0, 0.0, inverse_scale);
        expect_row_eq!(1, 0.0, 0.1, 0.0, 0.0, inverse_scale);
        expect_row_eq!(2, 0.0, 0.0, 0.01, 0.0, inverse_scale);
        expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, inverse_scale);
        assert_eq!(inverse_scale, scale.inverse_or_identity());
    }
    {
        let mut m1 = Transform::default();
        m1.translate(10.0, 20.0);
        m1.rotate(30.0);
        let mut m2 = Transform::default();
        m2.rotate(-30.0);
        m2.translate(-10.0, -20.0);
        let mut inverse_m1 = Transform::default();
        let mut inverse_m2 = Transform::default();
        assert!(m1.get_inverse(&mut inverse_m1));
        assert!(m2.get_inverse(&mut inverse_m2));
        assert!(inverse_m1.is_2d_transform());
        assert!(inverse_m2.is_2d_transform());
        assert_transform_float_near(&m1, &inverse_m2, 1e-6);
        assert_transform_float_near(&m2, &inverse_m1, 1e-6);
    }
    {
        let mut m1 = Transform::default();
        m1.rotate_about_z_axis(-30.0);
        m1.rotate_about_y_axis(10.0);
        m1.rotate_about_x_axis(20.0);
        m1.apply_perspective_depth(100.0);
        let mut m2 = Transform::default();
        m2.apply_perspective_depth(-100.0);
        m2.rotate_about_x_axis(-20.0);
        m2.rotate_about_y_axis(-10.0);
        m2.rotate_about_z_axis(30.0);
        let mut inverse_m1 = Transform::default();
        let mut inverse_m2 = Transform::default();
        assert!(m1.get_inverse(&mut inverse_m1));
        assert!(m2.get_inverse(&mut inverse_m2));
        assert_transform_float_near(&m1, &inverse_m2, 1e-6);
        assert_transform_float_near(&m2, &inverse_m1, 1e-6);
    }
    {
        let mut uninvertible = Transform::default();
        uninvertible.set_rc(0, 0, 0.0);
        uninvertible.set_rc(1, 1, 0.0);
        uninvertible.set_rc(2, 2, 0.0);
        uninvertible.set_rc(3, 3, 0.0);
        assert!(!uninvertible.is_invertible());
        let mut inverse_of_uninvertible = Transform::default();
        inverse_of_uninvertible.scale3d(4.0, 10.0, 100.0);
        let is_invertible = uninvertible.get_inverse(&mut inverse_of_uninvertible);
        assert!(!is_invertible);
        assert!(inverse_of_uninvertible.is_identity());
        expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, inverse_of_uninvertible);
        expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, inverse_of_uninvertible);
        expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, inverse_of_uninvertible);
        expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, inverse_of_uninvertible);
        assert_eq!(inverse_of_uninvertible, uninvertible.inverse_or_identity());
    }
}

#[test]
fn x_form_test_verify_backface_visibility_basic_cases() {
    let mut transform = Transform::default();
    transform.make_identity();
    assert!(!transform.is_back_face_visible());
    transform.make_identity();
    transform.rotate_about_y_axis(80.0);
    assert!(!transform.is_back_face_visible());
    transform.make_identity();
    transform.rotate_about_y_axis(100.0);
    assert!(transform.is_back_face_visible());
    transform.make_identity();
    transform.rotate_about_y_axis(90.0);
    assert!(!transform.is_back_face_visible());
    let mut check_scale = |scale_x: f32, scale_y: f32| {
        transform = Transform::make_scale(scale_x, scale_y);
        assert!(!transform.is_back_face_visible());
        transform.ensure_full_matrix_for_testing();
        assert!(!transform.is_back_face_visible());
    };
    check_scale(1.0, 2.0);
    check_scale(-1.0, 2.0);
    check_scale(1.0, -2.0);
    check_scale(-1.0, -2.0);
}

#[test]
fn x_form_test_verify_backface_visibility_for_perspective() {
    let mut layer_space_to_projection_plane = Transform::default();
    layer_space_to_projection_plane.make_identity();
    layer_space_to_projection_plane.apply_perspective_depth(1.0);
    layer_space_to_projection_plane.translate3d(0.0, 0.0, 0.0);
    layer_space_to_projection_plane.rotate_about_y_axis(100.0);
    assert!(layer_space_to_projection_plane.is_back_face_visible());
    layer_space_to_projection_plane.make_identity();
    layer_space_to_projection_plane.apply_perspective_depth(1.0);
    layer_space_to_projection_plane.translate3d(-10.0, 0.0, 0.0);
    layer_space_to_projection_plane.rotate_about_y_axis(100.0);
    assert!(!layer_space_to_projection_plane.is_back_face_visible());
    layer_space_to_projection_plane.rotate_about_y_axis(180.0);
    assert!(layer_space_to_projection_plane.is_back_face_visible());
}

#[test]
fn x_form_test_verify_default_constructor_creates_identity_matrix() {
    let a = Transform::default();
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    assert!(a.is_identity());
}

#[test]
fn x_form_test_verify_copy_constructor() {
    let a = get_test_matrix1();
    let b = a;
    assert_eq!(a, b);
    expect_row_eq!(0, 10.0, 14.0, 18.0, 22.0, b);
    expect_row_eq!(1, 11.0, 15.0, 19.0, 23.0, b);
    expect_row_eq!(2, 12.0, 16.0, 20.0, 24.0, b);
    expect_row_eq!(3, 13.0, 17.0, 21.0, 25.0, b);
}

#[test]
fn x_form_test_get_col_major() {
    let transform = get_test_matrix1();
    let mut data = [0.0_f64; 16];
    transform.get_col_major(&mut data);
    for (i, value) in data.iter().enumerate() {
        assert_eq!(i as f64 + 10.0, *value);
        assert_eq!(*value, transform.col_major_data(i));
    }
    assert_eq!(transform, cm(data));
}

#[test]
fn x_form_test_affine() {
    let transform = Transform::affine(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
    expect_row_eq!(0, 2.0, 4.0, 0.0, 6.0, transform);
    expect_row_eq!(1, 3.0, 5.0, 0.0, 7.0, transform);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, transform);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, transform);
}

#[test]
fn x_form_test_make_translation() {
    let t = Transform::make_translation(3.5, 4.75);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 3.5, t);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 4.75, t);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, t);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, t);
}

#[test]
fn x_form_test_make_scale() {
    let s = Transform::make_scale(3.5, 4.75);
    expect_row_eq!(0, 3.5, 0.0, 0.0, 0.0, s);
    expect_row_eq!(1, 0.0, 4.75, 0.0, 0.0, s);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, s);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, s);
}

#[test]
fn x_form_test_make_rotation() {
    let r1 = Transform::make_90deg_rotation();
    expect_row_eq!(0, 0.0, -1.0, 0.0, 0.0, r1);
    expect_row_eq!(1, 1.0, 0.0, 0.0, 0.0, r1);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, r1);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, r1);
    let r2 = Transform::make_180deg_rotation();
    expect_row_eq!(0, -1.0, 0.0, 0.0, 0.0, r2);
    expect_row_eq!(1, 0.0, -1.0, 0.0, 0.0, r2);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, r2);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, r2);
    let r3 = Transform::make_270deg_rotation();
    expect_row_eq!(0, 0.0, 1.0, 0.0, 0.0, r3);
    expect_row_eq!(1, -1.0, 0.0, 0.0, 0.0, r3);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, r3);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, r3);
}

#[test]
fn x_form_test_col_major_f() {
    let data: [f32; 16] = [
        2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0,
    ];
    let transform = Transform::col_major_f(&data);
    expect_row_eq!(0, 2.0, 6.0, 10.0, 14.0, transform);
    expect_row_eq!(1, 3.0, 7.0, 11.0, 15.0, transform);
    expect_row_eq!(2, 4.0, 8.0, 12.0, 16.0, transform);
    expect_row_eq!(3, 5.0, 9.0, 13.0, 17.0, transform);
    let mut data1 = [0.0_f32; 16];
    transform.get_col_major_f(&mut data1);
    assert_eq!(data1, data);
    assert_eq!(transform, Transform::col_major_f(&data1));
}

#[test]
fn x_form_test_from_quaternion() {
    let t = Transform::from_quaternion(&Quaternion::new(1.0, 2.0, 3.0, 4.0));
    expect_row_eq!(0, -25.0, -20.0, 22.0, 0.0, t);
    expect_row_eq!(1, 28.0, -19.0, 4.0, 0.0, t);
    expect_row_eq!(2, -10.0, 20.0, -9.0, 0.0, t);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, t);
}

#[test]
fn x_form_test_verify_assignment_operator() {
    let a = get_test_matrix1();
    let b = a;
    let c = b;
    expect_row_eq!(0, 10.0, 14.0, 18.0, 22.0, b);
    expect_row_eq!(1, 11.0, 15.0, 19.0, 23.0, b);
    expect_row_eq!(2, 12.0, 16.0, 20.0, 24.0, b);
    expect_row_eq!(3, 13.0, 17.0, 21.0, 25.0, b);
    expect_row_eq!(0, 10.0, 14.0, 18.0, 22.0, c);
    expect_row_eq!(1, 11.0, 15.0, 19.0, 23.0, c);
    expect_row_eq!(2, 12.0, 16.0, 20.0, 24.0, c);
    expect_row_eq!(3, 13.0, 17.0, 21.0, 25.0, c);
}

#[test]
fn x_form_test_verify_equals_boolean_operator() {
    let a = get_test_matrix1();
    let b = get_test_matrix1();
    assert!(a == b);
    let c = get_test_matrix2();
    assert!(!(a == c));
    for row in 0..4 {
        for col in 0..4 {
            let mut d = a;
            d.set_rc(row, col, 0.0);
            assert!(!(a == d));
        }
    }
}

#[test]
fn x_form_test_verify_multiply_operator() {
    let a = get_test_matrix1();
    let b = get_test_matrix2();
    let c = a * b;
    expect_row_eq!(0, 2036.0, 2292.0, 2548.0, 2804.0, c);
    expect_row_eq!(1, 2162.0, 2434.0, 2706.0, 2978.0, c);
    expect_row_eq!(2, 2288.0, 2576.0, 2864.0, 3152.0, c);
    expect_row_eq!(3, 2414.0, 2718.0, 3022.0, 3326.0, c);
    assert!(!(a * b == b * a));
}

#[test]
fn x_form_test_verify_multiply_and_assign_operator() {
    let mut a = get_test_matrix1();
    let b = get_test_matrix2();
    a *= b;
    expect_row_eq!(0, 2036.0, 2292.0, 2548.0, 2804.0, a);
    expect_row_eq!(1, 2162.0, 2434.0, 2706.0, 2978.0, a);
    expect_row_eq!(2, 2288.0, 2576.0, 2864.0, 3152.0, a);
    expect_row_eq!(3, 2414.0, 2718.0, 3022.0, 3326.0, a);
    let mut c = a;
    c *= b;
    let mut d = b;
    d *= a;
    assert!(!(c == d));
}

#[test]
fn x_form_test_pre_concat() {
    let mut a = get_test_matrix1();
    let b = get_test_matrix2();
    a.pre_concat(&b);
    expect_row_eq!(0, 2036.0, 2292.0, 2548.0, 2804.0, a);
    expect_row_eq!(1, 2162.0, 2434.0, 2706.0, 2978.0, a);
    expect_row_eq!(2, 2288.0, 2576.0, 2864.0, 3152.0, a);
    expect_row_eq!(3, 2414.0, 2718.0, 3022.0, 3326.0, a);
}

#[test]
fn x_form_test_verify_make_identiy() {
    let mut a = get_test_matrix1();
    a.make_identity();
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    assert!(a.is_identity());
}

#[test]
fn x_form_test_verify_translate() {
    let mut a = Transform::default();
    a.translate(2.0, 3.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale(5.0, 5.0);
    a.translate(2.0, 3.0);
    expect_row_eq!(0, 5.0, 0.0, 0.0, 10.0, a);
    expect_row_eq!(1, 0.0, 5.0, 0.0, 15.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    let mut b = Transform::default();
    b.scale(5.0, 5.0);
    b.translate_vector(Vector2dF::new(2.0, 3.0));
    assert_eq!(a, b);
}

#[test]
fn x_form_test_verify_post_translate() {
    let mut a = Transform::default();
    a.post_translate(2.0, 3.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale(5.0, 5.0);
    a.post_translate(2.0, 3.0);
    expect_row_eq!(0, 5.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 5.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    let mut b = Transform::default();
    b.scale(5.0, 5.0);
    b.post_translate_vector(Vector2dF::new(2.0, 3.0));
    assert_eq!(a, b);
}

#[test]
fn x_form_test_verify_translate3d() {
    let mut a = Transform::default();
    a.translate3d(2.0, 3.0, 4.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.translate3d(2.0, 3.0, 4.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 12.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 21.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 32.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    let mut b = Transform::default();
    b.scale3d(6.0, 7.0, 8.0);
    b.translate3d_vector(Vector3dF::new(2.0, 3.0, 4.0));
    assert_eq!(a, b);
}

#[test]
fn x_form_test_verify_post_translate3d() {
    let mut a = Transform::default();
    a.post_translate3d(2.0, 3.0, 4.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.post_translate3d(2.0, 3.0, 4.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    let mut b = Transform::default();
    b.scale3d(6.0, 7.0, 8.0);
    b.post_translate3d_vector(Vector3dF::new(2.0, 3.0, 4.0));
    assert_eq!(a, b);
}

#[test]
fn x_form_test_verify_scale() {
    let mut a = Transform::default();
    a.scale(6.0, 7.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.translate3d(2.0, 3.0, 4.0);
    a.scale(6.0, 7.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_verify_scale3d() {
    let mut a = Transform::default();
    a.scale3d(6.0, 7.0, 8.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.translate3d(2.0, 3.0, 4.0);
    a.scale3d(6.0, 7.0, 8.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 2.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_verify_post_scale3d() {
    let mut a = Transform::default();
    a.post_scale3d(6.0, 7.0, 8.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.translate3d(2.0, 3.0, 4.0);
    a.post_scale3d(6.0, 7.0, 8.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 12.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 21.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 32.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_rotate() {
    let mut a = Transform::default();
    a.rotate(90.0);
    expect_row_eq!(0, 0.0, -1.0, 0.0, 0.0, a);
    expect_row_eq!(1, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.rotate(90.0);
    expect_row_eq!(0, 0.0, -6.0, 0.0, 0.0, a);
    expect_row_eq!(1, 7.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_rotate_about_x_axis() {
    let mut a = Transform::default();
    let sin45 = 0.5 * 2.0_f64.sqrt();
    let cos45 = sin45;
    a.make_identity();
    a.rotate_about_x_axis(90.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 0.0, -1.0, 0.0, a);
    expect_row_eq!(2, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.rotate_about_x_axis(45.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_near!(1, 0.0, cos45, -sin45, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_near!(2, 0.0, sin45, cos45, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.rotate_about_x_axis(90.0);
    expect_row_eq!(0, 6.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 0.0, -7.0, 0.0, a);
    expect_row_eq!(2, 0.0, 8.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_rotate_about_y_axis() {
    let mut a = Transform::default();
    let sin45 = 0.5 * 2.0_f64.sqrt();
    let cos45 = sin45;
    a.make_identity();
    a.rotate_about_y_axis(90.0);
    expect_row_eq!(0, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, -1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.rotate_about_y_axis(45.0);
    expect_row_near!(0, cos45, 0.0, sin45, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_near!(2, -sin45, 0.0, cos45, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.rotate_about_y_axis(90.0);
    expect_row_eq!(0, 0.0, 0.0, 6.0, 0.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 0.0, a);
    expect_row_eq!(2, -8.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_rotate_about_z_axis() {
    let mut a = Transform::default();
    let sin45 = 0.5 * 2.0_f64.sqrt();
    let cos45 = sin45;
    a.make_identity();
    a.rotate_about_z_axis(90.0);
    expect_row_eq!(0, 0.0, -1.0, 0.0, 0.0, a);
    expect_row_eq!(1, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.rotate_about_z_axis(45.0);
    expect_row_near!(0, cos45, -sin45, 0.0, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_near!(1, sin45, cos45, 0.0, 0.0, a, K_ERROR_THRESHOLD);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.rotate_about_z_axis(90.0);
    expect_row_eq!(0, 0.0, -6.0, 0.0, 0.0, a);
    expect_row_eq!(1, 7.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_rotate_about_for_aligned_axes() {
    let mut a = Transform::default();
    a.make_identity();
    a.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 1.0), 90.0);
    expect_row_eq!(0, 0.0, -1.0, 0.0, 0.0, a);
    expect_row_eq!(1, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.rotate_about_vector(&Vector3dF::new(1.0, 0.0, 0.0), 90.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 0.0, -1.0, 0.0, a);
    expect_row_eq!(2, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.rotate_about_vector(&Vector3dF::new(0.0, 1.0, 0.0), 90.0);
    expect_row_eq!(0, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, -1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.rotate_about_z_axis(90.0);
    expect_row_eq!(0, 0.0, -6.0, 0.0, 0.0, a);
    expect_row_eq!(1, 7.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_verify_rotate_about_for_arbitrary_axis() {
    let mut a = Transform::default();
    a.rotate_about_vector(&Vector3dF::new(1.0, 1.0, 1.0), 90.0);
    expect_row_near!(
        0,
        0.333_333_333_333_333_4,
        -0.244_016_935_856_292_47,
        0.910_683_602_522_959_2,
        0.0,
        a,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        1,
        0.910_683_602_522_959_2,
        0.333_333_333_333_333_4,
        -0.244_016_935_856_292_47,
        0.0,
        a,
        K_ERROR_THRESHOLD
    );
    expect_row_near!(
        2,
        -0.244_016_935_856_292_47,
        0.910_683_602_522_959_2,
        0.333_333_333_333_333_4,
        0.0,
        a,
        K_ERROR_THRESHOLD
    );
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_verify_rotate_about_for_degenerate_axis() {
    let mut a = Transform::default();
    a.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 0.0), 45.0);
    assert!(a.is_identity());
    a = get_test_matrix1();
    a.rotate_about_vector(&Vector3dF::new(0.0, 0.0, 0.0), 35.0);
    expect_row_eq!(0, 10.0, 14.0, 18.0, 22.0, a);
    expect_row_eq!(1, 11.0, 15.0, 19.0, 23.0, a);
    expect_row_eq!(2, 12.0, 16.0, 20.0, 24.0, a);
    expect_row_eq!(3, 13.0, 17.0, 21.0, 25.0, a);
}

#[test]
fn x_form_test_verify_skew() {
    let mut a = Transform::default();
    a.skew(45.0, 0.0);
    expect_row_eq!(0, 1.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.skew(0.0, 45.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 1.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    a.skew(45.0, 0.0);
    expect_row_eq!(0, 6.0, 6.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 7.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 8.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
    a.make_identity();
    a.skew(45.0, 45.0);
    expect_row_eq!(0, 1.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(1, 1.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, 0.0, 1.0, a);
}

#[test]
fn x_form_test_verify_perspective_depth() {
    let mut a = Transform::default();
    a.apply_perspective_depth(1.0);
    expect_row_eq!(0, 1.0, 0.0, 0.0, 0.0, a);
    expect_row_eq!(1, 0.0, 1.0, 0.0, 0.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 0.0, 0.0, -1.0, 1.0, a);
    a.make_identity();
    a.translate3d(2.0, 3.0, 4.0);
    a.apply_perspective_depth(1.0);
    expect_row_eq!(0, 1.0, 0.0, -2.0, 2.0, a);
    expect_row_eq!(1, 0.0, 1.0, -3.0, 3.0, a);
    expect_row_eq!(2, 0.0, 0.0, -3.0, 4.0, a);
    expect_row_eq!(3, 0.0, 0.0, -1.0, 1.0, a);
}

#[test]
fn x_form_test_verify_has_perspective() {
    let mut a = Transform::default();
    a.apply_perspective_depth(1.0);
    assert!(a.has_perspective());
    a.make_identity();
    a.apply_perspective_depth(0.0);
    assert!(!a.has_perspective());
    a.make_identity();
    a.set_rc(3, 0, -1.0);
    assert!(a.has_perspective());
    a.make_identity();
    a.set_rc(3, 1, -1.0);
    assert!(a.has_perspective());
    a.make_identity();
    a.set_rc(3, 2, -0.3);
    assert!(a.has_perspective());
    a.make_identity();
    a.set_rc(3, 3, 0.5);
    assert!(a.has_perspective());
    a.make_identity();
    a.set_rc(3, 3, 0.0);
    assert!(a.has_perspective());
}

#[test]
fn x_form_test_verify_is_invertible() {
    let mut a = Transform::default();
    a.make_identity();
    assert!(a.is_invertible());
    a.make_identity();
    a.translate3d(2.0, 3.0, 4.0);
    assert!(a.is_invertible());
    a.make_identity();
    a.scale3d(6.0, 7.0, 8.0);
    assert!(a.is_invertible());
    a.make_identity();
    a.rotate_about_x_axis(10.0);
    a.rotate_about_y_axis(20.0);
    a.rotate_about_z_axis(30.0);
    assert!(a.is_invertible());
    a.make_identity();
    a.skew(45.0, 0.0);
    assert!(a.is_invertible());
    a.make_identity();
    a.apply_perspective_depth(1.0);
    assert!(a.is_invertible());
    a.make_identity();
    a.apply_perspective_depth(1.0);
    a.set_rc(3, 3, 0.0);
    assert!(!a.is_invertible());
    a.make_identity();
    a.apply_perspective_depth(1.0);
    a.set_rc(3, 3, 0.0);
    assert!(!a.is_invertible());
    a.scale3d(6.0, 7.0, 8.0);
    assert!(!a.is_invertible());
    a.rotate_about_x_axis(10.0);
    assert!(!a.is_invertible());
    a.rotate_about_y_axis(20.0);
    assert!(!a.is_invertible());
    a.rotate_about_z_axis(30.0);
    assert!(!a.is_invertible());
    a.translate3d(6.0, 7.0, 8.0);
    if a.is_invertible() {
        assert_near(0.0, a.determinant(), 1e-12);
    }
    a.make_identity();
    a.set_rc(0, 0, 0.0);
    a.set_rc(1, 1, 0.0);
    a.set_rc(2, 2, 0.0);
    a.set_rc(3, 3, 0.0);
    assert!(!a.is_invertible());
}

#[test]
fn x_form_test_verify_is_identity() {
    let mut a = get_test_matrix1();
    assert!(!a.is_identity());
    a.make_identity();
    assert!(a.is_identity());
    // Each entry of the identity matrix, set to 2, must break identity.
    for row in 0..4 {
        for col in 0..4 {
            a.make_identity();
            a.set_rc(row, col, 2.0);
            assert!(!a.is_identity());
        }
    }
}

#[test]
fn x_form_test_verify_is_identity_or_translation() {
    let mut a = get_test_matrix1();
    assert!(!a.is_identity_or_translation());
    a.make_identity();
    assert!(a.is_identity_or_translation());
    // Setting any entry to 2 keeps the matrix a translation only in the
    // last column of the first three rows.
    for row in 0..4 {
        for col in 0..4 {
            a.make_identity();
            a.set_rc(row, col, 2.0);
            let expected = col == 3 && row < 3;
            assert_eq!(
                expected,
                a.is_identity_or_translation(),
                "row {row} col {col}"
            );
        }
    }
}

#[test]
fn x_form_test_approximately_identity_or_translation() {
    let big_error = 1e-4;
    let small_error = f32::EPSILON as f64 / 2.0;
    let mut a = Transform::default();
    assert!(a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(a.is_approximately_identity_or_integer_translation(0.0));
    assert!(a.is_approximately_identity_or_integer_translation(big_error));
    a.set_rc(0, 3, 3.0);
    a.set_rc(1, 3, 4.0);
    a.set_rc(2, 3, 5.0);
    assert!(a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(a.is_approximately_identity_or_integer_translation(0.0));
    assert!(a.is_approximately_identity_or_integer_translation(big_error));
    a.set_rc(0, 3, 3.4_f32 as f64);
    a.set_rc(1, 3, 4.4_f32 as f64);
    a.set_rc(2, 3, 5.6_f32 as f64);
    assert!(a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(!a.is_approximately_identity_or_integer_translation(big_error));
    a = approx_identity_matrix(big_error);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(!a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(!a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(small_error));
    a.set_rc(3, 0, 0.0);
    a.set_rc(3, 1, 0.0);
    a.set_rc(3, 2, 0.0);
    a.set_rc(3, 3, 1.0);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(a.is_approximately_identity_or_integer_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(small_error));
    a.set_rc(0, 3, 3.0 + big_error / 2.0);
    a.set_rc(1, 3, 4.0 + big_error / 2.0);
    a.set_rc(2, 3, 5.0 + big_error / 2.0);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(a.is_approximately_identity_or_integer_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(small_error));
    a.set_rc(0, 3, 3.4_f32 as f64);
    a.set_rc(1, 3, 4.4_f32 as f64);
    a.set_rc(2, 3, 5.6_f32 as f64);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(!a.is_approximately_identity_or_integer_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(small_error));
    a = approx_identity_matrix(small_error);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(a.is_approximately_identity_or_translation(big_error));
    assert!(a.is_approximately_identity_or_integer_translation(small_error));
    a.set_rc(0, 1, 3.4_f32 as f64);
    a.set_rc(3, 2, 4.4_f32 as f64);
    a.set_rc(2, 0, 5.6_f32 as f64);
    assert!(!a.is_approximately_identity_or_translation(0.0));
    assert!(!a.is_approximately_identity_or_translation(big_error));
    assert!(!a.is_approximately_identity_or_translation(small_error));
    assert!(!a.is_approximately_identity_or_integer_translation(0.0));
    assert!(!a.is_approximately_identity_or_integer_translation(big_error));
    assert!(!a.is_approximately_identity_or_integer_translation(small_error));
}

#[test]
fn x_form_test_round_to_identity_or_integer_translation() {
    let mut a = approx_identity_matrix(0.1);
    assert!(!a.is_identity_or_integer_translation());
    a.round_to_identity_or_integer_translation();
    assert!(a.is_identity());
    assert!(a.is_identity_or_integer_translation());
    a.translate3d(1.1, 2.2, 3.8);
    assert!(!a.is_identity_or_integer_translation());
    a.round_to_identity_or_integer_translation();
    assert!(a.is_identity_or_integer_translation());
    assert_eq!(1.0, a.rc(0, 3));
    assert_eq!(2.0, a.rc(1, 3));
    assert_eq!(4.0, a.rc(2, 3));
}

fn empirically_preserves_2d_affine(transform: &Transform) -> bool {
    let mut p1 = Point3F::new(5.0, 5.0, 0.0);
    let mut p2 = Point3F::new(10.0, 5.0, 0.0);
    let mut p3 = Point3F::new(10.0, 20.0, 0.0);
    let mut p4 = Point3F::new(5.0, 20.0, 0.0);
    let test_quad = QuadF::new(
        PointF::new(p1.x(), p1.y()),
        PointF::new(p2.x(), p2.y()),
        PointF::new(p3.x(), p3.y()),
        PointF::new(p4.x(), p4.y()),
    );
    assert!(test_quad.is_rectilinear());
    p1 = transform.map_point3d(p1);
    p2 = transform.map_point3d(p2);
    p3 = transform.map_point3d(p3);
    p4 = transform.map_point3d(p4);
    if p1.z() != 0.0 || p2.z() != 0.0 || p3.z() != 0.0 || p4.z() != 0.0 {
        return false;
    }
    let cross_a = cross_product(&(p2 - p1), &(p3 - p4));
    let cross_b = cross_product(&(p4 - p1), &(p3 - p2));
    cross_a.is_zero() && cross_b.is_zero()
}

#[test]
fn x_form_test_preserves2d_affine() {
    let test_cases = [
        (
            cm([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.1, 0.1, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
            true,
        ),
        (
            cm([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
            true,
        ),
        (
            cm([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.1, 0.0, 0.0, 0.0, 1.0,
            ]),
            true,
        ),
        (
            cm([
                1.0, 0.1, 0.0, 0.0, 0.1, 1.0, 0.0, 0.0, 0.1, 0.1, 2.0, 0.1, 0.1, 0.1, 0.0, 1.0,
            ]),
            true,
        ),
        (
            cm([
                1.0, 0.0, 0.1, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
            false,
        ),
        (
            cm([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
            false,
        ),
        (
            cm([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.1, 1.0,
            ]),
            false,
        ),
    ];
    for (transform, expected) in &test_cases {
        if *expected {
            assert!(empirically_preserves_2d_affine(transform));
            assert!(transform.preserves_2d_affine());
        } else {
            assert!(!empirically_preserves_2d_affine(transform));
            assert!(!transform.preserves_2d_affine());
        }
    }
}

fn empirically_preserves_2d_axis_alignment(transform: &Transform) -> bool {
    let p1 = Point3F::new(5.0, 5.0, 0.0);
    let p2 = Point3F::new(10.0, 5.0, 0.0);
    let p3 = Point3F::new(10.0, 20.0, 0.0);
    let p4 = Point3F::new(5.0, 20.0, 0.0);
    let test_quad = QuadF::new(
        PointF::new(p1.x(), p1.y()),
        PointF::new(p2.x(), p2.y()),
        PointF::new(p3.x(), p3.y()),
        PointF::new(p4.x(), p4.y()),
    );
    assert!(test_quad.is_rectilinear());
    let p1 = transform.map_point3d(p1);
    let p2 = transform.map_point3d(p2);
    let p3 = transform.map_point3d(p3);
    let p4 = transform.map_point3d(p4);
    let transformed_quad = QuadF::new(
        PointF::new(p1.x(), p1.y()),
        PointF::new(p2.x(), p2.y()),
        PointF::new(p3.x(), p3.y()),
        PointF::new(p4.x(), p4.y()),
    );
    transformed_quad.is_rectilinear()
}

/// Checks the transform against the expectations of one `TestCase` row.
fn check_axis_alignment(transform: &Transform, expected: bool, degenerate: bool) {
    if expected {
        assert!(empirically_preserves_2d_axis_alignment(transform));
        assert!(transform.preserves_2d_axis_alignment());
        if degenerate {
            assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
        } else {
            assert!(transform.non_degenerate_preserves_2d_axis_alignment());
        }
    } else {
        assert!(!empirically_preserves_2d_axis_alignment(transform));
        assert!(!transform.preserves_2d_axis_alignment());
        assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    }
}

#[test]
fn x_form_test_preserves2d_axis_alignment() {
    // (a, b, c, d, expected, degenerate): a/b/c/d are the 2x2 entries.
    let test_cases: [(f64, f64, f64, f64, bool, bool); 15] = [
        (3.0, 0.0, 0.0, 4.0, true, false),
        (0.0, 4.0, 3.0, 0.0, true, false),
        (0.0, 0.0, 0.0, 4.0, true, true),
        (3.0, 0.0, 0.0, 0.0, true, true),
        (0.0, 0.0, 3.0, 0.0, true, true),
        (0.0, 4.0, 0.0, 0.0, true, true),
        (3.0, 4.0, 0.0, 0.0, false, true),
        (0.0, 0.0, 3.0, 4.0, false, true),
        (0.0, 3.0, 0.0, 4.0, false, true),
        (3.0, 0.0, 4.0, 0.0, false, true),
        (3.0, 4.0, 5.0, 0.0, false, false),
        (3.0, 4.0, 0.0, 5.0, false, false),
        (3.0, 0.0, 4.0, 5.0, false, false),
        (0.0, 3.0, 4.0, 5.0, false, false),
        (2.0, 3.0, 4.0, 5.0, false, false),
    ];
    let mut transform = Transform::default();
    for &(a, b, c, d, expected, degenerate) in &test_cases {
        transform.make_identity();
        transform.set_rc(0, 0, a);
        transform.set_rc(0, 1, b);
        transform.set_rc(1, 0, c);
        transform.set_rc(1, 1, d);
        check_axis_alignment(&transform, expected, degenerate);
    }
    for &(a, b, c, d, expected, degenerate) in &test_cases {
        transform.make_identity();
        transform.set_rc(0, 0, a);
        transform.set_rc(0, 1, b);
        transform.set_rc(1, 0, c);
        transform.set_rc(1, 1, d);
        transform.set_rc(0, 2, 1.0);
        transform.set_rc(0, 3, 2.0);
        transform.set_rc(1, 2, 3.0);
        transform.set_rc(1, 3, 4.0);
        transform.set_rc(2, 0, 5.0);
        transform.set_rc(2, 1, 6.0);
        transform.set_rc(2, 2, 7.0);
        transform.set_rc(2, 3, 8.0);
        check_axis_alignment(&transform, expected, degenerate);
    }
    for &(a, b, c, d, _, _) in &test_cases {
        transform.make_identity();
        transform.set_rc(0, 0, a);
        transform.set_rc(0, 1, b);
        transform.set_rc(1, 0, c);
        transform.set_rc(1, 1, d);
        transform.set_rc(0, 2, 1.0);
        transform.set_rc(0, 3, 2.0);
        transform.set_rc(1, 2, 3.0);
        transform.set_rc(1, 3, 4.0);
        transform.set_rc(2, 0, 5.0);
        transform.set_rc(2, 1, 6.0);
        transform.set_rc(2, 2, 7.0);
        transform.set_rc(2, 3, 8.0);
        transform.set_rc(3, 0, 9.0);
        transform.set_rc(3, 1, 10.0);
        transform.set_rc(3, 2, 11.0);
        transform.set_rc(3, 3, 12.0);
        assert!(!empirically_preserves_2d_axis_alignment(&transform));
        assert!(!transform.preserves_2d_axis_alignment());
        assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    }
    transform.make_identity();
    let near90_degrees = 90.0 + K_ERROR_THRESHOLD / 2.0;
    transform.rotate_about_z_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_z_axis(near90_degrees * 2.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_z_axis(near90_degrees * 3.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_y_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_x_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_z_axis(near90_degrees);
    transform.rotate_about_y_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_z_axis(near90_degrees);
    transform.rotate_about_x_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_y_axis(near90_degrees);
    transform.rotate_about_z_axis(near90_degrees);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_z_axis(45.0);
    assert!(!empirically_preserves_2d_axis_alignment(&transform));
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_y_axis(45.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.rotate_about_x_axis(45.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.apply_perspective_depth(10.0);
    transform.rotate_about_y_axis(45.0);
    assert!(!empirically_preserves_2d_axis_alignment(&transform));
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.apply_perspective_depth(10.0);
    transform.rotate_about_z_axis(90.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform.make_identity();
    transform.apply_perspective_depth(-10.0);
    transform.rotate_about_z_axis(90.0);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0,
    ]);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        2.0, 0.0, 0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ]);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.5,
    ]);
    assert!(empirically_preserves_2d_axis_alignment(&transform));
    assert!(transform.preserves_2d_axis_alignment());
    assert!(transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        7.0e-8, -7.0e-8, 0.0, 0.0, 7.0e-8, 7.0e-8, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
        1e-7,
    ]);
    assert!(!empirically_preserves_2d_axis_alignment(&transform));
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        1.7e-7, -1e-7, 0.0, 0.0, 1e-7, 1.7e-7, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2e-7,
    ]);
    assert!(!empirically_preserves_2d_axis_alignment(&transform));
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    let inf = f64::INFINITY;
    let nan = f64::NAN;
    for bad in [inf, -inf, nan] {
        transform = rm([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, bad,
        ]);
        assert!(!transform.preserves_2d_axis_alignment());
        assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
        transform = rm([
            bad, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
        assert!(!transform.preserves_2d_axis_alignment());
        assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    }
    for extreme_w in [1e-50, 1e-40, 1e40] {
        transform = rm([
            extreme_w, 0.0, 0.0, 0.0, 0.0, extreme_w, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
            extreme_w,
        ]);
        assert!(!transform.preserves_2d_axis_alignment());
        assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    }
    transform = rm([
        1e20, 0.0, 0.0, 0.0, 0.0, 1e20, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1e-20,
    ]);
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        1e40, 0.0, 0.0, 0.0, 0.0, 1e40, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
    transform = rm([
        1e40, 0.0, 0.0, 0.0, 0.0, 1e40, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1e20,
    ]);
    assert!(!transform.preserves_2d_axis_alignment());
    assert!(!transform.non_degenerate_preserves_2d_axis_alignment());
}

#[test]
fn x_form_test_to2d_translation() {
    let translation = Vector2dF::new(3.0, 7.0);
    let mut transform = Transform::default();
    transform.translate(translation.x(), translation.y() + 1.0);
    assert!(translation != transform.to_2d_translation());
    transform.make_identity();
    transform.translate(translation.x(), translation.y());
    transform.set_rc(1, 1, 100.0);
    assert_eq!(translation, transform.to_2d_translation());
}

#[test]
fn x_form_test_to3d_translation() {
    let mut transform = Transform::default();
    assert_eq!(Vector3dF::default(), transform.to_3d_translation());
    transform.translate(10.0, 20.0);
    assert_eq!(
        Vector3dF::new(10.0, 20.0, 0.0),
        transform.to_3d_translation()
    );
    transform.translate3d(20.0, -60.0, -10.0);
    assert_eq!(
        Vector3dF::new(30.0, -40.0, -10.0),
        transform.to_3d_translation()
    );
    transform.set_rc(1, 1, 100.0);
    assert_eq!(
        Vector3dF::new(30.0, -40.0, -10.0),
        transform.to_3d_translation()
    );
}

#[test]
fn x_form_test_map_rect() {
    let translation = Transform::make_translation(3.25, 7.75);
    let rect = RectF::from_xywh(1.25, 2.5, 3.75, 4.0);
    let expected = RectF::from_xywh(4.5, 10.25, 3.75, 4.0);
    assert_eq!(expected, translation.map_rect(rect));
    assert_eq!(rect, Transform::default().map_rect(rect));
    let singular = Transform::make_scale(0.0, 0.0);
    assert_eq!(
        RectF::from_xywh(0.0, 0.0, 0.0, 0.0),
        singular.map_rect(rect)
    );
    let negative_scale = Transform::make_scale(-1.0, -2.0);
    assert_eq!(
        RectF::from_xywh(-5.0, -13.0, 3.75, 8.0),
        negative_scale.map_rect(rect)
    );
    let rotate = Transform::make_90deg_rotation();
    assert_eq!(
        RectF::from_xywh(-6.5, 1.25, 4.0, 3.75),
        rotate.map_rect(rect)
    );
    let scale_translate = Transform::affine(2.0, 0.0, 0.0, 4.0, 3.0, 7.0);
    let mut axis = Transform::make_scale(2.0, 4.0);
    axis.post_translate(3.0, 7.0);
    assert_eq!(RectF::from_xywh(5.5, 17.0, 7.5, 16.0), axis.map_rect(rect));
    assert_eq!(
        RectF::from_xywh(5.5, 17.0, 7.5, 16.0),
        scale_translate.map_rect(rect)
    );
    let negative_scale_full = Transform::affine(-1.0, 0.0, 0.0, -2.0, 0.0, 0.0);
    assert_eq!(
        RectF::from_xywh(-5.0, -13.0, 3.75, 8.0),
        negative_scale_full.map_rect(rect)
    );
    let rotate_90 = Transform::make_90deg_rotation();
    assert_eq!(
        RectF::from_xywh(-12.0, 2.0, 8.0, 6.0),
        rotate_90.map_rect(RectF::from_xywh(2.0, 4.0, 6.0, 8.0))
    );
}

#[test]
fn x_form_test_map_int_rect() {
    let translation = Transform::make_translation(3.25, 7.75);
    assert_eq!(
        Rect::from_xywh(4, 9, 4, 5),
        translation.map_rect_int(Rect::from_xywh(1, 2, 3, 4))
    );
    assert_eq!(
        Rect::from_xywh(1, 2, 3, 4),
        Transform::default().map_rect_int(Rect::from_xywh(1, 2, 3, 4))
    );
    let singular = Transform::make_scale(0.0, 0.0);
    assert_eq!(
        Rect::from_xywh(0, 0, 0, 0),
        singular.map_rect_int(Rect::from_xywh(1, 2, 3, 4))
    );
}

#[test]
fn x_form_test_transform_rect_reverse() {
    let translation = Transform::make_translation(3.25, 7.75);
    let rect = RectF::from_xywh(1.25, 2.5, 3.75, 4.0);
    let expected = RectF::from_xywh(-2.0, -5.25, 3.75, 4.0);
    assert_eq!(Some(expected), translation.inverse_map_rect(rect));
    assert_eq!(Some(rect), Transform::default().inverse_map_rect(rect));
    let singular = Transform::make_scale(0.0, 0.0);
    assert!(singular.inverse_map_rect(rect).is_none());
    let negative_scale = Transform::make_scale(-1.0, -2.0);
    assert_eq!(
        Some(RectF::from_xywh(-5.0, -3.25, 3.75, 2.0)),
        negative_scale.inverse_map_rect(rect)
    );
    let rotate = Transform::make_90deg_rotation();
    assert_eq!(
        Some(RectF::from_xywh(2.5, -5.0, 4.0, 3.75)),
        rotate.inverse_map_rect(rect)
    );
    let scale_translate = Transform::affine(2.0, 0.0, 0.0, 4.0, 3.0, 7.0);
    let mut axis = Transform::make_scale(2.0, 4.0);
    axis.post_translate(3.0, 7.0);
    assert_eq!(
        Some(RectF::from_xywh(-0.875, -1.125, 1.875, 1.0)),
        axis.inverse_map_rect(rect)
    );
    assert_eq!(
        Some(RectF::from_xywh(-0.875, -1.125, 1.875, 1.0)),
        scale_translate.inverse_map_rect(rect)
    );
    let negative_scale_full = Transform::affine(-1.0, 0.0, 0.0, -2.0, 0.0, 0.0);
    assert_eq!(
        Some(RectF::from_xywh(-5.0, -3.25, 3.75, 2.0)),
        negative_scale_full.inverse_map_rect(rect)
    );
    let rotate_90 = Transform::make_90deg_rotation();
    assert_eq!(
        Some(RectF::from_xywh(4.0, -8.0, 8.0, 6.0)),
        rotate_90.inverse_map_rect(RectF::from_xywh(2.0, 4.0, 6.0, 8.0))
    );
}

#[test]
fn x_form_test_inverse_map_int_rect() {
    let translation = Transform::make_translation(3.25, 7.75);
    assert_eq!(
        Some(Rect::from_xywh(-3, -6, 4, 5)),
        translation.inverse_map_rect_int(Rect::from_xywh(1, 2, 3, 4))
    );
    assert_eq!(
        Some(Rect::from_xywh(1, 2, 3, 4)),
        Transform::default().inverse_map_rect_int(Rect::from_xywh(1, 2, 3, 4))
    );
    let singular = Transform::make_scale(0.0, 0.0);
    assert!(singular
        .inverse_map_rect_int(Rect::from_xywh(1, 2, 3, 4))
        .is_none());
}

#[test]
fn x_form_test_map_quad() {
    let translation = Transform::make_translation(3.25, 7.75);
    let q = QuadF::new(
        PointF::new(1.25, 2.5),
        PointF::new(3.75, 4.0),
        PointF::new(23.0, 45.0),
        PointF::new(12.0, 67.0),
    );
    assert_eq!(
        QuadF::new(
            PointF::new(4.5, 10.25),
            PointF::new(7.0, 11.75),
            PointF::new(26.25, 52.75),
            PointF::new(15.25, 74.75),
        ),
        translation.map_quad(q)
    );
    assert_eq!(q, Transform::default().map_quad(q));
    let singular = Transform::make_scale(0.0, 0.0);
    assert_eq!(QuadF::default(), singular.map_quad(q));
    let negative_scale = Transform::make_scale(-1.0, -2.0);
    assert_eq!(
        QuadF::new(
            PointF::new(-1.25, -5.0),
            PointF::new(-3.75, -8.0),
            PointF::new(-23.0, -90.0),
            PointF::new(-12.0, -134.0),
        ),
        negative_scale.map_quad(q)
    );
    let rotate = Transform::make_90deg_rotation();
    assert_eq!(
        QuadF::new(
            PointF::new(-2.5, 1.25),
            PointF::new(-4.0, 3.75),
            PointF::new(-45.0, 23.0),
            PointF::new(-67.0, 12.0),
        ),
        rotate.map_quad(q)
    );
}

#[test]
fn x_form_test_map_box() {
    let mut translation = Transform::default();
    translation.translate3d(3.0, 7.0, 6.0);
    let box_f = BoxF::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
    let expected = BoxF::new(4.0, 9.0, 9.0, 4.0, 5.0, 6.0);
    let transformed = translation.map_box(&box_f);
    assert_eq!(expected, transformed);
}

#[test]
fn x_form_test_round2d_translation_components() {
    let mut translation = Transform::default();
    let mut expected = Transform::default();
    translation.round_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(1.0, 1.0);
    expected.translate(1.0, 1.0);
    translation.round_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(0.5, 0.4);
    expected.translate(1.0, 0.0);
    translation.round_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate3d(0.0, 0.0, 0.5);
    expected.translate3d(0.0, 0.0, 0.5);
    translation.round_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
}

#[test]
fn x_form_test_floor2d_translation_components() {
    let mut translation = Transform::default();
    let mut expected = Transform::default();
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(1.0, 1.0);
    expected.translate(1.0, 1.0);
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(0.5, 0.4);
    expected.translate(0.0, 0.0);
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate3d(0.0, 0.0, 0.5);
    expected.translate3d(0.0, 0.0, 0.5);
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(3.9, 4.4);
    expected.translate(3.0, 4.0);
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
    translation.translate(3.9, 4.4);
    translation.ensure_full_matrix_for_testing();
    expected.translate(3.0, 4.0);
    expected.ensure_full_matrix_for_testing();
    translation.floor_2d_translation_components();
    assert_eq!(expected.to_string_cc(), translation.to_string_cc());
}

#[test]
fn x_form_test_back_face_visibility_tolerance() {
    let mut backface_invisible = Transform::default();
    backface_invisible.set_rc(0, 3, 1.0);
    backface_invisible.set_rc(3, 0, 1.0);
    backface_invisible.set_rc(2, 0, 1.0);
    backface_invisible.set_rc(3, 2, 1.0);
    assert_eq!(backface_invisible.determinant(), 1.0);
    assert!(!backface_invisible.is_back_face_visible());
    let noise = f32::EPSILON;
    backface_invisible.set_rc(0, 3, (1.0_f32 + noise) as f64);
    assert!(!backface_invisible.is_back_face_visible());
    backface_invisible.set_rc(0, 3, (1.0_f32 + 2.0 * noise) as f64);
    assert!(backface_invisible.is_back_face_visible());
}

#[test]
fn x_form_test_transform_vector4() {
    let mut transform = Transform::default();
    transform.set_rc(0, 0, 2.5);
    transform.set_rc(1, 1, 3.5);
    transform.set_rc(2, 2, 4.5);
    transform.set_rc(3, 3, 5.5);
    let input: [f32; 4] = [11.5, 22.5, 33.5, 44.5];
    let mut vector = input;
    let mut expected: [f32; 4] = [28.75, 78.75, 150.75, 244.75];
    transform.transform_vector4(&mut vector);
    assert_eq!(expected, vector);
    transform.set_rc(0, 3, 10.0);
    transform.set_rc(1, 3, 20.0);
    transform.set_rc(2, 3, 30.0);
    transform.set_rc(3, 0, 40.0);
    transform.set_rc(3, 1, 50.0);
    transform.set_rc(3, 2, 60.0);
    vector = input;
    expected = [473.75, 968.75, 1485.75, 3839.75];
    transform.transform_vector4(&mut vector);
    assert_eq!(expected, vector);
    transform = Transform::make_translation(10.0, 20.0) * Transform::make_scale(2.5, 3.5);
    vector = input;
    expected = [473.75, 968.75, 33.5, 44.5];
    transform.transform_vector4(&mut vector);
    assert_eq!(expected, vector);
    vector = input;
    transform.ensure_full_matrix_for_testing();
    transform.transform_vector4(&mut vector);
    assert_eq!(expected, vector);
}

#[test]
fn x_form_test_make90n_rotation() {
    let t1 = Transform::make_90deg_rotation();
    assert_eq!(
        PointF::new(-50.0, 100.0),
        t1.map_point(PointF::new(100.0, 50.0))
    );
    let mut t2 = Transform::make_180deg_rotation();
    assert_eq!(Transform::make_scale_uniform(-1.0), t2);
    assert_eq!(
        PointF::new(-100.0, -50.0),
        t2.map_point(PointF::new(100.0, 50.0))
    );
    let t3 = Transform::make_270deg_rotation();
    assert_eq!(
        PointF::new(50.0, -100.0),
        t3.map_point(PointF::new(100.0, 50.0))
    );
    let mut t4 = t1 * t1;
    assert_eq!(t2, t4);
    t4.pre_concat(&t1);
    assert_eq!(t3, t4);
    t4.pre_concat(&t1);
    assert!(t4.is_identity());
    let copy = t2;
    t2.pre_concat(&copy);
    assert!(t2.is_identity());
}

#[test]
fn x_form_test_rotate90n_degrees() {
    let mut t1 = Transform::default();
    t1.rotate(90.0);
    assert_eq!(Transform::make_90deg_rotation(), t1);
    let mut t2 = Transform::default();
    t2.rotate(180.0);
    assert_eq!(Transform::make_180deg_rotation(), t2);
    let mut t3 = Transform::default();
    t3.rotate(270.0);
    assert_eq!(Transform::make_270deg_rotation(), t3);
    let mut t4 = Transform::default();
    t4.rotate(360.0);
    assert_eq!(Transform::default(), t4);
    t4.rotate(-270.0);
    assert_eq!(t1, t4);
    t4.rotate(-180.0);
    assert_eq!(t3, t4);
    t4.rotate(270.0);
    assert_eq!(t2, t4);
    t1.rotate(-90.0);
    t2.rotate(180.0);
    t3.rotate(-270.0);
    t4.rotate(-180.0);
    assert!(t1.is_identity());
    assert!(t2.is_identity());
    assert!(t3.is_identity());
    assert!(t4.is_identity());
    let mut t = Transform::default();
    t.rotate(-1e-30);
}

#[test]
fn x_form_test_map_point() {
    let mut transform = Transform::default();
    transform.translate3d(1.25, 2.75, 3.875);
    transform.scale3d(3.0, 4.0, 5.0);
    assert_point_float_equal(
        PointF::new(38.75, 140.75),
        transform.map_point(PointF::new(12.5, 34.5)),
    );
    assert_point3f_float_equal(
        Point3F::new(38.75, 140.75, 286.375),
        transform.map_point3d(Point3F::new(12.5, 34.5, 56.5)),
    );
    transform.make_identity();
    transform.set_rc(3, 0, 0.5);
    transform.set_rc(3, 1, 2.0);
    transform.set_rc(3, 2, 0.75);
    assert_point_float_equal(
        PointF::new(0.2, 0.4),
        transform.map_point(PointF::new(2.0, 4.0)),
    );
    assert_point3f_float_equal(
        Point3F::new(0.18181818, 0.27272727, 0.36363636),
        transform.map_point3d(Point3F::new(2.0, 3.0, 4.0)),
    );
    transform.make_identity();
    transform.translate3d(10.0, 20.0, 30.0);
    transform.set_rc(3, 3, 0.0);
    assert_eq!(
        PointF::new(12.0, 24.0),
        transform.map_point(PointF::new(2.0, 4.0))
    );
    assert_eq!(
        Point3F::new(12.0, 23.0, 34.0),
        transform.map_point3d(Point3F::new(2.0, 3.0, 4.0))
    );
    transform.set_rc(3, 3, f64::from(f32::NAN));
    assert_eq!(
        PointF::new(12.0, 24.0),
        transform.map_point(PointF::new(2.0, 4.0))
    );
    assert_eq!(
        Point3F::new(12.0, 23.0, 34.0),
        transform.map_point3d(Point3F::new(2.0, 3.0, 4.0))
    );
    transform = Transform::make_translation(10.0, 20.0) * Transform::make_scale(3.0, 4.0);
    assert_eq!(
        PointF::new(47.5, 158.0),
        transform.map_point(PointF::new(12.5, 34.5))
    );
    assert_eq!(
        Point3F::new(47.5, 158.0, 56.5),
        transform.map_point3d(Point3F::new(12.5, 34.5, 56.5))
    );
    transform.ensure_full_matrix_for_testing();
    assert_eq!(
        PointF::new(47.5, 158.0),
        transform.map_point(PointF::new(12.5, 34.5))
    );
    assert_eq!(
        Point3F::new(47.5, 158.0, 56.5),
        transform.map_point3d(Point3F::new(12.5, 34.5, 56.5))
    );
}

#[test]
fn x_form_test_inverse_map_point() {
    let mut transform = Transform::default();
    transform.translate(1.0, 2.0);
    transform.rotate(70.0);
    transform.scale(3.0, 4.0);
    transform.skew(30.0, 70.0);
    let point_f = PointF::new(12.34, 56.78);
    let transformed_point_f = transform.map_point(point_f);
    let reverted_point_f = transform.inverse_map_point(transformed_point_f);
    assert!(reverted_point_f.is_some());
    assert!(points_are_nearly_equal(
        reverted_point_f.unwrap_or_default(),
        point_f
    ));
    let point = Point::new(12, 13);
    let transformed_point = transform.map_point_int(point);
    assert_eq!(
        Some(point),
        transform.inverse_map_point_int(transformed_point)
    );
    let mut transform3d = Transform::default();
    transform3d.translate3d(1.0, 2.0, 3.0);
    transform3d.rotate_about_vector(&Vector3dF::new(4.0, 5.0, 6.0), 70.0);
    transform3d.scale3d(7.0, 8.0, 9.0);
    transform3d.skew(30.0, 70.0);
    let point_3f = Point3F::new(14.0, 15.0, 16.0);
    let transformed_point_3f = transform3d.map_point3d(point_3f);
    let reverted_point_3f = transform3d.inverse_map_point3d(transformed_point_3f);
    assert!(reverted_point_3f.is_some());
    assert!(points_are_nearly_equal(
        reverted_point_3f.unwrap_or_default(),
        point_3f
    ));
    transform = Transform::make_translation(10.0, 20.0) * Transform::make_scale(3.0, 4.0);
    assert_eq!(
        PointF::new(47.5, 158.0),
        transform.map_point(PointF::new(12.5, 34.5))
    );
    assert_eq!(
        Point3F::new(47.5, 158.0, 56.5),
        transform.map_point3d(Point3F::new(12.5, 34.5, 56.5))
    );
    transform.ensure_full_matrix_for_testing();
    assert_eq!(
        PointF::new(47.5, 158.0),
        transform.map_point(PointF::new(12.5, 34.5))
    );
    assert_eq!(
        Point3F::new(47.5, 158.0, 56.5),
        transform.map_point3d(Point3F::new(12.5, 34.5, 56.5))
    );
}

#[test]
fn x_form_test_map_vector() {
    let mut transform = Transform::default();
    transform.scale3d(3.0, 4.0, 5.0);
    let vector = Vector3dF::new(12.5, 34.5, 56.5);
    let mut expected = Vector3dF::new(37.5, 138.0, 282.5);
    assert_eq!(expected, transform.map_vector(vector));
    transform.translate3d(1.25, 2.75, 3.875);
    assert_eq!(expected, transform.map_vector(vector));
    transform.set_rc(3, 0, 0.5);
    transform.set_rc(3, 1, 2.5);
    transform.set_rc(3, 2, 4.5);
    transform.set_rc(3, 3, 8.5);
    assert_eq!(expected, transform.map_vector(vector));
    transform = Transform::make_translation(10.0, 20.0) * Transform::make_scale(3.0, 4.0);
    expected.set_z(vector.z());
    assert_eq!(expected, transform.map_vector(vector));
    transform.ensure_full_matrix_for_testing();
    assert_eq!(expected, transform.map_vector(vector));
}

#[test]
fn x_form_test_pre_concat_axis_transform2d() {
    let t = rm([
        2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0,
    ]);
    let axis = AxisTransform2d::from_scale_and_translation(
        Vector2dF::new(10.0, 20.0),
        Vector2dF::new(100.0, 200.0),
    );
    let axis_full = Transform::make_translation(100.0, 200.0) * Transform::make_scale(10.0, 20.0);
    let mut t_a = t;
    let mut t1 = t;
    t_a.pre_concat_axis(&axis);
    t1.pre_concat(&axis_full);
    assert_eq!(t_a, t1);
}

#[test]
fn x_form_test_post_concat_axis_transform2d() {
    let t = rm([
        2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0,
    ]);
    let axis = AxisTransform2d::from_scale_and_translation(
        Vector2dF::new(10.0, 20.0),
        Vector2dF::new(100.0, 200.0),
    );
    let axis_full = Transform::make_translation(100.0, 200.0) * Transform::make_scale(10.0, 20.0);
    let mut t_a = t;
    let mut t1 = t;
    t_a.post_concat_axis(&axis);
    t1.post_concat(&axis_full);
    assert_eq!(t_a, t1);
}

#[test]
fn x_form_test_clamp_output() {
    let entries: [[f64; 2]; 6] = [
        [f32::MAX as f64, f64::INFINITY],
        [1.0, f64::INFINITY],
        [-1.0, f64::INFINITY],
        [1.0, f64::NEG_INFINITY],
        [f32::MAX as f64, f32::MAX as f64],
        [f32::MIN as f64, f64::NEG_INFINITY],
    ];
    for entry in &entries {
        let mv = entry[0] as f32;
        let factor = entry[1] as f32;
        let is_valid_point = |p: PointF| p.x().is_finite() && p.y().is_finite();
        let is_valid_point3 =
            |p: Point3F| p.x().is_finite() && p.y().is_finite() && p.z().is_finite();
        let is_valid_vector2 = |v: Vector2dF| v.x().is_finite() && v.y().is_finite();
        let is_valid_vector3 =
            |v: Vector3dF| v.x().is_finite() && v.y().is_finite() && v.z().is_finite();
        let is_valid_rect = |r: RectF| {
            is_valid_point(*r.origin()) && r.width().is_finite() && r.height().is_finite()
        };
        let test = |m: &Transform| {
            let p = m.map_point(PointF::new(factor, factor));
            assert!(is_valid_point(p), "{:?}", p);
            let p3 = m.map_point3d(Point3F::new(factor, factor, factor));
            assert!(is_valid_point3(p3), "{:?}", p3);
            let r = m.map_rect(RectF::from_xywh(factor, factor, factor, factor));
            assert!(is_valid_rect(r), "{:?}", r);
            let v3 = m.map_vector(Vector3dF::new(factor, factor, factor));
            assert!(is_valid_vector3(v3), "{:?}", v3);
            let mut v4 = [factor, factor, factor, factor];
            m.transform_vector4(&mut v4);
            assert!(v4.iter().all(|val| val.is_finite()));
            let v2 = m.to_2d_translation();
            assert!(is_valid_vector2(v2), "{:?}", v2);
            let v2 = m.to_2d_scale();
            assert!(is_valid_vector2(v2), "{:?}", v2);
            let v3 = m.to_3d_translation();
            assert!(is_valid_vector3(v3), "{:?}", v3);
        };
        test(&cm([
            mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64,
            mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64, mv as f64,
        ]));
        test(&Transform::make_translation(mv, mv));
    }
}

/// `kProjectionClampedBigNumber`: `1 << (digits(float) - 1)`.
const K_PROJECTION_CLAMPED_BIG_NUMBER: f32 = 8388608.0;

/// `ProjectPoint(p)` without the optional `clamped` out-parameter.
fn project_point_unclamped(t: &Transform, p: PointF) -> PointF {
    let mut clamped = false;
    t.project_point(p, &mut clamped)
}

fn projection_transform(t: &Transform) -> Transform {
    let mut flat = t.get_checked_inverse();
    flat.flatten();
    flat.get_checked_inverse()
}

#[test]
fn x_form_test_project_point() {
    let mut transform = Transform::default();
    let p = PointF::new(1.25, -3.5);
    let mut clamped = true;
    assert_eq!(p, project_point_unclamped(&transform, p));
    assert_eq!(p, transform.project_point(p, &mut clamped));
    assert!(!clamped);
    assert_eq!(p, transform.map_point(p));
    transform = Transform::make_translation(10.0, 20.0) * Transform::make_scale(3.0, 4.0);
    clamped = true;
    let mut projected = transform.project_point(p, &mut clamped);
    assert_eq!(PointF::new(13.75, 6.0), projected);
    assert!(!clamped);
    assert_eq!(projected, transform.map_point(p));
    clamped = true;
    transform.ensure_full_matrix_for_testing();
    assert_eq!(projected, transform.project_point(p, &mut clamped));
    assert!(!clamped);
    assert_eq!(projected, transform.map_point(p));
    transform.set_rc(2, 2, 0.0);
    clamped = true;
    projected = transform.project_point(p, &mut clamped);
    assert_eq!(PointF::default(), projected);
    assert!(clamped);
    assert_eq!(PointF::new(13.75, 6.0), transform.map_point(p));
    transform.make_identity();
    transform.rotate_about_y_axis(60.0);
    clamped = true;
    projected = transform.project_point(p, &mut clamped);
    assert_eq!(PointF::new(2.5, -3.5), projected);
    assert!(!clamped);
    assert_eq!(PointF::new(0.625, -3.5), transform.map_point(p));
    assert_eq!(projected, projection_transform(&transform).map_point(p));
    assert_eq!(
        projected,
        project_point_unclamped(&projection_transform(&transform), p)
    );
    transform.apply_perspective_depth(10.0);
    clamped = true;
    projected = transform.project_point(p, &mut clamped);
    assert_pointf_float_near(PointF::new(3.19, -4.47), projected, 0.01);
    assert!(!clamped);
    assert_eq!(PointF::new(0.625, -3.5), transform.map_point(p));
    assert_pointf_float_near(
        projected,
        projection_transform(&transform).map_point(p),
        1e-5,
    );
    assert_pointf_float_near(
        projected,
        project_point_unclamped(&projection_transform(&transform), p),
        1e-5,
    );
    transform.apply_perspective_depth(2.0);
    clamped = false;
    projected = transform.project_point(p, &mut clamped);
    assert!(clamped);
    assert_eq!(projected.x(), K_PROJECTION_CLAMPED_BIG_NUMBER);
    assert_eq!(projected.y(), -K_PROJECTION_CLAMPED_BIG_NUMBER);
    assert_eq!(PointF::new(0.625, -3.5), transform.map_point(p));
    assert_pointf_float_near(
        PointF::new(-8.36014, 11.7042),
        projection_transform(&transform).map_point(p),
        1e-5,
    );
    assert_pointf_float_near(
        projected,
        project_point_unclamped(&projection_transform(&transform), p),
        1e-5,
    );
}

#[test]
fn x_form_test_project_quad() {
    let mut transform = Transform::make_translation(3.25, 7.75);
    let mut q = QuadF::new(
        PointF::new(1.25, 2.5),
        PointF::new(3.75, 4.0),
        PointF::new(23.0, 45.0),
        PointF::new(12.0, 67.0),
    );
    assert_eq!(
        QuadF::new(
            PointF::new(4.5, 10.25),
            PointF::new(7.0, 11.75),
            PointF::new(26.25, 52.75),
            PointF::new(15.25, 74.75),
        ),
        transform.project_quad(q)
    );
    transform.set_rc(2, 2, 0.0);
    assert_eq!(QuadF::default(), transform.project_quad(q));
    transform.make_identity();
    transform.rotate_about_y_axis(60.0);
    assert_eq!(
        QuadF::new(
            PointF::new(2.5, 2.5),
            PointF::new(7.5, 4.0),
            PointF::new(46.0, 45.0),
            PointF::new(24.0, 67.0),
        ),
        transform.project_quad(q)
    );
    transform.apply_perspective_depth(2.0);
    assert_eq!(QuadF::default(), transform.project_quad(q));
    q.set_p1(PointF::new(-1.25, -2.5));
    q.set_p2(PointF::new(-3.75, 4.0));
    q.set_p3(PointF::new(23.0, -45.0));
    let q1 = transform.project_quad(q);
    assert_pointf_float_near(PointF::new(-1.2, -1.2), q1.p1(), 0.01);
    assert_pointf_float_near(PointF::new(-1.77, 0.94), q1.p2(), 0.01);
    assert_eq!(q1.p3().x(), K_PROJECTION_CLAMPED_BIG_NUMBER);
    assert_eq!(q1.p3().y(), -K_PROJECTION_CLAMPED_BIG_NUMBER);
    assert_eq!(q1.p4().x(), K_PROJECTION_CLAMPED_BIG_NUMBER);
    assert_eq!(q1.p4().y(), K_PROJECTION_CLAMPED_BIG_NUMBER);
}

#[test]
fn x_form_test_to_string() {
    let zeros = cm([0.0; 16]);
    assert_eq!(
        "[ 0 0 0 0\n  0 0 0 0\n  0 0 0 0\n  0 0 0 0 ]\n",
        zeros.to_string_cc()
    );
    assert_eq!(
        "[ 0 0 0 0\n  0 0 0 0\n  0 0 0 0\n  0 0 0 0 ]\n(degenerate)",
        zeros.to_decomposed_string()
    );
    let identity = Transform::default();
    assert_eq!(
        "[ 1 0 0 0\n  0 1 0 0\n  0 0 1 0\n  0 0 0 1 ]\n",
        identity.to_string_cc()
    );
    assert_eq!("identity", identity.to_decomposed_string());
    let mut translation = Transform::default();
    translation.translate3d(3.0, 5.0, 7.0);
    assert_eq!(
        "[ 1 0 0 3\n  0 1 0 5\n  0 0 1 7\n  0 0 0 1 ]\n",
        translation.to_string_cc()
    );
    assert_eq!("translate: 3,5,7", translation.to_decomposed_string());
    let transform = cm([
        1.1,
        2.2,
        3.3,
        4.4,
        5.5,
        6.6,
        7.7,
        8.8,
        1e20,
        1e-20,
        1.0 / 3.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]);
    assert_eq!(
        concat!(
            "[ 1.1 5.5 1e+20 0\n  2.2 6.6 1e-20 0\n  3.3 7.7 0.333333 0\n",
            "  4.4 8.8 0 1 ]\n"
        ),
        transform.to_string_cc()
    );
    assert_eq!(
        concat!(
            "translate: +0 +0 +0\n",
            "scale: -4.11582 -2.88048 -4.08248e+19\n",
            "skew: +3.87836 +0.654654 +2.13809\n",
            "perspective: -6.66667e-21 -1 +2 +1\n",
            "quaternion: -0.582925 +0.603592 +0.518949 +0.162997\n"
        ),
        transform.to_decomposed_string()
    );
}

#[test]
fn x_form_test_is2d_proportional_upscale_and_or2d_translation() {
    let mut transform = Transform::default();
    assert!(transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.translate(10.0, 0.0);
    assert!(transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.scale_uniform(1.3);
    assert!(transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.translate(0.0, -20.0);
    transform.scale_uniform(1.7);
    assert!(transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.scale_uniform(0.99);
    assert!(!transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.translate3d(0.0, 0.0, 1.0);
    assert!(!transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.rotate(40.0);
    assert!(!transform.is_2d_proportional_upscale_and_or_2d_translation());
    transform.make_identity();
    transform.skew_x(30.0);
    assert!(!transform.is_2d_proportional_upscale_and_or_2d_translation());
}

#[test]
fn x_form_test_creates3d() {
    assert!(!Transform::default().creates3d());
    assert!(!Transform::make_translation(1.0, 2.0).creates3d());
    let mut transform = Transform::default();
    transform.apply_perspective_depth(100.0);
    assert!(!transform.creates3d());
    transform.scale3d(2.0, 3.0, 4.0);
    assert!(!transform.creates3d());
    transform.translate3d(1.0, 2.0, 3.0);
    assert!(transform.creates3d());
    transform.make_identity();
    transform.rotate_about_y_axis(20.0);
    assert!(transform.creates3d());
}

#[test]
fn x_form_test_apply_transform_origin() {
    let mut transform = Transform::default();
    transform.scale3d(2.0, 3.0, 4.0);
    assert_eq!(
        Point3F::new(0.0, 0.0, 0.0),
        transform.map_point3d(Point3F::new(0.0, 0.0, 0.0))
    );
    assert_eq!(
        Point3F::new(2.0, 3.0, -4.0),
        transform.map_point3d(Point3F::new(1.0, 1.0, -1.0))
    );
    transform.apply_transform_origin(1.0, 2.0, 3.0);
    assert_eq!(
        Point3F::new(1.0, 2.0, 3.0),
        transform.map_point3d(Point3F::new(1.0, 2.0, 3.0))
    );
    assert_eq!(
        Point3F::new(-1.0, -4.0, -9.0),
        transform.map_point3d(Point3F::new(0.0, 0.0, 0.0))
    );
    transform = get_test_matrix1();
    let origin = Vector3dF::new(5.0, 6.0, 7.0);
    let mut with_origin = transform;
    let p = Point3F::new(41.0, 43.0, 47.0);
    with_origin.apply_transform_origin(origin.x(), origin.y(), origin.z());
    assert_point3f_float_equal(
        transform.map_point3d(p - origin) + origin,
        with_origin.map_point3d(p),
    );
}

#[test]
fn x_form_test_zoom() {
    let transform = get_test_matrix1();
    let mut zoomed = transform;
    zoomed.zoom(2.0);
    let p = Point3F::new(41.0, 43.0, 47.0);
    let mut expected = p;
    expected = scale3(expected, 0.5, 0.5, 0.5);
    expected = transform.map_point3d(expected);
    expected = scale3(expected, 2.0, 2.0, 2.0);
    assert_point3f_float_equal(expected, zoomed.map_point3d(p));
}

#[test]
fn x_form_test_approximately_equal() {
    assert!(Transform::default().approximately_equal(&Transform::default()));
    assert!(Transform::default().approximately_equal_abs(&Transform::default(), 0.0));
    assert!(get_test_matrix1().approximately_equal(&get_test_matrix1()));
    assert!(get_test_matrix1().approximately_equal_abs(&get_test_matrix1(), 0.0));
    let mut t1 = Transform::make_translation(0.9, -0.9);
    let t2 = Transform::make_scale(1.099, 0.901);
    assert!(t1.approximately_equal(&t2));
    assert!(!t1.approximately_equal_with(&t2, 0.8, 0.2, 0.0));
    assert!(!t1.approximately_equal_with(&t2, 1.0, 0.01, 0.0));
    assert!(!t1.approximately_equal_with(&t2, 1.0, 0.01, 0.05));
    assert!(t1.approximately_equal_with(&t2, 1.0, 0.2, 1.0));
    assert!(t1.approximately_equal_with(&t2, 1.0, 0.2, 0.1));
    for r in 0..4 {
        for c in 0..4 {
            t1 = Transform::default();
            t1.set_rc(r, c, t1.rc(r, c) + 0.25);
            assert!(t1.approximately_equal_abs(&Transform::default(), 0.25));
            assert!(!t1.approximately_equal_abs(&Transform::default(), 0.24));
        }
    }
}

#[test]
fn x_form_test_verify_is_scale_or_translation() {
    assert!(Transform::default().is_scale_or_translation());
    assert!(Transform::make_scale(2.0, 3.0).is_scale_or_translation());
    assert!(Transform::make_translation(4.0, 5.0).is_scale_or_translation());
    assert!(
        (Transform::make_translation(4.0, 5.0) * Transform::make_scale(2.0, 3.0))
            .is_scale_or_translation()
    );
    let mut a = get_test_matrix1();
    assert!(!a.is_scale_or_translation());
    a.make_identity();
    assert!(a.is_scale_or_translation());
    // Only the diagonal of the 3x3 block and the translation column survive.
    for row in 0..4 {
        for col in 0..4 {
            a.make_identity();
            a.set_rc(row, col, 2.0);
            let expected = row < 3 && (row == col || col == 3);
            assert_eq!(expected, a.is_scale_or_translation(), "row {row} col {col}");
        }
    }
}

#[test]
fn x_form_test_to2d_scale() {
    let mut t = Transform::default();
    assert!(t.is_scale2d());
    assert_eq!(Vector2dF::new(1.0, 1.0), t.to_2d_scale());
    t.scale(2.5, 3.75);
    assert!(t.is_scale2d());
    assert_eq!(Vector2dF::new(2.5, 3.75), t.to_2d_scale());
    t.ensure_full_matrix_for_testing();
    assert!(t.is_scale2d());
    assert_eq!(Vector2dF::new(2.5, 3.75), t.to_2d_scale());
    t.scale3d(3.0, 4.0, 5.0);
    assert!(!t.is_scale2d());
    assert_eq!(Vector2dF::new(7.5, 15.0), t.to_2d_scale());
    for row in 0..4 {
        for col in 0..4 {
            t.make_identity();
            t.set_rc(row, col, 100.0);
            let is_scale_2d = row == col && (row == 0 || row == 1);
            assert_eq!(is_scale_2d, t.is_scale2d(), "row={row} col={col}");
        }
    }
}

#[test]
fn x_form_test_flatten() {
    let mut a = get_test_matrix1();
    assert!(!a.is_flat());
    a.flatten();
    expect_row_eq!(0, 10.0, 14.0, 0.0, 22.0, a);
    expect_row_eq!(1, 11.0, 15.0, 0.0, 23.0, a);
    expect_row_eq!(2, 0.0, 0.0, 1.0, 0.0, a);
    expect_row_eq!(3, 13.0, 17.0, 0.0, 25.0, a);
    assert!(a.is_flat());
}

#[test]
fn x_form_test_is_flat() {
    let mut transform = get_test_matrix1();
    assert!(!transform.is_flat());
    transform.set_rc(0, 2, 0.0);
    transform.set_rc(1, 2, 0.0);
    transform.set_rc(2, 2, 1.0);
    transform.set_rc(3, 2, 0.0);
    assert!(!transform.is_flat());
    transform.set_rc(2, 0, 0.0);
    transform.set_rc(2, 1, 0.0);
    transform.set_rc(2, 3, 0.0);
    assert!(transform.is_flat());
}

/// `AssertTransformFloatEqual`.
pub fn assert_transform_float_equal(lhs: &Transform, rhs: &Transform) {
    for row in 0..4 {
        for col in 0..4 {
            assert!(
                float_almost_equal(lhs.rc(row, col) as f32, rhs.rc(row, col) as f32),
                "transforms differ at row {row} col {col}: {lhs:?} vs {rhs:?}"
            );
        }
    }
}

/// `AssertTransformFloatNear`.
pub fn assert_transform_float_near(lhs: &Transform, rhs: &Transform, abs_error: f32) {
    for row in 0..4 {
        for col in 0..4 {
            assert!(
                float_near(lhs.rc(row, col) as f32, rhs.rc(row, col) as f32, abs_error),
                "transforms differ at row {row} col {col}: {lhs:?} vs {rhs:?}"
            );
        }
    }
}

/// `AssertQuaternionFloatNear`.
pub fn assert_quaternion_float_near(lhs: &Quaternion, rhs: &Quaternion, abs_error: f32) {
    assert!(
        float_near(lhs.x() as f32, rhs.x() as f32, abs_error)
            && float_near(lhs.y() as f32, rhs.y() as f32, abs_error)
            && float_near(lhs.z() as f32, rhs.z() as f32, abs_error)
            && float_near(lhs.w() as f32, rhs.w() as f32, abs_error),
        "quaternions differ by more than {abs_error}: {lhs:?} vs {rhs:?}"
    );
}

/// `AssertPointFloatEqual`.
pub fn assert_point_float_equal(lhs: PointF, rhs: PointF) {
    assert!(
        float_almost_equal(lhs.x(), rhs.x()) && float_almost_equal(lhs.y(), rhs.y()),
        "points differ: {lhs:?} vs {rhs:?}"
    );
}

/// `EXPECT_FLOAT_EQ`: the two values are equal as floats, within four units in
/// the last place.
pub fn assert_float_eq(expected: impl Into<f64>, actual: impl Into<f64>) {
    let (e, a) = (expected.into() as f32, actual.into() as f32);
    assert!(float_almost_equal(e, a), "expected {e} but got {a}");
}

/// `EXPECT_NEAR`: the difference of the two doubles is at most `abs_error`.
pub fn assert_near(expected: impl Into<f64>, actual: impl Into<f64>, abs_error: impl Into<f64>) {
    let (e, a, err) = (expected.into(), actual.into(), abs_error.into());
    assert!(
        (e - a).abs() <= err,
        "expected {e} but got {a}, error {err}"
    );
}

/// `AssertPointFloatNear`.
pub fn assert_pointf_float_near(lhs: PointF, rhs: PointF, abs_error: f32) {
    assert!(
        float_near(lhs.x(), rhs.x(), abs_error) && float_near(lhs.y(), rhs.y(), abs_error),
        "points differ by more than {abs_error}: {lhs:?} vs {rhs:?}"
    );
}

/// `AssertPoint3FloatEqual`.
pub fn assert_point3f_float_equal(lhs: Point3F, rhs: Point3F) {
    assert!(
        float_almost_equal(lhs.x(), rhs.x())
            && float_almost_equal(lhs.y(), rhs.y())
            && float_almost_equal(lhs.z(), rhs.z()),
        "points differ: {lhs:?} vs {rhs:?}"
    );
}

/// `AssertPoint3FloatNear`.
pub fn assert_point3f_float_near(lhs: Point3F, rhs: Point3F, abs_error: f32) {
    assert!(
        float_near(lhs.x(), rhs.x(), abs_error)
            && float_near(lhs.y(), rhs.y(), abs_error)
            && float_near(lhs.z(), rhs.z(), abs_error),
        "points differ by more than {abs_error}: {lhs:?} vs {rhs:?}"
    );
}

pub fn float_near(a: f32, b: f32, abs_error: f32) -> bool {
    (a - b).abs() <= abs_error
}
