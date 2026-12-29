// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/features.{h,cc}`.
//!
//! Each `BASE_FEATURE` is a `const` `Feature` with the same default state, and
//! each `BASE_FEATURE_PARAM` is a `FeatureParam` whose parent is the feature
//! of the C++ code. A feature's name is its C++ identifier without the `k`
//! prefix, or the string that the C++ gives explicitly, as `base::Feature::name`
//! does. A parameter's name is the same, from its own identifier when the C++
//! gives no name. The defaults that depend on the platform are those of Linux
//! and ChromeOS.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kNetworkErrorLogging`.
pub const NETWORK_ERROR_LOGGING: Feature = Feature {
    name: "NetworkErrorLogging",
    enabled_by_default: true,
};
/// `kReporting`.
pub const REPORTING: Feature = Feature {
    name: "Reporting",
    enabled_by_default: true,
};
/// `kThrottleDelayable`.
pub const THROTTLE_DELAYABLE: Feature = Feature {
    name: "ThrottleDelayable",
    enabled_by_default: true,
};
/// `kDelayRequestsOnMultiplexedConnections`.
pub const DELAY_REQUESTS_ON_MULTIPLEXED_CONNECTIONS: Feature = Feature {
    name: "DelayRequestsOnMultiplexedConnections",
    enabled_by_default: true,
};
/// `kPauseBrowserInitiatedHeavyTrafficForP2P`.
pub const PAUSE_BROWSER_INITIATED_HEAVY_TRAFFIC_FOR_P2P: Feature = Feature {
    name: "PauseBrowserInitiatedHeavyTrafficForP2P",
    enabled_by_default: true,
};
/// `kProactivelyThrottleLowPriorityRequests`.
pub const PROACTIVELY_THROTTLE_LOW_PRIORITY_REQUESTS: Feature = Feature {
    name: "ProactivelyThrottleLowPriorityRequests",
    enabled_by_default: false,
};
/// `kCrossOriginOpenerPolicy`.
pub const CROSS_ORIGIN_OPENER_POLICY: Feature = Feature {
    name: "CrossOriginOpenerPolicy",
    enabled_by_default: true,
};
/// `kCrossOriginOpenerPolicyByDefault`.
pub const CROSS_ORIGIN_OPENER_POLICY_BY_DEFAULT: Feature = Feature {
    name: "CrossOriginOpenerPolicyByDefault",
    enabled_by_default: false,
};
/// `kCoopNoopenerAllowPopups`.
pub const COOP_NOOPENER_ALLOW_POPUPS: Feature = Feature {
    name: "CoopNoopenerAllowPopups",
    enabled_by_default: true,
};
/// `kSplitAuthCacheByNetworkIsolationKey`.
pub const SPLIT_AUTH_CACHE_BY_NETWORK_ISOLATION_KEY: Feature = Feature {
    name: "SplitAuthCacheByNetworkIsolationKey",
    enabled_by_default: false,
};
/// `kDnsOverHttpsUpgrade`. Enabled on Linux and ChromeOS.
pub const DNS_OVER_HTTPS_UPGRADE: Feature = Feature {
    name: "DnsOverHttpsUpgrade",
    enabled_by_default: true,
};
/// `kMaskedDomainList`.
pub const MASKED_DOMAIN_LIST: Feature = Feature {
    name: "MaskedDomainList",
    enabled_by_default: false,
};
/// `kMaskedDomainListExperimentalVersion`, a parameter of `kMaskedDomainList`.
pub const MASKED_DOMAIN_LIST_EXPERIMENTAL_VERSION: FeatureParam<&'static str> = FeatureParam {
    feature: &MASKED_DOMAIN_LIST,
    name: "MaskedDomainListExperimentalVersion",
    default: "",
};
/// `kSplitMaskedDomainList`, a parameter of `kMaskedDomainList`.
pub const SPLIT_MASKED_DOMAIN_LIST: FeatureParam<bool> = FeatureParam {
    feature: &MASKED_DOMAIN_LIST,
    name: "SplitMaskedDomainList",
    default: false,
};
/// `kOrbSniffersInRust`.
pub const ORB_SNIFFERS_IN_RUST: Feature = Feature {
    name: "OrbSniffersInRust",
    enabled_by_default: false,
};
/// `kAcceptCHFrame`.
pub const ACCEPT_CH_FRAME: Feature = Feature {
    name: "AcceptCHFrame",
    enabled_by_default: true,
};
/// `kOffloadAcceptCHFrameCheck`.
pub const OFFLOAD_ACCEPT_CH_FRAME_CHECK: Feature = Feature {
    name: "OffloadAcceptCHFrameCheck",
    enabled_by_default: false,
};
/// `kAcceptCHFrameOffloadNotAllowedHints`, a parameter of
/// `kOffloadAcceptCHFrameCheck`.
pub const ACCEPT_CH_FRAME_OFFLOAD_NOT_ALLOWED_HINTS: FeatureParam<bool> = FeatureParam {
    feature: &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
    name: "AcceptCHFrameOffloadNotAllowedHints",
    default: false,
};
/// `kAlwaysGenerateNotAllowedClientHints`, a parameter of
/// `kOffloadAcceptCHFrameCheck`.
pub const ALWAYS_GENERATE_NOT_ALLOWED_CLIENT_HINTS: FeatureParam<bool> = FeatureParam {
    feature: &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
    name: "AlwaysGenerateNotAllowedClientHints",
    default: false,
};
/// `kAcceptCHOffloadWithRedirect`, a parameter of `kOffloadAcceptCHFrameCheck`.
pub const ACCEPT_CH_OFFLOAD_WITH_REDIRECT: FeatureParam<bool> = FeatureParam {
    feature: &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
    name: "AcceptCHOffloadWithRedirect",
    default: false,
};
/// `kAcceptCHOffloadForSubframe`, a parameter of `kOffloadAcceptCHFrameCheck`.
pub const ACCEPT_CH_OFFLOAD_FOR_SUBFRAME: FeatureParam<bool> = FeatureParam {
    feature: &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
    name: "AcceptCHOffloadForSubframe",
    default: false,
};
/// `kCorsNonWildcardRequestHeadersSupport`.
pub const CORS_NON_WILDCARD_REQUEST_HEADERS_SUPPORT: Feature = Feature {
    name: "CorsNonWildcardRequestHeadersSupport",
    enabled_by_default: false,
};
/// `kDisallowInterventionInCorsSafelistedHeaders`.
pub const DISALLOW_INTERVENTION_IN_CORS_SAFELISTED_HEADERS: Feature = Feature {
    name: "DisallowInterventionInCorsSafelistedHeaders",
    enabled_by_default: true,
};
/// `kOmitCorsClientCert`.
pub const OMIT_CORS_CLIENT_CERT: Feature = Feature {
    name: "OmitCorsClientCert",
    enabled_by_default: false,
};
/// `kLocalNetworkAccessChecks`.
pub const LOCAL_NETWORK_ACCESS_CHECKS: Feature = Feature {
    name: "LocalNetworkAccessChecks",
    enabled_by_default: true,
};
/// `kLocalNetworkAccessChecksWarn`, a parameter of `kLocalNetworkAccessChecks`.
pub const LOCAL_NETWORK_ACCESS_CHECKS_WARN: FeatureParam<bool> = FeatureParam {
    feature: &LOCAL_NETWORK_ACCESS_CHECKS,
    name: "LocalNetworkAccessChecksWarn",
    default: false,
};
/// `kLocalNetworkAccessChecksWebRTC`.
pub const LOCAL_NETWORK_ACCESS_CHECKS_WEBRTC: Feature = Feature {
    name: "LocalNetworkAccessChecksWebRTC",
    enabled_by_default: false,
};
/// `kURLLoaderUseProvidedResponseBodyStream`.
pub const URL_LOADER_USE_PROVIDED_RESPONSE_BODY_STREAM: Feature = Feature {
    name: "URLLoaderUseProvidedResponseBodyStream",
    enabled_by_default: false,
};
/// `kLocalNetworkAccessChecksWebRTCLoopbackOnly`, a parameter of
/// `kLocalNetworkAccessChecksWebRTC`.
pub const LOCAL_NETWORK_ACCESS_CHECKS_WEBRTC_LOOPBACK_ONLY: FeatureParam<bool> = FeatureParam {
    feature: &LOCAL_NETWORK_ACCESS_CHECKS_WEBRTC,
    name: "LocalNetworkAccessChecksWebRTCLoopbackOnly",
    default: false,
};
/// `kLocalNetworkAccessChecksWebSockets`.
pub const LOCAL_NETWORK_ACCESS_CHECKS_WEBSOCKETS: Feature = Feature {
    name: "LocalNetworkAccessChecksWebSockets",
    enabled_by_default: true,
};
/// `kLocalNetworkAccessChecksWebTransport`.
pub const LOCAL_NETWORK_ACCESS_CHECKS_WEBTRANSPORT: Feature = Feature {
    name: "LocalNetworkAccessChecksWebTransport",
    enabled_by_default: true,
};
/// `kCookieIndicesHeader`.
pub const COOKIE_INDICES_HEADER: Feature = Feature {
    name: "CookieIndicesHeader",
    enabled_by_default: false,
};
/// `kCompressionDictionaryTransport`.
pub const COMPRESSION_DICTIONARY_TRANSPORT: Feature = Feature {
    name: "CompressionDictionaryTransport",
    enabled_by_default: true,
};
/// `kPreloadedDictionaryConditionalUse`.
pub const PRELOADED_DICTIONARY_CONDITIONAL_USE: Feature = Feature {
    name: "PreloadedDictionaryConditionalUse",
    enabled_by_default: false,
};
/// `kCompressionDictionaryTTL`.
pub const COMPRESSION_DICTIONARY_TTL: Feature = Feature {
    name: "CompressionDictionaryTTL",
    enabled_by_default: false,
};
/// `kIntegrityPolicyScript`.
pub const INTEGRITY_POLICY_SCRIPT: Feature = Feature {
    name: "IntegrityPolicyScript",
    enabled_by_default: true,
};
/// `kRendererSideContentDecoding`.
pub const RENDERER_SIDE_CONTENT_DECODING: Feature = Feature {
    name: "RendererSideContentDecoding",
    enabled_by_default: false,
};
/// `kRendererSideContentDecodingPipeSize`, a parameter of
/// `kRendererSideContentDecoding`.
pub const RENDERER_SIDE_CONTENT_DECODING_PIPE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &RENDERER_SIDE_CONTENT_DECODING,
    name: "RendererSideContentDecodingPipeSize",
    default: 0,
};
/// `kRendererSideContentDecodingForNavigation`, a parameter of
/// `kRendererSideContentDecoding`.
pub const RENDERER_SIDE_CONTENT_DECODING_FOR_NAVIGATION: FeatureParam<bool> = FeatureParam {
    feature: &RENDERER_SIDE_CONTENT_DECODING,
    name: "RendererSideContentDecodingForNavigation",
    default: true,
};
/// `kRendererSideContentDecodingForceMojoFailureForTesting`, a parameter of
/// `kRendererSideContentDecoding`.
pub const RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING: FeatureParam<bool> =
    FeatureParam {
        feature: &RENDERER_SIDE_CONTENT_DECODING,
        name: "RendererSideContentDecodingForceMojoFailureForTesting",
        default: false,
    };
