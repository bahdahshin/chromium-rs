// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/remote_device_cache.{h,cc}`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromeos_ash_s1::pa_log;
use chromeos_ash_s4::remote_device::RemoteDeviceList;
use chromeos_ash_s4::remote_device_ref::{
    RemoteDeviceRef, RemoteDeviceRefList, SharedRemoteDevice,
};

/// `RemoteDeviceCache::Factory::CreateInstance`. A test replaces
/// [`Factory::create`] with its own instance by installing one of these.
pub trait CreateInstance {
    /// Makes the cache that [`Factory::create`] returns.
    fn create_instance(&self) -> RemoteDeviceCache;
}

thread_local! {
    /// `RemoteDeviceCache::Factory::test_factory_`. It is per thread, so that
    /// tests on several threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn CreateInstance>>> = const { RefCell::new(None) };
}

/// `RemoteDeviceCache::Factory`: makes the caches. The static functions of the
/// C++ class are the associated functions here.
pub struct Factory;

impl Factory {
    /// `Create()`: the cache from the test factory when one is set, else a new
    /// empty cache.
    pub fn create() -> RemoteDeviceCache {
        let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
        match test_factory {
            Some(factory) => factory.create_instance(),
            None => RemoteDeviceCache::new(),
        }
    }

    /// `SetFactoryForTesting`. `None` removes the test factory.
    pub fn set_factory_for_testing(test_factory: Option<Rc<dyn CreateInstance>>) {
        TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
    }
}

/// `ash::multidevice::RemoteDeviceCache`: the devices of the user's account.
/// Devices are never removed, so that the references that clients hold stay
/// valid.
#[derive(Debug, Default)]
pub struct RemoteDeviceCache {
    cached_remote_devices: Vec<Arc<SharedRemoteDevice>>,
}

impl RemoteDeviceCache {
    /// The constructor of the C++ class, which is private: [`Factory::create`]
    /// makes the caches.
    fn new() -> Self {
        Self::default()
    }

    /// `SetRemoteDevices`: adds or updates the devices. A device is updated
    /// only when the cache has an entry with the same Instance ID.
    pub fn set_remote_devices(&mut self, remote_devices: &RemoteDeviceList) {
        for remote_device in remote_devices {
            let legacy_device_id = remote_device.get_device_id();
            if remote_device.instance_id.is_empty() && legacy_device_id.is_empty() {
                pa_log!(
                    Error,
                    "Cannot add RemoteDevice with missing Instance ID and legacy device ID to cache."
                );
                continue;
            }

            // In b/365603789 there is an issue that multiple instance_ids are
            // generated for same device because of GCM registration. Although
            // the issue is being fixed, some users already encounter the issue
            // and had multiple instance id generated and stroed. Only update
            // entries if instance_ids are the same to prevent cached device
            // being replaced and caused chromebook marked as unsupported for
            // MultiDeviceFeatureSuite.
            let cached_index = self.find_index(
                Some(remote_device.instance_id.as_str()),
                Some(legacy_device_id.as_str()),
            );
            match cached_index {
                Some(index)
                    if self.cached_remote_devices[index].latest().instance_id
                        == remote_device.instance_id =>
                {
                    // Keep the same shared device, and update it. The
                    // `RemoteDeviceRef`s of the clients see the update.
                    self.cached_remote_devices[index].update(remote_device.clone());
                }
                _ => self
                    .cached_remote_devices
                    .push(Arc::new(SharedRemoteDevice::new(Arc::new(
                        remote_device.clone(),
                    )))),
            }
        }
        // Devices that are not in `remote_devices` stay in the cache, so that
        // clients do not use stale references.
    }

    /// `GetRemoteDevices`: references to all the devices, in cache order.
    pub fn get_remote_devices(&self) -> RemoteDeviceRefList {
        self.cached_remote_devices
            .iter()
            .map(|device| RemoteDeviceRef::from_shared(device.clone()))
            .collect()
    }

    /// `GetRemoteDevice`: the first device that has `instance_id` or
    /// `legacy_device_id`. Returns `None` if there is no such device. An empty
    /// ID is never a match.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if neither ID is given (`DCHECK`).
    pub fn get_remote_device(
        &self,
        instance_id: Option<&str>,
        legacy_device_id: Option<&str>,
    ) -> Option<RemoteDeviceRef> {
        debug_assert!(
            instance_id.is_some_and(|id| !id.is_empty())
                || legacy_device_id.is_some_and(|id| !id.is_empty())
        );
        self.get_remote_device_from_cache(instance_id, legacy_device_id)
            .map(RemoteDeviceRef::from_shared)
    }

