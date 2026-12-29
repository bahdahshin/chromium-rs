// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/remote_device_ref.h` and `.cc`.
//!
//! The metadata of a device is shared. Each [`RemoteDeviceRef`] is a cheap
//! handle to one [`SharedRemoteDevice`], so that an update of the shared device
//! reaches every reference to it.

use std::cmp::Ordering;
use std::sync::{Arc, OnceLock};

use crate::beacon_seed::BeaconSeed;
use crate::remote_device::RemoteDevice;
use crate::software_feature::SoftwareFeature;
use crate::software_feature_state::SoftwareFeatureState;

/// The `std::shared_ptr<RemoteDevice>` of the C++: a device that several
/// references share, and that can be updated while they exist.
///
/// The versions of the device form a chain. An update appends a version, and
/// [`Self::latest`] gives the last one, so that the getters of
/// [`RemoteDeviceRef`] can return plain references. An update that changes
/// nothing appends nothing. Old versions live as long as the shared device.
#[derive(Debug)]
pub struct SharedRemoteDevice {
    device: Arc<RemoteDevice>,
    next: OnceLock<Arc<SharedRemoteDevice>>,
}

impl SharedRemoteDevice {
    /// A shared device whose first version is `device`.
    pub fn new(device: Arc<RemoteDevice>) -> Self {
        Self {
            device,
            next: OnceLock::new(),
        }
    }

    fn last(&self) -> &SharedRemoteDevice {
        let mut current = self;
        while let Some(next) = current.next.get() {
            current = next;
        }
        current
    }

    /// The device as it is now.
    pub fn latest(&self) -> &RemoteDevice {
        &self.last().device
    }

    /// `*shared_device = device`.
    pub fn update(&self, device: RemoteDevice) {
        if *self.latest() == device {
            return;
        }
        let mut version = Arc::new(SharedRemoteDevice::new(Arc::new(device)));
        // Another thread may append first. Then this version follows that one.
        while let Err(rejected) = self.last().next.set(version) {
            version = rejected;
        }
    }
}

impl Drop for SharedRemoteDevice {
    /// Frees the versions one after the other, not recursively.
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(version) = next {
            next = Arc::into_inner(version).and_then(|mut version| version.next.take());
        }
    }
}

/// Device metadata that is shared between clients. Pass it by value.
///
/// The C++ constructor is private, for friends such as `RemoteDeviceCache`.
/// The friends are not in this crate, so the constructor and
/// [`Self::get_remote_device`] are public here.
#[derive(Clone, Debug)]
pub struct RemoteDeviceRef {
    remote_device: Arc<SharedRemoteDevice>,
}

/// `RemoteDeviceRefList`.
pub type RemoteDeviceRefList = Vec<RemoteDeviceRef>;

impl RemoteDeviceRef {
    /// `TruncateDeviceIdForLogs()`: a short form of a device ID for logs.
    /// Device IDs are base64, so they are ASCII, and the cut is made by byte, as
    /// in C++. The ID is not unique, so it is only for logs.
    pub fn truncate_device_id_for_logs(full_id: &str) -> String {
        if full_id.len() <= 10 {
            return full_id.to_string();
        }
        let bytes = full_id.as_bytes();
        let head = String::from_utf8_lossy(&bytes[..5]);
        let tail = String::from_utf8_lossy(&bytes[bytes.len() - 5..]);
        format!("{head}...{tail}")
    }

    /// A reference to a device that nobody updates.
    pub fn new(remote_device: Arc<RemoteDevice>) -> Self {
        Self::from_shared(Arc::new(SharedRemoteDevice::new(remote_device)))
    }

    /// The constructor from a shared device. The reference sees its updates.
    pub fn from_shared(remote_device: Arc<SharedRemoteDevice>) -> Self {
        Self { remote_device }
    }

    /// `user_email()`.
    pub fn user_email(&self) -> &str {
        &self.remote_device.latest().user_email
    }

    /// `instance_id()`.
    pub fn instance_id(&self) -> &str {
        &self.remote_device.latest().instance_id
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.remote_device.latest().name
    }

    /// `pii_free_name()`.
    pub fn pii_free_name(&self) -> &str {
        &self.remote_device.latest().pii_free_name
    }

    /// `public_key()`.
    pub fn public_key(&self) -> &[u8] {
        &self.remote_device.latest().public_key
    }

    /// `persistent_symmetric_key()`.
    pub fn persistent_symmetric_key(&self) -> &[u8] {
        &self.remote_device.latest().persistent_symmetric_key
    }

    /// `last_update_time_millis()`.
    pub fn last_update_time_millis(&self) -> i64 {
        self.remote_device.latest().last_update_time_millis
    }

    /// `beacon_seeds()`.
    pub fn beacon_seeds(&self) -> &[BeaconSeed] {
        &self.remote_device.latest().beacon_seeds
    }

    /// `bluetooth_public_address()`.
    pub fn bluetooth_public_address(&self) -> &str {
        &self.remote_device.latest().bluetooth_public_address
    }

    /// `GetDeviceId()`.
    pub fn get_device_id(&self) -> String {
        self.remote_device.latest().get_device_id()
    }

    /// `GetSoftwareFeatureState()`. A feature that the device does not list is
    /// `NotSupported`.
    pub fn get_software_feature_state(
        &self,
        software_feature: SoftwareFeature,
    ) -> SoftwareFeatureState {
        self.remote_device
            .latest()
            .software_features
            .get(&software_feature)
            .copied()
            .unwrap_or(SoftwareFeatureState::NotSupported)
    }

