// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_gesture_params.h` and `.cc`.
//!
//! The enums `GestureSourceType` and `InputEventPattern` come from the mojom
//! file `content/common/input/input_injector.mojom`. No crate of this tree
//! has them, so they are defined here with the mojom names and order.

use std::any::Any;

/// `content::mojom::GestureSourceType`. `TouchpadInput` is an alias of
/// `MouseInput` in the mojom file, and is written as an associated constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureSourceType {
    DefaultInput,
    TouchInput,
    MouseInput,
    PenInput,
}

impl GestureSourceType {
    /// `kTouchpadInput`, which has the same value as `MouseInput`.
    pub const TOUCHPAD_INPUT: GestureSourceType = GestureSourceType::MouseInput;
}

/// `content::mojom::InputEventPattern`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEventPattern {
    DefaultPattern,
    OnePerVsync,
    TwoPerVsync,
    EveryOtherVsync,
}

/// `SyntheticGestureParams::GestureType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureType {
    SmoothMove,
    SmoothScroll,
    SmoothDrag,
    Pinch,
    Tap,
    PointerActionList,
    /// Used to synchronize with the renderer to a known state. See
    /// `WaitForInputProcessed` in `input_handler.mojom`.
    WaitForInputProcessed,
}

/// `SyntheticGestureParams::SYNTHETIC_GESTURE_TYPE_MAX`.
pub const SYNTHETIC_GESTURE_TYPE_MAX: GestureType = GestureType::PointerActionList;

/// `SyntheticGestureParams::kDefaultSpeedInPixelsPerSec`.
pub const DEFAULT_SPEED_IN_PIXELS_PER_SEC: i32 = 800;

/// The data that every `SyntheticGestureParams` has, in the base class.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticGestureParamsBase {
    pub gesture_source_type: GestureSourceType,
    pub from_devtools_debugger: bool,
    pub vsync_offset_ms: f32,
    pub input_event_pattern: InputEventPattern,
}

impl SyntheticGestureParamsBase {
    /// The C++ default constructor: `kDefaultInput` and the member initializers.
    pub fn new() -> Self {
        Self {
            gesture_source_type: GestureSourceType::DefaultInput,
            from_devtools_debugger: false,
            vsync_offset_ms: 0.0,
            input_event_pattern: InputEventPattern::DefaultPattern,
        }
    }
}

impl Default for SyntheticGestureParamsBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `content::SyntheticGestureParams`: the base class of the parameters of each
/// gesture. The subclasses live in other slices and implement this trait.
///
/// `as_any` lets a `SyntheticGesture` get back its concrete parameter type.
pub trait SyntheticGestureParams: Any {
    fn base(&self) -> &SyntheticGestureParamsBase;
    fn base_mut(&mut self) -> &mut SyntheticGestureParamsBase;
    /// `GetGestureType()`, the pure virtual method.
    fn gesture_type(&self) -> GestureType;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// `SyntheticGestureParams::IsGestureSourceTypeSupported()`, on Linux and
/// ChromeOS. Both use Aura, so touch and mouse input are supported.
///
/// The Android branch and the branch without Aura are left out, because they
/// are not Linux or ChromeOS.
pub fn is_gesture_source_type_supported(gesture_source_type: GestureSourceType) -> bool {
    if gesture_source_type == GestureSourceType::DefaultInput {
        return true;
    }
    gesture_source_type == GestureSourceType::TouchInput
        || gesture_source_type == GestureSourceType::MouseInput
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_params_use_default_input() {
        let base = SyntheticGestureParamsBase::new();
        assert_eq!(base.gesture_source_type, GestureSourceType::DefaultInput);
        assert!(!base.from_devtools_debugger);
        assert_eq!(base.vsync_offset_ms, 0.0);
        assert_eq!(base.input_event_pattern, InputEventPattern::DefaultPattern);
    }

    #[test]
    fn supports_touch_and_mouse_only_on_aura() {
        assert!(is_gesture_source_type_supported(
            GestureSourceType::DefaultInput
        ));
        assert!(is_gesture_source_type_supported(
            GestureSourceType::TouchInput
        ));
        assert!(is_gesture_source_type_supported(
            GestureSourceType::MouseInput
        ));
        assert!(!is_gesture_source_type_supported(
            GestureSourceType::PenInput
        ));
        assert_eq!(
            GestureSourceType::TOUCHPAD_INPUT,
            GestureSourceType::MouseInput
        );
    }
}
