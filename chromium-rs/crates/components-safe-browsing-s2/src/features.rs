// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/features.{h,cc}`, for Linux and
//! ChromeOS. Each `BASE_FEATURE` is a [`Feature`] with the name and default state
//! of the C++ code. Each `FeatureParam` is a [`FeatureParam`] whose default is the
//! C++ default. Feature state is read from the [`FeatureList`] that the caller
//! passes, since C++ reads a global.
//!
//! Features that exist only on iOS or Android are not declared here. See the
//! crate documentation.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use chromium_base::value::{List, Value};

/// `kAdSamplerTriggerFeature`.
pub static AD_SAMPLER_TRIGGER_FEATURE: Feature = Feature {
    name: "SafeBrowsingAdSamplerTrigger",
    enabled_by_default: false,
};

/// `kAddWarningShownTSToClientSafeBrowsingReport`.
pub static ADD_WARNING_SHOWN_TS_TO_CLIENT_SAFE_BROWSING_REPORT: Feature = Feature {
    name: "AddWarningShownTSToClientSafeBrowsingReport",
    enabled_by_default: true,
};

/// `kAntivirusTelemetryForDownloads`.
pub static ANTIVIRUS_TELEMETRY_FOR_DOWNLOADS: Feature = Feature {
    name: "AntivirusTelemetryForDownloads",
    enabled_by_default: false,
};

/// `kAutoRevokeSuspiciousNotification`.
pub static AUTO_REVOKE_SUSPICIOUS_NOTIFICATION: Feature = Feature {
    name: "AutoRevokeSuspiciousNotification",
    enabled_by_default: true,
};

/// `kAutoRevokeSuspiciousNotificationLookBackPeriod`.
pub static AUTO_REVOKE_SUSPICIOUS_NOTIFICATION_LOOK_BACK_PERIOD: FeatureParam<i32> = FeatureParam {
    feature: &AUTO_REVOKE_SUSPICIOUS_NOTIFICATION,
    name: "LookBackPeriod",
    default: 7,
};

/// `kAutoRevokeSuspiciousNotificationEngagementScoreCutOff`.
pub static AUTO_REVOKE_SUSPICIOUS_NOTIFICATION_ENGAGEMENT_SCORE_CUT_OFF: FeatureParam<f64> =
    FeatureParam {
        feature: &AUTO_REVOKE_SUSPICIOUS_NOTIFICATION,
        name: "MaxEngagementScore",
        default: 50.0,
    };

/// `kAutoRevokeSuspiciousNotificationMinNotificationCount`.
pub static AUTO_REVOKE_SUSPICIOUS_NOTIFICATION_MIN_NOTIFICATION_COUNT: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTO_REVOKE_SUSPICIOUS_NOTIFICATION,
        name: "MinNotificationCount",
        default: 9,
    };

/// `kBundledSecuritySettings`.
pub static BUNDLED_SECURITY_SETTINGS: Feature = Feature {
    name: "BundledSecuritySettings",
    enabled_by_default: false,
};

/// `kBundledSecuritySettingsAskBeforeHttp`.
pub static BUNDLED_SECURITY_SETTINGS_ASK_BEFORE_HTTP: Feature = Feature {
    name: "BundledSecuritySettingsAskBeforeHttp",
    enabled_by_default: false,
};

/// `kClientSideDetectionBypassTiers`.
pub static CLIENT_SIDE_DETECTION_BYPASS_TIERS: Feature = Feature {
    name: "ClientSideDetectionBypassTiers",
    enabled_by_default: false,
};

/// `kClientSideDetectionBypassTiersList`.
pub static CLIENT_SIDE_DETECTION_BYPASS_TIERS_LIST: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_BYPASS_TIERS,
    name: "ClientSideDetectionBypassTiersList",
    default: "",
};

/// `kClientSideDetectionClipboardCopyApi`.
pub static CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API: Feature = Feature {
    name: "ClientSideDetectionClipboardCopyApi",
    enabled_by_default: true,
};

/// `kCsdClipboardCopyApiHCAcceptanceRate`.
pub static CSD_CLIPBOARD_COPY_API_HC_ACCEPTANCE_RATE: FeatureParam<f64> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "HCAcceptanceRate",
    default: 1.0,
};

/// `kCsdClipboardCopyApiSampleRate`.
pub static CSD_CLIPBOARD_COPY_API_SAMPLE_RATE: FeatureParam<f64> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "SampleRate",
    default: 1.0,
};

/// `kCsdClipboardCopyApiMaxLength`.
pub static CSD_CLIPBOARD_COPY_API_MAX_LENGTH: FeatureParam<usize> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "MaxLength",
    default: 1000,
};

/// `kCsdClipboardCopyApiMinLength`.
pub static CSD_CLIPBOARD_COPY_API_MIN_LENGTH: FeatureParam<usize> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "MinLength",
    default: 10,
};

/// `kCSDClipboardCopyApiProcessPayload`.
pub static CSD_CLIPBOARD_COPY_API_PROCESS_PAYLOAD: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "ProcessPayload",
    default: true,
};

/// `kCSDClipboardCopyApiIncludeFullPayload`.
pub static CSD_CLIPBOARD_COPY_API_INCLUDE_FULL_PAYLOAD: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "IncludeFullPayload",
    default: true,
};

/// `kCsdClipboardCopyApiLoaders`.
pub static CSD_CLIPBOARD_COPY_API_LOADERS: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "Loaders",
    default: "curl,wget,invoke-webrequest,iwr,invoke-restmethod,irm,certutil,bitsadmin,echo,cat,finger,gc,nslookup",
};

/// `kCsdClipboardCopyApiRunners`.
pub static CSD_CLIPBOARD_COPY_API_RUNNERS: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "Runners",
    default: "powershell,cmd,invoke-expression,iex,bash,python,python3,perl,php,conhost,ssh,sftp,wt,zsh,%comspec%,[scriptblock],pwsh,rundll32",
};

/// `kCsdClipboardCopyApiRemoteRunners`.
pub static CSD_CLIPBOARD_COPY_API_REMOTE_RUNNERS: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "RemoteRunners",
    default: "mshta,[scriptblock]",
};

/// `kCsdClipboardCopyApiDecoders`.
pub static CSD_CLIPBOARD_COPY_API_DECODERS: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "Decoders",
    default: "base64,base32,[convert],tr,-encodedcommand,-enc,-ec",
};

