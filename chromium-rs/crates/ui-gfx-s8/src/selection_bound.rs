// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/selection_bound.h` and `.cc`: one end of a text selection, with its
//! edges, and the rectangles that span two of them.

use std::fmt;

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_conversions::to_rounded_point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s2::geometry::point_f::PointFCc;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `gfx::SelectionBound::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionBoundType {
    /// The left hand side of a selection bound.
    Left,
    /// The right hand side of a selection bound.
    Right,
    /// Used when a selection is zero width (a caret) and the selection handle
    /// should be shown.
    Center,
    /// Used when a selection is zero width (a caret), but the selection handle
    /// should not be shown.
    Hidden,
    /// No selection.
    #[default]
    Empty,
}

/// `gfx::SelectionBound`.
#[derive(Clone, Debug)]
pub struct SelectionBound {
    type_: SelectionBoundType,
    /// The actual bounds of a selection end point may be invisible, because of
    /// occlusion.
    edge_start: PointF,
    edge_end: PointF,
    /// The visible bounds of the selection. They are equal to the above when
    /// there is no occlusion.
    visible_edge_start: PointF,
    visible_edge_end: PointF,
    edge_start_rounded: Point,
    edge_end_rounded: Point,
    visible: bool,
}

impl Default for SelectionBound {
    fn default() -> Self {
        Self::new()
    }
}

impl SelectionBound {
    /// An empty bound: type `Empty`, and not visible.
    pub fn new() -> Self {
        Self {
            type_: SelectionBoundType::Empty,
            edge_start: PointF::default(),
            edge_end: PointF::default(),
            visible_edge_start: PointF::default(),
            visible_edge_end: PointF::default(),
            edge_start_rounded: Point::default(),
            edge_end_rounded: Point::default(),
            visible: false,
        }
    }

    pub fn type_(&self) -> SelectionBoundType {
        self.type_
    }

    pub fn set_type(&mut self, value: SelectionBoundType) {
        self.type_ = value;
    }

    pub fn edge_start(&self) -> &PointF {
        &self.edge_start
    }

    pub fn visible_edge_start(&self) -> &PointF {
        &self.visible_edge_start
    }

    pub fn edge_start_rounded(&self) -> &Point {
        &self.edge_start_rounded
    }

    pub fn set_edge_start(&mut self, value: PointF) {
        self.edge_start = value;
        self.edge_start_rounded = to_rounded_point(value);
    }

    pub fn set_visible_edge_start(&mut self, value: PointF) {
        self.visible_edge_start = value;
    }

    pub fn edge_end(&self) -> &PointF {
        &self.edge_end
    }

    pub fn visible_edge_end(&self) -> &PointF {
        &self.visible_edge_end
    }

    pub fn edge_end_rounded(&self) -> &Point {
        &self.edge_end_rounded
    }

    pub fn set_edge_end(&mut self, value: PointF) {
        self.edge_end = value;
        self.edge_end_rounded = to_rounded_point(value);
    }

    pub fn set_visible_edge_end(&mut self, value: PointF) {
        self.visible_edge_end = value;
    }

    pub fn set_edge(&mut self, start: PointF, end: PointF) {
        self.set_edge_start(start);
        self.set_edge_end(end);
    }

    pub fn set_visible_edge(&mut self, start: PointF, end: PointF) {
        self.set_visible_edge_start(start);
        self.set_visible_edge_end(end);
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, value: bool) {
        self.visible = value;
    }

    /// The vertical difference between the rounded start and end.
    pub fn get_height(&self) -> i32 {
        self.edge_end_rounded.y() - self.edge_start_rounded.y()
    }

    /// Whether the type is one that shows a selection handle.
    pub fn has_handle(&self) -> bool {
        !(self.type_ == SelectionBoundType::Empty || self.type_ == SelectionBoundType::Hidden)
    }

    /// `SelectionBound::ToString`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "SelectionBound({}, {}, {}, {}, {})",
            self.edge_start.to_string_cc(),
            self.edge_end.to_string_cc(),
            self.edge_start_rounded,
            self.edge_end_rounded,
            i32::from(self.visible),
        )
    }
}

/// `PrintTo`: the text of `ToString`.
impl fmt::Display for SelectionBound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_cc())
    }
}

/// `operator==`: compares the type, the visibility and the four edges. The
/// rounded edges follow from the edges, so they are not compared.
impl PartialEq for SelectionBound {
    fn eq(&self, other: &Self) -> bool {
        self.type_ == other.type_
            && self.visible == other.visible
            && self.edge_start == other.edge_start
            && self.edge_end == other.edge_end
            && self.visible_edge_start == other.visible_edge_start
            && self.visible_edge_end == other.visible_edge_end
    }
}

/// `RectBetweenSelectionBounds`: the rounded rectangle that spans the four
/// edges of `b1` and `b2`.
pub fn rect_between_selection_bounds(b1: &SelectionBound, b2: &SelectionBound) -> Rect {
    let mut top_left = *b1.edge_start_rounded();
    top_left.set_to_min(b1.edge_end_rounded());
    top_left.set_to_min(b2.edge_start_rounded());
    top_left.set_to_min(b2.edge_end_rounded());

    let mut bottom_right = *b1.edge_start_rounded();
    bottom_right.set_to_max(b1.edge_end_rounded());
    bottom_right.set_to_max(b2.edge_start_rounded());
    bottom_right.set_to_max(b2.edge_end_rounded());

    let diff = bottom_right - top_left;
    Rect::from_origin_size(top_left, Size::new(diff.x(), diff.y()))
}

/// `RectFBetweenSelectionBounds`: the rectangle that spans the four edges of
/// `b1` and `b2`.
pub fn rect_f_between_selection_bounds(b1: &SelectionBound, b2: &SelectionBound) -> RectF {
    let mut top_left = *b1.edge_start();
    top_left.set_to_min(b1.edge_end());
    top_left.set_to_min(b2.edge_start());
    top_left.set_to_min(b2.edge_end());

    let mut bottom_right = *b1.edge_start();
    bottom_right.set_to_max(b1.edge_end());
    bottom_right.set_to_max(b2.edge_start());
    bottom_right.set_to_max(b2.edge_end());

    let diff = bottom_right - top_left;
    RectF::from_origin_size(top_left, SizeF::new(diff.x(), diff.y()))
}

/// `RectFBetweenVisibleSelectionBounds`: as [`rect_f_between_selection_bounds`],
/// for the visible edges. The end may be left of the start, for vertical writing.
pub fn rect_f_between_visible_selection_bounds(b1: &SelectionBound, b2: &SelectionBound) -> RectF {
    let mut top_left = *b1.visible_edge_start();
    top_left.set_to_min(b1.visible_edge_end());
    top_left.set_to_min(b2.visible_edge_start());
    top_left.set_to_min(b2.visible_edge_end());

    let mut bottom_right = *b1.visible_edge_start();
    bottom_right.set_to_max(b1.visible_edge_end());
    bottom_right.set_to_max(b2.visible_edge_start());
    bottom_right.set_to_max(b2.visible_edge_end());

    let diff = bottom_right - top_left;
    RectF::from_origin_size(top_left, SizeF::new(diff.x(), diff.y()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_between_selection_bounds_cases() {
        let mut b1 = SelectionBound::new();
        let mut b2 = SelectionBound::new();

        // Simple case of aligned vertical bounds of equal height.
        b1.set_edge(PointF::new(0.0, 20.0), PointF::new(0.0, 25.0));
        b2.set_edge(PointF::new(110.0, 20.0), PointF::new(110.0, 25.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b1.edge_start_rounded().y(),
            b2.edge_start_rounded().x() - b1.edge_start_rounded().x(),
            b2.edge_end_rounded().y() - b2.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        // Both bounds are invisible.
        b1.set_visible_edge(PointF::new(10.0, 20.0), PointF::new(10.0, 25.0));
        b2.set_visible_edge(PointF::new(100.0, 20.0), PointF::new(100.0, 25.0));
        let expected_visible_rect = RectF::from_xywh(
            b1.visible_edge_start().x(),
            b1.visible_edge_start().y(),
            b2.visible_edge_start().x() - b1.visible_edge_start().x(),
            b2.visible_edge_end().y() - b2.visible_edge_start().y(),
        );
        assert_eq!(
            expected_visible_rect,
            rect_f_between_visible_selection_bounds(&b1, &b2)
        );
        assert_eq!(
            expected_visible_rect,
            rect_f_between_visible_selection_bounds(&b2, &b1)
        );

        // One of the bounds is invisible.
        b1.set_visible_edge(PointF::new(0.0, 20.0), PointF::new(0.0, 25.0));
        b2.set_visible_edge(PointF::new(100.0, 20.0), PointF::new(100.0, 25.0));
        let expected_visible_rect = RectF::from_xywh(
            b1.visible_edge_start().x(),
            b1.visible_edge_start().y(),
            b2.visible_edge_start().x() - b1.visible_edge_start().x(),
            b2.visible_edge_end().y() - b2.visible_edge_start().y(),
        );
        assert_eq!(
            expected_visible_rect,
            rect_f_between_visible_selection_bounds(&b1, &b2)
        );
        assert_eq!(
            expected_visible_rect,
            rect_f_between_visible_selection_bounds(&b2, &b1)
        );

        // Parallel vertical bounds of different heights.
        b1.set_edge(PointF::new(10.0, 20.0), PointF::new(10.0, 25.0));
        b2.set_edge(PointF::new(110.0, 0.0), PointF::new(110.0, 35.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b2.edge_start_rounded().y(),
            b2.edge_start_rounded().x() - b1.edge_start_rounded().x(),
            b2.edge_end_rounded().y() - b2.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        b1.set_edge(PointF::new(10.0, 20.0), PointF::new(10.0, 30.0));
        b2.set_edge(PointF::new(110.0, 25.0), PointF::new(110.0, 45.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b1.edge_start_rounded().y(),
            b2.edge_start_rounded().x() - b1.edge_start_rounded().x(),
            b2.edge_end_rounded().y() - b1.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        b1.set_edge(PointF::new(10.0, 20.0), PointF::new(10.0, 30.0));
        b2.set_edge(PointF::new(110.0, 40.0), PointF::new(110.0, 60.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b1.edge_start_rounded().y(),
            b2.edge_start_rounded().x() - b1.edge_start_rounded().x(),
            b2.edge_end_rounded().y() - b1.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        // Overlapping vertical bounds.
        b1.set_edge(PointF::new(10.0, 20.0), PointF::new(10.0, 30.0));
        b2.set_edge(PointF::new(10.0, 25.0), PointF::new(10.0, 40.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b1.edge_start_rounded().y(),
            0,
            b2.edge_end_rounded().y() - b1.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        // Non-vertical bounds: "\ \".
        b1.set_edge(PointF::new(10.0, 20.0), PointF::new(20.0, 30.0));
        b2.set_edge(PointF::new(110.0, 40.0), PointF::new(120.0, 60.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_start_rounded().x(),
            b1.edge_start_rounded().y(),
            b2.edge_end_rounded().x() - b1.edge_start_rounded().x(),
            b2.edge_end_rounded().y() - b1.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));

        // Non-vertical bounds: "/ \".
        b1.set_edge(PointF::new(20.0, 30.0), PointF::new(0.0, 40.0));
        b2.set_edge(PointF::new(110.0, 30.0), PointF::new(120.0, 40.0));
        let expected_rect = Rect::from_xywh(
            b1.edge_end_rounded().x(),
            b1.edge_start_rounded().y(),
            b2.edge_end_rounded().x() - b1.edge_end_rounded().x(),
            b2.edge_end_rounded().y() - b2.edge_start_rounded().y(),
        );
        assert_eq!(expected_rect, rect_between_selection_bounds(&b1, &b2));
        assert_eq!(expected_rect, rect_between_selection_bounds(&b2, &b1));
    }

    #[test]
    fn height_and_handle() {
        let mut bound = SelectionBound::new();
        assert!(!bound.has_handle());
        bound.set_edge(PointF::new(1.0, 2.0), PointF::new(1.0, 12.0));
        assert_eq!(10, bound.get_height());
        bound.set_type(SelectionBoundType::Center);
        assert!(bound.has_handle());
        bound.set_type(SelectionBoundType::Hidden);
        assert!(!bound.has_handle());
    }

    #[test]
    fn equality_ignores_the_rounded_edges() {
        let mut a = SelectionBound::new();
        a.set_type(SelectionBoundType::Left);
        let b = a.clone();
        assert!(a == b);
        a.set_visible(true);
        assert!(a != b);
    }
}
