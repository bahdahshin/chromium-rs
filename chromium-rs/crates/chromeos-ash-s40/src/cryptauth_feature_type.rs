// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_feature_type.{h,cc}`.
//!
//! The C++ keeps the sets in function-local statics that read the global
//! `base::FeatureList`. Here the feature list is passed in, and the sets are
//! computed on each call. The hash is taken from a [`Primitives`]
//! implementation, as `crypto::hash::Sha256` is in the C++.

use std::collections::BTreeMap;
use std::fmt;

use ash_constants_s1::ash_features::{is_phone_hub_enabled, is_wifi_sync_android_enabled};
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromium_base::feature::FeatureList;
use chromium_base::strings::base64url_encode;
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;

/// The BetterTogether feature types used by the CryptAuth v2 backend. Each
/// feature has a separate type for the "supported" state and "enabled" state.
///
/// The numeric values are persisted to logs and must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CryptAuthFeatureType {
    // Support for multi-device features in general.
    BetterTogetherHostSupported = 0,
    BetterTogetherHostEnabled = 1,
    BetterTogetherClientSupported = 2,
    BetterTogetherClientEnabled = 3,
    // Smart Lock.
    EasyUnlockHostSupported = 4,
    EasyUnlockHostEnabled = 5,
    EasyUnlockClientSupported = 6,
    EasyUnlockClientEnabled = 7,
    // Instant Tethering.
    MagicTetherHostSupported = 8,
    MagicTetherHostEnabled = 9,
    MagicTetherClientSupported = 10,
    MagicTetherClientEnabled = 11,
    // Messages for Web.
    SmsConnectHostSupported = 12,
    SmsConnectHostEnabled = 13,
    SmsConnectClientSupported = 14,
    SmsConnectClientEnabled = 15,
    // Phone Hub.
    PhoneHubHostSupported = 16,
    PhoneHubHostEnabled = 17,
    PhoneHubClientSupported = 18,
    PhoneHubClientEnabled = 19,
    // Wifi Sync with Android.
    WifiSyncHostSupported = 20,
    WifiSyncHostEnabled = 21,
    WifiSyncClientSupported = 22,
    WifiSyncClientEnabled = 23,
    // Eche.
    EcheHostSupported = 24,
    EcheHostEnabled = 25,
    EcheClientSupported = 26,
    EcheClientEnabled = 27,
    // Camera Roll.
    PhoneHubCameraRollHostSupported = 28,
    PhoneHubCameraRollHostEnabled = 29,
    PhoneHubCameraRollClientSupported = 30,
    PhoneHubCameraRollClientEnabled = 31,
}

/// `CryptAuthFeatureType::kMinValue`.
pub const CRYPTAUTH_FEATURE_TYPE_MIN_VALUE: CryptAuthFeatureType =
    CryptAuthFeatureType::BetterTogetherHostSupported;
/// `CryptAuthFeatureType::kMaxValue`.
pub const CRYPTAUTH_FEATURE_TYPE_MAX_VALUE: CryptAuthFeatureType =
    CryptAuthFeatureType::PhoneHubCameraRollClientEnabled;

/// Every feature type, in numeric order.
const ALL_FEATURE_TYPES: [CryptAuthFeatureType; 32] = [
    CryptAuthFeatureType::BetterTogetherHostSupported,
    CryptAuthFeatureType::BetterTogetherHostEnabled,
    CryptAuthFeatureType::BetterTogetherClientSupported,
    CryptAuthFeatureType::BetterTogetherClientEnabled,
    CryptAuthFeatureType::EasyUnlockHostSupported,
    CryptAuthFeatureType::EasyUnlockHostEnabled,
    CryptAuthFeatureType::EasyUnlockClientSupported,
    CryptAuthFeatureType::EasyUnlockClientEnabled,
    CryptAuthFeatureType::MagicTetherHostSupported,
    CryptAuthFeatureType::MagicTetherHostEnabled,
    CryptAuthFeatureType::MagicTetherClientSupported,
    CryptAuthFeatureType::MagicTetherClientEnabled,
    CryptAuthFeatureType::SmsConnectHostSupported,
    CryptAuthFeatureType::SmsConnectHostEnabled,
    CryptAuthFeatureType::SmsConnectClientSupported,
    CryptAuthFeatureType::SmsConnectClientEnabled,
    CryptAuthFeatureType::PhoneHubHostSupported,
    CryptAuthFeatureType::PhoneHubHostEnabled,
    CryptAuthFeatureType::PhoneHubClientSupported,
    CryptAuthFeatureType::PhoneHubClientEnabled,
    CryptAuthFeatureType::WifiSyncHostSupported,
    CryptAuthFeatureType::WifiSyncHostEnabled,
    CryptAuthFeatureType::WifiSyncClientSupported,
    CryptAuthFeatureType::WifiSyncClientEnabled,
    CryptAuthFeatureType::EcheHostSupported,
    CryptAuthFeatureType::EcheHostEnabled,
    CryptAuthFeatureType::EcheClientSupported,
    CryptAuthFeatureType::EcheClientEnabled,
    CryptAuthFeatureType::PhoneHubCameraRollHostSupported,
    CryptAuthFeatureType::PhoneHubCameraRollHostEnabled,
    CryptAuthFeatureType::PhoneHubCameraRollClientSupported,
    CryptAuthFeatureType::PhoneHubCameraRollClientEnabled,
];

