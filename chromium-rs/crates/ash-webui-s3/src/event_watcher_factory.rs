// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/input/event_watcher_factory.{h,cc}`: makes
//! the watchers of the input devices.

use std::rc::{Rc, Weak};

use super::input_data_event_watcher::EvdevEnvironment;
use super::keyboard_input_data_event_watcher::{
    KeyboardEventProcessor, KeyboardInputDataEventWatcher, KeyboardInputDispatcher,
};

/// `EventWatcherFactory`: creates the [`KeyboardInputDataEventWatcher`] of a
/// device.
pub trait EventWatcherFactory {
    /// Creates a watcher which dispatches keyboard events. The watcher is not
    /// started.
    fn make_keyboard_event_watcher(
        &self,
        evdev_id: u32,
        dispatcher: Weak<dyn KeyboardInputDispatcher>,
    ) -> Rc<KeyboardInputDataEventWatcher>;
}

/// `EventWatcherFactoryImpl`: opens the devices through `environment`.
pub struct EventWatcherFactoryImpl {
    environment: Rc<dyn EvdevEnvironment>,
}

impl EventWatcherFactoryImpl {
    pub fn new(environment: Rc<dyn EvdevEnvironment>) -> Self {
        Self { environment }
    }
}

impl EventWatcherFactory for EventWatcherFactoryImpl {
    fn make_keyboard_event_watcher(
        &self,
        evdev_id: u32,
        dispatcher: Weak<dyn KeyboardInputDispatcher>,
    ) -> Rc<KeyboardInputDataEventWatcher> {
        KeyboardInputDataEventWatcher::new(
            evdev_id,
            self.environment.clone(),
            KeyboardEventProcessor::new(evdev_id, dispatcher),
        )
    }
}
