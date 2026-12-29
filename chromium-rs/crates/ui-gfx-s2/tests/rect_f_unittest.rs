// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/rect_f_unittest.cc`.
//!
//! `EXPECT_RECTF_EQ` is modelled as a float-equality check on each of x, y,
//! width and height, which is the usual Chromium definition.

use ui_gfx_s1::geometry::{InsetsF, OutsetsF, PointF, Size, SizeF, Vector2dF};
use ui_gfx_s2::geometry::rect_f::{
    bounding_rect, map_rect, maximum_covered_rect, scale_rect_to_int_size, scale_rect_to_size,
    scale_rect_uniform, union_rects, union_rects_even_if_empty,
};
use ui_gfx_s2::geometry::{Rect, RectF};

/// Approximates gtest's `EXPECT_FLOAT_EQ` (within 4 ULPs).
fn float_eq(a: f32, b: f32) -> bool {
    if a == b {
        return true;
    }
    if a.is_nan() || b.is_nan() {
        return false;
    }
    let diff = (a - b).abs();
    let largest = a.abs().max(b.abs());
    diff <= largest * 4.0 * f32::EPSILON || diff <= f32::MIN_POSITIVE * 4.0
}

fn assert_float_eq(expected: f32, actual: f32) {
    assert!(
        float_eq(expected, actual),
        "expected {expected}, got {actual}"
    );
}

fn assert_rectf_eq(expected: RectF, actual: RectF) {
    assert_float_eq(expected.x(), actual.x());
    assert_float_eq(expected.y(), actual.y());
    assert_float_eq(expected.width(), actual.width());
    assert_float_eq(expected.height(), actual.height());
}

#[test]
fn from_rect() {
    // Check that explicit conversion from integer to float compiles.
    let a = Rect::from_xywh(10, 20, 30, 40);
    let b = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    let c = RectF::from(a);
    assert_eq!(b, c);
}

#[test]
fn contains_point_f() {
    assert!(!RectF::default().contains(&PointF::default()));
    let r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    assert!(!r.contains(&PointF::new(0.0, 0.0)));
    assert!(!r.contains(&PointF::new(9.9999, 20.0)));
    assert!(!r.contains(&PointF::new(10.0, 19.9999)));
    assert!(r.contains(&PointF::new(10.0, 20.0)));
    assert!(r.contains(&PointF::new(39.9999, 20.0)));
    assert!(!r.contains(&PointF::new(40.0, 20.0)));
    assert!(r.contains(&PointF::new(10.0, 59.9999)));
    assert!(!r.contains(&PointF::new(10.0, 60.0)));
    assert!(r.contains(&PointF::new(39.9999, 59.9999)));
    assert!(!r.contains(&PointF::new(40.0, 60.0)));
    assert!(!r.contains(&PointF::new(100.0, 100.0)));
}

#[test]
fn contains_xy() {
    assert!(!RectF::default().contains_xy(0.0, 0.0));
    let r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    assert!(!r.contains_xy(0.0, 0.0));
    assert!(!r.contains_xy(9.9999, 20.0));
    assert!(!r.contains_xy(10.0, 19.9999));
    assert!(r.contains_xy(10.0, 20.0));
    assert!(r.contains_xy(39.9999, 20.0));
    assert!(!r.contains_xy(40.0, 20.0));
    assert!(r.contains_xy(10.0, 59.9999));
    assert!(!r.contains_xy(10.0, 60.0));
    assert!(r.contains_xy(39.9999, 59.9999));
    assert!(!r.contains_xy(40.0, 60.0));
    assert!(!r.contains_xy(100.0, 100.0));
}

#[test]
fn inclusive_contains_point_f() {
    assert!(RectF::default().inclusive_contains(&PointF::default()));
    assert!(!RectF::default().inclusive_contains(&PointF::new(0.0001, 0.0)));
    let r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    assert!(!r.inclusive_contains(&PointF::new(0.0, 0.0)));
    assert!(!r.inclusive_contains(&PointF::new(9.9999, 20.0)));
    assert!(!r.inclusive_contains(&PointF::new(10.0, 19.9999)));
    assert!(r.inclusive_contains(&PointF::new(10.0, 20.0)));
    assert!(r.inclusive_contains(&PointF::new(40.0, 20.0)));
    assert!(!r.inclusive_contains(&PointF::new(40.0001, 20.0)));
    assert!(r.inclusive_contains(&PointF::new(10.0, 60.0)));
    assert!(!r.inclusive_contains(&PointF::new(10.0, 60.0001)));
    assert!(r.inclusive_contains(&PointF::new(40.0, 60.0)));
    assert!(!r.inclusive_contains(&PointF::new(100.0, 100.0)));
}

