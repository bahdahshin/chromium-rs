// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/proto/cryptauth_logging.h` and `.cc`.
//!
//! Each `XToReadableDictionary` function gives the readable form of a message as
//! a dictionary. The C++ stream operators are the `*_to_log_string` functions.
//! Their text is the compact JSON of the dictionary (see the crate documentation).
//!
//! The times are formatted with `base::TimeFormatShortDateAndTimeWithTimeZone`
//! and `base::TimeDurationFormatWithSeconds`, which depend on the locale. The
//! caller supplies them as a [`TimeFormatter`].

#![allow(non_camel_case_types)]

use chromium_base::strings::base64url_encode;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_better_together_device_metadata::{
    BeaconSeed, BetterTogetherDeviceMetadata,
};

use crate::cryptauth_v2::{
    BatchGetFeatureStatusesResponse, ClientDirective, ClientMetadata_InvocationReason,
    ConnectivityStatus, DeviceActivityStatus, DeviceFeatureStatus,
    DeviceFeatureStatus_FeatureStatus, DeviceMetadataPacket, EncryptedGroupPrivateKey,
    GetDevicesActivityStatusResponse, InvokeNext, PolicyReference, SyncMetadataResponse,
    TargetService, Timestamp,
};

/// The locale-dependent formatting that the C++ takes from `base::i18n`.
pub trait TimeFormatter {
    /// `base::TimeFormatShortDateAndTimeWithTimeZone(time)`.
    fn format_short_date_and_time_with_time_zone(&self, time: Time) -> String;

    /// `base::TimeDurationFormatWithSeconds(delta, DURATION_WIDTH_NARROW, &out)`.
    /// `None` when the C++ returns false.
    fn format_duration_with_seconds_narrow(&self, delta: TimeDelta) -> Option<String>;
}

/// `Time::FromMillisecondsSinceUnixEpoch()`.
fn time_from_millis(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// Base64url of `bytes` with padding, as the C++ `Encode()`.
fn encode(bytes: &[u8]) -> String {
    base64url_encode(bytes, true)
}

/// `TruncateStringForLogs` for an ASCII string such as the output of `encode`.
fn truncate_ascii(text: String) -> String {
    let length = text.len();
    if length <= 10 {
        return text;
    }
    let head = text.get(..5).map(str::to_string);
    let tail = text.get(length - 5..).map(str::to_string);
    match (head, tail) {
        (Some(head), Some(tail)) => format!("{head}...{tail}"),
        _ => text,
    }
}

/// The base64url encoding, truncated for logs.
fn encode_truncated(bytes: &[u8]) -> String {
    truncate_ascii(encode(bytes))
}

/// `TruncateStringForLogs`. Strings of ten bytes or fewer are kept. A longer
/// string keeps its first and last five bytes, with `...` between them.
pub fn truncate_string_for_logs(text: &[u8]) -> Vec<u8> {
    let length = text.len();
    if length <= 10 {
        return text.to_vec();
    }
    let (head, _) = text.split_at(5);
    let (_, tail) = text.split_at(length - 5);
    let mut out = head.to_vec();
    out.extend_from_slice(b"...");
    out.extend_from_slice(tail);
    out
}

/// Adds `key` to `dict`, replacing any earlier value, as `DictValue::Set`.
fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_string(), value.into());
}

/// `TargetServiceToString`.
pub fn target_service_to_string(service: TargetService) -> String {
    match service {
        TargetService::TARGET_SERVICE_UNSPECIFIED => "[Unspecified]".to_string(),
        TargetService::ENROLLMENT => "[Enrollment]".to_string(),
        TargetService::DEVICE_SYNC => "[DeviceSync]".to_string(),
        _ => format!("[Unknown TargetService value {}]", service.0),
    }
}

/// `operator<<(std::ostream&, const TargetService&)`.
pub fn target_service_to_log_string(service: TargetService) -> String {
    target_service_to_string(service)
}

