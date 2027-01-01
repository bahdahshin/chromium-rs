// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/touch_action.h`.
//!
//! `TouchAction` is an `enum class` with an `int` underlying type, used as a
//! bit set. Here it is a newtype over `i32`, so that `~` and the shifts of the
//! C++ code give the same values. The C++ operators are the `std::ops` traits.
//!
//! `TouchActionToString` ends the process (`NOTREACHED`) for a value that is not
//! one of the 64 names after the two internal bits are removed. Here it returns
//! `None` for such a value instead, see the differences in `lib.rs`.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// `kTouchActionBits`.
pub const TOUCH_ACTION_BITS: usize = 8;

/// `cc::TouchAction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TouchAction(pub i32);

impl TouchAction {
    /// No scrolling or zooming allowed.
    pub const NONE: TouchAction = TouchAction(0x0);
    pub const PAN_LEFT: TouchAction = TouchAction(0x1);
    pub const PAN_RIGHT: TouchAction = TouchAction(0x2);
    pub const PAN_X: TouchAction = TouchAction(Self::PAN_LEFT.0 | Self::PAN_RIGHT.0);
    pub const PAN_UP: TouchAction = TouchAction(0x4);
    pub const PAN_DOWN: TouchAction = TouchAction(0x8);
    pub const PAN_Y: TouchAction = TouchAction(Self::PAN_UP.0 | Self::PAN_DOWN.0);
    pub const PAN: TouchAction = TouchAction(Self::PAN_X.0 | Self::PAN_Y.0);
    pub const PINCH_ZOOM: TouchAction = TouchAction(0x10);
    pub const MANIPULATION: TouchAction = TouchAction(Self::PAN.0 | Self::PINCH_ZOOM.0);
    pub const DOUBLE_TAP_ZOOM: TouchAction = TouchAction(0x20);
    /// Used by the swipe to move cursor feature. It is not a web-visible value.
    pub const INTERNAL_PAN_X_SCROLLS: TouchAction = TouchAction(0x40);
    /// Used by the stylus handwriting feature. It is not a web-visible value.
    pub const INTERNAL_NOT_WRITABLE: TouchAction = TouchAction(0x80);
    pub const AUTO: TouchAction = TouchAction(
        Self::MANIPULATION.0
            | Self::DOUBLE_TAP_ZOOM.0
            | Self::INTERNAL_PAN_X_SCROLLS.0
            | Self::INTERNAL_NOT_WRITABLE.0,
    );
    /// `kMax`: all the bits of a `TouchAction`.
    pub const MAX: TouchAction = TouchAction((1 << TOUCH_ACTION_BITS) - 1);
}

impl BitOr for TouchAction {
    type Output = TouchAction;
    fn bitor(self, rhs: TouchAction) -> TouchAction {
        TouchAction(self.0 | rhs.0)
    }
}

impl BitOrAssign for TouchAction {
    fn bitor_assign(&mut self, rhs: TouchAction) {
        *self = *self | rhs;
    }
}

impl BitAnd for TouchAction {
    type Output = TouchAction;
    fn bitand(self, rhs: TouchAction) -> TouchAction {
        TouchAction(self.0 & rhs.0)
    }
}

impl BitAndAssign for TouchAction {
    fn bitand_assign(&mut self, rhs: TouchAction) {
        *self = *self & rhs;
    }
}

impl Not for TouchAction {
    type Output = TouchAction;
    fn not(self) -> TouchAction {
        TouchAction(!self.0)
    }
}

