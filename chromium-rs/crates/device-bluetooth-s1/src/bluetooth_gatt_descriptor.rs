// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_gatt_descriptor.h` and `.cc`.
//!
//! The C++ static functions `BluetoothGattDescriptor::...Uuid()` are free
//! functions here, with the same names in snake case.

use std::sync::LazyLock;

use crate::bluetooth_gatt_characteristic::Permissions;
use crate::bluetooth_gatt_service::ErrorCallback;
use crate::bluetooth_uuid::BluetoothUuid;

/// The six descriptor UUIDs, in the order of the C++ accessors.
static UUIDS: LazyLock<[BluetoothUuid; 6]> = LazyLock::new(|| {
    [
        BluetoothUuid::new("0x2900"),
        BluetoothUuid::new("0x2901"),
        BluetoothUuid::new("0x2902"),
        BluetoothUuid::new("0x2903"),
        BluetoothUuid::new("0x2904"),
        BluetoothUuid::new("0x2905"),
    ]
});

/// `BluetoothGattDescriptor::CharacteristicExtendedPropertiesUuid()`.
pub fn characteristic_extended_properties_uuid() -> &'static BluetoothUuid {
    &UUIDS[0]
}

/// `BluetoothGattDescriptor::CharacteristicUserDescriptionUuid()`.
pub fn characteristic_user_description_uuid() -> &'static BluetoothUuid {
    &UUIDS[1]
}

/// `BluetoothGattDescriptor::ClientCharacteristicConfigurationUuid()`.
pub fn client_characteristic_configuration_uuid() -> &'static BluetoothUuid {
    &UUIDS[2]
}

/// `BluetoothGattDescriptor::ServerCharacteristicConfigurationUuid()`.
pub fn server_characteristic_configuration_uuid() -> &'static BluetoothUuid {
    &UUIDS[3]
}

/// `BluetoothGattDescriptor::CharacteristicPresentationFormatUuid()`.
pub fn characteristic_presentation_format_uuid() -> &'static BluetoothUuid {
    &UUIDS[4]
}

/// `BluetoothGattDescriptor::CharacteristicAggregateFormatUuid()`.
pub fn characteristic_aggregate_format_uuid() -> &'static BluetoothUuid {
    &UUIDS[5]
}

/// `BluetoothGattDescriptor`: the interface of a GATT descriptor.
pub trait BluetoothGattDescriptor {
    /// `GetIdentifier()`.
    fn get_identifier(&self) -> String;
    /// `GetUUID()`.
    fn get_uuid(&self) -> BluetoothUuid;
    /// `GetPermissions()`.
    fn get_permissions(&self) -> Permissions;
}

/// `BluetoothGattDescriptor::ErrorCallback` is the same type as the service one.
pub type DescriptorErrorCallback = ErrorCallback;
