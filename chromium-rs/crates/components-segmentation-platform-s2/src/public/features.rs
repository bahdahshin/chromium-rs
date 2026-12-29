// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/features.{h,cc}`: the
//! feature flags and their parameters.
//!
//! A `BASE_FEATURE(kName, ...)` with two arguments takes the name of the
//! feature from the identifier without its leading `k`, as `base` does.
//!
//! The defaults that depend on the platform follow the Linux build, which is
//! what this port targets. `IS_CHROMEOS` gives the Chrome OS defaults.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `BUILDFLAG(IS_CHROMEOS)`. This port is built for Linux, so it is `false`.
/// Set it to `true` to take the Chrome OS defaults.
pub const IS_CHROMEOS: bool = false;

/// Feature flag for segmentation platform.
pub const SEGMENTATION_PLATFORM_FEATURE: Feature = Feature {
    name: "SegmentationPlatform",
    enabled_by_default: true,
};

/// Feature flag for enabling UKM based engine.
pub const SEGMENTATION_PLATFORM_UKM_ENGINE: Feature = Feature {
    name: "SegmentationPlatformUkmEngine",
    enabled_by_default: !IS_CHROMEOS,
};

/// Feature flag for enabling adaptive toolbar v2 multi-output model.
pub const SEGMENTATION_PLATFORM_ADAPTIVE_TOOLBAR_V2_FEATURE: Feature = Feature {
    name: "SegmentationPlatformAdaptiveToolbarV2Feature",
    enabled_by_default: true,
};

/// Feature flag for enabling low engagement segmentation key.
pub const SEGMENTATION_PLATFORM_LOW_ENGAGEMENT_FEATURE: Feature = Feature {
    name: "SegmentationPlatformLowEngagementFeature",
    enabled_by_default: true,
};

/// Feature flag for enabling Feed user segments feature. Enabled on Android and
/// iOS only, so it is off in this build.
pub const SEGMENTATION_PLATFORM_FEED_SEGMENT_FEATURE: Feature = Feature {
    name: "SegmentationPlatformFeedSegmentFeature",
    enabled_by_default: false,
};

/// Feature flag for enabling categorization into resume heavy user.
pub const RESUME_HEAVY_USER_SEGMENT_FEATURE: Feature = Feature {
    name: "ResumeHeavyUserSegment",
    enabled_by_default: true,
};

/// Feature flag for enabling Power user segmentation.
pub const SEGMENTATION_PLATFORM_POWER_USER_FEATURE: Feature = Feature {
    name: "SegmentationPlatformPowerUserFeature",
    enabled_by_default: true,
};

/// Feature flag for enabling frequent feature user segment.
pub const FREQUENT_FEATURE_USER_SEGMENT_FEATURE: Feature = Feature {
    name: "FrequentFeatureUserSegmentFeature",
    enabled_by_default: true,
};

/// Feature flag for enabling contextual page actions.
pub const CONTEXTUAL_PAGE_ACTIONS: Feature = Feature {
    name: "ContextualPageActions",
    enabled_by_default: true,
};

/// Feature flag for enabling search user segment.
pub const SEGMENTATION_PLATFORM_SEARCH_USER: Feature = Feature {
    name: "SegmentationPlatformSearchUser",
    enabled_by_default: true,
};

/// Feature flag for device switcher segment.
pub const SEGMENTATION_PLATFORM_DEVICE_SWITCHER: Feature = Feature {
    name: "SegmentationPlatformDeviceSwitcher",
    enabled_by_default: true,
};

/// Feature flag for enabling tab grouping action feature.
pub const CONTEXTUAL_PAGE_ACTION_TAB_GROUPING: Feature = Feature {
    name: "ContextualPageActionTabGrouping",
    enabled_by_default: false,
};

/// Feature flag for enabling tab group throttling.
pub const CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING: Feature = Feature {
    name: "ContextualPageActionTabGroupThrottling",
    enabled_by_default: true,
};

