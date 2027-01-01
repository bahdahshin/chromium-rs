// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/input/keyboard_input_data_event_watcher.{h,cc}`:
//! turns the evdev events of a keyboard into key presses and releases, and
//! sends them to a [`KeyboardInputDispatcher`].
//!
//! `KeyboardInputDataEventWatcher` is an [`InputDataEventWatcher`] whose
//! processor is a [`KeyboardEventProcessor`].

use std::rc::Weak;

use super::input_data_event_watcher::codes::{EV_KEY, EV_MSC, EV_SYN, MSC_SCAN, SYN_REPORT};
use super::input_data_event_watcher::{EventProcessor, InputDataEventWatcher, InputEvent};

/// `KeyboardInputDataEventWatcher::Dispatcher`.
pub trait KeyboardInputDispatcher {
    /// Emits the components of a key event.
    /// `id` maps to the evdev id. `key_code` is defined in
    /// `<linux/input-event-codes.h>`. `scan_code` is additional key
    /// identification data. `down` tells whether the key is pressed.
    fn send_input_key_event(&self, id: u32, key_code: u32, scan_code: u32, down: bool);
}

/// The value of `key_state` for a released key.
const KEY_RELEASE_VALUE: u32 = 0;

/// The processor of a keyboard: it accumulates the `EV_*` records until a
/// `SYN_REPORT` and then dispatches the key.
pub struct KeyboardEventProcessor {
    evdev_id: u32,
    /// `EV_` information pending for SYN_REPORT to dispatch.
    pub(crate) pending_scan_code: u32,
    pub(crate) pending_key_code: u32,
    pub(crate) pending_key_state: u32,
    dispatcher: Weak<dyn KeyboardInputDispatcher>,
}

impl KeyboardEventProcessor {
    pub fn new(evdev_id: u32, dispatcher: Weak<dyn KeyboardInputDispatcher>) -> Self {
        Self {
            evdev_id,
            pending_scan_code: 0,
            pending_key_code: 0,
            pending_key_state: 0,
            dispatcher,
        }
    }

    /// `ConvertKeyEvent`: dispatches the key once the whole key event is known.
    pub fn convert_key_event(&self, key_code: u32, key_state: u32, scan_code: u32) {
        let down = key_state != KEY_RELEASE_VALUE;
        if let Some(dispatcher) = self.dispatcher.upgrade() {
            dispatcher.send_input_key_event(self.evdev_id, key_code, scan_code, down);
        }
    }
}

impl EventProcessor for KeyboardEventProcessor {
    /// `ProcessEvent`: processes evdev event structures directly from the
    /// kernel. For more information, see the kernel documentation for
    /// input/event-codes.rst.
    fn process_event(&mut self, input: &InputEvent) {
        match input.event_type {
            EV_MSC => {
                if input.code == MSC_SCAN {
                    self.pending_scan_code = input.value as u32;
                }
            }
            EV_KEY => {
                self.pending_key_code = u32::from(input.code);
                self.pending_key_state = input.value as u32;
            }
            EV_SYN => {
                if input.code == SYN_REPORT {
                    self.convert_key_event(
                        self.pending_key_code,
                        self.pending_key_state,
                        self.pending_scan_code,
                    );
                }
                self.pending_key_code = 0;
                self.pending_key_state = 0;
                self.pending_scan_code = 0;
            }
            _ => {}
        }
    }
}

/// `KeyboardInputDataEventWatcher`.
pub type KeyboardInputDataEventWatcher = InputDataEventWatcher<KeyboardEventProcessor>;

