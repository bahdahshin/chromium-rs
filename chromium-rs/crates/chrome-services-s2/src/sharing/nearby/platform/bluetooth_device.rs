// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_device.{h,cc}`.

use std::sync::{Mutex, MutexGuard};

use chromium_base::time::TimeTicks;
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;

/// The fields that `lock_` guards in C++.
#[derive(Debug)]
struct State {
    /// `name_for_display_`.
    name_for_display: String,
    /// `last_discovered_time_`: when the adapter last added or changed the
    /// device. `BluetoothClassicMedium` uses it to remove stale devices.
    last_discovered_time: Option<TimeTicks>,
}

/// `nearby::chrome::BluetoothDevice`.
#[derive(Debug)]
pub struct BluetoothDevice {
    /// `address_`: immutable for the lifetime of the device.
    address: String,
    /// The fields that `lock_` guards.
    state: Mutex<State>,
}

impl BluetoothDevice {
    /// `BluetoothDevice(device_info, last_discovered_time)`.
    pub fn new(device_info: DeviceInfo, last_discovered_time: Option<TimeTicks>) -> Self {
        Self {
            address: device_info.address,
            state: Mutex::new(State {
                name_for_display: device_info.name_for_display,
                last_discovered_time,
            }),
        }
    }

    /// The state, even if an earlier holder panicked.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `GetName()`.
    pub fn get_name(&self) -> String {
        self.state().name_for_display.clone()
    }

    /// `GetMacAddress()`.
    pub fn get_mac_address(&self) -> String {
        self.address.clone()
    }

    /// `GetLastDiscoveredTime()`.
    pub fn get_last_discovered_time(&self) -> Option<TimeTicks> {
        self.state().last_discovered_time
    }

    /// `ClearLastDiscoveredTime()`.
    pub fn clear_last_discovered_time(&self) {
        self.state().last_discovered_time = None;
    }

    /// `UpdateDevice(device_info, last_discovered_time)`. The address must be the
    /// address the device was made with.
    pub fn update_device(&self, device_info: DeviceInfo, last_discovered_time: Option<TimeTicks>) {
        debug_assert_eq!(self.address, device_info.address);
        let mut state = self.state();
        state.name_for_display = device_info.name_for_display;
        state.last_discovered_time = last_discovered_time;
    }
}
