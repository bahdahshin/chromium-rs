// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/wayland/serial_tracker.{h,cc}`.
//!
//! The C++ asks libwayland for the next serial with `wl_display_next_serial`.
//! That call is taken as the [`WlDisplay`] trait, which the caller supplies.
//! LOG(ERROR) messages of `GetEventType` are not ported.

use std::fmt;

/// The part of `wl_display` that the tracker uses: `wl_display_next_serial`.
pub trait WlDisplay {
    /// Returns the next serial number of the display. The serial numbers wrap
    /// around the 32 bit space.
    fn next_serial(&self) -> u32;
}

/// Number of previous events to keep information about.
const MAX_EVENTS_TRACKED: u32 = 1024;

/// The kinds of input event that a serial can belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    PointerEnter,
    PointerLeave,
    PointerLeftButtonDown,
    PointerLeftButtonUp,
    PointerMiddleButtonDown,
    PointerMiddleButtonUp,
    PointerRightButtonDown,
    PointerRightButtonUp,
    PointerForwardButtonDown,
    PointerForwardButtonUp,
    PointerBackButtonDown,
    PointerBackButtonUp,
    TouchDown,
    TouchUp,
    OtherEvent,
}

impl EventType {
    /// `SerialTracker::ToString(EventType)`.
    pub fn as_str(self) -> &'static str {
        match self {
            EventType::PointerEnter => "pointer_enter",
            EventType::PointerLeave => "pointer_leave",
            EventType::PointerLeftButtonDown => "left_button_down",
            EventType::PointerLeftButtonUp => "left_button_up",
            EventType::PointerMiddleButtonDown => "middle_button_down",
            EventType::PointerMiddleButtonUp => "middle_button_up",
            EventType::PointerRightButtonDown => "right_button_down",
            EventType::PointerRightButtonUp => "right_button_up",
            EventType::PointerForwardButtonDown => "forward_button_down",
            EventType::PointerForwardButtonUp => "forward_button_up",
            EventType::PointerBackButtonDown => "back_button_down",
            EventType::PointerBackButtonUp => "back_button_up",
            EventType::TouchDown => "touch_down",
            EventType::TouchUp => "touch_up",
            EventType::OtherEvent => "other event",
        }
    }
}

/// Remembers the type of the input event of each recent serial number.
pub struct SerialTracker {
    /// `nullptr` after `shutdown`.
    display: Option<Box<dyn WlDisplay>>,
    /// The event types, in a circular buffer indexed by `serial % MAX_EVENTS_TRACKED`.
    events: Vec<EventType>,
    /// `[min_event, max_event)` is the half-open range of valid serial numbers.
    /// The serial numbers wrap around, so `max_event` may be below `min_event`.
    min_event: u32,
    max_event: u32,
    /// The serial of the key events, set by `maybe_next_key_serial`.
    key_serial: Option<u32>,
}

impl SerialTracker {
    /// `SerialTracker(wl_display*)`.
    pub fn new(display: Box<dyn WlDisplay>) -> Self {
        Self {
            display: Some(display),
            // The C++ vector is value-initialized, so an unset slot holds
            // POINTER_ENTER, the first enumerator.
            events: vec![EventType::PointerEnter; MAX_EVENTS_TRACKED as usize],
            min_event: 1,
            max_event: 1,
            key_serial: None,
        }
    }

    /// `Shutdown()`: after this, `get_next_serial` returns 0.
    pub fn shutdown(&mut self) {
        self.display = None;
    }

    /// `GetNextSerial(EventType)`: a new serial for `event_type`, or 0 after
    /// `shutdown`.
    pub fn get_next_serial(&mut self, event_type: EventType) -> u32 {
        let Some(display) = self.display.as_ref() else {
            return 0;
        };
        let serial = display.next_serial();
        let index = (serial % MAX_EVENTS_TRACKED) as usize;
        if let Some(slot) = self.events.get_mut(index) {
            *slot = event_type;
        }
        self.max_event = serial.wrapping_add(1);
        if self.max_event.wrapping_sub(self.min_event) > MAX_EVENTS_TRACKED {
            self.min_event = self.max_event.wrapping_sub(MAX_EVENTS_TRACKED);
        }
        serial
    }

    /// `GetEventType(serial)`: the type of the event of `serial`. Returns `None`
    /// if the serial was never sent or is too old.
    pub fn get_event_type(&self, serial: u32) -> Option<EventType> {
        if self.max_event < self.min_event {
            // The valid range has partly overflowed the 32 bit space, so only a
            // serial in neither the upper nor the lower part is rejected.
            if !((serial < self.max_event) || (serial >= self.min_event)) {
                return None;
            }
        } else if !((serial < self.max_event) && (serial >= self.min_event)) {
            // The normal case: the serial must be in the interval.
            return None;
        }
        let index = (serial % MAX_EVENTS_TRACKED) as usize;
        self.events.get(index).copied()
    }

    /// `MaybeNextKeySerial()`: the serial of the key events. A new one is made
    /// only if there is none.
    pub fn maybe_next_key_serial(&mut self) -> u32 {
        match self.key_serial {
            Some(serial) => serial,
            None => {
                let serial = self.get_next_serial(EventType::OtherEvent);
                self.key_serial = Some(serial);
                serial
            }
        }
    }