/// `kDocumentIsolationPolicy`.
pub const DOCUMENT_ISOLATION_POLICY: Feature = Feature {
    name: "DocumentIsolationPolicy",
    enabled_by_default: true,
};
/// `kConnectionAllowlists`.
pub const CONNECTION_ALLOWLISTS: Feature = Feature {
    name: "ConnectionAllowlists",
    enabled_by_default: true,
};
/// `kNetworkContextPrefetch`.
pub const NETWORK_CONTEXT_PREFETCH: Feature = Feature {
    name: "NetworkContextPrefetch",
    enabled_by_default: false,
};
/// `kNetworkContextPrefetchUseMatches`.
pub const NETWORK_CONTEXT_PREFETCH_USE_MATCHES: Feature = Feature {
    name: "NetworkContextPrefetchUseMatches",
    enabled_by_default: false,
};
/// `kCloneDevToolsConnectionOnlyIfRequested`.
pub const CLONE_DEVTOOLS_CONNECTION_ONLY_IF_REQUESTED: Feature = Feature {
    name: "CloneDevToolsConnectionOnlyIfRequested",
    enabled_by_default: true,
};
/// `kDeprecateUnload`.
pub const DEPRECATE_UNLOAD: Feature = Feature {
    name: "DeprecateUnload",
    enabled_by_default: true,
};
/// `kDeprecateUnloadPercent`, a parameter of `kDeprecateUnload`.
pub const DEPRECATE_UNLOAD_PERCENT: FeatureParam<i32> = FeatureParam {
    feature: &DEPRECATE_UNLOAD,
    name: "rollout_percent",
    default: 100,
};
/// `kDeprecateUnloadByAllowList`.
pub const DEPRECATE_UNLOAD_BY_ALLOW_LIST: Feature = Feature {
    name: "DeprecateUnloadByAllowList",
    enabled_by_default: false,
};
/// `kDeprecateUnloadAllowlist`, a parameter of `kDeprecateUnloadByAllowList`.
pub const DEPRECATE_UNLOAD_ALLOWLIST: FeatureParam<&'static str> = FeatureParam {
    feature: &DEPRECATE_UNLOAD_BY_ALLOW_LIST,
    name: "allowlist",
    default: "",
};
/// `kDeprecateUnloadByBucket`.
pub const DEPRECATE_UNLOAD_BY_BUCKET: Feature = Feature {
    name: "DeprecateUnloadByBucket",
    enabled_by_default: true,
};
/// `kDeprecateUnloadBucket`, a parameter of `kDeprecateUnloadByBucket`.
pub const DEPRECATE_UNLOAD_BUCKET: FeatureParam<i32> = FeatureParam {
    feature: &DEPRECATE_UNLOAD_BY_BUCKET,
    name: "rollout_bucket",
    default: 0,
};
/// `kFrameTopHeader`.
pub const FRAME_TOP_HEADER: Feature = Feature {
    name: "FrameTopHeader",
    enabled_by_default: false,
};
/// `kFrameAncestorsHeader`.
pub const FRAME_ANCESTORS_HEADER: Feature = Feature {
    name: "FrameAncestorsHeader",
    enabled_by_default: false,
};
/// `kUpdateRequestForCorsRedirect`.
pub const UPDATE_REQUEST_FOR_CORS_REDIRECT: Feature = Feature {
    name: "UpdateRequestForCorsRedirect",
    enabled_by_default: true,
};
/// `kStripAuthorizationOnCrossOriginRedirect`.
pub const STRIP_AUTHORIZATION_ON_CROSS_ORIGIN_REDIRECT: Feature = Feature {
    name: "StripAuthorizationOnCrossOriginRedirect",
    enabled_by_default: true,
};
/// `kAvoidCorsURLLoaderRestartOnRedirect`.
pub const AVOID_CORS_URL_LOADER_RESTART_ON_REDIRECT: Feature = Feature {
    name: "AvoidCorsURLLoaderRestartOnRedirect",
    enabled_by_default: true,
};
/// `kAllowSameOriginCredentialsWithDisableWebSecurity`.
pub const ALLOW_SAME_ORIGIN_CREDENTIALS_WITH_DISABLE_WEB_SECURITY: Feature = Feature {
    name: "AllowSameOriginCredentialsWithDisableWebSecurity",
    enabled_by_default: true,
};
/// `kIncreaseCookieAccessCacheSize`.
pub const INCREASE_COOKIE_ACCESS_CACHE_SIZE: Feature = Feature {
    name: "IncreaseCookieAccessCacheSize",
    enabled_by_default: true,
};
/// `kCookieAccessCacheSize`, a parameter of `kIncreaseCookieAccessCacheSize`.
pub const COOKIE_ACCESS_CACHE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &INCREASE_COOKIE_ACCESS_CACHE_SIZE,
    name: "cookie-access-cache-size",
    default: 100,
};
/// `kPopulatePermissionsPolicyOnRequest`.
pub const POPULATE_PERMISSIONS_POLICY_ON_REQUEST: Feature = Feature {
    name: "PopulatePermissionsPolicyOnRequest",
    enabled_by_default: false,
};
/// `kStorageAccessHeadersRespectPermissionsPolicy`.
pub const STORAGE_ACCESS_HEADERS_RESPECT_PERMISSIONS_POLICY: Feature = Feature {
    name: "StorageAccessHeadersRespectPermissionsPolicy",
    enabled_by_default: true,
};
/// `kCSPScriptSrcV2`.
pub const CSP_SCRIPT_SRC_V2: Feature = Feature {
    name: "ScriptSrcV2",
    enabled_by_default: false,
};
/// `kCSPScriptSrcHashesInV1`.
pub const CSP_SCRIPT_SRC_HASHES_IN_V1: Feature = Feature {
    name: "ScriptSrcHashesV1",
    enabled_by_default: true,
};
/// `kCSPEmbeddedEnforcementTrustedTypes`.
pub const CSP_EMBEDDED_ENFORCEMENT_TRUSTED_TYPES: Feature = Feature {
    name: "CSPEmbeddedEnforcementTrustedTypes",
    enabled_by_default: false,
};
/// `kCacheSharingForPervasiveResources`.
pub const CACHE_SHARING_FOR_PERVASIVE_RESOURCES: Feature = Feature {
    name: "CacheSharingForPervasiveResources",
    enabled_by_default: true,
};
/// `kLazyPervasiveResourcePatterns`.
pub const LAZY_PERVASIVE_RESOURCE_PATTERNS: Feature = Feature {
    name: "LazyPervasiveResourcePatterns",
    enabled_by_default: false,
};
/// `kPervasiveSharedDictionaries`.
pub const PERVASIVE_SHARED_DICTIONARIES: Feature = Feature {
    name: "PervasiveSharedDictionaries",
    enabled_by_default: true,
};
/// `kSendSameSiteLaxForFedCM`.
pub const SEND_SAME_SITE_LAX_FOR_FEDCM: Feature = Feature {
    name: "SendSameSiteLaxForFedCM",
    enabled_by_default: false,
};
/// `kSharedDictionaryCache`.
pub const SHARED_DICTIONARY_CACHE: Feature = Feature {
    name: "SharedDictionaryCache",
    enabled_by_default: true,
};
/// `kSharedDictionaryCacheSize`, a parameter of `kSharedDictionaryCache`.
pub const SHARED_DICTIONARY_CACHE_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &SHARED_DICTIONARY_CACHE,
    name: "cache_size",
    default: 2,
};
/// `kSharedDictionaryCacheMaxSizeBytes`, a parameter of
/// `kSharedDictionaryCache`.
pub const SHARED_DICTIONARY_CACHE_MAX_SIZE_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &SHARED_DICTIONARY_CACHE,
    name: "max_size",
    default: 1_000_000,
};
/// `kCompressionDictionaryLimitEarlyMatching`.
pub const COMPRESSION_DICTIONARY_LIMIT_EARLY_MATCHING: Feature = Feature {
    name: "CompressionDictionaryLimitEarlyMatching",
    enabled_by_default: true,
};
/// `kNetworkServiceTaskScheduler`.
pub const NETWORK_SERVICE_TASK_SCHEDULER: Feature = Feature {
    name: "NetworkServiceTaskScheduler",
    enabled_by_default: true,
};
/// `kNetworkServiceTaskSchedulerResourceScheduler`, a parameter of
/// `kNetworkServiceTaskScheduler`.
pub const NETWORK_SERVICE_TASK_SCHEDULER_RESOURCE_SCHEDULER: FeatureParam<bool> = FeatureParam {
    feature: &NETWORK_SERVICE_TASK_SCHEDULER,
    name: "resource_scheduler",
    default: true,
};
/// `kNetworkServiceTaskSchedulerURLLoader`, a parameter of
/// `kNetworkServiceTaskScheduler`.
pub const NETWORK_SERVICE_TASK_SCHEDULER_URL_LOADER: FeatureParam<bool> = FeatureParam {
    feature: &NETWORK_SERVICE_TASK_SCHEDULER,
    name: "url_loader",
    default: true,
};
/// `kUseUnexportableKeyServiceInBrowserProcess`.
pub const USE_UNEXPORTABLE_KEY_SERVICE_IN_BROWSER_PROCESS: Feature = Feature {
    name: "UseUnexportableKeyServiceInBrowserProcess",
    enabled_by_default: true,
};
/// `kBypassRequestForbiddenHeadersCheck`.
pub const BYPASS_REQUEST_FORBIDDEN_HEADERS_CHECK: Feature = Feature {
    name: "BypassRequestForbiddenHeadersCheck",
    enabled_by_default: true,
};
/// `kBlockInvalidOriginHeaderModificationOnRedirect`.
pub const BLOCK_INVALID_ORIGIN_HEADER_MODIFICATION_ON_REDIRECT: Feature = Feature {
    name: "BlockInvalidOriginHeaderModificationOnRedirect",
    enabled_by_default: true,
};
/// `kBlockInvalidOriginHeader`.
pub const BLOCK_INVALID_ORIGIN_HEADER: Feature = Feature {
    name: "BlockInvalidOriginHeader",
    enabled_by_default: true,
};
/// `kBlockSecurityHeaderRemovalOnRedirect`.
pub const BLOCK_SECURITY_HEADER_REMOVAL_ON_REDIRECT: Feature = Feature {
    name: "BlockSecurityHeaderRemovalOnRedirect",
    enabled_by_default: true,
};
/// `kServiceWorkerSyntheticResponseHeaderCheck`.
pub const SERVICE_WORKER_SYNTHETIC_RESPONSE_HEADER_CHECK: Feature = Feature {
    name: "ServiceWorkerSyntheticResponseHeaderCheck",
    enabled_by_default: false,
};
/// `kServiceWorkerSyntheticResponseIgnoredHeaders`, a parameter of
/// `kServiceWorkerSyntheticResponseHeaderCheck`.
pub const SERVICE_WORKER_SYNTHETIC_RESPONSE_IGNORED_HEADERS: FeatureParam<&'static str> =
    FeatureParam {
        feature: &SERVICE_WORKER_SYNTHETIC_RESPONSE_HEADER_CHECK,
        name: "ignored_headers",
        default: "date,alt-svc,p3p,strict-transport-security",
    };