#[test]
fn inclusive_contains_xy() {
    assert!(RectF::default().inclusive_contains_xy(0.0, 0.0));
    assert!(!RectF::default().inclusive_contains_xy(0.0001, 0.0));
    let r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    assert!(!r.inclusive_contains_xy(0.0, 0.0));
    assert!(!r.inclusive_contains_xy(9.9999, 20.0));
    assert!(!r.inclusive_contains_xy(10.0, 19.9999));
    assert!(r.inclusive_contains_xy(10.0, 20.0));
    assert!(r.inclusive_contains_xy(40.0, 20.0));
    assert!(!r.inclusive_contains_xy(40.0001, 20.0));
    assert!(r.inclusive_contains_xy(10.0, 60.0));
    assert!(!r.inclusive_contains_xy(10.0, 60.0001));
    assert!(r.inclusive_contains_xy(40.0, 60.0));
    assert!(!r.inclusive_contains_xy(100.0, 100.0));
}

#[test]
fn bounding_rect_test() {
    let p = PointF::new;
    let r = RectF::from_xywh;
    // If point B dominates A, then A should be the origin.
    assert_rectf_eq(
        r(4.2, 6.8, 0.0, 0.0),
        bounding_rect(&p(4.2, 6.8), &p(4.2, 6.8)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 4.3, 0.0),
        bounding_rect(&p(4.2, 6.8), &p(8.5, 6.8)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 0.0, 2.5),
        bounding_rect(&p(4.2, 6.8), &p(4.2, 9.3)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 4.3, 2.5),
        bounding_rect(&p(4.2, 6.8), &p(8.5, 9.3)),
    );
    // If point A dominates B, then B should be the origin.
    assert_rectf_eq(
        r(4.2, 6.8, 0.0, 0.0),
        bounding_rect(&p(4.2, 6.8), &p(4.2, 6.8)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 4.3, 0.0),
        bounding_rect(&p(8.5, 6.8), &p(4.2, 6.8)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 0.0, 2.5),
        bounding_rect(&p(4.2, 9.3), &p(4.2, 6.8)),
    );
    assert_rectf_eq(
        r(4.2, 6.8, 4.3, 2.5),
        bounding_rect(&p(8.5, 9.3), &p(4.2, 6.8)),
    );
    // If neither point dominates, then the origin is a combination of the two.
    assert_rectf_eq(
        r(4.2, 4.2, 2.6, 2.6),
        bounding_rect(&p(4.2, 6.8), &p(6.8, 4.2)),
    );
    assert_rectf_eq(
        r(-6.8, -6.8, 2.6, 2.6),
        bounding_rect(&p(-4.2, -6.8), &p(-6.8, -4.2)),
    );
    assert_rectf_eq(
        r(-4.2, -4.2, 11.0, 11.0),
        bounding_rect(&p(-4.2, 6.8), &p(6.8, -4.2)),
    );

    // If Point A and point B are far apart such that the exact result of
    // A.x - B.x cannot be presented by float, then the width or height increases
    // such that both A and B are included in the bounding rect.
    let bounding_rect1 = bounding_rect(&p(20.0, -1000000000.0), &p(20.0, 10.0));
    assert!(bounding_rect1.inclusive_contains(&p(20.0, -1000000000.0)));
    assert!(bounding_rect1.inclusive_contains(&p(20.0, 10.0)));

    let bounding_rect2 = bounding_rect(&p(20.0, 20.0), &p(20.0, 1000000000.0));
    assert!(bounding_rect2.inclusive_contains(&p(20.0, 20.0)));
    assert!(bounding_rect2.inclusive_contains(&p(20.0, 1000000000.0)));

    let bounding_rect3 = bounding_rect(&p(-1000000000.0, 20.0), &p(20.0, 20.0));
    assert!(bounding_rect3.inclusive_contains(&p(-1000000000.0, 20.0)));
    assert!(bounding_rect3.inclusive_contains(&p(20.0, 20.0)));

    let bounding_rect4 = bounding_rect(&p(20.0, 20.0), &p(1000000000.0, 20.0));
    assert!(bounding_rect4.inclusive_contains(&p(20.0, 20.0)));
    assert!(bounding_rect4.inclusive_contains(&p(1000000000.0, 20.0)));
}

