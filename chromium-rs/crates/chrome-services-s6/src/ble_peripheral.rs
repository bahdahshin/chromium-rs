// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_peripheral.{h,cc}`.

use std::collections::BTreeMap;

use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `nearby::ByteArray`.
pub type ByteArray = Vec<u8>;

/// `api::BlePeripheral`: the calls that Nearby Connections makes on a
/// discovered peripheral.
pub trait ApiBlePeripheral {
    /// `GetName()`.
    fn get_name(&self) -> String;
    /// `GetAdvertisementBytes(service_id)`. Empty if there are none.
    fn get_advertisement_bytes(&self, service_id: &str) -> ByteArray;
}

/// A BLE peripheral that was discovered by a scan. It answers the calls of
/// `api::BlePeripheral` from the device info that the browser sends.
///
/// `service_id_to_fast_advertisement_service_uuid_map` maps a service ID, such
/// as "NearbySharing", to the fast advertisement service UUID of that service.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlePeripheral {
    device_info: DeviceInfo,
    service_id_to_fast_advertisement_service_uuid_map: BTreeMap<String, BluetoothUuid>,
}

impl BlePeripheral {
    pub fn new(
        device_info: DeviceInfo,
        service_id_to_fast_advertisement_service_uuid_map: BTreeMap<String, BluetoothUuid>,
    ) -> Self {
        Self {
            device_info,
            service_id_to_fast_advertisement_service_uuid_map,
        }
    }

    /// `UpdateDeviceInfo`. The address must not change.
    pub fn update_device_info(&mut self, device_info: DeviceInfo) {
        debug_assert_eq!(self.device_info.address, device_info.address);
        self.device_info = device_info;
    }

    /// `UpdateIdToUuidMap`.
    pub fn update_id_to_uuid_map(&mut self, map: BTreeMap<String, BluetoothUuid>) {
        self.service_id_to_fast_advertisement_service_uuid_map = map;
    }
}

impl ApiBlePeripheral for BlePeripheral {
    fn get_name(&self) -> String {
        self.device_info.name_for_display.clone()
    }

    fn get_advertisement_bytes(&self, service_id: &str) -> ByteArray {
        let Some(uuid) = self
            .service_id_to_fast_advertisement_service_uuid_map
            .get(service_id)
        else {
            return ByteArray::new();
        };
        // The keys of the service data map are `device::BluetoothUUID` in C++,
        // so they are compared in canonical form. A 16-bit UUID finds the same
        // entry as its 128-bit form.
        self.device_info
            .service_data_map
            .iter()
            .find(|(key, _)| BluetoothUuid::new(&key.uuid) == *uuid)
            .map(|(_, data)| data.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid(value: &str) -> BluetoothUuid {
        BluetoothUuid::new(value)
    }

    fn mojom_uuid(value: &str) -> chromium_mojom::device::bluetooth::public::mojom::uuid::UUID {
        chromium_mojom::device::bluetooth::public::mojom::uuid::UUID {
            uuid: value.to_owned(),
        }
    }

    fn device(address: &str, name: &str) -> DeviceInfo {
        DeviceInfo {
            name_for_display: name.to_owned(),
            address: address.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn name_comes_from_device_info() {
        let peripheral = BlePeripheral::new(device("AA", "Phone"), BTreeMap::new());
        assert_eq!(peripheral.get_name(), "Phone");
    }

    #[test]
    fn advertisement_bytes_come_from_service_data() {
        let mut info = device("AA", "Phone");
        info.service_data_map
            .insert(mojom_uuid("fe2c"), vec![1, 2, 3]);
        let mut ids = BTreeMap::new();
        ids.insert("NearbySharing".to_owned(), uuid("fe2c"));
        let peripheral = BlePeripheral::new(info, ids);

        assert_eq!(
            peripheral.get_advertisement_bytes("NearbySharing"),
            vec![1, 2, 3]
        );
        // An unknown service ID has no bytes.
        assert!(peripheral.get_advertisement_bytes("Other").is_empty());
    }

    #[test]
    fn uuids_are_compared_in_canonical_form() {
        // The 16-bit UUID is the same as this 128-bit UUID.
        let mut info = device("AA", "Phone");
        info.service_data_map.insert(
            mojom_uuid("0000fe2c-0000-1000-8000-00805f9b34fb"),
            vec![4, 5],
        );
        let mut ids = BTreeMap::new();
        ids.insert("NearbySharing".to_owned(), uuid("fe2c"));
        let peripheral = BlePeripheral::new(info, ids);
        assert_eq!(
            peripheral.get_advertisement_bytes("NearbySharing"),
            vec![4, 5]
        );
    }

    #[test]
    fn missing_service_data_gives_no_bytes() {
        let mut ids = BTreeMap::new();
        ids.insert("NearbySharing".to_owned(), uuid("fe2c"));
        let peripheral = BlePeripheral::new(device("AA", "Phone"), ids);
        assert!(peripheral
            .get_advertisement_bytes("NearbySharing")
            .is_empty());
    }

    #[test]
    fn update_replaces_device_info_and_map() {
        let mut peripheral = BlePeripheral::new(device("AA", "Phone"), BTreeMap::new());
        peripheral.update_device_info(device("AA", "Laptop"));
        assert_eq!(peripheral.get_name(), "Laptop");

        let mut info = device("AA", "Laptop");
        info.service_data_map.insert(mojom_uuid("fe2c"), vec![9]);
        peripheral.update_device_info(info);
        let mut ids = BTreeMap::new();
        ids.insert("NearbySharing".to_owned(), uuid("fe2c"));
        peripheral.update_id_to_uuid_map(ids);
        assert_eq!(peripheral.get_advertisement_bytes("NearbySharing"), vec![9]);
    }
}
