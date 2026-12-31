// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/bluez/ble_scan_parser/wrapper_functions.{h,cc}`.
//!
//! The C++ file is the cxx bridge of the BlueZ scan record. Each function
//! sets one field of the record, and the Rust record is
//! `chromeos_ash_s32::scan_record::ScanRecord`.

use chromeos_ash_s32::scan_record::ScanRecord;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `set_advertising_flags`.
pub fn set_advertising_flags(record: &mut ScanRecord, flags: i8) {
    record.advertising_flags = flags;
}

/// `set_tx_power`.
pub fn set_tx_power(record: &mut ScanRecord, power: i8) {
    record.tx_power = power;
}

/// `set_advertisement_name`: the bytes are kept as they are.
pub fn set_advertisement_name(record: &mut ScanRecord, name: &[u8]) {
    record.advertisement_name = name.to_vec();
}

/// `add_service_uuid`.
pub fn add_service_uuid(record: &mut ScanRecord, uuid: &[u8; 16]) {
    record.service_uuids.push(BluetoothUuid::new(uuid));
}

/// `add_service_data`: replaces the data of the same UUID.
pub fn add_service_data(record: &mut ScanRecord, uuid: &[u8; 16], data: &[u8]) {
    record
        .service_data_map
        .insert(BluetoothUuid::new(uuid), data.to_vec());
}

/// `add_manufacturer_data`: replaces the data of the same company code.
pub fn add_manufacturer_data(record: &mut ScanRecord, company_code: u16, data: &[u8]) {
    record
        .manufacturer_data_map
        .insert(company_code, data.to_vec());
}

/// `UuidListBuilderForTest`: collects UUIDs for the tests.
#[derive(Debug, Default)]
pub struct UuidListBuilderForTest {
    /// `uuids`.
    pub uuids: Vec<BluetoothUuid>,
}

impl UuidListBuilderForTest {
    /// `add_uuid`.
    pub fn add_uuid(&mut self, uuid: &[u8; 16]) {
        self.uuids.push(BluetoothUuid::new(uuid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_fields() {
        let mut record = ScanRecord::default();
        set_advertising_flags(&mut record, 0x06);
        set_tx_power(&mut record, -4);
        set_advertisement_name(&mut record, b"dev\xff");
        assert_eq!(record.advertising_flags, 6);
        assert_eq!(record.tx_power, -4);
        assert_eq!(record.advertisement_name, b"dev\xff".to_vec());
    }

    #[test]
    fn adds_uuids_and_data() {
        let mut record = ScanRecord::default();
        let uuid = [0x11u8; 16];
        add_service_uuid(&mut record, &uuid);
        assert_eq!(record.service_uuids.len(), 1);
        add_service_data(&mut record, &uuid, &[1, 2]);
        add_service_data(&mut record, &uuid, &[3]);
        assert_eq!(
            record.service_data_map.get(&BluetoothUuid::new(uuid)),
            Some(&vec![3])
        );
        add_manufacturer_data(&mut record, 0x004c, &[9]);
        add_manufacturer_data(&mut record, 0x004c, &[8, 7]);
        assert_eq!(record.manufacturer_data_map.get(&0x004c), Some(&vec![8, 7]));
    }

    #[test]
    fn uuid_list_builder_collects_uuids() {
        let mut builder = UuidListBuilderForTest::default();
        builder.add_uuid(&[0u8; 16]);
        builder.add_uuid(&[1u8; 16]);
        assert_eq!(builder.uuids.len(), 2);
    }
}
