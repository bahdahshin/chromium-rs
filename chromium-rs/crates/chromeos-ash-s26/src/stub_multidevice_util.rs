// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/stub_multidevice_util.{h,cc}`.
//!
//! The C++ caches each stub device in a `base::NoDestructor` on the first call.
//! Here each call builds a new value. The values are the same, except for
//! [`create_stub_client_computer`], which reads the feature flags on each call
//! instead of only the first one.

use std::collections::BTreeMap;

use ash_constants_s1::ash_features::is_phone_hub_enabled;
use chromeos_ash_s16::sys_info::is_running_on_chrome_os;
use chromeos_ash_s4::beacon_seed::BeaconSeed;
use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};

/// `kStubDeviceUserId`.
const STUB_DEVICE_USER_ID: &str = "example@gmail.com";
/// `kStubDevicePiiFreeName`.
const STUB_DEVICE_PII_FREE_NAME: &str = "no-pii device";
/// `kStubDevicePSK`.
const STUB_DEVICE_PSK: &[u8] = b"remote device psk";
/// `kStubDeviceLastUpdateTimeMillis`.
const STUB_DEVICE_LAST_UPDATE_TIME_MILLIS: i64 = 0;
/// `kBeaconSeedData`.
const BEACON_SEED_DATA: &[u8] = b"beacon seed data";
/// `kBeaconSeedStartTimeMillis`.
const BEACON_SEED_START_TIME_MILLIS: i64 = 100;
/// `kBeaconSeedEndTimeMillis`.
const BEACON_SEED_END_TIME_MILLIS: i64 = 200;

/// `kStubHostPhoneName`.
pub const STUB_HOST_PHONE_NAME: &str = "Fake Phone";
/// `kStubClientComputerName`.
pub const STUB_CLIENT_COMPUTER_NAME: &str = "Fake Computer";
/// `kStubHostPhoneInstanceId`.
pub const STUB_HOST_PHONE_INSTANCE_ID: &str = "1234";
/// `kStubClientComputerInstanceId`.
pub const STUB_CLIENT_COMPUTER_INSTANCE_ID: &str = "5678";
/// `kStubHostPhonePublicKey`.
pub const STUB_HOST_PHONE_PUBLIC_KEY: &[u8] = b"public key phone";
/// `kStubClientComputerPublicKey`.
pub const STUB_CLIENT_COMPUTER_PUBLIC_KEY: &[u8] = b"public key computer";
/// `kStubDeviceBluetoothPublicAddress`.
pub const STUB_DEVICE_BLUETOOTH_PUBLIC_ADDRESS: &str = "01:23:45:67:89:AB";

/// The one beacon seed that both stub devices have.
fn stub_beacon_seeds() -> Vec<BeaconSeed> {
    vec![BeaconSeed::new(
        BEACON_SEED_DATA.to_vec(),
        Time::UNIX_EPOCH + TimeDelta::from_millis(BEACON_SEED_START_TIME_MILLIS),
        Time::UNIX_EPOCH + TimeDelta::from_millis(BEACON_SEED_END_TIME_MILLIS),
    )]
}

/// `CreateStubHostPhone`: a fake host phone with all host features enabled.
pub fn create_stub_host_phone() -> RemoteDevice {
    // The stub host phone has all host features enabled.
    let software_features: BTreeMap<SoftwareFeature, SoftwareFeatureState> = [
        SoftwareFeature::BetterTogetherHost,
        SoftwareFeature::SmartLockHost,
        SoftwareFeature::InstantTetheringHost,
        SoftwareFeature::MessagesForWebHost,
        SoftwareFeature::PhoneHubHost,
        SoftwareFeature::WifiSyncHost,
        SoftwareFeature::EcheHost,
        SoftwareFeature::PhoneHubCameraRollHost,
    ]
    .into_iter()
    .map(|feature| (feature, SoftwareFeatureState::Enabled))
    .collect();

    RemoteDevice {
        user_email: STUB_DEVICE_USER_ID.to_owned(),
        instance_id: STUB_HOST_PHONE_INSTANCE_ID.to_owned(),
        name: STUB_HOST_PHONE_NAME.to_owned(),
        pii_free_name: STUB_DEVICE_PII_FREE_NAME.to_owned(),
        public_key: STUB_HOST_PHONE_PUBLIC_KEY.to_vec(),
        persistent_symmetric_key: STUB_DEVICE_PSK.to_vec(),
        last_update_time_millis: STUB_DEVICE_LAST_UPDATE_TIME_MILLIS,
        software_features,
        beacon_seeds: stub_beacon_seeds(),
        bluetooth_public_address: STUB_DEVICE_BLUETOOTH_PUBLIC_ADDRESS.to_owned(),
    }
}

