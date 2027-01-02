// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/extension_features.{h,cc}`: the feature flags of
//! the `extensions_features` namespace and their parameters.
//!
//! The C++ reads the global `base::FeatureList`. Here the state is passed in as
//! a [`FeatureList`]. Each `BASE_FEATURE` is a [`Feature`] static with the C++
//! name and default, without the leading `k`. Each `base::FeatureParam` is a
//! [`FeatureParam`] or an [`EnumFeatureParam`] with the C++ parameter name and
//! default.
//!
//! Where the C++ default depends on the platform, the value for Linux is used,
//! and the ChromeOS value is given as a second feature where it differs:
//! `WEBSTORE_HOSTED_APP` and `WEBSTORE_HOSTED_APP_CHROMEOS`. For the Google
//! Chrome branding flags, the default of a build without Google Chrome branding
//! is used.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kGlicOpenNewTabDispositionParam` values: `GlicOpenNewTabDisposition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicOpenNewTabDisposition {
    /// Always open in foreground.
    Foreground,
    /// Always open in background.
    Background,
    /// Open in foreground if user has not consented.
    ForegroundIfNotConsented,
}

/// `kGlicOpenNewTabDispositionForeground`.
pub const GLIC_OPEN_NEW_TAB_DISPOSITION_FOREGROUND: &str = "foreground";
/// `kGlicOpenNewTabDispositionBackground`.
pub const GLIC_OPEN_NEW_TAB_DISPOSITION_BACKGROUND: &str = "background";
/// `kGlicOpenNewTabDispositionForegroundIfNotConsented`.
pub const GLIC_OPEN_NEW_TAB_DISPOSITION_FOREGROUND_IF_NOT_CONSENTED: &str =
    "foreground_if_not_consented";

/// `kGlicOpenNewTabDispositionOptions`.
pub static GLIC_OPEN_NEW_TAB_DISPOSITION_OPTIONS: &[(&str, GlicOpenNewTabDisposition)] = &[
    (
        GLIC_OPEN_NEW_TAB_DISPOSITION_FOREGROUND,
        GlicOpenNewTabDisposition::Foreground,
    ),
    (
        GLIC_OPEN_NEW_TAB_DISPOSITION_BACKGROUND,
        GlicOpenNewTabDisposition::Background,
    ),
    (
        GLIC_OPEN_NEW_TAB_DISPOSITION_FOREGROUND_IF_NOT_CONSENTED,
        GlicOpenNewTabDisposition::ForegroundIfNotConsented,
    ),
];

// Features that the C++ declares with a platform `#if` in their default.

/// `kCWSReviewPromptingNativeUI`: enabled outside Android. Linux value.
pub static CWS_REVIEW_PROMPTING_NATIVE_UI: Feature = Feature {
    name: "CWSReviewPromptingNativeUI",
    enabled_by_default: true,
};

/// `kExtensionsMenuAccessControl`: enabled on Android only. Linux value.
pub static EXTENSIONS_MENU_ACCESS_CONTROL: Feature = Feature {
    name: "ExtensionsMenuAccessControl",
    enabled_by_default: false,
};

/// `kWebstoreHostedApp` on Linux and the other systems: disabled.
pub static WEBSTORE_HOSTED_APP: Feature = Feature {
    name: "WebstoreHostedApp",
    enabled_by_default: false,
};

/// `kWebstoreHostedApp` on ChromeOS: enabled.
pub static WEBSTORE_HOSTED_APP_CHROMEOS: Feature = Feature {
    name: "WebstoreHostedApp",
    enabled_by_default: true,
};

/// `kDisableDisableExtensionsExceptCommandLineSwitch`: enabled only in Google
/// Chrome branding, outside ChromeOS. The value for a build without that
/// branding.
pub static DISABLE_DISABLE_EXTENSIONS_EXCEPT_COMMAND_LINE_SWITCH: Feature = Feature {
    name: "DisableDisableExtensionsExceptCommandLineSwitch",
    enabled_by_default: false,
};

