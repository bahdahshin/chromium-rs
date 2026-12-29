// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/base/owned_window_anchor.h`.
//!
//! The anchor says where an owned window, such as a menu or a tooltip, is
//! placed, so that a compositor can move it. The C++ bit operators of
//! `OwnedWindowConstraintAdjustment` are functions here, since the type is
//! defined in `ui-base-s1`, and Rust does not allow this crate to implement
//! `BitOr` for it.

use ui_base_s1::ui_base_types::{
    OwnedWindowAnchorGravity, OwnedWindowAnchorPosition, OwnedWindowConstraintAdjustment,
};
use ui_gfx_s2::geometry::Rect;

/// `ui::OwnedWindowAnchor`: the anchor of an owned window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnedWindowAnchor {
    /// The rectangle of the anchor, in window coordinates.
    pub anchor_rect: Rect,
    /// Where the anchor is, relative to `anchor_rect`.
    pub anchor_position: OwnedWindowAnchorPosition,
    /// The direction in which the owned window is placed from the anchor.
    pub anchor_gravity: OwnedWindowAnchorGravity,
    /// How the compositor may move or resize the owned window.
    pub constraint_adjustment: OwnedWindowConstraintAdjustment,
}

/// The `operator|` of `OwnedWindowConstraintAdjustment`: the bits of either.
pub const fn constraint_adjustment_or(
    left: OwnedWindowConstraintAdjustment,
    right: OwnedWindowConstraintAdjustment,
) -> OwnedWindowConstraintAdjustment {
    OwnedWindowConstraintAdjustment(left.0 | right.0)
}

/// The `operator&` of `OwnedWindowConstraintAdjustment`: the bits of both.
pub const fn constraint_adjustment_and(
    left: OwnedWindowConstraintAdjustment,
    right: OwnedWindowConstraintAdjustment,
) -> OwnedWindowConstraintAdjustment {
    OwnedWindowConstraintAdjustment(left.0 & right.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_anchor_has_no_position_or_adjustment() {
        let anchor = OwnedWindowAnchor::default();
        assert_eq!(OwnedWindowAnchorPosition::None, anchor.anchor_position);
        assert_eq!(OwnedWindowAnchorGravity::None, anchor.anchor_gravity);
        assert_eq!(
            OwnedWindowConstraintAdjustment::ADJUSTMENT_NONE,
            anchor.constraint_adjustment
        );
    }

    #[test]
    fn adjustment_bit_operators() {
        let slide_and_flip = constraint_adjustment_or(
            OwnedWindowConstraintAdjustment::ADJUSTMENT_SLIDE_X,
            OwnedWindowConstraintAdjustment::ADJUSTMENT_FLIP_Y,
        );
        assert_eq!(0b1001, slide_and_flip.0);
        assert_eq!(
            OwnedWindowConstraintAdjustment::ADJUSTMENT_FLIP_Y,
            constraint_adjustment_and(
                slide_and_flip,
                OwnedWindowConstraintAdjustment::ADJUSTMENT_FLIP_Y
            )
        );
    }
}
