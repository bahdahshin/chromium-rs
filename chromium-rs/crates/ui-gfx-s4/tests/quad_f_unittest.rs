// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/quad_f_unittest.cc`.

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::{bounding_rect, RectF};
use ui_gfx_s4::geometry::quad_f::QuadF;
use ui_gfx_s4::geometry::transform::Transform;

fn p(x: f32, y: f32) -> PointF {
    PointF::new(x, y)
}

fn r(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF::from_xywh(x, y, width, height)
}

fn q(p1: PointF, p2: PointF, p3: PointF, p4: PointF) -> QuadF {
    QuadF::new(p1, p2, p3, p4)
}

#[test]
fn construction() {
    // Verify constructors.
    let a = p(1.0, 1.0);
    let b = p(2.0, 1.0);
    let c = p(2.0, 2.0);
    let d = p(1.0, 2.0);
    let e = PointF::default();
    let q1_default = QuadF::default();
    let q2 = q(e, e, e, e);
    let mut q3 = q(a, b, c, d);
    let q4 = QuadF::from_rect(&bounding_rect(&a, &c));
    assert_eq!(q1_default, q2);
    assert_eq!(q3, q4);
    // Verify getters.
    assert_eq!(q3.p1(), a);
    assert_eq!(q3.p2(), b);
    assert_eq!(q3.p3(), c);
    assert_eq!(q3.p4(), d);
    // Verify setters.
    q3.set_p1(b);
    q3.set_p2(c);
    q3.set_p3(d);
    q3.set_p4(a);
    assert_eq!(q3.p1(), b);
    assert_eq!(q3.p2(), c);
    assert_eq!(q3.p3(), d);
    assert_eq!(q3.p4(), a);
    // Verify operator=(Rect)
    let mut q1 = q1_default;
    assert_ne!(q1, q4);
    q1.set_rect(&bounding_rect(&a, &c));
    assert_eq!(q1, q4);
    // Verify operator=(Quad)
    assert_ne!(q1, q3);
    q1 = q3;
    assert_eq!(q1, q3);
}

#[test]
fn adding_vectors() {
    let a = p(1.0, 1.0);
    let b = p(2.0, 1.0);
    let c = p(2.0, 2.0);
    let d = p(1.0, 2.0);
    let v = Vector2dF::new(3.5, -2.5);
    let mut q1 = q(a, b, c, d);
    let added = q1 + v;
    q1.add_vector(v);
    let expected1 = q(p(4.5, -1.5), p(5.5, -1.5), p(5.5, -0.5), p(4.5, -0.5));
    assert_eq!(expected1, added);
    assert_eq!(expected1, q1);
    let mut q2 = q(a, b, c, d);
    let subtracted = q2 - v;
    q2.subtract_vector(v);
    let expected2 = q(p(-2.5, 3.5), p(-1.5, 3.5), p(-1.5, 4.5), p(-2.5, 4.5));
    assert_eq!(expected2, subtracted);
    assert_eq!(expected2, q2);
    let mut q3 = q(a, b, c, d);
    q3.add_vector(v);
    q3.subtract_vector(v);
    assert_eq!(q(a, b, c, d), q3);
    assert_eq!(q3, q3 + v - v);
}