/// `kCSDClipboardCopyApiSuspiciousTokenFilter`.
pub static CSD_CLIPBOARD_COPY_API_SUSPICIOUS_TOKEN_FILTER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
    name: "SuspiciousTokenFilter",
    default: true,
};

/// `kClientSideDetectionClipboardObfuscationSignals`.
pub static CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS: Feature = Feature {
    name: "ClientSideDetectionClipboardObfuscationSignals",
    enabled_by_default: false,
};

/// `kCsdClipboardCopyApiAdditionalDelimiters`.
pub static CSD_CLIPBOARD_COPY_API_ADDITIONAL_DELIMITERS: FeatureParam<&'static str> =
    FeatureParam {
        feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS,
        name: "AdditionalDelimiters",
        default: "='&",
    };

/// `kCsdClipboardCopyApiLocators`.
pub static CSD_CLIPBOARD_COPY_API_LOCATORS: FeatureParam<&'static str> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS,
    name: "Locators",
    default: "where,which",
};

/// `kCsdClipboardCopyApiSubstringExpansionThreshold`.
pub static CSD_CLIPBOARD_COPY_API_SUBSTRING_EXPANSION_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS,
    name: "SubstringExpansionThreshold",
    default: 3,
};

/// `kCsdClipboardCopyApiVariableExpansionThreshold`.
pub static CSD_CLIPBOARD_COPY_API_VARIABLE_EXPANSION_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS,
    name: "VariableExpansionThreshold",
    default: 3,
};

/// `kClientSideDetectionCopyFromSurface`.
pub static CLIENT_SIDE_DETECTION_COPY_FROM_SURFACE: Feature = Feature {
    name: "ClientSideDetectionCopyFromSurface",
    enabled_by_default: false,
};

/// `kCsdCopyFromSurfaceTimeout`.
pub static CSD_COPY_FROM_SURFACE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_COPY_FROM_SURFACE,
    name: "CsdCopyFromSurfaceTimeout",
    default: TimeDelta::from_secs(1),
};

/// `kClientSideDetectionCreditCardForm`.
pub static CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM: Feature = Feature {
    name: "ClientSideDetectionCreditCardForm",
    enabled_by_default: false,
};

/// `kCsdCreditCardFormHCAcceptanceRate`.
pub static CSD_CREDIT_CARD_FORM_HC_ACCEPTANCE_RATE: FeatureParam<f64> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "HCAcceptanceRate",
    default: 1.0,
};

/// `kCsdCreditCardFormSampleRate`.
pub static CSD_CREDIT_CARD_FORM_SAMPLE_RATE: FeatureParam<f64> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "SampleRate",
    default: 0.0,
};

/// `kCsdCreditCardFormMaxUserVisit`.
pub static CSD_CREDIT_CARD_FORM_MAX_USER_VISIT: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "MaxUserVisit",
    default: 1,
};

/// `kCsdCreditCardFormUserVisitLookback`.
pub static CSD_CREDIT_CARD_FORM_USER_VISIT_LOOKBACK: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "UserVisitLookback",
    default: 10,
};

/// `kCsdCreditCardFormEnableNewSiteFilter`.
pub static CSD_CREDIT_CARD_FORM_ENABLE_NEW_SITE_FILTER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "EnableNewSiteFilter",
    default: false,
};

/// `kCsdCreditCardFormEnableHeuristicFilter`.
pub static CSD_CREDIT_CARD_FORM_ENABLE_HEURISTIC_FILTER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "EnableHeuristicFilter",
    default: false,
};

/// `kCsdCreditCardFormEnableReferringAppFilter`.
pub static CSD_CREDIT_CARD_FORM_ENABLE_REFERRING_APP_FILTER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "EnableReferringAppFilter",
    default: false,
};

/// `kCsdCreditCardFormEnableInteractionTrigger`.
pub static CSD_CREDIT_CARD_FORM_ENABLE_INTERACTION_TRIGGER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "EnableInteractionTrigger",
    default: false,
};

/// `kCsdCreditCardFormEnableDetectionTrigger`.
pub static CSD_CREDIT_CARD_FORM_ENABLE_DETECTION_TRIGGER: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_CREDIT_CARD_FORM,
    name: "EnableDetectionTrigger",
    default: false,
};

/// `kClientSideDetectionEnabledIos`.
pub static CLIENT_SIDE_DETECTION_ENABLED_IOS: Feature = Feature {
    name: "ClientSideDetectionEnabledIos",
    enabled_by_default: false,
};

/// `kCsdEnforceIos`.
pub static CSD_ENFORCE_IOS: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_ENABLED_IOS,
    name: "CsdEnforceIos",
    default: false,
};

/// `kClientSideDetectionForcedLlamaRedirectChainKillswitch`.
pub static CLIENT_SIDE_DETECTION_FORCED_LLAMA_REDIRECT_CHAIN_KILLSWITCH: Feature = Feature {
    name: "ClientSideDetectionForcedLlamaRedirectChainKillswitch",
    enabled_by_default: false,
};

/// `kClientSideDetectionIframeInnerText`.
pub static CLIENT_SIDE_DETECTION_IFRAME_INNER_TEXT: Feature = Feature {
    name: "ClientSideDetectionIframeInnerText",
    enabled_by_default: false,
};

/// `kClientSideDetectionMaxIframesToExtract`.
pub static CLIENT_SIDE_DETECTION_MAX_IFRAMES_TO_EXTRACT: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_IFRAME_INNER_TEXT,
    name: "MaxIframesToExtract",
    default: 10,
};

/// `kClientSideDetectionIframeInnerTextTimeout`.
pub static CLIENT_SIDE_DETECTION_IFRAME_INNER_TEXT_TIMEOUT: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &CLIENT_SIDE_DETECTION_IFRAME_INNER_TEXT,
        name: "Timeout",
        default: TimeDelta::from_millis(100),
    };

/// `kClientSideDetectionImageEmbeddingMatch`.
pub static CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH: Feature = Feature {
    name: "ClientSideDetectionImageEmbeddingMatch",
    enabled_by_default: false,
};

/// `kCsdImageEmbeddingMatchWithIntelligentScan`.
pub static CSD_IMAGE_EMBEDDING_MATCH_WITH_INTELLIGENT_SCAN: FeatureParam<bool> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH,
    name: "CsdImageEmbeddingMatchWithIntelligentScan",
    default: true,
};