/// `InvocationReasonToString`.
pub fn invocation_reason_to_string(reason: ClientMetadata_InvocationReason) -> String {
    let text = match reason {
        ClientMetadata_InvocationReason::INVOCATION_REASON_UNSPECIFIED => "[Unspecified]",
        ClientMetadata_InvocationReason::INITIALIZATION => "[Initialization]",
        ClientMetadata_InvocationReason::PERIODIC => "[Periodic]",
        ClientMetadata_InvocationReason::SLOW_PERIODIC => "[Slow periodic]",
        ClientMetadata_InvocationReason::FAST_PERIODIC => "[Fast periodic]",
        ClientMetadata_InvocationReason::EXPIRATION => "[Expiration]",
        ClientMetadata_InvocationReason::FAILURE_RECOVERY => "[Failure recovery]",
        ClientMetadata_InvocationReason::NEW_ACCOUNT => "[New account]",
        ClientMetadata_InvocationReason::CHANGED_ACCOUNT => "[Changed account]",
        ClientMetadata_InvocationReason::FEATURE_TOGGLED => "[Feature toggled]",
        ClientMetadata_InvocationReason::SERVER_INITIATED => "[Server initiated]",
        ClientMetadata_InvocationReason::ADDRESS_CHANGE => "[Address change]",
        ClientMetadata_InvocationReason::SOFTWARE_UPDATE => "[Software update]",
        ClientMetadata_InvocationReason::MANUAL => "[Manual]",
        ClientMetadata_InvocationReason::CUSTOM_KEY_INVALIDATION => "[Custom key invalidation]",
        ClientMetadata_InvocationReason::PROXIMITY_PERIODIC => "[Proximity periodic]",
        _ => return format!("[Unknown InvocationReason value {}]", reason.0),
    };
    text.to_string()
}

/// `operator<<(std::ostream&, const ClientMetadata::InvocationReason&)`.
pub fn invocation_reason_to_log_string(reason: ClientMetadata_InvocationReason) -> String {
    invocation_reason_to_string(reason)
}

/// `ConnectivityStatusToString`.
pub fn connectivity_status_to_string(status: ConnectivityStatus) -> String {
    match status {
        ConnectivityStatus::UNKNOWN_CONNECTIVITY => "[Unknown connectivity]".to_string(),
        ConnectivityStatus::OFFLINE => "[Offline]".to_string(),
        ConnectivityStatus::ONLINE => "[Online]".to_string(),
        _ => format!("[Unknown ConnectivityStatus value {}]", status.0),
    }
}

/// `operator<<(std::ostream&, const ConnectivityStatus&)`.
pub fn connectivity_status_to_log_string(status: ConnectivityStatus) -> String {
    connectivity_status_to_string(status)
}

/// `PolicyReferenceToReadableDictionary`.
pub fn policy_reference_to_readable_dictionary(policy: &PolicyReference) -> Dict {
    let mut dict = Dict::new();
    set(&mut dict, "Name", policy.name.as_str());
    set(&mut dict, "Version", policy.version as i32);
    dict
}

/// `operator<<(std::ostream&, const PolicyReference&)`.
pub fn policy_reference_to_log_string(policy: &PolicyReference) -> String {
    Value::Dict(policy_reference_to_readable_dictionary(policy)).to_json()
}

/// `InvokeNextToReadableDictionary`.
pub fn invoke_next_to_readable_dictionary(invoke_next: &InvokeNext) -> Dict {
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Target service",
        target_service_to_string(invoke_next.service),
    );
    set(&mut dict, "Key name", invoke_next.key_name.as_str());
    dict
}

/// `operator<<(std::ostream&, const InvokeNext&)`.
pub fn invoke_next_to_log_string(invoke_next: &InvokeNext) -> String {
    Value::Dict(invoke_next_to_readable_dictionary(invoke_next)).to_json()
}

