// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_info_tracker.h`. The class is an
//! interface, so it is a trait, with the `DeviceInfo` of
//! `components/sync_device_info/device_info.h`.

use std::collections::HashMap;

use components_sync_device_info_s1::device_info::{DeviceInfo, FormFactor};

/// `syncer::DeviceInfoTracker::Observer`.
pub trait DeviceInfoTrackerObserver {
    /// `OnDeviceInfoChange()`. Called on any change in the device info list.
    fn on_device_info_change(&self);
}

/// `syncer::DeviceInfoTracker`.
pub trait DeviceInfoTracker {
    /// `IsSyncing()`: whether the DeviceInfo datatype is enabled and syncing.
    fn is_syncing(&self) -> bool;

    /// `GetChromeDeviceInfo()`. `None` if no Chrome device with `client_id`
    /// has been synced.
    fn get_chrome_device_info(&self, client_id: &[u8]) -> Option<&DeviceInfo>;

    /// `GetAllDeviceInfo()`, including the local device.
    fn get_all_device_info(&self) -> Vec<&DeviceInfo>;

    /// `GetAllChromeDeviceInfo()`.
    fn get_all_chrome_device_info(&self) -> Vec<&DeviceInfo>;

    /// `AddObserver()`. The observer is not owned, and it must stay valid
    /// until `remove_observer()` is called.
    fn add_observer(&self, observer: &dyn DeviceInfoTrackerObserver);

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &dyn DeviceInfoTrackerObserver);

    /// `CountActiveDevicesByType()`: the count of active devices per form
    /// factor, an upper bound per type.
    fn count_active_devices_by_type(&self) -> HashMap<FormFactor, i32>;

    /// `ForcePulseForTest()`.
    fn force_pulse_for_test(&self);

    /// `IsRecentLocalCacheGuid()`: whether `cache_guid` is the cache GUID of
    /// this device or was a recently used one.
    fn is_recent_local_cache_guid(&self, cache_guid: &[u8]) -> bool;
}
