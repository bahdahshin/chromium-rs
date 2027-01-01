// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/trees/sticky_position_constraint.h` and `.cc`.
//!
//! A `StickyPositionConstraint` says how a sticky box moves as its scroller
//! scrolls. The C++ `std::min<float>` and `std::max<float>` are written as
//! [`cpp_min`] and [`cpp_max`], so that NaN goes the same way as in C++.

use cc_base_s1::element_id::ElementId;
use ui_accessibility_s1::range_f::RangeF;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `std::min<float>(a, b)`: returns `b` only if `b < a`.
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max<float>(a, b)`: returns `b` only if `a < b`.
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `StickyPositionConstraint`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StickyPositionConstraint {
    pub is_anchored_left: bool,
    pub is_anchored_right: bool,
    pub is_anchored_top: bool,
    pub is_anchored_bottom: bool,

    /// The offset from each edge of the ancestor scroller (or the viewport) to
    /// try to maintain to the sticky box as we scroll.
    pub left_offset: f32,
    pub right_offset: f32,
    pub top_offset: f32,
    pub bottom_offset: f32,

    /// The rectangle in which the sticky box is able to be positioned.
    pub constraint_box_rect: RectF,

    /// The rectangle corresponding to original layout position of the sticky box
    /// relative to the scroll ancestor.
    pub scroll_container_relative_sticky_box_rect: RectF,

    /// The layout rectangle of the sticky box's containing block relative to the
    /// scroll ancestor.
    pub scroll_container_relative_containing_block_rect: RectF,

    /// Extra offset to account for pixel snapping of the sticky layout object.
    pub pixel_snap_offset: Vector2dF,

    /// The scroll ancestor for each axis.
    pub x_scroll_ancestor_element_id: ElementId,
    pub y_scroll_ancestor_element_id: ElementId,

    /// The nearest ancestor sticky elements that affect the sticky box
    /// constraint rect and the containing block constraint rect respectively.
    pub nearest_element_shifting_sticky_box: ElementId,
    pub nearest_element_shifting_containing_block: ElementId,
}

/// `StickyPositionConstraint::CanMergeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanMergeResult {
    /// The two constraints cannot be merged.
    CannotMerge,
    /// The two constraints are equivalent.
    CanAlwaysMerge,
    /// The two constraints produce offsets with a constant difference within
    /// the scroll range that was given.
    CanMergeWithinScrollRange,
}

/// `StickyTransitionPoints`: the range of scroll positions in which the box is
/// sticky to the scroll port, in each direction. An empty range is
/// `RangeF::invalid_range()`, so that `==` treats all empty ranges as equal.
#[derive(Clone, Copy, Debug, PartialEq)]
struct StickyTransitionPoints {
    left: RangeF,
    top: RangeF,
    right: RangeF,
    bottom: RangeF,
}

impl StickyTransitionPoints {
    fn new() -> Self {
        Self {
            left: RangeF::invalid_range(),
            top: RangeF::invalid_range(),
            right: RangeF::invalid_range(),
            bottom: RangeF::invalid_range(),
        }
    }

    fn clip_by_scroll_range(&mut self, range: &RectF) {
        let range_x = RangeF::new(range.x(), range.right());
        self.left = self.left.intersect(&range_x);
        self.right = self.right.intersect(&range_x);
        let range_y = RangeF::new(range.y(), range.bottom());
        self.top = self.top.intersect(&range_y);
        self.bottom = self.bottom.intersect(&range_y);
    }
}

fn get_sticky_transition_points(constraint: &StickyPositionConstraint) -> StickyTransitionPoints {
    // Shifting ancestors are not supported for the purpose of CanMerge().
    debug_assert!(!constraint.nearest_element_shifting_sticky_box.is_valid());
    debug_assert!(!constraint
        .nearest_element_shifting_containing_block
        .is_valid());

    let sticky_box_rect = &constraint.scroll_container_relative_sticky_box_rect;
    let containing_block_rect = &constraint.scroll_container_relative_containing_block_rect;

    let mut points = StickyTransitionPoints::new();
    if constraint.is_anchored_left {
        let available_space = containing_block_rect.right() - sticky_box_rect.right();
        if available_space > 0.0 {
            points.left.set_start(
                sticky_box_rect.x() - constraint.constraint_box_rect.x() - constraint.left_offset,
            );
            points.left.set_end(points.left.start() + available_space);
        }
        // Otherwise the box is never sticky to the scroll port in this direction,
        // so the range stays invalid.
    }
    if constraint.is_anchored_right {
        let available_space = containing_block_rect.x() - sticky_box_rect.x();
        if available_space < 0.0 {
            points.right.set_end(
                sticky_box_rect.right() + constraint.right_offset
                    - constraint.constraint_box_rect.right(),
            );
            points.right.set_start(points.right.end() + available_space);
        }
    }
    if constraint.is_anchored_top {
        let available_space = containing_block_rect.bottom() - sticky_box_rect.bottom();
        if available_space > 0.0 {
            points.top.set_start(
                sticky_box_rect.y() - constraint.constraint_box_rect.y() - constraint.top_offset,
            );
            points.top.set_end(points.top.start() + available_space);
        }
    }
    if constraint.is_anchored_bottom {
        let available_space = containing_block_rect.y() - sticky_box_rect.y();
        if available_space < 0.0 {
            points.bottom.set_end(
                sticky_box_rect.bottom() + constraint.bottom_offset
                    - constraint.constraint_box_rect.bottom(),
            );
            points
                .bottom
                .set_start(points.bottom.end() + available_space);
        }
    }

    points
}

