// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_discovery_session_outcome.h`.

/// `UMABluetoothDiscoverySessionOutcome`. The values are the UMA values.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UmaBluetoothDiscoverySessionOutcome {
    Success = 0,
    /// The platform has more information that is not in these values, or is
    /// not wired through.
    Unknown = 1,
    NotImplemented = 2,
    AdapterNotPresent = 3,
    /// Returned if the adapter disappeared during a callback chain.
    AdapterRemoved = 4,
    NotActive = 5,
    RemoveWithPendingRequest = 6,
    ActiveSessionNotInAdapter = 7,
    Failed = 8,
    BluezDbusUnknownAdapter = 9,
    BluezDbusNoResponse = 10,
    BluezDbusInProgress = 11,
    BluezDbusNotReady = 12,
    BluezDbusFailedMaybeUnsupportedTransport = 13,
    BluezDbusUnsupportedDevice = 14,
    StopInProgress = 15,
}

/// `UMABluetoothDiscoverySessionOutcome::COUNT`.
pub const UMA_BLUETOOTH_DISCOVERY_SESSION_OUTCOME_COUNT: u8 = 16;
