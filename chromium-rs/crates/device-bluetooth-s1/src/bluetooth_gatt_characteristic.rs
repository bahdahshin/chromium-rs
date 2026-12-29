// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_gatt_characteristic.h` and `.cc`.

use crate::bluetooth_gatt_service::GattErrorCode;
use crate::bluetooth_uuid::BluetoothUuid;

/// `BluetoothGattCharacteristic::Property`: bits of `Properties`.
pub const PROPERTY_NONE: Properties = 0;
pub const PROPERTY_BROADCAST: Properties = 1 << 0;
pub const PROPERTY_READ: Properties = 1 << 1;
pub const PROPERTY_WRITE_WITHOUT_RESPONSE: Properties = 1 << 2;
pub const PROPERTY_WRITE: Properties = 1 << 3;
pub const PROPERTY_NOTIFY: Properties = 1 << 4;
pub const PROPERTY_INDICATE: Properties = 1 << 5;
pub const PROPERTY_AUTHENTICATED_SIGNED_WRITES: Properties = 1 << 6;
pub const PROPERTY_EXTENDED_PROPERTIES: Properties = 1 << 7;
pub const PROPERTY_RELIABLE_WRITE: Properties = 1 << 8;
pub const PROPERTY_WRITABLE_AUXILIARIES: Properties = 1 << 9;
pub const PROPERTY_READ_ENCRYPTED: Properties = 1 << 10;
pub const PROPERTY_WRITE_ENCRYPTED: Properties = 1 << 11;
pub const PROPERTY_READ_ENCRYPTED_AUTHENTICATED: Properties = 1 << 12;
pub const PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED: Properties = 1 << 13;
/// `NUM_PROPERTY`.
pub const NUM_PROPERTY: Properties = 1 << 14;

/// `BluetoothGattCharacteristic::Properties`.
pub type Properties = u32;

/// `BluetoothGattCharacteristic::Permission`: bits of `Permissions`.
pub const PERMISSION_NONE: Permissions = 0;
pub const PERMISSION_READ: Permissions = 1 << 0;
pub const PERMISSION_WRITE: Permissions = 1 << 1;
pub const PERMISSION_READ_ENCRYPTED: Permissions = 1 << 2;
pub const PERMISSION_WRITE_ENCRYPTED: Permissions = 1 << 3;
pub const PERMISSION_READ_ENCRYPTED_AUTHENTICATED: Permissions = 1 << 4;
pub const PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED: Permissions = 1 << 5;
/// `NUM_PERMISSION`.
pub const NUM_PERMISSION: Permissions = 1 << 6;

/// `BluetoothGattCharacteristic::Permissions`.
pub type Permissions = u32;

/// `BluetoothGattCharacteristic::NotificationType`.
#[repr(u16)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NotificationType {
    #[default]
    None = 0,
    Notification = 1,
    Indication = 2,
}

/// `BluetoothGattCharacteristic::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(GattErrorCode)>;

/// `BluetoothGattCharacteristic`: the interface of a GATT characteristic.
pub trait BluetoothGattCharacteristic {
    /// `GetIdentifier()`.
    fn get_identifier(&self) -> String;
    /// `GetUUID()`.
    fn get_uuid(&self) -> BluetoothUuid;
    /// `GetProperties()`.
    fn get_properties(&self) -> Properties;
    /// `GetPermissions()`.
    fn get_permissions(&self) -> Permissions;
}