#[test]
fn union_test() {
    let r = RectF::from_xywh;
    assert_rectf_eq(
        RectF::default(),
        union_rects(&RectF::default(), &RectF::default()),
    );
    assert_rectf_eq(
        r(1.1, 2.2, 3.3, 4.4),
        union_rects(&r(1.1, 2.2, 3.3, 4.4), &r(1.1, 2.2, 3.3, 4.4)),
    );
    assert_rectf_eq(
        r(0.0, 0.0, 8.8, 11.0),
        union_rects(&r(0.0, 0.0, 3.3, 4.4), &r(3.3, 4.4, 5.5, 6.6)),
    );
    assert_rectf_eq(
        r(0.0, 0.0, 8.8, 11.0),
        union_rects(&r(3.3, 4.4, 5.5, 6.6), &r(0.0, 0.0, 3.3, 4.4)),
    );
    assert_rectf_eq(
        r(0.0, 1.1, 3.3, 8.8),
        union_rects(&r(0.0, 1.1, 3.3, 4.4), &r(0.0, 5.5, 3.3, 4.4)),
    );
    assert_rectf_eq(
        r(0.0, 1.1, 11.0, 12.1),
        union_rects(&r(0.0, 1.1, 3.3, 4.4), &r(4.4, 5.5, 6.6, 7.7)),
    );
    assert_rectf_eq(
        r(0.0, 1.1, 11.0, 12.1),
        union_rects(&r(4.4, 5.5, 6.6, 7.7), &r(0.0, 1.1, 3.3, 4.4)),
    );
    assert_rectf_eq(
        r(2.2, 3.3, 4.4, 5.5),
        union_rects(&r(8.8, 9.9, 0.0, 2.2), &r(2.2, 3.3, 4.4, 5.5)),
    );
    assert_rectf_eq(
        r(2.2, 3.3, 4.4, 5.5),
        union_rects(&r(2.2, 3.3, 4.4, 5.5), &r(8.8, 9.9, 2.2, 0.0)),
    );
}

#[test]
fn union_even_if_empty_test() {
    let r = RectF::from_xywh;
    assert_rectf_eq(
        RectF::default(),
        union_rects_even_if_empty(&RectF::default(), &RectF::default()),
    );
    assert_rectf_eq(
        r(0.0, 0.0, 3.3, 4.4),
        union_rects_even_if_empty(&RectF::default(), &r(3.3, 4.4, 0.0, 0.0)),
    );
    assert_rectf_eq(
        r(0.0, 0.0, 8.8, 11.0),
        union_rects_even_if_empty(&r(0.0, 0.0, 3.3, 4.4), &r(3.3, 4.4, 5.5, 6.6)),
    );
    assert_rectf_eq(
        r(0.0, 0.0, 8.8, 11.0),
        union_rects_even_if_empty(&r(3.3, 4.4, 5.5, 6.6), &r(0.0, 0.0, 3.3, 4.4)),
    );
    assert_rectf_eq(
        r(2.2, 3.3, 6.6, 8.8),
        union_rects_even_if_empty(&r(8.8, 9.9, 0.0, 2.2), &r(2.2, 3.3, 4.4, 5.5)),
    );
    assert_rectf_eq(
        r(2.2, 3.3, 8.8, 6.6),
        union_rects_even_if_empty(&r(2.2, 3.3, 4.4, 5.5), &r(8.8, 9.9, 2.2, 0.0)),
    );
}

#[test]
fn union_ensures_contain_with_floating_error() {
    let mut f = 0.1_f32;
    while f < 5.0 {
        let mut r1 = RectF::from_xywh(1.0, 2.0, 3.0, 4.0);
        r1.scale_xy(f, f + 0.05);
        let r2 = r1 + Vector2dF::new(10.0 + f, f - 10.0);
        let r3 = union_rects(&r1, &r2);
        assert!(r3.contains_rect(&r1));
        assert!(r3.contains_rect(&r2));
        f += 0.1;
    }
}

#[test]
fn union_if_empty_result_tiny_size() {
    let r1 = RectF::from_xywh(1e-15, 0.0, 0.0, 0.0);
    let r2 = RectF::from_xywh(0.0, 1e-15, 0.0, 0.0);
    let r3 = union_rects_even_if_empty(&r1, &r2);
    assert!(!r3.is_empty());
    assert!(r3.contains_rect(&r1));
    assert!(r3.contains_rect(&r2));
}

#[test]
fn union_max_rects() {
    let k_max_float = f32::MAX;
    let k_min_float = f32::MIN_POSITIVE;
    let mut r1 = RectF::from_xywh(k_min_float, 0.0, k_max_float, k_max_float);
    let r2 = RectF::from_xywh(0.0, k_min_float, k_max_float, k_max_float);
    // This should not trigger DCHECK failure.
    r1.union(&r2);
}

#[test]
fn center_point() {
    // When origin is (0, 0).
    let mut center = RectF::from_xywh(0.0, 0.0, 20.0, 20.0).center_point();
    assert!(center == PointF::new(10.0, 10.0));

    // When origin is even.
    center = RectF::from_xywh(10.0, 10.0, 20.0, 20.0).center_point();
    assert!(center == PointF::new(20.0, 20.0));

    // When origin is odd.
    center = RectF::from_xywh(11.0, 11.0, 20.0, 20.0).center_point();
    assert!(center == PointF::new(21.0, 21.0));

    // When 0 width or height.
    center = RectF::from_xywh(10.0, 10.0, 0.0, 20.0).center_point();
    assert!(center == PointF::new(10.0, 20.0));
    center = RectF::from_xywh(10.0, 10.0, 20.0, 0.0).center_point();
    assert!(center == PointF::new(20.0, 10.0));

    // When an odd size.
    center = RectF::from_xywh(10.0, 10.0, 21.0, 21.0).center_point();
    assert!(center == PointF::new(20.5, 20.5));

    // When an odd size and position.
    center = RectF::from_xywh(11.0, 11.0, 21.0, 21.0).center_point();
    assert!(center == PointF::new(21.5, 21.5));
}

