// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/public/mojom/gatt_service_mojom_traits.h` and
//! `.cc`: the `EnumTraits` between `BluetoothGattService::GattErrorCode` and
//! `bluetooth::mojom::GattServiceErrorCode`.

use chromium_mojom::device::bluetooth::public::mojom::gatt_service_error_code::GattServiceErrorCode;
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;

/// `EnumTraits::ToMojom`.
pub fn to_mojom(input: GattErrorCode) -> GattServiceErrorCode {
    match input {
        GattErrorCode::Unknown => GattServiceErrorCode::kUnknown,
        GattErrorCode::Failed => GattServiceErrorCode::kFailed,
        GattErrorCode::InProgress => GattServiceErrorCode::kInProgress,
        GattErrorCode::InvalidLength => GattServiceErrorCode::kInvalidLength,
        GattErrorCode::NotPermitted => GattServiceErrorCode::kNotPermitted,
        GattErrorCode::NotAuthorized => GattServiceErrorCode::kNotAuthorized,
        GattErrorCode::NotPaired => GattServiceErrorCode::kNotPaired,
        GattErrorCode::NotSupported => GattServiceErrorCode::kNotSupported,
    }
}

/// `EnumTraits::FromMojom`.
pub fn from_mojom(input: GattServiceErrorCode) -> GattErrorCode {
    match input {
        GattServiceErrorCode::kUnknown => GattErrorCode::Unknown,
        GattServiceErrorCode::kFailed => GattErrorCode::Failed,
        GattServiceErrorCode::kInProgress => GattErrorCode::InProgress,
        GattServiceErrorCode::kInvalidLength => GattErrorCode::InvalidLength,
        GattServiceErrorCode::kNotPermitted => GattErrorCode::NotPermitted,
        GattServiceErrorCode::kNotAuthorized => GattErrorCode::NotAuthorized,
        GattServiceErrorCode::kNotPaired => GattErrorCode::NotPaired,
        GattServiceErrorCode::kNotSupported => GattErrorCode::NotSupported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each error code converts to the Mojo code with the same name, and back.
    #[test]
    fn round_trips_every_error_code() {
        let codes = [
            GattErrorCode::Unknown,
            GattErrorCode::Failed,
            GattErrorCode::InProgress,
            GattErrorCode::InvalidLength,
            GattErrorCode::NotPermitted,
            GattErrorCode::NotAuthorized,
            GattErrorCode::NotPaired,
            GattErrorCode::NotSupported,
        ];
        for code in codes {
            assert_eq!(from_mojom(to_mojom(code)), code);
        }
        assert_eq!(
            to_mojom(GattErrorCode::Unknown),
            GattServiceErrorCode::kUnknown
        );
        assert_eq!(
            to_mojom(GattErrorCode::NotSupported),
            GattServiceErrorCode::kNotSupported
        );
    }
}
