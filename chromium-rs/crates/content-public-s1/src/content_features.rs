// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/content_features.{h,cc}`: the feature flags
//! of the `features` namespace, their parameters, and three functions.
//!
//! The C++ reads the global `base::FeatureList`. Here the state is passed in as
//! a [`FeatureList`]. Each C++ `BASE_FEATURE` is a [`Feature`] static with the
//! C++ name and default. Each `base::FeatureParam` is a [`FeatureParam`] or an
//! [`EnumFeatureParam`] with the C++ parameter name and default.
//!
//! The C++ `#if` around some declarations decides whether they exist in a
//! build. Here all of them exist on every platform. Where the default of a
//! feature is written as a platform `#if` inside `BASE_FEATURE`, the value used
//! is the one for Linux x86-64.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

use crate::btm_utils::BtmTriggeringAction;

/// `kChildProcessSecurityPolicyRustPolicyName`.
pub const CHILD_PROCESS_SECURITY_POLICY_RUST_POLICY_NAME: &str = "policy";
/// `kChildProcessSecurityPolicyRustPolicyRustOnly`.
pub const CHILD_PROCESS_SECURITY_POLICY_RUST_POLICY_RUST_ONLY: &str = "rust-only";
/// `kChildProcessSecurityPolicyRustPolicyRustAndCpp`.
pub const CHILD_PROCESS_SECURITY_POLICY_RUST_POLICY_RUST_AND_CPP: &str = "rust-and-cpp";
/// `kIsolateOriginsFieldTrialParamName`.
pub const ISOLATE_ORIGINS_FIELD_TRIAL_PARAM_NAME: &str = "OriginsList";

/// `content::features::MBIMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MBIMode {
    Legacy,
    EnabledPerRenderProcessHost,
    EnabledPerSiteInstance,
}

/// `PrefetchAheadOfImminentNavigationForceWaitNVSHeaderPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy {
    NotUse,
    UseIfNoHint,
    AlwaysUse,
}

/// `kMBIModeParam`'s options (`mbi_mode_types`).
pub static MBI_MODE_TYPES: &[(&str, MBIMode)] = &[
    ("legacy", MBIMode::Legacy),
    (
        "per_render_process_host",
        MBIMode::EnabledPerRenderProcessHost,
    ),
    ("per_site_instance", MBIMode::EnabledPerSiteInstance),
];

/// `kBtmTriggeringActionOptions`.
pub static BTM_TRIGGERING_ACTION_OPTIONS: &[(&str, BtmTriggeringAction)] = &[
    ("none", BtmTriggeringAction::None),
    ("bounce", BtmTriggeringAction::Bounce),
];

/// `kPrefetchAheadOfImminentNavigationForceWaitNVSHeaderPolicyOptions`.
pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_FORCE_WAIT_NVS_HEADER_POLICY_OPTIONS: &[(
    &str,
    PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy,
)] = &[
    (
        "NotUse",
        PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy::NotUse,
    ),
    (
        "UseIfNoHint",
        PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy::UseIfNoHint,
    ),
    (
        "AlwaysUse",
        PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy::AlwaysUse,
    ),
];

// The features. Each has the name and default of its BASE_FEATURE.
pub static DEBUG_TOP_CHROME_WEB_UI: Feature = Feature {
    name: "DebugTopChromeWebUI",
    enabled_by_default: false,
};

pub static ANDROID_CAPTURE_KEY_EVENTS: Feature = Feature {
    name: "AndroidCaptureKeyEvents",
    enabled_by_default: true,
};

pub static ANDROID_DEV_TOOLS_FRONTEND: Feature = Feature {
    name: "AndroidDevToolsFrontend",
    enabled_by_default: false,
};

pub static ANDROID_ENABLE_BACKGROUND_MEDIA_LARGE_FORM_FACTORS: Feature = Feature {
    name: "AndroidEnableBackgroundMediaLargeFormFactors",
    enabled_by_default: true,
};

pub static ANDROID_FALLBACK_TO_NEXT_SLOT: Feature = Feature {
    name: "AndroidFallbackToNextSlot",
    enabled_by_default: true,
};

pub static ANDROID_FORCE_TEXT_INPUT_STATE_UPDATE_UPON_FOCUS: Feature = Feature {
    name: "AndroidForceTextInputStateUpdateUponFocus",
    enabled_by_default: true,
};

pub static ANDROID_FORCE_TEXT_INPUT_STATE_UPDATE_UPON_WINDOW_FOCUS: Feature = Feature {
    name: "AndroidForceTextInputStateUpdateUponWindowFocus",
    enabled_by_default: true,
};

pub static ANDROID_MEDIA_INSERTION: Feature = Feature {
    name: "AndroidMediaInsertion",
    enabled_by_default: false,
};

pub static ANDROID_NAVIGATION_BLUR_TRANSITION_ANIMATION: Feature = Feature {
    name: "AndroidNavigationBlurTransitionAnimation",
    enabled_by_default: false,
};

pub static ANDROID_PK_AUTOCORRECT_UNDERLINE: Feature = Feature {
    name: "AndroidPkAutocorrectUnderline",
    enabled_by_default: false,
};

pub static ANDROID_PK_AUTOCORRECT_UNDERLINE_V2: Feature = Feature {
    name: "AndroidPkAutocorrectUnderlineV2",
    enabled_by_default: false,
};

pub static ANDROID_REMOVE_SET_LOCAL_FOCUS_WORKAROUND_ON_BAKLAVA: Feature = Feature {
    name: "AndroidRemoveSetLocalFocusWorkaroundOnBaklava",
    enabled_by_default: true,
};

pub static ANDROID_REPLAY_DEL_KEY_EVENT: Feature = Feature {
    name: "AndroidReplayDelKeyEvent",
    enabled_by_default: true,
};

pub static ANDROID_SPEECH_RECOGNITION_AUDIO_LEVELS: Feature = Feature {
    name: "AndroidSpeechRecognitionAudioLevels",
    enabled_by_default: true,
};

pub static ATTACH_UNOWNED_INNER_WEB_CONTENTS: Feature = Feature {
    name: "AttachUnownedInnerWebContents",
    enabled_by_default: false,
};

pub static AUDIO_SERVICE_OUT_OF_PROCESS: Feature = Feature {
    name: "AudioServiceOutOfProcess",
    enabled_by_default: true,
};

pub static AUDIO_SERVICE_SANDBOX: Feature = Feature {
    name: "AudioServiceSandbox",
    enabled_by_default: false,
};

pub static BACKGROUND_FETCH: Feature = Feature {
    name: "BackgroundFetch",
    enabled_by_default: true,
};

pub static BACKGROUND_FETCH_LOCAL_NETWORK_ACCESS: Feature = Feature {
    name: "BackgroundFetchLocalNetworkAccess",
    enabled_by_default: true,
};

pub static BACK_FORWARD_CACHE: Feature = Feature {
    name: "BackForwardCache",
    enabled_by_default: true,
};