impl CryptAuthFeatureType {
    fn bit(self) -> u32 {
        1u32 << (self as u8)
    }
}

/// `base::EnumSet<CryptAuthFeatureType, kMinValue, kMaxValue>`. Iterates in
/// numeric order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CryptAuthFeatureTypeSet {
    bits: u32,
}

impl CryptAuthFeatureTypeSet {
    /// The empty set.
    pub fn new() -> Self {
        Self { bits: 0 }
    }

    /// `EnumSet::All()`.
    pub fn all() -> Self {
        Self { bits: u32::MAX }
    }

    /// `EnumSet::Has()`.
    pub fn has(&self, feature_type: CryptAuthFeatureType) -> bool {
        self.bits & feature_type.bit() != 0
    }

    /// `EnumSet::Put()`.
    pub fn put(&mut self, feature_type: CryptAuthFeatureType) {
        self.bits |= feature_type.bit();
    }

    /// `EnumSet::PutAll()`.
    pub fn put_all(&mut self, feature_types: &[CryptAuthFeatureType]) {
        for feature_type in feature_types {
            self.put(*feature_type);
        }
    }

    /// `EnumSet::size()`.
    pub fn len(&self) -> usize {
        self.bits.count_ones() as usize
    }

    /// `EnumSet::empty()`.
    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// Iterates in numeric order.
    pub fn iter(&self) -> impl Iterator<Item = CryptAuthFeatureType> + '_ {
        ALL_FEATURE_TYPES
            .iter()
            .copied()
            .filter(move |feature_type| self.has(*feature_type))
    }
}

/// `base::Union`.
pub fn union(a: CryptAuthFeatureTypeSet, b: CryptAuthFeatureTypeSet) -> CryptAuthFeatureTypeSet {
    CryptAuthFeatureTypeSet {
        bits: a.bits | b.bits,
    }
}

/// `base::Intersection`.
pub fn intersection(
    a: CryptAuthFeatureTypeSet,
    b: CryptAuthFeatureTypeSet,
) -> CryptAuthFeatureTypeSet {
    CryptAuthFeatureTypeSet {
        bits: a.bits & b.bits,
    }
}

/// `GetAllCryptAuthFeatureTypes()`.
pub fn get_all_cryptauth_feature_types(features: &FeatureList) -> CryptAuthFeatureTypeSet {
    union(
        get_supported_cryptauth_feature_types(features),
        get_enabled_cryptauth_feature_types(features),
    )
}

/// `GetSupportedCryptAuthFeatureTypes()`.
pub fn get_supported_cryptauth_feature_types(features: &FeatureList) -> CryptAuthFeatureTypeSet {
    use CryptAuthFeatureType::*;
    let mut supported_set = CryptAuthFeatureTypeSet::new();
    supported_set.put_all(&[
        BetterTogetherHostSupported,
        BetterTogetherClientSupported,
        EasyUnlockHostSupported,
        EasyUnlockClientSupported,
        MagicTetherHostSupported,
        MagicTetherClientSupported,
        SmsConnectHostSupported,
        SmsConnectClientSupported,
        EcheHostSupported,
        EcheClientSupported,
        PhoneHubCameraRollHostSupported,
        PhoneHubCameraRollClientSupported,
    ]);
    if is_phone_hub_enabled(features) {
        supported_set.put_all(&[PhoneHubHostSupported, PhoneHubClientSupported]);
    }
    if is_wifi_sync_android_enabled(features) {
        supported_set.put_all(&[WifiSyncHostSupported, WifiSyncClientSupported]);
    }
    supported_set
}

