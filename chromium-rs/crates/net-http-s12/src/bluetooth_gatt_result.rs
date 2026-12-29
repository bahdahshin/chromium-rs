// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/public/mojom/gatt_result_type_converter.h`: the
//! conversion from `device::BluetoothGattService::GattErrorCode` to
//! `bluetooth.mojom.GattResult`.
//!
//! The C++ class is a `mojo::TypeConverter` specialization. Both types are
//! defined in other crates, so the conversion is a function.

use chromium_mojom::device::bluetooth::public::mojom::device::GattResult;
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;

/// `TypeConverter<GattResult, GattErrorCode>::Convert`. Every error code has a
/// result of the same meaning. The Mojo enum has more values, which the
/// conversion never returns.
pub fn gatt_result_from_error_code(input: &GattErrorCode) -> GattResult {
    match input {
        GattErrorCode::Unknown => GattResult::UNKNOWN,
        GattErrorCode::Failed => GattResult::FAILED,
        GattErrorCode::InProgress => GattResult::IN_PROGRESS,
        GattErrorCode::InvalidLength => GattResult::INVALID_LENGTH,
        GattErrorCode::NotPermitted => GattResult::NOT_PERMITTED,
        GattErrorCode::NotAuthorized => GattResult::NOT_AUTHORIZED,
        GattErrorCode::NotPaired => GattResult::NOT_PAIRED,
        GattErrorCode::NotSupported => GattResult::NOT_SUPPORTED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_code_maps_to_its_result() {
        let pairs = [
            (GattErrorCode::Unknown, GattResult::UNKNOWN),
            (GattErrorCode::Failed, GattResult::FAILED),
            (GattErrorCode::InProgress, GattResult::IN_PROGRESS),
            (GattErrorCode::InvalidLength, GattResult::INVALID_LENGTH),
            (GattErrorCode::NotPermitted, GattResult::NOT_PERMITTED),
            (GattErrorCode::NotAuthorized, GattResult::NOT_AUTHORIZED),
            (GattErrorCode::NotPaired, GattResult::NOT_PAIRED),
            (GattErrorCode::NotSupported, GattResult::NOT_SUPPORTED),
        ];
        for (input, expected) in pairs {
            assert_eq!(gatt_result_from_error_code(&input), expected);
        }
    }
}
