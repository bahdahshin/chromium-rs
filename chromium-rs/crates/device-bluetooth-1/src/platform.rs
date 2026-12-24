// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the platform that the adapter core calls, and the types the
//! core reports to its observers.

use chromium_base::time::Time;

use crate::filter::DiscoveryFilter;

/// `BluetoothAdapter::PermissionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionStatus {
    Undetermined,
    Denied,
    Allowed,
}

/// `UMABluetoothDiscoverySessionOutcome`. The values are the same as the C++
/// enum, in the same order. The `COUNT` entry is not needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoverySessionOutcome {
    Success = 0,
    Unknown = 1,
    NotImplemented = 2,
    AdapterNotPresent = 3,
    AdapterRemoved = 4,
    NotActive = 5,
    RemoveWithPendingRequest = 6,
    ActiveSessionNotInAdapter = 7,
    Failed = 8,
    BluezDbusUnknownAdapter = 9,
    BluezDbusNoResponse = 10,
    BluezDbusInProgress = 11,
    BluezDbusNotReady = 12,
    BluezDbusFailedMaybeUnsupportedTransport = 13,
    BluezDbusUnsupportedDevice = 14,
    StopInProgress = 15,
}

/// A device as the adapter sees it. `BluetoothDevice` is not part of this
/// crate; the platform implements this trait for its device type.
pub trait AdapterDevice {
    /// The canonical Bluetooth address, as stored in the adapter's map.
    fn address(&self) -> &str;
    fn is_paired(&self) -> bool;
    fn is_connected(&self) -> bool;
    fn is_gatt_connected(&self) -> bool;
    /// `GetLastUpdateTime()`.
    fn last_update_time(&self) -> Time;
}

/// The platform side of the adapter. Each platform (BlueZ, WinRT, Android, ...)
/// implements this trait for its adapter state.
///
/// Scan requests are asynchronous. When `start_scan_with_filter`,
/// `update_filter` or `stop_scan` is called, the platform must later report the
/// end of the request by calling
/// [`BluetoothAdapter::on_discovery_change_complete`](crate::BluetoothAdapter::on_discovery_change_complete).
/// The platform may do this from its event loop, after the call has returned.
pub trait Platform {
    type Filter: DiscoveryFilter;
    type Device: AdapterDevice;
    /// A pairing delegate handle. In C++ this is a raw pointer. Only identity
    /// matters to the adapter.
    type PairingDelegate: Copy + PartialEq;

    /// `BluetoothAdapter::CanonicalizeBluetoothAddress`. Returns an empty string
    /// when the address is not valid.
    fn canonicalize_address(address: &str) -> String;

    /// `IsPresent()`.
    fn is_present(&self) -> bool;

    /// `IsPowered()`.
    fn is_powered(&self) -> bool;

    /// `SetPoweredImpl()`. Returns false if the request cannot be made.
    fn set_powered_impl(&mut self, powered: bool) -> bool;

    /// Starts scanning with `filter`. Reports completion as described on the
    /// trait.
    fn start_scan_with_filter(&mut self, filter: Self::Filter);

    /// Changes the running scan to `filter`. Reports completion as described on
    /// the trait.
    fn update_filter(&mut self, filter: Self::Filter);

    /// Stops scanning. Reports completion as described on the trait.
    fn stop_scan(&mut self);

    /// Called by `RemovePairingDelegate()` before the delegate is removed, so
    /// that the platform can clean up any pairing that uses it.
    fn remove_pairing_delegate_internal(&mut self, delegate: Self::PairingDelegate);

    /// `GetOsPermissionStatus()`. Platforms that need no OS permission keep the
    /// default, which allows scanning.
    fn os_permission_status(&self) -> PermissionStatus {
        PermissionStatus::Allowed
    }

    /// `IsExtendedAdvertisementsAvailable()`. Defaults to false.
    fn is_extended_advertisements_available(&self) -> bool {
        false
    }

    /// `IsPeripheralRoleSupported()`. Defaults to true.
    fn is_peripheral_role_supported(&self) -> bool {
        true
    }
}

/// `BluetoothAdapter::Observer`, with the methods that the adapter core sends.
/// The methods take `&self` so that observers can be called re-entrantly.
///
/// The C++ methods also receive the adapter pointer. That is not passed here,
/// because the adapter is borrowed mutably while it notifies.
pub trait Observer<D> {
    fn adapter_present_changed(&self, _present: bool) {}
    fn adapter_powered_changed(&self, _powered: bool) {}
    fn device_changed(&self, _device: &D) {}
    fn device_removed(&self, _device: &D) {}
    fn discovery_change_completed_for_testing(&self) {}
}