/// Parameter: throttle the tab group action on a new tab.
pub const CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_THROTTLE_ON_NEW_TAB: FeatureParam<bool> =
    FeatureParam {
        feature: &CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING,
        name: "throttle_on_new_tab",
        default: false,
    };

/// Parameter: show the tab group action when it was not clicked in the last
/// day.
pub const CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_SHOW_WHEN_NOT_CLICKED_IN_LAST_DAY: FeatureParam<
    bool,
> = FeatureParam {
    feature: &CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING,
    name: "show_when_not_clicked_in_last_day",
    default: false,
};

/// Feature flag for enabling shopping user segment feature.
pub const SHOPPING_USER_SEGMENT_FEATURE: Feature = Feature {
    name: "ShoppingUserSegmentFeature",
    enabled_by_default: true,
};

/// Feature flag for enabling default reporting segments.
pub const SEGMENTATION_DEFAULT_REPORTING_SEGMENTS: Feature = Feature {
    name: "SegmentationDefaultReportingSegments",
    enabled_by_default: true,
};

/// Feature flag for enabling device tier segment.
pub const SEGMENTATION_PLATFORM_DEVICE_TIER: Feature = Feature {
    name: "SegmentationPlatformDeviceTier",
    enabled_by_default: true,
};

/// Feature flag for enabling tablet productivity user segment.
pub const SEGMENTATION_PLATFORM_TABLET_PRODUCTIVITY_USER: Feature = Feature {
    name: "SegmentationPlatformTabletProductivityUser",
    enabled_by_default: true,
};

/// Feature flag for enabling model execution report sampling.
pub const SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING: Feature = Feature {
    name: "SegmentationPlatformModelExecutionSampling",
    enabled_by_default: true,
};

/// Feature flag for enabling cross device user segment.
pub const SEGMENTATION_PLATFORM_CROSS_DEVICE_USER: Feature = Feature {
    name: "SegmentationPlatformCrossDeviceUser",
    enabled_by_default: true,
};

/// Feature flag for enabling intentional user segment.
pub const SEGMENTATION_PLATFORM_INTENTIONAL_USER: Feature = Feature {
    name: "SegmentationPlatformIntentionalUser",
    enabled_by_default: true,
};

/// Feature flag for enabling password manager user segment.
pub const SEGMENTATION_PLATFORM_PASSWORD_MANAGER_USER: Feature = Feature {
    name: "SegmentationPlatformPasswordManagerUser",
    enabled_by_default: true,
};

/// Feature flag for enabling tab resumption ranker.
pub const SEGMENTATION_PLATFORM_TAB_RESUMPTION_RANKER: Feature = Feature {
    name: "SegmentationPlatformTabResumptionRanker",
    enabled_by_default: false,
};

/// Feature flag for enabling android home module ranker.
pub const SEGMENTATION_PLATFORM_ANDROID_HOME_MODULE_RANKER: Feature = Feature {
    name: "SegmentationPlatformAndroidHomeModuleRanker",
    enabled_by_default: true,
};

/// Feature flag for enabling on-demand service for ranking android home
/// modules.
pub const SEGMENTATION_PLATFORM_ANDROID_HOME_MODULE_RANKER_V2: Feature = Feature {
    name: "SegmentationPlatformAndroidHomeModuleRankerV2",
    enabled_by_default: false,
};

/// Feature flag for controlling sampling of training data collection.
pub const SEGMENTATION_PLATFORM_TIME_DELAY_SAMPLING: Feature = Feature {
    name: "SegmentationPlatformTimeDelaySampling",
    enabled_by_default: false,
};

/// Feature flag for turning of signal database cache. Enabled only on iOS.
pub const SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE: Feature = Feature {
    name: "SegmentationPlatformSignalDbCache",
    enabled_by_default: false,
};

/// Feature flag for Compose promotion targeting.
pub const SEGMENTATION_PLATFORM_COMPOSE_PROMOTION: Feature = Feature {
    name: "SegmentationPlatformComposePromotion",
    enabled_by_default: true,
};