#[test]
fn scale_rect_test() {
    let input = RectF::from_xywh(3.0, 3.0, 3.0, 3.0);
    let size_f = SizeF::new(2.0, 3.0);
    let size = Size::new(3, 2);
    assert_rectf_eq(
        RectF::from_xywh(4.5, 4.5, 4.5, 4.5),
        scale_rect_uniform(&input, 1.5),
    );
    assert_rectf_eq(
        RectF::from_xywh(6.0, 9.0, 6.0, 9.0),
        scale_rect_to_size(&input, &size_f),
    );
    assert_rectf_eq(
        RectF::from_xywh(9.0, 6.0, 9.0, 6.0),
        scale_rect_to_int_size(&input, &size),
    );
    assert_rectf_eq(
        RectF::from_xywh(0.0, 0.0, 0.0, 0.0),
        scale_rect_uniform(&input, 0.0),
    );

    let k_max_float = f32::MAX;
    let k_max_int = i32::MAX;
    assert_rectf_eq(
        RectF::from_xywh(k_max_float, k_max_float, k_max_float, k_max_float),
        scale_rect_uniform(&input, k_max_float),
    );
    let max_int_f = k_max_int as f32;
    assert_rectf_eq(
        RectF::from_xywh(
            input.x() * max_int_f,
            input.y() * max_int_f,
            input.width() * max_int_f,
            input.height() * max_int_f,
        ),
        scale_rect_to_int_size(&input, &Size::new(k_max_int, k_max_int)),
    );

    let nan_rect = scale_rect_uniform(&input, f32::NAN);
    assert!(nan_rect.x().is_nan());
    assert!(nan_rect.y().is_nan());
    // NaN is clamped to 0 in SizeF constructor.
    assert_eq!(0.0, nan_rect.width());
    assert_eq!(0.0, nan_rect.height());
}

#[test]
fn is_expressible_as_rect() {
    assert!(RectF::default().is_expressible_as_rect());
    let k_min_int_f = i32::MIN as f32;
    let k_max_int_f = i32::MAX as f32;
    let k_infinity = f32::INFINITY;

    assert!(RectF::from_xywh(
        k_min_int_f + 200.0,
        k_min_int_f + 200.0,
        k_max_int_f - 200.0,
        k_max_int_f - 200.0
    )
    .is_expressible_as_rect());
    assert!(!RectF::from_xywh(
        k_min_int_f - 200.0,
        k_min_int_f + 200.0,
        k_max_int_f + 200.0,
        k_max_int_f + 200.0
    )
    .is_expressible_as_rect());
    assert!(!RectF::from_xywh(
        k_min_int_f + 200.0,
        k_min_int_f - 200.0,
        k_max_int_f + 200.0,
        k_max_int_f + 200.0
    )
    .is_expressible_as_rect());
    assert!(!RectF::from_xywh(
        k_min_int_f + 200.0,
        k_min_int_f + 200.0,
        k_max_int_f + 200.0,
        k_max_int_f - 200.0
    )
    .is_expressible_as_rect());
    assert!(!RectF::from_xywh(
        k_min_int_f + 200.0,
        k_min_int_f + 200.0,
        k_max_int_f - 200.0,
        k_max_int_f + 200.0
    )
    .is_expressible_as_rect());
    assert!(
        RectF::from_xywh(0.0, 0.0, k_max_int_f - 200.0, k_max_int_f - 200.0)
            .is_expressible_as_rect()
    );
    assert!(
        !RectF::from_xywh(200.0, 0.0, k_max_int_f + 200.0, k_max_int_f - 200.0)
            .is_expressible_as_rect()
    );
    assert!(
        !RectF::from_xywh(0.0, 200.0, k_max_int_f - 200.0, k_max_int_f + 200.0)
            .is_expressible_as_rect()
    );
    assert!(
        !RectF::from_xywh(0.0, 0.0, k_max_int_f + 200.0, k_max_int_f - 200.0)
            .is_expressible_as_rect()
    );
    assert!(
        !RectF::from_xywh(0.0, 0.0, k_max_int_f - 200.0, k_max_int_f + 200.0)
            .is_expressible_as_rect()
    );
    assert!(!RectF::from_xywh(k_infinity, 0.0, 1.0, 1.0).is_expressible_as_rect());
    assert!(!RectF::from_xywh(0.0, k_infinity, 1.0, 1.0).is_expressible_as_rect());
    assert!(!RectF::from_xywh(0.0, 0.0, k_infinity, 1.0).is_expressible_as_rect());
    assert!(!RectF::from_xywh(0.0, 0.0, 1.0, k_infinity).is_expressible_as_rect());
}

