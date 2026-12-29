// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/bluez/ble_scan_parser/scan_record.{h,cc}`.

use std::collections::HashMap;

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `ScanRecord::ServiceDataMap`: service data by service UUID.
pub type ServiceDataMap = HashMap<BluetoothUuid, Vec<u8>>;

/// `ScanRecord::ManufacturerId`: the company code.
pub type ManufacturerId = u16;

/// `ScanRecord::ManufacturerData`.
pub type ManufacturerData = Vec<u8>;

/// `ScanRecord::ManufacturerDataMap`.
pub type ManufacturerDataMap = HashMap<ManufacturerId, ManufacturerData>;

/// `bluez::ScanRecord`: the fields of a BLE advertisement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScanRecord {
    /// Defines the discovery mode and EDR support.
    pub advertising_flags: i8,
    /// The transmit power in dBm.
    pub tx_power: i8,
    /// Device name, as the bytes of the advertisement. The C++ `std::string`
    /// may hold bytes that are not UTF-8.
    pub advertisement_name: Vec<u8>,
    /// UUIDs for services offered.
    pub service_uuids: Vec<BluetoothUuid>,
    /// Service data: 16-bit service UUID, service data.
    pub service_data_map: ServiceDataMap,
    /// Manufacturer data: company code, data.
    pub manufacturer_data_map: ManufacturerDataMap,
}