pub static BACK_FORWARD_CACHE_ENTRY_TIMEOUT: Feature = Feature {
    name: "BackForwardCacheEntryTimeout",
    enabled_by_default: true,
};

pub static BACK_FORWARD_CACHE_MEMORY_CONTROLS: Feature = Feature {
    name: "BackForwardCacheMemoryControls",
    enabled_by_default: false,
};

pub static BACK_FORWARD_CACHE_CCNS_IGNORE_UNCHANGED_COOKIES: Feature = Feature {
    name: "BackForwardCacheCCNSIgnoreUnchangedCookies",
    enabled_by_default: true,
};

pub static BACK_TO_AD_INTERVENTION: Feature = Feature {
    name: "BackToAdIntervention",
    enabled_by_default: false,
};

pub static BATTERY_SAVER_MODE_ALIGN_WAKE_UPS: Feature = Feature {
    name: "BatterySaverModeAlignWakeUps",
    enabled_by_default: false,
};

pub static BLOCK_CONTENT_URI_NAVIGATION_BY_DEFAULT: Feature = Feature {
    name: "BlockContentUriNavigationByDefault",
    enabled_by_default: true,
};

pub static BROKER_FILE_OPERATIONS_ON_DISK_CACHE_IN_NETWORK_SERVICE: Feature = Feature {
    name: "BrokerFileOperationsOnDiskCacheInNetworkService",
    enabled_by_default: false,
};

pub static BYPASS_REDIRECT_CHECKS_PER_REQUEST: Feature = Feature {
    name: "BypassRedirectChecksPerRequest",
    enabled_by_default: true,
};

pub static CACHE_CONTROL_NO_STORE_ENTER_BACK_FORWARD_CACHE: Feature = Feature {
    name: "CacheControlNoStoreEnterBackForwardCache",
    enabled_by_default: true,
};

pub static CASE_INSENSITIVE_MHTML_MUST_DOWNLOAD: Feature = Feature {
    name: "CaseInsensitiveMhtmlMustDownload",
    enabled_by_default: true,
};

pub static CHILD_PROCESS_SECURITY_POLICY_RUST: Feature = Feature {
    name: "ChildProcessSecurityPolicyRust",
    enabled_by_default: true,
};

pub static CHILD_PROCESS_SECURITY_POLICY_RUST_PROCESS_STATE: Feature = Feature {
    name: "ChildProcessSecurityPolicyRustProcessState",
    enabled_by_default: false,
};

pub static CLEAR_CROSS_SITE_CROSS_BROWSING_CONTEXT_GROUP_WINDOW_NAME: Feature = Feature {
    name: "ClearCrossSiteCrossBrowsingContextGroupWindowName",
    enabled_by_default: false,
};

pub static DEFER_SESSION_STORAGE_SCAVENGING_ON_STARTUP: Feature = Feature {
    name: "DeferSessionStorageScavengingOnStartup",
    enabled_by_default: false,
};

pub static DEVICE_BOUND_SESSION_JS_API: Feature = Feature {
    name: "DeviceBoundSessionJsApi",
    enabled_by_default: false,
};

pub static DEVICE_BOUND_SESSION_TERMINATION_EVICT_BACK_FORWARD_CACHE: Feature = Feature {
    name: "DeviceBoundSessionTerminationEvictBackForwardCache",
    enabled_by_default: false,
};

pub static DIGITAL_GOODS_API: Feature = Feature {
    name: "DigitalGoodsApi",
    enabled_by_default: false,
};

pub static BTM: Feature = Feature {
    name: "DIPS",
    enabled_by_default: true,
};

pub static BTM_TTL: Feature = Feature {
    name: "DIPSTtl",
    enabled_by_default: true,
};

pub static WEB_RTC_HW_DECODING: Feature = Feature {
    name: "webrtc-hw-decoding",
    enabled_by_default: true,
};

pub static WEB_RTC_HW_ENCODING: Feature = Feature {
    name: "webrtc-hw-encoding",
    enabled_by_default: true,
};

pub static WEB_RTC_SUSPEND_INHIBITION: Feature = Feature {
    name: "WebRtcSuspendInhibition",
    enabled_by_default: true,
};

pub static WEB_CONTENTS_DISCARD: Feature = Feature {
    name: "WebContentsDiscard",
    enabled_by_default: false,
};

pub static DISABLE_PARTIAL_STORAGE_CLEANUP_FOR_GPU_DISK_CACHE: Feature = Feature {
    name: "DisablePartialStorageCleanupForGPUDiskCache",
    enabled_by_default: false,
};

pub static DRAW_CUTOUT_EDGE_TO_EDGE: Feature = Feature {
    name: "DrawCutoutEdgeToEdge",
    enabled_by_default: true,
};

pub static ENABLE_CANVAS2_D_LAYERS: Feature = Feature {
    name: "EnableCanvas2DLayers",
    enabled_by_default: false,
};

pub static ENSURE_EXISTING_RENDERER_ALIVE: Feature = Feature {
    name: "EnsureExistingRendererAlive",
    enabled_by_default: false,
};

pub static FED_CM: Feature = Feature {
    name: "FedCm",
    enabled_by_default: true,
};

pub static FED_CM_AUTOFILL: Feature = Feature {
    name: "FedCmAutofill",
    enabled_by_default: false,
};

pub static FED_CM_AMBIENT_BUBBLE: Feature = Feature {
    name: "FedCmAmbientBubble",
    enabled_by_default: false,
};

pub static FED_CM_AMBIENT_UI: Feature = Feature {
    name: "FedCmAmbientUI",
    enabled_by_default: false,
};

pub static FED_CM_DELEGATION: Feature = Feature {
    name: "FedCmDelegation",
    enabled_by_default: false,
};

pub static EMAIL_VERIFICATION_PROTOCOL: Feature = Feature {
    name: "EmailVerificationProtocol",
    enabled_by_default: true,
};

pub static ENFORCE_DEDICATED_WORKER_SAME_ORIGIN_CHECK: Feature = Feature {
    name: "EnforceDedicatedWorkerSameOriginCheck",
    enabled_by_default: true,
};

pub static ENFORCE_SHARED_WORKER_SAME_ORIGIN_CHECK: Feature = Feature {
    name: "EnforceSharedWorkerSameOriginCheck",
    enabled_by_default: true,
};

pub static FED_CM_ACTIVE_MODE_MULTIPLE_IDENTITY_PROVIDERS: Feature = Feature {
    name: "FedCmActiveModeMultipleIdentityProviders",
    enabled_by_default: false,
};

pub static FED_CM_ID_P_REGISTRATION: Feature = Feature {
    name: "FedCmIdPRegistration",
    enabled_by_default: false,
};

pub static FED_CM_LIGHTWEIGHT_MODE: Feature = Feature {
    name: "FedCmLightweightMode",
    enabled_by_default: false,
};

