// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_switches.h` and `.cc`: the
//! command line switch names, the feature flags, their field trial parameters,
//! and the functions that read them.
//!
//! Each `BASE_FEATURE` is a [`Feature`] constant, and each `BASE_FEATURE_PARAM`
//! is a [`FeatureParam`] or an [`EnumFeatureParam`] constant. The name of a
//! feature is the C++ identifier without its leading `k`, as in `base::Feature`.
//! The name of a parameter given without a name is the same. The state of the
//! features is read from a [`FeatureList`] passed by the caller, not from a
//! global list.
//!
//! The constants are those of a Linux or ChromeOS build with Dice, bound
//! session credentials and extensions enabled. See the crate documentation.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::signin_pref_names::BOUND_SESSION_CREDENTIALS_ENABLED;

/// `AccountPreviewSwitchingAccountDesktopArm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccountPreviewSwitchingAccountDesktopArm {
    InProfileSwitch,
    NewProfile,
}

/// `RefreshTokenBindingUpgradeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefreshTokenBindingUpgradeType {
    DarkLaunch,
    LiveLaunch,
}

pub const CLEAR_TOKEN_SERVICE: &str = "clear-token-service";

pub const DISABLE_SIGNIN_PROMO_ON_AVATAR_PILL_FOR_TESTING: &str =
    "disable-signin-promo-on-avatar-pill-for-testing";

pub const FORCE_FRE_DEFAULT_BROWSER_STEP: &str = "force-fre-default-browser-step";

pub const FORCE_FRE_FEATURE_SHOWCASE_STEPS: &str = "force-fre-feature-showcase-steps";

pub const AI_SUBSCRIPTION_AVATAR_RING_FOLLOWUP: Feature = Feature {
    name: "AiSubscriptionAvatarRingFollowup",
    enabled_by_default: false,
};

pub const AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE: Feature = Feature {
    name: "AvoidAutoTriggerListAccountsOnStale",
    enabled_by_default: false,
};

pub const BEFORE_FIRST_RUN_DESKTOP_REFRESH_SURVEY: Feature = Feature {
    name: "BeforeFirstRunDesktopRefreshSurvey",
    enabled_by_default: false,
};

pub const BOUND_SESSION_CREDENTIALS_KILL_SWITCH: Feature = Feature {
    name: "BoundSessionCredentialsKillSwitch",
    enabled_by_default: false,
};

