// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/request_header_to_enum.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `network::RequestHeader`. The numeric values are persisted to logs, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestHeader {
    Other = 0,
    Accept = 1,
    AcceptEncoding = 2,
    AcceptLanguage = 3,
    Authorization = 4,
    CacheControl = 5,
    ClientVersion = 6,
    ContentEncoding = 7,
    ContentType = 8,
    DeviceMemory = 9,
    Downlink = 10,
    Dpr = 11,
    Ect = 12,
    GoogleTranslateElementMode = 13,
    IfModifiedSince = 14,
    IfNoneMatch = 15,
    Origin = 16,
    PingFrom = 17,
    PingTo = 18,
    Pragma = 19,
    Range = 20,
    RequestId = 21,
    Rtt = 22,
    // DEPRECATED: kSecBrowsingTopics = 23.
    SecChDeviceMemory = 24,
    SecChDpr = 25,
    SecChPrefersColorScheme = 26,
    SecChUa = 27,
    SecChUaArch = 28,
    SecChUaBitness = 29,
    SecChUaFormFactors = 30,
    SecChUaFullVersion = 31,
    SecChUaFullVersionList = 32,
    SecChUaMobile = 33,
    SecChUaModel = 34,
    SecChUaPlatform = 35,
    SecChUaPlatformVersion = 36,
    SecChUaWow64 = 37,
    SecChViewportHeight = 38,
    SecChViewportWidth = 39,
    SecPurpose = 40,
    ServiceWorker = 41,
    ServiceWorkerNavigationPreload = 42,
    #[allow(clippy::upper_case_acronyms)]
    SID = 43,
    Traceparent = 44,
    UpgradeInsecureRequests = 45,
    UserAgent = 46,
    ViewportWidth = 47,
    XChromeConnected = 48,
    XChromeIDConsistencyRequest = 49,
    XClientData = 50,
    XDeveloperKey = 51,
    XGoogApiKey = 52,
    XGoogEncodeResponseIfExecutable = 53,
    XGoogExt174067345Bin = 54,
    XGoogUpdateAppId = 55,
    XGoogUpdateInteractivity = 56,
    XGoogUpdateUpdater = 57,
    XHTTPMethodOverride = 58,
    XOAuthClientID = 59,
    XRequestedWith = 60,
    XServerTimeout = 61,
    XUseAltService = 62,
    XWebChannelContentType = 63,
}

/// `RequestHeader::kMaxValue`.
pub const K_MAX_VALUE: RequestHeader = RequestHeader::XWebChannelContentType;

impl RequestHeader {
    /// The numeric value of the enum, as recorded in UMA.
    pub const fn as_sample(self) -> i64 {
        self as i32 as i64
    }
}

/// `network::LowerCaseRequestHeaderToEnum`: returns the enum value of `name`
/// when it is one of the headers, or `RequestHeader::Other` otherwise. `name`
/// must be in lower case, and it is compared byte for byte.
pub fn lower_case_request_header_to_enum(name: &[u8]) -> RequestHeader {
    use RequestHeader as H;
    match name {
        b"accept" => H::Accept,
        b"accept-encoding" => H::AcceptEncoding,
        b"accept-language" => H::AcceptLanguage,
        b"authorization" => H::Authorization,
        b"cache-control" => H::CacheControl,
        b"client-version" => H::ClientVersion,
        b"content-encoding" => H::ContentEncoding,
        b"content-type" => H::ContentType,
        b"device-memory" => H::DeviceMemory,
        b"downlink" => H::Downlink,
        b"dpr" => H::Dpr,
        b"ect" => H::Ect,
        b"google-translate-element-mode" => H::GoogleTranslateElementMode,
        b"if-modified-since" => H::IfModifiedSince,
        b"if-none-match" => H::IfNoneMatch,
        b"origin" => H::Origin,
        b"ping-from" => H::PingFrom,
        b"ping-to" => H::PingTo,
        b"pragma" => H::Pragma,
        b"range" => H::Range,
        b"request-id" => H::RequestId,
        b"rtt" => H::Rtt,
        b"sec-ch-device-memory" => H::SecChDeviceMemory,
        b"sec-ch-dpr" => H::SecChDpr,
        b"sec-ch-prefers-color-scheme" => H::SecChPrefersColorScheme,
        b"sec-ch-ua" => H::SecChUa,
        b"sec-ch-ua-arch" => H::SecChUaArch,
        b"sec-ch-ua-bitness" => H::SecChUaBitness,
        b"sec-ch-ua-form-factors" => H::SecChUaFormFactors,
        b"sec-ch-ua-full-version" => H::SecChUaFullVersion,
        b"sec-ch-ua-full-version-list" => H::SecChUaFullVersionList,
        b"sec-ch-ua-mobile" => H::SecChUaMobile,
        b"sec-ch-ua-model" => H::SecChUaModel,
        b"sec-ch-ua-platform" => H::SecChUaPlatform,
        b"sec-ch-ua-platform-version" => H::SecChUaPlatformVersion,
        b"sec-ch-ua-wow64" => H::SecChUaWow64,
        b"sec-ch-viewport-height" => H::SecChViewportHeight,
        b"sec-ch-viewport-width" => H::SecChViewportWidth,
        b"sec-purpose" => H::SecPurpose,
        b"service-worker" => H::ServiceWorker,
        b"service-worker-navigation-preload" => H::ServiceWorkerNavigationPreload,
        b"sid" => H::SID,
        b"traceparent" => H::Traceparent,
        b"upgrade-insecure-requests" => H::UpgradeInsecureRequests,
        b"user-agent" => H::UserAgent,
        b"viewport-width" => H::ViewportWidth,
        b"x-chrome-connected" => H::XChromeConnected,
        b"x-chrome-id-consistency-request" => H::XChromeIDConsistencyRequest,
        b"x-client-data" => H::XClientData,
        b"x-developer-key" => H::XDeveloperKey,
        b"x-goog-api-key" => H::XGoogApiKey,
        b"x-goog-encode-response-if-executable" => H::XGoogEncodeResponseIfExecutable,
        b"x-goog-ext-174067345-bin" => H::XGoogExt174067345Bin,
        b"x-goog-update-appid" => H::XGoogUpdateAppId,
        b"x-goog-update-interactivity" => H::XGoogUpdateInteractivity,
        b"x-goog-update-updater" => H::XGoogUpdateUpdater,
        b"x-http-method-override" => H::XHTTPMethodOverride,
        b"x-oauth-client-id" => H::XOAuthClientID,
        b"x-requested-with" => H::XRequestedWith,
        b"x-server-timeout" => H::XServerTimeout,
        b"x-use-alt-service" => H::XUseAltService,
        b"x-webchannel-content-type" => H::XWebChannelContentType,
        _ => H::Other,
    }
}

/// `network::LogLowerCaseRequestHeaderToUma`: records the enum value of
/// `header_name` in the histogram `histogram_name`. `header_name` must be in
/// lower case.
pub fn log_lower_case_request_header_to_uma(
    histograms: &Histograms,
    histogram_name: &str,
    header_name: &[u8],
) {
    histograms.record(
        histogram_name,
        lower_case_request_header_to_enum(header_name).as_sample(),
    );
}
