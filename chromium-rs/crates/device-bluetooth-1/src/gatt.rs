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
    /// `Register()`. Runs `callback` when the service is registered, or
    /// `error_callback` when it is already registered or cannot be.
    fn register(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);
    /// `Unregister()`. Runs `callback` when the service is unregistered, or
    /// `error_callback` when it is not registered.
    fn unregister(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);
    /// `Delete()`. Removes the service from the adapter, whether or not it is
    /// registered. The service is not used after this call.
    fn delete(&self);
}