impl StickyPositionConstraint {
    /// `CanMerge(other, scroll_range)`: returns whether the layerization of
    /// Blink can merge `self` and `other`.
    ///
    /// - `CanAlwaysMerge` if the two constraints are equivalent;
    /// - `CanMergeWithinScrollRange` if `scroll_range` is given and the two
    ///   constraints always produce offsets with a constant difference for any
    ///   scroll position within it;
    /// - `CannotMerge` otherwise.
    pub fn can_merge(&self, other: &Self, scroll_range: Option<RectF>) -> CanMergeResult {
        if self == other {
            return CanMergeResult::CanAlwaysMerge;
        }

        if self.x_scroll_ancestor_element_id != other.x_scroll_ancestor_element_id
            || self.y_scroll_ancestor_element_id != other.y_scroll_ancestor_element_id
        {
            return CanMergeResult::CannotMerge;
        }

        // GetTransitionPoints() doesn't support shifting ancestors.
        if self.nearest_element_shifting_sticky_box.is_valid()
            || other.nearest_element_shifting_sticky_box.is_valid()
            || self.nearest_element_shifting_containing_block.is_valid()
            || other.nearest_element_shifting_containing_block.is_valid()
        {
            return CanMergeResult::CannotMerge;
        }

        // If the transition points match exactly across the full domain, the
        // constraints always produce the same offsets and can always merge.
        let mut points1 = get_sticky_transition_points(self);
        let mut points2 = get_sticky_transition_points(other);
        if points1 == points2 {
            return CanMergeResult::CanAlwaysMerge;
        }

        // If full transition points differ but a scroll range is provided, compare
        // transition points clipped by the scroll range.
        if let Some(scroll_range) = scroll_range {
            points1.clip_by_scroll_range(&scroll_range);
            points2.clip_by_scroll_range(&scroll_range);
            if points1 == points2 {
                return CanMergeResult::CanMergeWithinScrollRange;
            }
        }

        CanMergeResult::CannotMerge
    }

    /// `StickyPositionOffset(scroll_position, constraint_box_expansion,
    /// ancestor_sticky_box_offset, ancestor_containing_block_offset)`: the
    /// offset that should be applied to the sticky box. Pixel snapping is not
    /// applied to the returned offset.
    pub fn sticky_position_offset(
        &self,
        scroll_position: PointF,
        constraint_box_expansion: Vector2dF,
        ancestor_sticky_box_offset: Vector2dF,
        ancestor_containing_block_offset: Vector2dF,
    ) -> Vector2dF {
        let mut clip = self.constraint_box_rect;
        clip.offset(scroll_position.x(), scroll_position.y());
        clip.set_width(clip.width() + constraint_box_expansion.x());
        clip.set_height(clip.height() + constraint_box_expansion.y());

        // Compute the current position of the constraint rects based on the
        // original positions and the offsets from ancestor sticky elements.
        let sticky_box_rect = self.scroll_container_relative_sticky_box_rect
            + ancestor_sticky_box_offset
            + ancestor_containing_block_offset;
        let containing_block_rect =
            self.scroll_container_relative_containing_block_rect + ancestor_containing_block_offset;

        // In each case, the limit is the point that the element should stick to,
        // clamped to 0 on one side, since sticky only pushes elements in one
        // direction. Then it is clamped to how far the element can be pushed
        // without leaving its containing block. Each direction is computed on
        // its own, as the C++ does.
        let mut offset_x = 0.0_f32;
        let mut offset_y = 0.0_f32;
        if self.is_anchored_right {
            let right_limit = clip.right() - self.right_offset;
            let mut right_delta = cpp_min(0.0, right_limit - sticky_box_rect.right());
            let available_space = cpp_min(0.0, containing_block_rect.x() - sticky_box_rect.x());
            if right_delta < available_space {
                right_delta = available_space;
            }
            offset_x += right_delta;
        }
        if self.is_anchored_left {
            let left_limit = clip.x() + self.left_offset;
            let mut left_delta = cpp_max(0.0, left_limit - sticky_box_rect.x());
            let available_space =
                cpp_max(0.0, containing_block_rect.right() - sticky_box_rect.right());
            if left_delta > available_space {
                left_delta = available_space;
            }
            offset_x += left_delta;
        }
        if self.is_anchored_bottom {
            let bottom_limit = clip.bottom() - self.bottom_offset;
            let mut bottom_delta = cpp_min(0.0, bottom_limit - sticky_box_rect.bottom());
            let available_space = cpp_min(0.0, containing_block_rect.y() - sticky_box_rect.y());
            if bottom_delta < available_space {
                bottom_delta = available_space;
            }
            offset_y += bottom_delta;
        }
        if self.is_anchored_top {
            let top_limit = clip.y() + self.top_offset;
            let mut top_delta = cpp_max(0.0, top_limit - sticky_box_rect.y());
            let available_space = cpp_max(
                0.0,
                containing_block_rect.bottom() - sticky_box_rect.bottom(),
            );
            if top_delta > available_space {
                top_delta = available_space;
            }
            offset_y += top_delta;
        }

        Vector2dF::new(offset_x, offset_y)
    }
}

#[cfg(test)]
mod tests;
