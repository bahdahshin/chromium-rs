// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/expiring_remote_device_cache_unittest.cc`.

use std::collections::BTreeMap;
use std::sync::Arc;

use chromeos_ash_s4::beacon_seed::BeaconSeed;
use chromeos_ash_s4::remote_device::{RemoteDevice, RemoteDeviceList};
use chromeos_ash_s4::remote_device_ref::{RemoteDeviceRef, RemoteDeviceRefList};
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{Time, TimeDelta};

use super::ExpiringRemoteDeviceCache;

/// `InstanceIdFromInt64`.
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

/// `CreateRemoteDeviceListForTest(count)`.
fn create_remote_device_list_for_test(count: usize) -> RemoteDeviceList {
    (0..count)
        .map(|i| {
            let mut remote_device = create_remote_device_for_test();
            remote_device.instance_id = instance_id_from_int64(i64::try_from(i).unwrap_or(0));
            remote_device.public_key = format!("publicKey{i}").into_bytes();
            remote_device
        })
        .collect()
}

fn sort_refs(refs: &mut RemoteDeviceRefList) {
    refs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

/// `ExpiringRemoteDeviceCacheTest::SetUp`: five devices, where devices 1 and 3 have
/// no Instance ID, so that they are found by their legacy device ID. Both lists are
/// sorted.
struct Fixture {
    cache: ExpiringRemoteDeviceCache,
    remote_device_list: RemoteDeviceList,
    remote_device_ref_list: RemoteDeviceRefList,
}

impl Fixture {
    fn new() -> Self {
        let mut remote_device_list = create_remote_device_list_for_test(5);
        remote_device_list[1].instance_id.clear();
        remote_device_list[3].instance_id.clear();
        // The references are made after the Instance IDs are cleared, so that the
        // references have the same content as the devices.
        let mut remote_device_ref_list: RemoteDeviceRefList = remote_device_list
            .iter()
            .map(|device| RemoteDeviceRef::new(Arc::new(device.clone())))
            .collect();

        remote_device_list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sort_refs(&mut remote_device_ref_list);

        Fixture {
            cache: ExpiringRemoteDeviceCache::new(),
            remote_device_list,
            remote_device_ref_list,
        }
    }

    /// `VerifyCacheRemoteDevices`: the non-expired devices, sorted, are the expected
    /// ones.
    fn verify_cache_remote_devices(&self, expected: &RemoteDeviceRefList) {
        let mut actual = self.cache.get_non_expired_remote_devices();
        sort_refs(&mut actual);
        assert_eq!(expected, &actual);
    }
}

#[test]
fn test_set_remote_devices_remote_device_refs_removed() {
    let mut f = Fixture::new();
    f.cache
        .set_remote_devices_and_invalidate_old_entries(&f.remote_device_list);
    f.verify_cache_remote_devices(&f.remote_device_ref_list.clone());

    f.cache
        .set_remote_devices_and_invalidate_old_entries(&Vec::new());
    f.verify_cache_remote_devices(&Vec::new());
}

#[test]
fn test_set_remote_devices_device_removed_and_added_back() {
    let mut f = Fixture::new();
    f.cache
        .set_remote_devices_and_invalidate_old_entries(&f.remote_device_list);
    f.cache
        .set_remote_devices_and_invalidate_old_entries(&Vec::new());
    f.cache
        .set_remote_devices_and_invalidate_old_entries(&f.remote_device_list);
    f.verify_cache_remote_devices(&f.remote_device_ref_list.clone());
}

#[test]
fn test_update_remote_device() {
    let mut f = Fixture::new();
    f.cache
        .set_remote_devices_and_invalidate_old_entries(&f.remote_device_list);
    f.verify_cache_remote_devices(&f.remote_device_ref_list.clone());

    let device = f.remote_device_list[0].clone();
    f.cache.update_remote_device(&device);
    f.verify_cache_remote_devices(&f.remote_device_ref_list.clone());
}