#[test]
fn is_rectilinear() {
    let a = p(1.0, 1.0);
    let b = p(2.0, 1.0);
    let c = p(2.0, 2.0);
    let d = p(1.0, 2.0);
    let v = Vector2dF::new(3.5, -2.5);
    assert!(QuadF::default().is_rectilinear());
    assert!(q(a, b, c, d).is_rectilinear());
    assert!((q(a, b, c, d) + v).is_rectilinear());
    let epsilon = f32::EPSILON;
    let a2 = p(1.0 + epsilon / 2.0, 1.0 + epsilon / 2.0);
    let b2 = p(2.0 + epsilon / 2.0, 1.0 + epsilon / 2.0);
    let c2 = p(2.0 + epsilon / 2.0, 2.0 + epsilon / 2.0);
    let d2 = p(1.0 + epsilon / 2.0, 2.0 + epsilon / 2.0);
    assert!(q(a2, b, c, d).is_rectilinear());
    assert!((q(a2, b, c, d) + v).is_rectilinear());
    assert!(q(a, b2, c, d).is_rectilinear());
    assert!((q(a, b2, c, d) + v).is_rectilinear());
    assert!(q(a, b, c2, d).is_rectilinear());
    assert!((q(a, b, c2, d) + v).is_rectilinear());
    assert!(q(a, b, c, d2).is_rectilinear());
    assert!((q(a, b, c, d2) + v).is_rectilinear());

    let tests = [
        (
            p(1.0, 1.00001),
            p(2.0, 1.00001),
            p(2.0, 2.00001),
            p(1.0, 2.00001),
        ),
        (
            p(1.00001, 1.0),
            p(2.00001, 1.0),
            p(2.00001, 2.0),
            p(1.00001, 2.0),
        ),
        (
            p(1.00001, 1.00001),
            p(2.00001, 1.00001),
            p(2.00001, 2.00001),
            p(1.00001, 2.00001),
        ),
        (
            p(1.0, 0.99999),
            p(2.0, 0.99999),
            p(2.0, 1.99999),
            p(1.0, 1.99999),
        ),
        (
            p(0.99999, 1.0),
            p(1.99999, 1.0),
            p(1.99999, 2.0),
            p(0.99999, 2.0),
        ),
        (
            p(0.99999, 0.99999),
            p(1.99999, 0.99999),
            p(1.99999, 1.99999),
            p(0.99999, 1.99999),
        ),
    ];
    for (a_off, b_off, c_off, d_off) in tests {
        assert!(!q(a_off, b, c, d).is_rectilinear());
        assert!(!(q(a_off, b, c, d) + v).is_rectilinear());
        assert!(!q(a, b_off, c, d).is_rectilinear());
        assert!(!(q(a, b_off, c, d) + v).is_rectilinear());
        assert!(!q(a, b, c_off, d).is_rectilinear());
        assert!(!(q(a, b, c_off, d) + v).is_rectilinear());
        assert!(!q(a, b, c, d_off).is_rectilinear());
        assert!(!(q(a, b, c, d_off) + v).is_rectilinear());
        assert!(!q(a_off, b, c_off, d).is_rectilinear());
        assert!(!(q(a_off, b, c_off, d) + v).is_rectilinear());
        assert!(!q(a, b_off, c, d_off).is_rectilinear());
        assert!(!(q(a, b_off, c, d_off) + v).is_rectilinear());
        assert!(!q(a, b_off, c_off, d_off).is_rectilinear());
        assert!(!(q(a, b_off, c_off, d_off) + v).is_rectilinear());
        assert!(!q(a_off, b, c_off, d_off).is_rectilinear());
        assert!(!(q(a_off, b, c_off, d_off) + v).is_rectilinear());
        assert!(!q(a_off, b_off, c, d_off).is_rectilinear());
        assert!(!(q(a_off, b_off, c, d_off) + v).is_rectilinear());
        assert!(!q(a_off, b_off, c_off, d).is_rectilinear());
        assert!(!(q(a_off, b_off, c_off, d) + v).is_rectilinear());
        assert!(q(a_off, b_off, c_off, d_off).is_rectilinear());
        assert!((q(a_off, b_off, c_off, d_off) + v).is_rectilinear());
    }
}

#[test]
fn is_rectilinear_for_mapped_quad() {
    let mut rectilinear_trans = [Transform::default(); 8];
    rectilinear_trans[1].rotate(90.0);
    rectilinear_trans[2].rotate(180.0);
    rectilinear_trans[3].rotate(270.0);
    rectilinear_trans[4].skew(0.00000000001, 0.0);
    rectilinear_trans[5].skew(0.0, 0.00000000001);
    rectilinear_trans[6].scale(0.00001, 0.00001);
    rectilinear_trans[6].rotate(180.0);
    rectilinear_trans[7].scale(100000.0, 100000.0);
    rectilinear_trans[7].rotate(180.0);
    let original = QuadF::from_rect(&r(0.01010101, 0.01010101, 100.010_1, 100.010_1));
    for (i, trans) in rectilinear_trans.iter().enumerate() {
        let quad = trans.map_quad(original);
        assert!(quad.is_rectilinear(), "case {i}");
    }

    let mut non_rectilinear_trans = [Transform::default(); 10];
    non_rectilinear_trans[0].rotate(359.9999);
    non_rectilinear_trans[1].rotate(0.0000001);
    non_rectilinear_trans[2].rotate(89.9999);
    non_rectilinear_trans[3].rotate(90.00001);
    non_rectilinear_trans[4].rotate(179.9999);
    non_rectilinear_trans[5].rotate(180.00001);
    non_rectilinear_trans[6].rotate(269.9999);
    non_rectilinear_trans[7].rotate(270.0001);
    non_rectilinear_trans[8].skew(0.00001, 0.0);
    non_rectilinear_trans[9].skew(0.0, 0.00001);
    for (i, trans) in non_rectilinear_trans.iter().enumerate() {
        let quad = trans.map_quad(original);
        assert!(!quad.is_rectilinear(), "case {i}");
    }
}