/// `kClientSideDetectionIncludeTitleInInnerText`.
pub static CLIENT_SIDE_DETECTION_INCLUDE_TITLE_IN_INNER_TEXT: Feature = Feature {
    name: "ClientSideDetectionIncludeTitleInInnerText",
    enabled_by_default: false,
};

/// `kClientSideDetectionKeyboardLockUniformPageDelay`.
pub static CLIENT_SIDE_DETECTION_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY: Feature = Feature {
    name: "ClientSideDetectionKeyboardLockUniformPageDelay",
    enabled_by_default: false,
};

/// `kCsdKeyboardLockUniformPageDelayDurationMs`.
pub static CSD_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY_DURATION_MS: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY,
    name: "DelayDurationMs",
    default: 500,
};

/// `kCsdKeyboardLockUniformPageMaxRetries`.
pub static CSD_KEYBOARD_LOCK_UNIFORM_PAGE_MAX_RETRIES: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY,
    name: "MaxRetries",
    default: 3,
};

/// `kCsdKeyboardLockUniformPageMaxColorRange`.
pub static CSD_KEYBOARD_LOCK_UNIFORM_PAGE_MAX_COLOR_RANGE: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY,
    name: "MaxColorRange",
    default: 10,
};

/// `kClientSideDetectionKillswitch`.
pub static CLIENT_SIDE_DETECTION_KILLSWITCH: Feature = Feature {
    name: "ClientSideDetectionKillswitch",
    enabled_by_default: false,
};

/// `kClientSideDetectionLocalResourceCheckFix`.
pub static CLIENT_SIDE_DETECTION_LOCAL_RESOURCE_CHECK_FIX: Feature = Feature {
    name: "ClientSideDetectionLocalResourceCheckFix",
    enabled_by_default: true,
};

/// `kClientSideDetectionNewObservers`.
pub static CLIENT_SIDE_DETECTION_NEW_OBSERVERS: Feature = Feature {
    name: "ClientSideDetectionNewObservers",
    enabled_by_default: true,
};

/// `kCsdClassificationDelay`.
pub static CSD_CLASSIFICATION_DELAY: FeatureParam<f64> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_NEW_OBSERVERS,
    name: "ClassificationDelay",
    default: 0.0,
};

/// `kClientSideDetectionOnlyESBClassification`.
pub static CLIENT_SIDE_DETECTION_ONLY_ESB_CLASSIFICATION: Feature = Feature {
    name: "ClientSideDetectionOnlyESBClassification",
    enabled_by_default: false,
};

/// `kClientSideDetectionRedirectChainKillswitch`.
pub static CLIENT_SIDE_DETECTION_REDIRECT_CHAIN_KILLSWITCH: Feature = Feature {
    name: "ClientSideDetectionRedirectChainKillswitch",
    enabled_by_default: false,
};

/// `kClientSideDetectionRetryLimit`.
pub static CLIENT_SIDE_DETECTION_RETRY_LIMIT: Feature = Feature {
    name: "ClientSideDetectionRetryLimit",
    enabled_by_default: true,
};

/// `kClientSideDetectionRetryLimitTime`.
pub static CLIENT_SIDE_DETECTION_RETRY_LIMIT_TIME: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_RETRY_LIMIT,
    name: "RetryTimeMax",
    default: 15,
};

/// `kClientSideDetectionScamDetectionRequestWithUrl`.
pub static CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL: Feature = Feature {
    name: "ClientSideDetectionScamDetectionRequestWithUrl",
    enabled_by_default: true,
};

/// `kClientSideDetectionScamScore`.
pub static CLIENT_SIDE_DETECTION_SCAM_SCORE: Feature = Feature {
    name: "ClientSideDetectionScamScore",
    enabled_by_default: true,
};

/// `kClientSideDetectionSecondForceRequestWithDelay`.
pub static CLIENT_SIDE_DETECTION_SECOND_FORCE_REQUEST_WITH_DELAY: Feature = Feature {
    name: "ClientSideDetectionSecondForceRequestWithDelay",
    enabled_by_default: false,
};

/// `kCsdForceRequestDelayMs`.
pub static CSD_FORCE_REQUEST_DELAY_MS: FeatureParam<i32> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_SECOND_FORCE_REQUEST_WITH_DELAY,
    name: "RequestDelayMs",
    default: 2000,
};

/// `kCsdForceRequestSkipSecondPingIfInnerTextUnchanged`.
pub static CSD_FORCE_REQUEST_SKIP_SECOND_PING_IF_INNER_TEXT_UNCHANGED: FeatureParam<bool> =
    FeatureParam {
        feature: &CLIENT_SIDE_DETECTION_SECOND_FORCE_REQUEST_WITH_DELAY,
        name: "SkipIfInnerTextUnchanged",
        default: true,
    };

/// `kClientSideDetectionServerModelMultimodal`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL: Feature = Feature {
    name: "ClientSideDetectionServerModelMultimodal",
    enabled_by_default: false,
};

/// `kClientSideDetectionServerModelMultimodalExcludeLowEndDevices`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL_EXCLUDE_LOW_END_DEVICES: FeatureParam<
    bool,
> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL,
    name: "ExcludeLowEndDevices",
    default: true,
};

/// `kClientSideDetectionServerModelMultimodalMaxScreenshotBytes`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL_MAX_SCREENSHOT_BYTES: FeatureParam<i32> =
    FeatureParam {
        feature: &CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL,
        name: "MaxScreenshotBytes",
        default: 2097152,
    };

/// `kClientSideDetectionServerModelMultimodalCopyFromSurfaceTimeout`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL_COPY_FROM_SURFACE_TIMEOUT: FeatureParam<
    TimeDelta,
> = FeatureParam {
    feature: &CLIENT_SIDE_DETECTION_SERVER_MODEL_MULTIMODAL,
    name: "CopyFromSurfaceTimeout",
    default: TimeDelta::from_secs(1),
};

/// `kClientSideDetectionServerModelRolloutDesktop`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_ROLLOUT_DESKTOP: Feature = Feature {
    name: "ClientSideDetectionServerModelRolloutDesktop",
    enabled_by_default: false,
};

/// `kClientSideDetectionServerModelRolloutVersionDesktop`.
pub static CLIENT_SIDE_DETECTION_SERVER_MODEL_ROLLOUT_VERSION_DESKTOP: FeatureParam<i32> =
    FeatureParam {
        feature: &CLIENT_SIDE_DETECTION_SERVER_MODEL_ROLLOUT_DESKTOP,
        name: "ModelVersion",
        default: 1000,
    };