    /// `ResetKeySerial()`: the next `maybe_next_key_serial` makes a new serial.
    pub fn reset_key_serial(&mut self) {
        self.key_serial = None;
    }
}

impl fmt::Display for SerialTracker {
    /// `SerialTracker::ToString() const`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "min={}, max={}", self.min_event, self.max_event)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A display whose serial numbers count up from a start value.
    struct CountingDisplay {
        next: Rc<Cell<u32>>,
    }

    impl WlDisplay for CountingDisplay {
        fn next_serial(&self) -> u32 {
            let serial = self.next.get();
            self.next.set(serial.wrapping_add(1));
            serial
        }
    }

    fn tracker_starting_at(start: u32) -> (SerialTracker, Rc<Cell<u32>>) {
        let next = Rc::new(Cell::new(start));
        let tracker = SerialTracker::new(Box::new(CountingDisplay {
            next: Rc::clone(&next),
        }));
        (tracker, next)
    }

    #[test]
    fn event_type_names() {
        assert_eq!("pointer_enter", EventType::PointerEnter.as_str());
        assert_eq!(
            "left_button_down",
            EventType::PointerLeftButtonDown.as_str()
        );
        assert_eq!("back_button_up", EventType::PointerBackButtonUp.as_str());
        assert_eq!("other event", EventType::OtherEvent.as_str());
    }

    #[test]
    fn unset_slots_hold_pointer_enter_as_in_the_cpp_vector() {
        // The C++ events_ vector is value-initialized, so a slot that was never
        // written reads as POINTER_ENTER, the first enumerator.
        let (mut tracker, _) = tracker_starting_at(10);
        tracker.get_next_serial(EventType::TouchDown);
        assert_eq!(Some(EventType::PointerEnter), tracker.get_event_type(5));
    }

    #[test]
    fn serial_maps_to_its_event_type() {
        let (mut tracker, _) = tracker_starting_at(10);
        let serial = tracker.get_next_serial(EventType::TouchDown);
        assert_eq!(10, serial);
        assert_eq!(Some(EventType::TouchDown), tracker.get_event_type(serial));
    }

    #[test]
    fn unknown_serials_are_rejected() {
        let (mut tracker, _) = tracker_starting_at(10);
        tracker.get_next_serial(EventType::TouchDown);
        // Not sent yet.
        assert_eq!(None, tracker.get_event_type(11));
        // Below the range, which starts at 1.
        assert_eq!(None, tracker.get_event_type(0));
    }

    #[test]
    fn old_serials_expire_after_the_window() {
        let (mut tracker, _) = tracker_starting_at(100);
        let first = tracker.get_next_serial(EventType::PointerEnter);
        for _ in 0..MAX_EVENTS_TRACKED {
            tracker.get_next_serial(EventType::PointerLeave);
        }
        assert_eq!(None, tracker.get_event_type(first));
        assert_eq!(
            Some(EventType::PointerLeave),
            tracker.get_event_type(first + MAX_EVENTS_TRACKED)
        );
    }

    #[test]
    fn serials_wrap_around_the_32_bit_space() {
        let start = u32::MAX - 1;
        let (mut tracker, _) = tracker_starting_at(start);
        let a = tracker.get_next_serial(EventType::PointerLeftButtonDown);
        let b = tracker.get_next_serial(EventType::PointerLeftButtonUp);
        let c = tracker.get_next_serial(EventType::TouchUp);
        assert_eq!(u32::MAX - 1, a);
        assert_eq!(u32::MAX, b);
        assert_eq!(0, c);
        assert_eq!(
            Some(EventType::PointerLeftButtonDown),
            tracker.get_event_type(a)
        );
        assert_eq!(
            Some(EventType::PointerLeftButtonUp),
            tracker.get_event_type(b)
        );
        assert_eq!(Some(EventType::TouchUp), tracker.get_event_type(c));
        // A serial in the void between the two parts is rejected.
        assert_eq!(None, tracker.get_event_type(u32::MAX / 2));
    }

    #[test]
    fn shutdown_makes_next_serial_zero() {
        let (mut tracker, next) = tracker_starting_at(5);
        tracker.shutdown();
        assert_eq!(0, tracker.get_next_serial(EventType::TouchDown));
        // The display is not asked any more.
        assert_eq!(5, next.get());
    }

    #[test]
    fn key_serial_is_kept_until_reset() {
        let (mut tracker, _) = tracker_starting_at(20);
        let first = tracker.maybe_next_key_serial();
        assert_eq!(20, first);
        assert_eq!(first, tracker.maybe_next_key_serial());
        assert_eq!(Some(EventType::OtherEvent), tracker.get_event_type(first));

        tracker.reset_key_serial();
        assert_eq!(21, tracker.maybe_next_key_serial());
    }

    #[test]
    fn key_serial_after_shutdown_is_zero() {
        let (mut tracker, _) = tracker_starting_at(20);
        tracker.shutdown();
        assert_eq!(0, tracker.maybe_next_key_serial());
        assert_eq!(0, tracker.maybe_next_key_serial());
    }

    #[test]
    fn display_shows_the_range() {
        let (mut tracker, _) = tracker_starting_at(7);
        assert_eq!("min=1, max=1", tracker.to_string());
        tracker.get_next_serial(EventType::PointerEnter);
        assert_eq!("min=1, max=8", tracker.to_string());
    }
}