#[test]
fn is_finite() {
    let k_max_float = f32::MAX;
    let k_infinity = f32::INFINITY;
    let k_nan = f32::NAN;
    assert!(RectF::default().is_finite());
    assert!(RectF::from_xywh(-10.0, -20.0, 30.0, 40.0).is_finite());
    assert!(RectF::from_xywh(-k_max_float, -k_max_float, k_max_float, k_max_float).is_finite());
    assert!(!RectF::from_xywh(k_infinity, 0.0, 1.0, 1.0).is_finite());
    assert!(!RectF::from_xywh(0.0, -k_infinity, 1.0, 1.0).is_finite());
    assert!(!RectF::from_xywh(0.0, 0.0, k_infinity, 1.0).is_finite());
    assert!(!RectF::from_xywh(0.0, 0.0, 1.0, k_infinity).is_finite());
    assert!(!RectF::from_xywh(k_nan, 0.0, 1.0, 1.0).is_finite());
    assert!(!RectF::from_xywh(0.0, k_nan, 1.0, 1.0).is_finite());
    // Finite origin and size, but the right/bottom edge overflows float.
    assert!(!RectF::from_xywh(k_max_float, 0.0, k_max_float, 1.0).is_finite());
    assert!(!RectF::from_xywh(0.0, k_max_float, 1.0, k_max_float).is_finite());
}

#[test]
fn offset() {
    let mut f = RectF::from_xywh(1.1, 2.2, 3.3, 4.4);
    assert_eq!(
        RectF::from_xywh(2.2, 1.1, 3.3, 4.4),
        f + Vector2dF::new(1.1, -1.1)
    );
    assert_eq!(
        RectF::from_xywh(2.2, 1.1, 3.3, 4.4),
        Vector2dF::new(1.1, -1.1) + f
    );
    f += Vector2dF::new(1.1, -1.1);
    assert_eq!(RectF::from_xywh(2.2, 1.1, 3.3, 4.4), f);
    assert_eq!(
        RectF::from_xywh(1.1, 2.2, 3.3, 4.4),
        f - Vector2dF::new(1.1, -1.1)
    );
    f -= Vector2dF::new(1.1, -1.1);
    assert_eq!(RectF::from_xywh(1.1, 2.2, 3.3, 4.4), f);
}

#[test]
fn corners() {
    let f = RectF::from_xywh(1.1, 2.1, 3.1, 4.1);
    assert_eq!(PointF::new(1.1, 2.1), *f.origin());
    assert_eq!(PointF::new(4.2, 2.1), f.top_right());
    assert_eq!(PointF::new(1.1, 6.2), f.bottom_left());
    assert_eq!(PointF::new(4.2, 6.2), f.bottom_right());
}

#[test]
fn centers() {
    let f = RectF::from_xywh(10.1, 20.2, 30.3, 40.4);
    assert_eq!(PointF::new(10.1, 40.4), f.left_center());
    assert_eq!(PointF::new(25.25, 20.2), f.top_center());
    assert_eq!(PointF::new(40.4, 40.4), f.right_center());
    assert_eq!(25.25, f.bottom_center().x());
    assert!((f.bottom_center().y() - 60.6).abs() <= 0.001);
}

#[test]
fn transpose() {
    let mut f = RectF::from_xywh(10.1, 20.2, 30.3, 40.4);
    f.transpose();
    assert_eq!(RectF::from_xywh(20.2, 10.1, 40.4, 30.3), f);
}

#[test]
fn manhattan_distance_to_point() {
    let f = RectF::from_xywh(1.1, 2.1, 3.1, 4.1);
    assert_float_eq(0.0, f.manhattan_distance_to_point(&PointF::new(1.1, 2.1)));
    assert_float_eq(0.0, f.manhattan_distance_to_point(&PointF::new(4.2, 6.0)));
    assert_float_eq(0.0, f.manhattan_distance_to_point(&PointF::new(2.0, 4.0)));
    assert_float_eq(3.2, f.manhattan_distance_to_point(&PointF::new(0.0, 0.0)));
    assert_float_eq(2.1, f.manhattan_distance_to_point(&PointF::new(2.0, 0.0)));
    assert_float_eq(2.9, f.manhattan_distance_to_point(&PointF::new(5.0, 0.0)));
    assert_float_eq(0.8, f.manhattan_distance_to_point(&PointF::new(5.0, 4.0)));
    assert_float_eq(2.6, f.manhattan_distance_to_point(&PointF::new(5.0, 8.0)));
    assert_float_eq(1.8, f.manhattan_distance_to_point(&PointF::new(3.0, 8.0)));
    assert_float_eq(1.9, f.manhattan_distance_to_point(&PointF::new(0.0, 7.0)));
    assert_float_eq(1.1, f.manhattan_distance_to_point(&PointF::new(0.0, 3.0)));
}