pub const CHROME_IDENTITY_SURVEY_ADDRESS_BUBBLE_SIGNIN: Feature = Feature {
    name: "ChromeIdentitySurveyAddressBubbleSignin",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_DICE_WEB_SIGNIN_ACCEPTED: Feature = Feature {
    name: "ChromeIdentitySurveyDiceWebSigninAccepted",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_DICE_WEB_SIGNIN_DECLINED: Feature = Feature {
    name: "ChromeIdentitySurveyDiceWebSigninDeclined",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_FIRST_RUN_SIGNIN: Feature = Feature {
    name: "ChromeIdentitySurveyFirstRunSignin",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_PASSWORD_BUBBLE_SIGNIN: Feature = Feature {
    name: "ChromeIdentitySurveyPasswordBubbleSignin",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_PROFILE_MENU_DISMISSED: Feature = Feature {
    name: "ChromeIdentitySurveyProfileMenuDismissed",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_PROFILE_MENU_SIGNIN: Feature = Feature {
    name: "ChromeIdentitySurveyProfileMenuSignin",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_PROFILE_PICKER_ADD_PROFILE_SIGNIN: Feature = Feature {
    name: "ChromeIdentitySurveyProfilePickerAddProfileSignin",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_SIGNIN_INTERCEPT_PROFILE_SEPARATION: Feature = Feature {
    name: "ChromeIdentitySurveySigninInterceptProfileSeparation",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_SIGNIN_PROMO_BUBBLE_DISMISSED: Feature = Feature {
    name: "ChromeIdentitySurveySigninPromoBubbleDismissed",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_SWITCH_PROFILE_FROM_PROFILE_MENU: Feature = Feature {
    name: "ChromeIdentitySurveySwitchProfileFromProfileMenu",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_SWITCH_PROFILE_FROM_PROFILE_PICKER: Feature = Feature {
    name: "ChromeIdentitySurveySwitchProfileFromProfilePicker",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_LAUNCH_WITH_DELAY: Feature = Feature {
    name: "ChromeIdentitySurveyLaunchWithDelay",
    enabled_by_default: true,
};

pub const CHROME_IDENTITY_SURVEY_LAUNCH_WITH_DELAY_DURATION: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &CHROME_IDENTITY_SURVEY_LAUNCH_WITH_DELAY,
        name: "launch_delay_duration",
        default: TimeDelta::from_millis(3000),
    };

pub const CHROME_OS_USE_CONSENT_LEVEL_SIGNIN_FOR_NEW_USERS: Feature = Feature {
    name: "ChromeOsUseConsentLevelSigninForNewUsers",
    enabled_by_default: true,
};

pub const CLEAR_PREFS_ON_SIGNOUT: Feature = Feature {
    name: "ClearPrefsOnSignout",
    enabled_by_default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP: Feature = Feature {
    name: "CrossDeviceSigninFromDesktop",
    enabled_by_default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP,
    name: "url",
    default: "https://www.google.com/chrome/go-mobile?entry_point_id=1&email=$1",
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_NEW_BADGE: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP,
    name: "show_new_badge",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP: Feature = Feature {
    name: "CrossDeviceSigninFromDesktopFollowup",
    enabled_by_default: false,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_WHATS_NEW: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP,
    name: "whats_new",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_BOOKMARK_SAVE: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP,
    name: "bookmark_save",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_PASSWORD_SAVE: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP,
    name: "password_save",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_ADDRESS_SAVE: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP,
    name: "address_save",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_FROM_DESKTOP_PAYMENT_SAVE: FeatureParam<bool> = FeatureParam {
    feature: &CROSS_DEVICE_SIGNIN_FROM_DESKTOP_FOLLOWUP,
    name: "payment_save",
    default: true,
};

pub const CROSS_DEVICE_SIGNIN_PROMO_ELIGIBILITY_LOGGING: Feature = Feature {
    name: "CrossDeviceSigninPromoEligibilityLogging",
    enabled_by_default: true,
};

pub const DICE_ENABLE_SYNC_RESPONSE_HEADER_OUTERMOST_MAIN_FRAME_ONLY: Feature = Feature {
    name: "DiceEnableSyncResponseHeaderOutermostMainFrameOnly",
    enabled_by_default: true,
};

pub const DICE_HEADER_VERSION2: Feature = Feature {
    name: "DiceHeaderVersion2",
    enabled_by_default: true,
};

pub const DICE_INTERCEPT_SANITIZE_GAIA_URL: Feature = Feature {
    name: "DiceInterceptSanitizeGaiaUrl",
    enabled_by_default: true,
};

pub const DICE_LINKED_ACCOUNTS: Feature = Feature {
    name: "DiceLinkedAccounts",
    enabled_by_default: true,
};

pub const DICE_SIGNOUT_RESPONSE_HEADER_OUTERMOST_MAIN_FRAME_ONLY: Feature = Feature {
    name: "DiceSignoutResponseHeaderOutermostMainFrameOnly",
    enabled_by_default: true,
};

pub const DISABLE_FIRST_RUN_ANIMATIONS_FOR_TESTING: Feature = Feature {
    name: "DisableFirstRunAnimationsForTesting",
    enabled_by_default: false,
};

pub const ENABLE_ACCOUNT_PREVIEW_DATA: Feature = Feature {
    name: "EnableAccountPreviewData",
    enabled_by_default: true,
};

pub const ACCOUNT_PREVIEW_DATA_PERIODIC_REFRESH_TIMING: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA,
    name: "AccountPreviewDataPeriodicRefreshTiming",
    default: TimeDelta::from_hours(24),
};

pub const ACCOUNT_PREVIEW_DATA429_RATE_LIMIT_DURATION: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA,
    name: "AccountPreviewData429RateLimitDuration",
    default: TimeDelta::from_hours(24),
};

pub const ACCOUNT_PREVIEW_DATA_PERSIST_ACCOUNTS: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA,
    name: "persist_accounts",
    default: true,
};

pub const ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS: Feature = Feature {
    name: "EnableAccountPreviewDataFetchOptimizations",
    enabled_by_default: true,
};

pub const ACCOUNT_PREVIEW_DATA_REDUCED_TYPES: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
    name: "AccountPreviewDataReducedTypes",
    default: true,
};

pub const ACCOUNT_PREVIEW_DATA_PRECONNECT: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
    name: "AccountPreviewDataPreconnect",
    default: true,
};

pub const ACCOUNT_PREVIEW_DATA_MEDIUM_PRIORITY: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
    name: "AccountPreviewDataMediumPriority",
    default: true,
};

pub const ENABLE_ACCOUNT_PREVIEW_ENTITY_PREVIEWS: Feature = Feature {
    name: "EnableAccountPreviewEntityPreviews",
    enabled_by_default: true,
};

pub const ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT: Feature = Feature {
    name: "EnableAccountPreviewPreferredAccount",
    enabled_by_default: true,
};

pub const PASSWORDS_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "PasswordsQ1Threshold",
    default: 9,
};

pub const PASSWORDS_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "PasswordsMedianThreshold",
    default: 32,
};

pub const PASSWORDS_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "PasswordsQ3Threshold",
    default: 92,
};

pub const BOOKMARKS_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "BookmarksQ1Threshold",
    default: 4,
};

pub const BOOKMARKS_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "BookmarksMedianThreshold",
    default: 13,
};

pub const BOOKMARKS_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "BookmarksQ3Threshold",
    default: 41,
};

pub const AUTOFILL_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillQ1Threshold",
    default: 15,
};

pub const AUTOFILL_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillMedianThreshold",
    default: 95,
};

