// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/input_event_tracker.{h,cc}`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::event::{
    KeyEvent, MouseEvent, MouseEvent_MouseButton, TextEvent, TouchEvent, TouchEventPoint,
    TouchEvent_TouchEventType,
};
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_host_s1::webrtc_types::DesktopVector;

use crate::dom_code::DomCode;

/// Filtering `InputStub` which tracks mouse and keyboard input events before
/// passing them on to its input stub, and can dispatch release events to the
/// input stub for all currently-pressed keys and buttons when necessary.
///
/// The input stub is held weakly: the C++ holds a raw pointer that the owner
/// must keep alive. A dead stub receives nothing.
#[derive(Default)]
pub struct InputEventTracker {
    input_stub: Option<Weak<RefCell<dyn InputStub>>>,
    pressed_keys: BTreeSet<DomCode>,
    mouse_pos: DesktopVector,
    mouse_button_state: u32,
    touch_point_ids: BTreeSet<u32>,
}

impl InputEventTracker {
    /// A tracker with no input stub, as the C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// A tracker that forwards to `input_stub`.
    pub fn with_input_stub(input_stub: Weak<RefCell<dyn InputStub>>) -> Self {
        Self {
            input_stub: Some(input_stub),
            ..Self::default()
        }
    }

    /// Sets the input stub that events are forwarded to. `None` clears it.
    pub fn set_input_stub(&mut self, input_stub: Option<Weak<RefCell<dyn InputStub>>>) {
        self.input_stub = input_stub;
    }

    /// Returns true if the key with the specified USB code is currently pressed.
    pub fn is_key_pressed(&self, usb_keycode: DomCode) -> bool {
        self.pressed_keys.contains(&usb_keycode)
    }

    /// Returns the count of keys currently pressed.
    pub fn pressed_key_count(&self) -> usize {
        self.pressed_keys.len()
    }

    /// Dispatches release events for all currently-pressed keys, mouse buttons,
    /// and touch points to the input stub.
    pub fn release_all(&mut self) {
        let Some(stub) = self.stub() else {
            debug_assert!(false, "InputEventTracker has no input stub");
            return;
        };
        let mut stub = stub.borrow_mut();

        // Release all pressed keys.
        let keys: Vec<DomCode> = self.pressed_keys.iter().copied().collect();
        for keycode in keys {
            let event = KeyEvent {
                pressed: Some(false),
                usb_keycode: Some(keycode.0),
                ..KeyEvent::default()
            };
            stub.inject_key_event(&event);
        }
        self.pressed_keys.clear();

        // Release all mouse buttons.
        for i in
            (MouseEvent_MouseButton::BUTTON_UNDEFINED.0 + 1)..MouseEvent_MouseButton::BUTTON_MAX.0
        {
            if self.mouse_button_state & (1u32 << (i - 1)) != 0 {
                // The C++ notes that event injectors should cope with positionless
                // events by using the current cursor position, and that this code
                // would then not set the position here.
                let mouse = MouseEvent {
                    x: Some(self.mouse_pos.x()),
                    y: Some(self.mouse_pos.y()),
                    button: Some(MouseEvent_MouseButton(i)),
                    button_down: Some(false),
                    ..MouseEvent::default()
                };
                stub.inject_mouse_event(&mouse);
            }
        }
        self.mouse_button_state = 0;

        // Cancel all active touch points.
        if !self.touch_point_ids.is_empty() {
            let cancel_all_touch_event = TouchEvent {
                event_type: Some(TouchEvent_TouchEventType::TOUCH_POINT_CANCEL),
                touch_points: self
                    .touch_point_ids
                    .iter()
                    .map(|&touch_point_id| TouchEventPoint {
                        id: Some(touch_point_id),
                        ..TouchEventPoint::default()
                    })
                    .collect(),
                ..TouchEvent::default()
            };
            stub.inject_touch_event(&cancel_all_touch_event);
            self.touch_point_ids.clear();
        }
        debug_assert!(self.touch_point_ids.is_empty());
    }

    /// Like `release_all`, but conditional on a modifier key tracked by this
    /// class being pressed without the corresponding parameter indicating that
    /// it should be.
    pub fn release_all_if_modifiers_stuck(
        &mut self,
        alt_expected: bool,
        ctrl_expected: bool,
        os_expected: bool,
        shift_expected: bool,
    ) {
        let alt_down = self.pressed_keys.contains(&DomCode::ALT_LEFT)
            || self.pressed_keys.contains(&DomCode::ALT_RIGHT);
        let ctrl_down = self.pressed_keys.contains(&DomCode::CONTROL_LEFT)
            || self.pressed_keys.contains(&DomCode::CONTROL_RIGHT);
        let os_down = self.pressed_keys.contains(&DomCode::META_LEFT)
            || self.pressed_keys.contains(&DomCode::META_RIGHT);
        let shift_down = self.pressed_keys.contains(&DomCode::SHIFT_LEFT)
            || self.pressed_keys.contains(&DomCode::SHIFT_RIGHT);

        if (alt_down && !alt_expected)
            || (ctrl_down && !ctrl_expected)
            || (os_down && !os_expected)
            || (shift_down && !shift_expected)
        {
            self.release_all();
        }
    }

