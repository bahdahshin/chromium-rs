// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/software_feature.h` and `.cc`.

use std::fmt;

use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::SoftwareFeature as CryptAuthSoftwareFeature;

/// Multi-device features. "Host" is the device (typically an Android phone)
/// that provides the functionality, and "client" is the device (typically a
/// Chromebook) that receives it.
///
/// The numerical values must not change, because they are stored persistently.
/// Value 0 is skipped for legacy reasons.
///
/// This type should always be preferred over the `cryptauth::SoftwareFeature`
/// proto, except when communicating with the CryptAuth server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SoftwareFeature {
    /// Support for multi-device features in general.
    BetterTogetherHost = 1,
    BetterTogetherClient = 2,
    /// Smart Lock, which unlocks or signs in to a Chromebook with an Android phone.
    SmartLockHost = 3,
    SmartLockClient = 4,
    /// Instant Tethering, which uses an Android phone's Internet connection.
    InstantTetheringHost = 5,
    InstantTetheringClient = 6,
    /// Messages for Web, which syncs messages between a phone and a Chromebook.
    MessagesForWebHost = 7,
    MessagesForWebClient = 8,
    /// Phone Hub, which shows phone metadata on the Chrome OS UI.
    PhoneHubHost = 9,
    PhoneHubClient = 10,
    /// Wifi Sync with Android, which syncs Wi-Fi network configurations.
    WifiSyncHost = 11,
    WifiSyncClient = 12,
    /// Eche.
    EcheHost = 13,
    EcheClient = 14,
    /// Camera Roll, which shows recent photos and videos in the Phone Hub tray.
    PhoneHubCameraRollHost = 15,
    PhoneHubCameraRollClient = 16,
}

/// `FromCryptAuthFeature()`. The C++ code hits `NOTREACHED()` for
/// `UNKNOWN_FEATURE` and for numbers that are not features; here both give
/// `None`.
pub fn from_cryptauth_feature(
    cryptauth_feature: CryptAuthSoftwareFeature,
) -> Option<SoftwareFeature> {
    Some(match cryptauth_feature {
        CryptAuthSoftwareFeature::BETTER_TOGETHER_HOST => SoftwareFeature::BetterTogetherHost,
        CryptAuthSoftwareFeature::BETTER_TOGETHER_CLIENT => SoftwareFeature::BetterTogetherClient,
        CryptAuthSoftwareFeature::EASY_UNLOCK_HOST => SoftwareFeature::SmartLockHost,
        CryptAuthSoftwareFeature::EASY_UNLOCK_CLIENT => SoftwareFeature::SmartLockClient,
        CryptAuthSoftwareFeature::MAGIC_TETHER_HOST => SoftwareFeature::InstantTetheringHost,
        CryptAuthSoftwareFeature::MAGIC_TETHER_CLIENT => SoftwareFeature::InstantTetheringClient,
        CryptAuthSoftwareFeature::SMS_CONNECT_HOST => SoftwareFeature::MessagesForWebHost,
        CryptAuthSoftwareFeature::SMS_CONNECT_CLIENT => SoftwareFeature::MessagesForWebClient,
        CryptAuthSoftwareFeature::PHONE_HUB_HOST => SoftwareFeature::PhoneHubHost,
        CryptAuthSoftwareFeature::PHONE_HUB_CLIENT => SoftwareFeature::PhoneHubClient,
        CryptAuthSoftwareFeature::WIFI_SYNC_HOST => SoftwareFeature::WifiSyncHost,
        CryptAuthSoftwareFeature::WIFI_SYNC_CLIENT => SoftwareFeature::WifiSyncClient,
        CryptAuthSoftwareFeature::ECHE_HOST => SoftwareFeature::EcheHost,
        CryptAuthSoftwareFeature::ECHE_CLIENT => SoftwareFeature::EcheClient,
        CryptAuthSoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST => {
            SoftwareFeature::PhoneHubCameraRollHost
        }
        CryptAuthSoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT => {
            SoftwareFeature::PhoneHubCameraRollClient
        }
        _ => return None,
    })
}