/// `kServiceWorkerSyntheticResponseReportInconsistentHeader`, a parameter of
/// `kServiceWorkerSyntheticResponseHeaderCheck`.
pub const SERVICE_WORKER_SYNTHETIC_RESPONSE_REPORT_INCONSISTENT_HEADER: FeatureParam<bool> =
    FeatureParam {
        feature: &SERVICE_WORKER_SYNTHETIC_RESPONSE_HEADER_CHECK,
        name: "report_inconsistent_header",
        default: false,
    };
/// `kAllowUnsafeRedirectSchemesForManualMode`.
pub const ALLOW_UNSAFE_REDIRECT_SCHEMES_FOR_MANUAL_MODE: Feature = Feature {
    name: "AllowUnsafeRedirectSchemesForManualMode",
    enabled_by_default: false,
};
/// `kDurableMessages`.
pub const DURABLE_MESSAGES: Feature = Feature {
    name: "DurableMessages",
    enabled_by_default: true,
};
/// `kDurableMessagesGlobalBufferSize`, a parameter of `kDurableMessages`. The
/// default is `base::MiB(350).InBytes()`.
pub const DURABLE_MESSAGES_GLOBAL_BUFFER_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DURABLE_MESSAGES,
    name: "max_global_buffer_size",
    default: 350 * 1024 * 1024,
};
/// `kReportingApiEnableVariationsHeaders`.
pub const REPORTING_API_ENABLE_VARIATIONS_HEADERS: Feature = Feature {
    name: "ReportingApiEnableVariationsHeaders",
    enabled_by_default: true,
};
/// `kNetworkContextDirectReceiver`.
pub const NETWORK_CONTEXT_DIRECT_RECEIVER: Feature = Feature {
    name: "NetworkContextDirectReceiver",
    enabled_by_default: false,
};

