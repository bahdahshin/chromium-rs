// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_device.{h,cc}`.
//!
//! The instance ID, device name and public key are decoded from the stored
//! strings, which are bytes, so they are `Vec<u8>`.

use std::collections::BTreeMap;
use chromeos_ash_s37::cryptauth_logging::{
    better_together_device_metadata_to_readable_dictionary, truncate_string_for_logs, TimeFormatter,
};
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::time::Time;
use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_better_together_device_metadata::BetterTogetherDeviceMetadata;
use chromium_proto::wire::Message;

use crate::value_string_encoding::{
    decode_from_value_string, decode_proto_message_from_value_string, encode_as_string,
    encode_as_value_string, encode_proto_message_as_value_string,
};

const INSTANCE_ID_DICT_KEY: &str = "instance_id";
const DEVICE_NAME_DICT_KEY: &str = "device_name";
const LAST_UPDATE_TIME_DICT_KEY: &str = "last_update_time";
const DEVICE_BETTER_TOGETHER_PUBLIC_KEY_DICT_KEY: &str = "device_better_together_public_key";
const BETTER_TOGETHER_DEVICE_METADATA_DICT_KEY: &str = "better_together_device_metadata";
const FEATURE_STATES_DICT_KEY: &str = "feature_states";

/// Every `SoftwareFeature`, with the value it has as an integer.
const ALL_SOFTWARE_FEATURES: [SoftwareFeature; 16] = [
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

/// The feature with the integer `number`. Returns `None` for numbers that are
/// not features, where the C++ casts the number without a check.
fn software_feature_from_number(number: i32) -> Option<SoftwareFeature> {
    ALL_SOFTWARE_FEATURES
        .iter()
        .copied()
        .find(|feature| *feature as i32 == number)
}

/// The state with the integer `number`, or `None` for other numbers.
fn software_feature_state_from_number(number: i32) -> Option<SoftwareFeatureState> {
    match number {
        0 => Some(SoftwareFeatureState::NotSupported),
        1 => Some(SoftwareFeatureState::Supported),
        2 => Some(SoftwareFeatureState::Enabled),
        _ => None,
    }
}

/// `FeatureStatesFromDictionary()`.
fn feature_states_from_dictionary(
    dict: &Dict,
) -> Option<BTreeMap<SoftwareFeature, SoftwareFeatureState>> {
    let mut feature_states = BTreeMap::new();
    for (key, value) in dict {
        // `base::StringToInt()`.
        let feature = string_to_int::<i32>(key).and_then(software_feature_from_number)?;
        let Value::Int(state_number) = value else {
            return None;
        };
        let state = software_feature_state_from_number(*state_number)?;
        feature_states.insert(feature, state);
    }
    Some(feature_states)
}

/// `FeatureStatesToDictionary()`.
fn feature_states_to_dictionary(
    feature_states: &BTreeMap<SoftwareFeature, SoftwareFeatureState>,
) -> Dict {
    let mut dict = Dict::new();
    for (feature, state) in feature_states {
        dict.insert((*feature as i32).to_string(), Value::Int(*state as i32));
    }
    dict
}

/// `FeatureStatesToReadableDictionary()`.
fn feature_states_to_readable_dictionary(
    feature_states: &BTreeMap<SoftwareFeature, SoftwareFeatureState>,
) -> Dict {
    let mut dict = Dict::new();
    for (feature, state) in feature_states {
        dict.insert(feature.to_string(), Value::String(state.to_string()));
    }
    dict
}

/// `CryptAuthDevice`: a device known to CryptAuth, as stored in preferences.
#[derive(Clone, Debug)]
pub struct CryptAuthDevice {
    pub device_name: Vec<u8>,
    pub device_better_together_public_key: Vec<u8>,
    pub last_update_time: Time,
    pub better_together_device_metadata: Option<BetterTogetherDeviceMetadata>,
    pub feature_states: BTreeMap<SoftwareFeature, SoftwareFeatureState>,
    instance_id: Vec<u8>,
}

impl CryptAuthDevice {
    /// `CryptAuthDevice::FromDictionary()`. Returns `None` if a required field
    /// is missing, empty or malformed.
    pub fn from_dictionary(dict: &Dict) -> Option<Self> {
        let instance_id = decode_from_value_string(dict.get(INSTANCE_ID_DICT_KEY))?;
        if instance_id.is_empty() {
            return None;
        }

        let device_name = decode_from_value_string(dict.get(DEVICE_NAME_DICT_KEY))?;
        if device_name.is_empty() {
            return None;
        }

        let device_better_together_public_key =
            decode_from_value_string(dict.get(DEVICE_BETTER_TOGETHER_PUBLIC_KEY_DICT_KEY))?;
        if device_better_together_public_key.is_empty() {
            return None;
        }

        let last_update_time = dict
            .get(LAST_UPDATE_TIME_DICT_KEY)
            .and_then(value_to_time)?;

        let mut better_together_device_metadata = None;
        if let Some(metadata_value) = dict.get(BETTER_TOGETHER_DEVICE_METADATA_DICT_KEY) {
            better_together_device_metadata = Some(decode_proto_message_from_value_string::<
                BetterTogetherDeviceMetadata,
            >(Some(metadata_value))?);
        }

        let feature_states = match dict.get(FEATURE_STATES_DICT_KEY) {
            Some(Value::Dict(feature_states_dict)) => {
                feature_states_from_dictionary(feature_states_dict)?
            }
            _ => return None,
        };

        Some(Self {
            device_name,
            device_better_together_public_key,
            last_update_time,
            better_together_device_metadata,
            feature_states,
            instance_id,
        })
    }

    /// `CryptAuthDevice(const std::string& instance_id)`: an empty device with
    /// the given instance ID. The ID must not be empty.
    pub fn new(instance_id: Vec<u8>) -> Self {
        debug_assert!(!instance_id.is_empty());
        Self {
            device_name: Vec::new(),
            device_better_together_public_key: Vec::new(),
            last_update_time: Time::default(),
            better_together_device_metadata: None,
            feature_states: BTreeMap::new(),
            instance_id,
        }
    }

    /// The constructor that takes every field. The instance ID must not be
    /// empty.
    pub fn with_fields(
        instance_id: Vec<u8>,
        device_name: Vec<u8>,
        device_better_together_public_key: Vec<u8>,
        last_update_time: Time,
        better_together_device_metadata: Option<BetterTogetherDeviceMetadata>,
        feature_states: BTreeMap<SoftwareFeature, SoftwareFeatureState>,
    ) -> Self {
        debug_assert!(!instance_id.is_empty());
        Self {
            device_name,
            device_better_together_public_key,
            last_update_time,
            better_together_device_metadata,
            feature_states,
            instance_id,
        }
    }

    /// `instance_id()`.
    pub fn instance_id(&self) -> &[u8] {
        &self.instance_id
    }

    /// `CryptAuthDevice::AsDictionary()`.
    pub fn as_dictionary(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            INSTANCE_ID_DICT_KEY.to_owned(),
            encode_as_value_string(&self.instance_id),
        );
        dict.insert(
            DEVICE_NAME_DICT_KEY.to_owned(),
            encode_as_value_string(&self.device_name),
        );
        dict.insert(
            DEVICE_BETTER_TOGETHER_PUBLIC_KEY_DICT_KEY.to_owned(),
            encode_as_value_string(&self.device_better_together_public_key),
        );
        dict.insert(
            LAST_UPDATE_TIME_DICT_KEY.to_owned(),
            time_to_value(self.last_update_time),
        );
        dict.insert(
            FEATURE_STATES_DICT_KEY.to_owned(),
            Value::Dict(feature_states_to_dictionary(&self.feature_states)),
        );
        if let Some(metadata) = &self.better_together_device_metadata {
            dict.insert(
                BETTER_TOGETHER_DEVICE_METADATA_DICT_KEY.to_owned(),
                encode_proto_message_as_value_string(metadata),
            );
        }
        dict
    }

    /// `CryptAuthDevice::AsReadableDictionary()`, for logs. `formatter` gives
    /// the time formats of the metadata, as `base::Time` formatting does in the
    /// C++.
    ///
    /// The names and the device name are written as `Value` strings, which
    /// must be UTF-8. A device name that is not UTF-8 is shown with U+FFFD
    /// replacement characters. This output is never stored.
    pub fn as_readable_dictionary(&self, formatter: &dyn TimeFormatter) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "Instance ID".to_owned(),
            Value::String(String::from_utf8_lossy(&self.instance_id).into_owned()),
        );
        dict.insert(
            "Device name".to_owned(),
            Value::String(String::from_utf8_lossy(&self.device_name).into_owned()),
        );
        // The encoded key is ASCII, so the lossy conversion never replaces anything.
        let truncated_key = truncate_string_for_logs(
            encode_as_string(&self.device_better_together_public_key).as_bytes(),
        );
        dict.insert(
            "DeviceSync:BetterTogether device public key".to_owned(),
            Value::String(String::from_utf8_lossy(&truncated_key).into_owned()),
        );
        dict.insert(
            "Feature states".to_owned(),
            Value::Dict(feature_states_to_readable_dictionary(&self.feature_states)),
        );
        let metadata_value = match &self.better_together_device_metadata {
            Some(metadata) => Value::Dict(better_together_device_metadata_to_readable_dictionary(
                formatter, metadata,
            )),
            None => Value::String("[No decrypted metadata]".to_owned()),
        };
        dict.insert("BetterTogether device metadata".to_owned(), metadata_value);
        dict
    }
}

