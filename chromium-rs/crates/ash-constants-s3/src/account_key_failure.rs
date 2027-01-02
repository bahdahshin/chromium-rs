// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/common/account_key_failure.h`, with the text of
//! `operator<<` from `account_key_failure.cc` as `Display`.

use std::fmt;

/// `quick_pair::AccountKeyFailure`: why an Account Key write failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AccountKeyFailure {
    AccountKeyCharacteristicDiscovery = 0,
    DeprecatedAccountKeyCharacteristicWrite = 1,
    AccountKeyCharacteristicWriteTimeout = 2,
    GattErrorUnknown = 3,
    GattErrorFailed = 4,
    GattInProgress = 5,
    GattErrorInvalidLength = 6,
    GattErrorNotPermitted = 7,
    GattErrorNotAuthorized = 8,
    GattErrorNotPaired = 9,
    GattErrorNotSupported = 10,
}

impl AccountKeyFailure {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GattErrorNotSupported;
}

impl fmt::Display for AccountKeyFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::AccountKeyCharacteristicDiscovery => {
                "[Failed to find the Account Key GATT characteristic]"
            }
            Self::DeprecatedAccountKeyCharacteristicWrite => {
                "[Failed to write to the Account Key GATT characteristic]"
            }
            Self::AccountKeyCharacteristicWriteTimeout => {
                "[Timed out attempting to write to the Account Key GATT characteristic]"
            }
            Self::GattErrorUnknown => "[GATT_ERROR_UNKNOWN]",
            Self::GattErrorFailed => "[GATT_ERROR_FAILED]",
            Self::GattInProgress => "[GATT_ERROR_IN_PROGRESS]",
            Self::GattErrorInvalidLength => "[GATT_ERROR_INVALID_LENGTH]",
            Self::GattErrorNotPermitted => "[GATT_ERROR_NOT_PERMITTED]",
            Self::GattErrorNotAuthorized => "[GATT_ERROR_NOT_AUTHORIZED]",
            Self::GattErrorNotPaired => "[GATT_ERROR_NOT_PAIRED]",
            Self::GattErrorNotSupported => "[GATT_ERROR_NOT_SUPPORTED]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_text_match_the_cpp() {
        assert_eq!(
            AccountKeyFailure::AccountKeyCharacteristicDiscovery as i32,
            0
        );
        assert_eq!(AccountKeyFailure::MAX_VALUE as i32, 10);
        assert_eq!(
            AccountKeyFailure::GattInProgress.to_string(),
            "[GATT_ERROR_IN_PROGRESS]"
        );
        assert_eq!(
            AccountKeyFailure::AccountKeyCharacteristicWriteTimeout.to_string(),
            "[Timed out attempting to write to the Account Key GATT characteristic]"
        );
    }
}
