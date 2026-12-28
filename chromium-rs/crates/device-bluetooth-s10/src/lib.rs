// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of one slice: `base/json/values_util`, the Floss
//! admin, battery manager and logging clients, the BlueZ GATT characteristic
//! and descriptor clients, the Mojo GATT service, and the conversions of
//! `device/bluetooth/public/mojom`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `base/json/values_util.h` and `.cc`: [`values_util`].
//! - `device/bluetooth/dbus/bluetooth_gatt_characteristic_client.h` and `.cc`:
//!   [`dbus::bluetooth_gatt_characteristic_client`].
//! - `device/bluetooth/dbus/bluetooth_gatt_descriptor_client.h` and `.cc`:
//!   [`dbus::bluetooth_gatt_descriptor_client`].
//! - `device/bluetooth/floss/floss_admin_client.h` and `.cc`:
//!   [`floss_admin_client`].
//! - `device/bluetooth/floss/floss_battery_manager_client.h` and `.cc`:
//!   [`floss_battery_manager_client`].
//! - `device/bluetooth/floss/floss_logging_client.h` and `.cc`:
//!   [`floss_logging_client`].
//! - `device/bluetooth/gatt_service.h` and `.cc`: [`gatt_service`].
//! - `device/bluetooth/public/mojom/connect_result_type_converter.h`:
//!   [`public_mojom::connect_result_type_converter`].
//! - `device/bluetooth/public/mojom/gatt_service_mojom_traits.h` and `.cc`:
//!   [`public_mojom::gatt_service_mojom_traits`].
//!
//! The Floss client base `device/bluetooth/floss/floss_client.h` is a
//! dependency, ported as [`floss_client`], and is not one of the files of the
//! slice.
//!
//! ## Not ported
//!
//! - `kErrorUnknownAdapter` in `floss_admin_client.h`: it is declared, and no
//!   definition exists in the source tree.
//! - The Mojo pipe handling of `GattService`: the C++ binds a `mojo::Receiver`
//!   and sets disconnect handlers. The Rust type does not bind a receiver. Its
//!   observer is a trait object, and the disconnect is an explicit call,
//!   [`gatt_service::GattService::on_mojo_disconnect`]. The
//!   `mojom::GattService` interface is not implemented for the Rust type. Its
//!   methods take the Rust types, and the Mojo conversion is left to the
//!   caller.
//! - `Device::ConstructDeviceInfoStruct`, which builds the `DeviceInfo` of a
//!   read request. The caller passes the `DeviceInfo`.
//! - The `LOG` and `VLOG` statements of the C++ code. They have no effect on
//!   the results and are not ported.
//! - Constants from `cros_system_api` (the BlueZ and Floss names used through
//!   that header) are not in the source tree. The Rust constants follow the
//!   names used by the other ports, and were not compared with that header.
//!
//! ## Tests not ported
//!
//! - `values_util_unittest.cc`, `InvalidInt64Values`: the case of a binary
//!   value is left out, because [`chromium_base::value::Value`] has no binary
//!   type. The other cases are ported.
//!
//! The other unit tests of the slice are ported. `values_util_unittest.cc`
//! (`BasicInt64Limits`, `InvalidInt64Values`, `FilePath`, `UnguessableToken`)
//! is in [`values_util`]. `floss_admin_client_unittest.cc` (seven tests) is in
//! `floss_admin_client/tests.rs`. `floss_battery_manager_client_unittest.cc`
//! (four tests) is in `floss_battery_manager_client/tests.rs`.
//!
//! `gatt_service_unittest.cc` (eleven `TEST_F`s) is in the tests of
//! [`gatt_service`]. Its fixture drives the Mojo pipes with `FakeAdapter`,
//! `FakeService` and `FakeObserver`, which replace the gmock
//! `MockBluetoothAdapter`, the `FakeLocalGattService` and the observer
//! receiver. A Mojo disconnect is the explicit call
//! `on_mojo_disconnect`, which both C++ disconnect handlers run.
//!
//! ## Differences from the C++
//!
//! - `GattService` owns its platform service through the traits
//!   [`gatt_service::GattServiceAdapter`] and
//!   [`gatt_service::LocalGattServiceHandle`]. This tree's adapter has no
//!   `GetGattService` and no delegate parameter on `CreateLocalGattService`,
//!   so the delegate methods are inherent methods, which the caller invokes.
//! - `CreateLocalGattService` returning no service: the identifier is `None`,
//!   and every later call sees no service.
//! - `OnCharacteristicReadRequest` with a characteristic that the service did
//!   not create panics, as the C++ `CHECK` does.
//! - A negative `offset` in a read request is passed on as the C++ `int` to
//!   `uint32_t` conversion gives it: the value wraps.
//! - The `NOTIMPLEMENTED` delegate methods of `GattService` (write, prepare
//!   write, descriptor read and write, notification start and stop) do nothing,
//!   as in the C++.
//! - `values_util`: a path that is not UTF-8 is converted with
//!   `to_string_lossy`, which replaces the bad bytes. The C++ `base::FilePath`
//!   keeps them.
//! - The Floss admin client's `GetAllowedServices` passes an error through to
//!   its callback, and no value is read.
//! - Object managers: a missing object manager gives empty results here.
//! - The clients hold an `Rc` to themselves through `Rc::new_cyclic`, and their
//!   exported callbacks hold a `Weak` pointer. A callback that is waiting for
//!   its owner is dropped without running once the owner is gone, as the C++
//!   `WeakPtr` does.
//! - `FlossAdminClient` detects its own destruction inside `on_ready` by the
//!   strong count of its `Rc`. The C++ detects it through a `WeakPtr`.
//! - StartNotify has two overloads in the C++. `start_notify` is the form
//!   without a notification type, and `start_notify_with_type` is the ChromeOS
//!   form. Both are ported.

pub mod dbus;
pub mod floss_admin_client;
pub mod floss_battery_manager_client;
pub mod floss_client;
pub mod floss_logging_client;
pub mod gatt_service;
pub mod public_mojom;
pub mod values_util;

#[cfg(test)]
mod floss_test_support;
#[cfg(test)]
mod test_support;
