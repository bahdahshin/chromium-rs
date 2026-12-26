// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/features.h` and `.cc`.
//!
//! The features are read from the [`FeatureList`] that the caller passes in.
//! Features and parameters that are compiled only for Android or iOS are not
//! ported: they are listed as `other-system` in the function table. Each
//! feature keeps the name of its C++ identifier without the leading `k`, as
//! `BASE_FEATURE` does.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};

/// `base::FeatureWithCountryRestriction`: a feature that is enabled for some
/// countries, and disabled for the others, by default. A value that is set
/// explicitly in the [`FeatureList`] wins over the country.
#[derive(Clone, Copy, Debug)]
pub struct CountryRestrictedFeature {
    pub name: &'static str,
    /// True for `FEATURE_ENABLED_FOR_COUNTRIES`, false for
    /// `FEATURE_DISABLED_FOR_COUNTRIES`.
    pub enabled_for_countries: bool,
    /// Lower-case two-letter country codes.
    pub countries: &'static [&'static str],
}

impl CountryRestrictedFeature {
    /// Whether the feature is enabled. `variation_country` is the country of
    /// the variations seed, and "" when it is not known.
    pub fn is_enabled(&self, features: &FeatureList, variation_country: &str) -> bool {
        let in_country = self.countries.contains(&variation_country);
        let enabled_by_default = if self.enabled_for_countries {
            in_country
        } else {
            !in_country
        };
        features.is_enabled(&Feature {
            name: self.name,
            enabled_by_default,
        })
    }
}

pub static DEFERRED_SYNC_STARTUP_CUSTOM_DELAY: Feature = Feature {
    name: "DeferredSyncStartupCustomDelay",
    enabled_by_default: false,
};

/// Seconds of the custom deferred startup delay.
pub static DEFERRED_SYNC_STARTUP_CUSTOM_DELAY_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &DEFERRED_SYNC_STARTUP_CUSTOM_DELAY,
    name: "DeferredSyncStartupCustomDelayInSeconds",
    default: 1,
};

pub static SYNC_SHARED_COMMENT: Feature = Feature {
    name: "SyncSharedComment",
    enabled_by_default: false,
};

pub static SYNC_AI_THREAD: Feature = Feature {
    name: "SyncAIThread",
    enabled_by_default: false,
};

pub static SYNC_CONTEXTUAL_TASK: Feature = Feature {
    name: "SyncContextualTask",
    enabled_by_default: false,
};

pub static SYNC_GEMINI_THREAD: Feature = Feature {
    name: "SyncGeminiThread",
    enabled_by_default: false,
};

pub static SYNC_ENCRYPTED_TAB_CONTEXT: Feature = Feature {
    name: "SyncEncryptedTabContext",
    enabled_by_default: false,
};

pub static NEW_TAB_PAGE_CUSTOMIZATION_THEME_SYNC: Feature = Feature {
    name: "NewTabPageCustomizationThemeSync",
    enabled_by_default: false,
};

pub static SYNC_LOYALTY_CARD_METADATA: Feature = Feature {
    name: "SyncLoyaltyCardMetadata",
    enabled_by_default: false,
};

pub static SYNC_NOTEBOOK: Feature = Feature {
    name: "SyncNotebook",
    enabled_by_default: false,
};

pub static SYNC_JOURNEY: Feature = Feature {
    name: "SyncJourney",
    enabled_by_default: false,
};

/// `kSyncAutofillEntitySuppression`: enabled for the United States.
pub static SYNC_AUTOFILL_ENTITY_SUPPRESSION: CountryRestrictedFeature = CountryRestrictedFeature {
    name: "SyncAutofillEntitySuppression",
    enabled_for_countries: true,
    countries: &["us"],
};

/// `kSyncEnableContactInfoDataTypeForCustomPassphraseUsers`: ChromeOS only.
pub static SYNC_ENABLE_CONTACT_INFO_DATA_TYPE_FOR_CUSTOM_PASSPHRASE_USERS: Feature = Feature {
    name: "SyncEnableContactInfoDataTypeForCustomPassphraseUsers",
    enabled_by_default: false,
};

/// `IsContactInfoDataTypeForCustomPassphraseUsersEnabled`. On ChromeOS the
/// feature decides. On the other systems the answer is always true.
pub fn is_contact_info_data_type_for_custom_passphrase_users_enabled(
    features: &FeatureList,
    is_chromeos: bool,
) -> bool {
    if is_chromeos {
        features.is_enabled(&SYNC_ENABLE_CONTACT_INFO_DATA_TYPE_FOR_CUSTOM_PASSPHRASE_USERS)
    } else {
        true
    }
}

pub static SYNC_ENABLE_CONTACT_INFO_DATA_TYPE_FOR_DASHER_USERS: Feature = Feature {
    name: "SyncEnableContactInfoDataTypeForDasherUsers",
    enabled_by_default: false,
};

// The Autofill AI features are enabled by default on desktop and ChromeOS. The
// country restrictions apply only to Android and iOS, which are not ported.