    /// `GetRemoteDeviceFromCache`.
    fn get_remote_device_from_cache(
        &self,
        instance_id: Option<&str>,
        legacy_device_id: Option<&str>,
    ) -> Option<Arc<SharedRemoteDevice>> {
        self.find_index(instance_id, legacy_device_id)
            .map(|index| self.cached_remote_devices[index].clone())
    }

    /// The position of the first cached device with `instance_id` or
    /// `legacy_device_id`. An empty ID is never a match.
    fn find_index(
        &self,
        instance_id: Option<&str>,
        legacy_device_id: Option<&str>,
    ) -> Option<usize> {
        let instance_id = instance_id.filter(|id| !id.is_empty());
        let legacy_device_id = legacy_device_id.filter(|id| !id.is_empty());
        self.cached_remote_devices.iter().position(|cached_device| {
            let cached_device = cached_device.latest();
            instance_id.is_some_and(|id| cached_device.instance_id == id)
                || legacy_device_id.is_some_and(|id| cached_device.get_device_id() == id)
        })
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `remote_device_cache_unittest.cc`, with the devices of
    //! `remote_device_test_util.cc`: `CreateRemoteDeviceForTest` and
    //! `CreateRemoteDeviceListForTest`.

    use std::collections::BTreeMap;

    use chromeos_ash_s4::beacon_seed::BeaconSeed;
    use chromeos_ash_s4::remote_device::RemoteDevice;
    use chromeos_ash_s4::software_feature::SoftwareFeature;
    use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
    use chromium_base::strings::base64url_encode;
    use chromium_base::time::{Time, TimeDelta};

    use super::*;

    /// `InstanceIdFromInt64(number)`: the URL-safe base64 of the big-endian
    /// bytes of `number`, without padding. The first four bits become 0x7, as
    /// Instance IDs require.
    fn instance_id_from_int64(number: i64) -> String {
        let mut bytes = number.to_be_bytes();
        bytes[0] &= 0x0f;
        bytes[0] |= 0x70;
        base64url_encode(&bytes, false)
    }

    /// `CreateRemoteDeviceForTest()`: the default test device.
    fn create_remote_device_for_test() -> RemoteDevice {
        let software_features = BTreeMap::from([
            (
                SoftwareFeature::SmartLockHost,
                SoftwareFeatureState::Enabled,
            ),
            (
                SoftwareFeature::InstantTetheringHost,
                SoftwareFeatureState::Supported,
            ),
        ]);
        RemoteDevice {
            user_email: "example@gmail.com".to_owned(),
            instance_id: instance_id_from_int64(0),
            name: "remote device".to_owned(),
            pii_free_name: "no-pii device".to_owned(),
            public_key: b"public key".to_vec(),
            persistent_symmetric_key: b"remote device psk".to_vec(),
            last_update_time_millis: 0,
            software_features,
            beacon_seeds: vec![BeaconSeed::new(
                b"beacon seed data".to_vec(),
                Time::UNIX_EPOCH + TimeDelta::from_millis(100),
                Time::UNIX_EPOCH + TimeDelta::from_millis(200),
            )],
            bluetooth_public_address: "01:23:45:67:89:AB".to_owned(),
        }
    }

    /// `CreateRemoteDeviceListForTest(count)`: the default device, with the
    /// Instance ID and public key of each index.
    fn create_remote_device_list_for_test(count: u8) -> RemoteDeviceList {
        (0..count)
            .map(|i| {
                let mut remote_device = create_remote_device_for_test();
                remote_device.instance_id = instance_id_from_int64(i64::from(i));
                remote_device.public_key = format!("publicKey{i}").into_bytes();
                remote_device
            })
            .collect()
    }

    /// `CreateRemoteDeviceRefListForTest(count)`: the references to the devices
    /// of [`create_remote_device_list_for_test`].
    fn create_remote_device_ref_list_for_test(count: u8) -> Vec<RemoteDeviceRef> {
        create_remote_device_list_for_test(count)
            .into_iter()
            .map(|device| RemoteDeviceRef::new(Arc::new(device)))
            .collect()
    }

    /// The cache of the test, from the factory of this thread.
    fn create_cache() -> RemoteDeviceCache {
        Factory::create()
    }

    /// `VerifyCacheRemoteDevices`: the cache holds `expected`, in `<` order.
    fn verify_cache_remote_devices(cache: &RemoteDeviceCache, expected: &[RemoteDeviceRef]) {
        let mut remote_device_ref_list = cache.get_remote_devices();
        remote_device_ref_list.sort_by(|device_1, device_2| {
            device_1
                .partial_cmp(device_2)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        assert_eq!(expected, remote_device_ref_list.as_slice());
    }

    #[test]
    fn test_no_remote_devices() {
        let cache = create_cache();
        verify_cache_remote_devices(&cache, &[]);
        let expected = create_remote_device_ref_list_for_test(5);
        assert_eq!(
            cache.get_remote_device(
                Some(expected[0].instance_id()),
                Some(expected[0].get_device_id().as_str())
            ),
            None
        );
    }

    #[test]
    fn test_set_and_get_remote_devices() {
        let mut cache = create_cache();
        let list = create_remote_device_list_for_test(5);
        let expected = create_remote_device_ref_list_for_test(5);
        cache.set_remote_devices(&list);
        verify_cache_remote_devices(&cache, &expected);
        assert_eq!(
            Some(expected[0].clone()),
            cache.get_remote_device(
                Some(expected[0].instance_id()),
                Some(expected[0].get_device_id().as_str())
            )
        );
    }

    #[test]
    fn test_set_and_get_remote_devices_lookup_by_instance_id_or_public_key() {
        let mut cache = create_cache();
        let mut list = create_remote_device_list_for_test(5);
        list[0].instance_id.clear();
        list[1].public_key.clear();
        cache.set_remote_devices(&list);

        // The expected references are the devices with the same changes.
        let expected: Vec<RemoteDeviceRef> = list
            .iter()
            .map(|device| RemoteDeviceRef::new(Arc::new(device.clone())))
            .collect();
        verify_cache_remote_devices(&cache, &expected);

        // A device without an Instance ID is found by its device ID.
        assert_eq!(
            Some(expected[0].clone()),
            cache.get_remote_device(None, Some(expected[0].get_device_id().as_str()))
        );
        // A device without a public key is found by its Instance ID.
        assert_eq!(
            Some(expected[1].clone()),
            cache.get_remote_device(Some(expected[1].instance_id()), None)
        );
        assert_eq!(
            Some(expected[2].clone()),
            cache.get_remote_device(None, Some(expected[2].get_device_id().as_str()))
        );
        assert_eq!(
            Some(expected[2].clone()),
            cache.get_remote_device(Some(expected[2].instance_id()), None)
        );
    }

    #[test]
    fn test_set_remote_devices_remote_device_refs_remain_valid_after_cache_removal() {
        let mut cache = create_cache();
        let expected = create_remote_device_ref_list_for_test(5);
        cache.set_remote_devices(&create_remote_device_list_for_test(5));
        verify_cache_remote_devices(&cache, &expected);

        // Setting an empty list does not remove the devices from the cache.
        cache.set_remote_devices(&RemoteDeviceList::new());
        verify_cache_remote_devices(&cache, &expected);
    }

    #[test]
    fn test_set_remote_devices_remote_device_refs_remain_valid_after_valid_cache_update() {
        let mut cache = create_cache();
        // Store the device with a last update time of 1000.
        let mut remote_device = create_remote_device_for_test();
        remote_device.last_update_time_millis = 1000;
        cache.set_remote_devices(&vec![remote_device.clone()]);

        let remote_device_ref = cache
            .get_remote_device(
                Some(&remote_device.instance_id),
                Some(&remote_device.get_device_id()),
            )
            .expect("the device is in the cache");
        assert_eq!(remote_device.name, remote_device_ref.name());

        // The reference sees the new name.
        remote_device.name = "new name".to_owned();
        remote_device.last_update_time_millis = 2000;
        cache.set_remote_devices(&vec![remote_device.clone()]);
        assert_eq!(remote_device.name, remote_device_ref.name());
        assert_eq!(2000, remote_device_ref.last_update_time_millis());
        assert_eq!(cache.get_remote_devices().len(), 1);
    }

    #[test]
    fn test_set_remote_devices_devices_sharing_same_instance_id() {
        let mut cache = create_cache();
        let mut remote_device = create_remote_device_for_test();
        let list: RemoteDeviceList = vec![remote_device.clone()];
        cache.set_remote_devices(&list);
        assert_eq!(cache.get_remote_devices().len(), 1);

        // Update the Instance ID but keep the device ID unchanged. A new entry is
        // added.
        remote_device.instance_id = "rAnDOMiNStanceID".to_owned();
        let list: RemoteDeviceList = vec![remote_device];
        cache.set_remote_devices(&list);
        assert_eq!(cache.get_remote_devices().len(), 2);
    }
}
