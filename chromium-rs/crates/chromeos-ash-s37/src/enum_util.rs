// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/proto/enum_util.h` and `.cc`.
//!
//! The C++ stream operators return their text as `&'static str`.

use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::{
    DeviceType, SoftwareFeature,
};

/// `operator<<(std::ostream&, const cryptauth::SoftwareFeature&)`.
pub fn software_feature_to_log_string(software_feature: SoftwareFeature) -> &'static str {
    match software_feature {
        SoftwareFeature::BETTER_TOGETHER_HOST => "[Better Together host]",
        SoftwareFeature::BETTER_TOGETHER_CLIENT => "[Better Together client]",
        SoftwareFeature::EASY_UNLOCK_HOST => "[EasyUnlock host]",
        SoftwareFeature::EASY_UNLOCK_CLIENT => "[EasyUnlock client]",
        SoftwareFeature::MAGIC_TETHER_HOST => "[Instant Tethering host]",
        SoftwareFeature::MAGIC_TETHER_CLIENT => "[Instant Tethering client]",
        SoftwareFeature::SMS_CONNECT_HOST => "[SMS Connect host]",
        SoftwareFeature::SMS_CONNECT_CLIENT => "[SMS Connect client]",
        SoftwareFeature::PHONE_HUB_HOST => "[Phone Hub host]",
        SoftwareFeature::PHONE_HUB_CLIENT => "[Phone Hub client]",
        SoftwareFeature::WIFI_SYNC_HOST => "[Wifi Sync host]",
        SoftwareFeature::WIFI_SYNC_CLIENT => "[Wifi Sync client]",
        SoftwareFeature::ECHE_HOST => "[Eche host]",
        SoftwareFeature::ECHE_CLIENT => "[Eche client]",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST => "[Phone Hub Camera Roll host]",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT => "[Phone Hub Camera Roll client]",
        _ => "[unknown software feature]",
    }
}

/// `SoftwareFeatureStringToEnum`. Unlisted strings give `UNKNOWN_FEATURE`.
pub fn software_feature_string_to_enum(software_feature_as_string: &str) -> SoftwareFeature {
    match software_feature_as_string {
        "betterTogetherHost" => SoftwareFeature::BETTER_TOGETHER_HOST,
        "betterTogetherClient" => SoftwareFeature::BETTER_TOGETHER_CLIENT,
        "easyUnlockHost" => SoftwareFeature::EASY_UNLOCK_HOST,
        "easyUnlockClient" => SoftwareFeature::EASY_UNLOCK_CLIENT,
        "magicTetherHost" => SoftwareFeature::MAGIC_TETHER_HOST,
        "magicTetherClient" => SoftwareFeature::MAGIC_TETHER_CLIENT,
        "smsConnectHost" => SoftwareFeature::SMS_CONNECT_HOST,
        "smsConnectClient" => SoftwareFeature::SMS_CONNECT_CLIENT,
        "phoneHubHost" => SoftwareFeature::PHONE_HUB_HOST,
        "phoneHubClient" => SoftwareFeature::PHONE_HUB_CLIENT,
        "wifiSyncHost" => SoftwareFeature::WIFI_SYNC_HOST,
        "wifiSyncClient" => SoftwareFeature::WIFI_SYNC_CLIENT,
        "phoneHubCameraRollHost" => SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST,
        "phoneHubCameraRollClient" => SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT,
        _ => SoftwareFeature::UNKNOWN_FEATURE,
    }
}

/// `SoftwareFeatureEnumToString`. Values that are not listed give
/// `"unknownFeature"`.
pub fn software_feature_enum_to_string(software_feature: SoftwareFeature) -> &'static str {
    match software_feature {
        SoftwareFeature::BETTER_TOGETHER_HOST => "betterTogetherHost",
        SoftwareFeature::BETTER_TOGETHER_CLIENT => "betterTogetherClient",
        SoftwareFeature::EASY_UNLOCK_HOST => "easyUnlockHost",
        SoftwareFeature::EASY_UNLOCK_CLIENT => "easyUnlockClient",
        SoftwareFeature::MAGIC_TETHER_HOST => "magicTetherHost",
        SoftwareFeature::MAGIC_TETHER_CLIENT => "magicTetherClient",
        SoftwareFeature::SMS_CONNECT_HOST => "smsConnectHost",
        SoftwareFeature::SMS_CONNECT_CLIENT => "smsConnectClient",
        SoftwareFeature::PHONE_HUB_HOST => "phoneHubHost",
        SoftwareFeature::PHONE_HUB_CLIENT => "phoneHubClient",
        SoftwareFeature::WIFI_SYNC_HOST => "wifiSyncHost",
        SoftwareFeature::WIFI_SYNC_CLIENT => "wifiSyncClient",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST => "phoneHubCameraRollHost",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT => "phoneHubCameraRollClient",
        _ => "unknownFeature",
    }
}

