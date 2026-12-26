// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/hid_detection/bluetooth_hid_detector.h` and
//! `.cc`.
//!
//! The C++ base class has the non-virtual `Start`, `Stop` and `Notify` methods,
//! and pure virtual implementation methods. Here [`BluetoothHidDetector`] is the
//! trait with those methods as default methods, and the implementation writes
//! the `perform_*` and state methods.
//!
//! The delegate is not owned, as the C++ `raw_ptr` is not. The detector keeps a
//! weak pointer to it. A notification does nothing when no delegate is set, or
//! when the delegate was dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `hid_detection::BluetoothHidPairingState`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothHidPairingState {
    /// The code that the HID needs to pair.
    pub code: String,
    /// The number of keys of the code that were entered.
    pub num_keys_entered: u8,
}

impl BluetoothHidPairingState {
    /// The constructor with the two fields.
    pub fn new(code: String, num_keys_entered: u8) -> Self {
        Self {
            code,
            num_keys_entered,
        }
    }
}

/// `BluetoothHidDetector::InputDevicesStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputDevicesStatus {
    /// `pointer_is_missing`.
    pub pointer_is_missing: bool,
    /// `keyboard_is_missing`.
    pub keyboard_is_missing: bool,
}

/// `BluetoothHidDetector::BluetoothHidType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluetoothHidType {
    /// A mouse, trackball, touchpad, etc.
    Pointer,
    Keyboard,
    KeyboardPointerCombo,
}

/// `BluetoothHidDetector::BluetoothHidMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothHidMetadata {
    /// `name`.
    pub name: String,
    /// `type`.
    pub r#type: BluetoothHidType,
}

impl BluetoothHidMetadata {
    /// The constructor with the two fields.
    pub fn new(name: String, r#type: BluetoothHidType) -> Self {
        Self { name, r#type }
    }
}

/// `BluetoothHidDetector::BluetoothHidDetectionStatus`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothHidDetectionStatus {
    /// The device currently being paired with.
    pub current_pairing_device: Option<BluetoothHidMetadata>,
    /// Set if the current pairing needs a code that the user must enter. It is
    /// always `None` if `current_pairing_device` is `None`.
    pub pairing_state: Option<BluetoothHidPairingState>,
}

impl BluetoothHidDetectionStatus {
    /// The constructor with the two fields.
    pub fn new(
        current_pairing_device: Option<BluetoothHidMetadata>,
        pairing_state: Option<BluetoothHidPairingState>,
    ) -> Self {
        Self {
            current_pairing_device,
            pairing_state,
        }
    }
}

/// `BluetoothHidDetector::Delegate`.
pub trait BluetoothHidDetectorDelegate {
    /// `OnBluetoothHidStatusChanged`: runs whenever any detection status
    /// property changes.
    fn on_bluetooth_hid_status_changed(&mut self);
}

/// `hid_detection::BluetoothHidDetector`.
pub trait BluetoothHidDetector {
    /// The `delegate_` of C++, which is not owned.
    fn delegate_slot(&mut self) -> &mut Option<Weak<RefCell<dyn BluetoothHidDetectorDelegate>>>;

    /// `PerformStartBluetoothHidDetection`: the implementation of start.
    fn perform_start_bluetooth_hid_detection(&mut self, input_devices_status: InputDevicesStatus);

    /// `PerformStopBluetoothHidDetection`: the implementation of stop.
    fn perform_stop_bluetooth_hid_detection(&mut self, is_using_bluetooth: bool);

    /// `SetInputDevicesStatus`: informs the detector which HID types are
    /// connected.
    fn set_input_devices_status(&mut self, input_devices_status: InputDevicesStatus);

    /// `GetBluetoothHidDetectionStatus`: the current status.
    fn get_bluetooth_hid_detection_status(&self) -> BluetoothHidDetectionStatus;