#[test]
fn manhattan_internal_distance() {
    let f = RectF::from_xywh(0.0, 0.0, 400.0, 400.0);
    let k_epsilon = f32::EPSILON;
    assert_float_eq(
        0.0,
        f.manhattan_internal_distance(&RectF::from_xywh(-1.0, 0.0, 2.0, 1.0)),
    );
    assert_float_eq(
        k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(400.0, 0.0, 1.0, 400.0)),
    );
    assert_float_eq(
        2.0 * k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(-100.0, -100.0, 100.0, 100.0)),
    );
    assert_float_eq(
        1.0 + k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(-101.0, 100.0, 100.0, 100.0)),
    );
    assert_float_eq(
        2.0 + 2.0 * k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(-101.0, -101.0, 100.0, 100.0)),
    );
    assert_float_eq(
        433.0 + 2.0 * k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(630.0, 603.0, 100.0, 100.0)),
    );
    assert_float_eq(
        0.0,
        f.manhattan_internal_distance(&RectF::from_xywh(-1.0, 0.0, 1.1, 1.0)),
    );
    assert_float_eq(
        0.1 + k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(-1.5, 0.0, 1.4, 1.0)),
    );
    assert_float_eq(
        k_epsilon,
        f.manhattan_internal_distance(&RectF::from_xywh(-1.5, 0.0, 1.5, 1.0)),
    );
}

#[test]
fn inset() {
    let mut r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    r.inset_uniform(0.0);
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);
    r.inset_uniform(1.5);
    assert_rectf_eq(RectF::from_xywh(11.5, 21.5, 27.0, 37.0), r);
    r.inset_uniform(-1.5);
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);

    r.inset(InsetsF::vh(2.25, 1.5));
    assert_rectf_eq(RectF::from_xywh(11.5, 22.25, 27.0, 35.5), r);
    r.inset(InsetsF::vh(-2.25, -1.5));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);

    // The parameters are left, top, right, bottom.
    r.inset(InsetsF::tlbr(2.25, 1.5, 4.0, 3.75));
    assert_rectf_eq(RectF::from_xywh(11.5, 22.25, 24.75, 33.75), r);
    r.inset(InsetsF::tlbr(-2.25, -1.5, -4.0, -3.75));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);

    // InsetsF parameters are top, right, bottom, left.
    r.inset(InsetsF::tlbr(1.5, 2.25, 3.75, 4.0));
    assert_rectf_eq(RectF::from_xywh(12.25, 21.5, 23.75, 34.75), r);
    r.inset(InsetsF::tlbr(-1.5, -2.25, -3.75, -4.0));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);
}

#[test]
fn outset() {
    let mut r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    r.outset_uniform(0.0);
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);
    r.outset_uniform(1.5);
    assert_rectf_eq(RectF::from_xywh(8.5, 18.5, 33.0, 43.0), r);
    r.outset_uniform(-1.5);
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);

    r.outset(OutsetsF::vh(2.25, 1.5));
    assert_rectf_eq(RectF::from_xywh(8.5, 17.75, 33.0, 44.5), r);
    r.outset(OutsetsF::vh(-2.25, -1.5));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);

    r.outset(OutsetsF::tlbr(2.25, 1.5, 4.0, 3.75));
    assert_rectf_eq(RectF::from_xywh(8.5, 17.75, 35.25, 46.25), r);
    r.outset(OutsetsF::tlbr(-2.25, -1.5, -4.0, -3.75));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 30.0, 40.0), r);
}

#[test]
fn inset_clamped() {
    let mut r = RectF::from_xywh(10.0, 20.0, 30.0, 40.0);
    r.inset_uniform(18.0);
    assert_rectf_eq(RectF::from_xywh(28.0, 38.0, 0.0, 4.0), r);
    r.inset_uniform(-18.0);
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 36.0, 40.0), r);

    r.inset(InsetsF::vh(30.0, 15.0));
    assert_rectf_eq(RectF::from_xywh(25.0, 50.0, 6.0, 0.0), r);
    r.inset(InsetsF::vh(-30.0, -15.0));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 36.0, 60.0), r);

    r.inset(InsetsF::tlbr(30.0, 20.0, 50.0, 40.0));
    assert_rectf_eq(RectF::from_xywh(30.0, 50.0, 0.0, 0.0), r);
    r.inset(InsetsF::tlbr(-30.0, -20.0, -50.0, -40.0));
    assert_rectf_eq(RectF::from_xywh(10.0, 20.0, 60.0, 80.0), r);
}