pub static FED_CM_IDENTITY_HANDLER: Feature = Feature {
    name: "FedCmIdentityHandler",
    enabled_by_default: false,
};

pub static FED_CM_METRICS_ENDPOINT: Feature = Feature {
    name: "FedCmMetricsEndpoint",
    enabled_by_default: false,
};

pub static FED_CM_EMBEDDER_INITIATED_LOGIN: Feature = Feature {
    name: "FedCmEmbedderInitiatedLogin",
    enabled_by_default: true,
};

pub static FED_CM_NONCE_IN_PARAMS: Feature = Feature {
    name: "FedCmNonceInParams",
    enabled_by_default: false,
};

pub static FED_CM_WELL_KNOWN_ENDPOINT_VALIDATION: Feature = Feature {
    name: "FedCmWellKnownEndpointValidation",
    enabled_by_default: false,
};

pub static FED_CM_WEB_IDENTITY_SUBDOMAIN: Feature = Feature {
    name: "FedCmWebIdentitySubdomain",
    enabled_by_default: false,
};

pub static FED_CM_WITHOUT_WELL_KNOWN_ENFORCEMENT: Feature = Feature {
    name: "FedCmWithoutWellKnownEnforcement",
    enabled_by_default: false,
};

pub static FED_CM_NAVIGATION_INTERCEPTION: Feature = Feature {
    name: "FedCmNavigationInterception",
    enabled_by_default: false,
};

pub static FED_CM_NATIVE_ID_PS: Feature = Feature {
    name: "FedCmNativeIdPs",
    enabled_by_default: false,
};

pub static FENCED_FRAMES_ENFORCE_FOCUS: Feature = Feature {
    name: "FencedFramesEnforceFocus",
    enabled_by_default: false,
};

pub static FILE_CHOOSER_MIN_WINDOW_SIZE: Feature = Feature {
    name: "FileChooserMinWindowSize",
    enabled_by_default: false,
};

pub static FOCUS_RENDER_WIDGET_HOST_VIEW_ANDROID_ON_ACTION_DOWN: Feature = Feature {
    name: "FocusRenderWidgetHostViewAndroidOnActionDown",
    enabled_by_default: true,
};

pub static FORWARD_MEMORY_PRESSURE_TO_BLINK_ISOLATES: Feature = Feature {
    name: "ForwardMemoryPressureToBlinkIsolates",
    enabled_by_default: true,
};

pub static WEB_IDENTITY_DIGITAL_CREDENTIALS: Feature = Feature {
    name: "WebIdentityDigitalCredentials",
    enabled_by_default: true,
};

pub static WEB_IDENTITY_DIGITAL_CREDENTIALS_CREATION: Feature = Feature {
    name: "WebIdentityDigitalCredentialsCreation",
    enabled_by_default: true,
};

pub static NETWORK_QUALITY_ESTIMATOR_WEB_HOLDBACK: Feature = Feature {
    name: "NetworkQualityEstimatorWebHoldback",
    enabled_by_default: false,
};

pub static GPU_API_PERMISSION: Feature = Feature {
    name: "GpuApiPermission",
    enabled_by_default: false,
};

pub static GUEST_VIEW_MP_ARCH: Feature = Feature {
    name: "GuestViewMPArch",
    enabled_by_default: false,
};

pub static IDB_SQLITE_BACKING_STORE: Feature = Feature {
    name: "IdbSqliteBackingStore",
    enabled_by_default: false,
};

pub static IDB_SQLITE_ON_DISK_ROLLOUT: Feature = Feature {
    name: "IdbSqliteOnDiskRollout",
    enabled_by_default: false,
};

pub static IGNORE_DUPLICATE_NAVS: Feature = Feature {
    name: "IgnoreDuplicateNavs",
    enabled_by_default: true,
};

pub static INITIAL_WEB_UI: Feature = Feature {
    name: "InitialWebUI",
    enabled_by_default: false,
};

pub static ARTIFICIAL_UI_DELAY: Feature = Feature {
    name: "ArtificialUIDelay",
    enabled_by_default: false,
};

pub static INSTALLED_APP: Feature = Feature {
    name: "InstalledApp",
    enabled_by_default: true,
};

pub static ISOLATES_PRIORITY_USE_PROCESS_PRIORITY: Feature = Feature {
    name: "IsolatesPriorityUseProcessPriority",
    enabled_by_default: false,
};

pub static ISOLATES_PRIORITY_USER_VISIBLE_AS_BEST_EFFORT: Feature = Feature {
    name: "IsolatesPriorityUserVisibleAsBestEffort",
    enabled_by_default: false,
};

pub static ISOLATED_WEB_APPS: Feature = Feature {
    name: "IsolatedWebApps",
    enabled_by_default: false,
};

pub static ISOLATE_FENCED_FRAMES: Feature = Feature {
    name: "IsolateFencedFrames",
    enabled_by_default: false,
};

pub static ISOLATE_ORIGINS: Feature = Feature {
    name: "IsolateOrigins",
    enabled_by_default: false,
};

pub static ISOLATE_SUBFRAME_ERROR_PAGES: Feature = Feature {
    name: "IsolateSubframeErrorPages",
    enabled_by_default: true,
};

pub static JAVALESS_RENDERER_EXPERIMENT_ON: Feature = Feature {
    name: "JavalessRendererExperimentOn",
    enabled_by_default: true,
};

pub static KEEP_ALIVE_REPORT_BLOCKED_BY_CLIENT: Feature = Feature {
    name: "KeepAliveReportBlockedByClient",
    enabled_by_default: true,
};

pub static LAZY_BROWSER_INTERFACE_BROKER: Feature = Feature {
    name: "LazyBrowserInterfaceBroker",
    enabled_by_default: true,
};

pub static LOADING_PREDICTOR_LIMIT_PRECONNECT_SOCKET_COUNT: Feature = Feature {
    name: "LoadingPredictorLimitPreconnectSocketCount",
    enabled_by_default: false,
};

pub static LOG_JS_CONSOLE_MESSAGES: Feature = Feature {
    name: "LogJsConsoleMessages",
    enabled_by_default: true,
};

pub static MBI_MODE: Feature = Feature {
    name: "MBIMode",
    enabled_by_default: false,
};

pub static NAVIGATION_CONFIDENCE_EPSILON: Feature = Feature {
    name: "NavigationConfidenceEpsilon",
    enabled_by_default: false,
};

pub static NAVIGATION_NETWORK_RESPONSE_QUEUE: Feature = Feature {
    name: "NavigationNetworkResponseQueue",
    enabled_by_default: true,
};

pub static PRIORITIZE_MAIN_FRAME_NAVIGATION_NETWORK_RESPONSE: Feature = Feature {
    name: "PrioritizeMainFrameNavigationNetworkResponse",
    enabled_by_default: false,
};

pub static NETWORK_SERVICE_IN_PROCESS: Feature = Feature {
    name: "NetworkServiceInProcess2",
    enabled_by_default: false,
};

