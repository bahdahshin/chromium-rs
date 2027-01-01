// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/microphone_mute_key_metrics.h` and `.cc`: records
//! which peripherals toggle the system microphone mute state.

use chromium_base::metrics::Histograms;
use ui_events_s1::input_device::InputDevice;

/// The key code of the microphone mute key, KEY_MICMUTE of the Linux input
/// event codes.
pub const KEY_MICMUTE: u32 = 248;

/// The histogram that the devices are recorded in.
pub const MICROPHONE_MUTE_TOGGLE_DEVICES_HISTOGRAM_NAME: &str =
    "ChromeOS.Inputs.Peripherals.MicrophoneMuteToggleDevices";

/// `ui::MicrophoneMuteToggleDevices`. The values are those of the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MicrophoneMuteToggleDevices {
    SystemMicrophoneMuteJabra = 0,
    SystemMicrophoneMuteLogitech = 1,
    SystemMicrophoneMutePoly = 2,
    SystemMicrophoneMuteSony = 3,
    SystemMicrophoneMuteGoogle = 4,
    SystemMicrophoneMuteOtherHasKeyboard = 5,
    SystemMicrophoneMuteOtherNotKeyboard = 6,
    PhoneMuteJabra = 7,
    PhoneMuteLogitech = 8,
    PhoneMutePoly = 9,
    PhoneMuteSony = 10,
    PhoneMuteGoogle = 11,
    PhoneMuteOtherHasKeyboard = 12,
    PhoneMuteOtherNotKeyboard = 13,
    StartOrStopMicrophoneCaptureJabra = 14,
    StartOrStopMicrophoneCaptureLogitech = 15,
    StartOrStopMicrophoneCapturePoly = 16,
    StartOrStopMicrophoneCaptureSony = 17,
    StartOrStopMicrophoneCaptureGoogle = 18,
    StartOrStopMicrophoneCaptureOtherHasKeyboard = 19,
    StartOrStopMicrophoneCaptureOtherNotKeyboard = 20,
    OtherMicrophoneScanCodeJabra = 21,
    OtherMicrophoneScanCodeLogitech = 22,
    OtherMicrophoneScanCodePoly = 23,
    OtherMicrophoneScanCodeSony = 24,
    OtherMicrophoneScanCodeGoogle = 25,
    OtherMicrophoneScanCodeOtherHasKeyboard = 26,
    OtherMicrophoneScanCodeOtherNotKeyboard = 27,
}

impl MicrophoneMuteToggleDevices {
    /// `kMaxValue`.
    pub const MAX_VALUE: MicrophoneMuteToggleDevices =
        MicrophoneMuteToggleDevices::OtherMicrophoneScanCodeOtherNotKeyboard;
}

/// Telephony Device Page (0x0B) Phone Mute (0x2F), from the USB HID usage
/// tables.
const TELEPHONY_DEVICE_PHONE_MUTE: u32 = 0x0b002f;
/// Generic Desktop Page (0x01) System Microphone Mute (0xA9).
const GENERIC_DESKTOP_SYSTEM_MICROPHONE_MUTE: u32 = 0x0100a9;
/// Consumer Page (0x0C) Start or Stop Microphone capture (0xD5).
const CONSUMER_START_OR_STOP_MICROPHONE_CAPTURE: u32 = 0x0c00d5;

const JABRA_VENDOR_ID: u32 = 0x0b0e;
const LOGITECH_VENDOR_ID: u32 = 0x046d;
const POLY_VENDOR_ID: u32 = 0x047f;
const SONY_VENDOR_ID: u32 = 0x054c;
const GOOGLE_VENDOR_ID: u32 = 0x18d1;

/// The kind of the key that was pressed, which selects the first enum value
/// of a group of devices.
#[derive(Clone, Copy)]
enum Group {
    SystemMute,
    PhoneMute,
    StartOrStopCapture,
    OtherScanCode,
}

impl Group {
    fn first_value(self) -> i64 {
        let first = match self {
            Group::SystemMute => MicrophoneMuteToggleDevices::SystemMicrophoneMuteJabra,
            Group::PhoneMute => MicrophoneMuteToggleDevices::PhoneMuteJabra,
            Group::StartOrStopCapture => {
                MicrophoneMuteToggleDevices::StartOrStopMicrophoneCaptureJabra
            }
            Group::OtherScanCode => MicrophoneMuteToggleDevices::OtherMicrophoneScanCodeJabra,
        };
        first as i64
    }
}