/// `ClientDirectiveToReadableDictionary`. The "Next enrollment" entry is left out
/// when the delay cannot be formatted, and the retry delay falls back to an error
/// text.
pub fn client_directive_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    directive: &ClientDirective,
) -> Dict {
    let mut dict = Dict::new();
    let default_policy = PolicyReference::default();
    let policy = directive
        .policy_reference
        .as_ref()
        .unwrap_or(&default_policy);
    set(
        &mut dict,
        "Policy reference",
        Value::Dict(policy_reference_to_readable_dictionary(policy)),
    );

    if let Some(checkin_delay) = formatter
        .format_duration_with_seconds_narrow(TimeDelta::from_millis(directive.checkin_delay_millis))
    {
        set(&mut dict, "Next enrollment", checkin_delay);
    }

    set(
        &mut dict,
        "Immediate failure retry attempts",
        directive.retry_attempts,
    );

    let retry_period = formatter
        .format_duration_with_seconds_narrow(TimeDelta::from_millis(directive.retry_period_millis))
        .unwrap_or_else(|| {
            format!(
                "[Error formatting time {}ms]",
                directive.retry_period_millis
            )
        });
    set(&mut dict, "Failure retry delay", retry_period);

    set(
        &mut dict,
        "Directive creation time",
        formatter.format_short_date_and_time_with_time_zone(time_from_millis(
            directive.create_time_millis,
        )),
    );

    let invoke_next_list: List = directive
        .invoke_next
        .iter()
        .map(|invoke_next| Value::Dict(invoke_next_to_readable_dictionary(invoke_next)))
        .collect();
    set(&mut dict, "Invoke next list", Value::List(invoke_next_list));

    dict
}

/// `operator<<(std::ostream&, const ClientDirective&)`.
pub fn client_directive_to_log_string(
    formatter: &dyn TimeFormatter,
    directive: &ClientDirective,
) -> String {
    Value::Dict(client_directive_to_readable_dictionary(
        formatter, directive,
    ))
    .to_json()
}

/// `DeviceMetadataPacketToReadableDictionary`.
pub fn device_metadata_packet_to_readable_dictionary(packet: &DeviceMetadataPacket) -> Dict {
    let mut dict = Dict::new();
    set(&mut dict, "Instance ID", packet.device_id.as_str());
    let encrypted_metadata = if packet.encrypted_metadata.is_empty() {
        "[Empty]".to_string()
    } else {
        encode_truncated(&packet.encrypted_metadata)
    };
    set(&mut dict, "Encrypted metadata", encrypted_metadata);
    set(
        &mut dict,
        "Needs group private key?",
        packet.need_group_private_key,
    );
    set(
        &mut dict,
        "DeviceSync:BetterTogether device public key",
        encode_truncated(&packet.device_public_key),
    );
    set(&mut dict, "Device name", packet.device_name.as_str());
    dict
}

/// `operator<<(std::ostream&, const DeviceMetadataPacket&)`.
pub fn device_metadata_packet_to_log_string(packet: &DeviceMetadataPacket) -> String {
    Value::Dict(device_metadata_packet_to_readable_dictionary(packet)).to_json()
}

/// `EncryptedGroupPrivateKeyToReadableDictionary`.
pub fn encrypted_group_private_key_to_readable_dictionary(key: &EncryptedGroupPrivateKey) -> Dict {
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Recipient Instance ID",
        key.recipient_device_id.as_str(),
    );
    set(
        &mut dict,
        "Sender Instance ID",
        key.sender_device_id.as_str(),
    );
    let private_key = if key.encrypted_private_key.is_empty() {
        "[Empty]".to_string()
    } else {
        encode_truncated(&key.encrypted_private_key)
    };
    set(&mut dict, "Encrypted group private key", private_key);
    set(
        &mut dict,
        "Group public key hash",
        key.group_public_key_hash.to_string(),
    );
    dict
}

/// `operator<<(std::ostream&, const EncryptedGroupPrivateKey&)`.
pub fn encrypted_group_private_key_to_log_string(key: &EncryptedGroupPrivateKey) -> String {
    Value::Dict(encrypted_group_private_key_to_readable_dictionary(key)).to_json()
}

/// `SyncMetadataResponseToReadableDictionary`.
pub fn sync_metadata_response_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    response: &SyncMetadataResponse,
) -> Dict {
    let metadata_list: List = response
        .encrypted_metadata
        .iter()
        .map(|metadata| Value::Dict(device_metadata_packet_to_readable_dictionary(metadata)))
        .collect();
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Device metadata packets",
        Value::List(metadata_list),
    );
    set(
        &mut dict,
        "Group public key",
        encode_truncated(&response.group_public_key),
    );
    set(
        &mut dict,
        "Freshness token",
        encode_truncated(&response.freshness_token),
    );

    match &response.encrypted_group_private_key {
        Some(key) => set(
            &mut dict,
            "Encrypted group private key",
            Value::Dict(encrypted_group_private_key_to_readable_dictionary(key)),
        ),
        None => set(&mut dict, "Encrypted group private key", "[Not sent]"),
    }

    match &response.client_directive {
        Some(directive) => set(
            &mut dict,
            "Client directive",
            Value::Dict(client_directive_to_readable_dictionary(
                formatter, directive,
            )),
        ),
        None => set(&mut dict, "Client directive", "[Not sent]"),
    }

    dict
}

