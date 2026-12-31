// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The GATT objects that the adapter reports to its observers.
//!
//! `BluetoothRemoteGattService`, `BluetoothRemoteGattCharacteristic`,
//! `BluetoothRemoteGattDescriptor` and `BluetoothLocalGattService` are in
//! `device/bluetooth/bluetooth_gatt_*.{h,cc}` and in `bluetooth_local_gatt_*`.
//! The traits of `device-bluetooth-s1` for them have more methods than the
//! adapter calls, and the remote objects are implemented by crates that depend
//! on this one. So the adapter defines the narrow traits below, with only the
//! calls it makes: the device a service belongs to, and the service a
//! characteristic belongs to. Each platform implements these traits for its own
//! objects.

use device_bluetooth_s1::bluetooth_gatt_characteristic::{Permissions, Properties};
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;

/// `BluetoothRemoteGattService`, with the calls that the adapter makes.
pub trait GattService<D> {
    /// `GetDevice()`: the device that has the service.
    fn device(&self) -> &D;
}

/// `BluetoothRemoteGattCharacteristic`, with the calls that the adapter makes.
pub trait GattCharacteristic<D> {
    /// `GetService()`: the service that has the characteristic.
    fn service(&self) -> &dyn GattService<D>;
}

/// `BluetoothRemoteGattDescriptor`, with the calls that the adapter makes.
pub trait GattDescriptor<D> {
    /// `GetCharacteristic()`: the characteristic that has the descriptor.
    fn characteristic(&self) -> &dyn GattCharacteristic<D>;
}

/// `BluetoothLocalGattService`, with the calls that the adapter makes and the
/// registration calls that the tests of the adapter make.
pub trait LocalGattService {
    /// `GetUUID()`, as the canonical 128-bit string.
    fn uuid(&self) -> String;
    /// `IsPrimary()`.
    fn is_primary(&self) -> bool;
    /// `GetIdentifier()`: the key that `GetGattService()` finds the service by.
    /// The default is the UUID, which is unique among the services of one
    /// adapter. A platform that keys its services differently overrides this.
    fn identifier(&self) -> String {
        self.uuid()
    }
    /// `CreateCharacteristic(uuid, properties, permissions)`: whether the
    /// characteristic was created. The default creates none, so the Mojo
    /// `CreateCharacteristic` replies `false`. A platform with a GATT server
    /// overrides this.
    fn create_characteristic(
        &self,
        _uuid: &str,
        _properties: Properties,
        _permissions: Permissions,
    ) -> bool {
        false
    }
    /// `Register()`. Runs `callback` when the service is registered, or
    /// `error_callback` when it is already registered or cannot be.
    fn register(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);
    /// `Register()` with the error code of a failed registration, which the
    /// Mojo `GattService::Register` replies with. The default gives
    /// `GattErrorCode::Failed` for every failure, so a platform that reports
    /// codes overrides this.
    fn register_with_error_code(
        &self,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(GattErrorCode)>,
    ) {
        self.register(
            callback,
            Box::new(move || error_callback(GattErrorCode::Failed)),
        );
    }
    /// `Unregister()`. Runs `callback` when the service is unregistered, or
    /// `error_callback` when it is not registered.
    fn unregister(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);
    /// `Delete()`. Removes the service from the adapter, whether or not it is
    /// registered. The service is not used after this call.
    fn delete(&self);
}
