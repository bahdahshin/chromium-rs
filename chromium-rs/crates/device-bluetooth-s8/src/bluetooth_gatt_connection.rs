// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/bluetooth_gatt_connection.h` and `.cc`.
//!
//! A connection keeps the GATT connection of a device open while it exists.
//! The C++ object is owned by its caller, and its destructor disconnects it.
//! The device keeps the connection only weakly, so the port has two parts:
//! [`BluetoothGattConnection`] is the handle that the caller owns, and its
//! `Drop` disconnects. The device gets the other part, which the handle keeps
//! alive, as a `dyn` of the trait `BluetoothGattConnection` of
//! `device-bluetooth-s4`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use device_bluetooth_s4::bluetooth_device::BluetoothGattConnection as GattConnectionTrait;

use crate::adapter_view::{AdapterView, RemoteGattDevice};

/// The shared state of a connection, which the device holds weakly.
struct Registered {
    /// `adapter_`: the adapter that the connection is made through.
    adapter: Rc<dyn AdapterView>,
    /// `device_address_`: the Bluetooth address of the device.
    device_address: String,
    /// `device_`. The C++ raw pointer is a weak pointer here, so the port
    /// never keeps a device alive. `None` when the adapter had no such device.
    device: Option<Weak<dyn RemoteGattDevice>>,
    /// `owns_reference_for_connection_`.
    owns_reference_for_connection: Cell<bool>,
    /// The weak handle to this object, which `RemoveGattConnection` needs.
    self_weak: Weak<Registered>,
}

impl Registered {
    /// `BluetoothGattConnection::Disconnect()`.
    fn disconnect(&self) {
        if !self.owns_reference_for_connection.get() {
            return;
        }

        self.owns_reference_for_connection.set(false);
        let Some(device) = self.device.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let Some(this) = self.self_weak.upgrade() else {
            return;
        };
        let this: Rc<dyn GattConnectionTrait> = this;
        device.remove_gatt_connection(&this);
    }
}

impl GattConnectionTrait for Registered {
    /// `InvalidateConnectionReference()`: called by the device when it is
    /// destroyed, so that no reference is released later.
    fn invalidate_connection_reference(&self) {
        self.owns_reference_for_connection.set(false);
    }
}

/// `device::BluetoothGattConnection`. The connection is open while this
/// handle exists, and dropping the handle closes it.
pub struct BluetoothGattConnection {
    registered: Rc<Registered>,
}

impl BluetoothGattConnection {
    /// `BluetoothGattConnection(adapter, device_address)`: registers the
    /// connection with the device of that address, and keeps a reference to
    /// the adapter.
    pub fn new(adapter: Rc<dyn AdapterView>, device_address: &str) -> Self {
        debug_assert!(!device_address.is_empty());

        let device = adapter.get_device(device_address);
        debug_assert!(device.is_some());

        let registered = Rc::new_cyclic(|self_weak| Registered {
            adapter,
            device_address: device_address.to_string(),
            device: device.as_ref().map(Rc::downgrade),
            owns_reference_for_connection: Cell::new(true),
            self_weak: self_weak.clone(),
        });

        if let Some(device) = device {
            let connection: Rc<dyn GattConnectionTrait> = registered.clone();
            device.add_gatt_connection(&connection);
        }

        Self { registered }
    }

    /// `GetDeviceAddress()`: the Bluetooth address of the device.
    pub fn get_device_address(&self) -> &str {
        &self.registered.device_address
    }

    /// `IsConnected()`: true while this connection holds its reference.
    pub fn is_connected(&self) -> bool {
        if !self.registered.owns_reference_for_connection.get() {
            return false;
        }

        debug_assert!(self
            .registered
            .adapter
            .get_device(&self.registered.device_address)
            .is_some());
        debug_assert!(self
            .registered
            .device
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|device| device.is_gatt_connected()));
        true
    }

    /// `Disconnect()`: releases this connection's reference. The device stays
    /// connected while other connections exist.
    pub fn disconnect(&self) {
        self.registered.disconnect();
    }
}

impl Drop for BluetoothGattConnection {
    /// `~BluetoothGattConnection()`: disconnects.
    fn drop(&mut self) {
        self.registered.disconnect();
    }
}