/// `kClientSideDetectionSkipErrorPage`.
pub static CLIENT_SIDE_DETECTION_SKIP_ERROR_PAGE: Feature = Feature {
    name: "ClientSideDetectionSkipErrorPage",
    enabled_by_default: true,
};

/// `kClientSideDetectionTierSystem`.
pub static CLIENT_SIDE_DETECTION_TIER_SYSTEM: Feature = Feature {
    name: "ClientSideDetectionTierSystem",
    enabled_by_default: true,
};

/// `kClientSideDetectionTrickToBill`.
pub static CLIENT_SIDE_DETECTION_TRICK_TO_BILL: Feature = Feature {
    name: "ClientSideDetectionTrickToBill",
    enabled_by_default: true,
};

/// `kConditionalImageResize`.
pub static CONDITIONAL_IMAGE_RESIZE: Feature = Feature {
    name: "ConditionalImageResize",
    enabled_by_default: false,
};

/// `kCreateNotificationsAcceptedClientSafeBrowsingReports`.
pub static CREATE_NOTIFICATIONS_ACCEPTED_CLIENT_SAFE_BROWSING_REPORTS: Feature = Feature {
    name: "CreateNotificationsAcceptedClientSafeBrowsingReports",
    enabled_by_default: true,
};

/// `kCreateWarningShownClientSafeBrowsingReports`.
pub static CREATE_WARNING_SHOWN_CLIENT_SAFE_BROWSING_REPORTS: Feature = Feature {
    name: "CreateWarningShownClientSafeBrowsingReports",
    enabled_by_default: true,
};

/// `kDlpRegionalizedEndpoints`.
pub static DLP_REGIONALIZED_ENDPOINTS: Feature = Feature {
    name: "DlpRegionalizedEndpoints",
    enabled_by_default: true,
};

/// `kDownloadWarningSurvey`.
pub static DOWNLOAD_WARNING_SURVEY: Feature = Feature {
    name: "DownloadWarningSurvey",
    enabled_by_default: false,
};

/// `kDownloadWarningSurveyType`.
pub static DOWNLOAD_WARNING_SURVEY_TYPE: FeatureParam<i32> = FeatureParam {
    feature: &DOWNLOAD_WARNING_SURVEY,
    name: "survey_type",
    default: -1,
};

/// `kDownloadWarningSurveyIgnoreDelaySeconds`.
pub static DOWNLOAD_WARNING_SURVEY_IGNORE_DELAY_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &DOWNLOAD_WARNING_SURVEY,
    name: "ignore_delay_seconds",
    default: 300,
};

/// `kEnableBlockV8OptimizerOnUnfamiliarSitesForEsbClients`.
pub static ENABLE_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_FOR_ESB_CLIENTS: Feature = Feature {
    name: "EnableBlockV8OptimizerOnUnfamiliarSitesForEsbClients",
    enabled_by_default: false,
};

/// `kEsbDryRun`.
pub static ESB_DRY_RUN: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_FOR_ESB_CLIENTS,
    name: "EsbDryRun",
    default: false,
};

/// `kEsbMinSiteEngagementScore`.
pub static ESB_MIN_SITE_ENGAGEMENT_SCORE: FeatureParam<i32> = FeatureParam {
    feature: &ENABLE_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_FOR_ESB_CLIENTS,
    name: "EsbMinSiteEngagementScore",
    default: 10,
};

/// `kEsbMinAgeOfInitialVisit`.
pub static ESB_MIN_AGE_OF_INITIAL_VISIT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_FOR_ESB_CLIENTS,
    name: "EsbMinAgeOfInitialVisit",
    default: TimeDelta::from_hours(24),
};

/// `kEnhancedFieldsForSecOps`.
pub static ENHANCED_FIELDS_FOR_SEC_OPS: Feature = Feature {
    name: "EnhancedFieldsForSecOps",
    enabled_by_default: true,
};

/// `kEnhancedSafeBrowsingPromo`.
pub static ENHANCED_SAFE_BROWSING_PROMO: Feature = Feature {
    name: "EnhancedSafeBrowsingPromo",
    enabled_by_default: false,
};

/// `kEnterpriseFileSystemAccessDeepScan`.
pub static ENTERPRISE_FILE_SYSTEM_ACCESS_DEEP_SCAN: Feature = Feature {
    name: "EnterpriseFileSystemAccessDeepScan",
    enabled_by_default: true,
};

/// `kEnterprisePasswordReuseUiRefresh`.
pub static ENTERPRISE_PASSWORD_REUSE_UI_REFRESH: Feature = Feature {
    name: "EnterprisePasswordReuseUiRefresh",
    enabled_by_default: true,
};

/// `kEnterpriseRealTimeUrlCheckNewUrl`.
pub static ENTERPRISE_REAL_TIME_URL_CHECK_NEW_URL: Feature = Feature {
    name: "EnterpriseRealTimeUrlCheckNewUrl",
    enabled_by_default: true,
};

/// `kEnterpriseRealTimeUrlCheckUrlSkiplist`.
pub static ENTERPRISE_REAL_TIME_URL_CHECK_URL_SKIPLIST: Feature = Feature {
    name: "EnterpriseRealTimeUrlCheckUrlSkiplist",
    enabled_by_default: true,
};

/// `kEsbAsASyncedSetting`.
pub static ESB_AS_A_SYNCED_SETTING: Feature = Feature {
    name: "EsbAsASyncedSetting",
    enabled_by_default: true,
};

/// `kExtendedReportingRemovePrefDependency`.
pub static EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY: Feature = Feature {
    name: "ExtendedReportingRemovePrefDependency",
    enabled_by_default: true,
};

/// `kExtensionBlocklistSkipNetworkQuery`.
pub static EXTENSION_BLOCKLIST_SKIP_NETWORK_QUERY: Feature = Feature {
    name: "ExtensionBlocklistSkipNetworkQuery",
    enabled_by_default: true,
};

/// `kExtensionTelemetryConfiguration`.
pub static EXTENSION_TELEMETRY_CONFIGURATION: Feature = Feature {
    name: "SafeBrowsingExtensionTelemetryConfiguration",
    enabled_by_default: false,
};

/// `kExtensionTelemetryEnterpriseShortReportingInterval`.
pub static EXTENSION_TELEMETRY_ENTERPRISE_SHORT_REPORTING_INTERVAL: Feature = Feature {
    name: "ExtensionTelemetryEnterpriseShortReportingInterval",
    enabled_by_default: false,
};

