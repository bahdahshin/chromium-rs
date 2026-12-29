// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/omnibox_features.h` and
//! `omnibox_features.cc`.
//!
//! Each `BASE_FEATURE` is a [`Feature`] constant, named as the C++ name without
//! its leading `k`, which is the name `BASE_FEATURE` gives the feature. Each
//! `BASE_FEATURE_PARAM` and each `base::FeatureParam` is a [`FeatureParam`]
//! constant.
//!
//! Differences from the C++:
//! - The platform flags `BUILDFLAG(IS_ANDROID)` and `BUILDFLAG(IS_IOS)` are
//!   false, because this port is for the Linux and ChromeOS side. The flag
//!   `BUILDFLAG(IS_CHROMEOS)` is the crate feature `chromeos`, which is off by
//!   default. The feature defaults and parameter defaults follow the flags.
//! - The features and parameters inside `#if BUILDFLAG(IS_ANDROID)` are not
//!   ported. The JNI feature map is Android only.
//! - `base::FeatureList` is not global here. It is passed to the code that reads
//!   a feature, as in the other ports.
//! - The feature defined as `BASE_FEATURE_ENUM_PARAM` and the enums of
//!   parameters are defined below.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `BUILDFLAG(IS_ANDROID)`. This port is not built for Android.
pub const IS_ANDROID: bool = false;
/// `BUILDFLAG(IS_IOS)`. This port is not built for iOS.
pub const IS_IOS: bool = false;
/// `BUILDFLAG(IS_CHROMEOS)`. ChromeOS builds enable the `chromeos` feature of
/// this crate.
pub const IS_CHROMEOS: bool = cfg!(feature = "chromeos");

/// `base::FEATURE_DISABLED_BY_DEFAULT`.
const DISABLED: bool = false;
/// `base::FEATURE_ENABLED_BY_DEFAULT`.
const ENABLED: bool = true;

/// `enable_if(bool)`: the default state of a feature that depends on the
/// platform.
const fn enable_if(condition: bool) -> bool {
    condition
}

