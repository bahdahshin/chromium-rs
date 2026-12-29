// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/observing_input_filter.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
use remoting_base_s2::protocol::input_stub::InputStub;

use crate::input_filter::InputFilter;

/// One remote input event, which the callback of [`ObservingInputFilter`]
/// receives by reference.
#[derive(Clone, Copy, Debug)]
pub enum InputEvent<'a> {
    Key(&'a KeyEvent),
    Text(&'a TextEvent),
    Mouse(&'a MouseEvent),
    Touch(&'a TouchEvent),
}

/// Called for each remote input event received.
pub type InputEventCallback = Rc<dyn Fn(InputEvent<'_>)>;

/// An [`InputFilter`] that also reports each event to a callback before it is
/// forwarded.
pub struct ObservingInputFilter {
    filter: InputFilter,
    on_input_event: Option<InputEventCallback>,
}

impl ObservingInputFilter {
    /// Creates a filter that forwards to `input_stub`.
    pub fn new(input_stub: Option<Weak<RefCell<dyn InputStub>>>) -> Self {
        Self {
            filter: InputFilter::new(input_stub),
            on_input_event: None,
        }
    }

    /// Sets the callback that is called for each remote input event.
    pub fn set_input_event_callback(&mut self, on_input_event: InputEventCallback) {
        self.on_input_event = Some(on_input_event);
    }

    /// Clears the callback, which stops notifications from being sent.
    pub fn clear_input_event_callback(&mut self) {
        self.on_input_event = None;
    }

    fn notify(&self, event: InputEvent<'_>) {
        if let Some(on_input_event) = &self.on_input_event {
            on_input_event(event);
        }
    }
}

impl InputStub for ObservingInputFilter {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        self.notify(InputEvent::Key(event));
        self.filter.inject_key_event(event);
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.notify(InputEvent::Text(event));
        self.filter.inject_text_event(event);
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        self.notify(InputEvent::Mouse(event));
        self.filter.inject_mouse_event(event);
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        self.notify(InputEvent::Touch(event));
        self.filter.inject_touch_event(event);
    }
}
