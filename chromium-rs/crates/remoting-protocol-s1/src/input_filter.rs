// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/input_filter.{h,cc}`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
use remoting_base_s2::protocol::input_stub::InputStub;

/// Forwards input events to an input stub, while enabled.
pub struct InputFilter {
    input_stub: Option<Weak<RefCell<dyn InputStub>>>,
    enabled: bool,
}

impl Default for InputFilter {
    /// The C++ default constructor: no stub, and enabled.
    fn default() -> Self {
        Self {
            input_stub: None,
            enabled: true,
        }
    }
}

impl InputFilter {
    /// A filter that forwards to `input_stub`, and is enabled.
    pub fn new(input_stub: Option<Weak<RefCell<dyn InputStub>>>) -> Self {
        Self {
            input_stub,
            enabled: true,
        }
    }

    /// Sets the InputStub that events will be forwarded to.
    pub fn set_input_stub(&mut self, input_stub: Option<Weak<RefCell<dyn InputStub>>>) {
        self.input_stub = input_stub;
    }

    /// Enables or disables routing of events to the InputStub.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Whether events are routed to the InputStub.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Calls `forward` on the stub, if the filter is enabled and the stub is
    /// set and still alive.
    fn forward(&self, forward: impl FnOnce(&mut dyn InputStub)) {
        if !self.enabled {
            return;
        }
        let Some(stub) = self.input_stub.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        forward(&mut *stub.borrow_mut());
    }
}

impl InputStub for InputFilter {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        self.forward(|stub| stub.inject_key_event(event));
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.forward(|stub| stub.inject_text_event(event));
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        self.forward(|stub| stub.inject_mouse_event(event));
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        self.forward(|stub| stub.inject_touch_event(event));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// What the mock stub received, in order.
    #[derive(Clone, Debug, PartialEq)]
    enum Received {
        Key(KeyEvent),
        Text(TextEvent),
        Mouse(MouseEvent),
    }

    #[derive(Default)]
    struct MockInputStub {
        received: Vec<Received>,
        touch_count: usize,
    }

    impl InputStub for MockInputStub {
        fn inject_key_event(&mut self, event: &KeyEvent) {
            self.received.push(Received::Key(event.clone()));
        }
        fn inject_text_event(&mut self, event: &TextEvent) {
            self.received.push(Received::Text(event.clone()));
        }
        fn inject_mouse_event(&mut self, event: &MouseEvent) {
            self.received.push(Received::Mouse(event.clone()));
        }
        fn inject_touch_event(&mut self, _event: &TouchEvent) {
            self.touch_count += 1;
        }
    }

    fn new_key_event(usb_keycode: u32, pressed: bool) -> KeyEvent {
        KeyEvent {
            usb_keycode: Some(usb_keycode),
            pressed: Some(pressed),
            ..KeyEvent::default()
        }
    }

    fn new_text_event(text: &str) -> TextEvent {
        TextEvent {
            text: Some(text.to_string()),
            ..TextEvent::default()
        }
    }

    fn mouse_move_event(x: i32, y: i32) -> MouseEvent {
        MouseEvent {
            x: Some(x),
            y: Some(y),
            ..MouseEvent::default()
        }
    }

    fn inject_test_sequence(input_stub: &mut dyn InputStub) {
        input_stub.inject_key_event(&new_key_event(0, true));
        input_stub.inject_key_event(&new_key_event(0, false));
        input_stub.inject_text_event(&new_text_event("test"));
        input_stub.inject_mouse_event(&mouse_move_event(10, 20));
    }

    #[test]
    fn events_pass_through_filter() {
        let stub = Rc::new(RefCell::new(MockInputStub::default()));
        let stub_dyn: Rc<RefCell<dyn InputStub>> = stub.clone();
        let mut input_filter = InputFilter::new(Some(Rc::downgrade(&stub_dyn)));
        inject_test_sequence(&mut input_filter);
        assert_eq!(
            stub.borrow().received,
            vec![
                Received::Key(new_key_event(0, true)),
                Received::Key(new_key_event(0, false)),
                Received::Text(new_text_event("test")),
                Received::Mouse(mouse_move_event(10, 20)),
            ]
        );
    }

    #[test]
    fn ignore_events_if_disabled() {
        let stub = Rc::new(RefCell::new(MockInputStub::default()));
        let stub_dyn: Rc<RefCell<dyn InputStub>> = stub.clone();
        let mut input_filter = InputFilter::new(Some(Rc::downgrade(&stub_dyn)));
        input_filter.set_enabled(false);
        inject_test_sequence(&mut input_filter);
        assert!(stub.borrow().received.is_empty());
    }

    #[test]
    fn ignore_events_if_not_configured() {
        let mut input_filter = InputFilter::default();
        inject_test_sequence(&mut input_filter);
    }

    #[test]
    fn touch_events_pass_through_filter() {
        let stub = Rc::new(RefCell::new(MockInputStub::default()));
        let stub_dyn: Rc<RefCell<dyn InputStub>> = stub.clone();
        let mut input_filter = InputFilter::new(Some(Rc::downgrade(&stub_dyn)));
        input_filter.inject_touch_event(&TouchEvent::default());
        assert_eq!(stub.borrow().touch_count, 1);
    }
}
