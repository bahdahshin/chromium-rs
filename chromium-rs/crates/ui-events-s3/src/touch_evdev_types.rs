// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/touch_evdev_types.h` and `.cc`: the state of a touch
//! or stylus while the evdev events of it are read.

use chromium_base::time::TimeTicks;
use ui_events_s1::event_constants::EventPointerType;

/// Number of touch slots that the evdev touch converter keeps. The converter
/// uses the smaller of this and the maximum of `ABS_MT_SLOT` plus one.
pub const NUM_TOUCH_EVDEV_SLOTS: i32 = 20;

/// `ui::InProgressTouchEvdev`: a touch that is in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct InProgressTouchEvdev {
    /// Current touch major of this slot.
    pub major: i32,
    /// Current touch minor of this slot.
    pub minor: i32,
    /// Current tool type of this slot.
    pub tool_type: i32,
    /// Whether there is new information for the touch.
    pub altered: bool,
    /// Whether the touch was cancelled. Touch events should be ignored until a
    /// new touch is initiated.
    pub was_cancelled: bool,
    /// Whether the touch is going to be canceled.
    pub cancelled: bool,
    /// Whether the touch is delayed at first appearance. It is not reported yet.
    pub delayed: bool,
    /// Whether the touch was delayed before.
    pub was_delayed: bool,
    /// Whether the touch is held until the end, or no longer held.
    pub held: bool,
    /// Whether this touch was held before being sent.
    pub was_held: bool,
    pub was_touching: bool,
    pub touching: bool,
    pub x: f32,
    pub y: f32,
    /// Center of the touch.
    pub tool_x: f32,
    pub tool_y: f32,
    pub tracking_id: i32,
    pub slot: usize,
    pub radius_x: f32,
    pub radius_y: f32,
    pub pressure: f32,
    pub tool_code: i32,
    pub orientation: i32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub reported_tool_type: EventPointerType,
    pub stylus_button: bool,
    /// The starting position of the stroke.
    pub start_x: f32,
    pub start_y: f32,
}

impl Default for InProgressTouchEvdev {
    fn default() -> Self {
        Self {
            major: 0,
            minor: 0,
            tool_type: 0,
            altered: false,
            was_cancelled: false,
            cancelled: false,
            delayed: false,
            was_delayed: false,
            held: false,
            was_held: false,
            was_touching: false,
            touching: false,
            x: 0.0,
            y: 0.0,
            tool_x: 0.0,
            tool_y: 0.0,
            tracking_id: -1,
            slot: 0,
            radius_x: 0.0,
            radius_y: 0.0,
            pressure: 0.0,
            tool_code: 0,
            orientation: 0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            reported_tool_type: EventPointerType::Touch,
            stylus_button: false,
            start_x: 0.0,
            start_y: 0.0,
        }
    }
}

/// `ui::InProgressStylusState`: a stylus event with the device information
/// that it needs, and its timestamp.
#[derive(Clone, Debug, PartialEq)]
pub struct InProgressStylusState {
    pub stylus_event: InProgressTouchEvdev,
    /// Stylus x and y resolution, used for normalization.
    pub x_res: i32,
    pub y_res: i32,
    pub timestamp: TimeTicks,
}

impl Default for InProgressStylusState {
    fn default() -> Self {
        Self {
            stylus_event: InProgressTouchEvdev::default(),
            x_res: 1,
            y_res: 1,
            timestamp: TimeTicks::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_defaults() {
        let touch = InProgressTouchEvdev::default();
        assert_eq!(touch.tracking_id, -1);
        assert_eq!(touch.reported_tool_type, EventPointerType::Touch);
        assert!(!touch.touching);
        assert_eq!(NUM_TOUCH_EVDEV_SLOTS, 20);
    }

    #[test]
    fn stylus_defaults() {
        let stylus = InProgressStylusState::default();
        assert_eq!((stylus.x_res, stylus.y_res), (1, 1));
        assert_eq!(stylus.timestamp, TimeTicks::default());
        assert_eq!(stylus.stylus_event.tracking_id, -1);
    }
}