/// `kExtensionTelemetrySearchHijackingSignal`.
pub static EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL: Feature = Feature {
    name: "SafeBrowsingExtensionTelemetrySearchHijackingSignal",
    enabled_by_default: true,
};

/// `kExtensionTelemetrySearchHijackingSignalHeuristicCheckIntervalSeconds`.
pub static EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL_HEURISTIC_CHECK_INTERVAL_SECONDS:
    FeatureParam<i32> = FeatureParam {
    feature: &EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL,
    name: "HeuristicCheckIntervalSeconds",
    default: 28800,
};

/// `kExtensionTelemetrySearchHijackingSignalHeuristicThreshold`.
pub static EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL_HEURISTIC_THRESHOLD: FeatureParam<i32> =
    FeatureParam {
        feature: &EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL,
        name: "HeuristicThreshold",
        default: 2,
    };

/// `kGeminiAntiscamProtectionForMetricsCollection`.
pub static GEMINI_ANTISCAM_PROTECTION_FOR_METRICS_COLLECTION: Feature = Feature {
    name: "GeminiAntiscamProtectionForMetricsCollection",
    enabled_by_default: false,
};

/// `kGeminiAntiscamProtectionMinScamScoreLogPageContent`.
pub static GEMINI_ANTISCAM_PROTECTION_MIN_SCAM_SCORE_LOG_PAGE_CONTENT: FeatureParam<f64> =
    FeatureParam {
        feature: &GEMINI_ANTISCAM_PROTECTION_FOR_METRICS_COLLECTION,
        name: "GeminiAntiscamProtectionMinScamScoreLogPageContent",
        default: 0.5,
    };

/// `kGlobalCacheListForGatingNotificationProtections`.
pub static GLOBAL_CACHE_LIST_FOR_GATING_NOTIFICATION_PROTECTIONS: Feature = Feature {
    name: "GlobalCacheListForGatingNotificationProtections",
    enabled_by_default: true,
};

/// `kGooglePlayProtectInApkTelemetry`.
pub static GOOGLE_PLAY_PROTECT_IN_APK_TELEMETRY: Feature = Feature {
    name: "SafeBrowsingGooglePlayProtectInApkTelemetry",
    enabled_by_default: true,
};

/// `kGooglePlayProtectReducesWarnings`.
pub static GOOGLE_PLAY_PROTECT_REDUCES_WARNINGS: Feature = Feature {
    name: "SafeBrowsingGooglePlayProtectReducesWarnings",
    enabled_by_default: false,
};

/// `kGoogleStandardDeviceBoundSessionCredentials`.
pub static GOOGLE_STANDARD_DEVICE_BOUND_SESSION_CREDENTIALS: Feature = Feature {
    name: "GoogleStandardDeviceBoundSessionCredentials",
    enabled_by_default: false,
};

/// `kHashPrefixRealTimeLookups`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS: Feature = Feature {
    name: "SafeBrowsingHashPrefixRealTimeLookups",
    enabled_by_default: true,
};

/// `kHashPrefixRealTimeLookupsRelayUrl`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_RELAY_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &HASH_PREFIX_REAL_TIME_LOOKUPS,
    name: "SafeBrowsingHashPrefixRealTimeLookupsRelayUrl",
    default: "https://ohttp-relay-safebrowsing-chrome.google.fastly-edge.com/",
};

/// `kHashPrefixRealTimeLookupsKeyFetchUrl`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &HASH_PREFIX_REAL_TIME_LOOKUPS,
    name: "SafeBrowsingHashPrefixRealTimeLookupsKeyFetchUrl",
    default: "https://www.gstatic.com/ohttp_gateway/hpke_public_keys/v1/sbc_prod",
};

/// `kHashPrefixRealTimeLookupsKeyFetchKeyTypeHeader`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_KEY_TYPE_HEADER: FeatureParam<&'static str> =
    FeatureParam {
        feature: &HASH_PREFIX_REAL_TIME_LOOKUPS,
        name: "SafeBrowsingHashPrefixRealTimeLookupsKeyFetchKeyTypeHeader",
        default: "X-OhttpPublickey-Fst",
    };

/// `kHashPrefixRealTimeLookupsKeyFetchCustomHeader`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_CUSTOM_HEADER: FeatureParam<&'static str> =
    FeatureParam {
        feature: &HASH_PREFIX_REAL_TIME_LOOKUPS,
        name: "SafeBrowsingHashPrefixRealTimeLookupsKeyFetchCustomHeader",
        default: "",
    };

/// `kHashPrefixRealTimeLookupsOhttpKeyServiceForEsb`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB: Feature = Feature {
    name: "HashPrefixRealTimeLookupsOhttpKeyServiceForEsb",
    enabled_by_default: true,
};

/// `kHashPrefixRealTimeLookupsOnIncognitoAndGuest`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST: Feature = Feature {
    name: "HashPrefixRealTimeLookupsOnIncognitoAndGuest",
    enabled_by_default: false,
};

/// `kHashPrefixRealTimeLookupsSamplePing`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING: Feature = Feature {
    name: "SafeBrowsingHashPrefixRealTimeLookupsSamplePing",
    enabled_by_default: true,
};

/// `kHashPrefixRealTimeLookupsSampleRate`.
pub static HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_RATE: FeatureParam<i32> = FeatureParam {
    feature: &HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
    name: "HashPrefixRealTimeLookupsSampleRate",
    default: 5,
};

/// `kLocalListsUseSBv5`.
pub static LOCAL_LISTS_USE_S_BV5: Feature = Feature {
    name: "SafeBrowsingLocalListsUseSBv5",
    enabled_by_default: false,
};

/// `kMigrateToBlockV8OptimizerOnUnfamiliarSites`.
pub static MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES: Feature = Feature {
    name: "MigrateToBlockV8OptimizerOnUnfamiliarSites",
    enabled_by_default: false,
};

/// `kMigrateToBlockV8OptimizerOnUnfamiliarSitesMinSiteEngagementScore`.
pub static MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_MIN_SITE_ENGAGEMENT_SCORE:
    FeatureParam<i32> = FeatureParam {
    feature: &MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES,
    name: "MigrateToBlockV8OptimizerOnUnfamiliarSitesMinSiteEngagementScore",
    default: 10,
};