/// `CreateStubClientComputer`: a fake client computer. Its client features
/// depend on the flags in `features`: Instant Tethering, Phone Hub and Wifi Sync.
pub fn create_stub_client_computer(features: &FeatureList) -> RemoteDevice {
    let flag_state = |enabled: bool| {
        if enabled {
            SoftwareFeatureState::Supported
        } else {
            SoftwareFeatureState::NotSupported
        }
    };
    let instant_tethering = features.is_enabled(&ash_constants_s1::ash_features::INSTANT_TETHERING);
    let software_features: BTreeMap<SoftwareFeature, SoftwareFeatureState> = [
        (
            SoftwareFeature::BetterTogetherClient,
            SoftwareFeatureState::Supported,
        ),
        (
            SoftwareFeature::SmartLockClient,
            SoftwareFeatureState::Supported,
        ),
        (
            SoftwareFeature::MessagesForWebClient,
            SoftwareFeatureState::Supported,
        ),
        (
            SoftwareFeature::InstantTetheringClient,
            flag_state(instant_tethering),
        ),
        (
            SoftwareFeature::PhoneHubClient,
            flag_state(is_phone_hub_enabled(features)),
        ),
        (
            SoftwareFeature::WifiSyncClient,
            flag_state(ash_constants_s1::ash_features::is_wifi_sync_android_enabled(features)),
        ),
        (SoftwareFeature::EcheClient, SoftwareFeatureState::Supported),
        (
            SoftwareFeature::PhoneHubCameraRollClient,
            SoftwareFeatureState::Supported,
        ),
    ]
    .into_iter()
    .collect();

    RemoteDevice {
        user_email: STUB_DEVICE_USER_ID.to_owned(),
        instance_id: STUB_CLIENT_COMPUTER_INSTANCE_ID.to_owned(),
        name: STUB_CLIENT_COMPUTER_NAME.to_owned(),
        pii_free_name: STUB_DEVICE_PII_FREE_NAME.to_owned(),
        public_key: STUB_CLIENT_COMPUTER_PUBLIC_KEY.to_vec(),
        persistent_symmetric_key: STUB_DEVICE_PSK.to_vec(),
        last_update_time_millis: STUB_DEVICE_LAST_UPDATE_TIME_MILLIS,
        software_features,
        beacon_seeds: stub_beacon_seeds(),
        bluetooth_public_address: STUB_DEVICE_BLUETOOTH_PUBLIC_ADDRESS.to_owned(),
    }
}

/// `ShouldUseMultideviceStubs`: true when not on a Chrome OS build. Such a
/// build cannot make the authenticated back-end requests.
pub fn should_use_multidevice_stubs() -> bool {
    !is_running_on_chrome_os()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_host_phone_has_every_host_feature_enabled() {
        let phone = create_stub_host_phone();
        assert_eq!(phone.name, "Fake Phone");
        assert_eq!(phone.instance_id, "1234");
        assert_eq!(phone.public_key, b"public key phone".to_vec());
        assert_eq!(phone.software_features.len(), 8);
        assert!(phone
            .software_features
            .values()
            .all(|state| *state == SoftwareFeatureState::Enabled));
        assert_eq!(phone.bluetooth_public_address, "01:23:45:67:89:AB");
        assert_eq!(phone.beacon_seeds.len(), 1);
    }

    #[test]
    fn stub_client_computer_features_follow_the_flags() {
        // Instant Tethering and Phone Hub are enabled by default, so switch them off.
        let mut off = FeatureList::default();
        off.set_enabled(&ash_constants_s1::ash_features::INSTANT_TETHERING, false);
        off.set_enabled(&ash_constants_s1::ash_features::PHONE_HUB, false);
        off.set_enabled(&ash_constants_s1::ash_features::WIFI_SYNC_ANDROID, false);
        let computer = create_stub_client_computer(&off);
        assert_eq!(computer.name, "Fake Computer");
        assert_eq!(computer.instance_id, "5678");
        assert_eq!(
            computer.software_features[&SoftwareFeature::InstantTetheringClient],
            SoftwareFeatureState::NotSupported
        );
        assert_eq!(
            computer.software_features[&SoftwareFeature::PhoneHubClient],
            SoftwareFeatureState::NotSupported
        );
        assert_eq!(
            computer.software_features[&SoftwareFeature::WifiSyncClient],
            SoftwareFeatureState::NotSupported
        );
        assert_eq!(
            computer.software_features[&SoftwareFeature::BetterTogetherClient],
            SoftwareFeatureState::Supported
        );
    }
}
