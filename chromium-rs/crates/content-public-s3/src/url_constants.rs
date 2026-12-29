// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/url_constants.h`: the schemes and hosts of the
//! internal URLs of the browser. The names drop the `k` of the C++ names and
//! use capitals, as the other constants of this port do. The values are the
//! same strings.

/// `kChromeDevToolsScheme`.
pub const CHROME_DEV_TOOLS_SCHEME: &str = "devtools";
/// `kChromeErrorScheme`.
pub const CHROME_ERROR_SCHEME: &str = "chrome-error";
/// `kChromeUIScheme`: used for WebUIs.
pub const CHROME_UI_SCHEME: &str = "chrome";
/// `kChromeNativeScheme`.
pub const CHROME_NATIVE_SCHEME: &str = "chrome-native";
/// `kChromeUIUntrustedScheme`.
pub const CHROME_UI_UNTRUSTED_SCHEME: &str = "chrome-untrusted";
/// `kViewSourceScheme`.
pub const VIEW_SOURCE_SCHEME: &str = "view-source";
/// `kExternalFileScheme`, for ChromeOS.
pub const EXTERNAL_FILE_SCHEME: &str = "externalfile";
/// `kAndroidAppScheme`, for Android.
pub const ANDROID_APP_SCHEME: &str = "android-app";
/// `kGoogleChromeScheme`.
pub const GOOGLE_CHROME_SCHEME: &str = "googlechrome";
/// `kChromeUIBlobInternalsHost`.
pub const CHROME_UI_BLOB_INTERNALS_HOST: &str = "blob-internals";
/// `kChromeUIBrowserCrashHost`.
pub const CHROME_UI_BROWSER_CRASH_HOST: &str = "inducebrowsercrashforrealz";
/// `kChromeUIDinoHost`.
pub const CHROME_UI_DINO_HOST: &str = "dino";
/// `kChromeUIGpuHost`.
pub const CHROME_UI_GPU_HOST: &str = "gpu";
/// `kChromeUIHistogramHost`.
pub const CHROME_UI_HISTOGRAM_HOST: &str = "histograms";
/// `kChromeUIIndexedDBInternalsHost`.
pub const CHROME_UI_INDEXED_DB_INTERNALS_HOST: &str = "indexeddb-internals";
/// `kChromeUIMediaInternalsHost`.
pub const CHROME_UI_MEDIA_INTERNALS_HOST: &str = "media-internals";
/// `kChromeUIMemoryExhaustHost`.
pub const CHROME_UI_MEMORY_EXHAUST_HOST: &str = "memory-exhaust";
/// `kChromeUINetworkErrorHost`.
pub const CHROME_UI_NETWORK_ERROR_HOST: &str = "network-error";
/// `kChromeUINetworkErrorsListingHost`.
pub const CHROME_UI_NETWORK_ERRORS_LISTING_HOST: &str = "network-errors";
/// `kChromeUIProcessInternalsHost`.
pub const CHROME_UI_PROCESS_INTERNALS_HOST: &str = "process-internals";
/// `kChromeUIQuotaInternalsHost`.
pub const CHROME_UI_QUOTA_INTERNALS_HOST: &str = "quota-internals";
/// `kChromeUIResourcesHost`.
pub const CHROME_UI_RESOURCES_HOST: &str = "resources";
/// `kChromeUIServiceWorkerInternalsHost`.
pub const CHROME_UI_SERVICE_WORKER_INTERNALS_HOST: &str = "serviceworker-internals";
/// `kChromeUIThemeHost`.
pub const CHROME_UI_THEME_HOST: &str = "theme";
/// `kChromeUITracesHost`.
pub const CHROME_UI_TRACES_HOST: &str = "traces";
/// `kLegacyChromeUITracesInternalsHost`.
pub const LEGACY_CHROME_UI_TRACES_INTERNALS_HOST: &str = "traces-internals";
/// `kChromeUITracingHost`.
pub const CHROME_UI_TRACING_HOST: &str = "tracing";
/// `kChromeUIUkmHost`.
pub const CHROME_UI_UKM_HOST: &str = "ukm";
/// `kChromeUIUntrustedResourcesURL`.
pub const CHROME_UI_UNTRUSTED_RESOURCES_URL: &str = "chrome-untrusted://resources/";
/// `kChromeUIWebRTCInternalsHost`.
pub const CHROME_UI_WEB_RTC_INTERNALS_HOST: &str = "webrtc-internals";
/// `kChromeUIWebXrInternalsHost`, when VR is enabled.
pub const CHROME_UI_WEB_XR_INTERNALS_HOST: &str = "webxr-internals";
/// `kUnreachableWebDataURL`.
pub const UNREACHABLE_WEB_DATA_URL: &str = "chrome-error://chromewebdata/";
/// `kBlockedURL`.
pub const BLOCKED_URL: &str = "about:blank#blocked";