#[test]
fn is_counter_clockwise() {
    let a1 = p(1.0, 1.0);
    let b1 = p(2.0, 1.0);
    let c1 = p(2.0, 2.0);
    let d1 = p(1.0, 2.0);
    assert!(!q(a1, b1, c1, d1).is_counter_clockwise());
    assert!(!q(b1, c1, d1, a1).is_counter_clockwise());
    assert!(q(a1, d1, c1, b1).is_counter_clockwise());
    assert!(q(c1, b1, a1, d1).is_counter_clockwise());
    // Slightly more complicated quads should work just as easily.
    let a2 = p(1.3, 1.4);
    let b2 = p(-0.7, 4.9);
    let c2 = p(1.8, 6.2);
    let d2 = p(2.1, 1.6);
    assert!(q(a2, b2, c2, d2).is_counter_clockwise());
    assert!(q(b2, c2, d2, a2).is_counter_clockwise());
    assert!(!q(a2, d2, c2, b2).is_counter_clockwise());
    assert!(!q(c2, b2, a2, d2).is_counter_clockwise());
    // Quads with 3 collinear points should work correctly, too.
    let a3 = p(0.0, 0.0);
    let b3 = p(1.0, 0.0);
    let c3 = p(2.0, 0.0);
    let d3 = p(1.0, 1.0);
    assert!(!q(a3, b3, c3, d3).is_counter_clockwise());
    assert!(!q(b3, c3, d3, a3).is_counter_clockwise());
    assert!(q(a3, d3, c3, b3).is_counter_clockwise());
    // The next expectation in particular would fail for an implementation
    // that incorrectly uses only a cross product of the first 3 vertices.
    assert!(q(c3, b3, a3, d3).is_counter_clockwise());
    // Non-convex quads should work correctly, too.
    let a4 = p(0.0, 0.0);
    let b4 = p(1.0, 1.0);
    let c4 = p(2.0, 0.0);
    let d4 = p(1.0, 3.0);
    assert!(!q(a4, b4, c4, d4).is_counter_clockwise());
    assert!(!q(b4, c4, d4, a4).is_counter_clockwise());
    assert!(q(a4, d4, c4, b4).is_counter_clockwise());
    assert!(q(c4, b4, a4, d4).is_counter_clockwise());
    // A quad with huge coordinates should not fail this check due to
    // single-precision overflow.
    let a5 = p(1e30, 1e30);
    let b5 = p(1e35, 1e30);
    let c5 = p(1e35, 1e35);
    let d5 = p(1e30, 1e35);
    assert!(!q(a5, b5, c5, d5).is_counter_clockwise());
    assert!(!q(b5, c5, d5, a5).is_counter_clockwise());
    assert!(q(a5, d5, c5, b5).is_counter_clockwise());
    assert!(q(c5, b5, a5, d5).is_counter_clockwise());
}

#[test]
fn bounding_box() {
    let rect = r(3.2, 5.4, 7.007, 12.01);
    assert_eq!(rect, QuadF::from_rect(&rect).bounding_box());
    let a = p(1.3, 1.4);
    let b = p(-0.7, 4.9);
    let c = p(1.8, 6.2);
    let d = p(2.1, 1.6);
    let left = -0.7;
    let top = 1.4;
    let right = 2.1;
    let bottom = 6.2;
    assert_eq!(
        r(left, top, right - left, bottom - top),
        q(a, b, c, d).bounding_box()
    );
}

#[test]
fn contains_point() {
    let a = p(1.3, 1.4);
    let b = p(-0.8, 4.4);
    let c = p(1.8, 6.1);
    let d = p(2.1, 1.6);
    let epsilon_x = Vector2dF::new(2.0 * f32::EPSILON, 0.0);
    let epsilon_y = Vector2dF::new(0.0, 2.0 * f32::EPSILON);
    let mut ac_center = c - a;
    ac_center.scale(0.5);
    let mut bd_center = d - b;
    bd_center.scale(0.5);
    let quad = q(a, b, c, d);
    assert!(quad.contains(a + ac_center));
    assert!(quad.contains(b + bd_center));
    assert!(quad.contains(c - ac_center));
    assert!(quad.contains(d - bd_center));
    assert!(!quad.contains(a - ac_center));
    assert!(!quad.contains(b - bd_center));
    assert!(!quad.contains(c + ac_center));
    assert!(!quad.contains(d + bd_center));
    assert!(quad.contains(a));
    assert!(!quad.contains(a - epsilon_x));
    assert!(!quad.contains(a - epsilon_y));
    assert!(!quad.contains(a + epsilon_x));
    assert!(quad.contains(a + epsilon_y));
    assert!(quad.contains(b));
    assert!(!quad.contains(b - epsilon_x));
    assert!(!quad.contains(b - epsilon_y));
    assert!(quad.contains(b + epsilon_x));
    assert!(!quad.contains(b + epsilon_y));
    assert!(quad.contains(c));
    assert!(!quad.contains(c - epsilon_x));
    assert!(quad.contains(c - epsilon_y));
    assert!(!quad.contains(c + epsilon_x));
    assert!(!quad.contains(c + epsilon_y));
    assert!(quad.contains(d));
    assert!(quad.contains(d - epsilon_x));
    assert!(!quad.contains(d - epsilon_y));
    assert!(!quad.contains(d + epsilon_x));
    assert!(!quad.contains(d + epsilon_y));

    // Test a simple square.
    let s1 = p(-1.0, -1.0);
    let s2 = p(1.0, -1.0);
    let s3 = p(1.0, 1.0);
    let s4 = p(-1.0, 1.0);
    let square = q(s1, s2, s3, s4);
    // Top edge.
    assert!(!square.contains(p(-1.1, -1.0)));
    assert!(square.contains(p(-1.0, -1.0)));
    assert!(square.contains(p(0.0, -1.0)));
    assert!(square.contains(p(1.0, -1.0)));
    assert!(!square.contains(p(1.1, -1.0)));
    // Bottom edge.
    assert!(!square.contains(p(-1.1, 1.0)));
    assert!(square.contains(p(-1.0, 1.0)));
    assert!(square.contains(p(0.0, 1.0)));
    assert!(square.contains(p(1.0, 1.0)));
    assert!(!square.contains(p(1.1, 1.0)));
    // Left edge.
    assert!(!square.contains(p(-1.0, -1.1)));
    assert!(square.contains(p(-1.0, -1.0)));
    assert!(square.contains(p(-1.0, 0.0)));
    assert!(square.contains(p(-1.0, 1.0)));
    assert!(!square.contains(p(-1.0, 1.1)));
    // Right edge.
    assert!(!square.contains(p(1.0, -1.1)));
    assert!(square.contains(p(1.0, -1.0)));
    assert!(square.contains(p(1.0, 0.0)));
    assert!(square.contains(p(1.0, 1.0)));
    assert!(!square.contains(p(1.0, 1.1)));
    // Centered inside.
    assert!(square.contains(p(0.0, 0.0)));
    // Centered outside.
    assert!(!square.contains(p(-1.1, 0.0)));
    assert!(!square.contains(p(1.1, 0.0)));
    assert!(!square.contains(p(0.0, -1.1)));
    assert!(!square.contains(p(0.0, 1.1)));
}