impl KeyboardInputDataEventWatcher {
    /// `ConvertKeyEvent` of the watcher.
    pub fn convert_key_event(&self, key_code: u32, key_state: u32, scan_code: u32) {
        self.processor
            .borrow()
            .convert_key_event(key_code, key_state, scan_code);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::super::input_data_event_watcher::codes::*;
    use super::super::input_data_event_watcher::{EvdevEnvironment, EvdevFd, InputEvent};
    use super::*;
    use std::rc::Weak;

    const FAKE_EVDEV_ID: u32 = 999;
    const SCAN_CODE_KEY_A: u32 = 0x1E;
    const KEY_PRESSED: i32 = 1;
    const KEY_RELEASED: i32 = 0;

    /// Events fired when an alphanumeric key is pressed.
    const FAKE_KEY_A_PRESS_AND_RELEASE: [InputEvent; 6] = [
        // Input events for "A" key down.
        InputEvent {
            event_type: EV_MSC,
            code: MSC_SCAN,
            value: SCAN_CODE_KEY_A as i32,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_A,
            value: KEY_PRESSED,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for "A" key up.
        InputEvent {
            event_type: EV_MSC,
            code: 4,
            value: SCAN_CODE_KEY_A as i32,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_A,
            value: KEY_RELEASED,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
    ];

    /// Unhandled keyboard Evdev codes. The value is set to "1" arbitrarily.
    /// Set of unhandled events does not cover all possible events only the
    /// events available and unhandled from the internal keyboard of a Magolor
    /// device.
    const UNHANDLED_KEYBOARD_EVDEV_EVENTS: [InputEvent; 11] = [
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for "caplocks" LED on.
        InputEvent {
            event_type: EV_LED,
            code: LED_CAPSL,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for "numlock" LED on.
        InputEvent {
            event_type: EV_LED,
            code: LED_NUML,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for "scroll" LED on.
        InputEvent {
            event_type: EV_LED,
            code: LED_SCROLLL,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for auto repeat delay.
        InputEvent {
            event_type: EV_REP,
            code: REP_DELAY,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
        // Input events for auto repeat period.
        InputEvent {
            event_type: EV_REP,
            code: REP_PERIOD,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        },
    ];

    /// Simple stub that tracks dispatch events.
    #[derive(Default)]
    struct StubDispatcher {
        calls: RefCell<Vec<(u32, u32, u32, bool)>>,
    }

    impl KeyboardInputDispatcher for StubDispatcher {
        fn send_input_key_event(&self, id: u32, key_code: u32, scan_code: u32, down: bool) {
            self.calls
                .borrow_mut()
                .push((id, key_code, scan_code, down));
        }
    }

    #[derive(Default)]
    struct NoDevice {
        opened: Cell<u32>,
    }

    impl EvdevEnvironment for NoDevice {
        fn open_device(&self, _path: &str) -> Option<Box<dyn EvdevFd>> {
            self.opened.set(self.opened.get() + 1);
            None
        }

        fn log_error(&self, _message: &str) {}
    }

    /// Creates a watcher with no device, so that nothing is read from a file.
    fn make_watcher(dispatcher: &Rc<StubDispatcher>) -> Rc<KeyboardInputDataEventWatcher> {
        let weak = Rc::downgrade(dispatcher);
        let weak: Weak<dyn KeyboardInputDispatcher> = weak;
        KeyboardInputDataEventWatcher::new(
            FAKE_EVDEV_ID,
            Rc::new(NoDevice::default()),
            KeyboardEventProcessor::new(FAKE_EVDEV_ID, weak),
        )
    }

    /// `VerifyDispatcherCall`.
    fn verify_dispatcher_call(
        dispatcher: &StubDispatcher,
        index: usize,
        expected_key_code: u32,
        expected_down: bool,
    ) {
        let (id, key_code, _scan_code, down) = dispatcher.calls.borrow()[index];
        assert_eq!(FAKE_EVDEV_ID, id);
        assert_eq!(expected_key_code, key_code);
        assert_eq!(expected_down, down);
    }

    /// `StandardKeyPressDispatchesKeyEvent`: regular keydown and keyup are
    /// reported.
    #[test]
    fn standard_key_press_dispatches_key_event() {
        let dispatcher = Rc::new(StubDispatcher::default());
        let watcher = make_watcher(&dispatcher);
        assert_eq!(0, dispatcher.calls.borrow().len());
        for input in &FAKE_KEY_A_PRESS_AND_RELEASE {
            watcher.process_event(input);
        }

        // Two events dispatched.
        assert_eq!(2, dispatcher.calls.borrow().len());
        // Event 1: "A" key down.
        verify_dispatcher_call(&dispatcher, 0, u32::from(KEY_A), true);
        // Event 2: "A" key up.
        verify_dispatcher_call(&dispatcher, 1, u32::from(KEY_A), false);
    }

    /// `UnknownEvCodes`: unknown event codes are reported as `KEY_RESERVED`
    /// released.
    #[test]
    fn unknown_ev_codes() {
        let dispatcher = Rc::new(StubDispatcher::default());
        let watcher = make_watcher(&dispatcher);
        assert_eq!(0, dispatcher.calls.borrow().len());

        for input in &UNHANDLED_KEYBOARD_EVDEV_EVENTS {
            watcher.process_event(input);
        }

        // Six SYN_REPORT events dispatch six releases.
        assert_eq!(6, dispatcher.calls.borrow().len());
        for index in 0..dispatcher.calls.borrow().len() {
            // Default empty event state.
            verify_dispatcher_call(&dispatcher, index, u32::from(KEY_RESERVED), false);
        }
    }
}
