// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/public/freezing/cannot_freeze_reason.h
// and of CannotFreezeReasonToString from cannot_freeze_reason.cc.

/// Reasons not to freeze a browsing instance. The C++ enum values are `kVisible`
/// and so on, and the lowest and highest are `kMin` and `kMax` for EnumSet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CannotFreezeReason {
    Visible = 0,
    RecentlyVisible,
    Audible,
    RecentlyAudible,
    FreezingOriginTrialOptOut,
    HoldingWebLock,
    HoldingIndexedDbLock,
    HoldingBlockingIndexedDbLock,
    ConnectedToUsbDevice,
    ConnectedToBluetoothDevice,
    ConnectedToHidDevice,
    ConnectedToSerialPort,
    CapturingVideo,
    CapturingAudio,
    BeingMirrored,
    CapturingWindow,
    CapturingDisplay,
    WebRtc,
    Loading,
    NotificationPermission,
    OptedOut,
    MostRecentlyUsed,
    WebUi,
}

impl CannotFreezeReason {
    /// The lowest reason, `kMin` in C++.
    pub const MIN: Self = Self::Visible;
    /// The highest reason, `kMax` in C++.
    pub const MAX: Self = Self::WebUi;

    /// Returns the human-readable text of the reason, as
    /// `CannotFreezeReasonToString` does.
    pub fn to_str(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::RecentlyVisible => "recently visible",
            Self::Audible => "audible",
            Self::RecentlyAudible => "recently audible",
            Self::FreezingOriginTrialOptOut => "freezing origin trial opt-out",
            Self::HoldingWebLock => "holding Web Lock",
            Self::HoldingIndexedDbLock => "holding IndexedDB lock",
            Self::HoldingBlockingIndexedDbLock => "holding blocking indexedDB lock",
            Self::ConnectedToUsbDevice => "connected to USB device",
            Self::ConnectedToBluetoothDevice => "connected to Bluetooth device",
            Self::ConnectedToHidDevice => "connected to HID device",
            Self::ConnectedToSerialPort => "connected to serial port",
            Self::CapturingVideo => "capturing video",
            Self::CapturingAudio => "capturing audio",
            Self::BeingMirrored => "being mirrored",
            Self::CapturingWindow => "capturing window",
            Self::CapturingDisplay => "capturing display",
            Self::WebRtc => "has an active WebRTC connection",
            Self::Loading => "loading",
            Self::NotificationPermission => "has notification permission",
            Self::OptedOut => "opted out",
            Self::MostRecentlyUsed => "most recently used",
            Self::WebUi => "WebUI",
        }
    }
}

/// A set of `CannotFreezeReason`, as `base::EnumSet` does in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CannotFreezeReasonSet {
    bits: u32,
}

impl CannotFreezeReasonSet {
    /// Creates an empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `reason` to the set.
    pub fn put(&mut self, reason: CannotFreezeReason) {
        self.bits |= 1 << (reason as u32);
    }

    /// Removes `reason` from the set.
    pub fn remove(&mut self, reason: CannotFreezeReason) {
        self.bits &= !(1 << (reason as u32));
    }

    /// Returns whether `reason` is in the set.
    pub fn has(&self, reason: CannotFreezeReason) -> bool {
        self.bits & (1 << (reason as u32)) != 0
    }

    /// Returns whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_match_the_cpp_text() {
        assert_eq!(CannotFreezeReason::Visible.to_str(), "visible");
        assert_eq!(
            CannotFreezeReason::WebRtc.to_str(),
            "has an active WebRTC connection"
        );
        assert_eq!(CannotFreezeReason::WebUi.to_str(), "WebUI");
        assert_eq!(
            CannotFreezeReason::HoldingIndexedDbLock.to_str(),
            "holding IndexedDB lock"
        );
    }

    #[test]
    fn bounds_and_set() {
        assert_eq!(CannotFreezeReason::MIN, CannotFreezeReason::Visible);
        assert_eq!(CannotFreezeReason::MAX, CannotFreezeReason::WebUi);
        let mut set = CannotFreezeReasonSet::new();
        assert!(set.is_empty());
        set.put(CannotFreezeReason::Audible);
        assert!(set.has(CannotFreezeReason::Audible));
        assert!(!set.has(CannotFreezeReason::Visible));
        set.remove(CannotFreezeReason::Audible);
        assert!(set.is_empty());
    }
}