#[test]
fn contains_quad() {
    let quad = q(p(10.0, 0.0), p(20.0, 10.0), p(10.0, 20.0), p(0.0, 10.0));
    assert!(quad.contains_quad(&quad));
    assert!(QuadF::from_rect(&quad.bounding_box()).contains_quad(&quad));
    assert!(!quad.contains_quad(&QuadF::from_rect(&quad.bounding_box())));
    assert!(!quad.contains_quad(&QuadF::from_rect(&r(4.9, 4.9, 9.8, 9.8))));
    assert!(quad.contains_quad(&QuadF::from_rect(&r(5.1, 5.1, 9.8, 9.8))));
    assert!(!quad.contains_quad(&QuadF::from_rect(&r(5.1, 5.1, 11.0, 9.8))));
    assert!(!quad.contains_quad(&QuadF::from_rect(&r(5.1, 5.1, 9.8, 11.0))));
    assert!(!quad.contains_quad(&(quad + Vector2dF::new(0.1, 0.0))));
    assert!(!quad.contains_quad(&(quad + Vector2dF::new(0.0, 0.1))));
    assert!(!quad.contains_quad(&(quad - Vector2dF::new(0.1, 0.0))));
    assert!(!quad.contains_quad(&(quad - Vector2dF::new(0.0, 0.1))));
}

#[test]
fn scale() {
    let a = p(1.3, 1.4);
    let b = p(-0.8, 4.4);
    let c = p(1.8, 6.1);
    let d = p(2.1, 1.6);
    let mut q1 = q(a, b, c, d);
    q1.scale(1.5);
    let scale_point = |point: PointF| PointF::new(point.x() * 1.5, point.y() * 1.5);
    let a_scaled = scale_point(a);
    let b_scaled = scale_point(b);
    let c_scaled = scale_point(c);
    let d_scaled = scale_point(d);
    assert_eq!(q1, q(a_scaled, b_scaled, c_scaled, d_scaled));
    let mut q2 = QuadF::default();
    q2.scale(1.5);
    assert_eq!(q2, q2);
}

