// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/mojom/multidevice_mojom_traits.{h,cc}`.
//!
//! The C++ traits convert between the C++ types of the MultiDevice component
//! and the mojom types of `multidevice_types.mojom`. In this port the mojom
//! types are the generated structs of `chromium-mojom`, which hold decoded
//! values. So each `StructTraits` getter becomes a function that gives the
//! mojom field, and each `Read` becomes a function from the mojom struct to the
//! C++ type. The wire serialization is not part of this module.
//!
//! Differences from the C++:
//!
//! - A mojom `string` is UTF-8 text in this port. The C++ `std::string` fields
//!   `BeaconSeed::data` and `RemoteDevice::persistent_symmetric_key` hold bytes.
//!   The `to_mojom` functions give `None` for bytes that are not UTF-8, since
//!   such a value cannot be put into the mojom struct. The `from_mojom`
//!   direction is lossless: the string's bytes become the `Vec<u8>`.
//! - The `Read` functions never fail. In C++, `Read` returns false when a field
//!   cannot be read. The generated Rust structs are already decoded, so every
//!   field is present, and an unknown enum value cannot exist in them.
//! - The C++ logs an invalid Bluetooth address before it clears it. Logging is
//!   not ported, so the address is only cleared.

use std::collections::BTreeMap;

use chromeos_ash_s4::beacon_seed::BeaconSeed;
use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::chromeos::ash::components::multidevice::mojom::multidevice_types as mojom;
use device_bluetooth_s1::bluetooth_address::canonicalize_bluetooth_address;

/// `base::Time::InMillisecondsSinceUnixEpoch()`.
fn in_milliseconds_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

