// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/trees/sticky_position_constraint_unittest.cc`. The tests keep
//! the order, inputs and expected values of the C++ tests.

use cc_base_s1::element_id::ElementId;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;

use super::CanMergeResult::{CanAlwaysMerge, CanMergeWithinScrollRange, CannotMerge};
use super::StickyPositionConstraint;

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF::from_xywh(x, y, width, height)
}

fn v(x: f32, y: f32) -> Vector2dF {
    Vector2dF::new(x, y)
}

/// `StickyPositionOffset(PointF(x, y), Vector2dF(), Vector2dF(), Vector2dF())`.
fn offset_at(constraint: &StickyPositionConstraint, x: f32, y: f32) -> Vector2dF {
    constraint.sticky_position_offset(
        PointF::new(x, y),
        Vector2dF::default(),
        Vector2dF::default(),
        Vector2dF::default(),
    )
}

#[test]
fn can_merge_horizontal() {
    let mut c1 = StickyPositionConstraint {
        is_anchored_left: true,
        left_offset: 10.0,
        ..Default::default()
    };
    c1.scroll_container_relative_sticky_box_rect = rect(50.0, 50.0, 10.0, 10.0);
    c1.constraint_box_rect = rect(0.0, 0.0, 100.0, 100.0);
    c1.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 200.0, 200.0);

    let mut c2 = c1.clone();
    // Identical constraints should be mergeable.
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CanAlwaysMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 500.0)))
    );

    // Changing fields that don't affect the sticky offset should still be
    // mergeable.
    c2.top_offset = 20.0;
    c2.scroll_container_relative_sticky_box_rect
        .set_height(200.0);
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CanAlwaysMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 500.0)))
    );

    // Changing any of the fields that affect the sticky offset should make them
    // only mergeable if the constraints can produce constant difference of sticky
    // offsets within the whole domain or a given scroll range.
    c2.left_offset = 20.0;
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 500.0)))
    );
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(100.0, 0.0, 200.0, 500.0)))
    );

    // Mergeable if both are always sticky in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(40.0, 0.0, 100.0, 500.0)))
    );

    // Or both are always constrained by the containing block in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(200.0, 0.0, 200.0, 500.0)))
    );
    c2.scroll_container_relative_containing_block_rect
        .set_width(210.0);
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 500.0)))
    );

    // Or they have the same transition points in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(100.0, 0.0, 200.0, 500.0)))
    );
}

#[test]
fn can_merge_vertical() {
    let mut c1 = StickyPositionConstraint {
        is_anchored_top: true,
        top_offset: 10.0,
        ..Default::default()
    };
    c1.scroll_container_relative_sticky_box_rect = rect(50.0, 50.0, 10.0, 10.0);
    c1.constraint_box_rect = rect(0.0, 0.0, 100.0, 100.0);
    c1.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 200.0, 200.0);

    let mut c2 = c1.clone();
    // Identical constraints should be mergeable.
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CanAlwaysMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 500.0, 200.0)))
    );

    // Changing fields that don't affect the sticky offset should still be
    // mergeable.
    c2.left_offset = 20.0;
    c2.scroll_container_relative_sticky_box_rect
        .set_width(200.0);
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CanAlwaysMerge,
        c1.can_merge(&c2, Some(rect(20.0, 0.0, 500.0, 200.0)))
    );

    // Changing any of the fields that affect the sticky offset should make them
    // only mergeable if the constraints can produce constant difference of sticky
    // offsets within the whole domain or a given scroll range.
    c2.top_offset = 20.0;
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 500.0, 200.0)))
    );
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 100.0, 500.0, 200.0)))
    );

    // Mergeable if both are always sticky in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(0.0, 40.0, 500.0, 100.0)))
    );

    // Or both are always constrained by the containing block in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(0.0, 200.0, 500.0, 200.0)))
    );
    c2.scroll_container_relative_containing_block_rect
        .set_height(210.0);
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 500.0, 200.0)))
    );

    // Or they have the same transition points in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(0.0, 100.0, 500.0, 200.0)))
    );
}