/// `MicrophoneMuteKeyMetrics`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicrophoneMuteKeyMetrics {
    vendor_id: u32,
    has_keyboard: bool,
}

impl MicrophoneMuteKeyMetrics {
    pub fn new(input_device: &InputDevice, has_keyboard: bool) -> Self {
        Self {
            vendor_id: u32::from(input_device.vendor_id),
            has_keyboard,
        }
    }

    /// `RecordMicMuteKeyMetrics()`: records the device of a microphone mute key
    /// press. Other keys are not recorded.
    pub fn record_mic_mute_key_metrics(
        &self,
        histograms: &Histograms,
        key: u32,
        down: bool,
        last_scan_code: u32,
    ) {
        if key != KEY_MICMUTE || !down {
            return;
        }
        let group = match last_scan_code {
            TELEPHONY_DEVICE_PHONE_MUTE => Group::PhoneMute,
            GENERIC_DESKTOP_SYSTEM_MICROPHONE_MUTE => Group::SystemMute,
            CONSUMER_START_OR_STOP_MICROPHONE_CAPTURE => Group::StartOrStopCapture,
            _ => Group::OtherScanCode,
        };
        // The devices of one group are in the same order, so the offset of the
        // vendor is the same in each group.
        let offset = match self.vendor_id {
            JABRA_VENDOR_ID => 0,
            LOGITECH_VENDOR_ID => 1,
            POLY_VENDOR_ID => 2,
            SONY_VENDOR_ID => 3,
            GOOGLE_VENDOR_ID => 4,
            _ if self.has_keyboard => 5,
            _ => 6,
        };
        histograms.record(
            MICROPHONE_MUTE_TOGGLE_DEVICES_HISTOGRAM_NAME,
            group.first_value() + offset,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_events_s1::input_device::InputDeviceType;

    fn device_with_vendor(vendor: u16) -> InputDevice {
        let mut device = InputDevice::new(1, InputDeviceType::INPUT_DEVICE_USB, "mic");
        device.vendor_id = vendor;
        device
    }

    #[test]
    fn records_the_vendor_in_each_group() {
        let histograms = Histograms::default();
        let name = MICROPHONE_MUTE_TOGGLE_DEVICES_HISTOGRAM_NAME;
        let jabra = MicrophoneMuteKeyMetrics::new(&device_with_vendor(0x0b0e), true);
        jabra.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x0100a9);
        jabra.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x0b002f);
        jabra.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x0c00d5);
        jabra.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x1234);
        assert_eq!(histograms.samples(name), vec![0, 7, 14, 21]);
    }

    #[test]
    fn unknown_vendor_depends_on_the_keyboard() {
        let histograms = Histograms::default();
        let with_keyboard = MicrophoneMuteKeyMetrics::new(&device_with_vendor(0x1111), true);
        let without = MicrophoneMuteKeyMetrics::new(&device_with_vendor(0x1111), false);
        with_keyboard.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x0100a9);
        without.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, true, 0x0100a9);
        assert_eq!(
            histograms.samples(MICROPHONE_MUTE_TOGGLE_DEVICES_HISTOGRAM_NAME),
            vec![
                MicrophoneMuteToggleDevices::SystemMicrophoneMuteOtherHasKeyboard as i64,
                MicrophoneMuteToggleDevices::SystemMicrophoneMuteOtherNotKeyboard as i64,
            ]
        );
    }

    #[test]
    fn other_keys_and_releases_are_not_recorded() {
        let histograms = Histograms::default();
        let metrics = MicrophoneMuteKeyMetrics::new(&device_with_vendor(0x0b0e), true);
        metrics.record_mic_mute_key_metrics(&histograms, KEY_MICMUTE, false, 0x0100a9);
        metrics.record_mic_mute_key_metrics(&histograms, 30, true, 0x0100a9);
        assert_eq!(
            histograms.total(MICROPHONE_MUTE_TOGGLE_DEVICES_HISTOGRAM_NAME),
            0
        );
        assert_eq!(MicrophoneMuteToggleDevices::MAX_VALUE as i64, 27);
    }
}