pub static NO_SELECTION_MENU_CACHING: Feature = Feature {
    name: "NoSelectionMenuCaching",
    enabled_by_default: false,
};

pub static OBSERVE_URL_LOADER_FACTORY_DISCONNECT_IN_PROCESS: Feature = Feature {
    name: "ObserveURLLoaderFactoryDisconnectInProcess",
    enabled_by_default: false,
};

pub static ORIGIN_ISOLATION_HEADER: Feature = Feature {
    name: "OriginIsolationHeader",
    enabled_by_default: true,
};

pub static OVERSCROLL_HISTORY_NAVIGATION: Feature = Feature {
    name: "OverscrollHistoryNavigation",
    enabled_by_default: true,
};

pub static PDF_OPAQUE_ORIGIN: Feature = Feature {
    name: "PdfOpaqueOrigin",
    enabled_by_default: true,
};

pub static PERIODIC_BACKGROUND_SYNC: Feature = Feature {
    name: "PeriodicBackgroundSync",
    enabled_by_default: false,
};

pub static POPULATE_UNATTACHED_AURA_SCREEN_INFO: Feature = Feature {
    name: "PopulateUnattachedAuraScreenInfo",
    enabled_by_default: false,
};

pub static PRECONNECT_MANAGER_DIRECT_FAST_PATH: Feature = Feature {
    name: "PreconnectManagerDirectFastPath",
    enabled_by_default: false,
};

pub static PRECONNECT_OFF_THE_MAIN_THREAD: Feature = Feature {
    name: "PreconnectOffTheMainThread",
    enabled_by_default: false,
};

pub static PREFER_WARM_RENDERER_PROCESS_AVOID_PREWARM_CONTENTION: Feature = Feature {
    name: "PreferWarmRendererProcessAvoidPrewarmContention",
    enabled_by_default: false,
};

pub static PREFETCH_ACTIVATION_BEACON: Feature = Feature {
    name: "PrefetchActivationBeacon",
    enabled_by_default: false,
};

pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION: Feature = Feature {
    name: "PrefetchAheadOfImminentNavigation",
    enabled_by_default: false,
};

pub static PREFETCH_OFF_THE_MAIN_THREAD: Feature = Feature {
    name: "PrefetchOffTheMainThread",
    enabled_by_default: false,
};

pub static PREFETCH_PRIVACY_HEADERS: Feature = Feature {
    name: "PrefetchPrivacyHeaders",
    enabled_by_default: true,
};

pub static PREFETCH_PROXY: Feature = Feature {
    name: "PrefetchProxy",
    enabled_by_default: true,
};

pub static PREFETCH_REQUEST_STATUS_LISTENER_ASYNC: Feature = Feature {
    name: "PrefetchRequestStatusListenerAsync",
    enabled_by_default: true,
};

pub static PREFETCH_USE_CONTENT_REFACTOR: Feature = Feature {
    name: "PrefetchUseContentRefactor",
    enabled_by_default: true,
};

pub static PRELOADING_RESPECT_USER_AGENT_OVERRIDE: Feature = Feature {
    name: "PreloadingRespectUserAgentOverride",
    enabled_by_default: false,
};

pub static PRERENDER2_FALLBACK_PREFETCH_SPEC_RULES: Feature = Feature {
    name: "Prerender2FallbackPrefetchSpecRules",
    enabled_by_default: true,
};

pub static PRERENDER2_REUSE_HOST: Feature = Feature {
    name: "Prerender2ReuseHost",
    enabled_by_default: true,
};

pub static PRERENDER_ACTIVATION_BEACON: Feature = Feature {
    name: "PrerenderActivationBeacon",
    enabled_by_default: false,
};

pub static PREVIEW_HANDWRITING_GESTURE: Feature = Feature {
    name: "PreviewHandwritingGesture",
    enabled_by_default: true,
};

pub static PREWARM_NON_PRERENDER_SPECULATIVE_RFH: Feature = Feature {
    name: "PrewarmNonPrerenderSpeculativeRFH",
    enabled_by_default: false,
};

pub static PRIVACY_SANDBOX_ADS_AP_IS_OVERRIDE: Feature = Feature {
    name: "PrivacySandboxAdsAPIsOverride",
    enabled_by_default: false,
};

pub static PROCESS_SELECTION_DEFERRING_CONDITIONS: Feature = Feature {
    name: "ProcessSelectionDeferringConditions",
    enabled_by_default: true,
};

pub static ORIGIN_KEYED_PROCESSES_BY_DEFAULT: Feature = Feature {
    name: "OriginKeyedProcessesByDefault",
    enabled_by_default: false,
};

pub static EXCLUDE_ADS_FROM_ORIGIN_ISOLATION: Feature = Feature {
    name: "ExcludeAdsFromOriginIsolation",
    enabled_by_default: false,
};

pub static EXCLUDE_ADS_FROM_SITE_ISOLATION: Feature = Feature {
    name: "ExcludeAdsFromSiteIsolation",
    enabled_by_default: false,
};

pub static PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_INVALIDATION: Feature = Feature {
    name: "PushSubscriptionChangeEventOnInvalidation",
    enabled_by_default: false,
};

pub static PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_RESUBSCRIBE: Feature = Feature {
    name: "PushSubscriptionChangeEventOnResubscribe",
    enabled_by_default: true,
};

pub static REDUCE_SUBRESOURCE_RESPONSE_STARTED_IPC: Feature = Feature {
    name: "ReduceSubresourceResponseStartedIPC",
    enabled_by_default: false,
};

pub static RENDER_DOCUMENT: Feature = Feature {
    name: "RenderDocument",
    enabled_by_default: true,
};

pub static RESOURCE_BROKER: Feature = Feature {
    name: "ResourceBroker",
    enabled_by_default: false,
};

pub static RESTRICT_THREAD_POOL_IN_BACKGROUND: Feature = Feature {
    name: "RestrictThreadPoolInBackground",
    enabled_by_default: false,
};

pub static RFH_HIDDEN_WHEN_HIDDEN_BUT_PAINTING: Feature = Feature {
    name: "RFHHiddenWhenHiddenButPainting",
    enabled_by_default: true,
};

pub static RENDERER_PROCESS_LIMIT_ON_ANDROID: Feature = Feature {
    name: "RendererProcessLimitOnAndroid",
    enabled_by_default: false,
};

pub static HIGHER_RENDERER_PROCESS_LIMIT_ON_ANDROID: Feature = Feature {
    name: "HigherRendererProcessLimitOnAndroid",
    enabled_by_default: true,
};

pub static SKIP_IPC_CHANNEL_PAUSING_FOR_NON_GUESTS: Feature = Feature {
    name: "SkipIPCChannelPausingForNonGuests",
    enabled_by_default: true,
};

pub static PROCESS_PER_SITE_UP_TO_MAIN_FRAME_THRESHOLD: Feature = Feature {
    name: "ProcessPerSiteUpToMainFrameThreshold",
    enabled_by_default: true,
};

