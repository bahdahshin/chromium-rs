// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/point_f_unittest.cc`.

use ui_gfx_s1::geometry::point_conversions::to_rounded_point;
use ui_gfx_s1::geometry::point_f::transpose_point;
use ui_gfx_s1::geometry::{Point, PointF};
use ui_gfx_s2::geometry::point_f::{scale_point, scale_point_uniform, PointFCc};

#[test]
fn point_to_point_f() {
    // Check that explicit conversion from integer to float compiles.
    let a = Point::new(10, 20);
    let b = PointF::from(a);
    assert_eq!(a.x() as f32, b.x());
    assert_eq!(a.y() as f32, b.y());
}

#[test]
fn is_origin() {
    assert!(!PointF::new(0.1, 0.0).is_origin());
    assert!(!PointF::new(0.0, 0.1).is_origin());
    assert!(!PointF::new(0.1, 2.0).is_origin());
    assert!(!PointF::new(-0.1, 0.0).is_origin());
    assert!(!PointF::new(0.0, -0.1).is_origin());
    assert!(!PointF::new(-0.1, -2.0).is_origin());
    assert!(PointF::new(0.0, 0.0).is_origin());
}

#[test]
fn to_rounded_point_test() {
    assert_eq!(Point::new(0, 0), to_rounded_point(PointF::new(0.0, 0.0)));
    assert_eq!(
        Point::new(0, 0),
        to_rounded_point(PointF::new(0.0001, 0.0001))
    );
    assert_eq!(
        Point::new(0, 0),
        to_rounded_point(PointF::new(0.4999, 0.4999))
    );
    assert_eq!(Point::new(1, 1), to_rounded_point(PointF::new(0.5, 0.5)));
    assert_eq!(
        Point::new(1, 1),
        to_rounded_point(PointF::new(0.9999, 0.9999))
    );
    assert_eq!(
        Point::new(10, 10),
        to_rounded_point(PointF::new(10.0, 10.0))
    );
    assert_eq!(
        Point::new(10, 10),
        to_rounded_point(PointF::new(10.0001, 10.0001))
    );
    assert_eq!(
        Point::new(10, 10),
        to_rounded_point(PointF::new(10.4999, 10.4999))
    );
    assert_eq!(
        Point::new(11, 11),
        to_rounded_point(PointF::new(10.5, 10.5))
    );
    assert_eq!(
        Point::new(11, 11),
        to_rounded_point(PointF::new(10.9999, 10.9999))
    );
    assert_eq!(
        Point::new(-10, -10),
        to_rounded_point(PointF::new(-10.0, -10.0))
    );
    assert_eq!(
        Point::new(-10, -10),
        to_rounded_point(PointF::new(-10.0001, -10.0001))
    );
    assert_eq!(
        Point::new(-10, -10),
        to_rounded_point(PointF::new(-10.4999, -10.4999))
    );
    assert_eq!(
        Point::new(-11, -11),
        to_rounded_point(PointF::new(-10.5, -10.5))
    );
    assert_eq!(
        Point::new(-11, -11),
        to_rounded_point(PointF::new(-10.9999, -10.9999))
    );
}

#[test]
fn scale() {
    assert_eq!(
        PointF::new(2.0, -2.0),
        scale_point(&PointF::new(1.0, -1.0), 2.0, 2.0)
    );
    assert_eq!(
        PointF::new(2.0, -2.0),
        scale_point_uniform(&PointF::new(1.0, -1.0), 2.0)
    );
    let mut zero = PointF::default();
    let mut one = PointF::new(1.0, -1.0);
    zero.scale(2.0);
    zero.scale_xy(3.0, 1.5);
    one.scale(2.0);
    one.scale_xy(3.0, 1.5);
    assert_eq!(PointF::default(), zero);
    assert_eq!(PointF::new(6.0, -3.0), one);
}

#[test]
fn set_to_min_max() {
    let mut a = PointF::new(3.5, 5.5);
    assert_eq!(PointF::new(3.5, 5.5), a);
    a.set_to_max(&PointF::new(2.5, 4.5));
    assert_eq!(PointF::new(3.5, 5.5), a);
    a.set_to_max(&PointF::new(3.5, 5.5));
    assert_eq!(PointF::new(3.5, 5.5), a);
    a.set_to_max(&PointF::new(4.5, 2.5));
    assert_eq!(PointF::new(4.5, 5.5), a);
    a.set_to_max(&PointF::new(8.5, 10.5));
    assert_eq!(PointF::new(8.5, 10.5), a);
    a.set_to_min(&PointF::new(9.5, 11.5));
    assert_eq!(PointF::new(8.5, 10.5), a);
    a.set_to_min(&PointF::new(8.5, 10.5));
    assert_eq!(PointF::new(8.5, 10.5), a);
    a.set_to_min(&PointF::new(11.5, 9.5));
    assert_eq!(PointF::new(8.5, 9.5), a);
    a.set_to_min(&PointF::new(7.5, 11.5));
    assert_eq!(PointF::new(7.5, 9.5), a);
    a.set_to_min(&PointF::new(3.5, 5.5));
    assert_eq!(PointF::new(3.5, 5.5), a);
}

#[test]
fn is_within_distance() {
    let mut pt = PointF::new(10.0, 10.0);
    assert!(pt.is_within_distance(&PointF::new(10.0, 10.0), 0.0000000000001));
    assert!(!pt.is_within_distance(&PointF::new(8.0, 8.0), 1.0));

    pt = PointF::new(-10.0, -10.0);
    assert!(!pt.is_within_distance(&PointF::new(10.0, 10.0), 10.0));
    assert!(pt.is_within_distance(&PointF::new(-9.9988, -10.0013), 0.0017689));

    pt = PointF::new(f32::MAX, f32::MAX);
    assert!(!pt.is_within_distance(&PointF::new(f32::MIN_POSITIVE, f32::MIN_POSITIVE), 100.0));
}

#[test]
fn transpose() {
    let mut p = PointF::new(-1.5, 2.5);
    assert_eq!(PointF::new(2.5, -1.5), transpose_point(p));
    p.transpose();
    assert_eq!(PointF::new(2.5, -1.5), p);
}

#[test]
fn to_string() {
    assert_eq!("1,2", PointF::new(1.0, 2.0).to_string_cc());
    assert_eq!("1.03125,2.5", PointF::new(1.03125, 2.5).to_string_cc());
}
