// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_remote_gatt_descriptor.h` and `.cc`.

use crate::bluetooth_gatt_descriptor::BluetoothGattDescriptor;
use crate::bluetooth_gatt_service::{ErrorCallback, GattErrorCode};
use crate::not_in_slice::BluetoothRemoteGattCharacteristic;

/// `BluetoothRemoteGattDescriptor::ValueCallback`. The error code is `None`
/// when the read succeeded.
pub type ValueCallback = Box<dyn FnOnce(Option<GattErrorCode>, &[u8])>;

/// `BluetoothRemoteGattDescriptor`: a descriptor on a remote device.
pub trait BluetoothRemoteGattDescriptor: BluetoothGattDescriptor {
    /// `GetValue()`: the last value that was read or written.
    fn get_value(&self) -> &[u8];

    /// `GetCharacteristic()`: the characteristic of this descriptor, or `None`
    /// where the C++ returns a null pointer.
    fn get_characteristic(&self) -> Option<&dyn BluetoothRemoteGattCharacteristic>;

    /// `ReadRemoteDescriptor(callback)`.
    fn read_remote_descriptor(&mut self, callback: ValueCallback);

    /// `WriteRemoteDescriptor(new_value, callback, error_callback)`.
    fn write_remote_descriptor(
        &mut self,
        new_value: &[u8],
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    );
}
