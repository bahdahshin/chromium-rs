// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/bluetooth` files of the second slice: the
//! discovery and scan filters, and the BlueZ D-Bus clients for the admin
//! policy, the advertisement monitor manager, the agent manager, the battery,
//! the debug manager, the GATT manager and the GATT service.
//!
//! ## C++ files covered
//!
//! - `device/bluetooth/bluetooth_discovery_filter.h`, `.cc`:
//!   [`bluetooth_discovery_filter`].
//! - `device/bluetooth/bluetooth_low_energy_scan_filter.h`, `.cc`:
//!   [`bluetooth_low_energy_scan_filter`].
//! - `device/bluetooth/dbus/bluetooth_admin_policy_client.h`, `.cc`:
//!   [`dbus::bluetooth_admin_policy_client`].
//! - `device/bluetooth/dbus/bluetooth_advertisement_monitor_manager_client.h`,
//!   `.cc`: [`dbus::bluetooth_advertisement_monitor_manager_client`].
//! - `device/bluetooth/dbus/bluetooth_agent_manager_client.h`, `.cc`:
//!   [`dbus::bluetooth_agent_manager_client`].
//! - `device/bluetooth/dbus/bluetooth_battery_client.h`, `.cc`:
//!   [`dbus::bluetooth_battery_client`].
//! - `device/bluetooth/dbus/bluetooth_debug_manager_client.h`, `.cc`:
//!   [`dbus::bluetooth_debug_manager_client`].
//! - `device/bluetooth/dbus/bluetooth_gatt_manager_client.h`, `.cc`:
//!   [`dbus::bluetooth_gatt_manager_client`].
//! - `device/bluetooth/dbus/bluetooth_gatt_service_client.h`, `.cc`:
//!   [`dbus::bluetooth_gatt_service_client`].
//!
//! ## Not ported
//!
//! - The `DVLOG` and `LOG` messages of all the files are left out.
//! - The constants of `third_party/cros_system_api/dbus/service_constants.h`
//!   are not in the source tree. The `bluetooth_admin_policy::`,
//!   `bluetooth_advertisement_monitor_manager::`, `bluetooth_agent_manager::`,
//!   `bluetooth_battery::`, `bluetooth_debug::`, `bluetooth_gatt_manager::`,
//!   `bluetooth_gatt_service::` and `bluetooth_object_manager::` names are
//!   written here with the BlueZ and Chromium values that the C++ code uses.
//!   They are not checked against that header.
//!
//! ## Tests not ported
//!
//! The C++ unit tests of this slice are
//! `device/bluetooth/bluetooth_discovery_filter_unittest.cc` and
//! `device/bluetooth/bluetooth_low_energy_scan_filter_unittest.cc`. All their
//! tests are ported, in `bluetooth_discovery_filter.rs` and
//! `bluetooth_low_energy_scan_filter.rs`.
//!
//! The dbus clients have no unit tests in C++ in this slice. No tests were
//! written for them here: they need a transport for the `LibDbus` and
//! `Transport` traits, and the in-memory transport of `dbus-s3` is private to
//! that crate's tests.
//!
//! ## Differences from the C++
//!
//! - The C++ `DCHECK`s are left out. Where the C++ code would fail a `DCHECK`
//!   and continue, the port continues in the same way.
//! - `BluetoothDiscoveryFilter::GetRSSI` and `GetPathloss` return `Option`
//!   instead of a `bool` with an out parameter.
//! - `BluetoothDiscoveryFilter::GetUUIDs` takes the output set as a `&mut`
//!   parameter, as the C++ code does. `GetDeviceFilters` returns a reference to
//!   the sorted set, where the C++ code returns a pointer.
//! - The two C++ `Create` overloads of the scan filter have different names in
//!   Rust, [`bluetooth_low_energy_scan_filter::BluetoothLowEnergyScanFilter::create`]
//!   and
//!   [`bluetooth_low_energy_scan_filter::BluetoothLowEnergyScanFilter::create_with_rssi_thresholds`].
//! - The C++ `base::flat_set` values are `BTreeSet`s, ordered in the same way.
//! - The `Create` functions of the clients return a shared handle, `Rc`, where
//!   the C++ `Create` functions return an owned pointer. Observers are added
//!   and removed through the same handle.
//! - The clients hold their observers through `Weak` pointers, as
//!   [`chromium_base::observers::ObserverList`] does. A dropped observer is
//!   skipped.
//! - The C++ `GetProperties` functions return the property set of the object,
//!   which the Rust ones return as a [`dbus_s3::property::PropertySetHolder`]
//!   that can be downcast with `as_any`.
//! - Each client makes its own [`dbus_s3::object_manager::ObjectManager`]
//!   with `ObjectManager::create`, because the bus does not hand out a typed
//!   object manager. The C++ code shares the object manager of the bus. So
//!   the interface that the admin policy and battery destructors unregister
//!   is only removed from the object manager of that client.
//! - Where the C++ code calls a method on a client before `Init`, which
//!   dereferences a null pointer, the port gives the error that a missing
//!   object proxy gives. The GATT service `GetServices` gives an empty list.
//! - The lower bound of the log levels in `SetLogLevels` is not checked,
//!   because the levels are `u8` and the bound is 0.
//! - `Merge` combines the transports as bits, and turns the bits back into a
//!   `BluetoothTransport`. Bits other than 1, 2 and 3 give `Invalid`. The C++
//!   `static_cast` keeps any value, but the transports of a filter are always 0
//!   to 3 here, so the results agree.

pub mod bluetooth_discovery_filter;
pub mod bluetooth_low_energy_scan_filter;
pub mod dbus;
