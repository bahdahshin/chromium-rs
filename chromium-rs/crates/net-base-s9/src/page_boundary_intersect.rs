// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `pdf/draw_utils/page_boundary_intersect.h` and `.cc`: where the line from a
//! point inside a page to a point outside of it crosses the page boundary.

use ui_gfx_s1::geometry::PointF;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `gfx::Rect` considers points on its bottom and right border to be outside
/// the rect. This moves the result inwards, so that it stays within the page.
const BOUNDARY_EPSILON: f32 = 0.0001;

/// `CalculatePageBoundaryIntersectPoint`. `page_rect` must be non-empty,
/// `inside_point` must be inside it and `outside_point` must be outside it.
///
/// # Panics
///
/// Panics if one of these conditions does not hold, as the C++ `CHECK`s do.
pub fn calculate_page_boundary_intersect_point(
    page_rect: &Rect,
    inside_point: &PointF,
    outside_point: &PointF,
) -> PointF {
    let rect = RectF::from(*page_rect);
    assert!(!rect.is_empty());
    assert!(rect.contains(inside_point));
    assert!(!rect.contains(outside_point));

    let x_diff = outside_point.x() - inside_point.x();
    let y_diff = outside_point.y() - inside_point.y();

    // The slope would divide by zero.
    if x_diff == 0.0 {
        if y_diff > 0.0 {
            return PointF::new(inside_point.x(), rect.bottom() - BOUNDARY_EPSILON);
        }
        return PointF::new(inside_point.x(), rect.y());
    }

    // Dividing by the slope would divide by zero.
    if y_diff == 0.0 {
        if x_diff > 0.0 {
            return PointF::new(rect.right() - BOUNDARY_EPSILON, inside_point.y());
        }
        return PointF::new(rect.x(), inside_point.y());
    }

    // Where the line would cross the vertical and horizontal boundaries, if
    // both the line and the boundary lines were infinitely long.
    let slope = y_diff / x_diff;

    let left_or_right = if x_diff > 0.0 {
        let y_distance = (rect.right() - inside_point.x()) * slope;
        PointF::new(
            rect.right() - BOUNDARY_EPSILON,
            inside_point.y() + y_distance,
        )
    } else {
        let y_distance = (inside_point.x() - rect.x()) * slope;
        PointF::new(rect.x(), inside_point.y() - y_distance)
    };

    let top_or_bottom = if y_diff > 0.0 {
        let x_distance = (rect.bottom() - inside_point.y()) / slope;
        PointF::new(
            inside_point.x() + x_distance,
            rect.bottom() - BOUNDARY_EPSILON,
        )
    } else {
        let x_distance = (inside_point.y() - rect.y()) / slope;
        PointF::new(inside_point.x() - x_distance, rect.y())
    };

    // The result closest to `inside_point`.
    let left_or_right_length = distance(&left_or_right, inside_point);
    let top_or_bottom_length = distance(&top_or_bottom, inside_point);
    if left_or_right_length < top_or_bottom_length {
        left_or_right
    } else {
        top_or_bottom
    }
}

/// `(a - b).Length()` for `PointF`, computed in `f32` as the C++ does.
fn distance(a: &PointF, b: &PointF) -> f32 {
    let dx = a.x() - b.x();
    let dy = a.y() - b.y();
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(5, 10, 20, 30)
    }
    const TOLERANCE: f32 = 0.001;

    fn assert_point_near(expected: PointF, actual: PointF) {
        assert!(
            (expected.x() - actual.x()).abs() <= TOLERANCE
                && (expected.y() - actual.y()).abs() <= TOLERANCE,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn left() {
        assert_point_near(
            PointF::new(5.0, 13.3333),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(0.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 20.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(0.0, 20.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 33.3333),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(0.0, 40.0),
            ),
        );
    }

    #[test]
    fn top() {
        assert_point_near(
            PointF::new(10.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(5.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(15.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(15.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(17.5, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(20.0, 0.0),
            ),
        );
    }

    #[test]
    fn right() {
        assert_point_near(
            PointF::new(25.0, 16.6667),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(30.0, 15.0),
            ),
        );
        assert_point_near(
            PointF::new(25.0, 20.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(30.0, 20.0),
            ),
        );
        assert_point_near(
            PointF::new(25.0, 23.3333),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(30.0, 25.0),
            ),
        );
    }

    #[test]
    fn bottom() {
        assert_point_near(
            PointF::new(8.3333, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(5.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(15.0, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(15.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(18.3333, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 20.0),
                &PointF::new(20.0, 50.0),
            ),
        );
    }

    #[test]
    fn border_going_outwards() {
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(10.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(15.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 10.0),
                &PointF::new(10.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(10.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 30.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 30.0),
                &PointF::new(30.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(30.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(20.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(20.0, 39.9999),
                &PointF::new(15.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(15.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 30.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 30.0),
                &PointF::new(0.0, 10.0),
            ),
        );
    }

    #[test]
    fn border_going_across_page() {
        assert_point_near(
            PointF::new(12.5, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(15.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(15.0, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 10.0),
                &PointF::new(15.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 34.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(0.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(22.5, 40.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 30.0),
                &PointF::new(20.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(21.25, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(20.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(20.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(20.0, 39.9999),
                &PointF::new(20.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(16.25, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(20.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(25.0, 26.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 30.0),
                &PointF::new(80.0, 15.0),
            ),
        );
    }

    #[test]
    fn border_top_bottom_edge() {
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(0.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 10.0),
                &PointF::new(0.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(0.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(30.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(15.0, 10.0),
                &PointF::new(30.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(30.0, 10.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(0.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(20.0, 39.9999),
                &PointF::new(0.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(0.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(30.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(20.0, 39.9999),
                &PointF::new(30.0, 40.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(30.0, 40.0),
            ),
        );
    }

    #[test]
    fn border_left_right_edge() {
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(5.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 30.0),
                &PointF::new(5.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(5.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 10.0),
                &PointF::new(5.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 30.0),
                &PointF::new(5.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(5.0, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(5.0, 39.9999),
                &PointF::new(5.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(25.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 30.0),
                &PointF::new(25.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 10.0),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(25.0, 0.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 10.0),
                &PointF::new(25.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 30.0),
                &PointF::new(25.0, 50.0),
            ),
        );
        assert_point_near(
            PointF::new(24.9999, 39.9999),
            calculate_page_boundary_intersect_point(
                &rect(),
                &PointF::new(24.9999, 39.9999),
                &PointF::new(25.0, 50.0),
            ),
        );
    }
}
