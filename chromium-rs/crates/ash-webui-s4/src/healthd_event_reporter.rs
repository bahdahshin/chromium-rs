// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/input/healthd_event_reporter.{h,cc}`.
//!
//! The mojom types `ash.diagnostics.mojom.KeyboardInfo` and
//! `KeyboardDiagnosticEventInfo` are not in `chromium-mojom`. The reporter is
//! generic over the keyboard info type `K`, which is the mojom struct in the
//! browser, and the interface `AshEventReporter` is a trait over `K`.
//!
//! The C++ constructor asks the mojo service manager for the reporter service.
//! Here the caller makes that request, with the
//! [`HEALTHD_REPORTER_INITIALIZATION_TIMEOUT`], and passes the remote to
//! [`HealthdEventReporter::new`].

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use ash_system_s3::keyboard_input_log::KeyEvent;
use chromium_mojom::bindings::Remote;

/// `kReporterInitializationTimeout`: the time that the service request of the
/// C++ constructor waits for the service, at most.
pub const HEALTHD_REPORTER_INITIALIZATION_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/// `ash.diagnostics.mojom.KeyboardDiagnosticEventInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardDiagnosticEventInfo<K> {
    /// The keyboard which has been tested.
    pub keyboard_info: K,
    /// Keys which have been tested, as evdev key codes.
    pub tested_keys: Vec<u32>,
    /// Top row keys which have been tested, as their positions on the top row.
    pub tested_top_row_keys: Vec<u32>,
}

/// `ash.cros_healthd.mojom.AshEventReporter`: sends the events to HealthD.
pub trait AshEventReporter<K> {
    /// `SendKeyboardDiagnosticEvent`.
    fn send_keyboard_diagnostic_event(&self, info: KeyboardDiagnosticEventInfo<K>);
}

/// `ExtractSetToVector()`: removes the set of `key` from `map`, and returns its
/// values in ascending order. Returns nothing if `key` is not in `map`.
fn extract_set_to_vector(key: u32, map: &mut BTreeMap<u32, BTreeSet<u32>>) -> Vec<u32> {
    match map.remove(&key) {
        Some(set) => set.into_iter().collect(),
        None => Vec::new(),
    }
}

/// `ash::diagnostics::HealthdEventReporter`: a helper class for reporting
/// keyboard diagnostic events to HealthD.
pub struct HealthdEventReporter<K: 'static> {
    /// Mojo interface to report the event to HealthD.
    healthd_ash_event_reporter: Remote<dyn AshEventReporter<K>>,
    /// These keep the keycode until the event being sent, per keyboard.
    tested_keycode: BTreeMap<u32, BTreeSet<u32>>,
    /// These keep the top row key until the event being sent, per keyboard.
    tested_top_row_key: BTreeMap<u32, BTreeSet<u32>>,
}

