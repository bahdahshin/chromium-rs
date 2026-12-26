// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_local_gatt_service.h`.

use std::rc::Weak;

use crate::bluetooth_gatt_characteristic::{NotificationType, Permissions, Properties};
use crate::bluetooth_gatt_service::{BluetoothGattService, GattErrorCode};
use crate::bluetooth_uuid::BluetoothUuid;
use crate::not_in_slice::{
    BluetoothDevice, BluetoothLocalGattCharacteristic, BluetoothLocalGattDescriptor,
};

/// `BluetoothLocalGattService::Delegate::ValueCallback`. The error code is
/// `None` on success.
pub type ValueCallback = Box<dyn FnOnce(Option<GattErrorCode>, &[u8])>;

/// `BluetoothLocalGattService::Delegate`: the requests that the platform
/// forwards to the application. Each request ends with its callback, or with
/// the error callback.
pub trait Delegate {
    /// `OnCharacteristicReadRequest`. The value callback gets the error code
    /// (`None` on success) and the value.
    fn on_characteristic_read_request(
        &mut self,
        device: &dyn BluetoothDevice,
        characteristic: &dyn BluetoothLocalGattCharacteristic,
        offset: i32,
        callback: ValueCallback,
    );

    /// `OnCharacteristicWriteRequest`.
    fn on_characteristic_write_request(
        &mut self,
        device: &dyn BluetoothDevice,
        characteristic: &dyn BluetoothLocalGattCharacteristic,
        value: &[u8],
        offset: i32,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `OnCharacteristicPrepareWriteRequest`.
    #[allow(clippy::too_many_arguments)]
    fn on_characteristic_prepare_write_request(
        &mut self,
        device: &dyn BluetoothDevice,
        characteristic: &dyn BluetoothLocalGattCharacteristic,
        value: &[u8],
        offset: i32,
        has_subsequent_request: bool,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `OnDescriptorReadRequest`.
    fn on_descriptor_read_request(
        &mut self,
        device: &dyn BluetoothDevice,
        descriptor: &dyn BluetoothLocalGattDescriptor,
        offset: i32,
        callback: ValueCallback,
    );

    /// `OnDescriptorWriteRequest`.
    fn on_descriptor_write_request(
        &mut self,
        device: &dyn BluetoothDevice,
        descriptor: &dyn BluetoothLocalGattDescriptor,
        value: &[u8],
        offset: i32,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `OnNotificationsStart`.
    fn on_notifications_start(
        &mut self,
        device: &dyn BluetoothDevice,
        notification_type: NotificationType,
        characteristic: &dyn BluetoothLocalGattCharacteristic,
    );

    /// `OnNotificationsStop`.
    fn on_notifications_stop(
        &mut self,
        device: &dyn BluetoothDevice,
        characteristic: &dyn BluetoothLocalGattCharacteristic,
    );
}

/// `BluetoothLocalGattService`: a GATT service that this device serves.
pub trait BluetoothLocalGattService: BluetoothGattService {
    /// `Register(callback, error_callback)`.
    fn register(&mut self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);

    /// `Unregister(callback, error_callback)`.
    fn unregister(&mut self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);

    /// `IsRegistered()`.
    fn is_registered(&mut self) -> bool;

    /// `Delete()`.
    fn delete(&mut self);

    /// `GetCharacteristic(identifier)`: `None` where the C++ returns null.
    fn get_characteristic(
        &mut self,
        identifier: &str,
    ) -> Option<&dyn BluetoothLocalGattCharacteristic>;

    /// `CreateCharacteristic(uuid, properties, permissions)`. The returned weak
    /// pointer is `base::WeakPtr`.
    fn create_characteristic(
        &mut self,
        uuid: &BluetoothUuid,
        properties: Properties,
        permissions: Permissions,
    ) -> Weak<dyn BluetoothLocalGattCharacteristic>;
}
