// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_local_gatt_characteristic.h`: a characteristic of
//! a GATT service that this device serves. The header has no code of its own,
//! so it is ported as the interface, with its enum.

use device_bluetooth_s1::bluetooth_gatt_characteristic::BluetoothGattCharacteristic;
use device_bluetooth_s1::bluetooth_local_gatt_service::BluetoothLocalGattService;
use device_bluetooth_s1::not_in_slice::{BluetoothDevice, BluetoothLocalGattDescriptor};

/// `BluetoothLocalGattCharacteristic::NotificationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum NotificationStatus {
    /// `NOTIFICATION_SUCCESS`.
    Success = 0,
    /// `NOTIFY_PROPERTY_NOT_SET`: the characteristic cannot notify.
    NotifyPropertyNotSet = 1,
    /// `INDICATE_PROPERTY_NOT_SET`: the characteristic cannot indicate.
    IndicatePropertyNotSet = 2,
    /// `SERVICE_NOT_REGISTERED`: the service is not registered.
    ServiceNotRegistered = 3,
}

/// `device::BluetoothLocalGattCharacteristic`: a characteristic that this device
/// serves. The implementation is elsewhere.
pub trait BluetoothLocalGattCharacteristic: BluetoothGattCharacteristic {
    /// `NotifyValueChanged`: tells `device` that the value has changed to
    /// `new_value`. With `indicate`, an indication is sent instead of a
    /// notification. An indication waits for the response of the remote device,
    /// so it is more reliable, and a notification may be faster.
    ///
    /// The C++ `device` is a pointer, and its tests pass `nullptr`, so `device`
    /// is an `Option` here.
    fn notify_value_changed(
        &mut self,
        device: Option<&dyn BluetoothDevice>,
        new_value: &[u8],
        indicate: bool,
    ) -> NotificationStatus;

    /// `GetService`: the service of this characteristic, if it has one.
    fn get_service(&self) -> Option<&dyn BluetoothLocalGattService>;

    /// `GetDescriptors`: the descriptors of this characteristic.
    fn get_descriptors(&self) -> Vec<&dyn BluetoothLocalGattDescriptor>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notify_value_changed_takes_a_null_device() {
        // The signature is checked at compile time: the call below only
        // compiles if the device parameter is an `Option`, as the C++ pointer
        // is. There is no implementation in this crate to run.
        fn null_device(
            characteristic: &mut dyn BluetoothLocalGattCharacteristic,
        ) -> NotificationStatus {
            characteristic.notify_value_changed(None, &[], false)
        }
        let _: fn(&mut dyn BluetoothLocalGattCharacteristic) -> NotificationStatus = null_device;
    }
}
