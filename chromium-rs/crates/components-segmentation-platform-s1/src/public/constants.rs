// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/constants.h` and
//! `constants.cc`.
//!
//! The `k...` names of the C++ become SCREAMING_CASE constants with the same
//! text. The C++ `SEGMENTATION_CLIENT_KEYS` block and the other constants are
//! all here.

use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

pub const ADAPTIVE_TOOLBAR_SEGMENTATION_KEY: &str = "adaptive_toolbar";
pub const ADAPTIVE_TOOLBAR_UMA_NAME: &str = "AdaptiveToolbar";
pub const CHROME_LOW_USER_ENGAGEMENT_SEGMENTATION_KEY: &str = "chrome_low_user_engagement";
pub const CHROME_LOW_USER_ENGAGEMENT_UMA_NAME: &str = "ChromeLowUserEngagement";
pub const FEED_USER_SEGMENTATION_KEY: &str = "feed_user_segment";
pub const FEED_USER_SEGMENT_UMA_NAME: &str = "FeedUserSegment";
pub const SHOPPING_USER_SEGMENTATION_KEY: &str = "shopping_user";
pub const SHOPPING_USER_UMA_NAME: &str = "ShoppingUser";
pub const CONTEXTUAL_PAGE_ACTIONS_KEY: &str = "contextual_page_actions";
pub const CONTEXTUAL_PAGE_ACTIONS_UMA_NAME: &str = "ContextualPageActions";
pub const SEARCH_USER_KEY: &str = "search_user";
pub const SEARCH_USER_UMA_NAME: &str = "SearchUser";
pub const POWER_USER_KEY: &str = "power_user";
pub const POWER_USER_UMA_NAME: &str = "PowerUser";
pub const CROSS_DEVICE_USER_KEY: &str = "cross_device_user";
pub const CROSS_DEVICE_USER_UMA_NAME: &str = "CrossDeviceUser";
pub const FREQUENT_FEATURE_USER_KEY: &str = "frequent_feature_user";
pub const FREQUENT_FEATURE_USER_UMA_NAME: &str = "FrequentFeatureUser";
pub const INTENTIONAL_USER_KEY: &str = "intentional_user";
pub const INTENTIONAL_USER_UMA_NAME: &str = "IntentionalUser";
pub const RESUME_HEAVY_USER_KEY: &str = "resume_heavy_user";
pub const RESUME_HEAVY_USER_UMA_NAME: &str = "ResumeHeavyUser";
pub const DEVICE_SWITCHER_KEY: &str = "device_switcher";
pub const DEVICE_SWITCHER_UMA_NAME: &str = "DeviceSwitcher";
pub const TABLET_PRODUCTIVITY_USER_KEY: &str = "tablet_productivity_user";
pub const TABLET_PRODUCTIVITY_USER_UMA_NAME: &str = "TabletProductivityUser";
pub const WEB_APP_INSTALLATION_PROMO_KEY: &str = "web_app_installation_promo";
pub const WEB_APP_INSTALLATION_PROMO_UMA_NAME: &str = "WebAppInstallationPromo";
pub const PASSWORD_MANAGER_USER_KEY: &str = "password_manager_user";
pub const PASSWORD_MANAGER_USER_UMA_NAME: &str = "PasswordManagerUser";
pub const DEVICE_TIER_KEY: &str = "device_tier";
pub const DEVICE_TIER_UMA_NAME: &str = "DeviceTier";
pub const TAB_RESUMPTION_CLASSIFIER_KEY: &str = "tab_resupmtion_classifier";
pub const TAB_RESUMPTION_CLASSIFIER_UMA_NAME: &str = "TabResumptionClassifier";
pub const URL_VISIT_RESUMPTION_RANKER_KEY: &str = "url_visit_resumption_ranker";
pub const URL_VISIT_RESUMPTION_RANKER_UMA_NAME: &str = "URLVisitResumptionRanker";
pub const IOS_MODULE_RANKER_KEY: &str = "ios_module_ranker";
pub const IOS_MODULE_RANKER_UMA_NAME: &str = "IosModuleRanker";
pub const ANDROID_HOME_MODULE_RANKER_KEY: &str = "android_home_module_ranker";
pub const ANDROID_HOME_MODULE_RANKER_UMA_NAME: &str = "AndroidHomeModuleRanker";
pub const DESKTOP_NTP_MODULE_KEY: &str = "desktop_ntp_module";
pub const DESKTOP_NTP_MODULE_UMA_NAME: &str = "DesktopNtpModule";
pub const OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_KEY: &str = "segmentation_dummy";
pub const OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_UMA_NAME: &str = "SegmentationDummy";
pub const COMPOSE_PROMOTION_KEY: &str = "compose_promotion";
pub const COMPOSE_PROMOTION_UMA_NAME: &str = "ComposePromotion";
pub const EPHEMERAL_HOME_MODULE_BACKEND_KEY: &str = "ephemeral_home_module_backend";
pub const IOS_DEFAULT_BROWSER_PROMO_KEY: &str = "ios_default_browser_promo";
pub const IOS_DEFAULT_BROWSER_PROMO_UMA_NAME: &str = "IosDefaultBrowserPromo";
pub const IOS_DEFAULT_BROWSER_PROMO_SHOW_LABEL: &str = "ShowIosDefaultBrowserPromo";
pub const FED_CM_USER_KEY: &str = "fedcm_user";
pub const FED_CM_USER_UMA_NAME: &str = "FedCmUser";
pub const TIPS_NOTIFICATIONS_RANKER_KEY: &str = "tips_notifications_ranker";
pub const TIPS_NOTIFICATIONS_RANKER_UMA_NAME: &str = "TipsNotificationsRanker";
pub const SEGMENTATION_CONFIG_PARAM_NAME: &str = "segmentation_platform_add_config_param";
pub const DEFAULT_MODEL_ENABLED_PARAM: &str = "enable_default_model";
pub const VARIATIONS_PARAM_NAME_SEGMENT_SELECTION_TTL_DAYS: &str = "segment_selection_ttl_days";
pub const VARIATIONS_PARAM_NAME_UNKNOWN_SELECTION_TTL_DAYS: &str = "unknown_selection_ttl_days";
pub const SUBSEGMENT_DISCRETE_MAPPING_SUFFIX: &str = "_subsegment";
pub const LEGACY_NEGATIVE_LABEL: &str = "Other";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_NEW_TAB: &str = "NewTab";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_SHARE: &str = "Share";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_VOICE: &str = "Voice";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_TRANSLATE: &str = "Translate";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_ADD_TO_BOOKMARKS: &str = "AddToBookmarks";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_READ_ALOUD: &str = "ReadAloud";
pub const ADAPTIVE_TOOLBAR_MODEL_LABEL_OPEN_IN_BROWSER: &str = "OpenInBrowser";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_DISCOUNTS: &str = "discounts";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_TRACKING: &str = "price_tracking";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_READER_MODE: &str = "reader_mode";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS: &str = "price_insights";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING: &str = "tab_grouping";
pub const NO_CROSS_DEVICE_USAGE: &str = "NoCrossDeviceUsage";
pub const CROSS_DEVICE_MOBILE: &str = "CrossDeviceMobile";
pub const CROSS_DEVICE_DESKTOP: &str = "CrossDeviceDesktop";
pub const CROSS_DEVICE_TABLET: &str = "CrossDeviceTablet";
pub const CROSS_DEVICE_MOBILE_AND_DESKTOP: &str = "CrossDeviceMobileAndDesktop";
pub const CROSS_DEVICE_MOBILE_AND_TABLET: &str = "CrossDeviceMobileAndTablet";
pub const CROSS_DEVICE_DESKTOP_AND_TABLET: &str = "CrossDeviceDesktopAndTablet";
pub const CROSS_DEVICE_ALL_DEVICE_TYPES: &str = "CrossDeviceAllDeviceTypes";
pub const CROSS_DEVICE_OTHER: &str = "CrossDeviceOther";
pub const SEARCH_USER_MODEL_LABEL_NONE: &str = "None";
pub const SEARCH_USER_MODEL_LABEL_LOW: &str = "Low";
pub const SEARCH_USER_MODEL_LABEL_MEDIUM: &str = "Medium";
pub const SEARCH_USER_MODEL_LABEL_HIGH: &str = "High";
pub const DEVICE_TIER_SEGMENT_LABEL_NONE: &str = "None";
pub const DEVICE_TIER_SEGMENT_LABEL_LOW: &str = "Low";
pub const DEVICE_TIER_SEGMENT_LABEL_MEDIUM: &str = "Medium";
pub const DEVICE_TIER_SEGMENT_LABEL_HIGH: &str = "High";
pub const TABLET_PRODUCTIVITY_USER_MODEL_LABEL_NONE: &str = "None";
pub const TABLET_PRODUCTIVITY_USER_MODEL_LABEL_MEDIUM: &str = "Medium";
pub const TABLET_PRODUCTIVITY_USER_MODEL_LABEL_HIGH: &str = "High";
pub const SINGLE_TAB: &str = "SingleTab";
pub const PRICE_CHANGE: &str = "PriceChange";
pub const SAFETY_HUB: &str = "SafetyHub";
pub const AUXILIARY_SEARCH: &str = "AuxiliarySearch";
pub const SINGLE_TAB_FRESHNESS: &str = "single_tab_freshness";
pub const PRICE_CHANGE_FRESHNESS: &str = "price_change_freshness";
pub const SAFETY_HUB_FRESHNESS: &str = "safety_hub_freshness";
pub const AUXILIARY_SEARCH_FRESHNESS: &str = "auxiliary_search_freshness";
pub const MOST_VISITED_TILES: &str = "MostVisitedTiles";
pub const SHORTCUTS: &str = "Shortcuts";
pub const SAFETY_CHECK: &str = "SafetyCheck";
pub const TAB_RESUMPTION: &str = "TabResumption";
pub const PARCEL_TRACKING: &str = "ParcelTracking";
pub const SHOP_CARD: &str = "ShopCard";
pub const LEVEL_UP: &str = "LevelUp";
pub const MOST_VISITED_TILES_FRESHNESS: &str = "most_visited_tiles_freshness";
pub const SHORTCUTS_FRESHNESS: &str = "shortcuts_freshness";
pub const SAFETY_CHECK_FRESHNESS: &str = "safety_check_freshness";
pub const TAB_RESUMPTION_FRESHNESS: &str = "tab_resumption_freshness";
pub const PARCEL_TRACKING_FRESHNESS: &str = "parcel_tracking_freshness";
pub const IS_SHOWING_START_SURFACE: &str = "is_showing_start_surface";
pub const SHOP_CARD_FRESHNESS: &str = "shop_card_freshness";
pub const LEVEL_UP_FRESHNESS: &str = "level_up_freshness";
pub const CLIENT_AGE_WEEKS: &str = "client_age_weeks";
pub const IS_PHONE: &str = "is_phone";
pub const COUNTRY_BRIIM: &str = "is_country_BRIIM";
pub const SEGMENTATION_ANDROID_PHONE: &str = "is_segmentation_android_phone_input";
pub const SEGMENTATION_IOS_PHONE_CHROME: &str = "is_segmentation_ios_chrome_phone";
pub const SEGMENTATION_SYNCED_AND_FIRST_DEVICE: &str = "is_segmentation_synced_first_device";
pub const DESKTOP_NTP_DRIVE_MODULE_LABEL_SHOW: &str = "show_drive";
pub const DESKTOP_NTP_DRIVE_MODULE_LABEL_DONT_SHOW: &str = "dont_show_drive";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_TRACKING: &str = "can_track_price";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_READER_MODE: &str = "has_reader_mode";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_INSIGHTS: &str = "has_price_insights";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_DISCOUNTS: &str = "has_discounts";
pub const CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_TAB_GROUPING: &str = "has_tab_grouping_suggestion";
pub const COMPOSE_PRMOTION_LABEL_SHOW: &str = "Show";
pub const COMPOSE_PRMOTION_LABEL_DONT_SHOW: &str = "DontShow";
pub const MODEL_EXECUTION_SAMPLING_RATE_KEY: &str = "model_execution_sampling_rate";
pub const FED_CM_HOST: &str = "host";
pub const FED_CM_URL: &str = "url";
pub const FED_CM_PER_PAGE_LOAD_CLICKTHROUGH_RATE: &str = "per_page_load_clickthrough_rate";
pub const FED_CM_PER_CLIENT_CLICKTHROUGH_RATE: &str = "per_client_clickthrough_rate";
pub const FED_CM_PER_IMPRESSION_CLICKTHROUGH_RATE: &str = "per_impression_clickthrough_rate";
pub const FED_CM_LIKELY_TO_SIGNIN: &str = "likely_to_signin";
pub const FED_CM_LIKELY_INSUFFICIENT_DATA: &str = "likely_insufficient_data";
pub const ENHANCED_SAFE_BROWSING: &str = "EnhancedSafeBrowsing";
pub const QUICK_DELETE: &str = "QuickDelete";
pub const GOOGLE_LENS: &str = "GoogleLens";
pub const BOTTOM_OMNIBOX: &str = "BottomOmnibox";
pub const PASSWORD_AUTOFILL: &str = "PasswordAutofill";
pub const SIGNIN: &str = "Signin";
pub const CREATE_TAB_GROUPS: &str = "CreateTabGroups";
pub const CUSTOMIZE_MVT: &str = "CustomizeMVT";
pub const RECENT_TABS: &str = "RecentTabs";
pub const ENHANCED_SAFE_BROWSING_STATUS: &str = "enhanced_safe_browsing_status";
pub const QUICK_DELETE_USAGE: &str = "quick_delete_usage";
pub const BOTTOM_OMNIBOX_STATUS: &str = "bottom_omnibox_status";
pub const BOTTOM_OMNIBOX_USAGE: &str = "bottom_omnibox_usage";
pub const ENHANCED_SAFE_BROWSING_TIP_SHOWN: &str = "enhanced_safe_browsing_tip_shown";
pub const QUICK_DELETE_TIP_SHOWN: &str = "quick_delete_tip_shown";
pub const GOOGLE_LENS_TIP_SHOWN: &str = "google_lens_tip_shown";
pub const BOTTOM_OMNIBOX_TIP_SHOWN: &str = "bottom_omnibox_tip_shown";
pub const TIPS_IS_USER_SIGNED_IN: &str = "is_user_signed_in";
pub const PASSWORD_AUTOFILL_TIP_SHOWN: &str = "password_autofill_tip_shown";
pub const SIGNIN_TIP_SHOWN: &str = "signin_tip_shown";
pub const CREATE_TAB_GROUPS_TIP_SHOWN: &str = "create_tab_groups_tip_shown";
pub const CUSTOMIZE_MVT_TIP_SHOWN: &str = "customize_mvt_tip_shown";
pub const RECENT_TABS_TIP_SHOWN: &str = "recent_tabs_tip_shown";

