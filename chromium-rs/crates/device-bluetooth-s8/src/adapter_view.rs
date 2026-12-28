// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `device::BluetoothAdapter` and `device::BluetoothDevice` that
//! the GATT connection and the Mojo device use.
//!
//! The platform adapter of `device-bluetooth-1` is generic over its own device
//! type, and its observers take that type. The Mojo device needs a device that
//! also has remote GATT services, which are `device-bluetooth-s5` types. So the
//! calls are traits of this crate, and the platform implements them.

use std::rc::{Rc, Weak};

use device_bluetooth_s4::bluetooth_device::BluetoothDevice;
use device_bluetooth_s5::bluetooth_remote_gatt_service::BluetoothRemoteGattService;

/// A `device::BluetoothDevice` that also gives its remote GATT services, as
/// `device::BluetoothDevice::GetGattService` and `GetGattServices` do in C++.
/// Those return `BluetoothRemoteGattService` in C++; the base trait of
/// `device-bluetooth-s4` returns only the service trait object, which cannot be
/// turned back into the remote service.
pub trait RemoteGattDevice: BluetoothDevice {
    /// `GetGattService(identifier)`.
    fn get_remote_gatt_service(&self, identifier: &str) -> Option<BluetoothRemoteGattService>;

    /// `GetGattServices()`, in the order of the services' identifiers.
    fn get_remote_gatt_services(&self) -> Vec<BluetoothRemoteGattService>;
}

/// `device::BluetoothAdapter::Observer`, as far as the Mojo device uses it.
/// The adapter calls these with a device it has, and holds a reference to it
/// during the call.
pub trait AdapterObserver {
    /// `DeviceChanged(adapter, device)`.
    fn device_changed(&self, _device: &dyn RemoteGattDevice) {}

    /// `GattServicesDiscovered(adapter, device)`.
    fn gatt_services_discovered(&self, _device: &dyn RemoteGattDevice) {}
}

/// The adapter, as far as the GATT connection and the Mojo device use it.
pub trait AdapterView {
    /// `GetDevice(address)`: the device with that address, if the adapter has
    /// it.
    fn get_device(&self, address: &str) -> Option<Rc<dyn RemoteGattDevice>>;

    /// `AddObserver(observer)`. The adapter holds the observer only weakly.
    fn add_observer(&self, observer: Weak<dyn AdapterObserver>);

    /// `RemoveObserver(observer)`. The observer is identified by its pointer,
    /// so this works also after the observer has been dropped.
    fn remove_observer(&self, observer: &Weak<dyn AdapterObserver>);
}