/// `GetEnabledCryptAuthFeatureTypes()`.
pub fn get_enabled_cryptauth_feature_types(features: &FeatureList) -> CryptAuthFeatureTypeSet {
    use CryptAuthFeatureType::*;
    let mut enabled_set = CryptAuthFeatureTypeSet::new();
    enabled_set.put_all(&[
        BetterTogetherHostEnabled,
        BetterTogetherClientEnabled,
        EasyUnlockHostEnabled,
        EasyUnlockClientEnabled,
        MagicTetherHostEnabled,
        MagicTetherClientEnabled,
        SmsConnectHostEnabled,
        SmsConnectClientEnabled,
        EcheHostEnabled,
        EcheClientEnabled,
        PhoneHubCameraRollHostEnabled,
        PhoneHubCameraRollClientEnabled,
    ]);
    if is_phone_hub_enabled(features) {
        enabled_set.put_all(&[PhoneHubHostEnabled, PhoneHubClientEnabled]);
    }
    if is_wifi_sync_android_enabled(features) {
        enabled_set.put_all(&[WifiSyncHostEnabled, WifiSyncClientEnabled]);
    }
    enabled_set
}

/// `GetAllCryptAuthFeatureTypeStrings()`: the strings of every feature type in
/// [`get_all_cryptauth_feature_types`], in the same order.
pub fn get_all_cryptauth_feature_type_strings(features: &FeatureList) -> Vec<&'static str> {
    get_all_cryptauth_feature_types(features)
        .iter()
        .map(cryptauth_feature_type_to_string)
        .collect()
}

/// `CryptAuthFeatureTypeToString()`.
pub fn cryptauth_feature_type_to_string(feature_type: CryptAuthFeatureType) -> &'static str {
    use CryptAuthFeatureType::*;
    match feature_type {
        BetterTogetherHostSupported => "BETTER_TOGETHER_HOST_SUPPORTED",
        BetterTogetherHostEnabled => "BETTER_TOGETHER_HOST",
        BetterTogetherClientSupported => "BETTER_TOGETHER_CLIENT_SUPPORTED",
        BetterTogetherClientEnabled => "BETTER_TOGETHER_CLIENT",
        EasyUnlockHostSupported => "EASY_UNLOCK_HOST_SUPPORTED",
        EasyUnlockHostEnabled => "EASY_UNLOCK_HOST",
        EasyUnlockClientSupported => "EASY_UNLOCK_CLIENT_SUPPORTED",
        EasyUnlockClientEnabled => "EASY_UNLOCK_CLIENT",
        MagicTetherHostSupported => "MAGIC_TETHER_HOST_SUPPORTED",
        MagicTetherHostEnabled => "MAGIC_TETHER_HOST",
        MagicTetherClientSupported => "MAGIC_TETHER_CLIENT_SUPPORTED",
        MagicTetherClientEnabled => "MAGIC_TETHER_CLIENT",
        SmsConnectHostSupported => "SMS_CONNECT_HOST_SUPPORTED",
        SmsConnectHostEnabled => "SMS_CONNECT_HOST",
        SmsConnectClientSupported => "SMS_CONNECT_CLIENT_SUPPORTED",
        SmsConnectClientEnabled => "SMS_CONNECT_CLIENT",
        PhoneHubHostSupported => "PHONE_HUB_HOST_SUPPORTED",
        PhoneHubHostEnabled => "PHONE_HUB_HOST",
        PhoneHubClientSupported => "PHONE_HUB_CLIENT_SUPPORTED",
        PhoneHubClientEnabled => "PHONE_HUB_CLIENT",
        WifiSyncHostSupported => "WIFI_SYNC_HOST_SUPPORTED",
        WifiSyncHostEnabled => "WIFI_SYNC_HOST",
        WifiSyncClientSupported => "WIFI_SYNC_CLIENT_SUPPORTED",
        WifiSyncClientEnabled => "WIFI_SYNC_CLIENT",
        EcheHostSupported => "EXO_HOST_SUPPORTED",
        EcheHostEnabled => "EXO_HOST",
        EcheClientSupported => "EXO_CLIENT_SUPPORTED",
        EcheClientEnabled => "EXO_CLIENT",
        PhoneHubCameraRollHostSupported => "PHONE_HUB_CAMERA_ROLL_HOST_SUPPORTED",
        PhoneHubCameraRollHostEnabled => "PHONE_HUB_CAMERA_ROLL_HOST",
        PhoneHubCameraRollClientSupported => "PHONE_HUB_CAMERA_ROLL_CLIENT_SUPPORTED",
        PhoneHubCameraRollClientEnabled => "PHONE_HUB_CAMERA_ROLL_CLIENT",
    }
}

