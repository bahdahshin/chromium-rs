// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/gamepad/gamepad_event.h` and `.cc`: one event of a gamepad.

use chromium_base::time::TimeTicks;

/// `ui::GamepadEventType`: the three kinds of gamepad events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamepadEventType {
    Button,
    Axis,
    Frame,
}

/// `ui::GamepadEvent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GamepadEvent {
    device_id: i32,
    event_type: GamepadEventType,
    /// Evdev scancode.
    code: u16,
    value: f64,
    timestamp: TimeTicks,
}

impl GamepadEvent {
    pub fn new(
        device_id: i32,
        event_type: GamepadEventType,
        code: u16,
        value: f64,
        timestamp: TimeTicks,
    ) -> Self {
        Self {
            device_id,
            event_type,
            code,
            value,
            timestamp,
        }
    }

    pub fn device_id(&self) -> i32 {
        self.device_id
    }

    pub fn event_type(&self) -> GamepadEventType {
        self.event_type
    }

    pub fn code(&self) -> u16 {
        self.code
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn timestamp(&self) -> TimeTicks {
        self.timestamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getters_return_the_fields() {
        let event = GamepadEvent::new(3, GamepadEventType::Axis, 0x00, -0.5, TimeTicks::default());
        assert_eq!(event.device_id(), 3);
        assert_eq!(event.event_type(), GamepadEventType::Axis);
        assert_eq!(event.code(), 0);
        assert_eq!(event.value(), -0.5);
        assert_eq!(event.timestamp(), TimeTicks::default());
    }
}
