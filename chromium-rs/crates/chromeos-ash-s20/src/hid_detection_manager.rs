// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/hid_detection/hid_detection_manager`: manages the
//! detection of human interface devices.
//!
//! The C++ base class has the start, stop and notify logic and calls virtual
//! functions for the rest. Here the base state is a [`HidDetectionBase`] that
//! the implementation holds, and the logic is the default methods of
//! [`HidDetectionManager`].

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s6::bluetooth_hid_detector::BluetoothHidPairingState;

/// `HidDetectionManager::InputState`: the connection state of an input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputState {
    /// No device is connected.
    #[default]
    Searching,
    /// A device is connected via USB.
    ConnectedViaUsb,
    /// A device is being paired with via Bluetooth.
    PairingViaBluetooth,
    /// A device is connected via Bluetooth.
    PairedViaBluetooth,
    /// A device is connected, but is not known to be USB (Bluetooth vs USB vs
    /// serial).
    Connected,
}

/// `HidDetectionManager::InputMetadata`: info of an input on the device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputMetadata {
    pub state: InputState,
    /// The name of the HID currently being interfaced with. Empty if `state`
    /// is `Searching` (no HID is being interfaced with).
    pub detected_hid_name: String,
}

/// `HidDetectionManager::HidDetectionStatus`: the status of the inputs on the
/// device. Moving it copies the same fields as the C++ move operations.
#[derive(Clone, Debug, PartialEq)]
pub struct HidDetectionStatus {
    /// Pointer input info of the device.
    pub pointer_metadata: InputMetadata,
    /// Keyboard input info of the device.
    pub keyboard_metadata: InputMetadata,
    /// Indicates the device has a touchscreen connected.
    pub touchscreen_detected: bool,
    /// Set if the current pairing requires a code that should be displayed to
    /// the user to enter.
    pub pairing_state: Option<BluetoothHidPairingState>,
}

impl HidDetectionStatus {
    /// `HidDetectionStatus::HidDetectionStatus`.
    pub fn new(
        pointer_metadata: InputMetadata,
        keyboard_metadata: InputMetadata,
        touchscreen_detected: bool,
        pairing_state: Option<BluetoothHidPairingState>,
    ) -> Self {
        Self {
            pointer_metadata,
            keyboard_metadata,
            touchscreen_detected,
            pairing_state,
        }
    }
}

/// `HidDetectionManager::Delegate`: told whenever the status changes.
pub trait Delegate {
    /// `OnHidDetectionStatusChanged`: invoked whenever any HID detection status
    /// property changes.
    fn on_hid_detection_status_changed(&mut self, status: HidDetectionStatus);
}

/// The state of the base class. The delegate is not owned, as in C++, so it
/// is shared.
#[derive(Default)]
pub struct HidDetectionBase {
    /// `delegate_`. Set while detection is started.
    delegate: Option<Rc<RefCell<dyn Delegate>>>,
}

impl Drop for HidDetectionBase {
    /// `~HidDetectionManager`: detection must be stopped first.
    fn drop(&mut self) {
        debug_assert!(
            self.delegate.is_none(),
            "HID detection must be stopped before HidDetectionManager is destroyed"
        );
    }
}

/// `HidDetectionManager`. An implementation provides [`Self::base`] and the
/// `perform_*` and `compute_*` methods; the rest are default methods.
pub trait HidDetectionManager {
    /// The state of the base class, which the implementation holds.
    fn base(&self) -> &HidDetectionBase;

    /// The state of the base class, which the implementation holds.
    fn base_mut(&mut self) -> &mut HidDetectionBase;

    /// `GetIsHidDetectionRequired`: invokes `callback` with whether HID
    /// detection is required. If both a keyboard and a pointer are connected,
    /// it is not required.
    fn get_is_hid_detection_required(&mut self, callback: Box<dyn FnOnce(bool)>);

    /// `PerformStartHidDetection`: the implementation-specific start.
    fn perform_start_hid_detection(&mut self);

    /// `PerformStopHidDetection`: the implementation-specific stop.
    fn perform_stop_hid_detection(&mut self);