pub static SERVICE_WORKER_AUTO_PRELOAD: Feature = Feature {
    name: "ServiceWorkerAutoPreload",
    enabled_by_default: true,
};

pub static OPTIMIZE_WEB_REQUEST_PROXY_FOR_SERVICE_WORKER_AUTO_PRELOAD: Feature = Feature {
    name: "OptimizeWebRequestProxyForServiceWorkerAutoPreload",
    enabled_by_default: false,
};

pub static SERVICE_WORKER_INTERCEPT_DOWNLOADS: Feature = Feature {
    name: "ServiceWorkerInterceptDownloads",
    enabled_by_default: false,
};

pub static RUN_VIDEO_CAPTURE_SERVICE_IN_BROWSER_PROCESS: Feature = Feature {
    name: "RunVideoCaptureServiceInBrowserProcess",
    enabled_by_default: false,
};

pub static SCHED_QO_S_ON_RESOURCED_FOR_CHROME: Feature = Feature {
    name: "SchedQoSOnResourcedForChrome",
    enabled_by_default: false,
};

pub static SECURE_PAYMENT_CONFIRMATION: Feature = Feature {
    name: "SecurePaymentConfirmationBrowser",
    enabled_by_default: false,
};

pub static SECURE_PAYMENT_CONFIRMATION_DEBUG: Feature = Feature {
    name: "SecurePaymentConfirmationDebug",
    enabled_by_default: false,
};

pub static SERVICE_WORKER_PAYMENT_APPS: Feature = Feature {
    name: "ServiceWorkerPaymentApps",
    enabled_by_default: true,
};

pub static SERVICE_WORKER_BACKGROUND_UPDATE_FOR_REGISTERED_STORAGE_KEYS: Feature = Feature {
    name: "ServiceWorkerBackgroundUpdateForRegisteredStorageKeys",
    enabled_by_default: true,
};

pub static SHARED_ARRAY_BUFFER: Feature = Feature {
    name: "SharedArrayBuffer",
    enabled_by_default: false,
};

pub static USER_MEDIA_CAPTURE_ON_FOCUS: Feature = Feature {
    name: "UserMediaCaptureOnFocus",
    enabled_by_default: false,
};

pub static WEB_OTP: Feature = Feature {
    name: "WebOTP",
    enabled_by_default: true,
};

pub static WEB_VIEW_ASYNC_DRAW_ONLY: Feature = Feature {
    name: "WebViewAsyncDrawOnly",
    enabled_by_default: true,
};

pub static WEB_LOCK_SCREEN_API: Feature = Feature {
    name: "WebLockScreenApi",
    enabled_by_default: false,
};

pub static SITE_INSTANCE_GROUPS_FOR_DATA_URLS: Feature = Feature {
    name: "SiteInstanceGroupsForDataUrls",
    enabled_by_default: true,
};

pub static DEFAULT_SITE_INSTANCE_GROUPS: Feature = Feature {
    name: "DefaultSiteInstanceGroups",
    enabled_by_default: true,
};

pub static SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY: Feature = Feature {
    name: "SiteIsolationForCrossOriginOpenerPolicy",
    enabled_by_default: false,
};

pub static DISABLE_PROCESS_REUSE: Feature = Feature {
    name: "DisableProcessReuse",
    enabled_by_default: false,
};

pub static SPARE_RENDERER_FOR_PRIVILEGED_WEB_CONTENTS: Feature = Feature {
    name: "SpareRendererForPrivilegedWebContents",
    enabled_by_default: false,
};

pub static SPARE_RENDERER_FOR_SITE_PER_PROCESS: Feature = Feature {
    name: "SpareRendererForSitePerProcess",
    enabled_by_default: true,
};

pub static STRICT_ORIGIN_ISOLATION: Feature = Feature {
    name: "StrictOriginIsolation",
    enabled_by_default: false,
};

pub static SUPPRESS_DIFFERENT_ORIGIN_SUBFRAME_JS_DIALOGS: Feature = Feature {
    name: "SuppressDifferentOriginSubframeJSDialogs",
    enabled_by_default: false,
};

pub static SYNTHETIC_POINTER_ACTIONS: Feature = Feature {
    name: "SyntheticPointerActions",
    enabled_by_default: false,
};

pub static TOUCH_DRAG_AND_CONTEXT_MENU: Feature = Feature {
    name: "TouchDragAndContextMenu",
    enabled_by_default: false,
};

pub static TRACK_EMPTY_RENDERER_PROCESSES_FOR_REUSE: Feature = Feature {
    name: "TrackEmptyRendererProcessesForReuse",
    enabled_by_default: true,
};

pub static TRIGGER_NETWORK_DATA_MIGRATION: Feature = Feature {
    name: "TriggerNetworkDataMigration",
    enabled_by_default: false,
};

pub static UNRESTRICTED_SHARED_ARRAY_BUFFER: Feature = Feature {
    name: "UnrestrictedSharedArrayBuffer",
    enabled_by_default: false,
};

pub static USE_CONTEXT_SNAPSHOT: Feature = Feature {
    name: "UseContextSnapshot",
    enabled_by_default: true,
};

pub static VERIFY_DID_COMMIT_PARAMS: Feature = Feature {
    name: "VerifyDidCommitParams",
    enabled_by_default: true,
};

pub static VALIDATE_COMMIT_ORIGIN_AT_COMMIT: Feature = Feature {
    name: "ValidateCommitOriginAtCommit",
    enabled_by_default: false,
};

pub static V8_VM_FUTURE: Feature = Feature {
    name: "V8VmFuture",
    enabled_by_default: false,
};

pub static V8_ANDROID_DESKTOP_HIGH_END_CONFIG: Feature = Feature {
    name: "V8AndroidDesktopHighEndConfig",
    enabled_by_default: false,
};

pub static WEB_ASSEMBLY_BASELINE: Feature = Feature {
    name: "WebAssemblyBaseline",
    enabled_by_default: true,
};

pub static ENABLE_EXPERIMENTAL_WEB_ASSEMBLY_SHARED_EVERYTHING: Feature = Feature {
    name: "WebAssemblyExperimentalSharedEverything",
    enabled_by_default: false,
};

pub static WEB_ASSEMBLY_LAZY_COMPILATION: Feature = Feature {
    name: "WebAssemblyLazyCompilation",
    enabled_by_default: true,
};

pub static WEB_ASSEMBLY_TIERING: Feature = Feature {
    name: "WebAssemblyTiering",
    enabled_by_default: true,
};

pub static WEB_ASSEMBLY_TRAP_HANDLER: Feature = Feature {
    name: "WebAssemblyTrapHandler",
    enabled_by_default: true,
};

pub static WEB_ASSEMBLY_STACK_SWITCHING: Feature = Feature {
    name: "WebAssemblyStackSwitching",
    enabled_by_default: false,
};