/// `SoftwareFeatureEnumToStringAllCaps`. Values that are not listed give
/// `"UNKNOWN_FEATURE"`.
pub fn software_feature_enum_to_string_all_caps(software_feature: SoftwareFeature) -> &'static str {
    match software_feature {
        SoftwareFeature::BETTER_TOGETHER_HOST => "BETTER_TOGETHER_HOST",
        SoftwareFeature::BETTER_TOGETHER_CLIENT => "BETTER_TOGETHER_CLIENT",
        SoftwareFeature::EASY_UNLOCK_HOST => "EASY_UNLOCK_HOST",
        SoftwareFeature::EASY_UNLOCK_CLIENT => "EASY_UNLOCK_CLIENT",
        SoftwareFeature::MAGIC_TETHER_HOST => "MAGIC_TETHER_HOST",
        SoftwareFeature::MAGIC_TETHER_CLIENT => "MAGIC_TETHER_CLIENT",
        SoftwareFeature::SMS_CONNECT_HOST => "SMS_CONNECT_HOST",
        SoftwareFeature::SMS_CONNECT_CLIENT => "SMS_CONNECT_CLIENT",
        SoftwareFeature::PHONE_HUB_HOST => "PHONE_HUB_HOST",
        SoftwareFeature::PHONE_HUB_CLIENT => "PHONE_HUB_CLIENT",
        SoftwareFeature::WIFI_SYNC_HOST => "WIFI_SYNC_HOST",
        SoftwareFeature::WIFI_SYNC_CLIENT => "WIFI_SYNC_CLIENT",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST => "PHONE_HUB_CAMERA_ROLL_HOST",
        SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT => "PHONE_HUB_CAMERA_ROLL_CLIENT",
        _ => "UNKNOWN_FEATURE",
    }
}

/// `operator<<(std::ostream&, const cryptauth::DeviceType&)`.
pub fn device_type_to_log_string(device_type: DeviceType) -> &'static str {
    match device_type {
        DeviceType::ANDROID => "[Android]",
        DeviceType::CHROME => "[Chrome]",
        DeviceType::IOS => "[iOS]",
        DeviceType::BROWSER => "[Browser]",
        _ => "[Unknown device type]",
    }
}

/// `DeviceTypeStringToEnum`. Unlisted strings give `UNKNOWN`.
pub fn device_type_string_to_enum(device_type_as_string: &str) -> DeviceType {
    match device_type_as_string {
        "android" => DeviceType::ANDROID,
        "chrome" => DeviceType::CHROME,
        "ios" => DeviceType::IOS,
        "browser" => DeviceType::BROWSER,
        _ => DeviceType::UNKNOWN,
    }
}

/// `DeviceTypeEnumToString`. Values that are not listed give `"unknown"`.
pub fn device_type_enum_to_string(device_type: DeviceType) -> &'static str {
    match device_type {
        DeviceType::ANDROID => "android",
        DeviceType::CHROME => "chrome",
        DeviceType::IOS => "ios",
        DeviceType::BROWSER => "browser",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_feature_round_trip_is_consistent() {
        let all = [
            SoftwareFeature::BETTER_TOGETHER_HOST,
            SoftwareFeature::BETTER_TOGETHER_CLIENT,
            SoftwareFeature::EASY_UNLOCK_HOST,
            SoftwareFeature::EASY_UNLOCK_CLIENT,
            SoftwareFeature::MAGIC_TETHER_HOST,
            SoftwareFeature::MAGIC_TETHER_CLIENT,
            SoftwareFeature::SMS_CONNECT_HOST,
            SoftwareFeature::SMS_CONNECT_CLIENT,
            SoftwareFeature::PHONE_HUB_HOST,
            SoftwareFeature::PHONE_HUB_CLIENT,
            SoftwareFeature::WIFI_SYNC_HOST,
            SoftwareFeature::WIFI_SYNC_CLIENT,
            SoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST,
            SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT,
        ];
        for feature in all {
            let text = software_feature_enum_to_string(feature);
            assert_eq!(software_feature_string_to_enum(text), feature);
        }
    }

    #[test]
    fn software_feature_strings() {
        assert_eq!(
            software_feature_enum_to_string(SoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT),
            "phoneHubCameraRollClient"
        );
        assert_eq!(
            software_feature_enum_to_string_all_caps(SoftwareFeature::ECHE_HOST),
            "UNKNOWN_FEATURE"
        );
        assert_eq!(
            software_feature_enum_to_string_all_caps(SoftwareFeature::WIFI_SYNC_HOST),
            "WIFI_SYNC_HOST"
        );
        assert_eq!(
            software_feature_enum_to_string(SoftwareFeature::ECHE_HOST),
            "unknownFeature"
        );
        assert_eq!(
            software_feature_string_to_enum("ecHeHost"),
            SoftwareFeature::UNKNOWN_FEATURE
        );
        assert_eq!(
            software_feature_to_log_string(SoftwareFeature::ECHE_CLIENT),
            "[Eche client]"
        );
        assert_eq!(
            software_feature_to_log_string(SoftwareFeature(999)),
            "[unknown software feature]"
        );
    }

    #[test]
    fn device_type_strings() {
        assert_eq!(device_type_string_to_enum("ios"), DeviceType::IOS);
        assert_eq!(device_type_string_to_enum("IOS"), DeviceType::UNKNOWN);
        assert_eq!(device_type_enum_to_string(DeviceType::BROWSER), "browser");
        assert_eq!(device_type_enum_to_string(DeviceType(77)), "unknown");
        assert_eq!(device_type_to_log_string(DeviceType::ANDROID), "[Android]");
        assert_eq!(
            device_type_to_log_string(DeviceType::UNKNOWN),
            "[Unknown device type]"
        );
    }
}
