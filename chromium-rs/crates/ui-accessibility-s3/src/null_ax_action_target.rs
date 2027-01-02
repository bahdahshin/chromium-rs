// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/null_ax_action_target.{h,cc}`.
//!
//! A target that does nothing: every action fails and every rectangle and
//! offset is empty.

use chromium_mojom::ui::accessibility::ax_enums::{OffsetType, ScrollAlignment, ScrollBehavior};
use ui_gfx_s1::geometry::Point;
use ui_gfx_s2::geometry::rect::Rect;

use crate::ax_action_target::{AXActionTarget, AXActionTargetType};

/// `NullAXActionTarget`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NullAXActionTarget;

impl NullAXActionTarget {
    /// `NullAXActionTarget()`.
    pub fn new() -> Self {
        Self
    }
}

impl<A> AXActionTarget<A> for NullAXActionTarget {
    fn get_type(&self) -> AXActionTargetType {
        AXActionTargetType::Null
    }

    fn perform_action(&self, _action_data: &A) -> bool {
        false
    }

    fn get_relative_bounds(&self) -> Rect {
        Rect::default()
    }

    fn get_scroll_offset(&self) -> Point {
        Point::default()
    }

    fn minimum_scroll_offset(&self) -> Point {
        Point::default()
    }

    fn maximum_scroll_offset(&self) -> Point {
        Point::default()
    }

    fn set_scroll_offset(&self, _point: &Point) {}

    fn set_selection(
        &self,
        _anchor_object: Option<&dyn AXActionTarget<A>>,
        _anchor_offset: i32,
        _anchor_offset_type: Option<OffsetType>,
        _focus_object: Option<&dyn AXActionTarget<A>>,
        _focus_offset: i32,
        _focus_offset_type: Option<OffsetType>,
    ) -> bool {
        false
    }

    fn scroll_to_make_visible(
        &self,
        _horizontal_scroll_alignment: ScrollAlignment,
        _vertical_scroll_alignment: ScrollAlignment,
        _scroll_behavior: ScrollBehavior,
    ) -> bool {
        false
    }

    fn scroll_to_make_visible_with_sub_focus(
        &self,
        _rect: &Rect,
        _horizontal_scroll_alignment: ScrollAlignment,
        _vertical_scroll_alignment: ScrollAlignment,
        _scroll_behavior: ScrollBehavior,
    ) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::ui::accessibility::ax_enums::Action;

    // `AXActionData`, which no crate has. It carries only the action that the
    // test sets.
    struct TestActionData {
        action: Action,
    }

    #[test]
    fn test_methods() {
        let action_target: Box<dyn AXActionTarget<TestActionData>> =
            Box::new(NullAXActionTarget::new());
        assert_eq!(action_target.get_type(), AXActionTargetType::Null);

        let action_data = TestActionData {
            action: Action::kFocus,
        };
        assert!(!action_target.perform_action(&action_data));
        assert_eq!(action_data.action, Action::kFocus);

        assert_eq!(action_target.get_relative_bounds(), Rect::default());
        assert_eq!(action_target.get_scroll_offset(), Point::default());
        assert_eq!(action_target.minimum_scroll_offset(), Point::default());
        assert_eq!(action_target.maximum_scroll_offset(), Point::default());

        assert!(!action_target.set_selection(None, 0, None, None, 0, None));
        assert!(!action_target.scroll_to_make_visible(
            ScrollAlignment::kScrollAlignmentCenter,
            ScrollAlignment::kScrollAlignmentCenter,
            ScrollBehavior::kDoNotScrollIfVisible,
        ));
        assert!(!action_target.scroll_to_make_visible_with_sub_focus(
            &Rect::default(),
            ScrollAlignment::kScrollAlignmentCenter,
            ScrollAlignment::kScrollAlignmentCenter,
            ScrollBehavior::kDoNotScrollIfVisible,
        ));
    }
}
