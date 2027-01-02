// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::AccessibilityFocusRingInfo`: how an accessibility focus ring is drawn.

use third_party_api::skia::{color_set_argb, Color};
use ui_gfx_s2::geometry::rect::Rect;

/// `ash::FocusRingBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FocusRingBehavior {
    /// `FADE_OUT`: the ring fades out after it is shown.
    #[default]
    FadeOut,
    /// `PERSIST`: the ring stays until it is hidden.
    Persist,
}

/// `ash::FocusRingType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FocusRingType {
    /// `GLOW`.
    #[default]
    Glow,
    /// `SOLID`.
    Solid,
    /// `DASHED`.
    Dashed,
}

/// `ash::FocusRingStackingOrder`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FocusRingStackingOrder {
    /// `ABOVE_ACCESSIBILITY_BUBBLES`.
    #[default]
    AboveAccessibilityBubbles,
    /// `BELOW_ACCESSIBILITY_BUBBLES`.
    BelowAccessibilityBubbles,
}

/// `SK_ColorTRANSPARENT`.
const SK_COLOR_TRANSPARENT: Color = color_set_argb(0, 0, 0, 0);

/// `ash::AccessibilityFocusRingInfo`. The C++ class is not copyable, so this
/// type is not `Clone`.
#[derive(Debug, PartialEq)]
pub struct AccessibilityFocusRingInfo {
    /// The rectangles of the ring, in screen coordinates.
    pub rects_in_screen: Vec<Rect>,
    /// How the ring behaves after it is shown.
    pub behavior: FocusRingBehavior,
    /// How the ring is drawn.
    pub ring_type: FocusRingType,
    /// Where the ring is stacked relative to the accessibility bubbles.
    pub stacking_order: FocusRingStackingOrder,
    /// The colour of the ring.
    pub color: Color,
    /// The secondary colour of the ring.
    pub secondary_color: Color,
    /// The background colour of the ring.
    pub background_color: Color,
}

impl Default for AccessibilityFocusRingInfo {
    /// `AccessibilityFocusRingInfo()`: the default member values of the C++
    /// struct.
    fn default() -> Self {
        Self {
            rects_in_screen: Vec::new(),
            behavior: FocusRingBehavior::FadeOut,
            ring_type: FocusRingType::Glow,
            stacking_order: FocusRingStackingOrder::AboveAccessibilityBubbles,
            color: SK_COLOR_TRANSPARENT,
            secondary_color: SK_COLOR_TRANSPARENT,
            background_color: SK_COLOR_TRANSPARENT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_c_struct() {
        let info = AccessibilityFocusRingInfo::default();
        assert!(info.rects_in_screen.is_empty());
        assert_eq!(info.behavior, FocusRingBehavior::FadeOut);
        assert_eq!(info.ring_type, FocusRingType::Glow);
        assert_eq!(
            info.stacking_order,
            FocusRingStackingOrder::AboveAccessibilityBubbles
        );
        assert_eq!(info.color, SK_COLOR_TRANSPARENT);
    }

    #[test]
    fn equal_infos_compare_equal_field_by_field() {
        let mut a = AccessibilityFocusRingInfo::default();
        let b = AccessibilityFocusRingInfo::default();
        assert_eq!(a, b);
        a.ring_type = FocusRingType::Dashed;
        assert_ne!(a, b);
    }
}