impl CryptAuthDevice {
    /// `operator<<`: the readable dictionary as `DictValue::DebugString()`
    /// gives it, which is pretty-printed JSON.
    pub fn readable_json(&self, formatter: &dyn TimeFormatter) -> String {
        dict_debug_string(&self.as_readable_dictionary(formatter))
    }
}

/// `DictValue::DebugString()`: the dictionary as JSON written with
/// `JSONWriter::OPTIONS_PRETTY_PRINT`. Each member is on its own line, indented
/// by three spaces per level, and lists are written as `[ 1, 2 ]`. The text
/// ends with a newline.
pub fn dict_debug_string(dict: &Dict) -> String {
    let mut out = String::new();
    write_pretty_dict(dict, 0, &mut out);
    out.push('\n');
    out
}

fn write_indent(depth: usize, out: &mut String) {
    for _ in 0..depth * 3 {
        out.push(' ');
    }
}

fn write_pretty_dict(dict: &Dict, depth: usize, out: &mut String) {
    out.push_str("{\n");
    for (index, (key, value)) in dict.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        write_indent(depth + 1, out);
        out.push_str(&Value::String(key.clone()).to_json());
        out.push_str(": ");
        write_pretty_value(value, depth + 1, out);
    }
    if !dict.is_empty() {
        out.push('\n');
    }
    write_indent(depth, out);
    out.push('}');
}