/// `CryptAuthFeatureTypeFromString()`.
pub fn cryptauth_feature_type_from_string(
    feature_type_string: &str,
) -> Option<CryptAuthFeatureType> {
    ALL_FEATURE_TYPES
        .iter()
        .copied()
        .find(|feature_type| cryptauth_feature_type_to_string(*feature_type) == feature_type_string)
}

/// `CryptAuthFeatureTypeToGcmHash()`: the base64url encoding, without padding,
/// of the first 8 bytes of the SHA-256 of the feature type string.
pub fn cryptauth_feature_type_to_gcm_hash(
    primitives: &dyn Primitives,
    feature_type: CryptAuthFeatureType,
) -> String {
    let hash = sha256_hash(
        primitives,
        cryptauth_feature_type_to_string(feature_type).as_bytes(),
    );
    base64url_encode(&hash[..8], false)
}

/// `CryptAuthFeatureTypeFromGcmHash()`. Maps the hash of every feature type in
/// [`get_all_cryptauth_feature_types`] back to its feature type.
pub fn cryptauth_feature_type_from_gcm_hash(
    primitives: &dyn Primitives,
    features: &FeatureList,
    feature_type_hash: &str,
) -> Option<CryptAuthFeatureType> {
    let mut hash_to_feature: BTreeMap<String, CryptAuthFeatureType> = BTreeMap::new();
    for feature_type in get_all_cryptauth_feature_types(features).iter() {
        hash_to_feature.insert(
            cryptauth_feature_type_to_gcm_hash(primitives, feature_type),
            feature_type,
        );
    }
    hash_to_feature.get(feature_type_hash).copied()
}

/// `CryptAuthFeatureTypeToSoftwareFeature()`.
pub fn cryptauth_feature_type_to_software_feature(
    feature_type: CryptAuthFeatureType,
) -> SoftwareFeature {
    use CryptAuthFeatureType::*;
    match feature_type {
        BetterTogetherHostSupported | BetterTogetherHostEnabled => {
            SoftwareFeature::BetterTogetherHost
        }
        BetterTogetherClientSupported | BetterTogetherClientEnabled => {
            SoftwareFeature::BetterTogetherClient
        }
        EasyUnlockHostSupported | EasyUnlockHostEnabled => SoftwareFeature::SmartLockHost,
        EasyUnlockClientSupported | EasyUnlockClientEnabled => SoftwareFeature::SmartLockClient,
        MagicTetherHostSupported | MagicTetherHostEnabled => SoftwareFeature::InstantTetheringHost,
        MagicTetherClientSupported | MagicTetherClientEnabled => {
            SoftwareFeature::InstantTetheringClient
        }
        SmsConnectHostSupported | SmsConnectHostEnabled => SoftwareFeature::MessagesForWebHost,
        SmsConnectClientSupported | SmsConnectClientEnabled => {
            SoftwareFeature::MessagesForWebClient
        }
        PhoneHubHostSupported | PhoneHubHostEnabled => SoftwareFeature::PhoneHubHost,
        PhoneHubClientSupported | PhoneHubClientEnabled => SoftwareFeature::PhoneHubClient,
        WifiSyncHostSupported | WifiSyncHostEnabled => SoftwareFeature::WifiSyncHost,
        WifiSyncClientSupported | WifiSyncClientEnabled => SoftwareFeature::WifiSyncClient,
        EcheHostSupported | EcheHostEnabled => SoftwareFeature::EcheHost,
        EcheClientSupported | EcheClientEnabled => SoftwareFeature::EcheClient,
        PhoneHubCameraRollHostSupported | PhoneHubCameraRollHostEnabled => {
            SoftwareFeature::PhoneHubCameraRollHost
        }
        PhoneHubCameraRollClientSupported | PhoneHubCameraRollClientEnabled => {
            SoftwareFeature::PhoneHubCameraRollClient
        }
    }
}