/// Feature flag for using SQL database for UMA signals.
pub const SEGMENTATION_PLATFORM_UMA_FROM_SQL_DB: Feature = Feature {
    name: "SegmentationPlatformUmaFromSqlDb",
    enabled_by_default: !IS_CHROMEOS,
};

/// Feature flag for enabling the URL visit resumption ranker.
pub const SEGMENTATION_PLATFORM_URL_VISIT_RESUMPTION_RANKER: Feature = Feature {
    name: "SegmentationPlatformURLVisitResumptionRanker",
    enabled_by_default: true,
};

/// Feature flag for the ephemeral bottom rank. Disabled on iOS only.
pub const SEGMENTATION_PLATFORM_EPHEMERAL_BOTTOM_RANK: Feature = Feature {
    name: "SegmentationPlatformEphemeralBottomRank",
    enabled_by_default: true,
};

/// Parameter name: force the ephemeral card to show.
pub const EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM: &str =
    "EphemeralCardRankerForceShowCardParam";

/// Parameter name: force the ephemeral card to hide.
pub const EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM: &str =
    "EphemeralCardRankerForceHideCardParam";

/// Feature flag for enabling the Ephemeral Card ranker. Enabled on iOS and
/// Android only.
pub const SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER: Feature = Feature {
    name: "SegmentationPlatformEphemeralCardRanker",
    enabled_by_default: false,
};

/// Feature flag for the segmentation survey page. Enabled on Android only.
pub const SEGMENTATION_SURVEY_PAGE: Feature = Feature {
    name: "SegmentationSurveyPage",
    enabled_by_default: false,
};

/// Parameter: show the survey internals page.
pub const SEGMENTATION_SURVEY_INTERNALS_PAGE: FeatureParam<bool> = FeatureParam {
    feature: &SEGMENTATION_SURVEY_PAGE,
    name: "survey_internals_page",
    default: true,
};

/// Feature flag for the Android app integration module.
pub const ANDROID_APP_INTEGRATION_MODULE: Feature = Feature {
    name: "AndroidAppIntegrationModule",
    enabled_by_default: true,
};

/// Parameter: force the auxiliary search card to show.
pub const MAX_AUXILIARY_SEARCH_FORCE_SHOW: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_APP_INTEGRATION_MODULE,
    name: "force_card_shown",
    default: false,
};

/// Parameter: the maximum number of impressions of the auxiliary search card.
pub const MAX_AUXILIARY_SEARCH_CARD_IMPRESSIONS: FeatureParam<i32> = FeatureParam {
    feature: &ANDROID_APP_INTEGRATION_MODULE,
    name: "max_auxiliary_search_card_impressions",
    default: 3,
};

/// Parameter: show the third party card of the Android app integration module.
pub const ANDROID_APP_INTEGRATION_MODULE_SHOW_THIRD_PARTY_CARD: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_APP_INTEGRATION_MODULE,
    name: "show_third_party_card",
    default: false,
};

/// Feature flag for enabling FedCM user segment. Disabled on Android only.
pub const SEGMENTATION_PLATFORM_FEDCM_USER: Feature = Feature {
    name: "SegmentationPlatformFedCmUser",
    enabled_by_default: true,
};

/// Feature flag enabling checking a propensity model before showing a default
/// browser promo.
pub const DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL: Feature = Feature {
    name: "DefaultBrowserPromoPropensityModel",
    enabled_by_default: false,
};

/// Parameter: record opportunity metrics and show the promo regardless of the
/// model score.
pub const DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL_LOG_MODEL_RESULT_AND_SHOW_PROMO: FeatureParam<
    bool,
> = FeatureParam {
    feature: &DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL,
    name: "log_model_result_and_show_promo",
    default: false,
};

/// Parameter: the minimum model score required to show the default browser
/// promo.
pub const DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL_SCORE_THRESHOLD: FeatureParam<f64> =
    FeatureParam {
        feature: &DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL,
        name: "score_threshold",
        default: 0.8,
    };