#[test]
fn intersects_rect_clockwise() {
    let quad = q(p(10.0, 0.0), p(20.0, 10.0), p(10.0, 20.0), p(0.0, 10.0));
    // Top-left.
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 4.9, 4.9)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 4.9, 6.0)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 5.1, 5.1)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 6.0, 4.9)));
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 2.0, 6.0)));
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 6.0, 2.0)));
    // Top.
    assert!(!quad.intersects_rect(&r(0.0, -30.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, -5.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, -5.0, 20.0, 4.9)));
    assert!(quad.intersects_rect(&r(0.0, -5.0, 20.0, 5.1)));
    // Top-right.
    assert!(!quad.intersects_rect(&r(15.1, 0.0, 10.0, 4.9)));
    assert!(quad.intersects_rect(&r(15.1, 0.0, 10.0, 6.0)));
    assert!(quad.intersects_rect(&r(14.9, 0.0, 10.0, 5.1)));
    assert!(quad.intersects_rect(&r(14.0, 0.0, 10.0, 4.9)));
    assert!(!quad.intersects_rect(&r(18.0, 0.0, 10.0, 6.0)));
    assert!(!quad.intersects_rect(&r(14.0, 0.0, 10.0, 2.0)));
    // Right.
    assert!(!quad.intersects_rect(&r(50.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(22.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(20.1, 0.0, 2.0, 20.0)));
    assert!(quad.intersects_rect(&r(19.9, 0.0, 2.0, 20.0)));
    // Bottom-right.
    assert!(!quad.intersects_rect(&r(15.1, 15.1, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(15.1, 14.0, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(14.9, 14.9, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(14.0, 15.1, 10.0, 10.0)));
    assert!(!quad.intersects_rect(&r(18.0, 14.0, 10.0, 10.0)));
    assert!(!quad.intersects_rect(&r(14.0, 18.0, 10.0, 10.0)));
    // Bottom.
    assert!(!quad.intersects_rect(&r(0.0, 50.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, 22.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, 20.1, 20.0, 2.0)));
    assert!(quad.intersects_rect(&r(0.0, 19.9, 20.0, 2.0)));
    // Bottom-left.
    assert!(!quad.intersects_rect(&r(0.0, 15.1, 4.9, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 15.1, 6.0, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 14.9, 5.1, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 14.0, 4.9, 10.0)));
    assert!(!quad.intersects_rect(&r(0.0, 18.0, 6.0, 10.0)));
    assert!(!quad.intersects_rect(&r(0.0, 14.0, 2.0, 10.0)));
    // Left.
    assert!(!quad.intersects_rect(&r(-30.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(-5.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(-5.0, 0.0, 4.9, 20.0)));
    assert!(quad.intersects_rect(&r(-5.0, 0.0, 5.1, 20.0)));
    // Cover.
    assert!(quad.intersects_rect(&r(0.0, 0.0, 20.0, 20.0)));
}

#[test]
fn intersects_rect_counter_clockwise() {
    let quad = q(p(10.0, 0.0), p(0.0, 10.0), p(10.0, 20.0), p(20.0, 10.0));
    // Top-left.
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 4.9, 4.9)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 4.9, 6.0)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 5.1, 5.1)));
    assert!(quad.intersects_rect(&r(0.0, 0.0, 6.0, 4.9)));
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 2.0, 6.0)));
    assert!(!quad.intersects_rect(&r(0.0, 0.0, 6.0, 2.0)));
    // Top.
    assert!(!quad.intersects_rect(&r(0.0, -30.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, -5.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, -5.0, 20.0, 4.9)));
    assert!(quad.intersects_rect(&r(0.0, -5.0, 20.0, 5.1)));
    // Top-right.
    assert!(!quad.intersects_rect(&r(15.1, 0.0, 10.0, 4.9)));
    assert!(quad.intersects_rect(&r(15.1, 0.0, 10.0, 6.0)));
    assert!(quad.intersects_rect(&r(14.9, 0.0, 10.0, 5.1)));
    assert!(quad.intersects_rect(&r(14.0, 0.0, 10.0, 4.9)));
    assert!(!quad.intersects_rect(&r(18.0, 0.0, 10.0, 6.0)));
    assert!(!quad.intersects_rect(&r(14.0, 0.0, 10.0, 2.0)));
    // Right.
    assert!(!quad.intersects_rect(&r(50.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(22.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(20.1, 0.0, 2.0, 20.0)));
    assert!(quad.intersects_rect(&r(19.9, 0.0, 2.0, 20.0)));
    // Bottom-right.
    assert!(!quad.intersects_rect(&r(15.1, 15.1, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(15.1, 14.0, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(14.9, 14.9, 10.0, 10.0)));
    assert!(quad.intersects_rect(&r(14.0, 15.1, 10.0, 10.0)));
    assert!(!quad.intersects_rect(&r(18.0, 14.0, 10.0, 10.0)));
    assert!(!quad.intersects_rect(&r(14.0, 18.0, 10.0, 10.0)));
    // Bottom.
    assert!(!quad.intersects_rect(&r(0.0, 50.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, 22.0, 20.0, 2.0)));
    assert!(!quad.intersects_rect(&r(0.0, 20.1, 20.0, 2.0)));
    assert!(quad.intersects_rect(&r(0.0, 19.9, 20.0, 2.0)));
    // Bottom-left.
    assert!(!quad.intersects_rect(&r(0.0, 15.1, 4.9, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 15.1, 6.0, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 14.9, 5.1, 10.0)));
    assert!(quad.intersects_rect(&r(0.0, 14.0, 4.9, 10.0)));
    assert!(!quad.intersects_rect(&r(0.0, 18.0, 6.0, 10.0)));
    assert!(!quad.intersects_rect(&r(0.0, 14.0, 2.0, 10.0)));
    // Left.
    assert!(!quad.intersects_rect(&r(-30.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(-5.0, 0.0, 2.0, 20.0)));
    assert!(!quad.intersects_rect(&r(-5.0, 0.0, 4.9, 20.0)));
    assert!(quad.intersects_rect(&r(-5.0, 0.0, 5.1, 20.0)));
    // Cover.
    assert!(quad.intersects_rect(&r(0.0, 0.0, 20.0, 20.0)));
}

#[test]
fn rect_intersection_is_inclusive() {
    // A rectilinear quad at (10, 10) with dimensions 10x10.
    let quad = QuadF::from_rect(&r(10.0, 10.0, 10.0, 10.0));
    // A rect fully contained in the quad should intersect.
    assert!(quad.intersects_rect(&r(11.0, 11.0, 8.0, 8.0)));
    assert!(quad.intersects_rect_partial(&r(11.0, 11.0, 8.0, 8.0)));
    // A point fully contained in the quad should intersect.
    assert!(quad.intersects_rect(&r(11.0, 11.0, 0.0, 0.0)));
    assert!(quad.intersects_rect_partial(&r(11.0, 11.0, 0.0, 0.0)));
    // A rect that touches the quad only at the point (10, 10) should intersect.
    assert!(quad.intersects_rect(&r(9.0, 9.0, 1.0, 1.0)));
    assert!(quad.intersects_rect_partial(&r(9.0, 9.0, 1.0, 1.0)));
    // A rect that touches the quad only on the left edge should intersect.
    assert!(quad.intersects_rect(&r(9.0, 11.0, 1.0, 1.0)));
    assert!(quad.intersects_rect_partial(&r(9.0, 11.0, 1.0, 1.0)));
    // A rect that touches the quad only on the top edge should intersect.
    assert!(quad.intersects_rect(&r(11.0, 9.0, 1.0, 1.0)));
    assert!(quad.intersects_rect_partial(&r(11.0, 9.0, 1.0, 1.0)));
    // A rect that touches the quad only on the right edge should intersect.
    assert!(quad.intersects_rect(&r(20.0, 11.0, 1.0, 1.0)));
    assert!(quad.intersects_rect_partial(&r(20.0, 11.0, 1.0, 1.0)));
    // A rect that touches the quad only on the bottom edge should intersect.
    assert!(quad.intersects_rect(&r(11.0, 20.0, 1.0, 1.0)));
    assert!(quad.intersects_rect_partial(&r(11.0, 20.0, 1.0, 1.0)));
    // A rect that is fully outside the quad should not intersect.
    assert!(!quad.intersects_rect(&r(8.0, 8.0, 1.0, 1.0)));
    assert!(!quad.intersects_rect_partial(&r(8.0, 8.0, 1.0, 1.0)));
    // A point that is fully outside the quad should not intersect.
    assert!(!quad.intersects_rect(&r(9.0, 9.0, 0.0, 0.0)));
    assert!(!quad.intersects_rect_partial(&r(9.0, 9.0, 0.0, 0.0)));
    // A rect that is not fully to the left of any of the quad's edges.
    let quad2 = q(
        p(100.0, 100.0),
        p(80.0, 120.0),
        p(50.0, 80.0),
        p(60.0, 40.0),
    );
    assert!(!quad2.intersects_rect(&r(60.0, 130.0, 30.0, 10.0)));
}

#[test]
fn float_quad_intersection() {
    // Clockwise (convex) quad.
    // (Centroid = { 72.5, 85 }, Min = { 50, 40 }, Max = { 100, 120 })
    let cw_quad = q(
        p(100.0, 100.0),
        p(80.0, 120.0),
        p(50.0, 80.0),
        p(60.0, 40.0),
    );
    // All points contained.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(72.5, 85.0, 1.0, 1.0))));
    // All points contained (degenerate).
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(72.5, 85.0, 0.0, 0.0))));
    // One point contained.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(72.5, 85.0, 100.0, 100.0))));
    // Quad contained by other quad.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(40.0, 30.0, 70.0, 100.0))));
    // Touching a single point.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(80.0, 120.0, 100.0, 100.0))));
    // Touching p1 - p2 edge.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(90.0, 110.0, 10.0, 10.0))));
    // Touching p2 - p3 edge.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(55.0, 100.0, 10.0, 10.0))));
    // Touching p3 - p4 edge.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(45.0, 50.0, 10.0, 10.0))));
    // Touching p4 - p1 edge.
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(80.0, 60.0, 10.0, 10.0))));
    // Edge crossing (but no points in quad.)
    assert!(cw_quad.intersects_quad(&QuadF::from_rect(&r(50.0, 30.0, 50.0, 15.0))));
    // Co-linear edges.
    assert!(cw_quad.intersects_quad(&q(
        p(20.0, 40.0),
        p(110.0, 160.0),
        p(70.0, 160.0),
        p(10.0, 40.0)
    )));
    // Fully outside.
    // L = { 80, 120 } + t * { -30, -40 }
    assert!(!cw_quad.intersects_quad(&q(
        p(10.0, 40.0),
        p(100.0, 160.0),
        p(70.0, 160.0),
        p(0.0, 40.0)
    )));
    // L = { 100, 100 } + t * { -20, 20 }
    assert!(!cw_quad.intersects_quad(&q(
        p(120.0, 90.0),
        p(80.0, 130.0),
        p(90.0, 130.0),
        p(130.0, 90.0)
    )));
    // L = { 50, 80 } + t * { 10, -40 }
    assert!(!cw_quad.intersects_quad(&q(
        p(35.0, 100.0),
        p(55.0, 20.0),
        p(45.0, 20.0),
        p(25.0, 100.0)
    )));
    // L = { 60, 40 } + t * { 40, 60 }
    assert!(!cw_quad.intersects_quad(&q(
        p(50.0, 10.0),
        p(130.0, 130.0),
        p(150.0, 130.0),
        p(80.0, 10.0)
    )));
    // BBox = { { 50, 40 }, { 100, 120 } }; w = 50, h = 80
    assert!(!cw_quad.intersects_quad(&QuadF::from_rect(&r(110.0, 50.0, 10.0, 60.0))));
    assert!(!cw_quad.intersects_quad(&QuadF::from_rect(&r(60.0, 130.0, 30.0, 10.0))));
    assert!(!cw_quad.intersects_quad(&QuadF::from_rect(&r(30.0, 50.0, 10.0, 60.0))));
    assert!(!cw_quad.intersects_quad(&QuadF::from_rect(&r(60.0, 20.0, 30.0, 10.0))));

    // Same quad, but counter-clockwise.
    // (Centroid = { 72.5, 85 }, Min = { 50, 40 }, Max = { 100, 120 })
    let ccw_quad = q(
        p(100.0, 100.0),
        p(60.0, 40.0),
        p(50.0, 80.0),
        p(80.0, 120.0),
    );
    // All points contained.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(72.5, 85.0, 1.0, 1.0))));
    // One point contained.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(72.5, 85.0, 100.0, 100.0))));
    // Quad contained by other quad.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(40.0, 30.0, 70.0, 100.0))));
    // Touching a single point.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(80.0, 120.0, 100.0, 100.0))));
    // Touching p1 - p2 edge.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(90.0, 110.0, 10.0, 10.0))));
    // Touching p2 - p3 edge.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(55.0, 100.0, 10.0, 10.0))));
    // Touching p3 - p4 edge.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(45.0, 50.0, 10.0, 10.0))));
    // Touching p4 - p1 edge.
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(80.0, 60.0, 10.0, 10.0))));
    // Edge crossing (but no points in quad.)
    assert!(ccw_quad.intersects_quad(&QuadF::from_rect(&r(50.0, 30.0, 50.0, 15.0))));
    // Co-linear edges.
    assert!(ccw_quad.intersects_quad(&q(
        p(20.0, 40.0),
        p(110.0, 160.0),
        p(70.0, 160.0),
        p(10.0, 40.0)
    )));
    // Fully outside.
    assert!(!ccw_quad.intersects_quad(&q(
        p(10.0, 40.0),
        p(100.0, 160.0),
        p(70.0, 160.0),
        p(0.0, 40.0)
    )));
    assert!(!ccw_quad.intersects_quad(&q(
        p(120.0, 90.0),
        p(80.0, 130.0),
        p(90.0, 130.0),
        p(130.0, 90.0)
    )));
    assert!(!ccw_quad.intersects_quad(&q(
        p(35.0, 100.0),
        p(55.0, 20.0),
        p(45.0, 20.0),
        p(25.0, 100.0)
    )));
    assert!(!ccw_quad.intersects_quad(&q(
        p(50.0, 10.0),
        p(130.0, 130.0),
        p(150.0, 130.0),
        p(80.0, 10.0)
    )));
    // BBox = { { 50, 40 }, { 100, 120 } }; w = 50, h = 80
    assert!(!ccw_quad.intersects_quad(&QuadF::from_rect(&r(110.0, 50.0, 10.0, 60.0))));
    assert!(!ccw_quad.intersects_quad(&QuadF::from_rect(&r(60.0, 130.0, 30.0, 10.0))));
    assert!(!ccw_quad.intersects_quad(&QuadF::from_rect(&r(30.0, 50.0, 10.0, 60.0))));
    assert!(!ccw_quad.intersects_quad(&QuadF::from_rect(&r(60.0, 20.0, 30.0, 10.0))));
}