/// `operator<<(std::ostream&, const SyncMetadataResponse&)`.
pub fn sync_metadata_response_to_log_string(
    formatter: &dyn TimeFormatter,
    response: &SyncMetadataResponse,
) -> String {
    Value::Dict(sync_metadata_response_to_readable_dictionary(
        formatter, response,
    ))
    .to_json()
}

/// `FeatureStatusToReadableDictionary`.
pub fn feature_status_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    status: &DeviceFeatureStatus_FeatureStatus,
) -> Dict {
    let mut dict = Dict::new();
    set(&mut dict, "Feature type", status.feature_type.as_str());
    set(&mut dict, "Enabled?", status.enabled);
    set(
        &mut dict,
        "Last modified time (BatchGet* only)",
        formatter.format_short_date_and_time_with_time_zone(time_from_millis(
            status.last_modified_time_millis,
        )),
    );
    set(
        &mut dict,
        "Enable exclusively (BatchSet* only)?",
        status.enable_exclusively,
    );
    dict
}

/// `operator<<(std::ostream&, const DeviceFeatureStatus::FeatureStatus&)`.
pub fn feature_status_to_log_string(
    formatter: &dyn TimeFormatter,
    status: &DeviceFeatureStatus_FeatureStatus,
) -> String {
    Value::Dict(feature_status_to_readable_dictionary(formatter, status)).to_json()
}

/// `DeviceFeatureStatusToReadableDictionary`.
pub fn device_feature_status_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    status: &DeviceFeatureStatus,
) -> Dict {
    let feature_status_list: List = status
        .feature_statuses
        .iter()
        .map(|feature_status| {
            Value::Dict(feature_status_to_readable_dictionary(
                formatter,
                feature_status,
            ))
        })
        .collect();
    let mut dict = Dict::new();
    set(&mut dict, "Instance ID", status.device_id.as_str());
    set(
        &mut dict,
        "Feature statuses",
        Value::List(feature_status_list),
    );
    dict
}

/// `operator<<(std::ostream&, const DeviceFeatureStatus&)`.
pub fn device_feature_status_to_log_string(
    formatter: &dyn TimeFormatter,
    status: &DeviceFeatureStatus,
) -> String {
    Value::Dict(device_feature_status_to_readable_dictionary(
        formatter, status,
    ))
    .to_json()
}

/// `BatchGetFeatureStatusesResponseToReadableDictionary`.
pub fn batch_get_feature_statuses_response_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    response: &BatchGetFeatureStatusesResponse,
) -> Dict {
    let device_statuses_list: List = response
        .device_feature_statuses
        .iter()
        .map(|device_statuses| {
            Value::Dict(device_feature_status_to_readable_dictionary(
                formatter,
                device_statuses,
            ))
        })
        .collect();
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Device feature statuses list",
        Value::List(device_statuses_list),
    );
    dict
}

/// `operator<<(std::ostream&, const BatchGetFeatureStatusesResponse&)`.
pub fn batch_get_feature_statuses_response_to_log_string(
    formatter: &dyn TimeFormatter,
    response: &BatchGetFeatureStatusesResponse,
) -> String {
    Value::Dict(batch_get_feature_statuses_response_to_readable_dictionary(
        formatter, response,
    ))
    .to_json()
}

/// `DeviceActivityStatusToReadableDictionary`.
pub fn device_activity_status_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    status: &DeviceActivityStatus,
) -> Dict {
    let last_update_time = status.last_update_time.unwrap_or_default();
    let mut dict = Dict::new();
    set(&mut dict, "Instance ID", status.device_id.as_str());
    set(
        &mut dict,
        "Last activity time",
        formatter.format_short_date_and_time_with_time_zone(Time::from_time_t(
            status.last_activity_time_sec,
        )),
    );
    set(
        &mut dict,
        "Connectivity status",
        connectivity_status_to_string(status.connectivity_status),
    );
    set(
        &mut dict,
        "Last update time",
        formatter.format_short_date_and_time_with_time_zone(timestamp_to_time(last_update_time)),
    );
    dict
}

