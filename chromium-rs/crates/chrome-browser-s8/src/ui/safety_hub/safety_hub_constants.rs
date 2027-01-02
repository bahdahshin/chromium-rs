// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/safety_hub/safety_hub_constants.{h,cc}`.
//!
//! The `kFoo[]` string constants are the `&str` constants below, without the
//! `k`. The Android-only key `kSafetyHubCompromiedPasswordOriginsCount` is
//! left out.

use chromium_base::time::TimeDelta;

/// `kCardHeaderKey`.
pub const CARD_HEADER_KEY: &str = "header";
/// `kCardSubheaderKey`.
pub const CARD_SUBHEADER_KEY: &str = "subheader";
/// `kCardStateKey`.
pub const CARD_STATE_KEY: &str = "state";
/// `kSafetyHubSafeBrowsingStatusKey`.
pub const SAFETY_HUB_SAFE_BROWSING_STATUS_KEY: &str = "safeBrowsingStatus";
/// `kSafetyHubMenuNotificationActiveKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_ACTIVE_KEY: &str = "isCurrentlyActive";
/// `kSafetyHubMenuNotificationAllTimeCountKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_ALL_TIME_COUNT_KEY: &str = "allTimeCount";
/// `kSafetyHubMenuNotificationImpressionCountKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_IMPRESSION_COUNT_KEY: &str = "impressionCount";
/// `kSafetyHubMenuNotificationFirstImpressionKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_FIRST_IMPRESSION_KEY: &str = "firstImpressionTime";
/// `kSafetyHubMenuNotificationLastImpressionKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_LAST_IMPRESSION_KEY: &str = "lastImpressionTime";
/// `kSafetyHubMenuNotificationShowAfterTimeKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_SHOW_AFTER_TIME_KEY: &str = "onlyShowAfterTime";
/// `kSafetyHubMenuNotificationResultKey`.
pub const SAFETY_HUB_MENU_NOTIFICATION_RESULT_KEY: &str = "result";
/// `kSafetyHubTriggeringExtensionIdsKey`.
pub const SAFETY_HUB_TRIGGERING_EXTENSION_IDS_KEY: &str = "triggeringExtensions";
/// `kExpirationKey`.
pub const EXPIRATION_KEY: &str = "expiration";
/// `kLifetimeKey`.
pub const LIFETIME_KEY: &str = "lifetime";
/// `kRevokedStatusDictKeyStr`.
pub const REVOKED_STATUS_DICT_KEY_STR: &str = "revoked_status";
/// `kIgnoreStr`.
pub const IGNORE_STR: &str = "ignore";
/// `kRevokeStr`.
pub const REVOKE_STR: &str = "revoke";
/// `kOrigin`.
pub const ORIGIN: &str = "origin";
/// `kUsername`.
pub const USERNAME: &str = "username";
/// `kSafetyHubPasswordCheckOriginsKey`.
pub const SAFETY_HUB_PASSWORD_CHECK_ORIGINS_KEY: &str = "passwordCheckOrigins";
/// `kBlocklistCheckCountHistogramName`.
pub const BLOCKLIST_CHECK_COUNT_HISTOGRAM_NAME: &str =
    "Settings.SafetyHub.AbusiveNotificationPermissionRevocation.BlocklistCheckCount";

/// `SafetyHubCardState`. The states run from the worst (`Warning`) to the best
/// (`Safe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SafetyHubCardState {
    Warning = 0,
    Weak = 1,
    Info = 2,
    Safe = 3,
}

impl SafetyHubCardState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Safe;
}

/// `SafetyHubModuleType`. The values are persisted to logs, so they must not
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SafetyHubModuleType {
    UnusedSitePermissions = 0,
    NotificationPermissions = 1,
    SafeBrowsing = 2,
    Extensions = 3,
    Passwords = 4,
    Version = 5,
}

impl SafetyHubModuleType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Version;
}

/// `SafetyHubEntryPoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SafetyHubEntryPoint {
    PrivacySafe = 0,
    PrivacyWarning = 1,
    SiteSettings = 2,
    MenuNotifications = 3,
    NotificationSettings = 4,
}

