// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Floss GATT, pairing and LE scan session code in
//! `device/bluetooth/floss/`.
//!
//! ## C++ files covered
//!
//! - `bluetooth_local_gatt_characteristic_floss.cc` and `.h`
//! - `bluetooth_local_gatt_descriptor_floss.cc` and `.h`
//! - `bluetooth_local_gatt_service_floss.cc` and `.h`, with its unit test
//!   `bluetooth_local_gatt_service_floss_unittest.cc`
//! - `bluetooth_low_energy_scan_session_floss.cc` and `.h`
//! - `bluetooth_pairing_floss.cc` and `.h`
//! - `bluetooth_remote_gatt_characteristic_floss.cc` and `.h`
//!
//! ## Not ported
//!
//! - Anything that talks to D-Bus, the adapter, a device object or a timer.
//!   These are traits in [`host`] and [`remote_characteristic`]. The caller
//!   implements them. Tests use fakes.
//! - `BluetoothLocalGattCharacteristicFloss::Create`,
//!   `BluetoothLocalGattDescriptorFloss::Create` and
//!   `BluetoothLocalGattServiceFloss::Create` do not add the new object to
//!   the adapter, and they do not return a weak pointer. The caller creates
//!   the service, adds it to the adapter, and then uses the returned
//!   characteristic or descriptor index. The `adapter == nullptr` path in
//!   `Create` is the caller's business.
//! - The `BluetoothGattServiceFloss` base class (in
//!   `bluetooth_gatt_service_floss.cc`) is not in this slice. Its handle
//!   lookup for incoming requests is reproduced in
//!   `LocalService::gatt_server_*`. Its per-handle observer map is the
//!   `BTreeMap` in `LocalService`.
//! - `GetWeakPtr()` and the `base::WeakPtr` factories. Ownership is plain:
//!   a service owns its characteristics, and a characteristic owns its
//!   descriptors. Callbacks that C++ binds with a weak pointer are answered
//!   through the `complete_*` methods instead.
//! - Destruction-time cleanup of the attribute observer map, that is
//!   `RemoveServerObserverForHandle`. The caller drops the service as a whole.
//! - The `ChromeOS` build only: `PrepareWriteRemoteCharacteristic`, and the
//!   `NotificationType` argument of `SubscribeToNotifications`. The port
//!   follows the non-ChromeOS build, where `SubscribeToNotifications` always
//!   uses notification type `kNotification`.
//! - Log lines (`LOG`, `BLUETOOTH_LOG`).
//! - The `GetAdapter()` accessor and the `GetDevice()` lookup of the remote
//!   service, which are the caller's. The remote characteristic takes the
//!   device address and the service identifier as plain values.
//!
//! ## Tests not ported
//!
//! - None. `InstanceIdsResolved` from
//!   `bluetooth_local_gatt_service_floss_unittest.cc` is ported as
//!   `local_service::tests::instance_ids_resolved`. Its fixture sets the
//!   `FlossDBusManager` for testing. The port has no such singleton, so the
//!   fake host takes its place.
//!
//! ## Differences from the C++
//!
//! - The instance id counter is a process-wide `AtomicU32`, starting at 1000
//!   and wrapping like the C++ `uint32_t`. Tests that read it run one at a
//!   time.
//! - UUIDs are strings in canonical form. Comparison is string equality.
//! - A D-Bus call that C++ makes with a reply callback is a call that
//!   returns the reply. The reply handler runs right after the call. This
//!   removes the time between request and reply, but the order of state
//!   changes is the same.
//! - Responses that the C++ delegate makes later through a bound callback
//!   are made by the caller with `LocalService::complete_*`, using the same
//!   handle and request id. The delegate returns `Some(...)` when it answers
//!   at once, and `None` when it answers later.
//! - The response timer is started and stopped through the host. When it
//!   expires, the host calls `LocalService::response_timeout` with the
//!   attribute's client instance id. The timeout answers the pending request
//!   with an error, as the C++ timer does.
//! - The C++ delegate pointer is `Option<Rc<dyn LocalGattDelegate>>` here.
//!   The pairing delegate and the scan session delegate are a generic handle
//!   and a `Weak`, respectively.
//! - `properties()`, `permissions()` and the auth helpers take the host,
//!   because the device-level values come from the host's conversion.
//! - `GattCharacteristic` in `ToGattCharacteristic()`: `instance_id` and
//!   `key_size` are zero, and `write_type` is `None`.
//! - The local characteristic's `DCHECK` checks (the handle matches, the
//!   UUID matches) are not ported as panics. Lookups use `get()`, so a
//!   mismatched service gives no result, and no attribute is registered for
//!   that index.
//! - `DCHECK(included_services_.size() == ...)` is not ported as a panic.
//!   The loop walks the shorter of the two lists.
//! - A D-Bus error reply to a notification register or unregister request
//!   is reported as `GattErrorCode::Failed`.
//! - Every ported `uint8_t` field wraps as in C++ (`as u8`), for example the
//!   scan filter fields.
//!

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod host;
pub mod local_characteristic;
pub mod local_descriptor;
pub mod local_service;
pub mod pairing;
pub mod remote_characteristic;
pub mod scan_session;
pub mod types;