pub const AUTOFILL_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillQ3Threshold",
    default: 363,
};

pub const AUTOFILL_WALLET_METADATA_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillWalletMetadataQ1Threshold",
    default: 1,
};

pub const AUTOFILL_WALLET_METADATA_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillWalletMetadataMedianThreshold",
    default: 2,
};

pub const AUTOFILL_WALLET_METADATA_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "AutofillWalletMetadataQ3Threshold",
    default: 3,
};

pub const READING_LIST_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ReadingListQ1Threshold",
    default: 1,
};

pub const READING_LIST_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ReadingListMedianThreshold",
    default: 2,
};

pub const READING_LIST_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ReadingListQ3Threshold",
    default: 3,
};

pub const EXTENSIONS_Q1_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ExtensionsQ1Threshold",
    default: 2,
};

pub const EXTENSIONS_MEDIAN_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ExtensionsMedianThreshold",
    default: 3,
};

pub const EXTENSIONS_Q3_THRESHOLD: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    name: "ExtensionsQ3Threshold",
    default: 6,
};

pub const ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT_FOLLOWUP: Feature = Feature {
    name: "EnableAccountPreviewPreferredAccountFollowup",
    enabled_by_default: false,
};

pub const ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT_INTERCEPT: Feature = Feature {
    name: "EnableAccountPreviewPreferredAccountIntercept",
    enabled_by_default: false,
};

pub const ACCOUNT_PREVIEW_PREFERRED_ACCOUNT_INTERCEPT_FETCH_TIMEOUT: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT_INTERCEPT,
        name: "AccountPreviewPreferredAccountInterceptFetchTimeout",
        default: TimeDelta::from_secs(1),
    };

pub const ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT: Feature = Feature {
    name: "EnableAccountPreviewSwitchingAccount",
    enabled_by_default: false,
};

pub const ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT_SKIP_COOLDOWN: FeatureParam<bool> =
    FeatureParam {
        feature: &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
        name: "SkipCooldown",
        default: false,
    };

pub const ACCOUNT_PREVIEW_SWITCHING_ACCOUNT_DESKTOP_ARM: EnumFeatureParam<
    AccountPreviewSwitchingAccountDesktopArm,
> = EnumFeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
    name: "AccountPreviewSwitchingAccountDesktopArm",
    default: AccountPreviewSwitchingAccountDesktopArm::InProfileSwitch,
    options: &[
        (
            "in_profile_switch",
            AccountPreviewSwitchingAccountDesktopArm::InProfileSwitch,
        ),
        (
            "new_profile",
            AccountPreviewSwitchingAccountDesktopArm::NewProfile,
        ),
    ],
};

pub const ACCOUNT_PREVIEW_SWITCHING_ACCOUNT_STARTUP_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
    name: "AccountPreviewSwitchingAccountStartupDelay",
    default: TimeDelta::from_secs(4),
};

pub const ACCOUNT_PREVIEW_SWITCHING_ACCOUNT_MAX_SWITCH_BACK_COUNT: FeatureParam<i32> =
    FeatureParam {
        feature: &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
        name: "AccountPreviewSwitchingAccountMaxSwitchBackCount",
        default: -1,
    };

pub const ENABLE_AI_SUBSCRIPTION_AVATAR_RING: Feature = Feature {
    name: "EnableAiSubscriptionAvatarRing",
    enabled_by_default: true,
};

pub const ENABLE_BOUND_SESSION_CREDENTIALS: Feature = Feature {
    name: "EnableBoundSessionCredentials",
    enabled_by_default: false,
};

pub const ENABLE_BOUND_SESSION_CREDENTIALS_EXCLUSIVE_REGISTRATION_PATH: FeatureParam<&'static str> =
    FeatureParam {
        feature: &ENABLE_BOUND_SESSION_CREDENTIALS,
        name: "exclusive-registration-path",
        default: "",
    };

pub const ENABLE_CHROME_REFRESH_TOKEN_BINDING: Feature = Feature {
    name: "EnableChromeRefreshTokenBinding",
    enabled_by_default: false,
};

pub const ENABLE_CHROME_REFRESH_TOKEN_BINDING_ES384: Feature = Feature {
    name: "EnableChromeRefreshTokenBindingEs384",
    enabled_by_default: false,
};