fn write_pretty_value(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => write_pretty_dict(dict, depth, out),
        Value::List(list) => {
            out.push_str("[ ");
            for (index, item) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty_value(item, depth, out);
            }
            out.push_str(" ]");
        }
        leaf => out.push_str(&leaf.to_json()),
    }
}

impl PartialEq for CryptAuthDevice {
    /// `operator==`. The metadata is compared by its serialized bytes, as in the
    /// C++.
    fn eq(&self, other: &Self) -> bool {
        let does_metadata_match = match (
            &self.better_together_device_metadata,
            &other.better_together_device_metadata,
        ) {
            (None, None) => true,
            (Some(a), Some(b)) => a.encode() == b.encode(),
            _ => false,
        };
        does_metadata_match
            && self.instance_id == other.instance_id
            && self.device_name == other.device_name
            && self.device_better_together_public_key == other.device_better_together_public_key
            && self.last_update_time == other.last_update_time
            && self.feature_states == other.feature_states
    }
}

impl Eq for CryptAuthDevice {}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s37::cryptauth_logging::TimeFormatter;
    use chromium_base::time::TimeDelta;
    use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_better_together_device_metadata::BeaconSeed;

    const FAKE_INSTANCE_ID: &[u8] = b"fake_instance_id";
    const FAKE_DEVICE_NAME: &[u8] = b"fake_device_name";
    const FAKE_DEVICE_BETTER_TOGETHER_PUBLIC_KEY: &[u8] = b"fake_device_better_together_public_key";

    /// `cryptauthv2::BuildBeaconSeedForTest()`.
    fn build_beacon_seed_for_test(start_time_millis: i64, end_time_millis: i64) -> BeaconSeed {
        BeaconSeed {
            data: format!("start_{start_time_millis}_end_{end_time_millis}").into_bytes(),
            start_time_millis,
            end_time_millis,
            unknown_fields: Vec::new(),
        }
    }

    /// `cryptauthv2::GetBetterTogetherDeviceMetadataForTest()`.
    fn better_together_device_metadata_for_test() -> BetterTogetherDeviceMetadata {
        BetterTogetherDeviceMetadata {
            public_key: b"user_public_key".to_vec(),
            no_pii_device_name: "no_pii_device_name".to_owned(),
            beacon_seeds: vec![
                build_beacon_seed_for_test(100, 200),
                build_beacon_seed_for_test(200, 300),
            ],
            ..Default::default()
        }
    }

    /// A formatter with fixed output, for the readable dictionary.
    struct FixedFormatter;

    impl TimeFormatter for FixedFormatter {
        fn format_short_date_and_time_with_time_zone(&self, _time: Time) -> String {
            "time".to_owned()
        }
        fn format_duration_with_seconds_narrow(&self, _delta: TimeDelta) -> Option<String> {
            Some("duration".to_owned())
        }
    }

    fn fake_feature_states() -> BTreeMap<SoftwareFeature, SoftwareFeatureState> {
        BTreeMap::from([
            (
                SoftwareFeature::BetterTogetherClient,
                SoftwareFeatureState::Enabled,
            ),
            (
                SoftwareFeature::BetterTogetherHost,
                SoftwareFeatureState::NotSupported,
            ),
            (
                SoftwareFeature::MessagesForWebClient,
                SoftwareFeatureState::Supported,
            ),
        ])
    }

    #[test]
    fn to_and_from_dictionary() {
        let expected_device = CryptAuthDevice::with_fields(
            FAKE_INSTANCE_ID.to_vec(),
            FAKE_DEVICE_NAME.to_vec(),
            FAKE_DEVICE_BETTER_TOGETHER_PUBLIC_KEY.to_vec(),
            Time::from_time_t(100),
            Some(better_together_device_metadata_for_test()),
            fake_feature_states(),
        );
        let device = CryptAuthDevice::from_dictionary(&expected_device.as_dictionary());
        assert!(device.is_some());
        assert_eq!(Some(expected_device), device);
    }

    #[test]
    fn from_dictionary_rejects_missing_feature_states() {
        let mut dict = CryptAuthDevice::new(FAKE_INSTANCE_ID.to_vec()).as_dictionary();
        dict.remove(FEATURE_STATES_DICT_KEY);
        assert_eq!(CryptAuthDevice::from_dictionary(&dict), None);
    }

    #[test]
    fn from_dictionary_rejects_unknown_feature_number() {
        let mut device = CryptAuthDevice::new(FAKE_INSTANCE_ID.to_vec());
        device.device_name = FAKE_DEVICE_NAME.to_vec();
        device.device_better_together_public_key = FAKE_DEVICE_BETTER_TOGETHER_PUBLIC_KEY.to_vec();
        let mut dict = device.as_dictionary();
        dict.insert(
            FEATURE_STATES_DICT_KEY.to_owned(),
            Value::Dict(BTreeMap::from([("999".to_owned(), Value::Int(1))])),
        );
        assert_eq!(CryptAuthDevice::from_dictionary(&dict), None);
    }

    #[test]
    fn from_dictionary_rejects_empty_instance_id() {
        let mut dict = CryptAuthDevice::new(FAKE_INSTANCE_ID.to_vec()).as_dictionary();
        dict.insert(INSTANCE_ID_DICT_KEY.to_owned(), encode_as_value_string(b""));
        assert_eq!(CryptAuthDevice::from_dictionary(&dict), None);
    }

    #[test]
    fn readable_dictionary_without_metadata() {
        let device = CryptAuthDevice::new(FAKE_INSTANCE_ID.to_vec());
        let dict = device.as_readable_dictionary(&FixedFormatter);
        assert_eq!(
            dict.get("BetterTogether device metadata"),
            Some(&Value::String("[No decrypted metadata]".to_owned()))
        );
    }

    #[test]
    fn debug_string_is_pretty_printed_json() {
        let dict = Dict::from([
            (
                "a".to_owned(),
                Value::List(vec![Value::Int(1), Value::Int(2)]),
            ),
            ("b".to_owned(), Value::Dict(Dict::new())),
        ]);
        assert_eq!(
            dict_debug_string(&dict),
            "{\n   \"a\": [ 1, 2 ],\n   \"b\": {\n   }\n}\n"
        );
    }

    #[test]
    fn equality_compares_metadata() {
        let a = CryptAuthDevice::with_fields(
            FAKE_INSTANCE_ID.to_vec(),
            Vec::new(),
            Vec::new(),
            Time::from_time_t(1),
            None,
            BTreeMap::new(),
        );
        let mut b = a.clone();
        assert_eq!(a, b);
        b.better_together_device_metadata = Some(better_together_device_metadata_for_test());
        assert_ne!(a, b);
    }
}
