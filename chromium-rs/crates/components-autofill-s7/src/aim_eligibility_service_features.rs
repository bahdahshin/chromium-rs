// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/aim_eligibility_service_features.h` and
//! `.cc`: the feature flags and their parameters of the AIM eligibility service.
//!
//! The C++ `BASE_DECLARE_FEATURE` and `BASE_FEATURE` names are the statics
//! below, in upper case. `FeatureParam`s are statics of their own.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `omnibox::kAimEnabled`.
pub static AIM_ENABLED: Feature = Feature {
    name: "AimEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilityEnabled`.
pub static AIM_SERVER_ELIGIBILITY_ENABLED: Feature = Feature {
    name: "AimServerEligibilityEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimCoBrowseEligibilityCheckEnabled`.
pub static AIM_CO_BROWSE_ELIGIBILITY_CHECK_ENABLED: Feature = Feature {
    name: "AimCoBrowseEligibilityCheckEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimFuseboxEligibilityCheckEnabled`.
pub static AIM_FUSEBOX_ELIGIBILITY_CHECK_ENABLED: Feature = Feature {
    name: "AimFuseboxEligibilityCheckEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimUrlNavigationFetchEnabled`.
pub static AIM_URL_NAVIGATION_FETCH_ENABLED: Feature = Feature {
    name: "AimUrlNavigationFetchEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilitySendCoBrowseUserAgentSuffixEnabled`.
pub static AIM_SERVER_ELIGIBILITY_SEND_CO_BROWSE_USER_AGENT_SUFFIX_ENABLED: Feature = Feature {
    name: "AimServerEligibilitySendCoBrowseUserAgentSuffixEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilitySendFullVersionListEnabled`.
pub static AIM_SERVER_ELIGIBILITY_SEND_FULL_VERSION_LIST_ENABLED: Feature = Feature {
    name: "AimServerEligibilitySendFullVersionListEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilitySendSearchCapabilitiesHeaderEnabled`.
pub static AIM_SERVER_ELIGIBILITY_SEND_SEARCH_CAPABILITIES_HEADER_ENABLED: Feature = Feature {
    name: "AimServerEligibilitySendSearchCapabilitiesHeaderEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilitySaveCookiesEnabled`.
pub static AIM_SERVER_ELIGIBILITY_SAVE_COOKIES_ENABLED: Feature = Feature {
    name: "AimServerEligibilitySaveCookiesEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilityCustomRetryPolicyEnabled`.
pub static AIM_SERVER_ELIGIBILITY_CUSTOM_RETRY_POLICY_ENABLED: Feature = Feature {
    name: "AimServerEligibilityCustomRetryPolicyEnabled",
    enabled_by_default: false,
};

/// `omnibox::kAimServerEligibilityForPrimaryAccountEnabled`.
pub static AIM_SERVER_ELIGIBILITY_FOR_PRIMARY_ACCOUNT_ENABLED: Feature = Feature {
    name: "AimServerEligibilityForPrimaryAccountEnabled",
    enabled_by_default: false,
};

/// `omnibox::kAimServerRequestOnStartupEnabled`.
pub static AIM_SERVER_REQUEST_ON_STARTUP_ENABLED: Feature = Feature {
    name: "AimServerRequestOnStartupEnabled",
    enabled_by_default: true,
};

/// `omnibox::kAimStartupRequestDelayedUntilNetworkAvailableEnabled`.
pub static AIM_STARTUP_REQUEST_DELAYED_UNTIL_NETWORK_AVAILABLE_ENABLED: Feature = Feature {
    name: "AimStartupRequestDelayedUntilNetworkAvailableEnabled",
    enabled_by_default: false,
};

/// `omnibox::kAimServerRequestOnIdentityChangeEnabled`.
pub static AIM_SERVER_REQUEST_ON_IDENTITY_CHANGE_ENABLED: Feature = Feature {
    name: "AimServerRequestOnIdentityChangeEnabled",
    enabled_by_default: true,
};

/// `omnibox::kRequestOnCookieJarChanges`.
pub static REQUEST_ON_COOKIE_JAR_CHANGES: FeatureParam<bool> = FeatureParam {
    feature: &AIM_SERVER_REQUEST_ON_IDENTITY_CHANGE_ENABLED,
    name: "request_on_cookie_jar_changes",
    default: false,
};

/// `omnibox::kRequestOnPrimaryAccountChanges`.
pub static REQUEST_ON_PRIMARY_ACCOUNT_CHANGES: FeatureParam<bool> = FeatureParam {
    feature: &AIM_SERVER_REQUEST_ON_IDENTITY_CHANGE_ENABLED,
    name: "request_on_primary_account_changes",
    default: true,
};

/// `omnibox::kAimUseSearchboxConfigIconIds`.
pub static AIM_USE_SEARCHBOX_CONFIG_ICON_IDS: Feature = Feature {
    name: "AimUseSearchboxConfigIconIds",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilityIncludeClientLocale`.
pub static AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE: Feature = Feature {
    name: "AimServerEligibilityIncludeClientLocale",
    enabled_by_default: true,
};

/// `omnibox::kAimServerEligibilityIncludeClientCountry`.
pub static AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_COUNTRY: Feature = Feature {
    name: "AimServerEligibilityIncludeClientCountry",
    enabled_by_default: true,
};

/// `omnibox::kAimEligibilityForceUsCountryCode`.
pub static AIM_ELIGIBILITY_FORCE_US_COUNTRY_CODE: Feature = Feature {
    name: "AimEligibilityForceUsCountryCode",
    enabled_by_default: false,
};

/// `omnibox::AimServerEligibilityIncludeClientLocaleMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimServerEligibilityIncludeClientLocaleMode {
    LegacyGet,
    GetWithLocale,
    PostWithProto,
}

/// `omnibox::kAimServerEligibilityIncludeClientLocaleModeOptions`.
const AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE_MODE_OPTIONS: &[(
    &str,
    AimServerEligibilityIncludeClientLocaleMode,
)] = &[
    (
        "legacy_get",
        AimServerEligibilityIncludeClientLocaleMode::LegacyGet,
    ),
    (
        "get_with_locale",
        AimServerEligibilityIncludeClientLocaleMode::GetWithLocale,
    ),
    (
        "post_with_proto",
        AimServerEligibilityIncludeClientLocaleMode::PostWithProto,
    ),
];

/// `omnibox::kAimServerEligibilityIncludeClientLocaleMode`.
pub static AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE_MODE: EnumFeatureParam<
    AimServerEligibilityIncludeClientLocaleMode,
> = EnumFeatureParam {
    feature: &AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE,
    name: "mode",
    default: AimServerEligibilityIncludeClientLocaleMode::GetWithLocale,
    options: AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE_MODE_OPTIONS,
};

/// `omnibox::kAimEligibilityServiceIdentityImprovements`.
pub static AIM_ELIGIBILITY_SERVICE_IDENTITY_IMPROVEMENTS: Feature = Feature {
    name: "AimEligibilityServiceIdentityImprovements",
    enabled_by_default: true,
};

/// `omnibox::kAimIdentityOauthEnabled`.
pub static AIM_IDENTITY_OAUTH_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &AIM_ELIGIBILITY_SERVICE_IDENTITY_IMPROVEMENTS,
    name: "oauth_enabled",
    default: false,
};

/// `omnibox::kAimIdentityRefreshOnCookieChanges`.
pub static AIM_IDENTITY_REFRESH_ON_COOKIE_CHANGES: FeatureParam<bool> = FeatureParam {
    feature: &AIM_ELIGIBILITY_SERVICE_IDENTITY_IMPROVEMENTS,
    name: "refresh_on_cookie_changes",
    default: true,
};

/// `omnibox::kAimIdentityRefreshOnAccountChanges`.
pub static AIM_IDENTITY_REFRESH_ON_ACCOUNT_CHANGES: FeatureParam<bool> = FeatureParam {
    feature: &AIM_ELIGIBILITY_SERVICE_IDENTITY_IMPROVEMENTS,
    name: "refresh_on_account_changes",
    default: true,
};

/// `omnibox::kAimIdentityDropRequestIfCookiesStale`.
pub static AIM_IDENTITY_DROP_REQUEST_IF_COOKIES_STALE: FeatureParam<bool> = FeatureParam {
    feature: &AIM_ELIGIBILITY_SERVICE_IDENTITY_IMPROVEMENTS,
    name: "drop_request_if_cookies_stale",
    default: true,
};

/// `omnibox::kAimEligibilityServiceDebounce`.
pub static AIM_ELIGIBILITY_SERVICE_DEBOUNCE: Feature = Feature {
    name: "AimEligibilityServiceDebounce",
    enabled_by_default: true,
};

/// `omnibox::kAimEligibilityServiceDebounceDelay`.
pub static AIM_ELIGIBILITY_SERVICE_DEBOUNCE_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &AIM_ELIGIBILITY_SERVICE_DEBOUNCE,
    name: "delay",
    default: TimeDelta::from_millis(100),
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_without_overrides() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&AIM_ENABLED));
        assert!(!features.is_enabled(&AIM_ELIGIBILITY_FORCE_US_COUNTRY_CODE));
        assert!(!REQUEST_ON_COOKIE_JAR_CHANGES.get(&features));
        assert!(REQUEST_ON_PRIMARY_ACCOUNT_CHANGES.get(&features));
        assert_eq!(
            AIM_SERVER_ELIGIBILITY_INCLUDE_CLIENT_LOCALE_MODE.get(&features),
            AimServerEligibilityIncludeClientLocaleMode::GetWithLocale
        );
        assert_eq!(
            AIM_ELIGIBILITY_SERVICE_DEBOUNCE_DELAY.get(&features),
            TimeDelta::from_millis(100)
        );
    }
}