/// Parameter: the experiment cohort, used to reset and track first-time
/// opportunity metrics.
pub const DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL_EXPERIMENT_COHORT: FeatureParam<i32> =
    FeatureParam {
        feature: &DEFAULT_BROWSER_PROMO_PROPENSITY_MODEL,
        name: "opportunity_experiment_cohort",
        default: 1,
    };

/// Feature flag for the ephemeral Default Browser card in the Magic Stack on
/// iOS. Disabled in this build.
pub const DEFAULT_BROWSER_MAGIC_STACK_IOS: Feature = Feature {
    name: "DefaultBrowserMagicStackIos",
    enabled_by_default: false,
};

/// Parameter: the maximum number of impressions of the Default Browser card on
/// iOS.
pub const MAX_DEFAULT_BROWSER_MAGIC_STACK_IOS_IMPRESSIONS: FeatureParam<i32> = FeatureParam {
    feature: &DEFAULT_BROWSER_MAGIC_STACK_IOS,
    name: "max_default_browser_magic_stack_ios_impressions",
    default: 6,
};

/// Feature flag for enabling the tips notifications ranker.
pub const ANDROID_TIPS_NOTIFICATIONS: Feature = Feature {
    name: "AndroidTipsNotifications",
    enabled_by_default: true,
};

/// Feature flag for enabling the tips notifications ranker V2.
pub const ANDROID_TIPS_NOTIFICATIONS_V2: Feature = Feature {
    name: "AndroidTipsNotificationsV2",
    enabled_by_default: false,
};

/// Parameter: prioritize tips notifications based on ecosystem lock-in.
pub const ECOSYSTEM_LOCK_IN: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "ecosystem_lock_in",
    default: false,
};

/// Parameter: prioritize tips notifications based on utility and organization.
pub const UTILITY_AND_ORGANIZATION: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "utility_and_organization",
    default: false,
};

/// Parameter: the control of the Password Autofill tip.
pub const ENABLE_PASSWORD_AUTOFILL_TIP: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "enable_password_autofill_tip",
    default: true,
};

/// Parameter: the control of the Signin tip.
pub const ENABLE_SIGNIN_TIP: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "enable_signin_tip",
    default: true,
};

/// Parameter: the control of the Create Tab Groups tip.
pub const ENABLE_CREATE_TAB_GROUPS_TIP: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "enable_create_tab_groups_tip",
    default: true,
};

/// Parameter: the control of the Customize MVT tip.
pub const ENABLE_CUSTOMIZE_MVT_TIP: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "enable_customize_mvt_tip",
    default: true,
};

/// Parameter: the control of the Recent Tabs tip.
pub const ENABLE_RECENT_TABS_TIP: FeatureParam<bool> = FeatureParam {
    feature: &ANDROID_TIPS_NOTIFICATIONS_V2,
    name: "enable_recent_tabs_tip",
    default: true,
};

/// Feature flag for the Magic Stack NTP Theme tip on iOS.
pub const MAGIC_STACK_NTP_THEME_TIP_IOS: Feature = Feature {
    name: "MagicStackNTPThemeTipIos",
    enabled_by_default: false,
};

/// Feature flag for the Magic Stack NTP Customization tip on iOS.
pub const MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS: Feature = Feature {
    name: "MagicStackNTPCustomizationTipIos",
    enabled_by_default: false,
};

/// Feature flag for the Magic Stack Tips Notification tip on iOS.
pub const MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS: Feature = Feature {
    name: "MagicStackTipsNotificationTipIos",
    enabled_by_default: false,
};

/// Parameter name of the Actionable variation of the Magic Stack tips.
pub const MAGIC_STACK_NTP_THEME_TIP_IOS_ACTIONABLE_PARAM: &str = "actionable_variation";

/// Parameter name of the Actionable variation of the NTP Customization tip.
pub const MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS_ACTIONABLE_PARAM: &str = "actionable_variation";

/// Parameter name of the Actionable variation of the Tips Notification tip.
pub const MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS_ACTIONABLE_PARAM: &str = "actionable_variation";

