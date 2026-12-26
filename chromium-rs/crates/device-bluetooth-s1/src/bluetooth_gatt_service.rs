// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_gatt_service.h` and `.cc`.

use crate::bluetooth_uuid::BluetoothUuid;

/// `BluetoothGattService::GattErrorCode`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GattErrorCode {
    #[default]
    Unknown = 0,
    Failed = 1,
    InProgress = 2,
    InvalidLength = 3,
    NotPermitted = 4,
    NotAuthorized = 5,
    NotPaired = 6,
    NotSupported = 7,
}

/// `BluetoothGattService::kMaxValue`.
pub const GATT_ERROR_CODE_MAX_VALUE: GattErrorCode = GattErrorCode::NotSupported;

/// `BluetoothGattService::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(GattErrorCode)>;

/// `BluetoothGattService`: the interface of a GATT service. The constructor
/// and destructor have no counterpart.
pub trait BluetoothGattService {
    /// `GetIdentifier()`.
    fn get_identifier(&self) -> String;
    /// `GetUUID()`.
    fn get_uuid(&self) -> BluetoothUuid;
    /// `IsPrimary()`.
    fn is_primary(&self) -> bool;
}
