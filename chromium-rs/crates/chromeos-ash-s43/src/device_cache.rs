// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/device_cache.{h,cc}`.
//!
//! The C++ class is a base class: the derived class implements the two
//! `PerformGet...Devices` functions. Here the derived type implements
//! [`DeviceCache`] and keeps a [`DeviceCacheBase`], which holds the adapter
//! state controller and the observers.

use std::rc::Rc;

use chromeos_ash_s39::adapter_state_controller::AdapterStateController;
use chromeos_ash_s42::cros_bluetooth_config_util::is_bluetooth_enabled_or_enabling as is_state_enabled_or_enabling;
use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::{
    BluetoothDeviceProperties, PairedBluetoothDeviceProperties,
};

/// `DeviceCache::Observer`. Each method does nothing by default.
pub trait DeviceCacheObserver {
    /// Called when the list of paired devices has changed: a device was added or
    /// removed, or a property of a device in the list changed.
    fn on_paired_devices_list_changed(&self) {}

    /// Called when the list of unpaired devices has changed: a device was added or
    /// removed, or a property of a device in the list changed.
    fn on_unpaired_devices_list_changed(&self) {}
}

/// The adapter state controller and the observers of a device cache. The
/// observers are held weakly.
pub struct DeviceCacheBase {
    adapter_state_controller: Rc<dyn AdapterStateController>,
    observers: ObserverList<dyn DeviceCacheObserver>,
}

impl DeviceCacheBase {
    /// Creates the base of a cache that reads the Bluetooth state from
    /// `adapter_state_controller`.
    pub fn new(adapter_state_controller: Rc<dyn AdapterStateController>) -> Self {
        Self {
            adapter_state_controller,
            observers: ObserverList::default(),
        }
    }

    /// `adapter_state_controller()`.
    pub fn adapter_state_controller(&self) -> &dyn AdapterStateController {
        self.adapter_state_controller.as_ref()
    }

    /// `AddObserver()`. The cache holds the observer weakly.
    pub fn add_observer(&self, observer: &Rc<dyn DeviceCacheObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn DeviceCacheObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyPairedDevicesListChanged()`.
    pub fn notify_paired_devices_list_changed(&self) {
        self.observers
            .notify(|observer| observer.on_paired_devices_list_changed());
    }

    /// `NotifyUnpairedDevicesListChanged()`.
    pub fn notify_unpaired_devices_list_changed(&self) {
        self.observers
            .notify(|observer| observer.on_unpaired_devices_list_changed());
    }

    /// `IsBluetoothEnabledOrEnabling()`: reads the state of the adapter now.
    fn is_bluetooth_enabled_or_enabling(&self) -> bool {
        let adapter_state = self.adapter_state_controller.get_adapter_state();
        is_state_enabled_or_enabling(adapter_state)
    }
}

/// `DeviceCache`.
pub trait DeviceCache {
    /// The state that this cache keeps.
    fn base(&self) -> &DeviceCacheBase;

    /// `PerformGetPairedDevices()`: the paired devices. Called only if Bluetooth
    /// is enabled or enabling.
    fn perform_get_paired_devices(&self) -> Vec<PairedBluetoothDeviceProperties>;

    /// `PerformGetUnpairedDevices()`: the unpaired devices. Called only if
    /// Bluetooth is enabled or enabling.
    fn perform_get_unpaired_devices(&self) -> Vec<BluetoothDeviceProperties>;

    /// `GetPairedDevices()`: a list sorted so that connected devices come before
    /// connecting devices, which come before disconnected devices. If Bluetooth is
    /// disabled, disabling or unavailable, the list is empty.
    fn get_paired_devices(&self) -> Vec<PairedBluetoothDeviceProperties> {
        if !self.base().is_bluetooth_enabled_or_enabling() {
            return Vec::new();
        }
        self.perform_get_paired_devices()
    }

    /// `GetUnpairedDevices()`: the unpaired devices, sorted by signal strength. If
    /// Bluetooth is disabled, disabling or unavailable, the list is empty.
    fn get_unpaired_devices(&self) -> Vec<BluetoothDeviceProperties> {
        if !self.base().is_bluetooth_enabled_or_enabling() {
            return Vec::new();
        }
        self.perform_get_unpaired_devices()
    }

    /// `AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn DeviceCacheObserver>) {
        self.base().add_observer(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn DeviceCacheObserver>) {
        self.base().remove_observer(observer);
    }
}
