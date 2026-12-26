// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/cursor_visibility_notifier.{h,cc}`.
//!
//! The C++ `CursorVisibilityNotifier::EventHandler` is the trait
//! [`EventHandler`] in this module.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_protocol_s1::input_filter::InputFilter;

/// `CursorVisibilityNotifier::EventHandler`.
pub trait EventHandler {
    /// Called when the cursor visibility changes.
    fn on_cursor_visibility_changed(&mut self, visible: bool);
}

/// Non-filtering `InputStub` implementation which detects changes into or out
/// of relative pointer mode, which corresponds to client-side pointer lock.
/// Coupled with a local input monitor detecting local mouse activity, this can
/// be used to toggle the visibility of the local mouse cursor.
pub struct CursorVisibilityNotifier {
    /// The `InputFilter` base class. Its input stub forwards events that are
    /// not filtered.
    input_filter: InputFilter,
    /// The handler is not owned. It is held weakly, so that dropping it stops
    /// the notifications.
    event_handler: Weak<RefCell<dyn EventHandler>>,
    has_triggered: bool,
    is_enabled: bool,
}

impl CursorVisibilityNotifier {
    /// Creates a notifier that forwards to `input_stub` and reports to
    /// `event_handler`.
    pub fn new(
        input_stub: Option<Weak<RefCell<dyn InputStub>>>,
        event_handler: Weak<RefCell<dyn EventHandler>>,
    ) -> Self {
        Self {
            input_filter: InputFilter::new(input_stub),
            event_handler,
            has_triggered: false,
            is_enabled: false,
        }
    }

    /// `OnLocalInput`: local mouse activity means the cursor is visible.
    pub fn on_local_input(&mut self) {
        self.notify_event_handler(true);
    }

    fn notify_event_handler(&mut self, enabled: bool) {
        if enabled != self.is_enabled || !self.has_triggered {
            if let Some(handler) = self.event_handler.upgrade() {
                handler.borrow_mut().on_cursor_visibility_changed(enabled);
            }
            self.is_enabled = enabled;
            self.has_triggered = true;
        }
    }
}

impl InputStub for CursorVisibilityNotifier {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        self.input_filter.inject_key_event(event);
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.input_filter.inject_text_event(event);
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        self.notify_event_handler(event.has_delta_x() || event.has_delta_y());

        self.input_filter.inject_mouse_event(event);
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        self.input_filter.inject_touch_event(event);
    }
}