/// `kDisableExtensionsOnChromeUrlsSwitch`: enabled only in Google Chrome
/// branding, outside ChromeOS and desktop Android. The value for a build
/// without that branding.
pub static DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH: Feature = Feature {
    name: "DisableExtensionsOnChromeUrlsSwitch",
    enabled_by_default: false,
};

pub static API_TABS_SPLIT_VIEW: Feature = Feature {
    name: "ApiTabsSplitView",
    enabled_by_default: true,
};

pub static API_CONTENT_SETTINGS_CLIPBOARD: Feature = Feature {
    name: "ApiContentSettingsClipboard",
    enabled_by_default: true,
};

pub static API_ENTERPRISE_KIOSK_INPUT: Feature = Feature {
    name: "ApiEnterpriseKioskInput",
    enabled_by_default: true,
};

pub static API_MIME_HANDLER: Feature = Feature {
    name: "ApiMimeHandler",
    enabled_by_default: true,
};

pub static API_RUNTIME_ACTION_DATA: Feature = Feature {
    name: "ApiRuntimeActionData",
    enabled_by_default: false,
};

pub static API_ODFS_CONFIG_PRIVATE: Feature = Feature {
    name: "ApiOdfsConfigPrivate",
    enabled_by_default: true,
};

pub static API_CONTEXTUAL_TASKS_PRIVATE: Feature = Feature {
    name: "ApiContextualTasksPrivate",
    enabled_by_default: false,
};

pub static API_CONTEXTUAL_TASKS_PRIVATE_ABA: Feature = Feature {
    name: "ApiContextualTasksPrivateAba",
    enabled_by_default: false,
};

pub static API_APC_PRIVATE_FOR_TESTING: Feature = Feature {
    name: "ApiApcPrivateForTesting",
    enabled_by_default: false,
};

pub static API_GLIC_PRIVATE: Feature = Feature {
    name: "ApiGlicPrivate",
    enabled_by_default: true,
};

pub static API_GLIC_PRIVATE_TAB_SHARING: Feature = Feature {
    name: "ApiGlicPrivateTabSharing",
    enabled_by_default: false,
};

pub static API_ENTERPRISE_REPORTING_PRIVATE_ON_DATA_MASKING_RULES_TRIGGERED: Feature = Feature {
    name: "ApiEnterpriseReportingPrivateOnDataMaskingRulesTriggered",
    enabled_by_default: true,
};

pub static API_ENTERPRISE_REPORTING_PRIVATE_REPORT_FORCE_SAVE_TO_CLOUD_EVENT_HANDLED: Feature =
    Feature {
        name: "ApiEnterpriseReportingPrivateReportForceSaveToCloudEventHandled",
        enabled_by_default: false,
    };

pub static API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE: Feature = Feature {
    name: "ApiGlicAccessFromGoogleWebpage",
    enabled_by_default: false,
};

pub static API_GLIC_ACCESS_FROM_PROMOTION_PAGE: Feature = Feature {
    name: "ApiGlicAccessFromPromotionPage",
    enabled_by_default: true,
};

pub static API_GLIC_ACCESS_FROM_WEB_CONTINUITY: Feature = Feature {
    name: "ApiGlicAccessFromWebContinuity",
    enabled_by_default: true,
};

pub static API_ENTERPRISE_WEBRTC: Feature = Feature {
    name: "ApiEnterpriseWebrtc",
    enabled_by_default: false,
};

pub static API_PROXY_OVERRIDE_RULES_PRIVATE: Feature = Feature {
    name: "ApiProxyOverrideRulesPrivate",
    enabled_by_default: true,
};

pub static API_RUNTIME_GET_PLATFORM_INFO_NA_CL_ARCH: Feature = Feature {
    name: "ApiRuntimeGetPlatformInfoNaClArch",
    enabled_by_default: true,
};

pub static API_RUNTIME_GET_DOCUMENT_ID: Feature = Feature {
    name: "ApiRuntimeGetDocumentId",
    enabled_by_default: false,
};

