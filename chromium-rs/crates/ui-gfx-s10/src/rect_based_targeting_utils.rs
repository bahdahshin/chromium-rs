// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/views/rect_based_targeting_utils.h` and `.cc`: the helpers that choose
//! between point-based and rectangle-based targeting of a view.

use ui_gfx_s1::geometry::{Point, Size};
use ui_gfx_s2::geometry::Rect;

/// `gfx::Size::GetArea` of the C++ code. Its `CHECK` fails when the area does
/// not fit in an `int`.
///
/// # Panics
///
/// Panics if the area overflows `i32`, as the C++ `CHECK` does.
fn area_of(size: &Size) -> i32 {
    let area = size.get_checked_area();
    assert!(area.is_some(), "Size::GetArea overflows int");
    area.unwrap_or(0)
}

/// `UsePointBasedTargeting`: true for a rectangle of exactly one pixel.
pub fn use_point_based_targeting(rect: &Rect) -> bool {
    rect.width() == 1 && rect.height() == 1
}

/// `PercentCoveredBy`: the fraction of `rect_1` that `rect_2` covers. It is 0
/// when `rect_1` has no area.
///
/// # Panics
///
/// Panics if an area overflows `i32`, as `Size::GetArea` does in C++.
pub fn percent_covered_by(rect_1: &Rect, rect_2: &Rect) -> f32 {
    let mut intersection = *rect_1;
    intersection.intersect(rect_2);
    let intersect_area = area_of(intersection.size());
    let rect_1_area = area_of(rect_1.size());
    if rect_1_area != 0 {
        intersect_area as f32 / rect_1_area as f32
    } else {
        0.0
    }
}

/// `DistanceSquaredFromCenterToPoint`: the squared distance from the center of
/// `rect` to `point`, in integer arithmetic as in C++.
pub fn distance_squared_from_center_to_point(point: &Point, rect: &Rect) -> i32 {
    let center_point = rect.center_point();
    let dx = center_point.x() - point.x();
    let dy = center_point.y() - point.y();
    (dx * dx) + (dy * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_point_based_targeting_only_for_one_pixel() {
        let rect_1 = Rect::from_xywh(-22, 30, 1, 1);
        let rect_2 = Rect::from_xywh(0, 0, 34, 55);
        let rect_3 = Rect::from_xywh(12, 12, 1, 0);
        let rect_4 = Rect::from_xywh(12, 120, 0, 0);
        assert!(use_point_based_targeting(&rect_1));
        assert!(!use_point_based_targeting(&rect_2));
        assert!(!use_point_based_targeting(&rect_3));
        assert!(!use_point_based_targeting(&rect_4));
    }

    #[test]
    fn percent_covered_by_values() {
        let rect_1 = Rect::from_xywh(0, 0, 300, 120);
        let rect_2 = Rect::from_xywh(20, 10, 30, 90);
        let rect_3 = Rect::from_xywh(160, 50, 150, 85);
        let rect_4 = Rect::from_xywh(20, 55, 0, 15);
        let error = 0.001f32;
        assert_eq!(1.0f32, percent_covered_by(&rect_1, &rect_1));
        assert_eq!(0.075f32, percent_covered_by(&rect_1, &rect_2));
        assert_eq!(1.0f32, percent_covered_by(&rect_2, &rect_1));
        assert_eq!(0.0f32, percent_covered_by(&rect_2, &rect_3));
        assert!((0.272f32 - percent_covered_by(&rect_1, &rect_3)).abs() < error);
        assert!((0.768f32 - percent_covered_by(&rect_3, &rect_1)).abs() < error);
        assert_eq!(0.0f32, percent_covered_by(&rect_2, &rect_4));
        assert_eq!(0.0f32, percent_covered_by(&rect_4, &rect_2));
    }

    #[test]
    fn distance_squared_from_center() {
        let rect_1 = Rect::from_xywh(0, 0, 10, 10);
        let rect_2 = Rect::from_xywh(20, 0, 80, 10);
        let rect_3 = Rect::from_xywh(0, 20, 10, 20);
        let point_1 = Point::new(5, 5);
        let point_2 = Point::new(25, 5);
        let point_3 = Point::new(11, 15);
        let point_4 = Point::new(33, 44);
        assert_eq!(0, distance_squared_from_center_to_point(&point_1, &rect_1));
        assert_eq!(
            1225,
            distance_squared_from_center_to_point(&point_2, &rect_2)
        );
        assert_eq!(
            3025,
            distance_squared_from_center_to_point(&point_1, &rect_2)
        );
        assert_eq!(
            1025,
            distance_squared_from_center_to_point(&point_2, &rect_3)
        );
        assert_eq!(
            2501,
            distance_squared_from_center_to_point(&point_3, &rect_2)
        );
        assert_eq!(
            136,
            distance_squared_from_center_to_point(&point_3, &rect_1)
        );
        assert_eq!(
            980,
            distance_squared_from_center_to_point(&point_4, &rect_3)
        );
    }
}