/// `kMigrateToBlockV8OptimizerOnUnfamiliarSitesMinAgeOfInitialVisit`.
pub static MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_MIN_AGE_OF_INITIAL_VISIT:
    FeatureParam<TimeDelta> = FeatureParam {
    feature: &MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES,
    name: "MigrateToBlockV8OptimizerOnUnfamiliarSitesMinAgeOfInitialVisit",
    default: TimeDelta::from_hours(24),
};

/// `kMigrateToBlockV8OptimizerOnUnfamiliarSitesDryRun`.
pub static MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES_DRY_RUN: FeatureParam<bool> =
    FeatureParam {
        feature: &MIGRATE_TO_BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES,
        name: "MigrateToBlockV8OptimizerOnUnfamiliarSitesDryRun",
        default: false,
    };

/// `kNoticeQueueForEsb`.
pub static NOTICE_QUEUE_FOR_ESB: Feature = Feature {
    name: "NoticeQueueForEsb",
    enabled_by_default: true,
};

/// `kNotificationTelemetry`.
pub static NOTIFICATION_TELEMETRY: Feature = Feature {
    name: "NotificationTelemetry",
    enabled_by_default: true,
};

/// `kPrioritizeSafeBrowsingNavigationCallbacks`.
pub static PRIORITIZE_SAFE_BROWSING_NAVIGATION_CALLBACKS: Feature = Feature {
    name: "PrioritizeSafeBrowsingNavigationCallbacks",
    enabled_by_default: false,
};

/// `kProactivePasswordProtection`.
pub static PROACTIVE_PASSWORD_PROTECTION: Feature = Feature {
    name: "ProactivePasswordProtection",
    enabled_by_default: false,
};

/// `kCsdProactivePasswordProtectionSampleRate`.
pub static CSD_PROACTIVE_PASSWORD_PROTECTION_SAMPLE_RATE: FeatureParam<f64> = FeatureParam {
    feature: &PROACTIVE_PASSWORD_PROTECTION,
    name: "CsdProactivePasswordProtectionSampleRate",
    default: 0.0,
};

/// `kRedWarningSurvey`.
pub static RED_WARNING_SURVEY: Feature = Feature {
    name: "RedWarningSurvey",
    enabled_by_default: false,
};

/// `kRedWarningSurveyTriggerId`.
pub static RED_WARNING_SURVEY_TRIGGER_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &RED_WARNING_SURVEY,
    name: "RedWarningSurveyTriggerId",
    default: "",
};

/// `kRedWarningSurveyReportTypeFilter`.
pub static RED_WARNING_SURVEY_REPORT_TYPE_FILTER: FeatureParam<&'static str> = FeatureParam {
    feature: &RED_WARNING_SURVEY,
    name: "RedWarningSurveyReportTypeFilter",
    default: "URL_PHISHING,URL_MALWARE,URL_UNWANTED,URL_CLIENT_SIDE_PHISHING",
};

/// `kRedWarningSurveyDidProceedFilter`.
pub static RED_WARNING_SURVEY_DID_PROCEED_FILTER: FeatureParam<&'static str> = FeatureParam {
    feature: &RED_WARNING_SURVEY,
    name: "RedWarningSurveyDidProceedFilter",
    default: "TRUE,FALSE",
};

/// `kRedWarningSurveyAndroid`.
pub static RED_WARNING_SURVEY_ANDROID: Feature = Feature {
    name: "RedWarningSurveyAndroid",
    enabled_by_default: false,
};

/// `kRedWarningSurveyAndroidTriggerId`.
pub static RED_WARNING_SURVEY_ANDROID_TRIGGER_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &RED_WARNING_SURVEY_ANDROID,
    name: "RedWarningSurveyAndroidTriggerId",
    default: "",
};

/// `kRedWarningSurveyAndroidProceedTriggerId`.
pub static RED_WARNING_SURVEY_ANDROID_PROCEED_TRIGGER_ID: FeatureParam<&'static str> =
    FeatureParam {
        feature: &RED_WARNING_SURVEY_ANDROID,
        name: "RedWarningSurveyAndroidProceedTriggerId",
        default: "",
    };

/// `kRedWarningSurveyAndroidHeedTriggerId`.
pub static RED_WARNING_SURVEY_ANDROID_HEED_TRIGGER_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &RED_WARNING_SURVEY_ANDROID,
    name: "RedWarningSurveyAndroidHeedTriggerId",
    default: "",
};

/// `kRelaunchNotificationForAdvancedProtection`.
pub static RELAUNCH_NOTIFICATION_FOR_ADVANCED_PROTECTION: Feature = Feature {
    name: "RelaunchNotificationForAdvancedProtection",
    enabled_by_default: true,
};

/// `kReportNotificationContentDetectionData`.
pub static REPORT_NOTIFICATION_CONTENT_DETECTION_DATA: Feature = Feature {
    name: "ReportNotificationContentDetectionData",
    enabled_by_default: true,
};

/// `kReportNotificationContentDetectionDataRate`.
pub static REPORT_NOTIFICATION_CONTENT_DETECTION_DATA_RATE: FeatureParam<i32> = FeatureParam {
    feature: &REPORT_NOTIFICATION_CONTENT_DETECTION_DATA,
    name: "ReportNotificationContentDetectionDataRate",
    default: 100,
};

/// `kRustPhishingModelSetter`.
pub static RUST_PHISHING_MODEL_SETTER: Feature = Feature {
    name: "RustPhishingModelSetter",
    enabled_by_default: true,
};

/// `kSafeBrowsingDailyPhishingReportsLimit`.
pub static SAFE_BROWSING_DAILY_PHISHING_REPORTS_LIMIT: Feature = Feature {
    name: "SafeBrowsingDailyPhishingReportsLimit",
    enabled_by_default: true,
};

/// `kSafeBrowsingDailyPhishingReportsLimitESB`.
pub static SAFE_BROWSING_DAILY_PHISHING_REPORTS_LIMIT_ESB: FeatureParam<i32> = FeatureParam {
    feature: &SAFE_BROWSING_DAILY_PHISHING_REPORTS_LIMIT,
    name: "kMaxReportsPerIntervalESB",
    default: 10,
};

/// `kSafeBrowsingDeleteUnusedStores`.
pub static SAFE_BROWSING_DELETE_UNUSED_STORES: Feature = Feature {
    name: "SafeBrowsingDeleteUnusedStores",
    enabled_by_default: true,
};