#[test]
fn can_merge_horizontal_and_vertical() {
    let mut c1 = StickyPositionConstraint {
        is_anchored_left: true,
        left_offset: 10.0,
        is_anchored_top: true,
        top_offset: 20.0,
        ..Default::default()
    };
    c1.scroll_container_relative_sticky_box_rect = rect(50.0, 50.0, 10.0, 10.0);
    c1.constraint_box_rect = rect(0.0, 0.0, 100.0, 100.0);
    c1.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 200.0, 200.0);

    let mut c2 = c1.clone();
    // Identical constraints should be mergeable.
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CanAlwaysMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 200.0)))
    );

    // Changing any of the fields that affect the sticky offset should make them
    // only mergeable if the constraints can produce constant difference of sticky
    // offsets within the whole domain or a given scroll range.
    c2.left_offset = 20.0;
    c2.top_offset = 10.0;
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 200.0)))
    );
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(40.0, 100.0, 100.0, 200.0)))
    );
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(100.0, 40.0, 200.0, 100.0)))
    );
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(100.0, 100.0, 200.0, 200.0)))
    );

    // Mergeable if both are always sticky in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(40.0, 40.0, 100.0, 100.0)))
    );

    // Or both are always constrained by the containing block in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(200.0, 200.0, 200.0, 200.0)))
    );

    // Or both are always sticky in one axis and always constrained in another.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(200.0, 40.0, 200.0, 100.0)))
    );
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(40.0, 200.0, 100.0, 200.0)))
    );
    c2.scroll_container_relative_containing_block_rect
        .set_size(SizeF::new(210.0, 190.0));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 200.0, 200.0)))
    );

    // Or they have the same transition points in the scroll range.
    assert_eq!(
        CanMergeWithinScrollRange,
        c1.can_merge(&c2, Some(rect(100.0, 100.0, 200.0, 200.0)))
    );
}

#[test]
fn cannot_merge_with_different_scroll_ancestors() {
    let c1 = StickyPositionConstraint {
        is_anchored_top: true,
        top_offset: 10.0,
        constraint_box_rect: rect(0.0, 0.0, 100.0, 100.0),
        scroll_container_relative_containing_block_rect: rect(0.0, 0.0, 100.0, 100.0),
        ..Default::default()
    };
    let mut c2 = c1.clone();
    c2.y_scroll_ancestor_element_id = ElementId::new(1);
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 100.0, 100.0)))
    );
}

#[test]
fn can_or_cannot_merge_with_shifting_ancestors() {
    let mut c1 = StickyPositionConstraint {
        is_anchored_top: true,
        top_offset: 10.0,
        constraint_box_rect: rect(0.0, 0.0, 100.0, 100.0),
        scroll_container_relative_containing_block_rect: rect(0.0, 0.0, 100.0, 100.0),
        ..Default::default()
    };
    c1.nearest_element_shifting_containing_block = ElementId::new(1);
    let mut c2 = c1.clone();
    // Can merge if the constraints equal, regardless of the shifting ancestor.
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));

    // Cannot merge otherwise.
    c2.top_offset = 20.0;
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 100.0, 100.0)))
    );

    // Cannot merge if the shifting ancestors are different.
    c2 = c1.clone();
    c2.nearest_element_shifting_sticky_box = ElementId::new(1);
    assert_eq!(CannotMerge, c1.can_merge(&c2, None));
    assert_eq!(
        CannotMerge,
        c1.can_merge(&c2, Some(rect(0.0, 0.0, 100.0, 100.0)))
    );
}

#[test]
fn can_merge_with_empty_transition_ranges() {
    let c1 = StickyPositionConstraint {
        is_anchored_top: true,
        top_offset: 10.0,
        constraint_box_rect: rect(0.0, 0.0, 100.0, 100.0),
        scroll_container_relative_sticky_box_rect: rect(50.0, 50.0, 100.0, 100.0),
        scroll_container_relative_containing_block_rect: rect(0.0, 0.0, 100.0, 100.0),
        ..Default::default()
    };
    let mut c2 = c1.clone();
    c2.top_offset = 20.0;
    assert_eq!(CanAlwaysMerge, c1.can_merge(&c2, None));
}