/// Parameter: the Actionable variation of the NTP Theme tip on iOS.
pub const MAGIC_STACK_NTP_THEME_TIP_IOS_ACTIONABLE: FeatureParam<bool> = FeatureParam {
    feature: &MAGIC_STACK_NTP_THEME_TIP_IOS,
    name: MAGIC_STACK_NTP_THEME_TIP_IOS_ACTIONABLE_PARAM,
    default: false,
};

/// Parameter: the Actionable variation of the NTP Customization tip on iOS.
pub const MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS_ACTIONABLE: FeatureParam<bool> = FeatureParam {
    feature: &MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS,
    name: MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS_ACTIONABLE_PARAM,
    default: false,
};

/// Parameter: the Actionable variation of the Tips Notification tip on iOS.
pub const MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS_ACTIONABLE: FeatureParam<bool> = FeatureParam {
    feature: &MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS,
    name: MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS_ACTIONABLE_PARAM,
    default: false,
};

/// Returns true if the Actionable variation of the NTP Theme tip is enabled,
/// and false for the Non-Actionable variation.
pub fn is_magic_stack_ntp_theme_tip_ios_actionable_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAGIC_STACK_NTP_THEME_TIP_IOS)
        && MAGIC_STACK_NTP_THEME_TIP_IOS_ACTIONABLE.get(features)
}

/// Returns true if the Actionable variation of the NTP Customization tip is
/// enabled, and false for the Non-Actionable variation.
pub fn is_magic_stack_ntp_customization_tip_ios_actionable_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS)
        && MAGIC_STACK_NTP_CUSTOMIZATION_TIP_IOS_ACTIONABLE.get(features)
}

/// Returns true if the Actionable variation of the Tips Notification tip is
/// enabled, and false for the Non-Actionable variation.
pub fn is_magic_stack_tips_notification_tip_ios_actionable_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS)
        && MAGIC_STACK_TIPS_NOTIFICATION_TIP_IOS_ACTIONABLE.get(features)
}

/// Feature flag for the Magic Stack Gemini tip on iOS.
pub const MAGIC_STACK_GEMINI_TIP_IOS: Feature = Feature {
    name: "MagicStackGeminiTipIos",
    enabled_by_default: false,
};

/// Parameter name of the subheader copy variation of the Gemini tip.
pub const MAGIC_STACK_GEMINI_TIP_IOS_SUBHEADER_VARIANT_PARAM: &str = "subheader_variant";

/// Parameter: the subheader copy variation of the Gemini tip, where 0 is the
/// CUJs variation, 1 is Tab Sharing and 2 is Multi-Tab.
pub const MAGIC_STACK_GEMINI_TIP_IOS_SUBHEADER_VARIANT: FeatureParam<i32> = FeatureParam {
    feature: &MAGIC_STACK_GEMINI_TIP_IOS,
    name: MAGIC_STACK_GEMINI_TIP_IOS_SUBHEADER_VARIANT_PARAM,
    default: 0,
};

/// Subheader copy variations for the Magic Stack Gemini tip on iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagicStackGeminiTipSubheaderVariant {
    /// "Shop, plan, and ask about anything on your page".
    ValueInCUJs = 0,
    /// "Ask about anything on your page".
    TabSharing = 1,
    /// "Compare and summarize across multiple tabs".
    MultiTab = 2,
}

/// Returns the active subheader variation for `MAGIC_STACK_GEMINI_TIP_IOS`,
/// clamping out-of-range values to `ValueInCUJs`.
pub fn get_magic_stack_gemini_tip_ios_subheader_variant(
    features: &FeatureList,
) -> MagicStackGeminiTipSubheaderVariant {
    if !features.is_enabled(&MAGIC_STACK_GEMINI_TIP_IOS) {
        return MagicStackGeminiTipSubheaderVariant::ValueInCUJs;
    }
    match MAGIC_STACK_GEMINI_TIP_IOS_SUBHEADER_VARIANT.get(features) {
        1 => MagicStackGeminiTipSubheaderVariant::TabSharing,
        2 => MagicStackGeminiTipSubheaderVariant::MultiTab,
        _ => MagicStackGeminiTipSubheaderVariant::ValueInCUJs,
    }
}
