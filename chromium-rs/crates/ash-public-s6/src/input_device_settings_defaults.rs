// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/system/input_device_settings/input_device_settings_defaults.h`.
//!
//! The two `ui::mojom` enums come from `ui/events/ash/mojom/*.mojom`, which is
//! in the tree but has no generated crate; their values are copied from the
//! `.mojom` files.

use chromium_base::time::TimeDelta;

/// `ui::mojom::ExtendedFkeysModifier`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtendedFkeysModifier {
    #[default]
    Disabled = 0,
    Alt = 1,
    Shift = 2,
    CtrlShift = 3,
}

/// `ui::mojom::SimulateRightClickModifier`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SimulateRightClickModifier {
    #[default]
    None = 0,
    Alt = 1,
    Search = 2,
}

/// `kDefaultAutoRepeatDelay`: `kDefaultKeyAutoRepeatDelay` of `ash/constants`.
pub fn default_auto_repeat_delay() -> TimeDelta {
    ash_public_s4::ash_constants::default_key_auto_repeat_delay()
}

/// `kDefaultAutoRepeatInterval`: `kDefaultKeyAutoRepeatInterval` of
/// `ash/constants`.
pub fn default_auto_repeat_interval() -> TimeDelta {
    ash_public_s4::ash_constants::default_key_auto_repeat_interval()
}

pub const DEFAULT_AUTO_REPEAT_ENABLED: bool = true;
pub const DEFAULT_SUPPRESS_META_F_KEY_REWRITES: bool = false;
pub const DEFAULT_TOP_ROW_ARE_F_KEYS: bool = false;
pub const DEFAULT_TOP_ROW_ARE_F_KEYS_EXTERNAL: bool = true;
pub const DEFAULT_FKEY: ExtendedFkeysModifier = ExtendedFkeysModifier::Disabled;
pub const DEFAULT_SWAP_RIGHT: bool = false;
pub const DEFAULT_SENSITIVITY: i32 = 3;
pub const DEFAULT_REVERSE_SCROLLING: bool = false;
pub const DEFAULT_ACCELERATION_ENABLED: bool = true;
pub const DEFAULT_SCROLL_ACCELERATION_ENABLED: bool = true;
pub const DEFAULT_SCROLL_SENSITIVITY: i32 = 3;
pub const DEFAULT_TAP_TO_CLICK_ENABLED: bool = true;
pub const DEFAULT_TAP_DRAGGING_ENABLED: bool = false;
pub const DEFAULT_THREE_FINGER_CLICK_ENABLED: bool = false;
pub const DEFAULT_HAPTIC_FEEDBACK_ENABLED: bool = false;
pub const DEFAULT_HAPTIC_SENSITIVITY: i32 = 3;
pub const DEFAULT_SIMULATE_RIGHT_CLICK: SimulateRightClickModifier =
    SimulateRightClickModifier::None;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        assert_eq!(default_auto_repeat_delay(), TimeDelta::from_millis(500));
        assert_eq!(DEFAULT_FKEY, ExtendedFkeysModifier::Disabled);
        assert_eq!(
            DEFAULT_SIMULATE_RIGHT_CLICK,
            SimulateRightClickModifier::None
        );
        assert_eq!(DEFAULT_SENSITIVITY, 3);
        assert_eq!(SimulateRightClickModifier::Search as i32, 2);
        assert_eq!(ExtendedFkeysModifier::CtrlShift as i32, 3);
    }
}