pub static SYNC_ACCOUNT_SETTINGS: Feature = Feature {
    name: "SyncAccountSettings",
    enabled_by_default: true,
};

pub static SYNC_AUTOFILL_VALUABLE_METADATA: Feature = Feature {
    name: "SyncAutofillValuableMetadata",
    enabled_by_default: true,
};

pub static SYNC_WALLET_FLIGHT_RESERVATIONS: Feature = Feature {
    name: "SyncWalletFlightReservations",
    enabled_by_default: true,
};

pub static SYNC_WALLET_VEHICLE_REGISTRATIONS: Feature = Feature {
    name: "SyncWalletVehicleRegistrations",
    enabled_by_default: true,
};

pub static SPELLCHECK_SEPARATE_LOCAL_AND_ACCOUNT_DICTIONARIES: Feature = Feature {
    name: "SpellcheckSeparateLocalAndAccountDictionaries",
    enabled_by_default: true,
};

pub static SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT: Feature = Feature {
    name: "SyncIncreaseNudgeDelayForSingleClient",
    enabled_by_default: false,
};

/// Multiplier of the nudge delay for a single client.
pub static SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT,
    name: "SyncIncreaseNudgeDelayForSingleClientFactor",
    default: 2.0,
};

pub static SYNC_USE_PROPAGATED_ACCESS_TOKEN: Feature = Feature {
    name: "SyncUsePropagatedAccessToken",
    enabled_by_default: false,
};

/// `kEstimateNewSignInUsersWithFinchAvailablePopulation`: ChromeOS only.
pub static ESTIMATE_NEW_SIGN_IN_USERS_WITH_FINCH_AVAILABLE_POPULATION: Feature = Feature {
    name: "EstimateNewSignInUsersWithFinchAvailablePopulation",
    enabled_by_default: false,
};

pub static SYNC_DISAMBIGUATE_DEVICE_NAMES_WITH_CHANNEL: Feature = Feature {
    name: "SyncDisambiguateDeviceNamesWithChannel",
    enabled_by_default: false,
};

pub static SYNC_NIGORI_AUTHENTICATE_IV: Feature = Feature {
    name: "SyncNigoriAuthenticateIV",
    enabled_by_default: false,
};

pub static SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE: Feature = Feature {
    name: "SyncMigrateFromImplicitPassphrase",
    enabled_by_default: true,
};

pub static SYNC_DISALLOW_IMPLICIT_PASSPHRASE: Feature = Feature {
    name: "SyncDisallowImplicitPassphrase",
    enabled_by_default: false,
};

pub static SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE: Feature = Feature {
    name: "SyncReplaceCrossUserSharingKeyOnPassphraseUpgrade",
    enabled_by_default: true,
};

pub static SYNC_MIGRATE_LOOPBACK_SERVER_BOOKMARKS_TO_CLIENT_TAG_HASH: Feature = Feature {
    name: "SyncMigrateLoopbackServerBookmarksToClientTagHash",
    enabled_by_default: false,
};

/// `kSyncDoNotSyncAppsAndAppSettings`: not ChromeOS.
pub static SYNC_DO_NOT_SYNC_APPS_AND_APP_SETTINGS: Feature = Feature {
    name: "SyncDoNotSyncAppsAndAppSettings",
    enabled_by_default: true,
};

/// `kSyncWipeAppsAndAppSettingsData`: not ChromeOS.
pub static SYNC_WIPE_APPS_AND_APP_SETTINGS_DATA: Feature = Feature {
    name: "SyncWipeAppsAndAppSettingsData",
    enabled_by_default: true,
};

/// `kDeviceTabVisibilitySettings`: desktop only.
pub static DEVICE_TAB_VISIBILITY_SETTINGS: Feature = Feature {
    name: "DeviceTabVisibilitySettings",
    enabled_by_default: false,
};

/// `kCrossDeviceTabsInAppMenu`: desktop only.
pub static CROSS_DEVICE_TABS_IN_APP_MENU: Feature = Feature {
    name: "CrossDeviceTabsInAppMenu",
    enabled_by_default: false,
};

/// `kCrossDeviceTabsInAppMenuNaming`: desktop only.
pub static CROSS_DEVICE_TABS_IN_APP_MENU_NAMING: Feature = Feature {
    name: "CrossDeviceTabsInAppMenuNaming",
    enabled_by_default: false,
};

/// The naming variants of the cross-device tabs menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossDeviceTabsInAppMenuNamingVariant {
    FormFactor,
    DeviceModel,
}

pub static CROSS_DEVICE_TABS_IN_APP_MENU_NAMING_VARIANT_OPTIONS: &[(
    &str,
    CrossDeviceTabsInAppMenuNamingVariant,
)] = &[
    (
        "form_factor",
        CrossDeviceTabsInAppMenuNamingVariant::FormFactor,
    ),
    (
        "device_model",
        CrossDeviceTabsInAppMenuNamingVariant::DeviceModel,
    ),
];

