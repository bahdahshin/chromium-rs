// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluez/bluetooth_service_record_bluez.h` and `.cc`.
//!
//! `GetAttributeValue` has a `CHECK` that the attribute exists. Here it returns
//! `None` for a missing attribute.

use std::collections::BTreeMap;

use super::service_attribute_value::BluetoothServiceAttributeValueBlueZ;

/// `BluetoothServiceRecordBlueZ::ErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    AdapterNotReady,
    RecordAlreadyExists,
    RecordDoesNotExist,
    DeviceDisconnected,
    InvalidArguments,
    Unknown,
}

/// `BluetoothServiceRecordBlueZ`: the attributes of a service record, by id.
#[derive(Clone, Debug, Default)]
pub struct BluetoothServiceRecordBlueZ {
    /// `attributes_`. Ordered by id, as the C++ `std::map` is.
    attributes: BTreeMap<u16, BluetoothServiceAttributeValueBlueZ>,
}

impl BluetoothServiceRecordBlueZ {
    /// `GetAttributeIds()`: the ids in ascending order.
    pub fn get_attribute_ids(&self) -> Vec<u16> {
        self.attributes.keys().copied().collect()
    }

    /// `GetAttributeValue(attribute_id)`: `None` where the C++ `CHECK` fails.
    pub fn get_attribute_value(
        &self,
        attribute_id: u16,
    ) -> Option<&BluetoothServiceAttributeValueBlueZ> {
        self.attributes.get(&attribute_id)
    }

    /// `AddRecordEntry(id, value)`: replaces an existing entry with the same id.
    pub fn add_record_entry(&mut self, id: u16, value: BluetoothServiceAttributeValueBlueZ) {
        self.attributes.insert(id, value);
    }

    /// `IsAttributePresented(id)`.
    pub fn is_attribute_presented(&self, id: u16) -> bool {
        self.attributes.contains_key(&id)
    }
}

#[cfg(test)]
mod tests {
    //! Ports `bluetooth_service_record_bluez_unittest.cc`. The C++ tests run
    //! `BluetoothAdapterBlueZ` and `BluetoothDeviceBlueZ` on top of the fake
    //! D-Bus clients. Here the records come from the same builders as the fake
    //! device client, the handles from a fake of the adapter client's record
    //! store, and the connection state from a small fake device.

    use std::collections::BTreeMap;

    use chromium_base::value::Value;

    use super::*;
    use crate::bluez::service_attribute_value::{
        BluetoothServiceAttributeValueBlueZ as Attr, Type,
    };

    /// `kServiceUuidAttributeId`.
    const SERVICE_UUID_ATTRIBUTE_ID: u16 = 0x0003;

    const SERVICE_UUID1: &str = "00001801-0000-1000-8000-00805f9b34fb";
    const SERVICE_UUID2: &str = "00001801-0000-1000-7000-00805f9b34fb";
    const SERVICE_UUID3: &str = "00001801-0000-1000-3000-00805f9b34fb";

    /// `CreateaServiceRecord(uuid)` of the C++ fixture.
    fn create_a_service_record(uuid: &str) -> BluetoothServiceRecordBlueZ {
        let mut record = BluetoothServiceRecordBlueZ::default();
        record.add_record_entry(
            SERVICE_UUID_ATTRIBUTE_ID,
            Attr::new(Type::Uuid, 16, Some(Value::String(uuid.to_string()))).unwrap(),
        );
        record
    }

    /// `CreateFakeServiceRecords()` of `fake_bluetooth_device_client.cc`.
    fn create_fake_service_records() -> Vec<BluetoothServiceRecordBlueZ> {
        let mut record1 = BluetoothServiceRecordBlueZ::default();
        // ID 0 = handle.
        record1.add_record_entry(
            0x0,
            Attr::new(Type::Uint, 4, Some(Value::Int(0x1337))).unwrap(),
        );
        // ID 1 = service class id list.
        let class_id_list =
            vec![Attr::new(Type::Uuid, 4, Some(Value::String("1802".to_string()))).unwrap()];
        record1.add_record_entry(0x1, Attr::from_sequence(Box::new(class_id_list)));

        let mut record2 = BluetoothServiceRecordBlueZ::default();
        // ID 0 = handle. static_cast<int32_t>(0xffffffff) is -1.
        record2.add_record_entry(0x0, Attr::new(Type::Uint, 4, Some(Value::Int(-1))).unwrap());

        vec![record1, record2]
    }

