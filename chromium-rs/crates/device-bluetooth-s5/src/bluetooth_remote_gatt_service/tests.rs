// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the base class of the remote service, with a fake platform. The
//! C++ tests of this class run `BluetoothTest` with the platform adapter, so
//! they are not ported (see the crate documentation).

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    BluetoothGattCharacteristic, Permissions, Properties,
};
use device_bluetooth_s1::bluetooth_gatt_service::BluetoothGattService;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::not_in_slice::BluetoothDevice;

use crate::bluetooth_remote_gatt_characteristic::{
    BluetoothRemoteGattCharacteristic, BluetoothRemoteGattCharacteristicPlatform, DescriptorHandle,
    ErrorCallback, OnceClosure, ValueCallback, WriteType,
};
use crate::bluetooth_remote_gatt_service::{
    BluetoothRemoteGattService, BluetoothRemoteGattServicePlatform,
};

/// A service platform with a fixed identifier and UUID, and no device.
struct FakeServicePlatform {
    identifier: String,
    uuid: BluetoothUuid,
}

impl BluetoothGattService for FakeServicePlatform {
    fn get_identifier(&self) -> String {
        self.identifier.clone()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.uuid.clone()
    }

    fn is_primary(&self) -> bool {
        true
    }
}

impl BluetoothRemoteGattServicePlatform for FakeServicePlatform {
    fn get_device(&self) -> Option<Rc<dyn BluetoothDevice>> {
        None
    }

    fn get_included_services(&self) -> Vec<BluetoothRemoteGattService> {
        Vec::new()
    }
}

/// A characteristic platform with a fixed identifier and UUID. It has no
/// operations, since the service tests do not use them.
struct FakeCharacteristicPlatform {
    identifier: String,
    uuid: BluetoothUuid,
}

impl BluetoothGattCharacteristic for FakeCharacteristicPlatform {
    fn get_identifier(&self) -> String {
        self.identifier.clone()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.uuid.clone()
    }

    fn get_properties(&self) -> Properties {
        0
    }

    fn get_permissions(&self) -> Permissions {
        0
    }
}

impl BluetoothRemoteGattCharacteristicPlatform for FakeCharacteristicPlatform {
    fn get_value(&self) -> Vec<u8> {
        Vec::new()
    }

    fn get_service(&self) -> Option<BluetoothRemoteGattService> {
        None
    }

    fn read_remote_characteristic(&self, _callback: ValueCallback) {}

    fn write_remote_characteristic(
        &self,
        _value: &[u8],
        _write_type: WriteType,
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn deprecated_write_remote_characteristic(
        &self,
        _value: &[u8],
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn prepare_write_remote_characteristic(
        &self,
        _value: &[u8],
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn subscribe_to_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        _notification_type: device_bluetooth_s1::bluetooth_gatt_characteristic::NotificationType,
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn unsubscribe_from_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }
}

fn make_service() -> BluetoothRemoteGattService {
    BluetoothRemoteGattService::new(Rc::new(FakeServicePlatform {
        identifier: "service1".to_string(),
        uuid: BluetoothUuid::new("1800"),
    }))
}

fn make_characteristic(identifier: &str, uuid: &str) -> BluetoothRemoteGattCharacteristic {
    BluetoothRemoteGattCharacteristic::new(
        Rc::new(FakeCharacteristicPlatform {
            identifier: identifier.to_string(),
            uuid: BluetoothUuid::new(uuid),
        }),
        TaskQueue::default(),
    )
}

#[test]
fn identifier_and_uuid_come_from_the_platform() {
    let service = make_service();
    assert_eq!(service.get_identifier(), "service1");
    assert_eq!(service.get_uuid(), BluetoothUuid::new("1800"));
    assert!(service.is_primary());
    assert!(service.get_device().is_none());
    assert!(service.get_included_services().is_empty());
}

#[test]
fn discovery_complete_flag_is_stored() {
    let service = make_service();
    assert!(!service.is_discovery_complete());
    service.set_discovery_complete(true);
    assert!(service.is_discovery_complete());
}

#[test]
fn add_characteristic_rejects_null_and_duplicate_identifiers() {
    let service = make_service();
    assert!(!service.add_characteristic(None));
    assert!(service.add_characteristic(Some(make_characteristic("char1", "2a00"))));
    assert!(!service.add_characteristic(Some(make_characteristic("char1", "2a01"))));
    assert_eq!(service.get_characteristics().len(), 1);
    assert_eq!(
        service.get_characteristic("char1").map(|c| c.get_uuid()),
        Some(BluetoothUuid::new("2a00"))
    );
    assert!(service.get_characteristic("char2").is_none());
}

#[test]
fn characteristics_are_listed_in_identifier_order() {
    let service = make_service();
    assert!(service.add_characteristic(Some(make_characteristic("char2", "2a01"))));
    assert!(service.add_characteristic(Some(make_characteristic("char1", "2a00"))));
    assert!(service.add_characteristic(Some(make_characteristic("char3", "2a00"))));
    let identifiers: Vec<String> = service
        .get_characteristics()
        .iter()
        .map(|c| c.get_identifier())
        .collect();
    assert_eq!(identifiers, vec!["char1", "char2", "char3"]);
    assert_eq!(
        service
            .get_characteristics_by_uuid(&BluetoothUuid::new("2a00"))
            .len(),
        2
    );
}