pub const IMAGE_SEARCH_SUGGESTION_THUMBNAIL: Feature = Feature {
    name: "ImageSearchSuggestionThumbnail",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const OMNIBOX_REMOVE_SUGGESTIONS_FROM_CLIPBOARD: Feature = Feature {
    name: "OmniboxRemoveSuggestionsFromClipboard",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const GROUPING_FRAMEWORK_FOR_NON_ZPS: Feature = Feature {
    name: "OmniboxGroupingFrameworkForNonZPS",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const UI_EXPERIMENT_MAX_AUTOCOMPLETE_MATCHES: Feature = Feature {
    name: "OmniboxUIExperimentMaxAutocompleteMatches",
    enabled_by_default: DISABLED,
};

pub const DYNAMIC_MAX_AUTOCOMPLETE: Feature = Feature {
    name: "OmniboxDynamicMaxAutocomplete",
    enabled_by_default: enable_if(!IS_IOS),
};

pub const FOCUS_TRIGGERS_WEB_AND_SRP_ZERO_SUGGEST: Feature = Feature {
    name: "OmniboxFocusTriggersWebAndSRPZeroSuggest",
    enabled_by_default: ENABLED,
};

pub const ON_CLOBBER_SUGGEST_IOS: Feature = Feature {
    name: "OnClobberSuggestIOS",
    enabled_by_default: ENABLED,
};

pub const HIDE_CONTEXTUAL_GROUP_HEADERS: Feature = Feature {
    name: "HideContextualGroupHeaders",
    enabled_by_default: DISABLED,
};

pub const HIDE_SUGGESTION_GROUP_HEADERS: Feature = Feature {
    name: "OmniboxHideSuggestionGroupHeaders",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST: Feature = Feature {
    name: "OmniboxCrossDeviceTabZeroSuggest",
    enabled_by_default: DISABLED,
};

pub const ZERO_SUGGEST_PREFETCH_DEBOUNCING: Feature = Feature {
    name: "ZeroSuggestPrefetchDebouncing",
    enabled_by_default: DISABLED,
};

pub const ZERO_SUGGEST_PREFETCHING_FOR_COMPOSEBOX: Feature = Feature {
    name: "ZeroSuggestPrefetchingForComposebox",
    enabled_by_default: DISABLED,
};

pub const ZERO_SUGGEST_PREFETCH_ACTION_CHIPS: Feature = Feature {
    name: "ZeroSuggestPrefetchActionChips",
    enabled_by_default: DISABLED,
};

pub const ZERO_SUGGEST_PREFETCHING_ON_SRP: Feature = Feature {
    name: "ZeroSuggestPrefetchingOnSRP",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const ZERO_SUGGEST_PREFETCHING_ON_WEB: Feature = Feature {
    name: "ZeroSuggestPrefetchingOnWeb",
    enabled_by_default: DISABLED,
};

pub const ZERO_SUGGEST_PREFETCH_ON_PAGE_LOAD_AND_TAB_SWITCH: Feature = Feature {
    name: "ZeroSuggestPrefetchOnPageLoadAndTabSwitch",
    enabled_by_default: DISABLED,
};

pub const ON_DEVICE_HEAD_PROVIDER_INCOGNITO: Feature = Feature {
    name: "OmniboxOnDeviceHeadProviderIncognito",
    enabled_by_default: ENABLED,
};

pub const ON_DEVICE_HEAD_PROVIDER_NON_INCOGNITO: Feature = Feature {
    name: "OmniboxOnDeviceHeadProviderNonIncognito",
    enabled_by_default: ENABLED,
};

pub const ON_DEVICE_TAIL_MODEL: Feature = Feature {
    name: "OmniboxOnDeviceTailModel",
    enabled_by_default: enable_if(IS_ANDROID || IS_IOS),
};

pub const ON_DEVICE_TAIL_ENABLE_ENGLISH_MODEL: Feature = Feature {
    name: "OmniboxOnDeviceTailEnableEnglishModel",
    enabled_by_default: ENABLED,
};

pub const DOCUMENT_PROVIDER: Feature = Feature {
    name: "OmniboxDocumentProvider",
    enabled_by_default: enable_if(!IS_IOS),
};

pub const DOCUMENT_PROVIDER_PRIMARY_ACCOUNT_REQUIREMENT: Feature = Feature {
    name: "OmniboxDocumentProviderPrimaryAccountRequirement",
    enabled_by_default: ENABLED,
};

pub const DOCUMENT_PROVIDER_ENTERPRISE_ELIGIBILITY: Feature = Feature {
    name: "OmniboxDocumentProviderEnterpriseEligibility",
    enabled_by_default: ENABLED,
};

pub const DOCUMENT_PROVIDER_ENTERPRISE_ELIGIBILITY_WHEN_UNKNOWN: Feature = Feature {
    name: "OmniboxDocumentProviderEnterpriseEligibilityWhenUnknown",
    enabled_by_default: DISABLED,
};

pub const SHOW_POPUP_ON_MOUSE_RELEASED: Feature = Feature {
    name: "OmniboxShowPopupOnMouseReleased",
    enabled_by_default: ENABLED,
};

pub const MOST_VISITED_TILES_HORIZONTAL_RENDER_GROUP: Feature = Feature {
    name: "OmniboxMostVisitedTilesHorizontalRenderGroup",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const RICH_AUTOCOMPLETION: Feature = Feature {
    name: "OmniboxRichAutocompletion",
    enabled_by_default: ENABLED,
};

pub const AIM_ELIGIBILITY_COMPONENT_EXTENSION: Feature = Feature {
    name: "AimEligibilityComponentExtension",
    enabled_by_default: DISABLED,
};

pub const DYNAMIC_AIM_SUBMIT: Feature = Feature {
    name: "DynamicAimSubmit",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_MULTIMODAL_INPUT: Feature = Feature {
    name: "OmniboxMultimodalInput",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_FUSEBOX_POPUP_VARIATIONS: Feature = Feature {
    name: "OmniboxFuseboxPopupVariations",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FUSEBOX_USER_ED_MODEL_SUBTITLES: Feature = Feature {
    name: "OmniboxFuseboxUserEdModelSubtitles",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FUSEBOX_USER_ED_GUIDED_TOUR: Feature = Feature {
    name: "OmniboxFuseboxUserEdGuidedTour",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_OPEN_IN_NEW_TAB: Feature = Feature {
    name: "OmniboxAimOpenInNewTab",
    enabled_by_default: DISABLED,
};

pub const MOBILE_CONTEXTUAL_SUGGESTIONS: Feature = Feature {
    name: "MobileContextualSuggestions",
    enabled_by_default: DISABLED,
};

pub const AIM3P_ENTRYPOINT: Feature = Feature {
    name: "Aim3pEntrypoint",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_DEFER_SHOW_UNTIL_VISUAL_STATE_READY: Feature = Feature {
    name: "OmniboxAimDeferShowUntilVisualStateReady",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_DEFER_SHOW_UNTIL_VISUAL_STATE_READY_WITH_FULL_WEB_UI: Feature = Feature {
    name: "OmniboxAimDeferShowUntilVisualStateReadyWithFullWebUI",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_POPUP_DEFER_CREATION: Feature = Feature {
    name: "OmniboxAimPopupDeferCreation",
    enabled_by_default: enable_if(IS_CHROMEOS),
};

pub const OMNIBOX_WEB_UI_POPUP_DEFER_CREATION: Feature = Feature {
    name: "OmniboxWebUIPopupDeferCreation",
    enabled_by_default: enable_if(IS_CHROMEOS),
};

pub const OMNIBOX_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY: Feature = Feature {
    name: "OmniboxWebUIDeferShowUntilVisualStateReady",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FULL_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY: Feature = Feature {
    name: "OmniboxFullWebUIDeferShowUntilVisualStateReady",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_DEBOUNCE_RESIZE: Feature = Feature {
    name: "OmniboxWebUIDebounceResize",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_DEBOUNCE_RESIZE: Feature = Feature {
    name: "OmniboxAimDebounceResize",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FULL_WEB_UI_DEBOUNCE_RESIZE: Feature = Feature {
    name: "OmniboxFullWebUIDebounceResize",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_HEIGHT_WORKAROUNDS: Feature = Feature {
    name: "OmniboxWebUIHeightWorkarounds",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_HEIGHT_WORKAROUNDS: Feature = Feature {
    name: "OmniboxAimHeightWorkarounds",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_HEIGHT_WORKAROUNDS_WITH_FULL_WEB_UI: Feature = Feature {
    name: "OmniboxAimHeightWorkaroundsWithFullWebUI",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FULL_WEB_UI_HEIGHT_WORKAROUNDS: Feature = Feature {
    name: "OmniboxFullWebUIHeightWorkarounds",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_POPUP_STABILIZE_STARTUP_SHOW: Feature = Feature {
    name: "OmniboxWebUIPopupStabilizeStartupShow",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_DETACH_WEB_CONTENTS_ON_HIDE: Feature = Feature {
    name: "OmniboxAimDetachWebContentsOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_WEB_UI_DETACH_WEB_CONTENTS_ON_HIDE: Feature = Feature {
    name: "OmniboxWebUIDetachWebContentsOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_FULL_WEB_UI_DETACH_WEB_CONTENTS_ON_HIDE: Feature = Feature {
    name: "OmniboxFullWebUIDetachWebContentsOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_WEB_UI_EVICT_ON_HIDE: Feature = Feature {
    name: "OmniboxWebUIEvictOnHide",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_EVICT_ON_HIDE: Feature = Feature {
    name: "OmniboxAimEvictOnHide",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_EVICT_ON_HIDE_WITH_FULL_WEB_UI: Feature = Feature {
    name: "OmniboxAimEvictOnHideWithFullWebUI",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_FULL_WEB_UI_EVICT_ON_HIDE: Feature = Feature {
    name: "OmniboxFullWebUIEvictOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_WEB_UI_SHADOW: Feature = Feature {
    name: "OmniboxAimWebUIShadow",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_FULL_WEB_UI_SHADOW: Feature = Feature {
    name: "OmniboxFullWebUIShadow",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_SIZE_WEB_VIEW_TO_PREFERRED_HEIGHT: Feature = Feature {
    name: "OmniboxAimSizeWebViewToPreferredHeight",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_SIZE_WEB_VIEW_TO_PREFERRED_HEIGHT: Feature = Feature {
    name: "OmniboxWebUISizeWebViewToPreferredHeight",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_FULL_WEB_UI_SIZE_WEB_VIEW_TO_PREFERRED_HEIGHT: Feature = Feature {
    name: "OmniboxFullWebUISizeWebViewToPreferredHeight",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_POPUP_CREATE_WIDGET_ON_SHOW: Feature = Feature {
    name: "OmniboxWebUIPopupCreateWidgetOnShow",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_FULL_WEB_UI_DESTROY_WIDGET_ON_HIDE: Feature = Feature {
    name: "OmniboxFullWebUIDestroyWidgetOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_AIM_DESTROY_WIDGET_ON_HIDE: Feature = Feature {
    name: "OmniboxAimDestroyWidgetOnHide",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_WEB_UI_DESTROY_WIDGET_ON_HIDE: Feature = Feature {
    name: "OmniboxWebUIDestroyWidgetOnHide",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_WEB_UI_POPUP_SHARE_ACROSS_WINDOWS: Feature = Feature {
    name: "OmniboxWebUIPopupShareAcrossWindows",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_POPUP_REQUIRE_ELIGIBILITY: Feature = Feature {
    name: "OmniboxAimPopupRequireEligibility",
    enabled_by_default: ENABLED,
};

pub const WEB_UI_SEARCHBOX_WITHOUT_MODEL_CONTROLLER: Feature = Feature {
    name: "WebUISearchboxWithoutModelController",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_DEBOUNCE_KEYBOARD_VISIBILITY: Feature = Feature {
    name: "OmniboxDebounceKeyboardVisibility",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_SKIP_REDUNDANT_LOCATION_BAR_UPDATES: Feature = Feature {
    name: "OmniboxSkipRedundantLocationBarUpdates",
    enabled_by_default: ENABLED,
};

pub const DEFAULT_TYPED_NAVIGATIONS_TO_HTTPS: Feature = Feature {
    name: "OmniboxDefaultTypedNavigationsToHttps",
    enabled_by_default: enable_if(IS_IOS),
};

pub const LOG_URL_SCORING_SIGNALS: Feature = Feature {
    name: "LogUrlScoringSignals",
    enabled_by_default: DISABLED,
};

pub const ENABLE_HISTORY_SCORING_SIGNALS_ANNOTATOR_FOR_SEARCHES: Feature = Feature {
    name: "EnableHistoryScoringSignalsAnnotatorForSearches",
    enabled_by_default: DISABLED,
};

pub const ML_URL_PIECEWISE_MAPPED_SEARCH_BLENDING: Feature = Feature {
    name: "MlUrlPiecewiseMappedSearchBlending",
    enabled_by_default: DISABLED,
};

pub const ML_URL_SCORE_CACHING: Feature = Feature {
    name: "MlUrlScoreCaching",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const ML_URL_SCORING: Feature = Feature {
    name: "MlUrlScoring",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const ML_URL_SEARCH_BLENDING: Feature = Feature {
    name: "MlUrlSearchBlending",
    enabled_by_default: DISABLED,
};

pub const URL_SCORING_MODEL: Feature = Feature {
    name: "UrlScoringModel",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const OMNIBOX_TOUCH_DOWN_TRIGGER_FOR_PREFETCH: Feature = Feature {
    name: "OmniboxTouchDownTriggerForPrefetch",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const OMNIBOX_PREFETCH_SELECTED_SUGGESTIONS_OMT_ANDROID: Feature = Feature {
    name: "OmniboxPrefetchSelectedSuggestionsOmtAndroid",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_SEARCH_PREFETCH_ON_ENTER_KEY_DOWN: Feature = Feature {
    name: "OmniboxSearchPrefetchOnEnterKeyDown",
    enabled_by_default: enable_if(IS_ANDROID),
};

pub const OMNIBOX_SEARCH_PREFETCH_ON_IME_ACTION_KEY_DOWN: Feature = Feature {
    name: "OmniboxSearchPrefetchOnImeActionKeyDown",
    enabled_by_default: DISABLED,
};

pub const ANDROID_TAB_SEARCH_RECENT_TABS: Feature = Feature {
    name: "AndroidTabSearchRecentTabs",
    enabled_by_default: DISABLED,
};

pub const ANDROID_TAB_SEARCH_CLOSE_TAB_BUTTON: Feature = Feature {
    name: "AndroidTabSearchCloseTabButton",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_SITE_SEARCH: Feature = Feature {
    name: "OmniboxSiteSearch",
    enabled_by_default: DISABLED,
};

pub const STARTER_PACK_EXPANSION: Feature = Feature {
    name: "StarterPackExpansion",
    enabled_by_default: enable_if(!IS_IOS),
};

pub const STARTER_PACK_IPH: Feature = Feature {
    name: "StarterPackIPH",
    enabled_by_default: DISABLED,
};

pub const AI_MODE_START_PACK: Feature = Feature {
    name: "AiModeStartPack",
    enabled_by_default: DISABLED,
};

pub const FEATURED_AGENT_EXTENSION_SEARCH: Feature = Feature {
    name: "FeaturedAgentExtensionSearch",
    enabled_by_default: DISABLED,
};

pub const ABLATE_SEARCH_PROVIDER_WARMUP: Feature = Feature {
    name: "AblateSearchProviderWarmup",
    enabled_by_default: DISABLED,
};

pub const REPORT_APPLICATION_LANGUAGE_IN_SEARCH_REQUEST: Feature = Feature {
    name: "ReportApplicationLanguageInSearchRequest",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_APPEND_INVOCATION_SOURCE: Feature = Feature {
    name: "OmniboxAppendInvocationSource",
    enabled_by_default: DISABLED,
};

pub const TRUNCATE_SEARCH_URL_OQ: Feature = Feature {
    name: "TruncateSearchUrlOq",
    enabled_by_default: ENABLED,
};

pub const TRUNCATE_SEARCH_URL_Q: Feature = Feature {
    name: "TruncateSearchUrlQ",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_EARLY_INFLATION: Feature = Feature {
    name: "OmniboxEarlyInflation",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_AIM_IMAGE_DOWNSCALING: Feature = Feature {
    name: "OmniboxAimImageDownscaling",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_MOBILE_PARITY_UPDATE: Feature = Feature {
    name: "OmniboxMobileParityUpdate",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_MOBILE_PARITY_UPDATE_V2: Feature = Feature {
    name: "OmniboxMobileParityUpdateV2",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_VALIDATE_DELETION_URL: Feature = Feature {
    name: "OmniboxValidateDeletionUrl",
    enabled_by_default: ENABLED,
};

pub const NUM_NTP_ZPS_RECENT_SEARCHES: Feature = Feature {
    name: "OmniboxNumNtpZpsRecentSearches",
    enabled_by_default: ENABLED,
};

pub const NUM_NTP_ZPS_TRENDING_SEARCHES: Feature = Feature {
    name: "OmniboxNumNtpZpsTrendingSearches",
    enabled_by_default: ENABLED,
};

pub const NUM_WEB_ZPS_RECENT_SEARCHES: Feature = Feature {
    name: "OmniboxNumWebZpsRecentSearches",
    enabled_by_default: ENABLED,
};

pub const NUM_WEB_ZPS_RELATED_SEARCHES: Feature = Feature {
    name: "OmniboxNumWebZpsRelatedSearches",
    enabled_by_default: ENABLED,
};

pub const NUM_WEB_ZPS_MOST_VISITED_URLS: Feature = Feature {
    name: "OmniboxNumWebZpsMostVisitedUrls",
    enabled_by_default: ENABLED,
};

pub const NUM_SRP_ZPS_RECENT_SEARCHES: Feature = Feature {
    name: "OmniboxNumSrpZpsRecentSearches",
    enabled_by_default: ENABLED,
};

pub const NUM_SRP_ZPS_RELATED_SEARCHES: Feature = Feature {
    name: "OmniboxNumSrpZpsRelatedSearches",
    enabled_by_default: ENABLED,
};

pub const ENABLE_SEARCH_AGGREGATOR_POLICY: Feature = Feature {
    name: "EnableSearchAggregatorPolicy",
    enabled_by_default: ENABLED,
};

pub const USE_AGENTSPACE25_LOGO: Feature = Feature {
    name: "UseAgentspace25Logo",
    enabled_by_default: ENABLED,
};

pub const PRECONNECT_NON_SEARCH_OMNIBOX_SUGGESTIONS: Feature = Feature {
    name: "PreconnectNonSearchOmniboxSuggestions",
    enabled_by_default: ENABLED,
};

pub const COMPOSEBOX_USES_CHROME_COMPOSE_CLIENT: Feature = Feature {
    name: "ComposeboxUsesChromeComposeClient",
    enabled_by_default: ENABLED,
};

pub const COMPOSEBOX_ATTACHMENTS_TYPED_STATE: Feature = Feature {
    name: "ComposeboxAttachmentsTypedState",
    enabled_by_default: DISABLED,
};

pub const COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION: Feature = Feature {
    name: "ComposeboxDriveContextMenuOption",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_DISCLAIMER: Feature = Feature {
    name: "ComposeboxDriveContextMenuOptionDisclaimer",
    enabled_by_default: enable_if(!IS_ANDROID),
};

pub const COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_SIGNIN_PROMO: Feature = Feature {
    name: "ComposeboxDriveContextMenuOptionSigninPromo",
    enabled_by_default: DISABLED,
};

pub const FORCE_DRIVE_DISCLAIMER_ACCEPTED: Feature = Feature {
    name: "ForceDriveDisclaimerAccepted",
    enabled_by_default: DISABLED,
};

pub const COMPOSEBOX_VERBATIM_MATCH_ZERO_SUGGEST: Feature = Feature {
    name: "ComposeboxVerbatimMatchZeroSuggest",
    enabled_by_default: ENABLED,
};

pub const DISABLE_COMPOSEBOX_WARMUP_REQUESTS: Feature = Feature {
    name: "DisableComposeboxWarmupRequests",
    enabled_by_default: ENABLED,
};

pub const AIM_URL_INTERCEPT_PASSTHROUGH: Feature = Feature {
    name: "AimUrlInterceptPassthrough",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_DEBUG_LOGS: Feature = Feature {
    name: "OmniboxDebugLogs",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_SUGGEST_REQUEST_PRIORITY: Feature = Feature {
    name: "OmniboxSuggestRequestPriority",
    enabled_by_default: DISABLED,
};

pub const VOICE_SEARCH_COHERENCE_COMPOSEBOXES: Feature = Feature {
    name: "VoiceSearchCoherenceComposeboxes",
    enabled_by_default: ENABLED,
};

pub const DRIVE_PICKER_V2_SCOPE: Feature = Feature {
    name: "DrivePickerV2Scope",
    enabled_by_default: ENABLED,
};

pub const VOICE_SEARCH_COHERENCE_SEARCHBOX: Feature = Feature {
    name: "VoiceSearchCoherenceSearchbox",
    enabled_by_default: DISABLED,
};

pub const PLATFORM_AGNOSTIC_X_GEO: Feature = Feature {
    name: "PlatformAgnosticXGeo",
    enabled_by_default: ENABLED,
};

pub const OMNIBOX_PRESERVE_VERBATIM_URL_CASE: Feature = Feature {
    name: "OmniboxPreserveVerbatimUrlCase",
    enabled_by_default: ENABLED,
};

pub const SHORTCUTS_BACKEND_FAST_STARTUP: Feature = Feature {
    name: "ShortcutsBackendFastStartup",
    enabled_by_default: DISABLED,
};

pub const INLINE_LOCATION_SIGNALING: Feature = Feature {
    name: "InlineLocationSignaling",
    enabled_by_default: DISABLED,
};

pub const WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE: Feature = Feature {
    name: "WebUIOmniboxAskGAboutThisPage",
    enabled_by_default: DISABLED,
};

pub const OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST_MAX_AGE_MINUTES: FeatureParam<i32> = FeatureParam {
    feature: &OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST,
    name: "OmniboxCrossDeviceTabZeroSuggestMaxAgeMinutes",
    default: 5,
};

pub const OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST_DELAYED_CONTINUATION_MAX_AGE_MINUTES: FeatureParam<
    i32,
> = FeatureParam {
    feature: &OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST,
    name: "OmniboxCrossDeviceTabZeroSuggestDelayedContinuationMaxAgeMinutes",
    default: 720,
};

pub const OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST_MAX_DELAYED_CONTINUATION_UPTIME_MINUTES:
    FeatureParam<i32> = FeatureParam {
    feature: &OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST,
    name: "OmniboxCrossDeviceTabZeroSuggestMaxDelayedContinuationUptimeMinutes",
    default: 5,
};

pub const ZERO_SUGGEST_PREFETCH_ACTION_CHIPS_EARLY_PREFETCH: FeatureParam<bool> = FeatureParam {
    feature: &ZERO_SUGGEST_PREFETCH_ACTION_CHIPS,
    name: "ZeroSuggestPrefetchActionChipsEarlyPrefetch",
    default: true,
};

pub const AIM_ELIGIBILITY_USE_COMPONENT_UPDATER: FeatureParam<bool> = FeatureParam {
    feature: &AIM_ELIGIBILITY_COMPONENT_EXTENSION,
    name: "use_component_updater",
    default: true,
};

pub const SHOW_RHS_AIM_HINT: FeatureParam<bool> = FeatureParam {
    feature: &DYNAMIC_AIM_SUBMIT,
    name: "Omnibox_ShowRhsAimHint",
    default: false,
};

pub const AIM3P_ENTRYPOINT_DEBUG: FeatureParam<bool> = FeatureParam {
    feature: &AIM3P_ENTRYPOINT,
    name: "Aim3pEntrypointDebug",
    default: false,
};

pub const COMPOSEBOX_DRIVE_IDENTITY_FALLBACK: FeatureParam<bool> = FeatureParam {
    feature: &COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION,
    name: "enable_identity_fallback",
    default: true,
};

pub const COMPOSEBOX_DRIVE_CONSENT_FLOW_ID: FeatureParam<i32> = FeatureParam {
    feature: &COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_DISCLAIMER,
    name: "flow_id",
    default: 76,
};

pub const COMPOSEBOX_DRIVE_CONSENT_ENTRYPOINT_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_DISCLAIMER,
    name: "entrypoint_id",
    default: "aim-drive",
};

pub const VOICE_SEARCH_COHERENCE_COMPOSEBOX_COBROWSING_ONLY: FeatureParam<bool> = FeatureParam {
    feature: &VOICE_SEARCH_COHERENCE_COMPOSEBOXES,
    name: "VoiceSearchCoherenceComposeboxCobrowsingOnly",
    default: false,
};

pub const VOICE_SEARCH_COHERENCE_SEARCHBOX_WITH_LIVE_TRANSCRIPTION: FeatureParam<bool> =
    FeatureParam {
        feature: &VOICE_SEARCH_COHERENCE_SEARCHBOX,
        name: "VoiceSearchCoherenceSearchboxWithLiveTranscription",
        default: false,
    };

pub const VOICE_SEARCH_COHERENCE_REALBOX_AUTO_ENDPOINT: FeatureParam<bool> = FeatureParam {
    feature: &VOICE_SEARCH_COHERENCE_SEARCHBOX,
    name: "VoiceSearchCoherenceRealboxAutoEndpoint",
    default: false,
};

pub const VOICE_SEARCH_COHERENCE_REALBOX_HELPER_TEXT: FeatureParam<bool> = FeatureParam {
    feature: &VOICE_SEARCH_COHERENCE_SEARCHBOX,
    name: "VoiceSearchCoherenceRealboxHelperText",
    default: false,
};

pub const VOICE_SEARCH_COHERENCE_REALBOX_KEEP_LEGACY_UI: FeatureParam<bool> = FeatureParam {
    feature: &VOICE_SEARCH_COHERENCE_SEARCHBOX,
    name: "VoiceSearchCoherenceRealboxKeepLegacyUi",
    default: false,
};

pub const ASK_G_CO_BROWSE: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGCoBrowse",
    default: false,
};

pub const ASK_G_CO_BROWSE_WITH_VISUAL_SELECTION: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGCoBrowseWithVisualSelection",
    default: false,
};

pub const ASK_G_COMPOSE_BOX: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGComposeBox",
    default: false,
};

pub const ASK_G_LENS_CHIP_ROUTE: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGLensChipRoute",
    default: false,
};

pub const ASK_G_SWAP_ICON: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGSwapIcon",
    default: false,
};

pub const ASK_G_SWAP_SUGGESTION_ICON: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGSwapSuggestionIcon",
    default: false,
};

pub const ASK_G_CURRENT_TAB_CHIP: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGCurrentTabChip",
    default: false,
};

pub const ASK_G_LENS_ICON: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGLensIcon",
    default: false,
};

pub const ASK_G_LENS_SEARCH_HINT_TEXT: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGLensSearchHintText",
    default: false,
};

pub const ASK_G_SHOW_FIRST_DESCRIPTION: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGShowFirstDescription",
    default: false,
};

pub const ASK_G_COMPOSEBOX_LENS_CHIP: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGComposeboxLensChip",
    default: false,
};

pub const ASK_G_COMPOSEBOX_PLACEHOLDER: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGComposeboxPlaceholder",
    default: false,
};

pub const ASK_G_BYPASS_PRIVACY_NOTICE: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGBypassPrivacyNotice",
    default: false,
};

pub const ASK_G_SHOW_CHIP: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGShowChip",
    default: false,
};

pub const ASK_G_SUGGESTION_SIDE_PANEL_DESCRIPTION: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGSuggestionSidePanelDescription",
    default: false,
};

pub const ASK_G_LENS_ICON_IPH: FeatureParam<bool> = FeatureParam {
    feature: &WEB_UI_OMNIBOX_ASK_G_ABOUT_THIS_PAGE,
    name: "Omnibox_AskGLensIconIph",
    default: false,
};

pub const OMNIBOX_AIM_DEFER_SHOW_UNTIL_VISUAL_STATE_READY_TIMEOUT_MS: FeatureParam<i32> =
    FeatureParam {
        feature: &OMNIBOX_AIM_DEFER_SHOW_UNTIL_VISUAL_STATE_READY,
        name: "omnibox_aim_defer_show_until_visual_state_ready_timeout_ms",
        default: 250,
    };

pub const OMNIBOX_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY_TIMEOUT_MS: FeatureParam<i32> =
    FeatureParam {
        feature: &OMNIBOX_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY,
        name: "omnibox_webui_defer_show_until_visual_state_ready_timeout_ms",
        default: 250,
    };

pub const OMNIBOX_FULL_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY_TIMEOUT_MS: FeatureParam<i32> =
    FeatureParam {
        feature: &OMNIBOX_FULL_WEB_UI_DEFER_SHOW_UNTIL_VISUAL_STATE_READY,
        name: "omnibox_full_webui_defer_show_until_visual_state_ready_timeout_ms",
        default: 250,
    };

pub const OMNIBOX_AIM_POPUP_CREATE_ON_FIRST_PRESENTATION: FeatureParam<bool> = FeatureParam {
    feature: &OMNIBOX_AIM_POPUP_DEFER_CREATION,
    name: "create_on_first_presentation",
    default: true,
};

pub const OMNIBOX_AIM_POPUP_DEFER_UNTIL_FIRST_TAB_PAINT: FeatureParam<bool> = FeatureParam {
    feature: &OMNIBOX_AIM_POPUP_DEFER_CREATION,
    name: "defer_until_first_tab_paint",
    default: false,
};

pub const OMNIBOX_WEB_UI_POPUP_CREATE_ON_FOCUS: FeatureParam<bool> = FeatureParam {
    feature: &OMNIBOX_WEB_UI_POPUP_DEFER_CREATION,
    name: "create_on_focus",
    default: false,
};

pub const OMNIBOX_WEB_UI_POPUP_DEFER_UNTIL_FIRST_TAB_PAINT: FeatureParam<bool> = FeatureParam {
    feature: &OMNIBOX_WEB_UI_POPUP_DEFER_CREATION,
    name: "defer_until_first_tab_paint",
    default: false,
};

pub const OMNIBOX_WEB_UI_POPUP_SHARE_DROP_IDLE_ON_MEMORY_PRESSURE: FeatureParam<bool> =
    FeatureParam {
        feature: &OMNIBOX_WEB_UI_POPUP_SHARE_ACROSS_WINDOWS,
        name: "drop_idle_on_memory_pressure",
        default: IS_CHROMEOS,
    };

pub const OMNIBOX_WEB_UI_POPUP_SHARE_DROP_IDLE_ON_MODERATE_PRESSURE: FeatureParam<bool> =
    FeatureParam {
        feature: &OMNIBOX_WEB_UI_POPUP_SHARE_ACROSS_WINDOWS,
        name: "drop_idle_on_moderate_pressure",
        default: false,
    };

pub const OMNIBOX_WEB_UI_POPUP_SHARE_ACTIVE_WINDOW_POPUP_IDLE_TIMEOUT: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &OMNIBOX_WEB_UI_POPUP_SHARE_ACROSS_WINDOWS,
        name: "active_window_popup_idle_timeout",
        default: if IS_CHROMEOS {
            TimeDelta::from_secs(60)
        } else {
            TimeDelta::MAX
        },
    };

pub const OMNIBOX_WEB_UI_POPUP_SHARE_PARK_ON_CLOSE: FeatureParam<bool> = FeatureParam {
    feature: &OMNIBOX_WEB_UI_POPUP_SHARE_ACROSS_WINDOWS,
    name: "park_on_close",
    default: !IS_CHROMEOS,
};

pub const TRUNCATE_SEARCH_URL_OQ_LENGTH: FeatureParam<i32> = FeatureParam {
    feature: &TRUNCATE_SEARCH_URL_OQ,
    name: "truncate_search_url_oq_length",
    default: 1024,
};

pub const TRUNCATE_SEARCH_URL_Q_LENGTH: FeatureParam<i32> = FeatureParam {
    feature: &TRUNCATE_SEARCH_URL_Q,
    name: "truncate_search_url_q_length",
    default: 52224,
};

pub const AIM_URL_INTERCEPTION_PARAMS: FeatureParam<&'static str> = FeatureParam {
    feature: &AIM_URL_INTERCEPT_PASSTHROUGH,
    name: "aim_url_interception_params",
    default: "",
};

/// `SuggestRequestPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestRequestPriority {
    Medium,
    Highest,
}

const OMNIBOX_SUGGEST_REQUEST_PRIORITY_OPTIONS: &[(&str, SuggestRequestPriority)] = &[
    ("medium", SuggestRequestPriority::Medium),
    ("highest", SuggestRequestPriority::Highest),
];

/// `BASE_FEATURE_ENUM_PARAM(SuggestRequestPriority, kOmniboxSuggestRequestPriorityLevel, ...)`.
pub const OMNIBOX_SUGGEST_REQUEST_PRIORITY_LEVEL: EnumFeatureParam<SuggestRequestPriority> =
    EnumFeatureParam {
        feature: &OMNIBOX_SUGGEST_REQUEST_PRIORITY,
        name: "OmniboxSuggestRequestPriorityLevel",
        default: SuggestRequestPriority::Highest,
        options: OMNIBOX_SUGGEST_REQUEST_PRIORITY_OPTIONS,
    };

/// `InlineLocationSignalingDisplayOrder`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineLocationSignalingDisplayOrder {
    DisplayBelow = 0,
    DisplayAbove = 1,
}

/// `InlineLocationSignalingWording`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineLocationSignalingWording {
    UseApproximateLocation = 0,
    UseLocation = 1,
}

const INLINE_LOCATION_SIGNALING_DISPLAY_ORDER_OPTIONS: &[(
    &str,
    InlineLocationSignalingDisplayOrder,
)] = &[
    (
        "DisplayBelow",
        InlineLocationSignalingDisplayOrder::DisplayBelow,
    ),
    (
        "DisplayAbove",
        InlineLocationSignalingDisplayOrder::DisplayAbove,
    ),
];

const INLINE_LOCATION_SIGNALING_WORDING_OPTIONS: &[(&str, InlineLocationSignalingWording)] = &[
    (
        "UseApproximateLocation",
        InlineLocationSignalingWording::UseApproximateLocation,
    ),
    ("UseLocation", InlineLocationSignalingWording::UseLocation),
];

/// `kInlineLocationSignalingDisplayOrder`.
pub const INLINE_LOCATION_SIGNALING_DISPLAY_ORDER: EnumFeatureParam<
    InlineLocationSignalingDisplayOrder,
> = EnumFeatureParam {
    feature: &INLINE_LOCATION_SIGNALING,
    name: "display_order",
    default: InlineLocationSignalingDisplayOrder::DisplayBelow,
    options: INLINE_LOCATION_SIGNALING_DISPLAY_ORDER_OPTIONS,
};

/// `kInlineLocationSignalingWording`.
pub const INLINE_LOCATION_SIGNALING_WORDING: EnumFeatureParam<InlineLocationSignalingWording> =
    EnumFeatureParam {
        feature: &INLINE_LOCATION_SIGNALING,
        name: "wording",
        default: InlineLocationSignalingWording::UseApproximateLocation,
        options: INLINE_LOCATION_SIGNALING_WORDING_OPTIONS,
    };

/// `kComposeboxClientOverride`. The default depends on the platform.
pub const COMPOSEBOX_CLIENT_OVERRIDE: FeatureParam<&'static str> = FeatureParam {
    feature: &COMPOSEBOX_USES_CHROME_COMPOSE_CLIENT,
    name: "composebox_client_name_override",
    default: if IS_ANDROID || IS_IOS {
        "chrome-mobile-aim"
    } else {
        "chrome-compose"
    },
};

/// `kComposeboxDriveConsentProductId`. The value depends on the platform.
pub const COMPOSEBOX_DRIVE_CONSENT_PRODUCT_ID: FeatureParam<i32> = FeatureParam {
    feature: &COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_DISCLAIMER,
    name: "product_id",
    default: if IS_IOS {
        71720513
    } else if IS_ANDROID {
        111611457
    } else {
        67911908
    },
};

/// `kComposeboxDriveConsentProductSurface`. The value depends on the platform.
pub const COMPOSEBOX_DRIVE_CONSENT_PRODUCT_SURFACE: FeatureParam<i32> = FeatureParam {
    feature: &COMPOSEBOX_DRIVE_CONTEXT_MENU_OPTION_DISCLAIMER,
    name: "product_surface",
    default: if IS_IOS || IS_ANDROID { 29 } else { 76 },
};

/// `kDefaultTypedNavigationsToHttpsTimeoutParam`.
pub const DEFAULT_TYPED_NAVIGATIONS_TO_HTTPS_TIMEOUT_PARAM: &str = "timeout";

/// `omnibox::flag_descriptions`.
pub mod flag_descriptions {
    pub const OMNIBOX_DEBUG_LOGS_NAME: &str = "Omnibox debug logs";
    pub const OMNIBOX_DEBUG_LOGS_DESCRIPTION: &str =
        "Enables logging that can be read from an internals page.";
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn platform_defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&DYNAMIC_MAX_AUTOCOMPLETE));
        assert!(!features.is_enabled(&IMAGE_SEARCH_SUGGESTION_THUMBNAIL));
        assert!(!features.is_enabled(&OMNIBOX_AIM_POPUP_DEFER_CREATION));
    }

    #[test]
    fn feature_names_drop_k() {
        assert_eq!(
            "OmniboxCrossDeviceTabZeroSuggest",
            OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST.name
        );
        assert_eq!(
            "ZeroSuggestPrefetchActionChips",
            ZERO_SUGGEST_PREFETCH_ACTION_CHIPS.name
        );
    }

    #[test]
    fn cross_device_params_have_macro_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            5,
            OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST_MAX_AGE_MINUTES.get(&features)
        );
        assert_eq!(
            720,
            OMNIBOX_CROSS_DEVICE_TAB_ZERO_SUGGEST_DELAYED_CONTINUATION_MAX_AGE_MINUTES
                .get(&features)
        );
    }

    #[test]
    fn platform_dependent_param_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            "chrome-compose",
            COMPOSEBOX_CLIENT_OVERRIDE.get_string(&features)
        );
        assert_eq!(67911908, COMPOSEBOX_DRIVE_CONSENT_PRODUCT_ID.get(&features));
        assert_eq!(76, COMPOSEBOX_DRIVE_CONSENT_PRODUCT_SURFACE.get(&features));
        assert_eq!(
            TimeDelta::MAX,
            OMNIBOX_WEB_UI_POPUP_SHARE_ACTIVE_WINDOW_POPUP_IDLE_TIMEOUT.get(&features)
        );
        assert!(OMNIBOX_WEB_UI_POPUP_SHARE_PARK_ON_CLOSE.get(&features));
    }

    #[test]
    fn enum_params_read_their_options() {
        let mut features = FeatureList::default();
        assert_eq!(
            SuggestRequestPriority::Highest,
            OMNIBOX_SUGGEST_REQUEST_PRIORITY_LEVEL.get(&features)
        );
        features.set_enabled(&OMNIBOX_SUGGEST_REQUEST_PRIORITY, true);
        features.set_param(
            &OMNIBOX_SUGGEST_REQUEST_PRIORITY,
            "OmniboxSuggestRequestPriorityLevel",
            "medium",
        );
        assert_eq!(
            SuggestRequestPriority::Medium,
            OMNIBOX_SUGGEST_REQUEST_PRIORITY_LEVEL.get(&features)
        );
        features.set_param(
            &OMNIBOX_SUGGEST_REQUEST_PRIORITY,
            "OmniboxSuggestRequestPriorityLevel",
            "unknown",
        );
        assert_eq!(
            SuggestRequestPriority::Highest,
            OMNIBOX_SUGGEST_REQUEST_PRIORITY_LEVEL.get(&features)
        );
    }
}
