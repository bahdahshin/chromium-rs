// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/event_switches.h` and `.cc`: the command line switches of the
//! event code.
//!
//! The C++ constants are in `#if` blocks for Linux, ChromeOS and Ozone. This
//! port is built for the Linux side, so every switch is defined.

/// Enables compensation for unstable pinch zoom.
pub const COMPENSATE_FOR_UNSTABLE_PINCH_ZOOM: &str = "compensate-for-unstable-pinch-zoom";

/// Overrides the touch slop distance for gesture detection.
pub const TOUCH_SLOP_DISTANCE: &str = "touch-slop-distance";

/// Interprets events from these devices as touch events.
pub const TOUCH_DEVICES: &str = "touch-devices";

/// Interprets events from these devices as pen events.
pub const PEN_DEVICES: &str = "pen-devices";

/// Enables edge touch filtering.
pub const EDGE_TOUCH_FILTERING: &str = "edge-touch-filtering";

/// Disables the CancelAllTouches() function.
pub const DISABLE_CANCEL_ALL_TOUCHES: &str = "disable-cancel-all-touches";

/// Enables the microphone mute switch device state monitor.
pub const ENABLE_MICROPHONE_MUTE_SWITCH_DEVICE_SWITCH: &str =
    "enable-microphone-mute-switch-device";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(TOUCH_SLOP_DISTANCE, "touch-slop-distance");
        assert_eq!(PEN_DEVICES, "pen-devices");
        assert_eq!(
            ENABLE_MICROPHONE_MUTE_SWITCH_DEVICE_SWITCH,
            "enable-microphone-mute-switch-device"
        );
    }
}
