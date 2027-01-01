// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/selection/area_of_interest.{h,cc}`.

use ui_gfx_s1::geometry::{Point, Size};
use ui_gfx_s2::geometry::Rect;

/// Selection geometry in physical screenshot pixel coordinates: either a
/// rectangle or the vertices of a polyline.
#[derive(Clone, Debug, PartialEq)]
pub enum Bounds {
    Rect(Rect),
    Polyline(Vec<Point>),
}

impl Default for Bounds {
    /// The first alternative of the C++ variant, a default `gfx::Rect`.
    fn default() -> Self {
        Bounds::Rect(Rect::from_xywh(0, 0, 0, 0))
    }
}

/// Selection-specific area of interest within a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaOfInterest {
    pub bounds: Bounds,
    /// UTF-16 code units, as `std::u16string` holds them.
    pub selected_text: Option<Vec<u16>>,
    /// UTF-16 code units, as `std::u16string` holds them.
    pub text_surrounding_selection: Option<Vec<u16>>,
    /// Whether `bounds` corresponds to a text selection rather than a manually
    /// drawn spatial region.
    pub is_text_selection: bool,
}

impl AreaOfInterest {
    /// Returns the enclosing pixel bounding rectangle for `bounds`, or `None`
    /// for an empty polyline. See [`get_bounding_rect`].
    pub fn get_bounding_rect(&self, image_size: &Size) -> Option<Rect> {
        get_bounding_rect(&self.bounds, image_size)
    }
}

/// Computes the enclosing pixel bounding rectangle for `bounds`. Returns `None`
/// for an empty polyline. When `image_size` is non-empty and an in-bounds
/// polyline is collinear (or a single point), expands the degenerate axis by
/// 1px within `image_size`, so that downstream cropping and highlighting
/// receive a non-empty rectangle.
pub fn get_bounding_rect(bounds: &Bounds, image_size: &Size) -> Option<Rect> {
    match bounds {
        Bounds::Rect(rect) => Some(*rect),
        Bounds::Polyline(coordinates) => {
            let (first, rest) = coordinates.split_first()?;
            let mut min_x = first.x();
            let mut max_x = min_x;
            let mut min_y = first.y();
            let mut max_y = min_y;
            for pt in rest {
                min_x = min_x.min(pt.x());
                max_x = max_x.max(pt.x());
                min_y = min_y.min(pt.y());
                max_y = max_y.max(pt.y());
            }
            if !image_size.is_empty() && (min_x == max_x || min_y == max_y) {
                let axis_in_bounds = |min_v: i32, max_v: i32, limit: i32| {
                    if min_v == max_v {
                        min_v >= 0 && min_v <= limit
                    } else {
                        max_v > 0 && min_v < limit
                    }
                };
                let expand_if_degenerate = |min_v: &mut i32, max_v: &mut i32, limit: i32| {
                    if *min_v != *max_v {
                        return;
                    }
                    if *min_v == limit {
                        *min_v -= 1;
                    } else {
                        *max_v += 1;
                    }
                };
                if axis_in_bounds(min_x, max_x, image_size.width())
                    && axis_in_bounds(min_y, max_y, image_size.height())
                {
                    expand_if_degenerate(&mut min_x, &mut max_x, image_size.width());
                    expand_if_degenerate(&mut min_y, &mut max_y, image_size.height());
                }
            }
            let mut rect = Rect::from_xywh(0, 0, 0, 0);
            rect.set_by_bounds(min_x, min_y, max_x, max_y);
            Some(rect)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: i32, height: i32) -> Size {
        Size::new(width, height)
    }

    #[test]
    fn rect_bounds_are_returned_unchanged() {
        let rect = Rect::from_xywh(3, 4, 5, 6);
        let area = AreaOfInterest {
            bounds: Bounds::Rect(rect),
            ..Default::default()
        };
        assert_eq!(Some(rect), area.get_bounding_rect(&size(100, 100)));
        assert!(!area.is_text_selection);
    }

    #[test]
    fn empty_polyline_has_no_rect() {
        let area = AreaOfInterest {
            bounds: Bounds::Polyline(vec![]),
            ..Default::default()
        };
        assert_eq!(None, area.get_bounding_rect(&size(100, 100)));
    }

    #[test]
    fn polyline_bounding_box() {
        let bounds = Bounds::Polyline(vec![
            Point::new(10, 20),
            Point::new(4, 30),
            Point::new(12, 7),
        ]);
        let rect = get_bounding_rect(&bounds, &size(100, 100)).expect("has points");
        assert_eq!(Rect::from_xywh(4, 7, 8, 23), rect);
    }

    #[test]
    fn vertical_line_is_expanded_by_one_pixel() {
        let bounds = Bounds::Polyline(vec![Point::new(5, 2), Point::new(5, 9)]);
        let rect = get_bounding_rect(&bounds, &size(100, 100)).expect("has points");
        assert_eq!(Rect::from_xywh(5, 2, 1, 7), rect);
    }

    #[test]
    fn point_at_right_edge_expands_to_the_left() {
        // A single point at x == width: min_x == limit, so min_x decreases.
        let bounds = Bounds::Polyline(vec![Point::new(100, 50)]);
        let rect = get_bounding_rect(&bounds, &size(100, 100)).expect("has points");
        assert_eq!(Rect::from_xywh(99, 50, 1, 1), rect);
    }

    #[test]
    fn degenerate_line_is_not_expanded_without_an_image_size() {
        let bounds = Bounds::Polyline(vec![Point::new(5, 2), Point::new(5, 9)]);
        let rect = get_bounding_rect(&bounds, &size(0, 0)).expect("has points");
        assert_eq!(Rect::from_xywh(5, 2, 0, 7), rect);
    }

    #[test]
    fn degenerate_line_outside_the_image_is_not_expanded() {
        let bounds = Bounds::Polyline(vec![Point::new(500, 2), Point::new(500, 9)]);
        let rect = get_bounding_rect(&bounds, &size(100, 100)).expect("has points");
        assert_eq!(Rect::from_xywh(500, 2, 0, 7), rect);
    }
}