    /// The input stub, if it is still alive.
    fn stub(&self) -> Option<Rc<RefCell<dyn InputStub>>> {
        self.input_stub.as_ref().and_then(Weak::upgrade)
    }

    /// Forwards to the input stub. The C++ DCHECKs that it is set.
    fn forward(&self, forward: impl FnOnce(&mut dyn InputStub)) {
        let Some(stub) = self.stub() else {
            debug_assert!(false, "InputEventTracker has no input stub");
            return;
        };
        forward(&mut *stub.borrow_mut());
    }
}

impl InputStub for InputEventTracker {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        // We don't need to track the keyboard lock states of key down events.
        // Pressed keys will be released with |lock_states| set to 0.
        // The lock states of auto generated key up events don't matter as long
        // as we release all the pressed keys at blurring/disconnection time.
        if event.has_pressed() && event.has_usb_keycode() {
            if event.pressed() {
                self.pressed_keys.insert(DomCode(event.usb_keycode()));
            } else {
                self.pressed_keys.remove(&DomCode(event.usb_keycode()));
            }
        }
        self.forward(|stub| stub.inject_key_event(event));
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.forward(|stub| stub.inject_text_event(event));
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        if event.has_x() && event.has_y() && !event.has_delta_x() && !event.has_delta_y() {
            self.mouse_pos = DesktopVector::new(event.x(), event.y());
        }
        if event.has_button() && event.has_button_down() {
            // Button values are defined in remoting/proto/event.proto.
            let button = event.button().0;
            if (1..MouseEvent_MouseButton::BUTTON_MAX.0).contains(&button) {
                let button_change = 1u32 << (button - 1);
                if event.button_down() {
                    self.mouse_button_state |= button_change;
                } else {
                    self.mouse_button_state &= !button_change;
                }
            }
        }
        self.forward(|stub| stub.inject_mouse_event(event));
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        // We only need the IDs to cancel all touch points in ReleaseAll(). Other
        // fields do not have to be tracked here as long as the host keeps track
        // of them.
        let event_type = event.event_type();
        if event_type == TouchEvent_TouchEventType::TOUCH_POINT_START {
            for touch_point in &event.touch_points {
                let inserted = self.touch_point_ids.insert(touch_point.id());
                debug_assert!(inserted, "touch point {} started twice", touch_point.id());
            }
        } else if event_type == TouchEvent_TouchEventType::TOUCH_POINT_END
            || event_type == TouchEvent_TouchEventType::TOUCH_POINT_CANCEL
        {
            for touch_point in &event.touch_points {
                let removed = self.touch_point_ids.remove(&touch_point.id());
                debug_assert!(
                    removed,
                    "touch point {} ended while not active",
                    touch_point.id()
                );
            }
        }
        self.forward(|stub| stub.inject_touch_event(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One event that the stub received, in order.
    #[derive(Clone, Debug, PartialEq)]
    enum Injected {
        Key(KeyEvent),
        Mouse(MouseEvent),
        Touch(TouchEvent),
    }

    /// A stub that records every event it receives, as gmock's MockInputStub
    /// does for the C++ tests.
    #[derive(Default)]
    struct MockInputStub {
        injected: Vec<Injected>,
    }

    impl InputStub for MockInputStub {
        fn inject_key_event(&mut self, event: &KeyEvent) {
            self.injected.push(Injected::Key(event.clone()));
        }

        fn inject_text_event(&mut self, _event: &TextEvent) {}

        fn inject_mouse_event(&mut self, event: &MouseEvent) {
            self.injected.push(Injected::Mouse(event.clone()));
        }

        fn inject_touch_event(&mut self, event: &TouchEvent) {
            self.injected.push(Injected::Touch(event.clone()));
        }
    }

    /// The tracker and the recording stub, with the stub kept alive.
    struct Fixture {
        stub: Rc<RefCell<MockInputStub>>,
        tracker: InputEventTracker,
    }

    impl Fixture {
        fn new() -> Self {
            let stub = Rc::new(RefCell::new(MockInputStub::default()));
            let weak = Rc::downgrade(&stub) as Weak<RefCell<dyn InputStub>>;
            Self {
                stub,
                tracker: InputEventTracker::with_input_stub(weak),
            }
        }

        fn injected(&self) -> Vec<Injected> {
            self.stub.borrow().injected.clone()
        }
    }

    const BUTTON_LEFT: MouseEvent_MouseButton = MouseEvent_MouseButton::BUTTON_LEFT;
    const BUTTON_RIGHT: MouseEvent_MouseButton = MouseEvent_MouseButton::BUTTON_RIGHT;

    fn new_usb_event(usb_keycode: u32, pressed: bool) -> KeyEvent {
        KeyEvent {
            usb_keycode: Some(usb_keycode),
            pressed: Some(pressed),
            // Create all key events with the hardcoded |lock_state| in this test.
            lock_states: Some(
                chromium_proto::remoting::proto::event::KeyEvent_LockStates::LOCK_STATES_CAPSLOCK.0
                    as u32,
            ),
            ..KeyEvent::default()
        }
    }

    /// The events the tests expect for a key with CAPS LOCK in its lock states.
    fn caps_key(usb_keycode: u32, pressed: bool) -> Injected {
        Injected::Key(new_usb_event(usb_keycode, pressed))
    }

    /// The release event for a key, which has no lock states.
    fn released_key(usb_keycode: u32) -> Injected {
        Injected::Key(KeyEvent {
            usb_keycode: Some(usb_keycode),
            pressed: Some(false),
            ..KeyEvent::default()
        })
    }

    fn press_and_release_usb(tracker: &mut InputEventTracker, usb_keycode: u32) {
        tracker.inject_key_event(&new_usb_event(usb_keycode, true));
        tracker.inject_key_event(&new_usb_event(usb_keycode, false));
    }

    fn new_mouse_event(x: i32, y: i32, button: MouseEvent_MouseButton, down: bool) -> MouseEvent {
        MouseEvent {
            x: Some(x),
            y: Some(y),
            button: Some(button),
            button_down: Some(down),
            ..MouseEvent::default()
        }
    }

    /// The mouse release that the tracker sends for a button at (x, y).
    fn released_mouse(x: i32, y: i32, button: MouseEvent_MouseButton) -> Injected {
        Injected::Mouse(new_mouse_event(x, y, button, false))
    }

    fn touch_event(event_type: TouchEvent_TouchEventType, ids: &[u32]) -> TouchEvent {
        TouchEvent {
            event_type: Some(event_type),
            touch_points: ids
                .iter()
                .map(|&id| TouchEventPoint {
                    id: Some(id),
                    ..TouchEventPoint::default()
                })
                .collect(),
            ..TouchEvent::default()
        }
    }

    // Verify that keys that were pressed and released aren't re-released.
    #[test]
    fn nothing_to_release() {
        let mut f = Fixture::new();
        press_and_release_usb(&mut f.tracker, 1);
        press_and_release_usb(&mut f.tracker, 2);
        f.tracker
            .inject_mouse_event(&new_mouse_event(0, 0, BUTTON_LEFT, true));
        f.tracker
            .inject_mouse_event(&new_mouse_event(0, 0, BUTTON_LEFT, false));
        f.tracker.release_all();

        assert_eq!(
            f.injected(),
            vec![
                caps_key(1, true),
                caps_key(1, false),
                caps_key(2, true),
                caps_key(2, false),
                Injected::Mouse(new_mouse_event(0, 0, BUTTON_LEFT, true)),
                Injected::Mouse(new_mouse_event(0, 0, BUTTON_LEFT, false)),
            ]
        );
    }

    // Verify that keys that were left pressed get released.
    #[test]
    fn release_all_keys() {
        let mut f = Fixture::new();
        f.tracker.inject_key_event(&new_usb_event(3, true));
        press_and_release_usb(&mut f.tracker, 1);
        press_and_release_usb(&mut f.tracker, 2);
        f.tracker
            .inject_mouse_event(&new_mouse_event(0, 0, BUTTON_RIGHT, true));
        f.tracker
            .inject_mouse_event(&new_mouse_event(0, 0, BUTTON_LEFT, true));
        f.tracker
            .inject_mouse_event(&new_mouse_event(1, 1, BUTTON_LEFT, false));

        assert!(!f.tracker.is_key_pressed(DomCode(1)));
        assert!(!f.tracker.is_key_pressed(DomCode(2)));
        assert!(f.tracker.is_key_pressed(DomCode(3)));
        assert_eq!(f.tracker.pressed_key_count(), 1);

        f.tracker.release_all();

        assert_eq!(
            f.injected(),
            vec![
                caps_key(3, true),
                caps_key(1, true),
                caps_key(1, false),
                caps_key(2, true),
                caps_key(2, false),
                Injected::Mouse(new_mouse_event(0, 0, BUTTON_RIGHT, true)),
                Injected::Mouse(new_mouse_event(0, 0, BUTTON_LEFT, true)),
                Injected::Mouse(new_mouse_event(1, 1, BUTTON_LEFT, false)),
                // The key should be released but |lock_states| should not be set.
                released_key(3),
                released_mouse(1, 1, BUTTON_RIGHT),
            ]
        );
    }

    // Verify that we track both USB-based key events correctly.
    #[test]
    fn track_usb_key_events() {
        let mut f = Fixture::new();
        f.tracker.inject_key_event(&new_usb_event(3, true));
        f.tracker.inject_key_event(&new_usb_event(6, true));
        f.tracker.inject_key_event(&new_usb_event(7, true));
        f.tracker.inject_key_event(&new_usb_event(5, true));
        f.tracker.inject_key_event(&new_usb_event(5, true));
        press_and_release_usb(&mut f.tracker, 2);

        assert!(!f.tracker.is_key_pressed(DomCode(1)));
        assert!(!f.tracker.is_key_pressed(DomCode(2)));
        assert!(f.tracker.is_key_pressed(DomCode(3)));
        assert!(f.tracker.is_key_pressed(DomCode(5)));
        assert!(f.tracker.is_key_pressed(DomCode(6)));
        assert!(f.tracker.is_key_pressed(DomCode(7)));
        assert_eq!(f.tracker.pressed_key_count(), 4);

        f.tracker.release_all();

        // The keys are released in ascending order, without lock states.
        assert_eq!(
            f.injected(),
            vec![
                caps_key(3, true),
                caps_key(6, true),
                caps_key(7, true),
                caps_key(5, true),
                caps_key(5, true),
                caps_key(2, true),
                caps_key(2, false),
                released_key(3),
                released_key(5),
                released_key(6),
                released_key(7),
            ]
        );
    }

    // Verify that invalid events get passed through but not tracked.
    #[test]
    fn invalid_events_not_tracked() {
        let mut f = Fixture::new();
        f.tracker.inject_key_event(&new_usb_event(3, true));
        press_and_release_usb(&mut f.tracker, 1);
        let invalid_event1 = KeyEvent {
            pressed: Some(true),
            ..KeyEvent::default()
        };
        f.tracker.inject_key_event(&invalid_event1);
        let invalid_event2 = KeyEvent {
            usb_keycode: Some(6),
            ..KeyEvent::default()
        };
        f.tracker.inject_key_event(&invalid_event2);
        press_and_release_usb(&mut f.tracker, 2);

        assert!(!f.tracker.is_key_pressed(DomCode(1)));
        assert!(!f.tracker.is_key_pressed(DomCode(2)));
        assert!(f.tracker.is_key_pressed(DomCode(3)));
        assert_eq!(f.tracker.pressed_key_count(), 1);

        f.tracker.release_all();

        assert_eq!(
            f.injected(),
            vec![
                caps_key(3, true),
                caps_key(1, true),
                caps_key(1, false),
                Injected::Key(invalid_event1),
                Injected::Key(invalid_event2),
                caps_key(2, true),
                caps_key(2, false),
                released_key(3),
            ]
        );
    }

    // All touch points added with multiple touch events should be released as
    // a cancel event.
    #[test]
    fn release_all_touch_points() {
        let mut f = Fixture::new();
        let start_event1 = touch_event(TouchEvent_TouchEventType::TOUCH_POINT_START, &[1, 2]);
        f.tracker.inject_touch_event(&start_event1);
        let start_event2 = touch_event(TouchEvent_TouchEventType::TOUCH_POINT_START, &[3, 5, 8]);
        f.tracker.inject_touch_event(&start_event2);
        f.tracker.release_all();

        assert_eq!(
            f.injected(),
            vec![
                Injected::Touch(start_event1),
                Injected::Touch(start_event2),
                Injected::Touch(touch_event(
                    TouchEvent_TouchEventType::TOUCH_POINT_CANCEL,
                    &[1, 2, 3, 5, 8],
                )),
            ]
        );
    }

    // Add some touch points and remove only a subset of them. ReleaseAll()
    // should cancel all the remaining touch points.
    #[test]
    fn release_all_remaining_touch_points() {
        let mut f = Fixture::new();
        let start_event = touch_event(TouchEvent_TouchEventType::TOUCH_POINT_START, &[1, 2, 3]);
        f.tracker.inject_touch_event(&start_event);
        let end_event = touch_event(TouchEvent_TouchEventType::TOUCH_POINT_END, &[1]);
        f.tracker.inject_touch_event(&end_event);
        let cancel_event = touch_event(TouchEvent_TouchEventType::TOUCH_POINT_CANCEL, &[3]);
        f.tracker.inject_touch_event(&cancel_event);
        f.tracker.release_all();

        assert_eq!(
            f.injected(),
            vec![
                Injected::Touch(start_event),
                Injected::Touch(end_event),
                Injected::Touch(cancel_event),
                Injected::Touch(touch_event(
                    TouchEvent_TouchEventType::TOUCH_POINT_CANCEL,
                    &[2]
                )),
            ]
        );
    }
}