/// `Time::FromTimeT(seconds) + Nanoseconds(nanos)`. The delta has microsecond
/// resolution, so the nanoseconds are truncated to microseconds.
fn timestamp_to_time(timestamp: Timestamp) -> Time {
    Time::from_time_t(timestamp.seconds) + TimeDelta::from_micros(i64::from(timestamp.nanos) / 1000)
}

/// `operator<<(std::ostream&, const DeviceActivityStatus&)`.
pub fn device_activity_status_to_log_string(
    formatter: &dyn TimeFormatter,
    status: &DeviceActivityStatus,
) -> String {
    Value::Dict(device_activity_status_to_readable_dictionary(
        formatter, status,
    ))
    .to_json()
}

/// `GetDevicesActivityStatusResponseToReadableDictionary`.
pub fn get_devices_activity_status_response_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    response: &GetDevicesActivityStatusResponse,
) -> Dict {
    let status_list: List = response
        .device_activity_statuses
        .iter()
        .map(|status| {
            Value::Dict(device_activity_status_to_readable_dictionary(
                formatter, status,
            ))
        })
        .collect();
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Device activity statuses",
        Value::List(status_list),
    );
    dict
}

/// `operator<<(std::ostream&, const GetDevicesActivityStatusResponse&)`.
pub fn get_devices_activity_status_response_to_log_string(
    formatter: &dyn TimeFormatter,
    response: &GetDevicesActivityStatusResponse,
) -> String {
    Value::Dict(get_devices_activity_status_response_to_readable_dictionary(
        formatter, response,
    ))
    .to_json()
}

/// `BeaconSeedToReadableDictionary`.
pub fn beacon_seed_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    seed: &BeaconSeed,
) -> Dict {
    let mut dict = Dict::new();
    set(&mut dict, "Data", encode_truncated(&seed.data));
    set(
        &mut dict,
        "Start time",
        formatter
            .format_short_date_and_time_with_time_zone(time_from_millis(seed.start_time_millis)),
    );
    set(
        &mut dict,
        "End time",
        formatter.format_short_date_and_time_with_time_zone(time_from_millis(seed.end_time_millis)),
    );
    dict
}

/// `operator<<(std::ostream&, const BeaconSeed&)`.
pub fn beacon_seed_to_log_string(formatter: &dyn TimeFormatter, seed: &BeaconSeed) -> String {
    Value::Dict(beacon_seed_to_readable_dictionary(formatter, seed)).to_json()
}

/// `BetterTogetherDeviceMetadataToReadableDictionary`.
pub fn better_together_device_metadata_to_readable_dictionary(
    formatter: &dyn TimeFormatter,
    metadata: &BetterTogetherDeviceMetadata,
) -> Dict {
    let beacon_seed_list: List = metadata
        .beacon_seeds
        .iter()
        .map(|seed| Value::Dict(beacon_seed_to_readable_dictionary(formatter, seed)))
        .collect();
    let mut dict = Dict::new();
    set(
        &mut dict,
        "Public key",
        encode_truncated(&metadata.public_key),
    );
    set(
        &mut dict,
        "PII-free device name",
        metadata.no_pii_device_name.as_str(),
    );
    set(
        &mut dict,
        "Bluetooth MAC address",
        metadata.bluetooth_public_address.as_str(),
    );
    set(&mut dict, "Beacon seeds", Value::List(beacon_seed_list));
    dict
}