/// `ShouldBindNetworkContextDirectReceiver()`. The C++ asks `mojo` whether
/// direct receivers are supported and `base::CurrentIOThread` whether the
/// current thread is the IO thread. Both answers are passed in, because this
/// crate does not know the thread. The feature state comes from `features`.
pub fn should_bind_network_context_direct_receiver(
    features: &FeatureList,
    direct_receiver_supported: bool,
    io_thread_is_current: bool,
) -> bool {
    direct_receiver_supported
        && io_thread_is_current
        && features.is_enabled(&NETWORK_CONTEXT_DIRECT_RECEIVER)
}

/// `kCreateNetworkContextNonBlocking`.
pub const CREATE_NETWORK_CONTEXT_NON_BLOCKING: Feature = Feature {
    name: "CreateNetworkContextNonBlocking",
    enabled_by_default: false,
};
/// `kDelayInitialDohProbeTimeout`.
pub const DELAY_INITIAL_DOH_PROBE_TIMEOUT: Feature = Feature {
    name: "DelayInitialDohProbeTimeout",
    enabled_by_default: true,
};
/// `kDelayInitialDohProbeTimeoutParam`, a parameter of
/// `kDelayInitialDohProbeTimeout`.
pub const DELAY_INITIAL_DOH_PROBE_TIMEOUT_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &DELAY_INITIAL_DOH_PROBE_TIMEOUT,
    name: "initial_doh_probe_timeout",
    default: TimeDelta::from_secs(5),
};
/// `kDirectSocketsUdpSendRequireMulticastPermissionPolicy`.
pub const DIRECT_SOCKETS_UDP_SEND_REQUIRE_MULTICAST_PERMISSION_POLICY: Feature = Feature {
    name: "DirectSocketsUdpSendRequireMulticastPermissionPolicy",
    enabled_by_default: true,
};
/// `kBrowserInitiatedFileUploadValidation`.
pub const BROWSER_INITIATED_FILE_UPLOAD_VALIDATION: Feature = Feature {
    name: "BrowserInitiatedFileUploadValidation",
    enabled_by_default: true,
};
/// `kBindURLLoaderFactoryToHighPriorityTaskRunner`.
pub const BIND_URL_LOADER_FACTORY_TO_HIGH_PRIORITY_TASK_RUNNER: Feature = Feature {
    name: "BindURLLoaderFactoryToHighPriorityTaskRunner",
    enabled_by_default: false,
};
/// `kBindRestrictedCookieManagerToHighPriorityTaskRunner`.
pub const BIND_RESTRICTED_COOKIE_MANAGER_TO_HIGH_PRIORITY_TASK_RUNNER: Feature = Feature {
    name: "BindRestrictedCookieManagerToHighPriorityTaskRunner",
    enabled_by_default: false,
};
/// `kEnforceIsolatedWorldOriginLock`.
pub const ENFORCE_ISOLATED_WORLD_ORIGIN_LOCK: Feature = Feature {
    name: "EnforceIsolatedWorldOriginLock",
    enabled_by_default: true,
};
/// `kForwardProxyAuthWithoutPrompt`.
pub const FORWARD_PROXY_AUTH_WITHOUT_PROMPT: Feature = Feature {
    name: "ForwardProxyAuthWithoutPrompt",
    enabled_by_default: true,
};
/// `kPrewarmCryptbase`. Only has an effect on Windows.
pub const PREWARM_CRYPTBASE: Feature = Feature {
    name: "PrewarmCryptbase",
    enabled_by_default: true,
};
/// `kRateLimitProxyConfigPolls`.
pub const RATE_LIMIT_PROXY_CONFIG_POLLS: Feature = Feature {
    name: "RateLimitProxyConfigPolls",
    enabled_by_default: false,
};
/// `kRateLimitProxyConfigPollsInterval`, a parameter of
/// `kRateLimitProxyConfigPolls`.
pub const RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &RATE_LIMIT_PROXY_CONFIG_POLLS,
    name: "RateLimitProxyConfigPollsInterval",
    default: TimeDelta::from_secs(1),
};
/// `kDnsHostMappingExperiment`.
pub const DNS_HOST_MAPPING_EXPERIMENT: Feature = Feature {
    name: "DnsHostMappingExperiment",
    enabled_by_default: false,
};
/// `kDnsHostMappingExperimentRules`, a parameter of
/// `kDnsHostMappingExperiment`.
pub const DNS_HOST_MAPPING_EXPERIMENT_RULES: FeatureParam<&'static str> = FeatureParam {
    feature: &DNS_HOST_MAPPING_EXPERIMENT,
    name: "rules",
    default: "",
};
/// `kSocketLayerNetworkThrottling`.
pub const SOCKET_LAYER_NETWORK_THROTTLING: Feature = Feature {
    name: "SocketLayerNetworkThrottling",
    enabled_by_default: false,
};
/// `kClearPartitionedCookiesOnExitByTopLevelSite`.
pub const CLEAR_PARTITIONED_COOKIES_ON_EXIT_BY_TOP_LEVEL_SITE: Feature = Feature {
    name: "ClearPartitionedCookiesOnExitByTopLevelSite",
    enabled_by_default: true,
};
/// `kEnforceStorageAccessApiRestrictions`.
pub const ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS: Feature = Feature {
    name: "EnforceStorageAccessApiRestrictions",
    enabled_by_default: true,
};
/// `kStageNetToMojoBuffer`.
pub const STAGE_NET_TO_MOJO_BUFFER: Feature = Feature {
    name: "StageNetToMojoBuffer",
    enabled_by_default: true,
};
/// `kMole`.
pub const MOLE: Feature = Feature {
    name: "Mole",
    enabled_by_default: false,
};
/// `kMoleLockInDuration`, a parameter of `kMole`. The default is 60 days.
pub const MOLE_LOCK_IN_DURATION: FeatureParam<TimeDelta> = FeatureParam {
    feature: &MOLE,
    name: "lock_in_duration",
    default: TimeDelta::from_days(60),
};
/// `kMoleMaxModeratorsPerSite`, a parameter of `kMole`.
pub const MOLE_MAX_MODERATORS_PER_SITE: FeatureParam<i32> = FeatureParam {
    feature: &MOLE,
    name: "max_moderators_per_site",
    default: 1,
};
/// `kMolePresentationCooldownWindow`, a parameter of `kMole`. The default is
/// 48 hours.
pub const MOLE_PRESENTATION_COOLDOWN_WINDOW: FeatureParam<TimeDelta> = FeatureParam {
    feature: &MOLE,
    name: "presentation_cooldown_window",
    default: TimeDelta::from_hours(48),
};
/// `kMoleMaxPresentationsPerSiteWindow`, a parameter of `kMole`.
pub const MOLE_MAX_PRESENTATIONS_PER_SITE_WINDOW: FeatureParam<i32> = FeatureParam {
    feature: &MOLE,
    name: "max_presentations_per_site_window",
    default: 2,
};
/// `kDevToolsNetworkEventsInBrowser`.
pub const DEVTOOLS_NETWORK_EVENTS_IN_BROWSER: Feature = Feature {
    name: "DevToolsNetworkEventsInBrowser",
    enabled_by_default: false,
};
/// `kFastPathUniformLegacyCookieSettings`.
pub const FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS: Feature = Feature {
    name: "FastPathUniformLegacyCookieSettings",
    enabled_by_default: false,
};