/// `ToCryptAuthFeature()`.
pub fn to_cryptauth_feature(multidevice_feature: SoftwareFeature) -> CryptAuthSoftwareFeature {
    match multidevice_feature {
        SoftwareFeature::BetterTogetherHost => CryptAuthSoftwareFeature::BETTER_TOGETHER_HOST,
        SoftwareFeature::BetterTogetherClient => CryptAuthSoftwareFeature::BETTER_TOGETHER_CLIENT,
        SoftwareFeature::SmartLockHost => CryptAuthSoftwareFeature::EASY_UNLOCK_HOST,
        SoftwareFeature::SmartLockClient => CryptAuthSoftwareFeature::EASY_UNLOCK_CLIENT,
        SoftwareFeature::InstantTetheringHost => CryptAuthSoftwareFeature::MAGIC_TETHER_HOST,
        SoftwareFeature::InstantTetheringClient => CryptAuthSoftwareFeature::MAGIC_TETHER_CLIENT,
        SoftwareFeature::MessagesForWebHost => CryptAuthSoftwareFeature::SMS_CONNECT_HOST,
        SoftwareFeature::MessagesForWebClient => CryptAuthSoftwareFeature::SMS_CONNECT_CLIENT,
        SoftwareFeature::PhoneHubHost => CryptAuthSoftwareFeature::PHONE_HUB_HOST,
        SoftwareFeature::PhoneHubClient => CryptAuthSoftwareFeature::PHONE_HUB_CLIENT,
        SoftwareFeature::WifiSyncHost => CryptAuthSoftwareFeature::WIFI_SYNC_HOST,
        SoftwareFeature::WifiSyncClient => CryptAuthSoftwareFeature::WIFI_SYNC_CLIENT,
        SoftwareFeature::EcheHost => CryptAuthSoftwareFeature::ECHE_HOST,
        SoftwareFeature::EcheClient => CryptAuthSoftwareFeature::ECHE_CLIENT,
        SoftwareFeature::PhoneHubCameraRollHost => {
            CryptAuthSoftwareFeature::PHONE_HUB_CAMERA_ROLL_HOST
        }
        SoftwareFeature::PhoneHubCameraRollClient => {
            CryptAuthSoftwareFeature::PHONE_HUB_CAMERA_ROLL_CLIENT
        }
    }
}

impl fmt::Display for SoftwareFeature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SoftwareFeature::BetterTogetherHost => "[Better Together host]",
            SoftwareFeature::BetterTogetherClient => "[Better Together client]",
            SoftwareFeature::SmartLockHost => "[Smart Lock host]",
            SoftwareFeature::SmartLockClient => "[Smart Lock client]",
            SoftwareFeature::InstantTetheringHost => "[Instant Tethering host]",
            SoftwareFeature::InstantTetheringClient => "[Instant Tethering client]",
            SoftwareFeature::MessagesForWebHost => "[Messages for Web host]",
            SoftwareFeature::MessagesForWebClient => "[Messages for Web client]",
            SoftwareFeature::PhoneHubHost => "[Phone Hub host]",
            SoftwareFeature::PhoneHubClient => "[Phone Hub client]",
            SoftwareFeature::WifiSyncHost => "[Wifi Sync host]",
            SoftwareFeature::WifiSyncClient => "[Wifi Sync client]",
            SoftwareFeature::EcheHost => "[Eche host]",
            SoftwareFeature::EcheClient => "[Eche client]",
            SoftwareFeature::PhoneHubCameraRollHost => "[Phone Hub Camera Roll host]",
            SoftwareFeature::PhoneHubCameraRollClient => "[Phone Hub Camera Roll client]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_map_to_cryptauth_and_back() {
        let feature = SoftwareFeature::PhoneHubCameraRollClient;
        let proto = to_cryptauth_feature(feature);
        assert_eq!(proto.0, 16);
        assert_eq!(from_cryptauth_feature(proto), Some(feature));
        assert_eq!(
            from_cryptauth_feature(CryptAuthSoftwareFeature::UNKNOWN_FEATURE),
            None
        );
        assert_eq!(from_cryptauth_feature(CryptAuthSoftwareFeature(99)), None);
    }

    #[test]
    fn display_text_matches_log_format() {
        assert_eq!(SoftwareFeature::EcheHost.to_string(), "[Eche host]");
    }
}