/// Checks the ellipse cases of a quad that are the same in both orientations.
fn check_ellipse_cases(quad: &QuadF) {
    let size = |w: f32, h: f32| SizeF::new(w, h);
    // Top-left.
    assert!(!quad.intersects_ellipse(p(0.0, 0.0), size(7.0, 7.0)));
    assert!(quad.intersects_ellipse(p(0.0, 0.0), size(6.0, 9.0)));
    assert!(quad.intersects_ellipse(p(0.0, 0.0), size(7.1, 7.1)));
    assert!(quad.intersects_ellipse(p(0.0, 0.0), size(9.0, 6.0)));
    assert!(!quad.intersects_ellipse(p(0.0, 0.0), size(2.0, 8.0)));
    assert!(!quad.intersects_ellipse(p(0.0, 0.0), size(8.0, 2.0)));
    // Top.
    assert!(!quad.intersects_ellipse(p(10.0, -5.0), size(20.0, 2.0)));
    assert!(!quad.intersects_ellipse(p(10.0, -5.0), size(20.0, 4.9)));
    assert!(quad.intersects_ellipse(p(10.0, -5.0), size(20.0, 5.1)));
    // Top-right.
    assert!(!quad.intersects_ellipse(p(20.0, 0.0), size(7.0, 7.0)));
    assert!(quad.intersects_ellipse(p(20.0, 0.0), size(6.0, 9.0)));
    assert!(quad.intersects_ellipse(p(20.0, 0.0), size(7.1, 7.1)));
    assert!(quad.intersects_ellipse(p(20.0, 0.0), size(9.0, 6.0)));
    assert!(!quad.intersects_ellipse(p(20.0, 0.0), size(2.0, 8.0)));
    assert!(!quad.intersects_ellipse(p(20.0, 0.0), size(8.0, 2.0)));
    // Right.
    assert!(!quad.intersects_ellipse(p(25.0, 10.0), size(2.0, 20.0)));
    assert!(!quad.intersects_ellipse(p(25.0, 10.0), size(4.9, 20.0)));
    assert!(quad.intersects_ellipse(p(25.0, 10.0), size(5.1, 20.0)));
    // Bottom-right.
    assert!(!quad.intersects_ellipse(p(20.0, 20.0), size(7.0, 7.0)));
    assert!(quad.intersects_ellipse(p(20.0, 20.0), size(6.0, 9.0)));
    assert!(quad.intersects_ellipse(p(20.0, 20.0), size(7.1, 7.1)));
    assert!(quad.intersects_ellipse(p(20.0, 20.0), size(9.0, 6.0)));
    assert!(!quad.intersects_ellipse(p(20.0, 20.0), size(2.0, 8.0)));
    assert!(!quad.intersects_ellipse(p(20.0, 20.0), size(8.0, 2.0)));
    // Bottom.
    assert!(!quad.intersects_ellipse(p(10.0, 25.0), size(20.0, 2.0)));
    assert!(!quad.intersects_ellipse(p(10.0, 25.0), size(20.0, 4.9)));
    assert!(quad.intersects_ellipse(p(10.0, 25.0), size(20.0, 5.1)));
    // Bottom-left.
    assert!(!quad.intersects_ellipse(p(0.0, 20.0), size(7.0, 7.0)));
    assert!(quad.intersects_ellipse(p(0.0, 20.0), size(6.0, 9.0)));
    assert!(quad.intersects_ellipse(p(0.0, 20.0), size(7.1, 7.1)));
    assert!(quad.intersects_ellipse(p(0.0, 20.0), size(9.0, 6.0)));
    assert!(!quad.intersects_ellipse(p(0.0, 20.0), size(2.0, 8.0)));
    assert!(!quad.intersects_ellipse(p(0.0, 20.0), size(8.0, 2.0)));
    // Left.
    assert!(!quad.intersects_ellipse(p(-5.0, 10.0), size(2.0, 20.0)));
    assert!(!quad.intersects_ellipse(p(-5.0, 10.0), size(4.9, 20.0)));
    assert!(quad.intersects_ellipse(p(-5.0, 10.0), size(5.1, 20.0)));
}

