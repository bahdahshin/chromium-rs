// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The platform-independent core of Chromium's Bluetooth adapter, ported from
//! `device/bluetooth/bluetooth_adapter.{h,cc}`.
//!
//! Ported files:
//!
//! - `device/bluetooth/bluetooth_adapter.h` and `.cc`, in part: the adapter
//!   state, observers, power requests and their callbacks
//!   ([`adapter`]), the discovery queue and sessions ([`discovery`]), the
//!   default pairing delegates ([`pairing`]), and the device list and the
//!   device timeout ([`devices`]).
//! - `device/bluetooth/advertisement.h` and `.cc`: the Mojo
//!   `bluetooth::Advertisement` ([`advertisement`]).
//! - `device/bluetooth/bluetooth_adapter_stub.cc`: `BluetoothAdapter::create_adapter`
//!   in [`adapter`].
//!
//! The platform parts of the C++ class are the pure virtual methods and the
//! defaults that only the platform overrides. They are the [`platform::Platform`]
//! trait. Each platform implements it for its own adapter state.
//!
//! The crate has no dependencies beyond `chromium-base`, and no `unsafe` code.
//!
//! ## State
//!
//! This crate has not been accepted, because most of the adapter is not
//! ported.
//!
//! ## Not ported
//!
//! - `device/bluetooth/adapter.{h,cc}` (the Mojo `bluetooth::Adapter`). It is
//!   Mojo glue: each method forwards to the platform adapter and wraps the
//!   result in a Mojo message. It needs the core methods listed below, and the
//!   GATT, socket and advertisement types, which are not in this slice.
//! - `device/bluetooth/bluetooth_adapter_factory.{h,cc}`. It is a process-wide
//!   singleton that creates the platform adapter through `CreateAdapter()`. It
//!   needs `BluetoothAdapter::Initialize` and `IsInitialized`, which are not
//!   ported yet, and it also owns the Windows classic adapter and the macOS
//!   permission check.
//! - `BluetoothAdapter::RetrieveGattConnectedDevicesWithDiscoveryFilter`,
//!   `CreateRfcommService`, `CreateL2capService`, `RegisterAdvertisement`,
//!   `SetAdvertisingInterval`, `ResetAdvertising`, `ConnectDevice`,
//!   `GetGattService`, `CreateLocalGattService`, `SetServiceAllowList`,
//!   `SetSimpleSecurePairingEnabled`, `StartLowEnergyScanSession`,
//!   `GetSupportedRoles`, `SetStandardChromeOSAdapterName` and the
//!   `Notify*` methods for GATT, MTU, battery, pairing and blocking. They need
//!   the GATT, socket, advertisement or low-energy scan types, which are not in
//!   this slice. The C++ forwarders to the observers are not ported with them.
//! - The logging calls. They are not ported.
//! - `BluetoothAdapter::GetPendingAdvertisementsForTesting`. The advertisement
//!   list is not in this crate.
//! - `BluetoothAdapter::CanonicalizeBluetoothAddress` is not in this slice, in
//!   `device/bluetooth/public/cpp/bluetooth_address.cc`. The platform supplies
//!   it through [`platform::Platform::canonicalize_address`].
//!
//! ## Tests not ported
//!
//! Each C++ test is listed here by name, unless it is ported in a Rust test
//! whose doc comment names the C++ test.
//!
//! - `device/bluetooth/advertisement_unittest.cc`: both tests are ported in
//!   [`advertisement`], as `test_unregister` and `test_on_destroy_calls_unregister`.
//! - `device/bluetooth/adapter_unittest.cc` (27 tests). They test the Mojo
//!   `bluetooth::Adapter`, and the platform advertisement, socket, GATT and
//!   supported-roles code that the adapter forwards to. Not ported:
//!   `TestRegisterAdvertisement_*` (6), `TestConnectToServiceInsecurely_*`
//!   (11), `CreateLocalGattService` and `CreateLocalGattService_DisallowedUuid`,
//!   `MemoryCleanUp_ResetGattServiceMojoRemote`,
//!   `TestCreateRfcommServiceInsecurely_*` (3),
//!   `TestIsLeScatternetDualRoleSupported_*` (2, need `GetSupportedRoles`),
//!   and `TestMetricsOnShutdown_*` (2, the Mojo adapter and metrics are not ported).
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothAdapterTest`
//!   (14 tests):
//!   - Ported under the same behaviour: `NoDefaultPairingDelegate`,
//!     `OneDefaultPairingDelegate`, `SamePriorityDelegates`,
//!     `HighestPriorityDelegate` and `UnregisterDelegate`, in [`pairing`].
//!     `TestQueueingLogic` and `ShortCircuitUpdateTest`, in [`discovery`].
//!     `GetMergedDiscoveryFilterEmpty` and `GetMergedDiscoveryFilterRegular`,
//!     in [`discovery`]. `GetMergedDiscoveryFilterRssi`,
//!     `GetMergedDiscoveryFilterTransport` and `GetMergedDiscoveryFilterAllFields`,
//!     in [`discovery`], with the test-only `ModelFilter` (see below).
//!     `StartDiscoverySession_Destroy` (the success case), in [`discovery`].
//!     `StartDiscoverySessionError_Destroy`, in [`discovery`].
//!   - The C++ `Destroy` tests destroy the adapter inside the callback. A
//!     method of the adapter cannot drop the adapter it runs in, so the Rust
//!     tests drop the adapter after the callback.
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothTest`
//!   fixture (30 tests): `MAYBE_ConstructDefaultAdapter`,
//!   `MAYBE_ConstructWithoutDefaultAdapter`, `MAYBE_ConstructFakeAdapter`,
//!   `MAYBE_DiscoverySession`, `AdapterIllegalStateBeforeStartScan`,
//!   `AdapterIllegalStateBeforeStopScan`, `MAYBE_NoPermissions`,
//!   `NoLocationServices`, the `MAYBE_DiscoverLowEnergyDevice*` tests (4),
//!   the `MAYBE_TogglePowerFakeAdapter*` tests (5),
//!   `MAYBE_TogglePowerBeforeScan`, `MAYBE_TurnOffAdapterWithConnectedDevice`,
//!   `MAYBE_RegisterLocalGattServices`, `MAYBE_RegisterMultipleServices`,
//!   `MAYBE_DeleteServices`, `MAYBE_EnsureUpdatedTimestamps`,
//!   `MAYBE_RemoveOutdatedDevices`, `MAYBE_RemoveOutdatedDeviceGattConnect`,
//!   and the `DiscoverConnectedLowEnergyDevice*` tests (5). These run the
//!   adapter with a platform fake, real timers and GATT objects. The Rust
//!   tests cover the same behaviours (power, device timeout, discovery) in
//!   [`adapter`], [`devices`] and [`discovery`], but not these tests.
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothTestWinrt`
//!   (28 `TEST_P` tests). They run only on Windows, on the WinRT adapter.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce>`. A scan result is not delivered by a
//!   callback the platform holds. The platform reports it by calling
//!   [`BluetoothAdapter::on_discovery_change_complete`], which the host calls
//!   from its event loop.
//! - The discovery session object is not in this crate. A session is a
//!   [`discovery::SessionId`] held by the caller. A `BluetoothDiscoverySession`
//!   stops itself when it is destroyed. Here the caller stops the session with
//!   [`BluetoothAdapter::stop_discovery_session`], and an unstarted session
//!   whose start request fails is stopped by the adapter.
//! - The device and filter types are trait parameters of [`platform::Platform`]
//!   and [`filter::DiscoveryFilter`]. They are not in this crate.
//! - Sessions are kept in a `BTreeMap` by creation order. The C++ set is
//!   ordered by pointer value, which is not defined. The merged filter is
//!   built from sessions in that order.
//! - The device map is a `HashMap`, so the order of
//!   [`BluetoothAdapter::get_devices`] is not defined, as in C++.
//! - A device's timeout uses the `Clock` given to [`BluetoothAdapter::new`],
//!   not `Time::NowFromSystemTime()`. The tests can then move time.
//! - `RemoveTimedOutDevices` decides on all devices before it removes any. In
//!   C++ each device is removed as it is checked. The observers cannot tell
//!   the difference, because they cannot reach the adapter.
//! - The observers do not receive the adapter pointer. The C++ `DCHECK`s on
//!   the adapter pointer are not ported.
//! - `AddObserver` does not add an observer that is already added. The C++
//!   `ObserverList` is assumed to do the same. This is not checked in this slice.
//! - `RemoveDiscoverySession` for a session that is not in the adapter still
//!   queues the request, as the C++ does when its `DCHECK` is not fatal. The
//!   `DCHECK` is not ported.
//! - Most `DCHECK`s are not ported. The one invariant in the discovery queue,
//!   that no request is awaiting a response when a new group starts, is a
//!   `debug_assert!`.
//! - Logging (`BLUETOOTH_LOG`, `DVLOG`) is not ported.
//! - The filter merge is not in this crate. The adapter uses the
//!   [`filter::DiscoveryFilter`] trait. The merge tests use `ModelFilter` in
//!   `testing.rs`, which is test code that follows
//!   `bluetooth_discovery_filter.cc` for RSSI, pathloss, transport and UUIDs.
//!   Device-name filters are not modelled.

pub mod adapter;
pub mod advertisement;
pub mod devices;
pub mod discovery;
pub mod filter;
pub mod pairing;
pub mod platform;

#[cfg(test)]
mod testing;

pub use adapter::{BluetoothAdapter, Closure};
pub use devices::DEVICE_TIMEOUT;
pub use discovery::{DiscoveryState, SessionId, SessionStatus};
pub use filter::DiscoveryFilter;
pub use pairing::PairingDelegatePriority;
pub use platform::{AdapterDevice, DiscoverySessionOutcome, Observer, PermissionStatus, Platform};
