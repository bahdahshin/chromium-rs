// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `device/bluetooth/dbus` and
//! `device/bluetooth/floss` that are listed in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `device/bluetooth/floss/floss_socket_manager.cc`, `HandleExported`: it
//!   only writes a `DVLOG(1)` line, and this crate has no logging. The row is
//!   `missing`, so that file does not count. `init` gives the export callback
//!   a no-op in its place.
//!
//! ## Tests not ported
//!
//! - Every `TEST` of `device/bluetooth/floss/floss_socket_manager_unittest.cc`
//!   is ported to `floss_socket_manager::tests`. The C++ tests run with a
//!   mock bus; here `tests::FakeBus` implements `SocketManagerBus`, and
//!   `test_support::FakeLib` is the in-memory `LibDbus`.
//! - `floss_socket_manager::tests::raw_floss_flags_from_bluetooth_flags` is
//!   not a C++ `TEST`. It checks `GetRawFlossFlagsFromBluetoothFlags` directly.
//!
//! ## Differences from the C++
//!
//! - `bluetooth_device_client`: the D-Bus names come from
//!   `third_party/cros_system_api/dbus/service_constants.h`, which is not in
//!   the source tree, so they are not compared with that header. See
//!   `bluetooth_device_client::names`.
//! - `bluetooth_device_client`: `BluetoothDeviceClient::Create()` takes the
//!   histograms and a clock, for the D-Bus metrics.
//! - `bluetooth_device_client`: `GetDevicesForAdapter` skips a device whose
//!   properties are missing. The C++ expects every device to have them.
//! - `bluetooth_device_client`: a method call on an uninitialized client
//!   reports `org.chromium.Error.UnknownDevice`. The C++ expects `Init` to
//!   have been called.
//! - `bluetooth_device_client`: `GetProperties` returns `None`, and
//!   `GetDevicesForAdapter` returns no devices, on an uninitialized client.
//! - `bluetooth_device_client`: a type byte outside the attribute types makes
//!   the service attribute value fail, as the enum of this port cannot hold it.
//! - `bluetooth_device_client`: `DUMP_WILL_BE_NOTREACHED` does not stop the
//!   process. The value stays empty, and the attribute is kept.
//! - `bluetooth_device_client`: `DisconnectProfile` and `GetServiceRecords`
//!   read the clock after the object proxy check, as the C++ code does. The
//!   test `bluetooth_device_client::tests::metric_clock_is_read_after_the_proxy_check`
//!   checks it.
//! - `floss_socket_manager`: `FlossSocketManager` is used through `Rc<Self>`
//!   (`Rc::new_cyclic` keeps a `Weak` to itself for the exported callbacks).
//!   Calls to the bus go through the `SocketManagerBus` trait, which the real
//!   bus and the tests implement, instead of a `FlossDBusClient` base class.
//! - `floss_socket_manager`: `init` takes the bus, the service name, the
//!   adapter index, the version and an `on_ready` closure. It does not
//!   implement `FlossDBusClientInit`, because it also needs the export of the
//!   callback object.
//! - `floss_socket_manager`: `SocketType::from_raw` returns `None` for a value
//!   outside the enum. The C++ enum can hold any value. A read of such a value
//!   fails.
//! - `floss_socket_manager`: the `ConnectionCompleted` callback of a connecting
//!   socket is removed from the map before it runs, because it is a one-time
//!   callback and cannot be cloned. A callback that re-enters the manager with
//!   the same id finds nothing, where the C++ code would run a moved-from
//!   callback. The `ConnectionStateChanged` callback of a closed listening
//!   socket is cloned out and runs while its entry is still in the map, as in
//!   the C++ code; the map is not borrowed while it runs.
//! - `floss_socket_manager`: the C++ `LOG` and `DVLOG` lines are not written.
//! - `floss_socket_manager`: `Drop` unregisters the exported callback object
//!   through the bus when the manager is dropped. It cannot run the
//!   unregister callback after the manager is gone, so the completion is a
//!   no-op there.

pub mod bluetooth_device_client;
pub mod floss_socket_manager;
#[cfg(test)]
mod test_support;