/// `SegmentIdToHistogramVariant`: the UMA name of a segment, for example
/// `OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB` gives `NewTab`.
pub fn segment_id_to_histogram_variant(segment_id: SegmentId) -> String {
    if segment_id == SegmentId::OPTIMIZATION_TARGET_UNKNOWN {
        // Reached for boolean segment results, where UNKNOWN is valid.
        return "Other".to_string();
    }
    segment_id_to_histogram_variant_internal(segment_id)
}

/// `SegmentIdToHistogramVariantInternal`.
///
/// # Panics
///
/// Panics if the name has a character that is neither a letter, a digit nor
/// `_`, as the C++ `CHECK_EQ(ch, '_')` does. The names of the `SegmentId`
/// table have only capital letters, digits and underscores, so this does not
/// happen.
fn segment_id_to_histogram_variant_internal(segment_id: SegmentId) -> String {
    const OPTIMIZATION_SEGMENTATION_PREFIX: &str = "OPTIMIZATION_TARGET_SEGMENTATION_";
    const OPTIMIZATION_TARGET_PREFIX: &str = "OPTIMIZATION_TARGET_";
    let name = segment_id.name();
    // Remove the project name prefixes from the segment IDs and change to lower
    // case.
    let name = if let Some(rest) = name.strip_prefix(OPTIMIZATION_SEGMENTATION_PREFIX) {
        rest
    } else {
        name.strip_prefix(OPTIMIZATION_TARGET_PREFIX)
            .unwrap_or(name)
    };
    let name = name.to_ascii_lowercase();
    // Convert to camel case.
    let mut result = String::new();
    let mut cap_first_letter = true;
    for ch in name.chars() {
        if ch.is_ascii_lowercase() {
            if cap_first_letter {
                result.push(ch.to_ascii_uppercase());
            } else {
                result.push(ch);
            }
            cap_first_letter = false;
        } else if ch.is_ascii_digit() {
            result.push(ch);
            cap_first_letter = true;
        } else {
            assert_eq!(ch, '_', "segment name has an unexpected character");
            cap_first_letter = true;
        }
    }
    result
}

/// `GetSubsegmentKey`: the key of the subsegment mapping of `segmentation_key`.
pub fn get_subsegment_key(segmentation_key: &str) -> String {
    format!("{segmentation_key}{SUBSEGMENT_DISCRETE_MAPPING_SUFFIX}")
}