pub static WEB_REQUEST_SECURITY_INFO: Feature = Feature {
    name: "WebRequestSecurityInfo",
    enabled_by_default: false,
};

pub static API_DESKTOP_ANDROID_NATIVE_MESSAGING: Feature = Feature {
    name: "ApiDesktopAndroidNativeMessaging",
    enabled_by_default: true,
};

pub static API_DESKTOP_ANDROID_NATIVE_MESSAGING_BYPASS_EXTENSION_ALLOWLIST: Feature = Feature {
    name: "ApiDesktopAndroidNativeMessagingBypassExtensionAllowlist",
    enabled_by_default: true,
};

pub static API_SIDEBAR: Feature = Feature {
    name: "ApiSidebar",
    enabled_by_default: false,
};

pub static API_AGENT: Feature = Feature {
    name: "ApiAgent",
    enabled_by_default: false,
};

pub static API_AGENT_PROVIDER: Feature = Feature {
    name: "ApiAgentProvider",
    enabled_by_default: false,
};

pub static AVOID_CLONE_MUTABLE_EXTENSION_FUNCTION_ARGS: Feature = Feature {
    name: "AvoidCloneMutableExtensionFunctionArgs",
    enabled_by_default: false,
};

pub static EXTENSION_INSTALL_SITE_ACCESS_OPTIONS: Feature = Feature {
    name: "ExtensionInstallSiteAccessOptions",
    enabled_by_default: false,
};

pub static BACK_FORWARD_CACHE_FOR_COMPONENT_EXTENSION_FRAMES: Feature = Feature {
    name: "BackForwardCacheForComponentExtensionFrames",
    enabled_by_default: false,
};

pub static BLOCK_BACKGROUND_CONTENTS_OFF_EXTENT_NAVIGATION: Feature = Feature {
    name: "BlockBackgroundContentsOffExtentNavigation",
    enabled_by_default: true,
};

pub static CHECKING_NO_EXTENSION_ID_IN_EXTENSION_IPCS: Feature = Feature {
    name: "EMF_NO_EXTENSION_ID_FOR_EXTENSION_SOURCE",
    enabled_by_default: true,
};

pub static COMPONENT_EXTENSION_ALLOW_WORKER_CHROME_RESOURCES: Feature = Feature {
    name: "ComponentExtensionAllowWorkerChromeResources",
    enabled_by_default: true,
};

pub static CRX_INSTALLER_VERIFY_RELOADED_MANIFEST: Feature = Feature {
    name: "CrxInstallerVerifyReloadedManifest",
    enabled_by_default: true,
};

pub static DECLARATIVE_NET_REQUEST_RESTRICT_RESPONSE_HEADER_VALUE_MATCHING: Feature = Feature {
    name: "DeclarativeNetRequestRestrictResponseHeaderValueMatching",
    enabled_by_default: true,
};

pub static DEFER_EXTENSION_SERVICE_WORKER_STARTUP: Feature = Feature {
    name: "DeferExtensionServiceWorkerStartup",
    enabled_by_default: false,
};

pub static ENABLE_WEB_HID_IN_WEB_VIEW: Feature = Feature {
    name: "EnableWebHidInWebView",
    enabled_by_default: true,
};

pub static EXTENSION_AUTO_REJECT_INCOGNITO_CONNECTABILITY: Feature = Feature {
    name: "ExtensionAutoRejectIncognitoConnectability",
    enabled_by_default: true,
};

pub static EXTENSION_ASYNC_LISTENER_REGISTRATION: Feature = Feature {
    name: "ExtensionAsyncListenerRegistration",
    enabled_by_default: true,
};

pub static EXTENSION_DEBUGGER_STRICT_POLICY_RESTRICTIONS: Feature = Feature {
    name: "ExtensionDebuggerStrictPolicyRestrictions",
    enabled_by_default: false,
};

pub static EXTENSION_DOWNLOADER_PUBLISHER_PROOF_BY_UPDATE_URL: Feature = Feature {
    name: "ExtensionDownloaderPublisherProofByUpdateUrl",
    enabled_by_default: true,
};

