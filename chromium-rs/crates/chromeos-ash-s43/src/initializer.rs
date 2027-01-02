// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/initializer.h`.
//!
//! An interface with no `.cc` file: the implementer creates the services of the
//! bluetooth_config folder. The C++ `scoped_refptr<device::BluetoothAdapter>` is
//! `Rc<dyn BluetoothAdapter>`, and the raw pointers of the C++ factories are `Rc`
//! values, since the created services keep them.
//!
//! The classes [`BluetoothDeviceStatusNotifier`], [`BluetoothPowerController`],
//! [`DiscoveredDevicesProvider`], [`DiscoverySessionManager`] and
//! [`FastPairDelegate`] are in no crate. The factories only pass them on, so
//! their traits here have no methods.

use std::rc::Rc;

use chromeos_ash_s39::adapter_state_controller::AdapterStateController;
use chromeos_ash_s39::device_name_manager::DeviceNameManager;
use chromeos_ash_s40::device_operation_handler::DeviceOperationHandler;
use device_bluetooth_s4::bluetooth_device::BluetoothAdapter;

use crate::device_cache::DeviceCache;

/// `BluetoothDeviceStatusNotifier`, which is in no crate.
pub trait BluetoothDeviceStatusNotifier {}

/// `BluetoothPowerController`, which is in no crate.
pub trait BluetoothPowerController {}

/// `DiscoveredDevicesProvider`, which is in no crate.
pub trait DiscoveredDevicesProvider {}

/// `DiscoverySessionManager`, which is in no crate.
pub trait DiscoverySessionManager {}

/// `FastPairDelegate`, which is in no crate.
pub trait FastPairDelegate {}

/// `bluetooth_config::Initializer`.
pub trait Initializer {
    /// `CreateAdapterStateController()`.
    fn create_adapter_state_controller(
        &self,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Box<dyn AdapterStateController>;

    /// `CreateBluetoothDeviceStatusNotifier()`.
    fn create_bluetooth_device_status_notifier(
        &self,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        device_cache: Rc<dyn DeviceCache>,
    ) -> Box<dyn BluetoothDeviceStatusNotifier>;

    /// `CreateBluetoothPowerController()`.
    fn create_bluetooth_power_controller(
        &self,
        adapter_state_controller: Rc<dyn AdapterStateController>,
    ) -> Box<dyn BluetoothPowerController>;

    /// `CreateDeviceNameManager()`.
    fn create_device_name_manager(
        &self,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Box<dyn DeviceNameManager>;

    /// `CreateDeviceCache()`.
    fn create_device_cache(
        &self,
        adapter_state_controller: Rc<dyn AdapterStateController>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        device_name_manager: Rc<dyn DeviceNameManager>,
        fast_pair_delegate: Rc<dyn FastPairDelegate>,
    ) -> Box<dyn DeviceCache>;

    /// `CreateDiscoveredDevicesProvider()`.
    fn create_discovered_devices_provider(
        &self,
        device_cache: Rc<dyn DeviceCache>,
    ) -> Box<dyn DiscoveredDevicesProvider>;

    /// `CreateDiscoverySessionManager()`.
    fn create_discovery_session_manager(
        &self,
        adapter_state_controller: Rc<dyn AdapterStateController>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        discovered_devices_provider: Rc<dyn DiscoveredDevicesProvider>,
        fast_pair_delegate: Rc<dyn FastPairDelegate>,
    ) -> Box<dyn DiscoverySessionManager>;

    /// `CreateDeviceOperationHandler()`.
    fn create_device_operation_handler(
        &self,
        adapter_state_controller: Rc<dyn AdapterStateController>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        device_name_manager: Rc<dyn DeviceNameManager>,
        fast_pair_delegate: Rc<dyn FastPairDelegate>,
    ) -> Box<DeviceOperationHandler>;
}
