// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/freezing/cannot_freeze_reason.cc`.

use components_url_pattern_index_s1::cannot_freeze_reason::CannotFreezeReason;

/// `CannotFreezeReasonToString`. The enum is matched completely by
/// `CannotFreezeReason::to_str`, which has the strings of the C++ switch.
pub fn cannot_freeze_reason_to_string(reason: CannotFreezeReason) -> &'static str {
    reason.to_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_of_reasons() {
        // Every case of the C++ switch, in the order of the switch.
        let cases = [
            (CannotFreezeReason::Visible, "visible"),
            (CannotFreezeReason::RecentlyVisible, "recently visible"),
            (CannotFreezeReason::Audible, "audible"),
            (CannotFreezeReason::RecentlyAudible, "recently audible"),
            (
                CannotFreezeReason::FreezingOriginTrialOptOut,
                "freezing origin trial opt-out",
            ),
            (CannotFreezeReason::HoldingWebLock, "holding Web Lock"),
            (
                CannotFreezeReason::HoldingIndexedDbLock,
                "holding IndexedDB lock",
            ),
            (
                CannotFreezeReason::HoldingBlockingIndexedDbLock,
                "holding blocking indexedDB lock",
            ),
            (
                CannotFreezeReason::ConnectedToUsbDevice,
                "connected to USB device",
            ),
            (
                CannotFreezeReason::ConnectedToBluetoothDevice,
                "connected to Bluetooth device",
            ),
            (
                CannotFreezeReason::ConnectedToHidDevice,
                "connected to HID device",
            ),
            (
                CannotFreezeReason::ConnectedToSerialPort,
                "connected to serial port",
            ),
            (CannotFreezeReason::CapturingVideo, "capturing video"),
            (CannotFreezeReason::CapturingAudio, "capturing audio"),
            (CannotFreezeReason::BeingMirrored, "being mirrored"),
            (CannotFreezeReason::CapturingWindow, "capturing window"),
            (CannotFreezeReason::CapturingDisplay, "capturing display"),
            (
                CannotFreezeReason::WebRtc,
                "has an active WebRTC connection",
            ),
            (CannotFreezeReason::Loading, "loading"),
            (
                CannotFreezeReason::NotificationPermission,
                "has notification permission",
            ),
            (CannotFreezeReason::OptedOut, "opted out"),
            (CannotFreezeReason::MostRecentlyUsed, "most recently used"),
            (CannotFreezeReason::WebUi, "WebUI"),
        ];
        for (reason, text) in cases {
            assert_eq!(cannot_freeze_reason_to_string(reason), text);
        }
    }
}