pub static WEB_BLUETOOTH: Feature = Feature {
    name: "WebBluetooth",
    enabled_by_default: false,
};

pub static WEB_BLUETOOTH_NEW_PERMISSIONS_BACKEND: Feature = Feature {
    name: "WebBluetoothNewPermissionsBackend",
    enabled_by_default: false,
};

pub static WEB_HID_ON_DESKTOP_ANDROID_SERVICE_WORKERS: Feature = Feature {
    name: "WebHidOnDesktopAndroidServiceWorkers",
    enabled_by_default: false,
};

pub static WEB_OTP_BACKEND_AUTO: Feature = Feature {
    name: "WebOtpBackendAuto",
    enabled_by_default: false,
};

pub static WEB_PAYMENTS: Feature = Feature {
    name: "WebPayments",
    enabled_by_default: true,
};

pub static WEB_UI_CODE_CACHE: Feature = Feature {
    name: "WebUICodeCache",
    enabled_by_default: false,
};

pub static WEB_UI_BUNDLED_CODE_CACHE: Feature = Feature {
    name: "WebUIBundledCodeCache",
    enabled_by_default: false,
};

pub static WEB_UIJS_ERROR_REPORTING_EXTENDED: Feature = Feature {
    name: "WebUIJSErrorReportingExtended",
    enabled_by_default: true,
};

pub static WEB_UI_IN_PROCESS_RESOURCE_LOADING_V2: Feature = Feature {
    name: "WebUIInProcessResourceLoadingV2",
    enabled_by_default: true,
};

pub static WEB_USB: Feature = Feature {
    name: "WebUSB",
    enabled_by_default: true,
};

pub static WEB_VIEW_PREFETCH_HIGHEST_PREFETCH_PRIORITY: Feature = Feature {
    name: "WebViewPrefetchHighestPrefetchPriority",
    enabled_by_default: true,
};

pub static WEB_XR: Feature = Feature {
    name: "WebXR",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_CHECK_JAVA_NODE_CACHE_FRESHNESS: Feature = Feature {
    name: "AccessibilityCheckJavaNodeCacheFreshness",
    enabled_by_default: false,
};

pub static ACCESSIBILITY_DEPRECATE_JAVA_NODE_CACHE: Feature = Feature {
    name: "AccessibilityDeprecateJavaNodeCache",
    enabled_by_default: false,
};

pub static ACCESSIBILITY_SYNC_FOCUS_ON_VIEW_FOCUS_GAIN: Feature = Feature {
    name: "AccessibilitySyncFocusOnViewFocusGain",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_IME_GET_FORMATTED_TEXT: Feature = Feature {
    name: "AccessibilityImeGetFormattedText",
    enabled_by_default: false,
};

pub static ACCESSIBILITY_SLIDER_STATE_DESCRIPTION: Feature = Feature {
    name: "AccessibilitySliderStateDescription",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_REQUEST_LAYOUT_BASED_ACTIONS: Feature = Feature {
    name: "AccessibilityRequestLayoutBasedActions",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_REQUEST_SCOPED_CONTENT_CHANGED_EVENTS: Feature = Feature {
    name: "AccessibilityRequestScopedContentChangedEvents",
    enabled_by_default: false,
};

pub static ACCESSIBILITY_PAGE_ZOOM_V2: Feature = Feature {
    name: "AccessibilityPageZoomV2",
    enabled_by_default: false,
};

pub static ACCESSIBILITY_POPULATE_SUPPLEMENTAL_DESCRIPTION_API: Feature = Feature {
    name: "AccessibilityPopulateSupplementalDescriptionApi",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_SEQUENTIAL_FOCUS: Feature = Feature {
    name: "AccessibilitySequentialFocus",
    enabled_by_default: true,
};

pub static ACCESSIBILITY_MANAGE_BROADCAST_RECEIVER_ON_BACKGROUND: Feature = Feature {
    name: "AccessibilityManageBroadcastReceiverOnBackground",
    enabled_by_default: true,
};

pub static ANDROID_DESKTOP_ZOOM_SCALING: Feature = Feature {
    name: "AndroidDesktopZoomScaling",
    enabled_by_default: true,
};

pub static ANDROID_DISPLAY_CURSOR: Feature = Feature {
    name: "AndroidDisplayCursor",
    enabled_by_default: true,
};

pub static SMART_ZOOM: Feature = Feature {
    name: "SmartZoom",
    enabled_by_default: false,
};

pub static GIN_JAVA_BRIDGE_MOJO_SKIP_CLEAR_OBJECTS_ON_MAIN_DOCUMENT_READY: Feature = Feature {
    name: "GinJavaBridgeMojoSkipClearObjectsOnMainDocumentReady",
    enabled_by_default: true,
};

pub static RESTRICT_INTERACTIONS_IN_SWIPE_REGION_ON_FULLSCREEN: Feature = Feature {
    name: "RestrictInteractionsInSwipeRegionOnFullscreen",
    enabled_by_default: true,
};

pub static USER_MEDIA_SCREEN_CAPTURING: Feature = Feature {
    name: "UserMediaScreenCapturing",
    enabled_by_default: false,
};

pub static TEXT_CLASSIFIER_TIMEOUT: Feature = Feature {
    name: "TextClassifierTimeout",
    enabled_by_default: false,
};

pub static SONOMA_ACCESSIBILITY_ACTIVATION_REFINEMENTS: Feature = Feature {
    name: "SonomaAccessibilityActivationRefinements",
    enabled_by_default: false,
};

pub static WEBAUTHN_DISABLED_ON_AUTO: Feature = Feature {
    name: "WebAuthenticationDisabledOnAuto",
    enabled_by_default: false,
};

pub static IO_THREAD_INTERACTIVE_THREAD_TYPE: Feature = Feature {
    name: "IOThreadInteractiveThreadType",
    enabled_by_default: false,
};

pub static SUBFRAME_PROCESS_SHUTDOWN_DELAY: Feature = Feature {
    name: "SubframeProcessShutdownDelay",
    enabled_by_default: true,
};

// The parameters.

pub static ANDROID_NAVIGATION_ANIMATION_BLUR_HOLD_DURATION: FeatureParam<i32> = FeatureParam {
    feature: &ANDROID_NAVIGATION_BLUR_TRANSITION_ANIMATION,
    name: "nav-animation-fade-hold-duration-ms",
    default: 350,
};

pub static ANDROID_NAVIGATION_ANIMATION_FADE_OUT_DURATION: FeatureParam<i32> = FeatureParam {
    feature: &ANDROID_NAVIGATION_BLUR_TRANSITION_ANIMATION,
    name: "nav-animation-fade-out-duration-ms",
    default: 150,
};

pub static ANDROID_NAVIGATION_ANIMATION_BLUR_SIGMA: FeatureParam<f64> = FeatureParam {
    feature: &ANDROID_NAVIGATION_BLUR_TRANSITION_ANIMATION,
    name: "nav-animation-blur-sigma",
    default: 3.0,
};

pub static BTM_GRACE_PERIOD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BTM,
    name: "grace_period",
    default: TimeDelta::from_hours(1),
};

pub static BTM_TIMER_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BTM,
    name: "timer_delay",
    default: TimeDelta::from_hours(1),
};

pub static BTM_INTERACTION_TTL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BTM_TTL,
    name: "interaction_ttl",
    default: TimeDelta::from_days(45),
};

pub static BTM_CLIENT_BOUNCE_DETECTION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BTM,
    name: "client_bounce_detection_timeout",
    default: TimeDelta::from_secs(10),
};

pub static URGENT_DISCARD_IGNORE_WORKERS: FeatureParam<bool> = FeatureParam {
    feature: &WEB_CONTENTS_DISCARD,
    name: "urgent_discard_ignore_workers",
    default: false,
};

pub static NAVIGATION_CONFIDENCE_EPSILON_VALUE: FeatureParam<f64> = FeatureParam {
    feature: &NAVIGATION_CONFIDENCE_EPSILON,
    name: "navigation-confidence-epsilon-value",
    default: 1.1,
};

pub static PRIORITIZE_MAIN_FRAME_NAVIGATION_NETWORK_RESPONSE_ENABLE_ON_LOW_END_DEVICES:
    FeatureParam<bool> = FeatureParam {
    feature: &PRIORITIZE_MAIN_FRAME_NAVIGATION_NETWORK_RESPONSE,
    name: "enable_on_low_end_devices",
    default: false,
};

pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_SHOULD_BYPASS_DATA_PIPE_TEE: FeatureParam<bool> =
    FeatureParam {
        feature: &PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION,
        name: "should_bypass_data_pipe_tee",
        default: false,
    };

pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_USE_BLOCK_UNTIL_HEAD_TIMEOUT: FeatureParam<bool> =
    FeatureParam {
        feature: &PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION,
        name: "use_block_until_head_timeout",
        default: false,
    };

pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_USE_PREFETCH_LOADER_TIMEOUT: FeatureParam<bool> =
    FeatureParam {
        feature: &PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION,
        name: "use_prefetch_loader_timeout",
        default: false,
    };

pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_PREFETCH_LOADER_TIMEOUT: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION,
        name: "prefetch_loader_timeout",
        default: TimeDelta::from_secs(0),
    };

