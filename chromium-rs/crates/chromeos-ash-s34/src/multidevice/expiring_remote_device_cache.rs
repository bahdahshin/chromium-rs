// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/expiring_remote_device_cache.{h,cc}`.

use chromeos_ash_s32::remote_device_cache::{Factory, RemoteDeviceCache};
use chromeos_ash_s4::remote_device::{RemoteDevice, RemoteDeviceList};
use chromeos_ash_s4::remote_device_ref::{RemoteDeviceRef, RemoteDeviceRefList};
use std::collections::BTreeSet;

/// `ash::multidevice::ExpiringRemoteDeviceCache`.
///
/// Devices that were not in the last `set_remote_devices_and_invalidate_old_entries`
/// call (and were not added by `update_remote_device`) are expired: they are
/// not returned by `get_non_expired_remote_devices`.
pub struct ExpiringRemoteDeviceCache {
    /// `remote_device_cache_`: holds every device that was ever set.
    remote_device_cache: RemoteDeviceCache,
    /// `legacy_device_ids_from_last_set_call_`.
    legacy_device_ids_from_last_set_call: BTreeSet<String>,
    /// `instance_ids_from_last_set_call_`.
    instance_ids_from_last_set_call: BTreeSet<String>,
}

impl ExpiringRemoteDeviceCache {
    /// `ExpiringRemoteDeviceCache()`: uses the cache from `Factory::create`.
    pub fn new() -> Self {
        ExpiringRemoteDeviceCache {
            remote_device_cache: Factory::create(),
            legacy_device_ids_from_last_set_call: BTreeSet::new(),
            instance_ids_from_last_set_call: BTreeSet::new(),
        }
    }

    /// `SetRemoteDevicesAndInvalidateOldEntries`: stores `remote_devices` and
    /// marks every other device as expired.
    pub fn set_remote_devices_and_invalidate_old_entries(
        &mut self,
        remote_devices: &RemoteDeviceList,
    ) {
        self.remote_device_cache.set_remote_devices(remote_devices);

        self.legacy_device_ids_from_last_set_call.clear();
        self.instance_ids_from_last_set_call.clear();
        for device in remote_devices {
            self.remember_ids_from_last_set_call(device);
        }
    }

    /// `GetNonExpiredRemoteDevices`: the devices whose Instance ID or legacy
    /// device ID was in the last set call, in cache order.
    pub fn get_non_expired_remote_devices(&self) -> RemoteDeviceRefList {
        // Only add to the output list if the entry is not stale.
        self.remote_device_cache
            .get_remote_devices()
            .into_iter()
            .filter(|device| {
                (!device.instance_id().is_empty()
                    && self
                        .instance_ids_from_last_set_call
                        .contains(device.instance_id()))
                    || (!device.get_device_id().is_empty()
                        && self
                            .legacy_device_ids_from_last_set_call
                            .contains(&device.get_device_id()))
            })
            .collect()
    }

    /// `UpdateRemoteDevice`: adds or updates one device without marking any
    /// other device as stale.
    pub fn update_remote_device(&mut self, remote_device: &RemoteDevice) {
        self.remote_device_cache
            .set_remote_devices(&vec![remote_device.clone()]);
        self.remember_ids_from_last_set_call(remote_device);
    }

    /// `GetRemoteDevice`: looks up a device by Instance ID or legacy device ID.
    /// Returns the first device that matches either ID, or `None`.
    pub fn get_remote_device(
        &self,
        instance_id: Option<&str>,
        legacy_device_id: Option<&str>,
    ) -> Option<RemoteDeviceRef> {
        self.remote_device_cache
            .get_remote_device(instance_id, legacy_device_id)
    }

    /// `RememberIdsFromLastSetCall`.
    fn remember_ids_from_last_set_call(&mut self, device: &RemoteDevice) {
        if !device.instance_id.is_empty() {
            self.instance_ids_from_last_set_call
                .insert(device.instance_id.clone());
        }

        let legacy_device_id = device.get_device_id();
        if !legacy_device_id.is_empty() {
            self.legacy_device_ids_from_last_set_call
                .insert(legacy_device_id);
        }
    }
}

impl Default for ExpiringRemoteDeviceCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