#[test]
fn intersects_ellipse_clock_wise() {
    let quad = q(p(10.0, 0.0), p(20.0, 10.0), p(10.0, 20.0), p(0.0, 10.0));
    check_ellipse_cases(&quad);
}

#[test]
fn intersects_ellipse_counter_clockwise() {
    let quad = q(p(10.0, 0.0), p(0.0, 10.0), p(10.0, 20.0), p(20.0, 10.0));
    check_ellipse_cases(&quad);
}

#[test]
fn circle_intersection_is_inclusive() {
    // A rectilinear quad at (10, 10) with dimensions 10x10.
    let quad = QuadF::from_rect(&r(10.0, 10.0, 10.0, 10.0));
    // A circle fully contained in the top-left of the quad should intersect.
    assert!(quad.intersects_circle(p(12.0, 12.0), 1.0));
    // A point fully contained in the top-left of the quad should intersect.
    assert!(quad.intersects_circle(p(12.0, 12.0), 0.0));
    // A circle that touches the left edge should intersect.
    assert!(quad.intersects_circle(p(9.0, 11.0), 1.0));
    // A circle that touches the top edge should intersect.
    assert!(quad.intersects_circle(p(11.0, 9.0), 1.0));
    // A circle that touches the right edge should intersect.
    assert!(quad.intersects_circle(p(21.0, 11.0), 1.0));
    // A circle that touches the bottom edge should intersect.
    assert!(quad.intersects_circle(p(11.0, 21.0), 1.0));
    // A point that touches the left edge should intersect.
    assert!(quad.intersects_circle(p(10.0, 11.0), 0.0));
    // A point that touches the top edge should intersect.
    assert!(quad.intersects_circle(p(11.0, 10.0), 0.0));
    // A point that touches the right edge should intersect.
    assert!(quad.intersects_circle(p(20.0, 11.0), 0.0));
    // A point that touches the bottom edge should intersect.
    assert!(quad.intersects_circle(p(11.0, 20.0), 0.0));
    // A circle that is fully outside the quad should not intersect.
    assert!(!quad.intersects_circle(p(9.0, 9.0), 1.0));
    // A point that is fully outside the quad should not intersect.
    assert!(!quad.intersects_circle(p(9.0, 9.0), 0.0));
}

#[test]
fn center_point() {
    assert_eq!(PointF::default(), QuadF::default().center_point());
    assert_eq!(
        p(25.75, 40.75),
        QuadF::from_rect(&r(10.5, 20.5, 30.5, 40.5)).center_point()
    );
    assert_eq!(
        p(10.0, 10.0),
        q(p(10.0, 0.0), p(20.0, 10.0), p(10.0, 20.0), p(0.0, 10.0)).center_point()
    );
}
