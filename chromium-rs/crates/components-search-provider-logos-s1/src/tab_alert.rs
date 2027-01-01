// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/tabs/public/tab_alert.h`: the alert states of a tab. Any number
//! of them, or none, may apply at once.

/// `tabs::TabAlert`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TabAlert {
    /// No alert.
    None = -1,
    /// Audio/Video [both] being recorded, consumed by tab.
    MediaRecording = 0,
    /// Tab contents being captured.
    TabCapturing = 1,
    /// Audible audio is playing from the tab.
    AudioPlaying = 2,
    /// Tab audio is being muted.
    AudioMuting = 3,
    /// Tab is connected to a BT Device.
    BluetoothConnected = 4,
    /// Tab is actively scanning for BT devices.
    BluetoothScanActive = 5,
    /// Tab is connected to a USB device.
    UsbConnected = 6,
    /// Tab is connected to a HID device.
    HidConnected = 7,
    /// Tab is connected to a serial device.
    SerialConnected = 8,
    /// Tab contains a video in Picture-in-Picture mode.
    PipPlaying = 9,
    /// Desktop contents being recorded, consumed by tab.
    DesktopCapturing = 10,
    /// VR content is being presented in a headset.
    VrPresentingInHeadset = 11,
    /// Audio [only] being recorded, consumed by tab.
    AudioRecording = 12,
    /// Video [only] being recorded, consumed by tab.
    VideoRecording = 13,
    /// Glic is accessing the tab's contents.
    GlicAccessing = 14,
    /// The tab's contents are shared with glic.
    GlicSharing = 15,
    /// The tab's contents are shared with AI Mode.
    AiModeSharing = 16,
    /// Actor is accessing the tab's contents.
    ActorAccessing = 17,
    /// Actor is waiting on user to respond.
    ActorWaitingOnUser = 18,
    /// Agent is reading/working on the tab.
    AgentWorking = 19,
    /// Agent needs human input or is paused by user.
    AgentNeedsAttention = 20,
    /// Agent finished working on the tab.
    AgentDone = 21,
}

impl TabAlert {
    /// `kMinValue`, which is `kNone`.
    pub const MIN_VALUE: TabAlert = TabAlert::None;
    /// `kMaxValue`, which is `kAgentDone`.
    pub const MAX_VALUE: TabAlert = TabAlert::AgentDone;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_bounds() {
        assert_eq!(TabAlert::None as i32, -1);
        assert_eq!(TabAlert::MediaRecording as i32, 0);
        assert_eq!(TabAlert::AudioPlaying as i32, 2);
        assert_eq!(TabAlert::AgentDone as i32, 21);
        assert_eq!(TabAlert::MIN_VALUE, TabAlert::None);
        assert_eq!(TabAlert::MAX_VALUE, TabAlert::AgentDone);
        assert!(TabAlert::MIN_VALUE < TabAlert::MAX_VALUE);
    }
}