pub static EXTENSION_GET_DYNAMIC_RULES_OFF_THREAD: Feature = Feature {
    name: "ExtensionGetDynamicRulesOffThread",
    enabled_by_default: false,
};

pub static EXTENSION_LOCALIZATION_GUID: Feature = Feature {
    name: "ExtensionLocalizationGuid",
    enabled_by_default: true,
};

pub static EXTENSION_ICON_VARIANTS: Feature = Feature {
    name: "ExtensionIconVariants",
    enabled_by_default: false,
};

pub static EXTENSION_ISOLATED_MODE_SETTINGS: Feature = Feature {
    name: "ExtensionIsolatedModeSettings",
    enabled_by_default: false,
};

pub static EXTENSIONS_BACKGROUND_COMPILATION: Feature = Feature {
    name: "ExtensionsBackgroundCompilation",
    enabled_by_default: false,
};

pub static EXTENSION_OPEN_TAB_SET_INITIATOR_ORIGIN: Feature = Feature {
    name: "ExtensionOpenTabSetInitiatorOrigin",
    enabled_by_default: true,
};

pub static EXTENSION_PROTOCOL_HANDLERS: Feature = Feature {
    name: "ExtensionProtocolHandlers",
    enabled_by_default: true,
};

pub static EXTENSION_STORAGE_GET_OFF_THREAD: Feature = Feature {
    name: "ExtensionStorageGetOffThread",
    enabled_by_default: false,
};

pub static EXTENSION_TAB_CONTEXT_MENU: Feature = Feature {
    name: "ExtensionTabContextMenu",
    enabled_by_default: true,
};

pub static EXTENSIONS_MENU_ACCESS_CONTROL_WITH_PERMITTED_SITES: Feature = Feature {
    name: "ExtensionsMenuAccessControlWithPermittedSitesName",
    enabled_by_default: false,
};

pub static EXTENSIONS_SERVICE_WORKER_START_RETRY: Feature = Feature {
    name: "ExtensionsServiceWorkerStartRetry",
    enabled_by_default: true,
};

pub static EXTENSIONS_TOOLBAR_ZERO_STATE: Feature = Feature {
    name: "ExtensionsToolbarZeroState",
    enabled_by_default: false,
};

pub static FORCE_WEB_REQUEST_PROXY_FOR_TEST: Feature = Feature {
    name: "ForceWebRequestProxyForTest",
    enabled_by_default: false,
};

pub static INITIAL_WEB_UI_WITHOUT_EXTENSIONS: Feature = Feature {
    name: "InitialWebUIWithoutExtensions",
    enabled_by_default: false,
};

pub static LAUNCH_WINDOWS_NATIVE_HOSTS_DIRECTLY: Feature = Feature {
    name: "LaunchWindowsNativeHostsDirectly",
    enabled_by_default: false,
};

pub static RESTRICT_SCRIPT_INJECTION_IN_MIME_HANDLER_HOST_DOCUMENT: Feature = Feature {
    name: "RestrictScriptInjectionInMimeHandlerHostDocument",
    enabled_by_default: false,
};

pub static SAFE_BROWSING_CRX_ALLOWLIST_AUTO_DISABLE: Feature = Feature {
    name: "SafeBrowsingCrxAllowlistAutoDisable",
    enabled_by_default: false,
};

pub static WEB_REQUEST_PROXY_MOVE_RESPONSE: Feature = Feature {
    name: "WebRequestProxyMoveResponse",
    enabled_by_default: false,
};

pub static WEB_REQUEST_PROXY_NAVIGATION_RESPONSE_TASK_RUNNER: Feature = Feature {
    name: "WebRequestProxyNavigationResponseTaskRunner",
    enabled_by_default: false,
};

pub static DECLARATIVE_NET_REQUEST_SAFE_RULE_LIMITS: Feature = Feature {
    name: "DeclarativeNetRequestSafeDynamicRules",
    enabled_by_default: true,
};

