// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/hid_detection/hid_detection_utils.h` and
//! `.cc`.
//!
//! The `UmaHistogram*` calls go to the histograms of the current thread (see
//! `chromeos_ash_s8::uma`). `UmaHistogramCustomTimes` records the duration in
//! milliseconds; its buckets are not reproduced.

use chromeos_ash_s8::uma::{histograms, uma_histogram_boolean, uma_histogram_enumeration};
use chromium_base::time::TimeDelta;
use chromium_mojom::services::device::public::mojom::input_service::{
    InputDeviceInfo, InputDeviceType,
};
use components_lens_s1::device_event_log::{LogLevel, LogType};
use components_lens_s1::device_log;

/// `HidType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidType {
    Touchscreen = 0,
    UsbKeyboard = 1,
    UsbPointer = 2,
    SerialKeyboard = 3,
    SerialPointer = 4,
    BluetoothKeyboard = 5,
    BluetoothPointer = 6,
    UnknownKeyboard = 7,
    UnknownPointer = 8,
}

impl HidType {
    /// `kMaxValue`.
    pub const MAX_VALUE: HidType = HidType::UnknownPointer;
}

/// `HidsMissing`: which kinds of HID were missing when the screen started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidsMissing {
    None = 0,
    Pointer = 1,
    Keyboard = 2,
    PointerAndKeyboard = 3,
}

impl HidsMissing {
    /// `kMaxValue`.
    pub const MAX_VALUE: HidsMissing = HidsMissing::PointerAndKeyboard;
}

/// `HidDetectionBluetoothPairingResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidDetectionBluetoothPairingResult {
    /// Attempted but did not pair via Bluetooth.
    NotPaired = 0,
    /// Paired via Bluetooth.
    Paired = 1,
}

impl HidDetectionBluetoothPairingResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: HidDetectionBluetoothPairingResult =
        HidDetectionBluetoothPairingResult::Paired;
}

/// `IsDevicePointer`.
pub fn is_device_pointer(device: &InputDeviceInfo) -> bool {
    device.is_mouse || device.is_touchpad
}

/// `IsDeviceTouchscreen`.
pub fn is_device_touchscreen(device: &InputDeviceInfo) -> bool {
    device.is_touchscreen || device.is_tablet
}

/// `GetHidType` of the anonymous namespace. Returns None for a device that is
/// not relevant, such as an accelerometer or a joystick.
fn get_hid_type(device: &InputDeviceInfo) -> Option<HidType> {
    if device.is_touchscreen || device.is_tablet {
        return Some(HidType::Touchscreen);
    }
    if is_device_pointer(device) {
        return match device.r#type {
            InputDeviceType::TYPE_BLUETOOTH => Some(HidType::BluetoothPointer),
            InputDeviceType::TYPE_USB => Some(HidType::UsbPointer),
            InputDeviceType::TYPE_SERIO => Some(HidType::SerialPointer),
            InputDeviceType::TYPE_UNKNOWN => Some(HidType::UnknownPointer),
        };
    }
    if device.is_keyboard {
        return match device.r#type {
            InputDeviceType::TYPE_BLUETOOTH => Some(HidType::BluetoothKeyboard),
            InputDeviceType::TYPE_USB => Some(HidType::UsbKeyboard),
            InputDeviceType::TYPE_SERIO => Some(HidType::SerialKeyboard),
            InputDeviceType::TYPE_UNKNOWN => Some(HidType::UnknownKeyboard),
        };
    }
    None
}

/// `RecordHidConnected`.
pub fn record_hid_connected(device: &InputDeviceInfo) {
    match get_hid_type(device) {
        Some(hid_type) => {
            uma_histogram_enumeration("OOBE.HidDetectionScreen.HidConnected", hid_type as i64);
        }
        None => {
            device_log!(
                LogType::Hid,
                LogLevel::Debug,
                "HidConnected not logged for device {} because it doesn't have a relevant device type.",
                device.id
            );
        }
    }
}

/// `RecordHidDisconnected`.
pub fn record_hid_disconnected(device: &InputDeviceInfo) {
    match get_hid_type(device) {
        Some(hid_type) => {
            uma_histogram_enumeration("OOBE.HidDetectionScreen.HidDisconnected", hid_type as i64);
        }
        None => {
            device_log!(
                LogType::Hid,
                LogLevel::Debug,
                "HidDisconnected not logged for device {} because it doesn't have a relevant device type.",
                device.id
            );
        }
    }
}