pub const ENABLE_CHROME_REFRESH_TOKEN_BINDING_UPGRADE: Feature = Feature {
    name: "EnableChromeRefreshTokenBindingUpgrade",
    enabled_by_default: false,
};

pub const REFRESH_TOKEN_BINDING_UPGRADE_TYPE: EnumFeatureParam<RefreshTokenBindingUpgradeType> =
    EnumFeatureParam {
        feature: &ENABLE_CHROME_REFRESH_TOKEN_BINDING_UPGRADE,
        name: "upgrade-type",
        default: RefreshTokenBindingUpgradeType::LiveLaunch,
        options: &[
            ("dark-launch", RefreshTokenBindingUpgradeType::DarkLaunch),
            ("live-launch", RefreshTokenBindingUpgradeType::LiveLaunch),
        ],
    };

pub const ENABLE_COOKIE_BINDING_COOKIE_UPGRADE: Feature = Feature {
    name: "EnableCookieBindingCookieUpgrade",
    enabled_by_default: false,
};

pub const COOKIE_BINDING_UPGRADE_SESSION_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &ENABLE_COOKIE_BINDING_COOKIE_UPGRADE,
    name: "CookieBindingUpgradeSessionId",
    default: "sidts_session",
};

pub const ENABLE_MTLS_TOKEN_BINDING: Feature = Feature {
    name: "EnableMtlsTokenBinding",
    enabled_by_default: false,
};

pub const ENABLE_OAUTH_MULTILOGIN_COOKIES_BINDING: Feature = Feature {
    name: "EnableOAuthMultiloginCookiesBinding",
    enabled_by_default: false,
};

pub const ENABLE_OAUTH_MULTILOGIN_COOKIES_BINDING_SERVER_EXPERIMENT: Feature = Feature {
    name: "EnableOAuthMultiloginCookiesBindingServerExperiment",
    enabled_by_default: false,
};

pub const OAUTH_MULTILOGIN_COOKIE_BINDING_ENFORCED: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_OAUTH_MULTILOGIN_COOKIES_BINDING_SERVER_EXPERIMENT,
    name: "enforced",
    default: true,
};

pub const ENABLE_OAUTH_MULTILOGIN_STANDARD_COOKIES_BINDING: Feature = Feature {
    name: "EnableOAuthMultiloginStandardCookiesBinding",
    enabled_by_default: false,
};

pub const ENABLE_OAUTH_MULTILOGIN_STANDARD_COOKIES_BINDING_FOR_SECONDARY_PARTITIONS: Feature =
    Feature {
        name: "EnableOAuthMultiloginStandardCookiesBindingForSecondaryPartitions",
        enabled_by_default: false,
    };

pub const ENABLE_OAUTH_MULTILOGIN_YOUTUBE_COOKIES_BINDING: Feature = Feature {
    name: "EnableOAuthMultiloginYoutubeCookiesBinding",
    enabled_by_default: false,
};

pub const OAUTH_MULTILOGIN_YOUTUBE_COOKIE_BINDING_ENFORCED: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_OAUTH_MULTILOGIN_YOUTUBE_COOKIES_BINDING,
    name: "OAuthMultiloginYoutubeCookieBindingEnforced",
    default: true,
};

pub const ENABLE_SEARCH_AI_MODE_SIGNIN_PROMO: Feature = Feature {
    name: "EnableSearchAIModeSigninPromo",
    enabled_by_default: false,
};

pub const SEARCH_AI_MODE_PROMO_PAGE_LOAD_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_SEARCH_AI_MODE_SIGNIN_PROMO,
    name: "SearchAIModePromoPageLoadDelay",
    default: TimeDelta::from_secs(4),
};

pub const SEARCH_AI_MODE_PROMO_FREQUENCY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_SEARCH_AI_MODE_SIGNIN_PROMO,
    name: "SearchAIModePromoFrequency",
    default: TimeDelta::from_days(14),
};

pub const ENTERPRISE_SIGNIN_DIALOGS_REFRESH: Feature = Feature {
    name: "EnterpriseSigninDialogsRefresh",
    enabled_by_default: false,
};

pub const EXTENSION_WEB_AUTH_FLOW_INITIATOR_ORIGIN: Feature = Feature {
    name: "ExtensionWebAuthFlowInitiatorOrigin",
    enabled_by_default: true,
};

pub const FETCH_ACCOUNT_CAPABILITIES_ON_RESTART: Feature = Feature {
    name: "FetchAccountCapabilitiesOnRestart",
    enabled_by_default: true,
};

pub const FIRST_RUN_DESKTOP_CHOICE_SCREEN_REFRESH: Feature = Feature {
    name: "FirstRunDesktopChoiceScreenRefresh",
    enabled_by_default: false,
};