/// `kSafeBrowsingNoProtectionSuppressWarnings`.
pub static SAFE_BROWSING_NO_PROTECTION_SUPPRESS_WARNINGS: Feature = Feature {
    name: "SafeBrowsingNoProtectionSuppressWarnings",
    enabled_by_default: false,
};

/// `kSafeBrowsingNoProtectionTemporary`.
pub static SAFE_BROWSING_NO_PROTECTION_TEMPORARY: Feature = Feature {
    name: "SafeBrowsingNoProtectionTemporary",
    enabled_by_default: false,
};

/// `kSafeBrowsingNoProtectionTemporaryDurationInSeconds`.
pub static SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS: FeatureParam<i32> =
    FeatureParam {
        feature: &SAFE_BROWSING_NO_PROTECTION_TEMPORARY,
        name: "duration_seconds",
        default: 0,
    };

/// `kSafeBrowsingRetainSameOriginAsyncCheck`.
pub static SAFE_BROWSING_RETAIN_SAME_ORIGIN_ASYNC_CHECK: Feature = Feature {
    name: "SafeBrowsingRetainSameOriginAsyncCheck",
    enabled_by_default: true,
};

/// `kSafeBrowsingRetainSameOriginAsyncQueries`.
pub static SAFE_BROWSING_RETAIN_SAME_ORIGIN_ASYNC_QUERIES: Feature = Feature {
    name: "SafeBrowsingRetainSameOriginAsyncQueries",
    enabled_by_default: true,
};

/// `kSafeBrowsingRustDmgParser`.
pub static SAFE_BROWSING_RUST_DMG_PARSER: Feature = Feature {
    name: "SafeBrowsingRustDmgParser",
    enabled_by_default: false,
};

/// `kSafeBrowsingWaitForDnsForRealTimeLookup`.
pub static SAFE_BROWSING_WAIT_FOR_DNS_FOR_REAL_TIME_LOOKUP: Feature = Feature {
    name: "SafeBrowsingWaitForDnsForRealTimeLookup",
    enabled_by_default: false,
};

/// `kSafeBrowsingWaitForDnsTimeout`.
pub static SAFE_BROWSING_WAIT_FOR_DNS_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SAFE_BROWSING_WAIT_FOR_DNS_FOR_REAL_TIME_LOOKUP,
    name: "SafeBrowsingWaitForDnsTimeout",
    default: TimeDelta::from_millis(500),
};

/// `kSavePasswordHashFromProfilePicker`.
pub static SAVE_PASSWORD_HASH_FROM_PROFILE_PICKER: Feature = Feature {
    name: "SavePasswordHashFromProfilePicker",
    enabled_by_default: true,
};

/// `kShowManualNotificationRevocationsSafetyHub`.
pub static SHOW_MANUAL_NOTIFICATION_REVOCATIONS_SAFETY_HUB: Feature = Feature {
    name: "ShowManualNotificationRevocationsSafetyHub",
    enabled_by_default: true,
};

/// `kShowUrlsInV5GetHashLookupsWebUI`.
pub static SHOW_URLS_IN_V5_GET_HASH_LOOKUPS_WEB_UI: Feature = Feature {
    name: "ShowUrlsInV5GetHashLookupsWebUI",
    enabled_by_default: false,
};

/// `kShowWarningsForSuspiciousNotifications`.
pub static SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS: Feature = Feature {
    name: "ShowWarningsForSuspiciousNotifications",
    enabled_by_default: false,
};

/// `kShowWarningsForSuspiciousNotificationsScoreThreshold`.
pub static SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS_SCORE_THRESHOLD: FeatureParam<i32> =
    FeatureParam {
        feature: &SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS,
        name: "ShowWarningsForSuspiciousNotificationsScoreThreshold",
        default: 90,
    };

/// `kShowWarningsForSuspiciousNotificationsShouldSwapButtons`.
pub static SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS_SHOULD_SWAP_BUTTONS: FeatureParam<bool> =
    FeatureParam {
        feature: &SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS,
        name: "ShowWarningsForSuspiciousNotificationsShouldSwapButtons",
        default: false,
    };

/// `kSkipImageClassificationScoringForNonPageLoadTriggers`.
pub static SKIP_IMAGE_CLASSIFICATION_SCORING_FOR_NON_PAGE_LOAD_TRIGGERS: Feature = Feature {
    name: "SkipImageClassificationScoringForNonPageLoadTriggers",
    enabled_by_default: true,
};

/// `kSuspiciousSiteTriggerQuotaFeature`.
pub static SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE: Feature = Feature {
    name: "SafeBrowsingSuspiciousSiteTriggerQuota",
    enabled_by_default: true,
};

/// `kSuspiciousSiteWarningPersistOnNonHttpNavigation`.
pub static SUSPICIOUS_SITE_WARNING_PERSIST_ON_NON_HTTP_NAVIGATION: Feature = Feature {
    name: "SuspiciousSiteWarningPersistOnNonHttpNavigation",
    enabled_by_default: true,
};

/// `kSuspiciousSiteWarningSurvey`.
pub static SUSPICIOUS_SITE_WARNING_SURVEY: Feature = Feature {
    name: "SuspiciousSiteWarningSurvey",
    enabled_by_default: false,
};

/// `kSuspiciousSiteWarningSurveyTriggerId`.
pub static SUSPICIOUS_SITE_WARNING_SURVEY_TRIGGER_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &SUSPICIOUS_SITE_WARNING_SURVEY,
    name: "SuspiciousSiteWarningSurveyTriggerId",
    default: "",
};

/// `kSuspiciousSiteWarningSurveyProceedTriggerId`.
pub static SUSPICIOUS_SITE_WARNING_SURVEY_PROCEED_TRIGGER_ID: FeatureParam<&'static str> =
    FeatureParam {
        feature: &SUSPICIOUS_SITE_WARNING_SURVEY,
        name: "SuspiciousSiteWarningSurveyProceedTriggerId",
        default: "qKoRRzn180ugnJ3q1cK0WX7PXscX",
    };

/// `kSuspiciousSiteWarningSurveyHeedTriggerId`.
pub static SUSPICIOUS_SITE_WARNING_SURVEY_HEED_TRIGGER_ID: FeatureParam<&'static str> =
    FeatureParam {
        feature: &SUSPICIOUS_SITE_WARNING_SURVEY,
        name: "SuspiciousSiteWarningSurveyHeedTriggerId",
        default: "BjcqKTVFY0ugnJ3q1cK0VD1dNzUU",
    };