pub static PREFETCH_OFF_THE_MAIN_THREAD_UPDATE_MISSING_HEADER_CACHE: FeatureParam<bool> =
    FeatureParam {
        feature: &PREFETCH_OFF_THE_MAIN_THREAD,
        name: "update_missing_header_cache",
        default: true,
    };

pub static PREFETCH_OFF_THE_MAIN_THREAD_CHECK_WILL_CREATE_URL_LOADER_FACTORY: FeatureParam<bool> =
    FeatureParam {
        feature: &PREFETCH_OFF_THE_MAIN_THREAD,
        name: "check_will_create_url_loader_factory",
        default: true,
    };

pub static SKIP_IPC_CHANNEL_PAUSING_FOR_NON_GUESTS_INTERNAL_WEB_UI_ONLY: FeatureParam<bool> =
    FeatureParam {
        feature: &SKIP_IPC_CHANNEL_PAUSING_FOR_NON_GUESTS,
        name: "internal_webui_only",
        default: false,
    };

pub static PROCESS_PER_SITE_MAIN_FRAME_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &PROCESS_PER_SITE_UP_TO_MAIN_FRAME_THRESHOLD,
    name: "ProcessPerSiteMainFrameThreshold",
    default: 2,
};

pub static PROCESS_PER_SITE_MAIN_FRAME_SITE_SCALING_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &PROCESS_PER_SITE_UP_TO_MAIN_FRAME_THRESHOLD,
    name: "ProcessPerSiteMainFrameSiteScalingFactor",
    default: 1.5,
};

pub static PROCESS_PER_SITE_MAIN_FRAME_TOTAL_MEMORY_LIMIT: FeatureParam<f64> = FeatureParam {
    feature: &PROCESS_PER_SITE_UP_TO_MAIN_FRAME_THRESHOLD,
    name: "ProcessPerSiteMainFrameTotalMemoryLimit",
    default: 2147483648.0,
};

pub static OPTIMIZE_WEB_REQUEST_PROXY_FOR_SERVICE_WORKER_AUTO_PRELOAD_ALLOW_DECLARATIVE_NET_REQUEST: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZE_WEB_REQUEST_PROXY_FOR_SERVICE_WORKER_AUTO_PRELOAD,
    name: "allow_declarative_net_request",
    default: false,
};

pub static SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY_SHOULD_PERSIST_PARAM: FeatureParam<bool> =
    FeatureParam {
        feature: &SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY,
        name: "should_persist_across_restarts",
        default: true,
    };

pub static SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY_MAX_SITES_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY,
        name: "stored_sites_max_size",
        default: 100,
    };

pub static SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY_EXPIRATION_TIMEOUT_PARAM: FeatureParam<
    TimeDelta,
> = FeatureParam {
    feature: &SITE_ISOLATION_FOR_CROSS_ORIGIN_OPENER_POLICY,
    name: "expiration_timeout",
    default: TimeDelta::from_days(7),
};

pub static TOUCH_DRAG_MOVEMENT_THRESHOLD_DIP: FeatureParam<i32> = FeatureParam {
    feature: &TOUCH_DRAG_AND_CONTEXT_MENU,
    name: "DragAndDropMovementThresholdDipParam",
    default: 60,
};

pub static WEB_VIEW_PREFETCH_HIGHEST_PREFETCH_PRIORITY_BURST_LIMIT: FeatureParam<usize> =
    FeatureParam {
        feature: &WEB_VIEW_PREFETCH_HIGHEST_PREFETCH_PRIORITY,
        name: "WebViewPrefetchHighestPrefetchPriorityBurstLimit",
        default: 10,
    };

pub static ACCESSIBILITY_DEPRECATE_JAVA_NODE_CACHE_OPTIMIZE_SCROLL: FeatureParam<bool> =
    FeatureParam {
        feature: &ACCESSIBILITY_DEPRECATE_JAVA_NODE_CACHE,
        name: "optimize_scroll",
        default: false,
    };

pub static ACCESSIBILITY_DEPRECATE_JAVA_NODE_CACHE_DISABLE_CACHE: FeatureParam<bool> =
    FeatureParam {
        feature: &ACCESSIBILITY_DEPRECATE_JAVA_NODE_CACHE,
        name: "disable_cache",
        default: false,
    };

pub static MAX_CONTENT_CHANGED_EVENTS_TO_FIRE_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &ACCESSIBILITY_REQUEST_SCOPED_CONTENT_CHANGED_EVENTS,
    name: "max_events",
    default: 30,
};