pub const FIRST_RUN_DESKTOP_REFRESH: Feature = Feature {
    name: "FirstRunDesktopRefresh",
    enabled_by_default: false,
};

pub const FIRST_RUN_DESKTOP_REFRESH_SURVEY: Feature = Feature {
    name: "FirstRunDesktopRefreshSurvey",
    enabled_by_default: false,
};

pub const FIRST_RUN_DESKTOP_REVAMP: Feature = Feature {
    name: "FirstRunDesktopRevamp",
    enabled_by_default: false,
};

pub const FIRST_RUN_DESKTOP_REVAMP_NO_FEATURE_SHOWCASE_SURVEY: Feature = Feature {
    name: "FirstRunDesktopRevampNoFeatureShowcaseSurvey",
    enabled_by_default: false,
};

pub const FIRST_RUN_DESKTOP_REVAMP_SOUND: Feature = Feature {
    name: "FirstRunDesktopRevampSound",
    enabled_by_default: true,
};

pub const FIRST_RUN_DESKTOP_REVAMP_SURVEY: Feature = Feature {
    name: "FirstRunDesktopRevampSurvey",
    enabled_by_default: false,
};

pub const GAIA_ACCOUNT_ID_ENFORCEMENT: Feature = Feature {
    name: "GaiaAccountIdEnforcement",
    enabled_by_default: true,
};

pub const GAIA_AND_AVATAR_CUSTOMIZATION: Feature = Feature {
    name: "GaiaAndAvatarCustomization",
    enabled_by_default: false,
};

pub const MAGI_CHROME_PASSKEY_SIGN_IN: Feature = Feature {
    name: "MagiChromePasskeySignIn",
    enabled_by_default: false,
};

pub const MAGI_CHROME_PASSKEY_SIGN_IN_FLOW_TYPE: FeatureParam<&'static str> = FeatureParam {
    feature: &MAGI_CHROME_PASSKEY_SIGN_IN,
    name: "flow_type",
    default: "",
};

pub const MAGI_CHROME_PASSKEY_SIGN_IN_GAIA_EXP_BRANCH: FeatureParam<i32> = FeatureParam {
    feature: &MAGI_CHROME_PASSKEY_SIGN_IN,
    name: "magichrome_fre_exp_branch",
    default: 0,
};

pub const MEASURE_GOOGLE_WEB_ACCOUNT_ALIGNMENT: Feature = Feature {
    name: "MeasureGoogleWebAccountAlignment",
    enabled_by_default: true,
};

pub const PRE_FIRST_RUN_DESKTOP_REFRESH: Feature = Feature {
    name: "PreFirstRunDesktopRefresh",
    enabled_by_default: false,
};

pub const PRE_FIRST_RUN_DESKTOP_REFRESH_NO_FEATURE_SHOWCASE_SURVEY: Feature = Feature {
    name: "PreFirstRunDesktopRefreshNoFeatureShowcaseSurvey",
    enabled_by_default: false,
};

pub const PRE_FIRST_RUN_DESKTOP_REFRESH_SURVEY: Feature = Feature {
    name: "PreFirstRunDesktopRefreshSurvey",
    enabled_by_default: false,
};

pub const PROFILE_CREATION_DECLINE_SIGNIN_CTA_EXPERIMENT: Feature = Feature {
    name: "ProfileCreationDeclineSigninCTAExperiment",
    enabled_by_default: true,
};

pub const PROFILES_REORDERING: Feature = Feature {
    name: "ProfilesReordering",
    enabled_by_default: false,
};

pub const REAUTH_SKIP_IDENTIFIER_PAGE: Feature = Feature {
    name: "ReauthSkipIdentifierPage",
    enabled_by_default: false,
};

pub const REAUTH_SKIP_IDENTIFIER_PAGE_FOLLOWUP: Feature = Feature {
    name: "ReauthSkipIdentifierPageFollowup",
    enabled_by_default: false,
};

pub const RECORD_CHROME_LAST_SIGNIN_TIME: Feature = Feature {
    name: "RecordChromeLastSigninTime",
    enabled_by_default: true,
};

pub const REPLACE_MANAGE_PROFILE_WITH_DIALOG: Feature = Feature {
    name: "ReplaceManageProfileWithDialog",
    enabled_by_default: false,
};

pub const RESTRICT_DEVICE_MANAGEMENT_SERVICE_OAUTH_SCOPE: Feature = Feature {
    name: "RestrictDeviceManagementServiceOAuthScope",
    enabled_by_default: true,
};

pub const SEARCH_AI_MODE_SIGN_IN_PROMO_SELF_DISMISSAL: Feature = Feature {
    name: "SearchAIModeSignInPromoSelfDismissal",
    enabled_by_default: true,
};