/// `kSuspiciousSiteWarnings`.
pub static SUSPICIOUS_SITE_WARNINGS: Feature = Feature {
    name: "SuspiciousSiteWarnings",
    enabled_by_default: false,
};

/// `kTailoredSecurityIntegration`.
pub static TAILORED_SECURITY_INTEGRATION: Feature = Feature {
    name: "TailoredSecurityIntegration",
    enabled_by_default: true,
};

/// `kThreatDomDetailsTagAndAttributeFeature`.
pub static THREAT_DOM_DETAILS_TAG_AND_ATTRIBUTE_FEATURE: Feature = Feature {
    name: "ThreatDomDetailsTagAttributes",
    enabled_by_default: false,
};

/// `kVisualFeaturesSizes`.
pub static VISUAL_FEATURES_SIZES: Feature = Feature {
    name: "VisualFeaturesSizes",
    enabled_by_default: false,
};

/// `GetFeatureStatusList`: the list of the experimental features that are
/// enabled or disabled, as part of the running Safe Browsing experiments.
/// The C++ `base::ListValue` is a [`List`] of strings, with a bool or double
/// where the C++ appends one.
pub fn get_feature_status_list(features: &FeatureList) -> List {
    let experimental: [&Feature; 43] = [
        &AUTO_REVOKE_SUSPICIOUS_NOTIFICATION,
        &BUNDLED_SECURITY_SETTINGS,
        &BUNDLED_SECURITY_SETTINGS_ASK_BEFORE_HTTP,
        &CLIENT_SIDE_DETECTION_CLIPBOARD_COPY_API,
        &CLIENT_SIDE_DETECTION_CLIPBOARD_OBFUSCATION_SIGNALS,
        &CLIENT_SIDE_DETECTION_COPY_FROM_SURFACE,
        &CLIENT_SIDE_DETECTION_ENABLED_IOS,
        &CLIENT_SIDE_DETECTION_FORCED_LLAMA_REDIRECT_CHAIN_KILLSWITCH,
        &CLIENT_SIDE_DETECTION_IFRAME_INNER_TEXT,
        &CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH,
        &CLIENT_SIDE_DETECTION_INCLUDE_TITLE_IN_INNER_TEXT,
        &CLIENT_SIDE_DETECTION_KEYBOARD_LOCK_UNIFORM_PAGE_DELAY,
        &CLIENT_SIDE_DETECTION_KILLSWITCH,
        &CLIENT_SIDE_DETECTION_LOCAL_RESOURCE_CHECK_FIX,
        &CLIENT_SIDE_DETECTION_REDIRECT_CHAIN_KILLSWITCH,
        &CREATE_NOTIFICATIONS_ACCEPTED_CLIENT_SAFE_BROWSING_REPORTS,
        &DLP_REGIONALIZED_ENDPOINTS,
        &ENHANCED_FIELDS_FOR_SEC_OPS,
        &ENHANCED_SAFE_BROWSING_PROMO,
        &ENTERPRISE_PASSWORD_REUSE_UI_REFRESH,
        &ENTERPRISE_REAL_TIME_URL_CHECK_URL_SKIPLIST,
        &ESB_AS_A_SYNCED_SETTING,
        &EXTENSION_BLOCKLIST_SKIP_NETWORK_QUERY,
        &HASH_PREFIX_REAL_TIME_LOOKUPS,
        &HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
        &HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST,
        &LOCAL_LISTS_USE_S_BV5,
        &PROACTIVE_PASSWORD_PROTECTION,
        &REPORT_NOTIFICATION_CONTENT_DETECTION_DATA,
        &RUST_PHISHING_MODEL_SETTER,
        &SAFE_BROWSING_DELETE_UNUSED_STORES,
        &SAFE_BROWSING_NO_PROTECTION_SUPPRESS_WARNINGS,
        &SAFE_BROWSING_NO_PROTECTION_TEMPORARY,
        &SAFE_BROWSING_RETAIN_SAME_ORIGIN_ASYNC_CHECK,
        &SAFE_BROWSING_RETAIN_SAME_ORIGIN_ASYNC_QUERIES,
        &SAFE_BROWSING_RUST_DMG_PARSER,
        &SAFE_BROWSING_WAIT_FOR_DNS_FOR_REAL_TIME_LOOKUP,
        &SHOW_MANUAL_NOTIFICATION_REVOCATIONS_SAFETY_HUB,
        &SHOW_URLS_IN_V5_GET_HASH_LOOKUPS_WEB_UI,
        &SHOW_WARNINGS_FOR_SUSPICIOUS_NOTIFICATIONS,
        &SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE,
        &TAILORED_SECURITY_INTEGRATION,
        &VISUAL_FEATURES_SIZES,
    ];
    let mut list: List = Vec::new();
    for feature in experimental {
        list.push(Value::String(feature.name.to_owned()));
        let state = if features.is_enabled(feature) {
            "Enabled"
        } else {
            "Disabled"
        };
        list.push(Value::String(state.to_owned()));
    }
    list.push(Value::String(
        CLIENT_SIDE_DETECTION_SECOND_FORCE_REQUEST_WITH_DELAY
            .name
            .to_owned(),
    ));
    let state = if features.is_enabled(&CLIENT_SIDE_DETECTION_SECOND_FORCE_REQUEST_WITH_DELAY) {
        "Enabled"
    } else {
        "Disabled"
    };
    list.push(Value::String(state.to_owned()));
    list.push(Value::Bool(CSD_ENFORCE_IOS.get(features)));
    list.push(Value::String(CSD_ENFORCE_IOS.name.to_owned()));
    list.push(Value::Double(
        CSD_PROACTIVE_PASSWORD_PROTECTION_SAMPLE_RATE.get(features),
    ));
    list.push(Value::String(
        CSD_PROACTIVE_PASSWORD_PROTECTION_SAMPLE_RATE
            .name
            .to_owned(),
    ));
    list.push(Value::String(
        HASH_PREFIX_REAL_TIME_LOOKUPS_RELAY_URL.get_string(features),
    ));
    list.push(Value::String(
        HASH_PREFIX_REAL_TIME_LOOKUPS_RELAY_URL.name.to_owned(),
    ));
    list.push(Value::String(
        HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL.get_string(features),
    ));
    list.push(Value::String(
        HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL.name.to_owned(),
    ));
    list
}
