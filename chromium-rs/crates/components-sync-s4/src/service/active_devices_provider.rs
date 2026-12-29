// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/active_devices_provider.h`.

use components_sync_s1::engine::active_devices_invalidation_info::ActiveDevicesInvalidationInfo;

/// Gives the information about the active devices. A device is active if it
/// has DeviceInfo entries that are, typically, less than one day old, with a
/// margin of about half an hour.
pub trait ActiveDevicesProvider {
    /// Prepares the information for the next sync cycles about invalidations on
    /// other devices.
    fn calculate_invalidation_info(&self, local_cache_guid: &str) -> ActiveDevicesInvalidationInfo;

    /// Sets the callback that runs on each change in the device infos. It can
    /// run several times with the same number of active devices. The callback
    /// must be cleared before this object is destroyed.
    fn set_active_devices_changed_callback(&mut self, callback: Option<Box<dyn FnMut()>>);
}