impl<K: Clone + 'static> HealthdEventReporter<K> {
    /// The constructor. `healthd_ash_event_reporter` is the remote of the
    /// reporter service, which the caller requested from the service manager.
    pub fn new(healthd_ash_event_reporter: Remote<dyn AshEventReporter<K>>) -> Self {
        Self {
            healthd_ash_event_reporter,
            tested_keycode: BTreeMap::new(),
            tested_top_row_key: BTreeMap::new(),
        }
    }

    /// `AddKeyEventForNextReport()`: adds a key event of a keyboard. This event
    /// is contained in the next diagnostic event of that keyboard.
    pub fn add_key_event_for_next_report(&mut self, keyboard_id: u32, key_event: &KeyEvent) {
        if key_event.top_row_position != -1 {
            // The position is converted as C++ converts an int to uint32_t.
            self.tested_top_row_key
                .entry(keyboard_id)
                .or_default()
                .insert(key_event.top_row_position as u32);
        } else {
            self.tested_keycode
                .entry(keyboard_id)
                .or_default()
                .insert(key_event.key_code);
        }
    }

    /// `ReportKeyboardDiagnosticEvent()`: reports the keyboard diagnostic event,
    /// with the keys that were added for the keyboard since the last report.
    pub fn report_keyboard_diagnostic_event(&mut self, keyboard_id: u32, keyboard_info: &K) {
        let event = KeyboardDiagnosticEventInfo {
            keyboard_info: keyboard_info.clone(),
            tested_keys: extract_set_to_vector(keyboard_id, &mut self.tested_keycode),
            tested_top_row_keys: extract_set_to_vector(keyboard_id, &mut self.tested_top_row_key),
        };
        self.healthd_ash_event_reporter
            .call(move |reporter| reporter.send_keyboard_diagnostic_event(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use std::cell::RefCell;
    use std::rc::Rc;

    const FAKE_KEYBOARD_ID: u32 = 42;
    const FAKE_KEY_CODE: u32 = 42;
    const FAKE_TOP_ROW_POSITION: i32 = 3;

    /// The keyboard info of the tests. The C++ tests use the default keyboard.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct FakeKeyboardInfo {
        id: u32,
    }

    /// `FakeAshEventReporter`: keeps the events that it receives.
    #[derive(Default)]
    struct FakeAshEventReporter {
        events: RefCell<Vec<KeyboardDiagnosticEventInfo<FakeKeyboardInfo>>>,
    }

    impl AshEventReporter<FakeKeyboardInfo> for FakeAshEventReporter {
        fn send_keyboard_diagnostic_event(
            &self,
            info: KeyboardDiagnosticEventInfo<FakeKeyboardInfo>,
        ) {
            self.events.borrow_mut().push(info);
        }
    }

    /// `HealthdEventReporterTest`: a reporter whose remote is bound to a fake
    /// service, and the task queue that delivers the calls.
    struct Fixture {
        queue: TaskQueue,
        service: Rc<FakeAshEventReporter>,
        // Kept alive, so that the pipe stays open.
        _receiver: Receiver<dyn AshEventReporter<FakeKeyboardInfo>>,
        reporter: HealthdEventReporter<FakeKeyboardInfo>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let (pending_remote, pending_receiver) =
                pipe::<dyn AshEventReporter<FakeKeyboardInfo>>(&queue);
            let service = Rc::new(FakeAshEventReporter::default());
            let target: Rc<dyn AshEventReporter<FakeKeyboardInfo>> = service.clone();
            let receiver = pending_receiver.bind(target);
            let reporter = HealthdEventReporter::new(pending_remote.bind());
            Self {
                queue,
                service,
                _receiver: receiver,
                reporter,
            }
        }

        /// `WaitKeyboardDiagnosticEvent()`: runs the calls that are waiting, and
        /// returns the event that the service received.
        fn wait_keyboard_diagnostic_event(&self) -> KeyboardDiagnosticEventInfo<FakeKeyboardInfo> {
            self.queue.run_until_idle();
            let mut events = self.service.events.borrow_mut();
            assert!(!events.is_empty(), "the service received an event");
            events.remove(0)
        }
    }

    fn key_event(key_code: u32, top_row_position: i32) -> KeyEvent {
        KeyEvent {
            id: FAKE_KEYBOARD_ID,
            event_type: ash_system_s3::keyboard_input_log::KeyEventType::Press,
            key_code,
            scan_code: 0,
            top_row_position,
        }
    }

    #[test]
    fn report_keyboard_event() {
        let mut fixture = Fixture::new();
        let fake_keyboard_info = FakeKeyboardInfo::default();

        let expected_event = KeyboardDiagnosticEventInfo {
            keyboard_info: fake_keyboard_info.clone(),
            tested_keys: Vec::new(),
            tested_top_row_keys: Vec::new(),
        };

        fixture
            .reporter
            .report_keyboard_diagnostic_event(FAKE_KEYBOARD_ID, &fake_keyboard_info);
        assert_eq!(fixture.wait_keyboard_diagnostic_event(), expected_event);
    }

    #[test]
    fn press_key() {
        let mut fixture = Fixture::new();
        let fake_keyboard_info = FakeKeyboardInfo::default();

        let expected_event = KeyboardDiagnosticEventInfo {
            keyboard_info: fake_keyboard_info.clone(),
            tested_keys: vec![FAKE_KEY_CODE],
            tested_top_row_keys: Vec::new(),
        };

        fixture
            .reporter
            .add_key_event_for_next_report(FAKE_KEYBOARD_ID, &key_event(FAKE_KEY_CODE, -1));
        fixture
            .reporter
            .report_keyboard_diagnostic_event(FAKE_KEYBOARD_ID, &fake_keyboard_info);
        assert_eq!(fixture.wait_keyboard_diagnostic_event(), expected_event);
    }

    #[test]
    fn press_top_row_key() {
        let mut fixture = Fixture::new();
        let fake_keyboard_info = FakeKeyboardInfo::default();

        let expected_event = KeyboardDiagnosticEventInfo {
            keyboard_info: fake_keyboard_info.clone(),
            tested_keys: Vec::new(),
            tested_top_row_keys: vec![FAKE_TOP_ROW_POSITION as u32],
        };

        // The key code of a top row key is not reported.
        fixture
            .reporter
            .add_key_event_for_next_report(FAKE_KEYBOARD_ID, &key_event(0, FAKE_TOP_ROW_POSITION));
        fixture
            .reporter
            .report_keyboard_diagnostic_event(FAKE_KEYBOARD_ID, &fake_keyboard_info);
        assert_eq!(fixture.wait_keyboard_diagnostic_event(), expected_event);
    }

    #[test]
    fn keys_are_sent_once_and_sorted() {
        let mut fixture = Fixture::new();
        let fake_keyboard_info = FakeKeyboardInfo { id: 7 };

        fixture
            .reporter
            .add_key_event_for_next_report(FAKE_KEYBOARD_ID, &key_event(30, -1));
        fixture
            .reporter
            .add_key_event_for_next_report(FAKE_KEYBOARD_ID, &key_event(10, -1));
        fixture
            .reporter
            .add_key_event_for_next_report(FAKE_KEYBOARD_ID, &key_event(30, -1));
        fixture
            .reporter
            .report_keyboard_diagnostic_event(FAKE_KEYBOARD_ID, &fake_keyboard_info);
        let first = fixture.wait_keyboard_diagnostic_event();
        assert_eq!(first.tested_keys, vec![10, 30]);

        // The keys of the last report are not sent again.
        fixture
            .reporter
            .report_keyboard_diagnostic_event(FAKE_KEYBOARD_ID, &fake_keyboard_info);
        let second = fixture.wait_keyboard_diagnostic_event();
        assert!(second.tested_keys.is_empty());
        assert!(second.tested_top_row_keys.is_empty());
    }
}
