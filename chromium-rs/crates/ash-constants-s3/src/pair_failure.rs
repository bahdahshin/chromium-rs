// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/common/pair_failure.h`, with the text of `operator<<` from
//! `pair_failure.cc` as `Display`.

use std::fmt;

/// `quick_pair::PairFailure`: why a pairing step failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PairFailure {
    CreateGattConnection = 0,
    GattServiceDiscovery = 1,
    GattServiceDiscoveryTimeout = 2,
    DataEncryptorRetrieval = 3,
    KeyBasedPairingCharacteristicDiscovery = 4,
    PasskeyCharacteristicDiscovery = 5,
    AccountKeyCharacteristicDiscovery = 6,
    KeyBasedPairingCharacteristicNotifySession = 7,
    PasskeyCharacteristicNotifySession = 8,
    KeyBasedPairingCharacteristicNotifySessionTimeout = 9,
    PasskeyCharacteristicNotifySessionTimeout = 10,
    KeyBasedPairingCharacteristicWrite = 11,
    PasskeyPairingCharacteristicWrite = 12,
    KeyBasedPairingResponseTimeout = 13,
    PasskeyResponseTimeout = 14,
    KeybasedPairingResponseDecryptFailure = 15,
    IncorrectKeyBasedPairingResponseType = 16,
    PasskeyDecryptFailure = 17,
    IncorrectPasskeyResponseType = 18,
    PasskeyMismatch = 19,
    PairingDeviceLost = 20,
    PairingConnect = 21,
    AddressConnect = 22,
    BleDeviceLostMidPair = 23,
    CreateBondTimeout = 24,
    PairingDeviceLostBetweenGattConnectionAttempts = 25,
    ConfirmPasskeyTimeout = 26,
    FailureToDisconnectGattBetweenRetries = 27,
    BluetoothDeviceFailureCreatingGattConnection = 28,
    DisconnectResponseTimeout = 29,
    FailedToConnectAfterPairing = 30,
    AdditionalDataCharacteristicWrite = 31,
    AdditionalDataCharacteristicDiscovery = 32,
    AdditionalDataCharacteristicWriteTimeout = 33,
}

impl PairFailure {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AdditionalDataCharacteristicWriteTimeout;
}

impl fmt::Display for PairFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::CreateGattConnection => "[Failed to create a GATT connection to the device]",
            Self::GattServiceDiscovery => "[Failed to find the expected GATT service]",
            Self::GattServiceDiscoveryTimeout => "[Timed out while starting discovery of GATT service]",
            Self::DataEncryptorRetrieval => "[Failed to retrieve the data encryptor]",
            Self::KeyBasedPairingCharacteristicDiscovery => "[Failed to find the Key-based pairing GATT characteristic]",
            Self::PasskeyCharacteristicDiscovery => "[Failed to find the Passkey GATT characteristic]",
            Self::AccountKeyCharacteristicDiscovery => "[Failed to find the Account Key GATT characteristic]",
            Self::KeyBasedPairingCharacteristicNotifySession => "[Failed to start a notify session on the Key-based pairing GATT characteristic]",
            Self::PasskeyCharacteristicNotifySession => "[Failed to start a notify session on the Passkey GATT characteristic]",
            Self::KeyBasedPairingCharacteristicNotifySessionTimeout => "[Timed out while starting a notify session on the Key-based pairing GATT characteristic]",
            Self::PasskeyCharacteristicNotifySessionTimeout => "[Timed out while starting a notify session on the Passkey GATT characteristic]",
            Self::KeyBasedPairingCharacteristicWrite => "[Failed to write to the Key-based pairing GATT characteristic]",
            Self::PasskeyPairingCharacteristicWrite => "[Failed to write to the Passkey GATT characteristic]",
            Self::KeyBasedPairingResponseTimeout => "[Timed out while waiting for the Key-based Pairing response]",
            Self::PasskeyResponseTimeout => "[Timed out while waiting for the Passkey response]",
            Self::KeybasedPairingResponseDecryptFailure => "[Failed to decrypt Key-based Pairing response]",
            Self::IncorrectKeyBasedPairingResponseType => "[Incorrect Key-based response message type]",
            Self::PasskeyDecryptFailure => "[Failed to decrypt Passkey response]",
            Self::IncorrectPasskeyResponseType => "[Incorrect Passkey response message type]",
            Self::PasskeyMismatch => "[Passkeys did not match]",
            Self::PairingDeviceLost => "[Potential pairing device lost during Passkey exchange]",
            Self::PairingConnect => "[Failed to bond to discovered device]",
            Self::AddressConnect => "[Failed to bond to device via public address]",
            Self::BleDeviceLostMidPair => "[[BLE device instance lost mid pair with classic device instance]]",
            Self::CreateBondTimeout => "[Timed out while attempting to create bond with device]",
            Self::PairingDeviceLostBetweenGattConnectionAttempts => "[Potential pairing device lost between GATT connection attempts]",
            Self::ConfirmPasskeyTimeout => "[Timed out while waiting for confirm passkey event from Bluetooth adapter]",
            Self::FailureToDisconnectGattBetweenRetries => "[Failed to disconnect from GATT before retrying a failed GATT connection]",
            Self::BluetoothDeviceFailureCreatingGattConnection => "[Bluetooth platform layer has failed to create a GATT connection. This is not a complete failure, and Fast Pair may retry.]",
            Self::DisconnectResponseTimeout => "[Timed out while waiting for a response after attempt to disconnect]",
            Self::FailedToConnectAfterPairing => "[Failed to connect to discovered device after pairing when the device is known to the adapter.]",
            Self::AdditionalDataCharacteristicWrite => "[Failed to write to Additional Data GATT characteristic.]",
            Self::AdditionalDataCharacteristicDiscovery => "[Failed to find the Additional Data characteristic.]",
            Self::AdditionalDataCharacteristicWriteTimeout => "[Timed out while writing to Additional Data characteristic.]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_max_value_match_the_cpp() {
        assert_eq!(PairFailure::CreateGattConnection as i32, 0);
        assert_eq!(
            PairFailure::KeybasedPairingResponseDecryptFailure as i32,
            15
        );
        assert_eq!(PairFailure::MAX_VALUE as i32, 33);
    }

    #[test]
    fn text_is_the_cpp_text() {
        assert_eq!(
            PairFailure::PasskeyMismatch.to_string(),
            "[Passkeys did not match]"
        );
        assert_eq!(
            PairFailure::FailedToConnectAfterPairing.to_string(),
            "[Failed to connect to discovered device after pairing when the device is known to the adapter.]"
        );
    }
}