pub static EXPERIMENTAL_OMNIBOX_LABS: Feature = Feature {
    name: "ExperimentalOmniboxLabs",
    enabled_by_default: false,
};

pub static DECLARATIVE_NET_REQUEST_RESPONSE_HEADER_MATCHING: Feature = Feature {
    name: "DeclarativeNetRequestResponseHeaderMatching",
    enabled_by_default: true,
};

pub static INCLUDE_JS_CALL_STACK_IN_EXTENSION_API_REQUEST: Feature = Feature {
    name: "IncludeJSCallStackInExtensionApiRequest",
    enabled_by_default: true,
};

pub static USE_NEW_SERVICE_WORKER_TASK_QUEUE: Feature = Feature {
    name: "UseNewServiceWorkerTaskQueue",
    enabled_by_default: false,
};

pub static DECLARATIVE_NET_REQUEST_HEADER_SUBSTITUTION: Feature = Feature {
    name: "DeclarativeNetRequestHeaderSubstitution",
    enabled_by_default: false,
};

pub static ENTERPRISE_EXTENSION_DOM_ACTIVITY_TELEMETRY: Feature = Feature {
    name: "EnterpriseExtensionDOMActivityTelemetry",
    enabled_by_default: true,
};

pub static DEBUGGER_API_RESTRICTED_TO_DEV_MODE: Feature = Feature {
    name: "DebuggerAPIRestrictedToDevMode",
    enabled_by_default: false,
};

pub static EXTENSION_BROWSER_NAMESPACE_ON_WEB_PAGES: Feature = Feature {
    name: "ExtensionBrowserNamespaceOnWebPages",
    enabled_by_default: false,
};

pub static EXTENSION_CONTENT_VERIFICATION_USES_EXTENSION_ROOT: Feature = Feature {
    name: "ExtensionContentVerificationUsesExtensionRoot",
    enabled_by_default: true,
};

pub static EXTENSION_CONTENT_VERIFICATION_REPORTS_MISSING_MANIFEST: Feature = Feature {
    name: "ExtensionContentVerificationReportsMissingManifest",
    enabled_by_default: true,
};

pub static ENABLE_SHOULD_SHOW_PROMOTION: Feature = Feature {
    name: "EnableShouldShowPromotion",
    enabled_by_default: true,
};

pub static SEARCH_ENGINE_EXPLICIT_CHOICE_DIALOG: Feature = Feature {
    name: "SearchEngineExplicitChoiceDialog",
    enabled_by_default: false,
};

pub static SEARCH_ENGINE_UNCONDITIONAL_DIALOG: Feature = Feature {
    name: "SearchEngineUnconditionalDialog",
    enabled_by_default: false,
};

pub static SHARE_EVENT_ARGS_ON_DISPATCH: Feature = Feature {
    name: "ShareEventArgsOnDispatch",
    enabled_by_default: false,
};

pub static OPTIMIZE_WEB_REQUEST_PROXY: Feature = Feature {
    name: "OptimizeWebRequestProxy",
    enabled_by_default: true,
};

pub static USE_SHA256_FOR_EXTENSION_HASHES: Feature = Feature {
    name: "UseSha256ForExtensionHashes",
    enabled_by_default: false,
};

pub static RESTRICT_GENERATED_PATHS_IN_WEB_ACCESSIBLE_RESOURCES: Feature = Feature {
    name: "RestrictGeneratedPathsInWebAccessibleResources",
    enabled_by_default: true,
};

pub static RESTRICT_MESSAGING_RECEIVER_FRAMES_TO_EXTENSION_PROCESSES: Feature = Feature {
    name: "RestrictMessagingReceiverFramesToExtensionProcesses",
    enabled_by_default: true,
};

// Feature parameters.

/// `kGlicTabSharingUploadGrpcUrlParam`.
pub static GLIC_TAB_SHARING_UPLOAD_GRPC_URL_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &API_GLIC_PRIVATE_TAB_SHARING,
    name: "upload_grpc_url",
    default:
        "https://geminiweb-pa.googleapis.com/$rpc/assistant.lamda.bard.GeminiWebService/ProcessFile",
};