impl SafetyHubEntryPoint {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotificationSettings;
}

/// `SafetyHubSurfaces`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SafetyHubSurfaces {
    ThreeDotMenu = 0,
    SafetyHubPage = 1,
}

impl SafetyHubSurfaces {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SafetyHubPage;
}

/// `kMinTimeBetweenPasswordChecks`: the smallest time between two password
/// checks.
pub const MIN_TIME_BETWEEN_PASSWORD_CHECKS: TimeDelta = TimeDelta::from_hours(1);

/// `kRevocationCleanUpThresholdWithDelayForTesting`.
pub const REVOCATION_CLEAN_UP_THRESHOLD_WITH_DELAY_FOR_TESTING: TimeDelta =
    TimeDelta::from_minutes(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_state_values() {
        assert_eq!(SafetyHubCardState::Warning as i32, 0);
        assert_eq!(SafetyHubCardState::Weak as i32, 1);
        assert_eq!(SafetyHubCardState::Info as i32, 2);
        assert_eq!(SafetyHubCardState::Safe as i32, 3);
        assert_eq!(SafetyHubCardState::MAX_VALUE, SafetyHubCardState::Safe);
        assert!(SafetyHubCardState::Warning < SafetyHubCardState::Safe);
    }

    #[test]
    fn module_type_values_are_persisted() {
        assert_eq!(SafetyHubModuleType::UnusedSitePermissions as i32, 0);
        assert_eq!(SafetyHubModuleType::NotificationPermissions as i32, 1);
        assert_eq!(SafetyHubModuleType::SafeBrowsing as i32, 2);
        assert_eq!(SafetyHubModuleType::Extensions as i32, 3);
        assert_eq!(SafetyHubModuleType::Passwords as i32, 4);
        assert_eq!(SafetyHubModuleType::Version as i32, 5);
        assert_eq!(SafetyHubModuleType::MAX_VALUE, SafetyHubModuleType::Version);
    }

    #[test]
    fn entry_point_and_surface_values() {
        assert_eq!(SafetyHubEntryPoint::PrivacySafe as i32, 0);
        assert_eq!(SafetyHubEntryPoint::NotificationSettings as i32, 4);
        assert_eq!(
            SafetyHubEntryPoint::MAX_VALUE,
            SafetyHubEntryPoint::NotificationSettings
        );
        assert_eq!(SafetyHubSurfaces::ThreeDotMenu as i32, 0);
        assert_eq!(SafetyHubSurfaces::SafetyHubPage as i32, 1);
        assert_eq!(
            SafetyHubSurfaces::MAX_VALUE,
            SafetyHubSurfaces::SafetyHubPage
        );
    }

    #[test]
    fn strings_and_durations_match_cpp() {
        assert_eq!(CARD_HEADER_KEY, "header");
        assert_eq!(
            SAFETY_HUB_MENU_NOTIFICATION_FIRST_IMPRESSION_KEY,
            "firstImpressionTime"
        );
        assert_eq!(
            SAFETY_HUB_MENU_NOTIFICATION_SHOW_AFTER_TIME_KEY,
            "onlyShowAfterTime"
        );
        assert_eq!(REVOKED_STATUS_DICT_KEY_STR, "revoked_status");
        assert_eq!(IGNORE_STR, "ignore");
        assert_eq!(REVOKE_STR, "revoke");
        assert_eq!(
            BLOCKLIST_CHECK_COUNT_HISTOGRAM_NAME,
            "Settings.SafetyHub.AbusiveNotificationPermissionRevocation.BlocklistCheckCount"
        );
        assert_eq!(MIN_TIME_BETWEEN_PASSWORD_CHECKS, TimeDelta::from_hours(1));
        assert_eq!(
            REVOCATION_CLEAN_UP_THRESHOLD_WITH_DELAY_FOR_TESTING,
            TimeDelta::from_minutes(30)
        );
    }
}
