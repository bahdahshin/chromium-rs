// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/scroll/scroll_alignment.{h,cc}`.
//!
//! The C++ returns references to function-local statics. Here the values are
//! `static` items, so the references are `'static` too.

use chromium_mojom::third_party::blink::public::mojom::scroll::scroll_into_view_params::{
    ScrollAlignment as MojoScrollAlignment, ScrollAlignment_Behavior as Behavior,
};

/// `blink::ScrollAlignment`: the standard alignments for scrolling an element
/// into view.
pub struct ScrollAlignment;

static CENTER_IF_NEEDED: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kNoScroll,
    rect_hidden: Behavior::kCenter,
    rect_partial: Behavior::kClosestEdge,
};

static TO_EDGE_IF_NEEDED: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kNoScroll,
    rect_hidden: Behavior::kClosestEdge,
    rect_partial: Behavior::kClosestEdge,
};

static CENTER_ALWAYS: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kCenter,
    rect_hidden: Behavior::kCenter,
    rect_partial: Behavior::kCenter,
};

static TOP_ALWAYS: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kTop,
    rect_hidden: Behavior::kTop,
    rect_partial: Behavior::kTop,
};

static BOTTOM_ALWAYS: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kBottom,
    rect_hidden: Behavior::kBottom,
    rect_partial: Behavior::kBottom,
};

static LEFT_ALWAYS: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kLeft,
    rect_hidden: Behavior::kLeft,
    rect_partial: Behavior::kLeft,
};

static RIGHT_ALWAYS: MojoScrollAlignment = MojoScrollAlignment {
    rect_visible: Behavior::kRight,
    rect_hidden: Behavior::kRight,
    rect_partial: Behavior::kRight,
};

impl ScrollAlignment {
    /// `ScrollAlignment::CenterIfNeeded()`.
    pub fn center_if_needed() -> &'static MojoScrollAlignment {
        &CENTER_IF_NEEDED
    }

    /// `ScrollAlignment::ToEdgeIfNeeded()`.
    pub fn to_edge_if_needed() -> &'static MojoScrollAlignment {
        &TO_EDGE_IF_NEEDED
    }

    /// `ScrollAlignment::CenterAlways()`.
    pub fn center_always() -> &'static MojoScrollAlignment {
        &CENTER_ALWAYS
    }

    /// `ScrollAlignment::TopAlways()`.
    pub fn top_always() -> &'static MojoScrollAlignment {
        &TOP_ALWAYS
    }

    /// `ScrollAlignment::BottomAlways()`.
    pub fn bottom_always() -> &'static MojoScrollAlignment {
        &BOTTOM_ALWAYS
    }

    /// `ScrollAlignment::LeftAlways()`.
    pub fn left_always() -> &'static MojoScrollAlignment {
        &LEFT_ALWAYS
    }

    /// `ScrollAlignment::RightAlways()`.
    pub fn right_always() -> &'static MojoScrollAlignment {
        &RIGHT_ALWAYS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignments_have_the_behaviours_of_the_cpp() {
        let center = ScrollAlignment::center_if_needed();
        assert_eq!(center.rect_visible, Behavior::kNoScroll);
        assert_eq!(center.rect_hidden, Behavior::kCenter);
        assert_eq!(center.rect_partial, Behavior::kClosestEdge);

        let edge = ScrollAlignment::to_edge_if_needed();
        assert_eq!(edge.rect_visible, Behavior::kNoScroll);
        assert_eq!(edge.rect_hidden, Behavior::kClosestEdge);
        assert_eq!(edge.rect_partial, Behavior::kClosestEdge);

        for (alignment, behavior) in [
            (ScrollAlignment::center_always(), Behavior::kCenter),
            (ScrollAlignment::top_always(), Behavior::kTop),
            (ScrollAlignment::bottom_always(), Behavior::kBottom),
            (ScrollAlignment::left_always(), Behavior::kLeft),
            (ScrollAlignment::right_always(), Behavior::kRight),
        ] {
            assert_eq!(alignment.rect_visible, behavior);
            assert_eq!(alignment.rect_hidden, behavior);
            assert_eq!(alignment.rect_partial, behavior);
        }
    }

    #[test]
    fn references_are_the_same_object_each_time() {
        assert!(std::ptr::eq(
            ScrollAlignment::center_always(),
            ScrollAlignment::center_always()
        ));
    }
}