/// The variant of the cross-device tabs menu naming.
pub static CROSS_DEVICE_TABS_IN_APP_MENU_NAMING_VARIANT: EnumFeatureParam<
    CrossDeviceTabsInAppMenuNamingVariant,
> = EnumFeatureParam {
    feature: &CROSS_DEVICE_TABS_IN_APP_MENU_NAMING,
    name: "variant",
    default: CrossDeviceTabsInAppMenuNamingVariant::FormFactor,
    options: CROSS_DEVICE_TABS_IN_APP_MENU_NAMING_VARIANT_OPTIONS,
};

pub static SYNC_RECORD_DEVICE_STATISTICS_METRICS: Feature = Feature {
    name: "SyncRecordDeviceStatisticsMetrics",
    enabled_by_default: true,
};

pub static SYNC_RECORD_DEVICE_STATISTICS_METRICS_JITTER: Feature = Feature {
    name: "SyncRecordDeviceStatisticsMetricsJitter",
    enabled_by_default: true,
};

pub static SYNC_CROSS_DEVICE_14_DAY_EXPIRY: Feature = Feature {
    name: "SyncCrossDevice14DayExpiry",
    enabled_by_default: false,
};

pub static SYNC_DISABLE_LOCAL_SYNC_BACKEND: Feature = Feature {
    name: "SyncDisableLocalSyncBackend",
    enabled_by_default: true,
};

pub static SYNC_SESSION_DURATIONS_WAIT_FOR_REFRESH_TOKENS: Feature = Feature {
    name: "SyncSessionDurationsWaitForRefreshTokens",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_cpp_declarations() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&SYNC_NOTEBOOK));
        assert!(features.is_enabled(&SYNC_ACCOUNT_SETTINGS));
        assert!(features.is_enabled(&SYNC_DO_NOT_SYNC_APPS_AND_APP_SETTINGS));
        assert!(!features.is_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE));
    }

    #[test]
    fn numeric_parameters_have_their_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            1,
            DEFERRED_SYNC_STARTUP_CUSTOM_DELAY_IN_SECONDS.get(&features)
        );
        assert_eq!(
            2.0,
            SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT_FACTOR.get(&features)
        );
    }

    #[test]
    fn parameter_is_read_only_when_its_feature_is_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&DEFERRED_SYNC_STARTUP_CUSTOM_DELAY, true);
        features.set_param(
            &DEFERRED_SYNC_STARTUP_CUSTOM_DELAY,
            "DeferredSyncStartupCustomDelayInSeconds",
            "7",
        );
        assert_eq!(
            7,
            DEFERRED_SYNC_STARTUP_CUSTOM_DELAY_IN_SECONDS.get(&features)
        );
        features.set_enabled(&DEFERRED_SYNC_STARTUP_CUSTOM_DELAY, false);
        assert_eq!(
            1,
            DEFERRED_SYNC_STARTUP_CUSTOM_DELAY_IN_SECONDS.get(&features)
        );
    }

    #[test]
    fn contact_info_is_always_on_outside_chromeos() {
        let features = FeatureList::default();
        assert!(is_contact_info_data_type_for_custom_passphrase_users_enabled(&features, false));
        assert!(!is_contact_info_data_type_for_custom_passphrase_users_enabled(&features, true));
    }

    #[test]
    fn country_restricted_feature_follows_the_country() {
        let features = FeatureList::default();
        assert!(SYNC_AUTOFILL_ENTITY_SUPPRESSION.is_enabled(&features, "us"));
        assert!(!SYNC_AUTOFILL_ENTITY_SUPPRESSION.is_enabled(&features, "fr"));
        assert!(!SYNC_AUTOFILL_ENTITY_SUPPRESSION.is_enabled(&features, ""));
    }

    #[test]
    fn explicit_override_wins_over_the_country() {
        let mut features = FeatureList::default();
        features.set_enabled(
            &Feature {
                name: "SyncAutofillEntitySuppression",
                enabled_by_default: true,
            },
            false,
        );
        assert!(!SYNC_AUTOFILL_ENTITY_SUPPRESSION.is_enabled(&features, "us"));
    }

    #[test]
    fn naming_variant_option_is_matched_by_text() {
        let mut features = FeatureList::default();
        features.set_enabled(&CROSS_DEVICE_TABS_IN_APP_MENU_NAMING, true);
        assert_eq!(
            CrossDeviceTabsInAppMenuNamingVariant::FormFactor,
            CROSS_DEVICE_TABS_IN_APP_MENU_NAMING_VARIANT.get(&features)
        );
        features.set_param(
            &CROSS_DEVICE_TABS_IN_APP_MENU_NAMING,
            "variant",
            "device_model",
        );
        assert_eq!(
            CrossDeviceTabsInAppMenuNamingVariant::DeviceModel,
            CROSS_DEVICE_TABS_IN_APP_MENU_NAMING_VARIANT.get(&features)
        );
    }
}