#[test]
fn sticky_position_offset_left() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_left: true,
        left_offset: 20.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 300.0, 300.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(50.0, 0.0, 50.0, 100.0);
    constraint.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 130.0, 300.0);

    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 0.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 30.0, 0.0));
    assert_eq!(v(10.0, 0.0), offset_at(&constraint, 40.0, 0.0));
    assert_eq!(v(30.0, 0.0), offset_at(&constraint, 60.0, 0.0));
    assert_eq!(v(30.0, 0.0), offset_at(&constraint, 100.0, 0.0));
}

#[test]
fn sticky_position_offset_right() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_right: true,
        right_offset: 20.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 300.0, 300.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(330.0, 0.0, 50.0, 100.0);
    constraint.scroll_container_relative_containing_block_rect = rect(300.0, 0.0, 130.0, 300.0);

    assert_eq!(v(-30.0, 0.0), offset_at(&constraint, 0.0, 0.0));
    assert_eq!(v(-30.0, 0.0), offset_at(&constraint, 70.0, 0.0));
    assert_eq!(v(-10.0, 0.0), offset_at(&constraint, 90.0, 0.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 100.0, 0.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 150.0, 0.0));
}

#[test]
fn sticky_position_offset_top() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_top: true,
        top_offset: 20.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 300.0, 300.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(0.0, 50.0, 100.0, 50.0);
    constraint.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 300.0, 130.0);

    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 0.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 30.0));
    assert_eq!(v(0.0, 10.0), offset_at(&constraint, 0.0, 40.0));
    assert_eq!(v(0.0, 30.0), offset_at(&constraint, 0.0, 60.0));
    assert_eq!(v(0.0, 30.0), offset_at(&constraint, 0.0, 100.0));
}

#[test]
fn sticky_position_offset_bottom() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_bottom: true,
        bottom_offset: 20.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 300.0, 300.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(0.0, 330.0, 100.0, 50.0);
    constraint.scroll_container_relative_containing_block_rect = rect(0.0, 300.0, 300.0, 130.0);

    assert_eq!(v(0.0, -30.0), offset_at(&constraint, 0.0, 0.0));
    assert_eq!(v(0.0, -30.0), offset_at(&constraint, 0.0, 70.0));
    assert_eq!(v(0.0, -10.0), offset_at(&constraint, 0.0, 90.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 100.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 150.0));
}

#[test]
fn sticky_position_offset_with_multiple_anchors() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_left: true,
        left_offset: 10.0,
        is_anchored_right: true,
        right_offset: 20.0,
        is_anchored_top: true,
        top_offset: 20.0,
        is_anchored_bottom: true,
        bottom_offset: 30.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 300.0, 300.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(50.0, 50.0, 50.0, 50.0);
    constraint.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 130.0, 130.0);

    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 0.0, 0.0));
    assert_eq!(v(0.0, 0.0), offset_at(&constraint, 40.0, 30.0));
    assert_eq!(v(10.0, 10.0), offset_at(&constraint, 50.0, 40.0));
    assert_eq!(v(30.0, 30.0), offset_at(&constraint, 70.0, 60.0));
    assert_eq!(v(30.0, 30.0), offset_at(&constraint, 100.0, 100.0));
}

#[test]
fn sticky_position_offset_with_expansion_and_ancestor_offsets() {
    let mut constraint = StickyPositionConstraint {
        is_anchored_left: true,
        left_offset: 10.0,
        is_anchored_top: true,
        top_offset: 15.0,
        ..Default::default()
    };
    constraint.constraint_box_rect = rect(0.0, 0.0, 100.0, 100.0);
    constraint.scroll_container_relative_sticky_box_rect = rect(20.0, 45.0, 40.0, 60.0);
    constraint.scroll_container_relative_containing_block_rect = rect(0.0, 0.0, 300.0, 300.0);

    let constraint_box_expansion = v(20.0, 10.0);
    let ancestor_sticky_box_offset = v(-5.0, 10.0);
    let ancestor_containing_block_offset = v(15.0, -5.0);
    assert_eq!(
        v(10.0, 5.0),
        constraint.sticky_position_offset(
            PointF::new(30.0, 40.0),
            constraint_box_expansion,
            ancestor_sticky_box_offset,
            ancestor_containing_block_offset,
        )
    );
}