/// `RecordBluetoothPairingAttempts`: `UmaHistogramCounts100`.
pub fn record_bluetooth_pairing_attempts(attempts: usize) {
    histograms().record(
        "OOBE.HidDetectionScreen.BluetoothPairingAttempts",
        attempts as i64,
    );
}

/// `RecordBluetoothPairingResult`. The duration goes to a `.Success` or a
/// `.Failure` histogram, and the result to `.Result`.
pub fn record_bluetooth_pairing_result(success: bool, pairing_duration: TimeDelta) {
    let name = if success {
        "OOBE.HidDetectionScreen.BluetoothPairing.Duration.Success"
    } else {
        "OOBE.HidDetectionScreen.BluetoothPairing.Duration.Failure"
    };
    histograms().record(name, pairing_duration.in_millis());
    // Also record the pairing result metric.
    let result = if success {
        HidDetectionBluetoothPairingResult::Paired
    } else {
        HidDetectionBluetoothPairingResult::NotPaired
    };
    uma_histogram_enumeration(
        "OOBE.HidDetectionScreen.BluetoothPairing.Result",
        result as i64,
    );
}

/// `RecordPairingTimeoutExceeded`: `UmaHistogramBoolean(..., true)`.
pub fn record_pairing_timeout_exceeded() {
    uma_histogram_boolean(
        "OOBE.HidDetectionScreen.BluetoothPairing.TimeoutExceeded",
        true,
    );
}

/// `RecordInitialHidsMissing`.
pub fn record_initial_hids_missing(hids_missing: HidsMissing) {
    uma_histogram_enumeration(
        "OOBE.HidDetectionScreen.InitialHidsMissing",
        hids_missing as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(kind: impl FnOnce(&mut InputDeviceInfo)) -> InputDeviceInfo {
        let mut info = InputDeviceInfo::default();
        kind(&mut info);
        info
    }

    #[test]
    fn hid_type_mapping_follows_the_device_kind_and_bus() {
        let usb_mouse = device(|d| {
            d.is_mouse = true;
            d.r#type = InputDeviceType::TYPE_USB;
        });
        assert_eq!(get_hid_type(&usb_mouse), Some(HidType::UsbPointer));
        let bt_keyboard = device(|d| {
            d.is_keyboard = true;
            d.r#type = InputDeviceType::TYPE_BLUETOOTH;
        });
        assert_eq!(get_hid_type(&bt_keyboard), Some(HidType::BluetoothKeyboard));
        let tablet = device(|d| {
            d.is_tablet = true;
            d.r#type = InputDeviceType::TYPE_SERIO;
        });
        assert_eq!(get_hid_type(&tablet), Some(HidType::Touchscreen));
        let joystick = device(|d| d.is_joystick = true);
        assert_eq!(get_hid_type(&joystick), None);
    }

    #[test]
    fn pointer_and_touchscreen_predicates() {
        let touchpad = device(|d| d.is_touchpad = true);
        assert!(is_device_pointer(&touchpad));
        assert!(!is_device_touchscreen(&touchpad));
        let touch = device(|d| d.is_touchscreen = true);
        assert!(is_device_touchscreen(&touch));
        assert!(!is_device_pointer(&touch));
    }

    #[test]
    fn enum_values_match_the_histogram_values() {
        assert_eq!(HidType::UnknownPointer as i64, 8);
        assert_eq!(HidsMissing::PointerAndKeyboard as i64, 3);
        assert_eq!(HidDetectionBluetoothPairingResult::Paired as i64, 1);
        assert_eq!(HidType::MAX_VALUE as i64, 8);
    }

    #[test]
    fn pairing_result_records_duration_and_result() {
        record_bluetooth_pairing_result(true, TimeDelta::from_millis(250));
        let h = histograms();
        assert_eq!(
            h.count(
                "OOBE.HidDetectionScreen.BluetoothPairing.Duration.Success",
                250
            ),
            1
        );
        assert_eq!(
            h.count("OOBE.HidDetectionScreen.BluetoothPairing.Result", 1),
            1
        );
    }
}