    /// `VerifyRecords()` of the C++ fixture.
    fn verify_records(records: &[BluetoothServiceRecordBlueZ]) {
        assert_eq!(2, records.len());

        let ids0 = records[0].get_attribute_ids();
        assert_eq!(2, ids0.len());

        let service_handle0 = records[0].get_attribute_value(ids0[0]).unwrap();
        assert!(matches!(service_handle0.value(), Value::Int(_)));
        assert_eq!(Some(0x1337), service_handle0.value().as_int());

        let service_class_list = records[0].get_attribute_value(ids0[1]).unwrap();
        let value = service_class_list.sequence()[0].value();
        assert!(matches!(value, Value::String(_)));
        assert_eq!(Some("1802"), value.as_str());

        let ids1 = records[1].get_attribute_ids();
        assert_eq!(1, ids1.len());

        let service_handle1 = records[1].get_attribute_value(ids1[0]).unwrap();
        assert!(matches!(service_handle1.value(), Value::Int(_)));
        let handle = service_handle1.value().as_int().map(|v| v as u32);
        assert_eq!(Some(0xffff_ffff), handle);
    }

    /// The record store of `FakeBluetoothAdapterClient`: `last_handle_` and
    /// `records_`. The first handle is 1, so 0 is never a handle.
    #[derive(Default)]
    struct FakeAdapterRecords {
        last_handle: u32,
        records: BTreeMap<u32, BluetoothServiceRecordBlueZ>,
    }

    impl FakeAdapterRecords {
        fn create_service_record(&mut self, record: BluetoothServiceRecordBlueZ) -> u32 {
            self.last_handle += 1;
            self.records.insert(self.last_handle, record);
            self.last_handle
        }

        /// `RemoveServiceRecord`: the fake reports `kErrorDoesNotExist`, which
        /// the adapter maps to `RecordDoesNotExist`.
        fn remove_service_record(&mut self, handle: u32) -> Result<(), ErrorCode> {
            match self.records.remove(&handle) {
                Some(_) => Ok(()),
                None => Err(ErrorCode::RecordDoesNotExist),
            }
        }
    }

    /// The part of `FakeBluetoothDeviceClient` that the test uses.
    struct FakeDevice {
        connected: bool,
    }

    impl FakeDevice {
        /// `GetServiceRecords`: fails with "not connected" before a connect.
        fn get_service_records(&self) -> Result<Vec<BluetoothServiceRecordBlueZ>, ErrorCode> {
            if !self.connected {
                return Err(ErrorCode::DeviceDisconnected);
            }
            Ok(create_fake_service_records())
        }
    }

    #[test]
    fn create_and_remove() {
        let mut store = FakeAdapterRecords::default();
        let handle1 = store.create_service_record(create_a_service_record(SERVICE_UUID1));
        let handle2 = store.create_service_record(create_a_service_record(SERVICE_UUID2));
        let handle3 = store.create_service_record(create_a_service_record(SERVICE_UUID1));
        let handle4 = store.create_service_record(create_a_service_record(SERVICE_UUID3));
        // The fake never gives out the handle 0.
        assert_ne!(0, handle1);
        assert_ne!(0, handle4);
        let stored = store.records.get(&handle1).unwrap();
        assert_eq!(
            Some(Value::String(SERVICE_UUID1.to_string())),
            stored
                .get_attribute_value(SERVICE_UUID_ATTRIBUTE_ID)
                .map(|v| v.value().clone())
        );

        assert_eq!(Ok(()), store.remove_service_record(handle1));
        assert_eq!(Ok(()), store.remove_service_record(handle3));
        assert_eq!(
            Err(ErrorCode::RecordDoesNotExist),
            store.remove_service_record(handle1)
        );
        assert_eq!(Ok(()), store.remove_service_record(handle4));
        assert_eq!(Ok(()), store.remove_service_record(handle2));
        assert!(store.records.is_empty());
    }

    #[test]
    fn get_service_records() {
        let mut device = FakeDevice { connected: false };
        assert!(matches!(
            device.get_service_records(),
            Err(ErrorCode::DeviceDisconnected)
        ));
        device.connected = true;
        let records = device.get_service_records().unwrap();
        verify_records(&records);
    }
}