/// `TouchActionToString`. The two internal bits are removed first, and the
/// name is one of the 64 names of the C++ `switch`. Returns `None` when the
/// value is not one of them.
pub fn touch_action_to_string(touch_action: TouchAction) -> Option<&'static str> {
    // We skip printing internal panx scrolls since it's not a web exposed touch
    // action field.
    let touch_action = touch_action & !TouchAction::INTERNAL_PAN_X_SCROLLS;
    // We skip printing kInternalNotWritable since it's not a web exposed touch
    // action field.
    let touch_action = touch_action & !TouchAction::INTERNAL_NOT_WRITABLE;
    match touch_action.0 {
        0 => Some("NONE"),
        1 => Some("PAN_LEFT"),
        2 => Some("PAN_RIGHT"),
        3 => Some("PAN_X"),
        4 => Some("PAN_UP"),
        5 => Some("PAN_LEFT_PAN_UP"),
        6 => Some("PAN_RIGHT_PAN_UP"),
        7 => Some("PAN_X_PAN_UP"),
        8 => Some("PAN_DOWN"),
        9 => Some("PAN_LEFT_PAN_DOWN"),
        10 => Some("PAN_RIGHT_PAN_DOWN"),
        11 => Some("PAN_X_PAN_DOWN"),
        12 => Some("PAN_Y"),
        13 => Some("PAN_LEFT_PAN_Y"),
        14 => Some("PAN_RIGHT_PAN_Y"),
        15 => Some("PAN_X_PAN_Y"),
        16 => Some("PINCH_ZOOM"),
        17 => Some("PAN_LEFT_PINCH_ZOOM"),
        18 => Some("PAN_RIGHT_PINCH_ZOOM"),
        19 => Some("PAN_X_PINCH_ZOOM"),
        20 => Some("PAN_UP_PINCH_ZOOM"),
        21 => Some("PAN_LEFT_PAN_UP_PINCH_ZOOM"),
        22 => Some("PAN_RIGHT_PAN_UP_PINCH_ZOOM"),
        23 => Some("PAN_X_PAN_UP_PINCH_ZOOM"),
        24 => Some("PAN_DOWN_PINCH_ZOOM"),
        25 => Some("PAN_LEFT_PAN_DOWN_PINCH_ZOOM"),
        26 => Some("PAN_RIGHT_PAN_DOWN_PINCH_ZOOM"),
        27 => Some("PAN_X_PAN_DOWN_PINCH_ZOOM"),
        28 => Some("PAN_Y_PINCH_ZOOM"),
        29 => Some("PAN_LEFT_PAN_Y_PINCH_ZOOM"),
        30 => Some("PAN_RIGHT_PAN_Y_PINCH_ZOOM"),
        31 => Some("MANIPULATION"),
        32 => Some("DOUBLE_TAP_ZOOM"),
        33 => Some("PAN_LEFT_DOUBLE_TAP_ZOOM"),
        34 => Some("PAN_RIGHT_DOUBLE_TAP_ZOOM"),
        35 => Some("PAN_X_DOUBLE_TAP_ZOOM"),
        36 => Some("PAN_UP_DOUBLE_TAP_ZOOM"),
        37 => Some("PAN_LEFT_PAN_UP_DOUBLE_TAP_ZOOM"),
        38 => Some("PAN_RIGHT_PAN_UP_DOUBLE_TAP_ZOOM"),
        39 => Some("PAN_X_PAN_UP_DOUBLE_TAP_ZOOM"),
        40 => Some("PAN_DOWN_DOUBLE_TAP_ZOOM"),
        41 => Some("PAN_LEFT_PAN_DOWN_DOUBLE_TAP_ZOOM"),
        42 => Some("PAN_RIGHT_PAN_DOWN_DOUBLE_TAP_ZOOM"),
        43 => Some("PAN_X_PAN_DOWN_DOUBLE_TAP_ZOOM"),
        44 => Some("PAN_Y_DOUBLE_TAP_ZOOM"),
        45 => Some("PAN_LEFT_PAN_Y_DOUBLE_TAP_ZOOM"),
        46 => Some("PAN_RIGHT_PAN_Y_DOUBLE_TAP_ZOOM"),
        47 => Some("PAN_X_PAN_Y_DOUBLE_TAP_ZOOM"),
        48 => Some("PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        49 => Some("PAN_LEFT_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        50 => Some("PAN_RIGHT_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        51 => Some("PAN_X_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        52 => Some("PAN_UP_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        53 => Some("PAN_LEFT_PAN_UP_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        54 => Some("PAN_RIGHT_PAN_UP_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        55 => Some("PAN_X_PAN_UP_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        56 => Some("PAN_DOWN_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        57 => Some("PAN_LEFT_PAN_DOWN_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        58 => Some("PAN_RIGHT_PAN_DOWN_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        59 => Some("PAN_X_PAN_DOWN_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        60 => Some("PAN_Y_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        61 => Some("PAN_LEFT_PAN_Y_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        62 => Some("PAN_RIGHT_PAN_Y_PINCH_ZOOM_DOUBLE_TAP_ZOOM"),
        63 => Some("AUTO"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_operators() {
        assert_eq!(TouchAction::PAN_X.0, 3);
        assert_eq!(TouchAction::PAN.0, 0xF);
        assert_eq!(TouchAction::MANIPULATION.0, 0x1F);
        assert_eq!(TouchAction::AUTO.0, 0xFF);
        assert_eq!(TouchAction::MAX.0, 255);
        let mut action = TouchAction::PAN_LEFT;
        action |= TouchAction::PAN_UP;
        assert_eq!(action, TouchAction(5));
        action &= TouchAction::PAN_UP;
        assert_eq!(action, TouchAction::PAN_UP);
        assert_eq!((!TouchAction::NONE).0, -1);
    }

    #[test]
    fn names_of_touch_actions() {
        assert_eq!(touch_action_to_string(TouchAction::NONE), Some("NONE"));
        assert_eq!(
            touch_action_to_string(TouchAction::PAN_LEFT),
            Some("PAN_LEFT")
        );
        assert_eq!(touch_action_to_string(TouchAction::PAN_X), Some("PAN_X"));
        assert_eq!(
            touch_action_to_string(TouchAction(5)),
            Some("PAN_LEFT_PAN_UP")
        );
        assert_eq!(
            touch_action_to_string(TouchAction::MANIPULATION),
            Some("MANIPULATION")
        );
        assert_eq!(
            touch_action_to_string(TouchAction(62)),
            Some("PAN_RIGHT_PAN_Y_PINCH_ZOOM_DOUBLE_TAP_ZOOM")
        );
        assert_eq!(touch_action_to_string(TouchAction::AUTO), Some("AUTO"));
    }

    #[test]
    fn internal_bits_are_not_printed() {
        assert_eq!(
            touch_action_to_string(TouchAction::INTERNAL_PAN_X_SCROLLS),
            Some("NONE")
        );
        assert_eq!(
            touch_action_to_string(TouchAction::PAN_UP | TouchAction::INTERNAL_NOT_WRITABLE),
            Some("PAN_UP")
        );
        assert_eq!(touch_action_to_string(TouchAction::MAX), Some("AUTO"));
    }

    #[test]
    fn values_outside_the_names_give_none() {
        assert_eq!(touch_action_to_string(TouchAction(-1)), None);
        assert_eq!(touch_action_to_string(TouchAction(0x100)), None);
    }
}
