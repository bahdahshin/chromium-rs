// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_action_target.h`.
//!
//! `AXActionTarget` is a pure virtual class, so it is a trait. `AXActionData`
//! (`ui/accessibility/ax_action_data.h`) is not ported in any crate, so the
//! action type is the parameter `A` of the trait.

use chromium_mojom::ui::accessibility::ax_enums::{OffsetType, ScrollAlignment, ScrollBehavior};
use ui_gfx_s1::geometry::Point;
use ui_gfx_s2::geometry::rect::Rect;

/// `AXActionTarget::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AXActionTargetType {
    /// `kNull`.
    Null,
    /// `kBlink`.
    Blink,
    /// `kPdf`.
    Pdf,
}

/// `AXActionTarget`: the object that an accessibility action is performed on.
///
/// `A` is the action type, `AXActionData` in C++.
pub trait AXActionTarget<A> {
    /// `GetType()`.
    fn get_type(&self) -> AXActionTargetType;

    /// `PerformAction(action_data)`: true if the action was performed.
    fn perform_action(&self, action_data: &A) -> bool;

    /// `GetRelativeBounds()`.
    fn get_relative_bounds(&self) -> Rect;

    /// `GetScrollOffset()`.
    fn get_scroll_offset(&self) -> Point;

    /// `MinimumScrollOffset()`.
    fn minimum_scroll_offset(&self) -> Point;

    /// `MaximumScrollOffset()`.
    fn maximum_scroll_offset(&self) -> Point;

    /// `SetScrollOffset(point)`.
    fn set_scroll_offset(&self, point: &Point);

    /// `SetSelection(...)`: true if the selection was set. The anchor and the
    /// focus are other targets, or `None` for no target. `std::nullopt` in C++
    /// is `None` for the offset types.
    fn set_selection(
        &self,
        anchor_object: Option<&dyn AXActionTarget<A>>,
        anchor_offset: i32,
        anchor_offset_type: Option<OffsetType>,
        focus_object: Option<&dyn AXActionTarget<A>>,
        focus_offset: i32,
        focus_offset_type: Option<OffsetType>,
    ) -> bool;

    /// `ScrollToMakeVisible(...)`: true if the scroll was performed.
    fn scroll_to_make_visible(
        &self,
        horizontal_scroll_alignment: ScrollAlignment,
        vertical_scroll_alignment: ScrollAlignment,
        scroll_behavior: ScrollBehavior,
    ) -> bool;

    /// `ScrollToMakeVisibleWithSubFocus(rect, ...)`: true if the scroll was
    /// performed.
    fn scroll_to_make_visible_with_sub_focus(
        &self,
        rect: &Rect,
        horizontal_scroll_alignment: ScrollAlignment,
        vertical_scroll_alignment: ScrollAlignment,
        scroll_behavior: ScrollBehavior,
    ) -> bool;
}