    /// `StartBluetoothHidDetection`: begins scanning. Notifies `delegate`
    /// whenever the status updates.
    ///
    /// # Panics
    ///
    /// Panics if detection has already started, as C++ `DCHECK` checks.
    fn start_bluetooth_hid_detection(
        &mut self,
        delegate: &Rc<RefCell<dyn BluetoothHidDetectorDelegate>>,
        input_devices_status: InputDevicesStatus,
    ) {
        assert!(
            self.delegate_slot().is_none(),
            "Bluetooth HID detection has already started"
        );
        *self.delegate_slot() = Some(Rc::downgrade(delegate));
        self.perform_start_bluetooth_hid_detection(input_devices_status);
    }

    /// `StopBluetoothHidDetection`: stops scanning. `is_using_bluetooth` says
    /// whether a HID is connected by Bluetooth.
    ///
    /// # Panics
    ///
    /// Panics if detection has not started, as C++ `DCHECK` checks.
    fn stop_bluetooth_hid_detection(&mut self, is_using_bluetooth: bool) {
        assert!(
            self.delegate_slot().is_some(),
            "Bluetooth HID detection has not started"
        );
        self.perform_stop_bluetooth_hid_detection(is_using_bluetooth);
        *self.delegate_slot() = None;
    }

    /// `NotifyBluetoothHidDetectionStatusChanged`: tells the delegate that the
    /// status changed. Does nothing if no delegate is set, or if the delegate
    /// was dropped.
    fn notify_bluetooth_hid_detection_status_changed(&mut self) {
        let delegate = self.delegate_slot().as_ref().and_then(Weak::upgrade);
        if let Some(delegate) = delegate {
            delegate.borrow_mut().on_bluetooth_hid_status_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A detector that records what its `perform_*` methods were given.
    #[derive(Default)]
    struct FakeDetector {
        delegate: Option<Weak<RefCell<dyn BluetoothHidDetectorDelegate>>>,
        started_with: Option<InputDevicesStatus>,
        stopped_using_bluetooth: Option<bool>,
    }

    impl BluetoothHidDetector for FakeDetector {
        fn delegate_slot(
            &mut self,
        ) -> &mut Option<Weak<RefCell<dyn BluetoothHidDetectorDelegate>>> {
            &mut self.delegate
        }

        fn perform_start_bluetooth_hid_detection(&mut self, status: InputDevicesStatus) {
            self.started_with = Some(status);
        }

        fn perform_stop_bluetooth_hid_detection(&mut self, is_using_bluetooth: bool) {
            self.stopped_using_bluetooth = Some(is_using_bluetooth);
        }

        fn set_input_devices_status(&mut self, _input_devices_status: InputDevicesStatus) {}

        fn get_bluetooth_hid_detection_status(&self) -> BluetoothHidDetectionStatus {
            BluetoothHidDetectionStatus::new(None, None)
        }
    }

    #[derive(Default)]
    struct CountingDelegate {
        changes: usize,
    }

    impl BluetoothHidDetectorDelegate for CountingDelegate {
        fn on_bluetooth_hid_status_changed(&mut self) {
            self.changes += 1;
        }
    }

    #[test]
    fn start_stop_and_notify() {
        let delegate: Rc<RefCell<dyn BluetoothHidDetectorDelegate>> =
            Rc::new(RefCell::new(CountingDelegate::default()));
        let mut detector = FakeDetector::default();
        let status = InputDevicesStatus {
            pointer_is_missing: true,
            keyboard_is_missing: false,
        };
        detector.start_bluetooth_hid_detection(&delegate, status);
        assert_eq!(detector.started_with, Some(status));
        detector.notify_bluetooth_hid_detection_status_changed();
        detector.stop_bluetooth_hid_detection(true);
        assert_eq!(detector.stopped_using_bluetooth, Some(true));
        assert!(detector.delegate.is_none());
    }

    #[test]
    #[should_panic]
    fn starting_twice_panics() {
        let delegate: Rc<RefCell<dyn BluetoothHidDetectorDelegate>> =
            Rc::new(RefCell::new(CountingDelegate::default()));
        let mut detector = FakeDetector::default();
        detector.start_bluetooth_hid_detection(&delegate, InputDevicesStatus::default());
        detector.start_bluetooth_hid_detection(&delegate, InputDevicesStatus::default());
    }

    #[test]
    #[should_panic]
    fn stopping_before_start_panics() {
        let mut detector = FakeDetector::default();
        detector.stop_bluetooth_hid_detection(false);
    }
}