/// `base::Time::FromMillisecondsSinceUnixEpoch()`.
fn from_milliseconds_since_unix_epoch(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// `StructTraits<BeaconSeedDataView, BeaconSeed>::data`: the seed data as the
/// mojom string. `None` if the bytes are not UTF-8.
pub fn beacon_seed_data(beacon_seed: &BeaconSeed) -> Option<String> {
    String::from_utf8(beacon_seed.data().to_vec()).ok()
}

/// `StructTraits<BeaconSeedDataView, BeaconSeed>::start_time`.
pub fn beacon_seed_start_time(beacon_seed: &BeaconSeed) -> Time {
    beacon_seed.start_time()
}

/// `StructTraits<BeaconSeedDataView, BeaconSeed>::end_time`.
pub fn beacon_seed_end_time(beacon_seed: &BeaconSeed) -> Time {
    beacon_seed.end_time()
}

/// `StructTraits<BeaconSeedDataView, BeaconSeed>::Read`.
pub fn beacon_seed_read(input: mojom::BeaconSeed) -> BeaconSeed {
    BeaconSeed::new(input.data.into_bytes(), input.start_time, input.end_time)
}

/// The mojom `BeaconSeed` of `beacon_seed`. `None` if its data is not UTF-8.
pub fn beacon_seed_to_mojom(beacon_seed: &BeaconSeed) -> Option<mojom::BeaconSeed> {
    Some(mojom::BeaconSeed {
        data: beacon_seed_data(beacon_seed)?,
        start_time: beacon_seed_start_time(beacon_seed),
        end_time: beacon_seed_end_time(beacon_seed),
    })
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::device_id`:
/// `GetDeviceId()`.
pub fn remote_device_device_id(remote_device: &RemoteDevice) -> String {
    remote_device.get_device_id()
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::user_email`.
pub fn remote_device_user_email(remote_device: &RemoteDevice) -> &str {
    &remote_device.user_email
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::instance_id`.
pub fn remote_device_instance_id(remote_device: &RemoteDevice) -> &str {
    &remote_device.instance_id
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::device_name`.
pub fn remote_device_device_name(remote_device: &RemoteDevice) -> &str {
    &remote_device.name
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::pii_free_device_name`.
pub fn remote_device_pii_free_device_name(remote_device: &RemoteDevice) -> &str {
    &remote_device.pii_free_name
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::persistent_symmetric_key`.
/// `None` if the key is not UTF-8.
pub fn remote_device_persistent_symmetric_key(remote_device: &RemoteDevice) -> Option<String> {
    String::from_utf8(remote_device.persistent_symmetric_key.clone()).ok()
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::last_update_time`.
pub fn remote_device_last_update_time(remote_device: &RemoteDevice) -> Time {
    from_milliseconds_since_unix_epoch(remote_device.last_update_time_millis)
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::software_features`: the
/// features in the mojom form.
pub fn remote_device_software_features(
    remote_device: &RemoteDevice,
) -> BTreeMap<mojom::SoftwareFeature, mojom::SoftwareFeatureState> {
    remote_device
        .software_features
        .iter()
        .map(|(feature, state)| {
            (
                software_feature_to_mojom(*feature),
                software_feature_state_to_mojom(*state),
            )
        })
        .collect()
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::beacon_seeds`: the seeds
/// in the mojom form. `None` if one of the seeds has data that is not UTF-8.
pub fn remote_device_beacon_seeds(remote_device: &RemoteDevice) -> Option<Vec<mojom::BeaconSeed>> {
    remote_device
        .beacon_seeds
        .iter()
        .map(beacon_seed_to_mojom)
        .collect()
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::bluetooth_public_address`.
pub fn remote_device_bluetooth_public_address(remote_device: &RemoteDevice) -> &str {
    &remote_device.bluetooth_public_address
}

/// The mojom `RemoteDevice` of `remote_device`. `None` if its persistent key or
/// one of its beacon seeds is not UTF-8.
pub fn remote_device_to_mojom(remote_device: &RemoteDevice) -> Option<mojom::RemoteDevice> {
    Some(mojom::RemoteDevice {
        device_id: remote_device_device_id(remote_device),
        user_email: remote_device_user_email(remote_device).to_string(),
        instance_id: remote_device_instance_id(remote_device).to_string(),
        device_name: remote_device_device_name(remote_device).to_string(),
        pii_free_device_name: remote_device_pii_free_device_name(remote_device).to_string(),
        persistent_symmetric_key: remote_device_persistent_symmetric_key(remote_device)?,
        last_update_time: remote_device_last_update_time(remote_device),
        software_features: remote_device_software_features(remote_device),
        beacon_seeds: remote_device_beacon_seeds(remote_device)?,
        bluetooth_public_address: remote_device_bluetooth_public_address(remote_device).to_string(),
    })
}

/// `StructTraits<RemoteDeviceDataView, RemoteDevice>::Read`.
///
/// The public key is derived from the device ID, as in the C++. A Bluetooth
/// address that is not valid is cleared; an empty one is kept empty.
pub fn remote_device_read(input: mojom::RemoteDevice) -> RemoteDevice {
    let bluetooth_public_address = if input.bluetooth_public_address.is_empty() {
        String::new()
    } else {
        // Canonicalizing capitalizes the hex digits. An invalid address gives an
        // empty string, which clears it.
        canonicalize_bluetooth_address(&input.bluetooth_public_address)
    };

    RemoteDevice {
        user_email: input.user_email,
        instance_id: input.instance_id,
        name: input.device_name,
        pii_free_name: input.pii_free_device_name,
        public_key: RemoteDevice::derive_public_key(&input.device_id),
        persistent_symmetric_key: input.persistent_symmetric_key.into_bytes(),
        last_update_time_millis: in_milliseconds_since_unix_epoch(input.last_update_time),
        software_features: software_features_from_mojom(input.software_features),
        beacon_seeds: input
            .beacon_seeds
            .into_iter()
            .map(beacon_seed_read)
            .collect(),
        bluetooth_public_address,
    }
}

/// The C++ map of `Read`: each feature and state in its C++ form.
fn software_features_from_mojom(
    input: BTreeMap<mojom::SoftwareFeature, mojom::SoftwareFeatureState>,
) -> BTreeMap<SoftwareFeature, SoftwareFeatureState> {
    input
        .into_iter()
        .map(|(feature, state)| {
            (
                software_feature_from_mojom(feature),
                software_feature_state_from_mojom(state),
            )
        })
        .collect()
}

/// `EnumTraits<mojom::SoftwareFeature, SoftwareFeature>::ToMojom`.
pub fn software_feature_to_mojom(input: SoftwareFeature) -> mojom::SoftwareFeature {
    match input {
        SoftwareFeature::BetterTogetherHost => mojom::SoftwareFeature::BETTER_TOGETHER_HOST,
        SoftwareFeature::BetterTogetherClient => mojom::SoftwareFeature::BETTER_TOGETHER_CLIENT,
        SoftwareFeature::SmartLockHost => mojom::SoftwareFeature::EASY_UNLOCK_HOST,
        SoftwareFeature::SmartLockClient => mojom::SoftwareFeature::EASY_UNLOCK_CLIENT,
        SoftwareFeature::InstantTetheringHost => mojom::SoftwareFeature::MAGIC_TETHER_HOST,
        SoftwareFeature::InstantTetheringClient => mojom::SoftwareFeature::MAGIC_TETHER_CLIENT,
        SoftwareFeature::MessagesForWebHost => mojom::SoftwareFeature::SMS_CONNECT_HOST,
        SoftwareFeature::MessagesForWebClient => mojom::SoftwareFeature::SMS_CONNECT_CLIENT,
        SoftwareFeature::PhoneHubHost => mojom::SoftwareFeature::PHONE_HUB_HOST,
        SoftwareFeature::PhoneHubClient => mojom::SoftwareFeature::PHONE_HUB_CLIENT,
        SoftwareFeature::WifiSyncHost => mojom::SoftwareFeature::WIFI_SYNC_HOST,
        SoftwareFeature::WifiSyncClient => mojom::SoftwareFeature::WIFI_SYNC_CLIENT,
        SoftwareFeature::EcheHost => mojom::SoftwareFeature::ECHE_HOST,
        SoftwareFeature::EcheClient => mojom::SoftwareFeature::ECHE_CLIENT,
        SoftwareFeature::PhoneHubCameraRollHost => {
            mojom::SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST
        }
        SoftwareFeature::PhoneHubCameraRollClient => {
            mojom::SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT
        }
    }
}

/// `EnumTraits<mojom::SoftwareFeature, SoftwareFeature>::FromMojom`.
pub fn software_feature_from_mojom(input: mojom::SoftwareFeature) -> SoftwareFeature {
    match input {
        mojom::SoftwareFeature::BETTER_TOGETHER_HOST => SoftwareFeature::BetterTogetherHost,
        mojom::SoftwareFeature::BETTER_TOGETHER_CLIENT => SoftwareFeature::BetterTogetherClient,
        mojom::SoftwareFeature::EASY_UNLOCK_HOST => SoftwareFeature::SmartLockHost,
        mojom::SoftwareFeature::EASY_UNLOCK_CLIENT => SoftwareFeature::SmartLockClient,
        mojom::SoftwareFeature::MAGIC_TETHER_HOST => SoftwareFeature::InstantTetheringHost,
        mojom::SoftwareFeature::MAGIC_TETHER_CLIENT => SoftwareFeature::InstantTetheringClient,
        mojom::SoftwareFeature::SMS_CONNECT_HOST => SoftwareFeature::MessagesForWebHost,
        mojom::SoftwareFeature::SMS_CONNECT_CLIENT => SoftwareFeature::MessagesForWebClient,
        mojom::SoftwareFeature::PHONE_HUB_HOST => SoftwareFeature::PhoneHubHost,
        mojom::SoftwareFeature::PHONE_HUB_CLIENT => SoftwareFeature::PhoneHubClient,
        mojom::SoftwareFeature::WIFI_SYNC_HOST => SoftwareFeature::WifiSyncHost,
        mojom::SoftwareFeature::WIFI_SYNC_CLIENT => SoftwareFeature::WifiSyncClient,
        mojom::SoftwareFeature::ECHE_HOST => SoftwareFeature::EcheHost,
        mojom::SoftwareFeature::ECHE_CLIENT => SoftwareFeature::EcheClient,
        mojom::SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST => {
            SoftwareFeature::PhoneHubCameraRollHost
        }
        mojom::SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT => {
            SoftwareFeature::PhoneHubCameraRollClient
        }
    }
}

/// `EnumTraits<mojom::SoftwareFeatureState, SoftwareFeatureState>::ToMojom`.
pub fn software_feature_state_to_mojom(input: SoftwareFeatureState) -> mojom::SoftwareFeatureState {
    match input {
        SoftwareFeatureState::NotSupported => mojom::SoftwareFeatureState::kNotSupported,
        SoftwareFeatureState::Supported => mojom::SoftwareFeatureState::kSupported,
        SoftwareFeatureState::Enabled => mojom::SoftwareFeatureState::kEnabled,
    }
}

/// `EnumTraits<mojom::SoftwareFeatureState, SoftwareFeatureState>::FromMojom`.
pub fn software_feature_state_from_mojom(
    input: mojom::SoftwareFeatureState,
) -> SoftwareFeatureState {
    match input {
        mojom::SoftwareFeatureState::kNotSupported => SoftwareFeatureState::NotSupported,
        mojom::SoftwareFeatureState::kSupported => SoftwareFeatureState::Supported,
        mojom::SoftwareFeatureState::kEnabled => SoftwareFeatureState::Enabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_BEACON_SEED_DATA: &[u8] = b"data";
    const TEST_BEACON_SEED_START_TIME_MILLIS: i64 = 1;
    const TEST_BEACON_SEED_END_TIME_MILLIS: i64 = 2;

    fn create_test_beacon_seed() -> BeaconSeed {
        BeaconSeed::new(
            TEST_BEACON_SEED_DATA.to_vec(),
            from_milliseconds_since_unix_epoch(TEST_BEACON_SEED_START_TIME_MILLIS),
            from_milliseconds_since_unix_epoch(TEST_BEACON_SEED_END_TIME_MILLIS),
        )
    }

    // `MultiDeviceMojomStructTraitsTest, BeaconSeed`. The C++ test serializes
    // the struct; here the two trait directions are called instead.
    #[test]
    fn beacon_seed() {
        let input = create_test_beacon_seed();

        let mojom_seed = beacon_seed_to_mojom(&input).unwrap();
        let output = beacon_seed_read(mojom_seed);

        assert_eq!(TEST_BEACON_SEED_DATA, output.data());
        assert_eq!(
            TEST_BEACON_SEED_START_TIME_MILLIS,
            in_milliseconds_since_unix_epoch(output.start_time())
        );
        assert_eq!(
            TEST_BEACON_SEED_END_TIME_MILLIS,
            in_milliseconds_since_unix_epoch(output.end_time())
        );
    }

    // `MultiDeviceMojomStructTraitsTest, RemoteDevice`.
    #[test]
    fn remote_device() {
        let mut software_features = BTreeMap::new();
        software_features.insert(
            SoftwareFeature::BetterTogetherClient,
            SoftwareFeatureState::Supported,
        );
        software_features.insert(
            SoftwareFeature::BetterTogetherHost,
            SoftwareFeatureState::Enabled,
        );

        let input = RemoteDevice {
            user_email: "userEmail".to_string(),
            instance_id: "instanceId".to_string(),
            name: "name".to_string(),
            pii_free_name: "piiFreeName".to_string(),
            public_key: b"publicKey".to_vec(),
            persistent_symmetric_key: b"persistentSymmetricKey".to_vec(),
            last_update_time_millis: 3,
            software_features: software_features.clone(),
            beacon_seeds: vec![create_test_beacon_seed()],
            bluetooth_public_address: "01:23:45:67:89:AB".to_string(),
        };

        let mojom_device = remote_device_to_mojom(&input).unwrap();
        let output = remote_device_read(mojom_device);

        assert_eq!("userEmail", output.user_email);
        assert_eq!("instanceId", output.instance_id);
        assert_eq!("name", output.name);
        assert_eq!("piiFreeName", output.pii_free_name);
        assert_eq!(b"publicKey".to_vec(), output.public_key);
        assert_eq!(
            b"persistentSymmetricKey".to_vec(),
            output.persistent_symmetric_key
        );
        assert_eq!(3, output.last_update_time_millis);
        assert_eq!(software_features, output.software_features);
        assert_eq!(1, output.beacon_seeds.len());
        assert_eq!(TEST_BEACON_SEED_DATA, output.beacon_seeds[0].data());
        assert_eq!(
            TEST_BEACON_SEED_START_TIME_MILLIS,
            in_milliseconds_since_unix_epoch(output.beacon_seeds[0].start_time())
        );
        assert_eq!(
            TEST_BEACON_SEED_END_TIME_MILLIS,
            in_milliseconds_since_unix_epoch(output.beacon_seeds[0].end_time())
        );
        assert_eq!("01:23:45:67:89:AB", output.bluetooth_public_address);
    }

    // `DeviceSyncMojomEnumTraitsTest, SoftwareFeature`.
    #[test]
    fn software_feature_round_trip() {
        let test_software_features = [
            SoftwareFeature::BetterTogetherHost,
            SoftwareFeature::BetterTogetherClient,
            SoftwareFeature::SmartLockHost,
            SoftwareFeature::SmartLockClient,
            SoftwareFeature::InstantTetheringHost,
            SoftwareFeature::InstantTetheringClient,
            SoftwareFeature::MessagesForWebHost,
            SoftwareFeature::MessagesForWebClient,
            SoftwareFeature::PhoneHubHost,
            SoftwareFeature::PhoneHubClient,
            SoftwareFeature::WifiSyncHost,
            SoftwareFeature::WifiSyncClient,
            SoftwareFeature::EcheHost,
            SoftwareFeature::EcheClient,
            SoftwareFeature::PhoneHubCameraRollHost,
            SoftwareFeature::PhoneHubCameraRollClient,
        ];

        for feature_in in test_software_features {
            let feature_out = software_feature_from_mojom(software_feature_to_mojom(feature_in));
            assert_eq!(feature_in, feature_out);
        }
    }

    #[test]
    fn software_feature_state_round_trip() {
        for state in [
            SoftwareFeatureState::NotSupported,
            SoftwareFeatureState::Supported,
            SoftwareFeatureState::Enabled,
        ] {
            assert_eq!(
                state,
                software_feature_state_from_mojom(software_feature_state_to_mojom(state))
            );
        }
    }

    #[test]
    fn non_utf8_key_has_no_mojom_form() {
        let device = RemoteDevice {
            persistent_symmetric_key: vec![0xff, 0xfe],
            ..RemoteDevice::default()
        };
        assert_eq!(None, remote_device_to_mojom(&device));
        assert_eq!(None, remote_device_persistent_symmetric_key(&device));
    }

    #[test]
    fn invalid_bluetooth_address_is_cleared() {
        let input = mojom::RemoteDevice {
            bluetooth_public_address: "not an address".to_string(),
            ..mojom::RemoteDevice::default()
        };
        assert_eq!(
            String::new(),
            remote_device_read(input).bluetooth_public_address
        );
    }

    #[test]
    fn lowercase_bluetooth_address_is_canonicalized() {
        let input = mojom::RemoteDevice {
            bluetooth_public_address: "01:23:45:67:89:ab".to_string(),
            ..mojom::RemoteDevice::default()
        };
        assert_eq!(
            "01:23:45:67:89:AB",
            remote_device_read(input).bluetooth_public_address
        );
    }
}