    /// `ComputeHidDetectionStatus`: the status that is sent to the delegate.
    fn compute_hid_detection_status(&self) -> HidDetectionStatus;

    /// `StartHidDetection`. Starts scanning for HIDs, and informs `delegate`
    /// each time the status changes. Only called once in the lifetime of the
    /// manager.
    fn start_hid_detection(&mut self, delegate: Rc<RefCell<dyn Delegate>>) {
        debug_assert!(self.base().delegate.is_none());
        self.base_mut().delegate = Some(delegate);
        self.perform_start_hid_detection();
    }

    /// `StopHidDetection`. Only called while HID detection is active.
    fn stop_hid_detection(&mut self) {
        debug_assert!(self.base().delegate.is_some());
        self.perform_stop_hid_detection();
        self.base_mut().delegate = None;
    }

    /// `NotifyHidDetectionStatusChanged`: called by implementations when the
    /// status changes. Without a delegate nothing is sent.
    fn notify_hid_detection_status_changed(&self) {
        let status = self.compute_hid_detection_status();
        if let Some(delegate) = &self.base().delegate {
            delegate
                .borrow_mut()
                .on_hid_detection_status_changed(status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A manager whose status is set by the test, and that counts the
    /// start and stop calls.
    struct FakeManager {
        base: HidDetectionBase,
        status: HidDetectionStatus,
        starts: usize,
        stops: usize,
    }

    impl HidDetectionManager for FakeManager {
        fn base(&self) -> &HidDetectionBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut HidDetectionBase {
            &mut self.base
        }
        fn get_is_hid_detection_required(&mut self, callback: Box<dyn FnOnce(bool)>) {
            callback(false);
        }
        fn perform_start_hid_detection(&mut self) {
            self.starts += 1;
        }
        fn perform_stop_hid_detection(&mut self) {
            self.stops += 1;
        }
        fn compute_hid_detection_status(&self) -> HidDetectionStatus {
            self.status.clone()
        }
    }

    #[derive(Default)]
    struct Recorder {
        statuses: Vec<HidDetectionStatus>,
    }

    impl Delegate for Recorder {
        fn on_hid_detection_status_changed(&mut self, status: HidDetectionStatus) {
            self.statuses.push(status);
        }
    }

    fn connected_status() -> HidDetectionStatus {
        HidDetectionStatus::new(
            InputMetadata {
                state: InputState::ConnectedViaUsb,
                detected_hid_name: "mouse".to_owned(),
            },
            InputMetadata::default(),
            true,
            None,
        )
    }

    fn manager(status: HidDetectionStatus) -> FakeManager {
        FakeManager {
            base: HidDetectionBase::default(),
            status,
            starts: 0,
            stops: 0,
        }
    }

    #[test]
    fn input_metadata_defaults_to_searching() {
        let metadata = InputMetadata::default();
        assert_eq!(InputState::Searching, metadata.state);
        assert!(metadata.detected_hid_name.is_empty());
    }

    #[test]
    fn status_new_keeps_fields() {
        let status = connected_status();
        assert_eq!("mouse", status.pointer_metadata.detected_hid_name);
        assert!(status.touchscreen_detected);
        assert_eq!(None, status.pairing_state);
    }

    #[test]
    fn start_notify_and_stop() {
        let mut fake = manager(connected_status());
        let recorder = Rc::new(RefCell::new(Recorder::default()));
        let delegate: Rc<RefCell<dyn Delegate>> = recorder.clone();
        fake.start_hid_detection(delegate);
        assert_eq!(1, fake.starts);

        fake.notify_hid_detection_status_changed();
        assert_eq!(vec![connected_status()], recorder.borrow().statuses);

        fake.stop_hid_detection();
        assert_eq!(1, fake.stops);
        assert!(fake.base.delegate.is_none());

        // After stop nothing is sent.
        fake.notify_hid_detection_status_changed();
        assert_eq!(1, recorder.borrow().statuses.len());
    }

    #[test]
    fn notify_without_delegate_sends_nothing() {
        let fake = manager(connected_status());
        fake.notify_hid_detection_status_changed();
    }
}
