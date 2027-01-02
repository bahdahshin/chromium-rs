// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/bluetooth_helper.{h,cc}`.
//!
//! `BluetoothHelper` is an interface. The implementations of the C++ are in
//! classes of other slices, so the pure virtual methods are the trait
//! [`BluetoothHelper`]. Its method [`BluetoothHelper::identify_remote_device`] is
//! the non-virtual logic of the C++ class, which is a default method here.
//!
//! Differences from the C++: the service data of an advertisement is bytes,
//! and it is a `&[u8]`. The C++ `NOTREACHED` is not a process end here: when the
//! identified device is not in the set, the result is `None`.

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s43::data_with_timestamp::DataWithTimestamp;
use chromeos_ash_s43::device_id_pair::{DeviceIdPair, DeviceIdPairSet};

/// `BluetoothHelper::DeviceWithBackgroundBool`: a device, and whether it was
/// identified through the background advertisement scheme.
pub type DeviceWithBackgroundBool = (RemoteDeviceRef, bool);

/// `BluetoothHelper`.
pub trait BluetoothHelper {
    /// `GenerateForegroundAdvertisement`: the service data of a foreground BLE
    /// advertisement from the local device to the remote device of
    /// `device_id_pair`. `None` if no service data can be generated.
    fn generate_foreground_advertisement(
        &self,
        device_id_pair: &DeviceIdPair,
    ) -> Option<DataWithTimestamp>;

    /// `GetBluetoothPublicAddress`. The empty string when there is no known
    /// public address.
    fn get_bluetooth_public_address(&self, device_id: &str) -> String;

    /// `ExpectedServiceDataToString`: the expected service data of the device IDs,
    /// for the logs.
    fn expected_service_data_to_string(&self, device_id_pair_set: &DeviceIdPairSet) -> String;

    /// `PerformIdentifyRemoteDevice`: the device that produced the advertisement
    /// with `service_data`, if there is one.
    fn perform_identify_remote_device(
        &self,
        service_data: &[u8],
        device_id_pair_set: &DeviceIdPairSet,
    ) -> Option<DeviceWithBackgroundBool>;

    /// `IdentifyRemoteDevice`: the device of `perform_identify_remote_device`,
    /// if its ID is the remote device ID of one of the pairs. `None` otherwise.
    fn identify_remote_device(
        &self,
        service_data: &[u8],
        device_id_pair_set: &DeviceIdPairSet,
    ) -> Option<DeviceWithBackgroundBool> {
        let potential_device_with_background_bool =
            self.perform_identify_remote_device(service_data, device_id_pair_set)?;
        let remote_device_id = potential_device_with_background_bool.0.get_device_id();
        let is_in_set = device_id_pair_set
            .iter()
            .any(|device_id_pair| device_id_pair.remote_device_id() == remote_device_id);
        is_in_set.then_some(potential_device_with_background_bool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use chromeos_ash_s4::beacon_seed::BeaconSeed;
    use chromeos_ash_s4::remote_device::RemoteDevice;
    use chromeos_ash_s4::software_feature::SoftwareFeature;
    use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
    use chromium_base::strings::base64url_encode;
    use chromium_base::time::{Time, TimeDelta};

    /// A device with the Instance ID `instance_id` and the public key `key`.
    fn device(instance_id: &str, key: &[u8]) -> RemoteDevice {
        let mut software_features = BTreeMap::new();
        software_features.insert(
            SoftwareFeature::SmartLockHost,
            SoftwareFeatureState::Enabled,
        );
        RemoteDevice {
            user_email: "example@gmail.com".to_owned(),
            instance_id: instance_id.to_owned(),
            name: "remote device".to_owned(),
            pii_free_name: "no-pii device".to_owned(),
            public_key: key.to_vec(),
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

    /// A helper whose identification gives `identified` and records the
    /// service data it was asked about.
    struct FakeBluetoothHelper {
        identified: Option<DeviceWithBackgroundBool>,
        asked_service_data: RefCell<Vec<Vec<u8>>>,
    }

    impl FakeBluetoothHelper {
        fn new(identified: Option<DeviceWithBackgroundBool>) -> Self {
            Self {
                identified,
                asked_service_data: RefCell::new(Vec::new()),
            }
        }
    }

    impl BluetoothHelper for FakeBluetoothHelper {
        fn generate_foreground_advertisement(
            &self,
            _device_id_pair: &DeviceIdPair,
        ) -> Option<DataWithTimestamp> {
            None
        }

        fn get_bluetooth_public_address(&self, _device_id: &str) -> String {
            String::new()
        }

        fn expected_service_data_to_string(&self, _set: &DeviceIdPairSet) -> String {
            String::new()
        }

        fn perform_identify_remote_device(
            &self,
            service_data: &[u8],
            _device_id_pair_set: &DeviceIdPairSet,
        ) -> Option<DeviceWithBackgroundBool> {
            self.asked_service_data
                .borrow_mut()
                .push(service_data.to_vec());
            self.identified.clone()
        }
    }

    #[test]
    fn identifies_a_device_of_the_set() {
        let remote = RemoteDeviceRef::new(Arc::new(device(
            &base64url_encode(b"instance", false),
            b"public key",
        )));
        let remote_id = remote.get_device_id();
        let set: DeviceIdPairSet = [DeviceIdPair::new(remote_id.clone(), "local")]
            .into_iter()
            .collect();
        let helper = FakeBluetoothHelper::new(Some((remote.clone(), true)));

        let identified = helper.identify_remote_device(b"\x00\xff service", &set);
        assert_eq!(Some((remote, true)), identified);
        assert_eq!(
            vec![b"\x00\xff service".to_vec()],
            *helper.asked_service_data.borrow()
        );
    }

    #[test]
    fn nothing_is_identified_without_a_device() {
        let set: DeviceIdPairSet = [DeviceIdPair::new("remote", "local")].into_iter().collect();
        let helper = FakeBluetoothHelper::new(None);
        assert_eq!(None, helper.identify_remote_device(b"data", &set));
    }

    #[test]
    fn a_device_outside_the_set_is_not_identified() {
        let remote = RemoteDeviceRef::new(Arc::new(device(
            &base64url_encode(b"instance", false),
            b"public key",
        )));
        let set: DeviceIdPairSet = [DeviceIdPair::new("some other device", "local")]
            .into_iter()
            .collect();
        let helper = FakeBluetoothHelper::new(Some((remote, false)));
        assert_eq!(None, helper.identify_remote_device(b"data", &set));
    }
}