#[test]
fn inclusive_intersect() {
    let mut rect = RectF::from_xywh(11.0, 12.0, 0.0, 0.0);
    assert!(rect.inclusive_intersect(&RectF::from_xywh(11.0, 12.0, 13.0, 14.0)));
    assert_rectf_eq(RectF::from_xywh(11.0, 12.0, 0.0, 0.0), rect);

    rect = RectF::from_xywh(11.0, 12.0, 13.0, 14.0);
    assert!(rect.inclusive_intersect(&RectF::from_xywh(24.0, 8.0, 0.0, 7.0)));
    assert_rectf_eq(RectF::from_xywh(24.0, 12.0, 0.0, 3.0), rect);

    rect = RectF::from_xywh(11.0, 12.0, 13.0, 14.0);
    assert!(rect.inclusive_intersect(&RectF::from_xywh(9.0, 15.0, 4.0, 0.0)));
    assert_rectf_eq(RectF::from_xywh(11.0, 15.0, 2.0, 0.0), rect);

    rect = RectF::from_xywh(11.0, 12.0, 0.0, 14.0);
    assert!(!rect.inclusive_intersect(&RectF::from_xywh(12.0, 13.0, 15.0, 16.0)));
    assert_rectf_eq(RectF::default(), rect);
}

#[test]
fn maximum_covered_rect_test() {
    let r = RectF::from_xywh;
    // X aligned and intersect: unite.
    assert_eq!(
        r(10.0, 20.0, 30.0, 60.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(10.0, 30.0, 30.0, 50.0))
    );
    // X aligned and adjacent: unite.
    assert_eq!(
        r(10.0, 20.0, 30.0, 90.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(10.0, 60.0, 30.0, 50.0))
    );
    // X aligned and separate: choose the bigger one.
    assert_eq!(
        r(10.0, 61.0, 30.0, 50.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(10.0, 61.0, 30.0, 50.0))
    );
    // Y aligned and intersect: unite.
    assert_eq!(
        r(10.0, 20.0, 60.0, 40.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(30.0, 20.0, 40.0, 40.0))
    );
    // Y aligned and adjacent: unite.
    assert_eq!(
        r(10.0, 20.0, 70.0, 40.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(40.0, 20.0, 40.0, 40.0))
    );
    // Y aligned and separate: choose the bigger one.
    assert_eq!(
        r(41.0, 20.0, 40.0, 40.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(41.0, 20.0, 40.0, 40.0))
    );
    // Get the biggest expanded intersection.
    assert_eq!(
        r(0.0, 0.0, 9.0, 19.0),
        maximum_covered_rect(&r(0.0, 0.0, 10.0, 10.0), &r(0.0, 9.0, 9.0, 10.0))
    );
    assert_eq!(
        r(0.0, 0.0, 19.0, 9.0),
        maximum_covered_rect(&r(0.0, 0.0, 10.0, 10.0), &r(9.0, 0.0, 10.0, 9.0))
    );
    // Otherwise choose the bigger one.
    assert_eq!(
        r(20.0, 30.0, 40.0, 50.0),
        maximum_covered_rect(&r(10.0, 20.0, 30.0, 40.0), &r(20.0, 30.0, 40.0, 50.0))
    );
    assert_eq!(
        r(10.0, 20.0, 40.0, 50.0),
        maximum_covered_rect(&r(10.0, 20.0, 40.0, 50.0), &r(20.0, 30.0, 30.0, 40.0))
    );
    assert_eq!(
        r(10.0, 20.0, 40.0, 50.0),
        maximum_covered_rect(&r(10.0, 20.0, 40.0, 50.0), &r(20.0, 30.0, 40.0, 50.0))
    );
}

#[test]
fn closest_point() {
    //         r.x()=50   r.right()=350
    //            |          |
    //        1   |    2     |  3
    //      ------+----------+--------r.y()=100
    //        4   |    5(in) |  6
    //      ------+----------+--------r.bottom()=250
    //        7   |    8     |  9
    let r = RectF::from_xywh(50.0, 100.0, 300.0, 150.0);
    let p = PointF::new;
    // 1
    assert_eq!(p(50.0, 100.0), r.closest_point(&p(10.0, 20.0)));
    // 2
    assert_eq!(p(110.0, 100.0), r.closest_point(&p(110.0, 80.0)));
    // 3
    assert_eq!(p(350.0, 100.0), r.closest_point(&p(400.0, 80.0)));
    // 4
    assert_eq!(p(50.0, 110.0), r.closest_point(&p(10.0, 110.0)));
    // 5
    assert_eq!(p(50.0, 100.0), r.closest_point(&p(50.0, 100.0)));
    assert_eq!(p(150.0, 100.0), r.closest_point(&p(150.0, 100.0)));
    assert_eq!(p(350.0, 100.0), r.closest_point(&p(350.0, 100.0)));
    assert_eq!(p(350.0, 150.0), r.closest_point(&p(350.0, 150.0)));
    assert_eq!(p(350.0, 250.0), r.closest_point(&p(350.0, 250.0)));
    assert_eq!(p(150.0, 250.0), r.closest_point(&p(150.0, 250.0)));
    assert_eq!(p(50.0, 250.0), r.closest_point(&p(50.0, 250.0)));
    assert_eq!(p(50.0, 150.0), r.closest_point(&p(50.0, 150.0)));
    assert_eq!(p(150.0, 150.0), r.closest_point(&p(150.0, 150.0)));
    // 6
    assert_eq!(p(350.0, 150.0), r.closest_point(&p(380.0, 150.0)));
    // 7
    assert_eq!(p(50.0, 250.0), r.closest_point(&p(10.0, 280.0)));
    // 8
    assert_eq!(p(180.0, 250.0), r.closest_point(&p(180.0, 300.0)));
    // 9
    assert_eq!(p(350.0, 250.0), r.closest_point(&p(450.0, 450.0)));
}