/// `CryptAuthFeatureTypeFromSoftwareFeature()`: maps to the "enabled" type.
pub fn cryptauth_feature_type_from_software_feature(
    software_feature: SoftwareFeature,
) -> CryptAuthFeatureType {
    use CryptAuthFeatureType::*;
    match software_feature {
        SoftwareFeature::BetterTogetherHost => BetterTogetherHostEnabled,
        SoftwareFeature::BetterTogetherClient => BetterTogetherClientEnabled,
        SoftwareFeature::SmartLockHost => EasyUnlockHostEnabled,
        SoftwareFeature::SmartLockClient => EasyUnlockClientEnabled,
        SoftwareFeature::InstantTetheringHost => MagicTetherHostEnabled,
        SoftwareFeature::InstantTetheringClient => MagicTetherClientEnabled,
        SoftwareFeature::MessagesForWebHost => SmsConnectHostEnabled,
        SoftwareFeature::MessagesForWebClient => SmsConnectClientEnabled,
        SoftwareFeature::PhoneHubHost => PhoneHubHostEnabled,
        SoftwareFeature::PhoneHubClient => PhoneHubClientEnabled,
        SoftwareFeature::WifiSyncHost => WifiSyncHostEnabled,
        SoftwareFeature::WifiSyncClient => WifiSyncClientEnabled,
        SoftwareFeature::EcheHost => EcheHostEnabled,
        SoftwareFeature::EcheClient => EcheClientEnabled,
        SoftwareFeature::PhoneHubCameraRollHost => PhoneHubCameraRollHostEnabled,
        SoftwareFeature::PhoneHubCameraRollClient => PhoneHubCameraRollClientEnabled,
    }
}

impl fmt::Display for CryptAuthFeatureType {
    /// `operator<<`: writes the string of the feature type.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(cryptauth_feature_type_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    // The base64url encoded, SHA-256 8-byte hash of "BETTER_TOGETHER_HOST" and
    // "EASY_UNLOCK_HOST".
    const BETTER_TOGETHER_HOST_ENCODED_HASH: &str = "vA7vs_-9Ayo";
    const EASY_UNLOCK_HOST_ENCODED_HASH: &str = "n_ekjyVWntQ";

    #[test]
    fn feature_type_sets() {
        let features = FeatureList::default();
        let supported = get_supported_cryptauth_feature_types(&features);
        let enabled = get_enabled_cryptauth_feature_types(&features);
        assert!(intersection(supported, enabled).is_empty());
        assert_eq!(
            get_all_cryptauth_feature_types(&features),
            union(supported, enabled)
        );
        assert_eq!(
            get_all_cryptauth_feature_types(&features),
            CryptAuthFeatureTypeSet::all()
        );
    }

    #[test]
    fn to_and_from_string() {
        let features = FeatureList::default();
        for feature_type in get_all_cryptauth_feature_types(&features).iter() {
            assert_eq!(
                Some(feature_type),
                cryptauth_feature_type_from_string(cryptauth_feature_type_to_string(feature_type))
            );
        }
        assert_eq!(
            get_all_cryptauth_feature_types(&features).len(),
            get_all_cryptauth_feature_type_strings(&features).len()
        );
        for feature_type_string in get_all_cryptauth_feature_type_strings(&features) {
            let feature_type = cryptauth_feature_type_from_string(feature_type_string);
            assert!(feature_type.is_some());
            assert!(get_all_cryptauth_feature_types(&features)
                .has(feature_type.unwrap_or(CryptAuthFeatureType::BetterTogetherHostSupported)));
        }
        assert_eq!(cryptauth_feature_type_from_string("NOT_A_FEATURE"), None);
    }

    #[test]
    fn to_and_from_hash() {
        let features = FeatureList::default();
        let primitives = ReferencePrimitives;
        for feature_type in get_all_cryptauth_feature_types(&features).iter() {
            let hash = cryptauth_feature_type_to_gcm_hash(&primitives, feature_type);
            assert_eq!(
                Some(feature_type),
                cryptauth_feature_type_from_gcm_hash(&primitives, &features, &hash)
            );
        }
    }

    #[test]
    fn to_and_from_software_feature() {
        // SoftwareFeatures map onto the "enabled" feature types.
        let features = FeatureList::default();
        for feature_type in get_enabled_cryptauth_feature_types(&features).iter() {
            assert_eq!(
                feature_type,
                cryptauth_feature_type_from_software_feature(
                    cryptauth_feature_type_to_software_feature(feature_type)
                )
            );
        }
    }

    #[test]
    fn to_hash() {
        let primitives = ReferencePrimitives;
        assert_eq!(
            BETTER_TOGETHER_HOST_ENCODED_HASH,
            cryptauth_feature_type_to_gcm_hash(
                &primitives,
                CryptAuthFeatureType::BetterTogetherHostEnabled
            )
        );
        assert_eq!(
            EASY_UNLOCK_HOST_ENCODED_HASH,
            cryptauth_feature_type_to_gcm_hash(
                &primitives,
                CryptAuthFeatureType::EasyUnlockHostEnabled
            )
        );
    }
}
