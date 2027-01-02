// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/mojom/arc_gfx_mojom_traits.cc`.
//!
//! The C++ `StructTraits` getters read a `gfx::Rect` or `gfx::Range` into the
//! mojom data views. The reads are the only logic, so they are the functions
//! below: they take the fields of the data view and give back the value, or
//! `None` when the C++ `Read` returns false.

use ui_gfx_s1::range::Range;
use ui_gfx_s2::geometry::rect::Rect;

/// `StructTraits<arc::mojom::RectDataView, gfx::Rect>::left`.
pub fn rect_left(rect: &Rect) -> i32 {
    rect.x()
}

/// `StructTraits<arc::mojom::RectDataView, gfx::Rect>::top`.
pub fn rect_top(rect: &Rect) -> i32 {
    rect.y()
}

/// `StructTraits<arc::mojom::RectDataView, gfx::Rect>::right`.
pub fn rect_right(rect: &Rect) -> i32 {
    rect.right()
}

/// `StructTraits<arc::mojom::RectDataView, gfx::Rect>::bottom`.
pub fn rect_bottom(rect: &Rect) -> i32 {
    rect.bottom()
}

/// `StructTraits<arc::mojom::RangeDataView, gfx::Range>::start`.
pub fn range_start(range: &Range) -> u32 {
    range.start() as u32
}

/// `StructTraits<arc::mojom::RangeDataView, gfx::Range>::end`.
pub fn range_end(range: &Range) -> u32 {
    range.end() as u32
}

/// `StructTraits<arc::mojom::RectDataView, gfx::Rect>::Read`. Returns `None` if
/// the right edge is left of the left edge, or the bottom edge is above the top.
pub fn read_rect(left: i32, top: i32, right: i32, bottom: i32) -> Option<Rect> {
    if right < left || bottom < top {
        return None;
    }
    Some(Rect::from_xywh(
        left,
        top,
        right.wrapping_sub(left),
        bottom.wrapping_sub(top),
    ))
}

/// `StructTraits<arc::mojom::RangeDataView, gfx::Range>::Read`. Always succeeds.
pub fn read_range(start: u32, end: u32) -> Range {
    let mut range = Range::default();
    let _ = range.set_start(start as usize);
    let _ = range.set_end(end as usize);
    range
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_is_read_from_its_edges() {
        let rect = read_rect(10, 20, 30, 60).expect("valid edges");
        assert_eq!(
            (rect.x(), rect.y(), rect.width(), rect.height()),
            (10, 20, 20, 40)
        );
    }

    #[test]
    fn rect_with_edges_out_of_order_is_rejected() {
        assert_eq!(read_rect(30, 20, 10, 60), None);
        assert_eq!(read_rect(10, 60, 30, 20), None);
    }

    #[test]
    fn empty_rect_is_accepted() {
        let rect = read_rect(5, 5, 5, 5).expect("empty rect");
        assert_eq!((rect.width(), rect.height()), (0, 0));
    }

    #[test]
    fn range_is_read_from_its_ends() {
        let range = read_range(3, 7);
        assert_eq!((range.start(), range.end()), (3, 7));
    }
}