pub const SIGNIN_INTERCEPT_GRAPHIC_UPDATE: Feature = Feature {
    name: "SigninInterceptGraphicUpdate",
    enabled_by_default: false,
};

pub const SIGN_IN_PROMO_MATERIAL_NEXT_UI: Feature = Feature {
    name: "SignInPromoMaterialNextUI",
    enabled_by_default: true,
};

pub const SIGNIN_URL_LOADER_THROTTLE_NAVIGATION_ONLY: Feature = Feature {
    name: "SigninURLLoaderThrottleNavigationOnly",
    enabled_by_default: true,
};

pub const SIGNIN_WINDOWS10_DEPRECIATION_STATE_BYPASS_FOR_TESTING: Feature = Feature {
    name: "SigninWindows10DepreciationStateBypassForTesting",
    enabled_by_default: false,
};

pub const SIGNIN_WINDOWS10_DEPRECIATION_STATE_FOR_TESTING: Feature = Feature {
    name: "SigninWindows10DepreciationStateForTesting",
    enabled_by_default: false,
};

pub const SKIP_LIST_ACCOUNTS_WITHOUT_GAIA_COOKIES: Feature = Feature {
    name: "SkipListAccountsWithoutGaiaCookies",
    enabled_by_default: false,
};

pub const STABLE_DEVICE_ID: Feature = Feature {
    name: "StableDeviceId",
    enabled_by_default: false,
};

pub const STRIP_DICE_RESPONSE_HEADER_FOR_EXTENSIONS: Feature = Feature {
    name: "StripDiceResponseHeaderForExtensions",
    enabled_by_default: true,
};

pub const SUPPORT_ERRORS_IN_PROFILE_PICKER: Feature = Feature {
    name: "SupportErrorsInProfilePicker",
    enabled_by_default: true,
};

pub const SUPPORT_SIGNIN_INTERCEPTION_IN_POPUPS: Feature = Feature {
    name: "SupportSigninInterceptionInPopups",
    enabled_by_default: true,
};

pub const SYNC_ENABLE_BOOKMARKS_IN_TRANSPORT_MODE: Feature = Feature {
    name: "SyncEnableBookmarksInTransportMode",
    enabled_by_default: true,
};

pub const UNDO_CHROME_OS_USE_CONSENT_LEVEL_SIGNIN: Feature = Feature {
    name: "UndoChromeOsUseConsentLevelSignin",
    enabled_by_default: false,
};

/// `IsMagiChromePasskeyAutofillEnabled()`.
pub fn is_magi_chrome_passkey_autofill_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAGI_CHROME_PASSKEY_SIGN_IN)
        && MAGI_CHROME_PASSKEY_SIGN_IN_FLOW_TYPE.get_string(features) == "autofill"
}

/// `IsManageProfileDialogEnabled()`.
pub fn is_manage_profile_dialog_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&REPLACE_MANAGE_PROFILE_WITH_DIALOG)
}

/// `IsSigninWindows10DepreciationState()`. The Windows version check is only
/// in the Windows build, so on Linux and ChromeOS this is false unless the
/// testing feature is on.
pub fn is_signin_windows10_depreciation_state(features: &FeatureList) -> bool {
    if features.is_enabled(&SIGNIN_WINDOWS10_DEPRECIATION_STATE_BYPASS_FOR_TESTING) {
        return false;
    }
    if features.is_enabled(&SIGNIN_WINDOWS10_DEPRECIATION_STATE_FOR_TESTING) {
        return true;
    }
    false
}

/// `IsPreFirstRunDesktopRefreshEnabled()`.
pub fn is_pre_first_run_desktop_refresh_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FIRST_RUN_DESKTOP_REFRESH)
        && features.is_enabled(&FIRST_RUN_DESKTOP_CHOICE_SCREEN_REFRESH)
        && features.is_enabled(&FIRST_RUN_DESKTOP_REVAMP)
        && features.is_enabled(&PRE_FIRST_RUN_DESKTOP_REFRESH)
}

/// `IsFirstRunDesktopRefreshEnabled(is_in_search_engine_choice_region)`.
pub fn is_first_run_desktop_refresh_enabled(
    is_in_search_engine_choice_region: bool,
    features: &FeatureList,
) -> bool {
    if is_in_search_engine_choice_region
        && !features.is_enabled(&FIRST_RUN_DESKTOP_CHOICE_SCREEN_REFRESH)
    {
        return false;
    }
    features.is_enabled(&FIRST_RUN_DESKTOP_REFRESH)
}

