// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_initiator_failure_type.{h,cc}`.

use std::fmt;

/// Why a BLE connection attempt that this device started failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BleInitiatorFailureType {
    /// A connection was formed, but there was an error authenticating it.
    AuthenticationError,
    /// A scan result was picked up for the remote device, but there was an
    /// error forming the connection.
    GattConnectionError,
    /// A higher-priority message needed to be sent, so this attempt was
    /// stopped temporarily.
    InterruptedByHigherPriorityConnectionAttempt,
    /// No scan result was ever discovered for the remote device.
    TimeoutContactingRemoteDevice,
    /// An advertisement could not be generated.
    CouldNotGenerateAdvertisement,
}

impl BleInitiatorFailureType {
    /// The text that `operator<<` writes for this value.
    pub fn as_log_str(self) -> &'static str {
        match self {
            Self::AuthenticationError => "[authentication error]",
            Self::GattConnectionError => "[GATT connection error]",
            Self::InterruptedByHigherPriorityConnectionAttempt => {
                "[interrupted by higher priority attempt]"
            }
            Self::TimeoutContactingRemoteDevice => "[timeout contacting remote device]",
            Self::CouldNotGenerateAdvertisement => "[could not generate advertisement]",
        }
    }
}

/// `operator<<` for `BleInitiatorFailureType`.
impl fmt::Display for BleInitiatorFailureType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_log_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_strings() {
        assert_eq!(
            "[authentication error]",
            BleInitiatorFailureType::AuthenticationError.to_string()
        );
        assert_eq!(
            "[GATT connection error]",
            BleInitiatorFailureType::GattConnectionError.to_string()
        );
        assert_eq!(
            "[interrupted by higher priority attempt]",
            BleInitiatorFailureType::InterruptedByHigherPriorityConnectionAttempt.to_string()
        );
        assert_eq!(
            "[timeout contacting remote device]",
            BleInitiatorFailureType::TimeoutContactingRemoteDevice.to_string()
        );
        assert_eq!(
            "[could not generate advertisement]",
            BleInitiatorFailureType::CouldNotGenerateAdvertisement.to_string()
        );
    }
}
