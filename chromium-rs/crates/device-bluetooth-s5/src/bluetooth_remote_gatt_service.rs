// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_remote_gatt_service.h` and `.cc`.
//!
//! The C++ class is abstract. The platform implements `GetDevice` and
//! `GetIncludedServices`, and the base class keeps the characteristics of the
//! service and whether their discovery is complete. Here the platform is
//! [`BluetoothRemoteGattServicePlatform`], and the base class is the handle
//! [`BluetoothRemoteGattService`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use device_bluetooth_s1::bluetooth_gatt_service::BluetoothGattService;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::not_in_slice::BluetoothDevice;

use crate::bluetooth_remote_gatt_characteristic::BluetoothRemoteGattCharacteristic;

/// The pure virtual methods of `BluetoothRemoteGattService`, which a platform
/// implements. The identifier, UUID and primary flag come from
/// [`BluetoothGattService`].
pub trait BluetoothRemoteGattServicePlatform: BluetoothGattService {
    /// `GetDevice()`: the device that this service was received from. The C++
    /// returns a raw pointer that the device owns.
    fn get_device(&self) -> Option<Rc<dyn BluetoothDevice>>;

    /// `GetIncludedServices()`: the services that this service includes.
    fn get_included_services(&self) -> Vec<BluetoothRemoteGattService>;
}

/// The state of the service: the platform, the characteristics, and whether
/// all of them have been discovered.
pub(crate) struct ServiceCore {
    platform: Rc<dyn BluetoothRemoteGattServicePlatform>,
    /// `characteristics_`, ordered by identifier as the C++ `flat_map` is.
    characteristics: BTreeMap<String, BluetoothRemoteGattCharacteristic>,
    /// `discovery_complete_`.
    discovery_complete: bool,
}

/// `device::BluetoothRemoteGattService`. Cloning it gives another handle to
/// the same service.
#[derive(Clone)]
pub struct BluetoothRemoteGattService {
    core: Rc<RefCell<ServiceCore>>,
}

impl BluetoothRemoteGattService {
    /// The constructor of the base class, which the platform classes call.
    pub fn new(platform: Rc<dyn BluetoothRemoteGattServicePlatform>) -> Self {
        Self {
            core: Rc::new(RefCell::new(ServiceCore {
                platform,
                characteristics: BTreeMap::new(),
                discovery_complete: false,
            })),
        }
    }

    /// The platform of this service.
    fn platform(&self) -> Rc<dyn BluetoothRemoteGattServicePlatform> {
        self.core.borrow().platform.clone()
    }

    /// `GetDevice()`: the device that this service was received from.
    pub fn get_device(&self) -> Option<Rc<dyn BluetoothDevice>> {
        self.platform().get_device()
    }

    /// `GetIncludedServices()`: the services that this service includes.
    pub fn get_included_services(&self) -> Vec<BluetoothRemoteGattService> {
        self.platform().get_included_services()
    }

    /// `GetCharacteristics()`: the characteristics, in identifier order.
    pub fn get_characteristics(&self) -> Vec<BluetoothRemoteGattCharacteristic> {
        self.core
            .borrow()
            .characteristics
            .values()
            .cloned()
            .collect()
    }

    /// `GetCharacteristic(identifier)`: the characteristic with that
    /// identifier, if it belongs to this service.
    pub fn get_characteristic(
        &self,
        identifier: &str,
    ) -> Option<BluetoothRemoteGattCharacteristic> {
        self.core.borrow().characteristics.get(identifier).cloned()
    }

    /// `GetCharacteristicsByUUID(uuid)`: the characteristics with that UUID.
    pub fn get_characteristics_by_uuid(
        &self,
        characteristic_uuid: &BluetoothUuid,
    ) -> Vec<BluetoothRemoteGattCharacteristic> {
        let characteristics = self.get_characteristics();
        characteristics
            .into_iter()
            .filter(|characteristic| {
                use device_bluetooth_s1::bluetooth_gatt_characteristic::BluetoothGattCharacteristic;
                characteristic.get_uuid() == *characteristic_uuid
            })
            .collect()
    }

    /// `IsDiscoveryComplete()`: true when all the characteristics have been
    /// discovered.
    pub fn is_discovery_complete(&self) -> bool {
        self.core.borrow().discovery_complete
    }

    /// `SetDiscoveryComplete(complete)`.
    pub fn set_discovery_complete(&self, complete: bool) {
        self.core.borrow_mut().discovery_complete = complete;
    }

    /// `AddCharacteristic(characteristic)`: adds a characteristic under its
    /// identifier. Returns false for a null characteristic, or when the
    /// identifier is taken.
    pub fn add_characteristic(
        &self,
        characteristic: Option<BluetoothRemoteGattCharacteristic>,
    ) -> bool {
        use device_bluetooth_s1::bluetooth_gatt_characteristic::BluetoothGattCharacteristic;
        let Some(characteristic) = characteristic else {
            return false;
        };
        let identifier = characteristic.get_identifier();
        let mut state = self.core.borrow_mut();
        if state.characteristics.contains_key(&identifier) {
            return false;
        }
        state.characteristics.insert(identifier, characteristic);
        true
    }
}

impl BluetoothGattService for BluetoothRemoteGattService {
    fn get_identifier(&self) -> String {
        self.platform().get_identifier()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.platform().get_uuid()
    }

    fn is_primary(&self) -> bool {
        self.platform().is_primary()
    }
}

#[cfg(test)]
mod tests;