/// `kGlicTabSharingUploadScottyUrlParam`.
pub static GLIC_TAB_SHARING_UPLOAD_SCOTTY_URL_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &API_GLIC_PRIVATE_TAB_SHARING,
    name: "upload_scotty_url",
    default: "https://push.clients6.google.com/upload/",
};

/// `kGlicTabSharingSkipProcessFileParam`.
pub static GLIC_TAB_SHARING_SKIP_PROCESS_FILE_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &API_GLIC_PRIVATE_TAB_SHARING,
    name: "skip_process_file",
    default: false,
};

/// `kGlicTabSharingDisableContextSharingListParam`.
pub static GLIC_TAB_SHARING_DISABLE_CONTEXT_SHARING_LIST_PARAM: FeatureParam<&'static str> =
    FeatureParam {
        feature: &API_GLIC_PRIVATE_TAB_SHARING,
        name: "disable_context_sharing_list",
        default: "",
    };

/// `kProdPromptEndpointUrlParam`.
pub static PROD_PROMPT_ENDPOINT_URL_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
    name: "prod_prompt_endpoint_url",
    default: "https://confection.pa.googleapis.com/v1:GetPromptForWebProperty",
};

/// `kGlicInvokeApiOAuth2ScopeParam`.
pub static GLIC_INVOKE_API_OAUTH2_SCOPE_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
    name: "glic_invoke_api_oauth2_scope",
    default: "https://www.googleapis.com/auth/chrome.autobrowse.readprompts",
};

/// `kGlicRequireConsentForInvokeParam`.
pub static GLIC_REQUIRE_CONSENT_FOR_INVOKE_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
    name: "glic_require_consent_for_invoke",
    default: false,
};

/// `kGlicOpenNewTabDispositionParam`.
pub static GLIC_OPEN_NEW_TAB_DISPOSITION_PARAM: EnumFeatureParam<GlicOpenNewTabDisposition> =
    EnumFeatureParam {
        feature: &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
        name: "glic_open_new_tab_disposition",
        default: GlicOpenNewTabDisposition::ForegroundIfNotConsented,
        options: GLIC_OPEN_NEW_TAB_DISPOSITION_OPTIONS,
    };

/// `kBackgroundCompilationTimeout`.
pub static BACKGROUND_COMPILATION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &EXTENSIONS_BACKGROUND_COMPILATION,
    name: "timeout",
    default: TimeDelta::from_millis(0),
};

/// `kMinScriptSizeForBackgroundCompilation`.
pub static MIN_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION: FeatureParam<usize> = FeatureParam {
    feature: &EXTENSIONS_BACKGROUND_COMPILATION,
    name: "min_script_size",
    default: 1024,
};

/// `kMaxScriptSizeForBackgroundCompilation`.
pub static MAX_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION: FeatureParam<usize> = FeatureParam {
    feature: &EXTENSIONS_BACKGROUND_COMPILATION,
    name: "max_script_size",
    default: 0,
};