#[test]
fn map_rect_test() {
    let r = RectF::from_xywh;
    assert_rectf_eq(
        RectF::default(),
        map_rect(&RectF::default(), &RectF::default(), &RectF::default()),
    );
    assert_rectf_eq(
        RectF::default(),
        map_rect(
            &r(1.0, 2.0, 3.0, 4.0),
            &RectF::default(),
            &r(5.0, 6.0, 7.0, 8.0),
        ),
    );
    assert_rectf_eq(
        r(1.0, 2.0, 3.0, 4.0),
        map_rect(
            &r(1.0, 2.0, 3.0, 4.0),
            &r(5.0, 6.0, 7.0, 8.0),
            &r(5.0, 6.0, 7.0, 8.0),
        ),
    );
    assert_rectf_eq(
        r(5.0, 6.0, 7.0, 8.0),
        map_rect(
            &r(1.0, 2.0, 3.0, 4.0),
            &r(1.0, 2.0, 3.0, 4.0),
            &r(5.0, 6.0, 7.0, 8.0),
        ),
    );
    assert_rectf_eq(
        r(200.0, 300.0, 300.0, 400.0),
        map_rect(
            &r(1.0, 2.0, 3.0, 4.0),
            &r(0.0, 1.0, 6.0, 8.0),
            &r(100.0, 200.0, 600.0, 800.0),
        ),
    );
    assert_rectf_eq(
        r(1.0, 2.0, 3.0, 4.0),
        map_rect(
            &r(200.0, 300.0, 300.0, 400.0),
            &r(100.0, 200.0, 600.0, 800.0),
            &r(0.0, 1.0, 6.0, 8.0),
        ),
    );
}

#[test]
fn approximately_equal() {
    let rect1 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    let rect2 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    assert!(rect1.approximately_equal(&rect2, 0.0, 0.0));
    assert!(rect1.approximately_equal(&rect2, 0.001, 0.001));
    assert!(rect1.approximately_equal(&rect2, 0.001, 0.00001));
    assert!(rect1.approximately_equal(&rect2, 0.00001, 0.001));
    assert!(rect1.approximately_equal(&rect2, 0.00001, 0.00001));

    let rect3 = RectF::from_xywh(9.999965732_f64 as f32, 20.0, 1920.0, 1080.0);
    let rect4 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    assert!(!rect3.approximately_equal(&rect4, 0.0, 0.0));
    assert!(rect3.approximately_equal(&rect4, 0.001, 0.001));
    assert!(rect3.approximately_equal(&rect4, 0.001, 0.000001));
    assert!(!rect3.approximately_equal(&rect4, 0.000001, 0.001));
    assert!(!rect3.approximately_equal(&rect4, 0.000001, 0.000001));

    let rect5 = RectF::from_xywh(10.0, 20.000001, 1920.0, 1080.0);
    let rect6 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    assert!(!rect5.approximately_equal(&rect6, 0.0, 0.0));
    assert!(rect5.approximately_equal(&rect6, 0.001, 0.001));
    assert!(!rect5.approximately_equal(&rect6, 0.001, 0.0000001));
    assert!(rect5.approximately_equal(&rect6, 0.0000001, 0.001));
    assert!(!rect5.approximately_equal(&rect6, 0.0000001, 0.0000001));

    let rect7 = RectF::from_xywh(10.0, 20.0, 1919.99987792969_f64 as f32, 1080.0);
    let rect8 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    assert!(!rect7.approximately_equal(&rect8, 0.0, 0.0));
    assert!(rect7.approximately_equal(&rect8, 0.001, 0.001));
    assert!(rect7.approximately_equal(&rect8, 0.001, 0.00001));
    assert!(!rect7.approximately_equal(&rect8, 0.00001, 0.001));
    assert!(!rect7.approximately_equal(&rect8, 0.00001, 0.00001));

    let rect9 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0001);
    let rect10 = RectF::from_xywh(10.0, 20.0, 1920.0, 1080.0);
    assert!(!rect9.approximately_equal(&rect10, 0.0, 0.0));
    assert!(rect9.approximately_equal(&rect10, 0.001, 0.001));
    assert!(!rect9.approximately_equal(&rect10, 0.001, 0.000001));
    assert!(rect9.approximately_equal(&rect10, 0.000001, 0.001));
    assert!(!rect9.approximately_equal(&rect10, 0.000001, 0.000001));
}