    /// `GetTruncatedDeviceIdForLogs()`.
    pub fn get_truncated_device_id_for_logs(&self) -> String {
        Self::truncate_device_id_for_logs(&self.get_device_id())
    }

    /// `GetInstanceIdDeviceIdForLogs()`: for logs only. A missing ID is shown
    /// as "[empty]".
    pub fn get_instance_id_device_id_for_logs(&self) -> String {
        let instance_id = if self.instance_id().is_empty() {
            "[empty]".to_string()
        } else {
            self.instance_id().to_string()
        };
        let truncated = self.get_truncated_device_id_for_logs();
        let device_id = if truncated.is_empty() {
            "[empty]".to_string()
        } else {
            truncated
        };
        format!("{{Instance ID: {instance_id}, Device ID: {device_id}}}")
    }

    /// `GetRemoteDevice()`: the device itself, for Mojo APIs.
    pub fn get_remote_device(&self) -> &RemoteDevice {
        self.remote_device.latest()
    }
}

impl PartialEq for RemoteDeviceRef {
    fn eq(&self, other: &Self) -> bool {
        self.remote_device.latest() == other.remote_device.latest()
    }
}

impl PartialOrd for RemoteDeviceRef {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.remote_device
            .latest()
            .partial_cmp(other.remote_device.latest())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const FAKE_BLUETOOTH_PUBLIC_ADDRESS: &str = "01:23:45:67:89:AB";

    fn fake_remote_device() -> Arc<RemoteDevice> {
        let mut software_features = BTreeMap::new();
        software_features.insert(
            SoftwareFeature::BetterTogetherClient,
            SoftwareFeatureState::Supported,
        );
        software_features.insert(
            SoftwareFeature::BetterTogetherHost,
            SoftwareFeatureState::Enabled,
        );
        Arc::new(RemoteDevice {
            user_email: "user_email".to_string(),
            instance_id: "instance_id".to_string(),
            name: "name".to_string(),
            pii_free_name: "pii_free_name".to_string(),
            public_key: b"public_key".to_vec(),
            persistent_symmetric_key: b"persistent_symmetric_key".to_vec(),
            last_update_time_millis: 42000,
            software_features,
            beacon_seeds: vec![BeaconSeed::default(), BeaconSeed::default()],
            bluetooth_public_address: FAKE_BLUETOOTH_PUBLIC_ADDRESS.to_string(),
        })
    }

    #[test]
    fn test_fields() {
        let remote_device = fake_remote_device();
        let remote_device_ref = RemoteDeviceRef::new(remote_device.clone());
        assert_eq!(remote_device.user_email, remote_device_ref.user_email());
        assert_eq!(remote_device.instance_id, remote_device_ref.instance_id());
        assert_eq!(remote_device.name, remote_device_ref.name());
        assert_eq!(
            remote_device.pii_free_name,
            remote_device_ref.pii_free_name()
        );
        assert_eq!(remote_device.public_key, remote_device_ref.public_key());
        assert_eq!(
            remote_device.persistent_symmetric_key,
            remote_device_ref.persistent_symmetric_key()
        );
        assert_eq!(
            remote_device.last_update_time_millis,
            remote_device_ref.last_update_time_millis()
        );
        assert!(std::ptr::eq(
            remote_device.beacon_seeds.as_slice(),
            remote_device_ref.beacon_seeds()
        ));
        assert_eq!(
            FAKE_BLUETOOTH_PUBLIC_ADDRESS,
            remote_device_ref.bluetooth_public_address()
        );
        assert_eq!(
            SoftwareFeatureState::NotSupported,
            remote_device_ref.get_software_feature_state(SoftwareFeature::InstantTetheringClient)
        );
        assert_eq!(
            SoftwareFeatureState::Supported,
            remote_device_ref.get_software_feature_state(SoftwareFeature::BetterTogetherClient)
        );
        assert_eq!(
            SoftwareFeatureState::Enabled,
            remote_device_ref.get_software_feature_state(SoftwareFeature::BetterTogetherHost)
        );
        assert_eq!(
            remote_device.get_device_id(),
            remote_device_ref.get_device_id()
        );
        assert_eq!(
            RemoteDeviceRef::truncate_device_id_for_logs(&remote_device.get_device_id()),
            remote_device_ref.get_truncated_device_id_for_logs()
        );
    }

    #[test]
    fn test_copy_and_assign() {
        let remote_device_ref_1 = RemoteDeviceRef::new(fake_remote_device());
        let remote_device_ref_2 = remote_device_ref_1.clone();
        assert_eq!(remote_device_ref_2, remote_device_ref_1);
        let remote_device_ref_3 = remote_device_ref_1.clone();
        assert_eq!(remote_device_ref_3, remote_device_ref_1);
    }

    #[test]
    fn logs_use_placeholders_for_empty_ids() {
        let mut device = (*fake_remote_device()).clone();
        device.instance_id.clear();
        device.public_key.clear();
        let device_ref = RemoteDeviceRef::new(Arc::new(device));
        assert_eq!(
            device_ref.get_instance_id_device_id_for_logs(),
            "{Instance ID: [empty], Device ID: [empty]}"
        );
    }
}
