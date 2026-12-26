// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Floss device and GATT files in Chromium's
//! `device/bluetooth/floss/`:
//!
//! - `bluetooth_device_floss.{h,cc}` in [`device`]
//! - `bluetooth_gatt_characteristic_floss.{h,cc}` in [`characteristic`]
//! - `bluetooth_gatt_connection_floss.{h,cc}` in [`connection`]
//! - `bluetooth_gatt_service_floss.{h,cc}` in [`service`]
//!
//! The Floss enums these files use are in [`types`].
//!
//! ## State
//!
//! This crate has not been accepted, because most of the device and service
//! classes are not ported.
//!
//! ## Not ported
//!
//! - `bluetooth_device_floss.cc`: each D-Bus call is issued by the caller's
//!   [`device::DeviceHost`]. The reply callbacks that the C++ binds to those
//!   calls are held by the caller. The device gets the reply through an
//!   `on_*` method. The following also stay with the caller:
//!   - `ConnectToService` and `ConnectToServiceInsecurely`. They open
//!     `BluetoothSocketFloss` sockets, which are not in this slice.
//!   - `CreateBluetoothGattConnectionObject`. It builds the connection object
//!     for the adapter.
//!   - The creation of `BluetoothRemoteGattServiceFloss` objects in
//!     `GattSearchComplete`. The caller builds them, then calls
//!     `gatt_services_replaced`.
//!   - The `BluetoothPairingFloss` object. The caller builds it from the
//!     pairing delegate and passes it in as a [`device::FlossPairing`].
//!   - The base class `device::BluetoothDevice`. That covers the inquiry
//!     RSSI and transmit power, the GATT services map, the UUID set and
//!     `DidConnectGatt`, and the device type from the class of device.
//!   - The adapter pointer, and the observer registration in the constructor
//!     and the destructor.
//!   - Logging, and the `NOTIMPLEMENTED` calls for `GetInquiryTxPower` and
//!     `SetPasskey`. The port returns the same values without logging.
//!   - `IsConnectionPaired` and `BtifStatusToConnectErrorCode`. They are in
//!     `floss_adapter_client.cc` and `floss_dbus_client.cc`. The host
//!     supplies them.
//! - `bluetooth_gatt_connection_floss.cc`: the observer registration, the
//!   base class `BluetoothGattConnection`, and the destructor. The caller
//!   calls `GattConnection::disconnect` in the destructor.
//! - `bluetooth_gatt_service_floss.cc`: the observer registration in the
//!   constructor and the destructor, `GetAdapter`, and the base class
//!   `BluetoothGattService`. The per-handle event dispatch is ported, in the
//!   `service::dispatch_*` functions. The observer interfaces are the traits
//!   `FlossGattClientObserver` and `FlossGattServerObserver`. The Floss
//!   client registration that the constructor makes stays with the caller.
//! - `bluetooth_gatt_characteristic_floss.cc`: nothing is left out. The base
//!   class is only a type, and the constructors do nothing.
//!
//! ## Tests not ported
//!
//! The C++ files have no unit tests of their own. The tests in this crate
//! were written from reading the C++, so their expected values come from the
//! C++ code, not from running it.
//!
//! ## Differences from the C++
//!
//! - Callbacks. A C++ callback is bound to a D-Bus reply. Here the caller
//!   keeps it and passes it in. A reply handler returns whether the
//!   continuation should run. A device-owned callback, such as the connect
//!   callback, is stored in the device.
//! - Errors. A `DBusResult` error keeps only its message. The C++ uses it
//!   only for logging.
//! - DCHECKs. The C++ `DCHECK`s are not kept. Where the release build's
//!   behaviour is clear, that behaviour is kept. For example,
//!   `GattStatusToServiceError(kSuccess)` returns `Unknown`.
//! - `GattConnection::new` does not reject an empty address, because the C++
//!   only checks that in debug builds.
//! - Bond state. A raw value outside the three states is not stored, because
//!   the port has no such state. The C++ stores it. `GetBondState` then
//!   returns a value that no caller expects. The callback still runs.
//! - Connection latency. The C++ `default:` case is `NOTREACHED`. The Rust
//!   enum has no other case, so that path does not exist.
//! - GATT search. The C++ passes the status. This port passes whether it was
//!   a success. The C++ logs the status value, which this port does not do.
//! - UUIDs. The base class's `UUIDSet` is modelled as a sorted set of
//!   canonical UUID strings. `ReplaceServiceUUIDs` becomes a replacement of
//!   the whole set. Floss reports only service UUIDs, so nothing else is lost.
//! - Observers. The C++ stores raw pointers that it does not own. The port
//!   stores a boxed observer for each handle, in an
//!   [`service::ObserverTable`], and the table owns it. A second observer on
//!   the same handle replaces the first, as the C++ assignment does, and the
//!   replaced observer is returned. The C++ `DCHECK` on that case is not
//!   kept.
//! - Device types. `IsConnectable` takes a [`types::DeviceType`] that
//!   reduces the `device` enum to the cases it checks. All other types are
//!   `Other`.
//! - Ownership. The device owns its host as a `Box<dyn DeviceHost>`. A
//!   callback that the C++ runs while it is still inside the device cannot
//!   reach the device again, because Rust borrows do not allow it. The C++
//!   clears its state before it runs a callback, so the port's result is the
//!   same.
//! - Metrics. ChromeOS metrics calls go through the host.
//! - ChromeOS only. The C++ code under `BUILDFLAG(IS_CHROMEOS)` is ported
//!   too, because the device layer is built for ChromeOS. The non-ChromeOS
//!   build of the C++ has no such functions. Nothing here depends on the
//!   platform.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod characteristic;
pub mod connection;
pub mod device;
pub mod service;
pub mod types;
