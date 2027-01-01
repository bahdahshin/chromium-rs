// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/devices/haptic_touchpad_effects.h`, which no crate has.
//! It is two short enums, so it is ported here for `input_controller`.

/// `ui::HapticTouchpadEffect`: the haptic feedback effects of a touchpad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HapticTouchpadEffect {
    /// UI feedback for snapping into place.
    Snap = 0,
    /// UI feedback for snapping out of place.
    SnapReverse = 1,
    /// UI feedback for reaching a limit or boundary.
    Knock = 2,
    /// UI feedback for discrete state changes.
    Tick = 3,
    /// UI feedback for activating a feature.
    ToggleOn = 4,
    /// UI feedback for deactivating a feature.
    ToggleOff = 5,
    /// Standard touchpad button down effect.
    Press = 6,
    /// Standard touchpad button up effect.
    Release = 7,
    /// Deeper (more force) touchpad button down effect.
    DeepPress = 8,
    /// Deeper (more force) touchpad button up effect.
    DeepRelease = 9,
}

/// `ui::HapticTouchpadEffectStrength`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HapticTouchpadEffectStrength {
    Low = 1,
    Medium = 3,
    High = 5,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_values_follow_the_header() {
        assert_eq!(HapticTouchpadEffect::Snap as u32, 0);
        assert_eq!(HapticTouchpadEffect::Tick as u32, 3);
        assert_eq!(HapticTouchpadEffect::DeepRelease as u32, 9);
    }

    #[test]
    fn strength_values_follow_the_header() {
        assert_eq!(HapticTouchpadEffectStrength::Low as u32, 1);
        assert_eq!(HapticTouchpadEffectStrength::Medium as u32, 3);
        assert_eq!(HapticTouchpadEffectStrength::High as u32, 5);
    }
}