/// `IsFirstRunDesktopRevampEnabled(is_in_search_engine_choice_region)`.
pub fn is_first_run_desktop_revamp_enabled(
    is_in_search_engine_choice_region: bool,
    features: &FeatureList,
) -> bool {
    is_first_run_desktop_refresh_enabled(is_in_search_engine_choice_region, features)
        && features.is_enabled(&FIRST_RUN_DESKTOP_REVAMP)
}

/// `IsEnterpriseSigninDialogsRefreshEnabled(is_in_search_engine_choice_region)`.
pub fn is_enterprise_signin_dialogs_refresh_enabled(
    is_in_search_engine_choice_region: bool,
    features: &FeatureList,
) -> bool {
    is_first_run_desktop_refresh_enabled(is_in_search_engine_choice_region, features)
        && features.is_enabled(&ENTERPRISE_SIGNIN_DIALOGS_REFRESH)
}

/// `IsCrossDeviceSigninFromDesktopEnabled()`. Linux and ChromeOS build the
/// feature, so this is the feature state.
pub fn is_cross_device_signin_from_desktop_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CROSS_DEVICE_SIGNIN_FROM_DESKTOP)
}

/// `IsBoundSessionCredentialsEnabled(profile_prefs)`. The profile pref wins when
/// it is set, otherwise the feature decides.
pub fn is_bound_session_credentials_enabled(
    profile_prefs: &PrefService,
    features: &FeatureList,
) -> bool {
    if profile_prefs.has_pref_path(BOUND_SESSION_CREDENTIALS_ENABLED) {
        return profile_prefs.get_boolean(BOUND_SESSION_CREDENTIALS_ENABLED);
    }
    features.is_enabled(&ENABLE_BOUND_SESSION_CREDENTIALS)
}

/// `IsChromeRefreshTokenBindingEnabled(profile_prefs)`. As in C++, it reads the
/// bound session credentials pref, not a refresh token binding pref.
pub fn is_chrome_refresh_token_binding_enabled(
    profile_prefs: &PrefService,
    features: &FeatureList,
) -> bool {
    if profile_prefs.has_pref_path(BOUND_SESSION_CREDENTIALS_ENABLED) {
        return profile_prefs.get_boolean(BOUND_SESSION_CREDENTIALS_ENABLED);
    }
    features.is_enabled(&ENABLE_CHROME_REFRESH_TOKEN_BINDING)
}