/// `kSearchEngineExplicitChoiceDialogEscapable`.
pub static SEARCH_ENGINE_EXPLICIT_CHOICE_DIALOG_ESCAPABLE: FeatureParam<bool> = FeatureParam {
    feature: &SEARCH_ENGINE_EXPLICIT_CHOICE_DIALOG,
    name: "escapable",
    default: false,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn default_states_of_features() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&API_TABS_SPLIT_VIEW));
        assert!(!features.is_enabled(&API_RUNTIME_ACTION_DATA));
        assert!(features.is_enabled(&CWS_REVIEW_PROMPTING_NATIVE_UI));
        assert!(!features.is_enabled(&EXTENSIONS_MENU_ACCESS_CONTROL));
        assert!(!features.is_enabled(&WEBSTORE_HOSTED_APP));
        assert!(features.is_enabled(&WEBSTORE_HOSTED_APP_CHROMEOS));
        assert!(!features.is_enabled(&DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH));
        assert!(!features.is_enabled(&DISABLE_DISABLE_EXTENSIONS_EXCEPT_COMMAND_LINE_SWITCH));
    }

    #[test]
    fn feature_names_are_the_cpp_names_without_k() {
        assert_eq!(API_TABS_SPLIT_VIEW.name, "ApiTabsSplitView");
        assert_eq!(
            CHECKING_NO_EXTENSION_ID_IN_EXTENSION_IPCS.name,
            "EMF_NO_EXTENSION_ID_FOR_EXTENSION_SOURCE"
        );
        assert_eq!(
            EXTENSIONS_MENU_ACCESS_CONTROL_WITH_PERMITTED_SITES.name,
            "ExtensionsMenuAccessControlWithPermittedSitesName"
        );
        assert_eq!(
            DECLARATIVE_NET_REQUEST_SAFE_RULE_LIMITS.name,
            "DeclarativeNetRequestSafeDynamicRules"
        );
    }

    #[test]
    fn parameters_have_their_defaults_when_the_feature_is_off() {
        let features = FeatureList::default();
        assert_eq!(
            BACKGROUND_COMPILATION_TIMEOUT.get(&features),
            chromium_base::time::TimeDelta::from_millis(0)
        );
        assert_eq!(
            MIN_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION.get(&features),
            1024
        );
        assert_eq!(MAX_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION.get(&features), 0);
        assert!(!SEARCH_ENGINE_EXPLICIT_CHOICE_DIALOG_ESCAPABLE.get(&features));
        assert_eq!(
            GLIC_OPEN_NEW_TAB_DISPOSITION_PARAM.get(&features),
            GlicOpenNewTabDisposition::ForegroundIfNotConsented
        );
        assert_eq!(
            PROD_PROMPT_ENDPOINT_URL_PARAM.get_string(&features),
            "https://confection.pa.googleapis.com/v1:GetPromptForWebProperty"
        );
        assert_eq!(
            GLIC_TAB_SHARING_DISABLE_CONTEXT_SHARING_LIST_PARAM.get_string(&features),
            ""
        );
    }

    #[test]
    fn set_parameters_are_read_when_the_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_enabled(&EXTENSIONS_BACKGROUND_COMPILATION, true);
        features.set_param(
            &EXTENSIONS_BACKGROUND_COMPILATION,
            "max_script_size",
            "4096",
        );
        assert_eq!(
            MAX_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION.get(&features),
            4096
        );
        // A value that does not parse gives the default.
        features.set_param(&EXTENSIONS_BACKGROUND_COMPILATION, "min_script_size", "x");
        assert_eq!(
            MIN_SCRIPT_SIZE_FOR_BACKGROUND_COMPILATION.get(&features),
            1024
        );

        features.set_enabled(&API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE, true);
        features.set_param(
            &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
            "glic_open_new_tab_disposition",
            GLIC_OPEN_NEW_TAB_DISPOSITION_BACKGROUND,
        );
        assert_eq!(
            GLIC_OPEN_NEW_TAB_DISPOSITION_PARAM.get(&features),
            GlicOpenNewTabDisposition::Background
        );
        features.set_param(
            &API_GLIC_ACCESS_FROM_GOOGLE_WEBPAGE,
            "glic_open_new_tab_disposition",
            "unknown",
        );
        assert_eq!(
            GLIC_OPEN_NEW_TAB_DISPOSITION_PARAM.get(&features),
            GlicOpenNewTabDisposition::ForegroundIfNotConsented
        );
    }

    #[test]
    fn chromeos_webstore_hosted_app_is_enabled_by_default() {
        assert!(WEBSTORE_HOSTED_APP_CHROMEOS.enabled_by_default);
        assert!(!WEBSTORE_HOSTED_APP.enabled_by_default);
        assert_eq!(WEBSTORE_HOSTED_APP.name, WEBSTORE_HOSTED_APP_CHROMEOS.name);
    }
}