pub static PREVENT_WINDOW_CONTENT_CHANGES_FOR_NODES_NOT_LIKELY_IN_ANDROID: FeatureParam<bool> =
    FeatureParam {
        feature: &ACCESSIBILITY_REQUEST_SCOPED_CONTENT_CHANGED_EVENTS,
        name: "prevent_window_content_changes_for_nodes_not_likely_in_android",
        default: false,
    };

pub static ANDROID_DESKTOP_ZOOM_SCALING_FACTOR: FeatureParam<i32> = FeatureParam {
    feature: &ANDROID_DESKTOP_ZOOM_SCALING,
    name: "desktop-zoom-scaling-factor",
    default: 109,
};

pub static ANDROID_MONITOR_ZOOM_SCALING_FACTOR: FeatureParam<i32> = FeatureParam {
    feature: &ANDROID_DESKTOP_ZOOM_SCALING,
    name: "monitor-zoom-scaling-factor",
    default: 120,
};

pub static TEXT_CLASSIFIER_TIMEOUT_MS: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_CLASSIFIER_TIMEOUT,
    name: "timeout_ms",
    default: 200,
};

pub static SUBFRAME_PROCESS_SHUTDOWN_DELAY_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &SUBFRAME_PROCESS_SHUTDOWN_DELAY,
    name: "delay_seconds",
    default: 10,
};

/// `kBtmTriggeringAction`.
pub static BTM_TRIGGERING_ACTION: EnumFeatureParam<BtmTriggeringAction> = EnumFeatureParam {
    feature: &BTM,
    name: "triggering_action",
    default: BtmTriggeringAction::Bounce,
    options: BTM_TRIGGERING_ACTION_OPTIONS,
};

/// `kMBIModeParam`. The default is `kLegacy`, which is the value when neither
/// `MBI_MODE_PER_RENDER_PROCESS_HOST` nor `MBI_MODE_PER_SITE_INSTANCE` is set.
pub static MBI_MODE_PARAM: EnumFeatureParam<MBIMode> = EnumFeatureParam {
    feature: &MBI_MODE,
    name: "mode",
    default: MBIMode::Legacy,
    options: MBI_MODE_TYPES,
};

/// `kPrefetchAheadOfImminentNavigationForceWaitNVSHeaderPolicy`.
pub static PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_FORCE_WAIT_NVS_HEADER_POLICY: EnumFeatureParam<
    PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy,
> = EnumFeatureParam {
    feature: &PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION,
    name: "force_wait_no_vary_search_header_policy",
    default: PrefetchAheadOfImminentNavigationForceWaitNvsHeaderPolicy::UseIfNoHint,
    options: PREFETCH_AHEAD_OF_IMMINENT_NAVIGATION_FORCE_WAIT_NVS_HEADER_POLICY_OPTIONS,
};

/// `kVideoCaptureServiceConfiguration`, the anonymous-namespace enum. The C++
/// `kDisabled` value is never returned, so it is not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VideoCaptureServiceConfiguration {
    EnabledForOutOfProcess,
    EnabledForBrowserProcess,
}

/// `GetVideoCaptureServiceConfiguration`. The C++ Android and iOS branches
/// return `kEnabledForBrowserProcess`; this port covers the Linux branch.
fn get_video_capture_service_configuration(
    features: &FeatureList,
) -> VideoCaptureServiceConfiguration {
    if features.is_enabled(&RUN_VIDEO_CAPTURE_SERVICE_IN_BROWSER_PROCESS) {
        VideoCaptureServiceConfiguration::EnabledForBrowserProcess
    } else {
        VideoCaptureServiceConfiguration::EnabledForOutOfProcess
    }
}

/// `IsVideoCaptureServiceEnabledForOutOfProcess`.
pub fn is_video_capture_service_enabled_for_out_of_process(features: &FeatureList) -> bool {
    get_video_capture_service_configuration(features)
        == VideoCaptureServiceConfiguration::EnabledForOutOfProcess
}

/// `IsVideoCaptureServiceEnabledForBrowserProcess`.
pub fn is_video_capture_service_enabled_for_browser_process(features: &FeatureList) -> bool {
    get_video_capture_service_configuration(features)
        == VideoCaptureServiceConfiguration::EnabledForBrowserProcess
}

/// `IsPushSubscriptionChangeEventEnabled`.
pub fn is_push_subscription_change_event_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_INVALIDATION)
        || features.is_enabled(&PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_RESUBSCRIBE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_names_and_defaults() {
        assert_eq!(DEBUG_TOP_CHROME_WEB_UI.name, "DebugTopChromeWebUI");
        assert!(!DEBUG_TOP_CHROME_WEB_UI.enabled_by_default);
        assert!(SUBFRAME_PROCESS_SHUTDOWN_DELAY.enabled_by_default);
    }

    #[test]
    fn parameter_defaults_without_overrides() {
        let features = FeatureList::default();
        assert_eq!(SUBFRAME_PROCESS_SHUTDOWN_DELAY_SECONDS.get(&features), 10);
        assert_eq!(BTM_GRACE_PERIOD.get(&features), TimeDelta::from_hours(1));
        assert_eq!(MBI_MODE_PARAM.get(&features), MBIMode::Legacy);
        assert_eq!(
            BTM_TRIGGERING_ACTION.get(&features),
            BtmTriggeringAction::Bounce
        );
    }

    #[test]
    fn enum_parameter_needs_its_feature_on() {
        let mut features = FeatureList::default();
        features.set_param(&MBI_MODE, "mode", "per_site_instance");
        assert_eq!(MBI_MODE_PARAM.get(&features), MBIMode::Legacy);
        features.set_enabled(&MBI_MODE, true);
        assert_eq!(
            MBI_MODE_PARAM.get(&features),
            MBIMode::EnabledPerSiteInstance
        );
    }

    #[test]
    fn video_capture_service_follows_its_feature() {
        let mut features = FeatureList::default();
        assert!(is_video_capture_service_enabled_for_out_of_process(
            &features
        ));
        assert!(!is_video_capture_service_enabled_for_browser_process(
            &features
        ));
        features.set_enabled(&RUN_VIDEO_CAPTURE_SERVICE_IN_BROWSER_PROCESS, true);
        assert!(!is_video_capture_service_enabled_for_out_of_process(
            &features
        ));
        assert!(is_video_capture_service_enabled_for_browser_process(
            &features
        ));
    }

    #[test]
    fn push_subscription_event_needs_either_feature() {
        // The resubscribe feature is on by default, the invalidation one is off.
        let mut features = FeatureList::default();
        assert!(is_push_subscription_change_event_enabled(&features));
        features.set_enabled(&PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_RESUBSCRIBE, false);
        assert!(!is_push_subscription_change_event_enabled(&features));
        features.set_enabled(&PUSH_SUBSCRIPTION_CHANGE_EVENT_ON_INVALIDATION, true);
        assert!(is_push_subscription_change_event_enabled(&features));
    }
}