/// `IsAccountPreviewSwitchingAccountNewProfileArm()`.
pub fn is_account_preview_switching_account_new_profile_arm(features: &FeatureList) -> bool {
    match ACCOUNT_PREVIEW_SWITCHING_ACCOUNT_DESKTOP_ARM.get(features) {
        AccountPreviewSwitchingAccountDesktopArm::InProfileSwitch => false,
        AccountPreviewSwitchingAccountDesktopArm::NewProfile => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!("clear-token-service", CLEAR_TOKEN_SERVICE);
        assert_eq!(
            "force-fre-feature-showcase-steps",
            FORCE_FRE_FEATURE_SHOWCASE_STEPS
        );
    }

    #[test]
    fn feature_names_drop_the_k() {
        assert_eq!("FirstRunDesktopRefresh", FIRST_RUN_DESKTOP_REFRESH.name);
        assert_eq!(
            "CrossDeviceSigninFromDesktop",
            CROSS_DEVICE_SIGNIN_FROM_DESKTOP.name
        );
        assert_eq!(
            "AccountPreviewData429RateLimitDuration",
            ACCOUNT_PREVIEW_DATA429_RATE_LIMIT_DURATION.name
        );
    }

    #[test]
    fn first_run_desktop_refresh_is_off_by_default_on_linux() {
        let features = FeatureList::default();
        assert!(!is_first_run_desktop_refresh_enabled(false, &features));
        assert!(!is_first_run_desktop_revamp_enabled(false, &features));
        assert!(!is_pre_first_run_desktop_refresh_enabled(&features));
    }

    #[test]
    fn first_run_desktop_refresh_needs_the_choice_screen_in_the_region() {
        let mut features = FeatureList::default();
        features.set_enabled(&FIRST_RUN_DESKTOP_REFRESH, true);
        assert!(is_first_run_desktop_refresh_enabled(false, &features));
        assert!(!is_first_run_desktop_refresh_enabled(true, &features));
        features.set_enabled(&FIRST_RUN_DESKTOP_CHOICE_SCREEN_REFRESH, true);
        assert!(is_first_run_desktop_refresh_enabled(true, &features));
    }

    #[test]
    fn revamp_and_dialogs_refresh_follow_the_refresh() {
        let mut features = FeatureList::default();
        features.set_enabled(&FIRST_RUN_DESKTOP_REFRESH, true);
        features.set_enabled(&FIRST_RUN_DESKTOP_REVAMP, true);
        assert!(is_first_run_desktop_revamp_enabled(false, &features));
        assert!(!is_enterprise_signin_dialogs_refresh_enabled(
            false, &features
        ));
        features.set_enabled(&ENTERPRISE_SIGNIN_DIALOGS_REFRESH, true);
        assert!(is_enterprise_signin_dialogs_refresh_enabled(
            false, &features
        ));
    }

    #[test]
    fn pre_first_run_needs_all_four_features() {
        let mut features = FeatureList::default();
        features.set_enabled(&FIRST_RUN_DESKTOP_REFRESH, true);
        features.set_enabled(&FIRST_RUN_DESKTOP_CHOICE_SCREEN_REFRESH, true);
        features.set_enabled(&FIRST_RUN_DESKTOP_REVAMP, true);
        assert!(!is_pre_first_run_desktop_refresh_enabled(&features));
        features.set_enabled(&PRE_FIRST_RUN_DESKTOP_REFRESH, true);
        assert!(is_pre_first_run_desktop_refresh_enabled(&features));
    }

    #[test]
    fn windows10_depreciation_state_on_linux() {
        let mut features = FeatureList::default();
        assert!(!is_signin_windows10_depreciation_state(&features));
        features.set_enabled(&SIGNIN_WINDOWS10_DEPRECIATION_STATE_FOR_TESTING, true);
        assert!(is_signin_windows10_depreciation_state(&features));
        features.set_enabled(
            &SIGNIN_WINDOWS10_DEPRECIATION_STATE_BYPASS_FOR_TESTING,
            true,
        );
        assert!(!is_signin_windows10_depreciation_state(&features));
    }

    #[test]
    fn cross_device_signin_from_desktop_is_on_by_default() {
        let mut features = FeatureList::default();
        assert!(is_cross_device_signin_from_desktop_enabled(&features));
        features.set_enabled(&CROSS_DEVICE_SIGNIN_FROM_DESKTOP, false);
        assert!(!is_cross_device_signin_from_desktop_enabled(&features));
    }

    #[test]
    fn string_and_bool_params_have_their_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            "https://www.google.com/chrome/go-mobile?entry_point_id=1&email=$1",
            CROSS_DEVICE_SIGNIN_FROM_DESKTOP_URL.get_string(&features)
        );
        assert!(CROSS_DEVICE_SIGNIN_FROM_DESKTOP_NEW_BADGE.get(&features));
        assert_eq!(
            TimeDelta::from_hours(24),
            ACCOUNT_PREVIEW_DATA429_RATE_LIMIT_DURATION.get(&features)
        );
        assert_eq!(9, PASSWORDS_Q1_THRESHOLD.get(&features));
    }

    #[test]
    fn magi_passkey_autofill_needs_the_feature_and_the_flow() {
        let mut features = FeatureList::default();
        assert!(!is_magi_chrome_passkey_autofill_enabled(&features));
        features.set_param(&MAGI_CHROME_PASSKEY_SIGN_IN, "flow_type", "autofill");
        assert!(!is_magi_chrome_passkey_autofill_enabled(&features));
        features.set_enabled(&MAGI_CHROME_PASSKEY_SIGN_IN, true);
        assert!(is_magi_chrome_passkey_autofill_enabled(&features));
    }

    #[test]
    fn switching_account_arm_reads_the_enum_param() {
        let mut features = FeatureList::default();
        assert!(!is_account_preview_switching_account_new_profile_arm(
            &features
        ));
        features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT, true);
        features.set_param(
            &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
            "AccountPreviewSwitchingAccountDesktopArm",
            "new_profile",
        );
        assert!(is_account_preview_switching_account_new_profile_arm(
            &features
        ));
        features.set_param(
            &ENABLE_ACCOUNT_PREVIEW_SWITCHING_ACCOUNT,
            "AccountPreviewSwitchingAccountDesktopArm",
            "unknown",
        );
        assert!(!is_account_preview_switching_account_new_profile_arm(
            &features
        ));
    }

    #[test]
    fn refresh_token_binding_upgrade_type_option() {
        let mut features = FeatureList::default();
        assert_eq!(
            RefreshTokenBindingUpgradeType::LiveLaunch,
            REFRESH_TOKEN_BINDING_UPGRADE_TYPE.get(&features)
        );
        features.set_enabled(&ENABLE_CHROME_REFRESH_TOKEN_BINDING_UPGRADE, true);
        features.set_param(
            &ENABLE_CHROME_REFRESH_TOKEN_BINDING_UPGRADE,
            "upgrade-type",
            "dark-launch",
        );
        assert_eq!(
            RefreshTokenBindingUpgradeType::DarkLaunch,
            REFRESH_TOKEN_BINDING_UPGRADE_TYPE.get(&features)
        );
    }
}
