// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/metrics.h` and `.cc`.

use crate::uma::{uma_histogram_enumeration, uma_histogram_sparse};

/// The RSSI value that means "no reading is available".
pub const UNKNOWN_PROXIMITY_VALUE: i32 = 127;

/// The states of the remote device's security settings. The numbers are recorded in
/// a histogram, so entries are only ever added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteSecuritySettingsState {
    Unknown = 0,
    ScreenLockDisabledTrustAgentUnsupported = 1,
    ScreenLockDisabledTrustAgentDisabled = 2,
    ScreenLockDisabledTrustAgentEnabled = 3,
    ScreenLockEnabledTrustAgentUnsupported = 4,
    ScreenLockEnabledTrustAgentDisabled = 5,
    ScreenLockEnabledTrustAgentEnabled = 6,
}

impl RemoteSecuritySettingsState {
    /// `RemoteSecuritySettingsState::COUNT`, the number of states.
    pub const COUNT: i32 = 7;
}

/// Records the rolling RSSI reading after a successful authentication attempt.
/// `rolling_rssi` is [`UNKNOWN_PROXIMITY_VALUE`] when no reading is available.
/// Other values are clamped to -100..=50.
pub fn record_auth_proximity_rolling_rssi(rolling_rssi: i32) {
    let sample = if rolling_rssi != UNKNOWN_PROXIMITY_VALUE {
        rolling_rssi.clamp(-100, 50)
    } else {
        rolling_rssi
    };
    uma_histogram_sparse("EasyUnlock.AuthProximity.RollingRssi", sample);
}

/// Records the screen lock and trust agent settings of the remote device, from a
/// status update.
pub fn record_remote_security_settings_state(state: RemoteSecuritySettingsState) {
    debug_assert!((state as i32) < RemoteSecuritySettingsState::COUNT);
    uma_histogram_enumeration("EasyUnlock.RemoteLockScreenState", state as i64);
}