/// `operator<<(std::ostream&, const BetterTogetherDeviceMetadata&)`.
pub fn better_together_device_metadata_to_log_string(
    formatter: &dyn TimeFormatter,
    metadata: &BetterTogetherDeviceMetadata,
) -> String {
    Value::Dict(better_together_device_metadata_to_readable_dictionary(
        formatter, metadata,
    ))
    .to_json()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cryptauth_v2::{
        ClientMetadata_InvocationReason as Reason, DeviceFeatureStatus,
        DeviceFeatureStatus_FeatureStatus,
    };
    use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_better_together_device_metadata::BetterTogetherDeviceMetadata;

    /// Formats times as their seconds, and durations as their milliseconds. A
    /// duration of 999 ms cannot be formatted, to test the fallbacks.
    struct FakeFormatter;

    impl TimeFormatter for FakeFormatter {
        fn format_short_date_and_time_with_time_zone(&self, time: Time) -> String {
            format!("time:{}", time.to_time_t())
        }
        fn format_duration_with_seconds_narrow(&self, delta: TimeDelta) -> Option<String> {
            if delta.in_millis() == 999 {
                None
            } else {
                Some(format!("{}ms", delta.in_millis()))
            }
        }
    }

    fn text(value: &Value) -> &str {
        value.as_str().unwrap_or_default()
    }

    #[test]
    fn truncate_keeps_strings_of_ten_bytes_or_fewer() {
        assert_eq!(truncate_string_for_logs(b""), b"".to_vec());
        assert_eq!(
            truncate_string_for_logs(b"0123456789"),
            b"0123456789".to_vec()
        );
    }

    #[test]
    fn truncate_keeps_five_bytes_at_each_end() {
        assert_eq!(
            truncate_string_for_logs(b"abcdefghijk"),
            b"abcde...ghijk".to_vec()
        );
        assert_eq!(
            truncate_string_for_logs(&[0xff, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xfe]),
            [0xff, 0x00, 1, 2, 3, b'.', b'.', b'.', 6, 7, 8, 9, 0xfe].to_vec()
        );
    }

    #[test]
    fn target_service_and_connectivity_names() {
        assert_eq!(
            target_service_to_string(TargetService::ENROLLMENT),
            "[Enrollment]"
        );
        assert_eq!(
            target_service_to_string(TargetService::DEVICE_SYNC),
            "[DeviceSync]"
        );
        assert_eq!(
            target_service_to_string(TargetService(7)),
            "[Unknown TargetService value 7]"
        );
        assert_eq!(
            connectivity_status_to_string(ConnectivityStatus::ONLINE),
            "[Online]"
        );
        assert_eq!(
            connectivity_status_to_string(ConnectivityStatus(9)),
            "[Unknown ConnectivityStatus value 9]"
        );
    }

    #[test]
    fn invocation_reason_names() {
        assert_eq!(
            invocation_reason_to_string(Reason::FAST_PERIODIC),
            "[Fast periodic]"
        );
        assert_eq!(
            invocation_reason_to_string(Reason::PROXIMITY_PERIODIC),
            "[Proximity periodic]"
        );
        assert_eq!(
            invocation_reason_to_string(Reason(16)),
            "[Unknown InvocationReason value 16]"
        );
    }

    #[test]
    fn policy_reference_dictionary_and_text() {
        let policy = PolicyReference {
            name: "policy".to_string(),
            version: 3,
        };
        let dict = policy_reference_to_readable_dictionary(&policy);
        assert_eq!(dict.get("Name"), Some(&Value::String("policy".to_string())));
        assert_eq!(dict.get("Version"), Some(&Value::Int(3)));
        assert_eq!(
            policy_reference_to_log_string(&policy),
            r#"{"Name":"policy","Version":3}"#
        );
    }

    #[test]
    fn invoke_next_dictionary() {
        let invoke_next = InvokeNext {
            service: TargetService::DEVICE_SYNC,
            key_name: "key".to_string(),
        };
        let dict = invoke_next_to_readable_dictionary(&invoke_next);
        assert_eq!(dict.get("Target service").map(text), Some("[DeviceSync]"));
        assert_eq!(dict.get("Key name").map(text), Some("key"));
    }

    #[test]
    fn client_directive_falls_back_when_durations_do_not_format() {
        let directive = ClientDirective {
            policy_reference: None,
            checkin_delay_millis: 999,
            retry_attempts: 2,
            retry_period_millis: 999,
            create_time_millis: 1000,
            invoke_next: vec![InvokeNext {
                service: TargetService::ENROLLMENT,
                key_name: "k".to_string(),
            }],
        };
        let dict = client_directive_to_readable_dictionary(&FakeFormatter, &directive);
        // The next enrollment is left out when it cannot be formatted.
        assert!(!dict.contains_key("Next enrollment"));
        assert_eq!(
            dict.get("Failure retry delay").map(text),
            Some("[Error formatting time 999ms]")
        );
        assert_eq!(
            dict.get("Immediate failure retry attempts"),
            Some(&Value::Int(2))
        );
        assert_eq!(
            dict.get("Directive creation time").map(text),
            Some("time:1")
        );
        let Some(Value::List(list)) = dict.get("Invoke next list") else {
            panic!("no invoke next list");
        };
        assert_eq!(list.len(), 1);
        let Some(Value::Dict(policy)) = dict.get("Policy reference") else {
            panic!("no policy reference");
        };
        assert_eq!(policy.get("Version"), Some(&Value::Int(0)));
    }

    #[test]
    fn client_directive_formats_durations_that_can_be_formatted() {
        let directive = ClientDirective {
            checkin_delay_millis: 40,
            retry_period_millis: 50,
            ..ClientDirective::default()
        };
        let dict = client_directive_to_readable_dictionary(&FakeFormatter, &directive);
        assert_eq!(dict.get("Next enrollment").map(text), Some("40ms"));
        assert_eq!(dict.get("Failure retry delay").map(text), Some("50ms"));
    }

    #[test]
    fn device_metadata_packet_truncates_the_encodings() {
        let packet = DeviceMetadataPacket {
            device_id: "device".to_string(),
            encrypted_metadata: vec![],
            need_group_private_key: true,
            device_public_key: vec![0; 12],
            device_name: "name".to_string(),
        };
        let dict = device_metadata_packet_to_readable_dictionary(&packet);
        assert_eq!(dict.get("Encrypted metadata").map(text), Some("[Empty]"));
        assert_eq!(
            dict.get("DeviceSync:BetterTogether device public key")
                .map(text),
            Some("AAAAA...AAAAA")
        );
        assert_eq!(
            dict.get("Needs group private key?"),
            Some(&Value::Bool(true))
        );
        assert_eq!(dict.get("Instance ID").map(text), Some("device"));
        assert_eq!(dict.get("Device name").map(text), Some("name"));
    }

    #[test]
    fn encrypted_group_private_key_hash_is_a_decimal_string() {
        let key = EncryptedGroupPrivateKey {
            recipient_device_id: "r".to_string(),
            sender_device_id: "s".to_string(),
            encrypted_private_key: b"abc".to_vec(),
            group_public_key_hash: -5,
        };
        let dict = encrypted_group_private_key_to_readable_dictionary(&key);
        assert_eq!(dict.get("Group public key hash").map(text), Some("-5"));
        assert_eq!(
            dict.get("Encrypted group private key").map(text),
            Some("YWJj")
        );
    }

    #[test]
    fn sync_metadata_response_marks_missing_parts_as_not_sent() {
        let response = SyncMetadataResponse {
            encrypted_metadata: vec![],
            group_public_key: vec![],
            encrypted_group_private_key: None,
            freshness_token: b"token".to_vec(),
            client_directive: None,
        };
        let dict = sync_metadata_response_to_readable_dictionary(&FakeFormatter, &response);
        assert_eq!(
            dict.get("Encrypted group private key").map(text),
            Some("[Not sent]")
        );
        assert_eq!(dict.get("Client directive").map(text), Some("[Not sent]"));
        assert_eq!(dict.get("Group public key").map(text), Some(""));
        assert_eq!(dict.get("Freshness token").map(text), Some("dG9rZW4="));
    }

    #[test]
    fn feature_status_and_batch_dictionaries() {
        let status = DeviceFeatureStatus_FeatureStatus {
            feature_type: "feature".to_string(),
            enabled: false,
            last_modified_time_millis: 7000,
            enable_exclusively: true,
        };
        let dict = feature_status_to_readable_dictionary(&FakeFormatter, &status);
        assert_eq!(dict.get("Feature type").map(text), Some("feature"));
        assert_eq!(dict.get("Enabled?"), Some(&Value::Bool(false)));
        assert_eq!(
            dict.get("Last modified time (BatchGet* only)").map(text),
            Some("time:7")
        );
        assert_eq!(
            dict.get("Enable exclusively (BatchSet* only)?"),
            Some(&Value::Bool(true))
        );

        let device = DeviceFeatureStatus {
            device_id: "d".to_string(),
            feature_statuses: vec![status],
        };
        let device_dict = device_feature_status_to_readable_dictionary(&FakeFormatter, &device);
        assert_eq!(device_dict.get("Instance ID").map(text), Some("d"));
        let batch = batch_get_feature_statuses_response_to_readable_dictionary(
            &FakeFormatter,
            &BatchGetFeatureStatusesResponse {
                device_feature_statuses: vec![device],
            },
        );
        let Some(Value::List(list)) = batch.get("Device feature statuses list") else {
            panic!("no list");
        };
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn device_activity_status_times() {
        let status = DeviceActivityStatus {
            device_id: "d".to_string(),
            last_activity_time_sec: 42,
            connectivity_status: ConnectivityStatus::OFFLINE,
            last_update_time: Some(Timestamp {
                seconds: 5,
                nanos: 1_500_000,
            }),
        };
        let dict = device_activity_status_to_readable_dictionary(&FakeFormatter, &status);
        assert_eq!(dict.get("Last activity time").map(text), Some("time:42"));
        assert_eq!(dict.get("Connectivity status").map(text), Some("[Offline]"));
        assert_eq!(dict.get("Last update time").map(text), Some("time:5"));

        // A missing update time is the default timestamp, which is the null time.
        let missing = DeviceActivityStatus {
            last_update_time: None,
            ..status
        };
        let dict = device_activity_status_to_readable_dictionary(&FakeFormatter, &missing);
        assert_eq!(dict.get("Last update time").map(text), Some("time:0"));

        let response = get_devices_activity_status_response_to_readable_dictionary(
            &FakeFormatter,
            &GetDevicesActivityStatusResponse {
                device_activity_statuses: vec![missing],
            },
        );
        let Some(Value::List(list)) = response.get("Device activity statuses") else {
            panic!("no list");
        };
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn beacon_seed_and_metadata_dictionaries() {
        let seed = BeaconSeed {
            data: vec![0; 12],
            start_time_millis: 0,
            end_time_millis: 1_000,
            ..Default::default()
        };
        let dict = beacon_seed_to_readable_dictionary(&FakeFormatter, &seed);
        assert_eq!(dict.get("Data").map(text), Some("AAAAA...AAAAA"));
        assert_eq!(dict.get("Start time").map(text), Some("time:0"));
        assert_eq!(dict.get("End time").map(text), Some("time:1"));

        let metadata = BetterTogetherDeviceMetadata {
            public_key: b"key".to_vec(),
            no_pii_device_name: "pixel".to_string(),
            bluetooth_public_address: "00:11".to_string(),
            beacon_seeds: vec![seed],
            ..Default::default()
        };
        let dict =
            better_together_device_metadata_to_readable_dictionary(&FakeFormatter, &metadata);
        assert_eq!(dict.get("Public key").map(text), Some("a2V5"));
        assert_eq!(dict.get("PII-free device name").map(text), Some("pixel"));
        assert_eq!(dict.get("Bluetooth MAC address").map(text), Some("00:11"));
        let Some(Value::List(seeds)) = dict.get("Beacon seeds") else {
            panic!("no seeds");
        };
        assert_eq!(seeds.len(), 1);
    }

    #[test]
    fn log_strings_are_compact_json() {
        let invoke_next = InvokeNext {
            service: TargetService::ENROLLMENT,
            key_name: "k".to_string(),
        };
        assert_eq!(
            invoke_next_to_log_string(&invoke_next),
            r#"{"Key name":"k","Target service":"[Enrollment]"}"#
        );
        assert_eq!(
            connectivity_status_to_log_string(ConnectivityStatus::UNKNOWN_CONNECTIVITY),
            "[Unknown connectivity]"
        );
        assert_eq!(invocation_reason_to_log_string(Reason::MANUAL), "[Manual]");
        let key = EncryptedGroupPrivateKey::default();
        assert!(encrypted_group_private_key_to_log_string(&key).starts_with('{'));
        let packet = DeviceMetadataPacket::default();
        assert!(device_metadata_packet_to_log_string(&packet)
            .contains("\"Encrypted metadata\":\"[Empty]\""));
        let status = DeviceFeatureStatus::default();
        assert!(
            device_feature_status_to_log_string(&FakeFormatter, &status).contains("Instance ID")
        );
    }
}
