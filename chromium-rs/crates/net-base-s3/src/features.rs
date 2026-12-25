// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/features.h` and `net/base/features.cc`: the network
//! feature flags, their field trial parameters, and the accessors that read
//! them.
//!
//! C++ reads feature state from the global `base::FeatureList`. Here every
//! accessor takes the [`FeatureList`] to read as its first argument. Each
//! `base::Feature` is a [`Feature`] constant, named after its C++ identifier
//! in SCREAMING_SNAKE_CASE. Each `base::FeatureParam<T>` is a
//! [`FeatureParam`] constant (or an [`EnumFeatureParam`] for an enum), and
//! `Get()` is [`FeatureParam::get`].
//!
//! The build flags are those of the Linux and ChromeOS builds: `IS_LINUX` and
//! `IS_CHROMEOS` are on, the Windows, macOS, Apple, Android and iOS branches
//! are left out, `CRONET_BUILD` is off, and `ENABLE_DISK_CACHE_SQL_BACKEND` is
//! on. The last one is not in this tree: its value is an assumption.
//!
//! The Windows, macOS, Apple, Android and iOS features and parameters are not
//! ported. Their definitions in the C++ are inside those branches.
//!
//! ## Not ported
//!
//! - The `#if` branches for Windows, macOS, Apple, Android and iOS. See above.
//! - The three parameters that take a value from quiche, `QuicHandshakeTimeout`,
//!   `MaxIdleTimeBeforeCryptoHandshake` and `mtu`. Quiche is not in this tree,
//!   so [`QuicDefaults`] carries its constants. The caller supplies them.
//! - `base::FeatureParam`'s field trial cache. Each `Get()` reads the list.
//!
//! ## Differences from the C++
//!
//! - `base::FeatureParam<size_t>` is backed by `int` in C++. Here it is
//!   `usize`, and a negative value gives the default, as in C++.
//! - `base::TimeDeltaFromString` is not in `chromium-base`. It is written here
//!   in the same form as in `components-lens-s1`.
//! - `base::TaskPriority` has only the values that these options use.
//!   `BEST_EFFORT` is `LOWEST`, which is 0, so it is [`TaskPriority::BestEffort`].
//! - `base::FeatureParam<std::string>` is a [`FeatureParam`] over `&'static str`,
//!   read with [`FeatureParam::get_string`].

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::TimeDelta;
use net_base_s2::request_priority::RequestPriority;

/// `base::FeatureParam<T>`: a parameter of a feature, with its default value.
#[derive(Clone, Copy, Debug)]
pub struct FeatureParam<T> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
}

/// `base::FeatureParam<Enum>`: a parameter whose value is one of the `options`,
/// matched by exact text. Its `Option` list is `options`.
#[derive(Clone, Copy, Debug)]
pub struct EnumFeatureParam<T: Copy + 'static> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
    pub options: &'static [(&'static str, T)],
}

/// Parses the text of a feature parameter. `None` means the value is empty
/// or invalid, and the default is used, as in `base::FeatureParam`.
pub trait ParamValue: Sized {
    fn parse_param(text: &str) -> Option<Self>;
}

impl<T: ParamValue + Copy> FeatureParam<T> {
    /// `base::FeatureParam<T>::Get()`. Returns the default when the feature
    /// is off, the parameter is not set, or its value does not parse.
    pub fn get(&self, features: &FeatureList) -> T {
        features
            .param(self.feature, self.name)
            .and_then(T::parse_param)
            .unwrap_or(self.default)
    }
}

impl FeatureParam<&'static str> {
    /// `base::FeatureParam<std::string>::Get()`. A parameter that is set is
    /// returned as it is, even when empty.
    pub fn get_string(&self, features: &FeatureList) -> String {
        features
            .param(self.feature, self.name)
            .unwrap_or(self.default)
            .to_owned()
    }
}

impl<T: Copy> EnumFeatureParam<T> {
    /// `base::FeatureParam<Enum>::Get()`. An empty or unknown value gives the
    /// default.
    pub fn get(&self, features: &FeatureList) -> T {
        match features.param(self.feature, self.name) {
            None | Some("") => self.default,
            Some(value) => self
                .options
                .iter()
                .find(|(name, _)| *name == value)
                .map_or(self.default, |(_, option)| *option),
        }
    }
}

impl ParamValue for bool {
    fn parse_param(text: &str) -> Option<Self> {
        match text {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

impl ParamValue for i32 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

impl ParamValue for f64 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

/// `size_t` parameters: a negative value is invalid and gives the default.
impl ParamValue for usize {
    fn parse_param(text: &str) -> Option<Self> {
        usize::try_from(text.parse::<i32>().ok()?).ok()
    }
}

impl ParamValue for TimeDelta {
    fn parse_param(text: &str) -> Option<Self> {
        time_delta_from_string(text)
    }
}

/// `base::TimeDeltaFromString()`, which is not in `chromium-base`. It takes
/// a sequence of `<number><unit>` pairs such as `1h30m`, where a number may
/// have a fraction. The units are `ns`, `us`, `ms`, `s`, `m`, `h` and `d`.
/// Nanoseconds count as zero, because `TimeDelta` has microsecond precision.
pub fn time_delta_from_string(text: &str) -> Option<TimeDelta> {
    let (sign, mut rest) = match text.strip_prefix('-') {
        Some(rest) => (-1_i64, rest),
        None => (1_i64, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.is_empty() {
        return None;
    }
    if rest == "0" {
        return Some(TimeDelta::ZERO);
    }
    if rest == "inf" {
        return Some(if sign == 1 {
            TimeDelta::MAX
        } else {
            TimeDelta::MIN
        });
    }
    let mut micros: i64 = 0;
    while !rest.is_empty() {
        let (int_part, frac_part, frac_scale, after_number) = consume_duration_number(rest)?;
        let (unit, after_unit) = consume_duration_unit(after_number)?;
        if int_part != 0 {
            micros = micros.saturating_add(sign.saturating_mul(int_part).saturating_mul(unit));
        }
        if frac_part != 0 {
            let fraction = sign as f64 * frac_part as f64 / frac_scale as f64;
            micros = micros.saturating_add((unit as f64 * fraction) as i64);
        }
        rest = after_unit;
    }
    Some(TimeDelta::from_micros(micros))
}

/// Parses a leading decimal number. Returns the integer part, the fraction
/// as `frac_part / frac_scale`, and the rest of the input.
fn consume_duration_number(text: &str) -> Option<(i64, i64, i64, &str)> {
    let digits_len = text.bytes().take_while(u8::is_ascii_digit).count();
    let int_text = text.get(..digits_len)?;
    let mut rest = text.get(digits_len..)?;
    let int_empty = int_text.is_empty();
    let int_part: i64 = if int_empty { 0 } else { int_text.parse().ok()? };
    let Some(after_dot) = rest.strip_prefix('.') else {
        return if int_empty {
            None
        } else {
            Some((int_part, 0, 1, rest))
        };
    };
    rest = after_dot;
    let mut frac_part: i64 = 0;
    let mut frac_scale: i64 = 1;
    let frac_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    for byte in rest.bytes().take(frac_len) {
        let digit = i64::from(byte - b'0');
        if frac_scale <= i64::MAX / 10 {
            frac_part = frac_part * 10 + digit;
            frac_scale *= 10;
        }
    }
    rest = rest.get(frac_len..)?;
    if int_empty && frac_scale == 1 {
        return None;
    }
    Some((int_part, frac_part, frac_scale, rest))
}

/// Parses a leading unit. Returns the unit in microseconds and the rest.
fn consume_duration_unit(text: &str) -> Option<(i64, &str)> {
    // "ms" must come before "m" so that milliseconds are not minutes.
    const UNITS: [(&str, i64); 7] = [
        ("ns", 0),
        ("us", 1),
        ("ms", 1_000),
        ("s", 1_000_000),
        ("m", 60_000_000),
        ("h", 3_600_000_000),
        ("d", 86_400_000_000),
    ];
    UNITS
        .iter()
        .find_map(|(name, micros)| text.strip_prefix(name).map(|rest| (*micros, rest)))
}

/// `base::TaskPriority`, with the values that the parameter options use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    /// `BEST_EFFORT`, which is `LOWEST`.
    BestEffort = 0,
    /// `USER_VISIBLE`.
    UserVisible = 1,
    /// `USER_BLOCKING`.
    UserBlocking = 2,
}

/// `net::DiskCacheBackend`: the disk cache backends. `Sql` is listed because
/// `ENABLE_DISK_CACHE_SQL_BACKEND` is assumed on. See the crate documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskCacheBackend {
    Default,
    Simple,
    Blockfile,
    Sql,
}

// Feature flags.

/// `kAsyncRetryOnTooManyConnectionErrors`.
pub const ASYNC_RETRY_ON_TOO_MANY_CONNECTION_ERRORS: Feature = Feature {
    name: "AsyncRetryOnTooManyConnectionErrors",
    enabled_by_default: true,
};

/// `kClearAuthControllersOnProxyChange`.
pub const CLEAR_AUTH_CONTROLLERS_ON_PROXY_CHANGE: Feature = Feature {
    name: "ClearAuthControllersOnProxyChange",
    enabled_by_default: true,
};

/// `kDeriveConnectionTypeFromCapabilities`.
pub const DERIVE_CONNECTION_TYPE_FROM_CAPABILITIES: Feature = Feature {
    name: "DeriveConnectionTypeFromCapabilities",
    enabled_by_default: true,
};

/// `kAsyncDns`.
pub const ASYNC_DNS: Feature = Feature {
    name: "AsyncDns",
    enabled_by_default: true,
};

/// `kOptimisticDnsForTcp`.
pub const OPTIMISTIC_DNS_FOR_TCP: Feature = Feature {
    name: "OptimisticDnsForTcp",
    enabled_by_default: true,
};

/// `kOptimisticDnsForQuic`.
pub const OPTIMISTIC_DNS_FOR_QUIC: Feature = Feature {
    name: "OptimisticDnsForQuic",
    enabled_by_default: false,
};

/// `kAddressSorterConnectCache`.
pub const ADDRESS_SORTER_CONNECT_CACHE: Feature = Feature {
    name: "AddressSorterConnectCache",
    enabled_by_default: false,
};

/// `kDnsPlatformFailFastAndRetry`.
pub const DNS_PLATFORM_FAIL_FAST_AND_RETRY: Feature = Feature {
    name: "DnsPlatformFailFastAndRetry",
    enabled_by_default: false,
};

/// `kDnsTaskAllowPartialAddressResults`.
pub const DNS_TASK_ALLOW_PARTIAL_ADDRESS_RESULTS: Feature = Feature {
    name: "DnsTaskAllowPartialAddressResults",
    enabled_by_default: false,
};

/// `kDnsHttpsDontAppendToMultiLabelName`.
pub const DNS_HTTPS_DONT_APPEND_TO_MULTI_LABEL_NAME: Feature = Feature {
    name: "DnsHttpsDontAppendToMultiLabelName",
    enabled_by_default: true,
};

/// `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB: Feature = Feature {
    name: "UseDnsHttpsSvcb",
    enabled_by_default: true,
};

/// `kUseDnsHttpsSvcbAddressHints`.
pub const USE_DNS_HTTPS_SVCB_ADDRESS_HINTS: Feature = Feature {
    name: "UseDnsHttpsSvcbAddressHints",
    enabled_by_default: false,
};

/// `kUseStructuredDnsErrors`.
pub const USE_STRUCTURED_DNS_ERRORS: Feature = Feature {
    name: "UseStructuredDnsErrors",
    enabled_by_default: false,
};

/// `kUseHostResolverCache`.
pub const USE_HOST_RESOLVER_CACHE: Feature = Feature {
    name: "UseHostResolverCache",
    enabled_by_default: false,
};

/// `kHappyEyeballsV2`.
pub const HAPPY_EYEBALLS_V2: Feature = Feature {
    name: "HappyEyeballsV2",
    enabled_by_default: true,
};

/// `kHappyEyeballsV3`.
pub const HAPPY_EYEBALLS_V3: Feature = Feature {
    name: "HappyEyeballsV3",
    enabled_by_default: false,
};

/// `kEnableIntermediateDnsResults`.
pub const ENABLE_INTERMEDIATE_DNS_RESULTS: Feature = Feature {
    name: "EnableIntermediateDnsResults",
    enabled_by_default: true,
};

/// `kKeepHostResolverJobAliveForCache`.
pub const KEEP_HOST_RESOLVER_JOB_ALIVE_FOR_CACHE: Feature = Feature {
    name: "KeepHostResolverJobAliveForCache",
    enabled_by_default: false,
};

/// `kAdjustIPv6FallbackTime`.
pub const ADJUST_IPV6_FALLBACK_TIME: Feature = Feature {
    name: "AdjustIPv6FallbackTime",
    enabled_by_default: true,
};

/// `kIPv6FallbackBasedOnRTT`.
pub const IPV6_FALLBACK_BASED_ON_RTT: Feature = Feature {
    name: "IPv6FallbackBasedOnRTT",
    enabled_by_default: true,
};

/// `kCacheControlImmutable`.
pub const CACHE_CONTROL_IMMUTABLE: Feature = Feature {
    name: "CacheControlImmutable",
    enabled_by_default: false,
};

/// `kHttpCacheZstdDecompression`.
pub const HTTP_CACHE_ZSTD_DECOMPRESSION: Feature = Feature {
    name: "HttpCacheZstdDecompression",
    enabled_by_default: true,
};

/// `kHttpCacheZstdCompression`.
pub const HTTP_CACHE_ZSTD_COMPRESSION: Feature = Feature {
    name: "HttpCacheZstdCompression",
    enabled_by_default: true,
};

/// `kRendererAccessibleHttpCache`.
pub const RENDERER_ACCESSIBLE_HTTP_CACHE: Feature = Feature {
    name: "RendererAccessibleHttpCache",
    enabled_by_default: false,
};

/// `kAllowUserAgentHeaderFromScript`.
pub const ALLOW_USER_AGENT_HEADER_FROM_SCRIPT: Feature = Feature {
    name: "AllowUserAgentHeaderFromScript",
    enabled_by_default: false,
};

/// `kEnableIPv6ReachabilityOverride`.
pub const ENABLE_IPV6_REACHABILITY_OVERRIDE: Feature = Feature {
    name: "EnableIPv6ReachabilityOverride",
    enabled_by_default: false,
};

/// `kMaintainConnectionsOnIpv6TempAddrChange`.
pub const MAINTAIN_CONNECTIONS_ON_IPV6_TEMP_ADDR_CHANGE: Feature = Feature {
    name: "MaintainConnectionsOnIpv6TempAddrChange",
    enabled_by_default: true,
};

/// `kEnableTLS13EarlyData`.
pub const ENABLE_TLS13_EARLY_DATA: Feature = Feature {
    name: "EnableTLS13EarlyData",
    enabled_by_default: false,
};

/// `kNetworkQualityEstimator`.
pub const NETWORK_QUALITY_ESTIMATOR: Feature = Feature {
    name: "NetworkQualityEstimator",
    enabled_by_default: false,
};

/// `kNetworkQualityEstimatorIsPrivateHostCache`.
pub const NETWORK_QUALITY_ESTIMATOR_IS_PRIVATE_HOST_CACHE: Feature = Feature {
    name: "NetworkQualityEstimatorIsPrivateHostCache",
    enabled_by_default: true,
};

/// `kSplitCacheByIncludeCredentials`.
pub const SPLIT_CACHE_BY_INCLUDE_CREDENTIALS: Feature = Feature {
    name: "SplitCacheByIncludeCredentials",
    enabled_by_default: false,
};

/// `kSplitCacheByNetworkIsolationKey`.
pub const SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY: Feature = Feature {
    name: "SplitCacheByNetworkIsolationKey",
    enabled_by_default: false,
};

/// `kSplitCodeCacheByNetworkIsolationKey`.
pub const SPLIT_CODE_CACHE_BY_NETWORK_ISOLATION_KEY: Feature = Feature {
    name: "SplitCodeCacheByNetworkIsolationKey",
    enabled_by_default: false,
};

/// `kPartitionConnectionsByNetworkIsolationKey`.
pub const PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY: Feature = Feature {
    name: "PartitionConnectionsByNetworkIsolationKey",
    enabled_by_default: false,
};

/// `kSplitHostCacheByNetworkAnonymizationKey`.
pub const SPLIT_HOST_CACHE_BY_NETWORK_ANONYMIZATION_KEY: Feature = Feature {
    name: "SplitHostCacheByNetworkAnonymizationKey",
    enabled_by_default: true,
};

/// `kSearchEnginePreconnect2`.
pub const SEARCH_ENGINE_PRECONNECT2: Feature = Feature {
    name: "SearchEnginePreconnect2",
    enabled_by_default: true,
};

/// `kConnectionKeepAliveForHttp2`.
pub const CONNECTION_KEEP_ALIVE_FOR_HTTP2: Feature = Feature {
    name: "ConnectionKeepAliveForHttp2",
    enabled_by_default: false,
};

/// `kQuicPreconnectInitialRtt`.
pub const QUIC_PRECONNECT_INITIAL_RTT: Feature = Feature {
    name: "QuicPreconnectInitialRtt",
    enabled_by_default: false,
};

/// `kPreconnectPriorityBoost`.
pub const PRECONNECT_PRIORITY_BOOST: Feature = Feature {
    name: "PreconnectPriorityBoost",
    enabled_by_default: false,
};

/// `kShortLaxAllowUnsafeThreshold`.
pub const SHORT_LAX_ALLOW_UNSAFE_THRESHOLD: Feature = Feature {
    name: "ShortLaxAllowUnsafeThreshold",
    enabled_by_default: false,
};

/// `kSameSiteDefaultChecksMethodRigorously`.
pub const SAME_SITE_DEFAULT_CHECKS_METHOD_RIGOROUSLY: Feature = Feature {
    name: "SameSiteDefaultChecksMethodRigorously",
    enabled_by_default: false,
};

/// `kCookieSameSiteConsidersRedirectChain`.
pub const COOKIE_SAME_SITE_CONSIDERS_REDIRECT_CHAIN: Feature = Feature {
    name: "CookieSameSiteConsidersRedirectChain",
    enabled_by_default: false,
};

/// `kStaticKeyPinningEnforcement`.
pub const STATIC_KEY_PINNING_ENFORCEMENT: Feature = Feature {
    name: "StaticKeyPinningEnforcement",
    enabled_by_default: true,
};

/// `kEnforceStrongKeysPreloadList`.
pub const ENFORCE_STRONG_KEYS_PRELOAD_LIST: Feature = Feature {
    name: "EnforceStrongKeysPreloadList",
    enabled_by_default: false,
};

/// `kCookieDomainRejectNonASCII`.
pub const COOKIE_DOMAIN_REJECT_NON_ASCII: Feature = Feature {
    name: "CookieDomainRejectNonASCII",
    enabled_by_default: false,
};

/// `kCookieRequireCompliantHost`.
pub const COOKIE_REQUIRE_COMPLIANT_HOST: Feature = Feature {
    name: "CookieRequireCompliantHost",
    enabled_by_default: false,
};

/// `kThirdPartyStoragePartitioning`.
pub const THIRD_PARTY_STORAGE_PARTITIONING: Feature = Feature {
    name: "ThirdPartyStoragePartitioning",
    enabled_by_default: true,
};

/// `kAlpsParsing`.
pub const ALPS_PARSING: Feature = Feature {
    name: "AlpsParsing",
    enabled_by_default: true,
};

/// `kEnableWebsocketsOverHttp3`.
pub const ENABLE_WEBSOCKETS_OVER_HTTP3: Feature = Feature {
    name: "EnableWebsocketsOverHttp3",
    enabled_by_default: false,
};

/// `kAvoidEntryCreationForNoStore`.
pub const AVOID_ENTRY_CREATION_FOR_NO_STORE: Feature = Feature {
    name: "AvoidEntryCreationForNoStore",
    enabled_by_default: false,
};

/// `kAsyncQuicSession`.
pub const ASYNC_QUIC_SESSION: Feature = Feature {
    name: "AsyncQuicSession",
    enabled_by_default: false,
};

/// `kAsyncDnsQuicJob`.
pub const ASYNC_DNS_QUIC_JOB: Feature = Feature {
    name: "AsyncDnsQuicJob",
    enabled_by_default: false,
};

/// `kAdjustQuicSlowTimerDelay`.
pub const ADJUST_QUIC_SLOW_TIMER_DELAY: Feature = Feature {
    name: "AdjustQuicSlowTimerDelay",
    enabled_by_default: false,
};

/// `kQuicSlowTimerBasedOnRTT`.
pub const QUIC_SLOW_TIMER_BASED_ON_RTT: Feature = Feature {
    name: "QuicSlowTimerBasedOnRTT",
    enabled_by_default: false,
};

/// `kAsyncMultiPortPath`.
pub const ASYNC_MULTI_PORT_PATH: Feature = Feature {
    name: "AsyncMultiPortPath",
    enabled_by_default: false,
};

/// `kExcludeLargeBodyReports`.
pub const EXCLUDE_LARGE_BODY_REPORTS: Feature = Feature {
    name: "ExcludeLargeReportBodies",
    enabled_by_default: true,
};

/// `kMigrateSessionsOnNetworkChangeV2`.
pub const MIGRATE_SESSIONS_ON_NETWORK_CHANGE_V2: Feature = Feature {
    name: "MigrateSessionsOnNetworkChangeV2",
    enabled_by_default: false,
};

/// `kEnableQuicV6ToV4Migration`.
pub const ENABLE_QUIC_V6_TO_V4_MIGRATION: Feature = Feature {
    name: "EnableQuicV6ToV4Migration",
    enabled_by_default: false,
};

/// `kEnablePortBoundCookies`.
pub const ENABLE_PORT_BOUND_COOKIES: Feature = Feature {
    name: "EnablePortBoundCookies",
    enabled_by_default: false,
};

/// `kEnableSchemeBoundCookies`.
pub const ENABLE_SCHEME_BOUND_COOKIES: Feature = Feature {
    name: "EnableSchemeBoundCookies",
    enabled_by_default: false,
};

/// `kDisallowNonAsciiCookies`.
pub const DISALLOW_NON_ASCII_COOKIES: Feature = Feature {
    name: "DisallowNonAsciiCookies",
    enabled_by_default: false,
};

/// `kTimeLimitedInsecureCookies`.
pub const TIME_LIMITED_INSECURE_COOKIES: Feature = Feature {
    name: "TimeLimitedInsecureCookies",
    enabled_by_default: false,
};

/// `kForceThirdPartyCookieBlocking`.
pub const FORCE_THIRD_PARTY_COOKIE_BLOCKING: Feature = Feature {
    name: "ForceThirdPartyCookieBlockingEnabled",
    enabled_by_default: false,
};

/// `kEnableEarlyHintsOnHttp11`.
pub const ENABLE_EARLY_HINTS_ON_HTTP11: Feature = Feature {
    name: "EnableEarlyHintsOnHttp11",
    enabled_by_default: false,
};

/// `kWebTransportFineGrainedThrottling`.
pub const WEB_TRANSPORT_FINE_GRAINED_THROTTLING: Feature = Feature {
    name: "WebTransportFineGrainedThrottling",
    enabled_by_default: false,
};

/// `kSpdyHeadersToHttpResponseUseBuilder`.
pub const SPDY_HEADERS_TO_HTTP_RESPONSE_USE_BUILDER: Feature = Feature {
    name: "SpdyHeadersToHttpResponseUseBuilder",
    enabled_by_default: false,
};

/// `kUseNewAlpsCodepointHttp2`.
pub const USE_NEW_ALPS_CODEPOINT_HTTP2: Feature = Feature {
    name: "UseNewAlpsCodepointHttp2",
    enabled_by_default: true,
};

/// `kUseNewAlpsCodepointQUIC`.
pub const USE_NEW_ALPS_CODEPOINT_QUIC: Feature = Feature {
    name: "UseNewAlpsCodepointQUIC",
    enabled_by_default: true,
};

/// `kTruncateBodyToContentLength`.
pub const TRUNCATE_BODY_TO_CONTENT_LENGTH: Feature = Feature {
    name: "TruncateBodyToContentLength",
    enabled_by_default: true,
};

/// `kDeviceBoundSessions`.
pub const DEVICE_BOUND_SESSIONS: Feature = Feature {
    name: "DeviceBoundSessions",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsBypassDeferralsForRefreshRequests`.
pub const DEVICE_BOUND_SESSIONS_BYPASS_DEFERRALS_FOR_REFRESH_REQUESTS: Feature = Feature {
    name: "DeviceBoundSessionsBypassDeferralsForRefreshRequests",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsRetryTransientRefreshErrors`.
pub const DEVICE_BOUND_SESSIONS_RETRY_TRANSIENT_REFRESH_ERRORS: Feature = Feature {
    name: "DeviceBoundSessionsRetryTransientRefreshErrors",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsFederatedRegistration`.
pub const DEVICE_BOUND_SESSIONS_FEDERATED_REGISTRATION: Feature = Feature {
    name: "DeviceBoundSessionsFederatedRegistration",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsFederatedRegistrationBlockRedirects`.
pub const DEVICE_BOUND_SESSIONS_FEDERATED_REGISTRATION_BLOCK_REDIRECTS: Feature = Feature {
    name: "DeviceBoundSessionsFederatedRegistrationBlockRedirects",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsForRestrictedSites`.
pub const DEVICE_BOUND_SESSIONS_FOR_RESTRICTED_SITES: Feature = Feature {
    name: "DeviceBoundSessionsForRestrictedSites",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsClientCertSelection`.
pub const DEVICE_BOUND_SESSIONS_CLIENT_CERT_SELECTION: Feature = Feature {
    name: "DeviceBoundSessionsClientCertSelection",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsForSingleSignOn`.
pub const DEVICE_BOUND_SESSIONS_FOR_SINGLE_SIGN_ON: Feature = Feature {
    name: "DeviceBoundSessionsForSingleSignOn",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsPersistExpiryOnRefresh`.
pub const DEVICE_BOUND_SESSIONS_PERSIST_EXPIRY_ON_REFRESH: Feature = Feature {
    name: "DeviceBoundSessionsPersistExpiryOnRefresh",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsIncludeAudienceClaim`.
pub const DEVICE_BOUND_SESSIONS_INCLUDE_AUDIENCE_CLAIM: Feature = Feature {
    name: "DeviceBoundSessionsIncludeAudienceClaim",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsEs384`.
pub const DEVICE_BOUND_SESSIONS_ES384: Feature = Feature {
    name: "DeviceBoundSessionsEs384",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsDrainDeferredOnAllCanceled`.
pub const DEVICE_BOUND_SESSIONS_DRAIN_DEFERRED_ON_ALL_CANCELED: Feature = Feature {
    name: "DeviceBoundSessionsDrainDeferredOnAllCanceled",
    enabled_by_default: true,
};

/// `kDeviceBoundSessionsConcurrentKeyRestore`.
pub const DEVICE_BOUND_SESSIONS_CONCURRENT_KEY_RESTORE: Feature = Feature {
    name: "DeviceBoundSessionsConcurrentKeyRestore",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsProactiveRefreshImprovements`.
pub const DEVICE_BOUND_SESSIONS_PROACTIVE_REFRESH_IMPROVEMENTS: Feature = Feature {
    name: "DeviceBoundSessionsProactiveRefreshImprovements",
    enabled_by_default: false,
};

/// `kDeviceBoundSessionsIgnoreNoncedRequests`.
pub const DEVICE_BOUND_SESSIONS_IGNORE_NONCED_REQUESTS: Feature = Feature {
    name: "DeviceBoundSessionsIgnoreNoncedRequests",
    enabled_by_default: true,
};

/// `kSpdySessionForProxyAdditionalChecks`.
pub const SPDY_SESSION_FOR_PROXY_ADDITIONAL_CHECKS: Feature = Feature {
    name: "SpdySessionForProxyAdditionalChecks",
    enabled_by_default: true,
};

/// `kCompressionDictionaryTransportRequireKnownRootCert`.
pub const COMPRESSION_DICTIONARY_TRANSPORT_REQUIRE_KNOWN_ROOT_CERT: Feature = Feature {
    name: "CompressionDictionaryTransportRequireKnownRootCert",
    enabled_by_default: true,
};

/// `kReportingApiEnableEnterpriseCookieIssues`.
pub const REPORTING_API_ENABLE_ENTERPRISE_COOKIE_ISSUES: Feature = Feature {
    name: "ReportingApiEnableEnterpriseCookieIssues",
    enabled_by_default: false,
};

/// `kSimdutfBase64Support`.
pub const SIMDUTF_BASE64_SUPPORT: Feature = Feature {
    name: "SimdutfBase64Support",
    enabled_by_default: true,
};

/// `kFurtherOptimizeParsingDataUrls`.
pub const FURTHER_OPTIMIZE_PARSING_DATA_URLS: Feature = Feature {
    name: "FurtherOptimizeParsingDataUrls",
    enabled_by_default: true,
};

/// `kDataUrlMimeTypeParameterPreservation`.
pub const DATA_URL_MIME_TYPE_PARAMETER_PRESERVATION: Feature = Feature {
    name: "DataUrlMimeTypeParameterPreservation",
    enabled_by_default: true,
};

/// `kNoVarySearchIgnoreUnrecognizedKeys`.
pub const NO_VARY_SEARCH_IGNORE_UNRECOGNIZED_KEYS: Feature = Feature {
    name: "NoVarySearchIgnoreUnrecognizedKeys",
    enabled_by_default: true,
};

/// `kCRLSetCompactSerials`.
pub const CRL_SET_COMPACT_SERIALS: Feature = Feature {
    name: "CRLSetCompactSerials",
    enabled_by_default: false,
};

/// `kDiskCacheBackendExperiment`.
pub const DISK_CACHE_BACKEND_EXPERIMENT: Feature = Feature {
    name: "DiskCacheBackendExperiment",
    enabled_by_default: false,
};

/// `kIgnoreHSTSForLocalhost`.
pub const IGNORE_HSTS_FOR_LOCALHOST: Feature = Feature {
    name: "IgnoreHSTSForLocalhost",
    enabled_by_default: true,
};

/// `kRejectNonCompliantHttpHosts`.
pub const REJECT_NON_COMPLIANT_HTTP_HOSTS: Feature = Feature {
    name: "RejectNonCompliantHttpHosts",
    enabled_by_default: true,
};

/// `kSimpleCachePrioritizedCaching`.
pub const SIMPLE_CACHE_PRIORITIZED_CACHING: Feature = Feature {
    name: "SimpleCachePrioritizedCaching",
    enabled_by_default: true,
};

/// `kHstsTopLevelNavigationsOnly`.
pub const HSTS_TOP_LEVEL_NAVIGATIONS_ONLY: Feature = Feature {
    name: "HstsTopLevelNavigationsOnly",
    enabled_by_default: false,
};

/// `kHttpCacheNoVarySearch`.
pub const HTTP_CACHE_NO_VARY_SEARCH: Feature = Feature {
    name: "HttpCacheNoVarySearch",
    enabled_by_default: true,
};

/// `kHttpCacheSkipUnusableEntry`.
pub const HTTP_CACHE_SKIP_UNUSABLE_ENTRY: Feature = Feature {
    name: "HttpCacheSkipUnusableEntry",
    enabled_by_default: true,
};

/// `kReportingApiCorsOriginHeader`.
pub const REPORTING_API_CORS_ORIGIN_HEADER: Feature = Feature {
    name: "ReportingApiCorsOriginHeader",
    enabled_by_default: true,
};

/// `kSelfSignedLocalNetworkInterstitial`.
pub const SELF_SIGNED_LOCAL_NETWORK_INTERSTITIAL: Feature = Feature {
    name: "SelfSignedLocalNetworkInterstitial",
    enabled_by_default: false,
};

/// `kRestrictAbusePorts`.
pub const RESTRICT_ABUSE_PORTS: Feature = Feature {
    name: "RestrictAbusePorts",
    enabled_by_default: false,
};

/// `kRestrictAbusePortsOnLocalhost`.
pub const RESTRICT_ABUSE_PORTS_ON_LOCALHOST: Feature = Feature {
    name: "RestrictAbusePortsOnLocalhost",
    enabled_by_default: true,
};

/// `kVerifyMTCs`.
pub const VERIFY_MT_CS: Feature = Feature {
    name: "VerifyMTCs",
    enabled_by_default: true,
};

/// `kTcpSocketPoolLimitRandomization`.
pub const TCP_SOCKET_POOL_LIMIT_RANDOMIZATION: Feature = Feature {
    name: "TcpSocketPoolLimitRandomization",
    enabled_by_default: true,
};

/// `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER: Feature = Feature {
    name: "NetTaskScheduler",
    enabled_by_default: true,
};

/// `kNetTaskSchedulerHostResolver`.
pub const NET_TASK_SCHEDULER_HOST_RESOLVER: Feature = Feature {
    name: "NetTaskSchedulerHostResolver",
    enabled_by_default: false,
};

/// `kNetTaskSchedulerSimpleDiskCache`.
pub const NET_TASK_SCHEDULER_SIMPLE_DISK_CACHE: Feature = Feature {
    name: "NetTaskSchedulerSimpleDiskCache",
    enabled_by_default: false,
};

/// `kNetTaskSchedulerQuic`.
pub const NET_TASK_SCHEDULER_QUIC: Feature = Feature {
    name: "NetTaskSchedulerQuic",
    enabled_by_default: false,
};

/// `kNetworkServicePerPriorityTaskQueues`.
pub const NETWORK_SERVICE_PER_PRIORITY_TASK_QUEUES: Feature = Feature {
    name: "NetworkServicePerPriorityTaskQueues",
    enabled_by_default: false,
};

/// `kNetTaskSchedulerHttpCache`.
pub const NET_TASK_SCHEDULER_HTTP_CACHE: Feature = Feature {
    name: "NetTaskSchedulerHttpCache",
    enabled_by_default: false,
};

/// `kAdditionalDelayMainJob`.
pub const ADDITIONAL_DELAY_MAIN_JOB: Feature = Feature {
    name: "AdditionalDelayMainJob",
    enabled_by_default: true,
};

/// `kExtendQuicHandshakeTimeout`.
pub const EXTEND_QUIC_HANDSHAKE_TIMEOUT: Feature = Feature {
    name: "ExtendQuicHandshakeTimeout",
    enabled_by_default: false,
};

/// `kQuicIgnoreRedundantOnNetworkMadeDefault`.
pub const QUIC_IGNORE_REDUNDANT_ON_NETWORK_MADE_DEFAULT: Feature = Feature {
    name: "QuicIgnoreRedundantOnNetworkMadeDefault",
    enabled_by_default: true,
};

/// `kQuicLongerIdleConnectionTimeout`.
pub const QUIC_LONGER_IDLE_CONNECTION_TIMEOUT: Feature = Feature {
    name: "QuicLongerIdleConnectionTimeout",
    enabled_by_default: false,
};

/// `kQuicAlwaysCancelPreExistingProbingOnMigration`.
pub const QUIC_ALWAYS_CANCEL_PRE_EXISTING_PROBING_ON_MIGRATION: Feature = Feature {
    name: "QuicAlwaysCancelPreExistingProbingOnMigration",
    enabled_by_default: false,
};

/// `kQuicEnablePortMigration`.
pub const QUIC_ENABLE_PORT_MIGRATION: Feature = Feature {
    name: "QuicEnablePortMigration",
    enabled_by_default: true,
};

/// `kQuicWaitForNewNetworkTimeout`.
pub const QUIC_WAIT_FOR_NEW_NETWORK_TIMEOUT: Feature = Feature {
    name: "QuicWaitForNewNetworkTimeout",
    enabled_by_default: true,
};

/// `kLowerQuicMaxPacketSize`.
pub const LOWER_QUIC_MAX_PACKET_SIZE: Feature = Feature {
    name: "LowerQuicMaxPacketSize",
    enabled_by_default: false,
};

/// `kQuicUseReadMultiple`.
pub const QUIC_USE_READ_MULTIPLE: Feature = Feature {
    name: "QuicUseReadMultiple",
    enabled_by_default: true,
};

/// `kQuicSetPriorityToInternalStream`.
pub const QUIC_SET_PRIORITY_TO_INTERNAL_STREAM: Feature = Feature {
    name: "QuicSetPriorityToInternalStream",
    enabled_by_default: false,
};

/// `kConfigureQuicHints`.
pub const CONFIGURE_QUIC_HINTS: Feature = Feature {
    name: "ConfigureQuicHints",
    enabled_by_default: false,
};

/// `kUpdateIsMainFrameOriginRecentlyAccessed`.
pub const UPDATE_IS_MAIN_FRAME_ORIGIN_RECENTLY_ACCESSED: Feature = Feature {
    name: "UpdateIsMainFrameOriginRecentlyAccessed",
    enabled_by_default: false,
};

/// `kTryQuicByDefault`.
pub const TRY_QUIC_BY_DEFAULT: Feature = Feature {
    name: "TryQuicByDefault",
    enabled_by_default: true,
};

/// `kCloseQuicSessionsOnPreFreeze`.
pub const CLOSE_QUIC_SESSIONS_ON_PRE_FREEZE: Feature = Feature {
    name: "CloseQuicSessionsOnPreFreeze",
    enabled_by_default: true,
};

/// `kIgnoreIpMatching`.
pub const IGNORE_IP_MATCHING: Feature = Feature {
    name: "IgnoreIpMatching",
    enabled_by_default: false,
};

/// `kDohFallbackAllowedWithLocalNameservers`.
pub const DOH_FALLBACK_ALLOWED_WITH_LOCAL_NAMESERVERS: Feature = Feature {
    name: "DohFallbackAllowedWithLocalNameservers",
    enabled_by_default: false,
};

/// `kAddAutomaticWithDohFallbackMode`.
pub const ADD_AUTOMATIC_WITH_DOH_FALLBACK_MODE: Feature = Feature {
    name: "AddAutomaticWithDohFallbackMode",
    enabled_by_default: true,
};

/// `kUseQuicProxiesWithoutWaitingForConnectResponse`.
pub const USE_QUIC_PROXIES_WITHOUT_WAITING_FOR_CONNECT_RESPONSE: Feature = Feature {
    name: "UseQuicProxiesWithoutWaitingForConnectResponse",
    enabled_by_default: false,
};

/// `kEnableBootstrapIPRandomizationForDoh`.
pub const ENABLE_BOOTSTRAP_IP_RANDOMIZATION_FOR_DOH: Feature = Feature {
    name: "EnableBootstrapIPRandomizationForDoh",
    enabled_by_default: true,
};

/// `kDrainSpdySessionSynchronouslyOnRemoteEndpointDisconnect`.
pub const DRAIN_SPDY_SESSION_SYNCHRONOUSLY_ON_REMOTE_ENDPOINT_DISCONNECT: Feature = Feature {
    name: "DrainSpdySessionSynchronouslyOnRemoteEndpointDisconnect",
    enabled_by_default: true,
};

/// `kLogicalClearHttpCache`.
pub const LOGICAL_CLEAR_HTTP_CACHE: Feature = Feature {
    name: "LogicalClearHttpCache",
    enabled_by_default: false,
};

/// `kLogicalClearHttpCacheDoomActiveEntriesAndCapEndTime`.
pub const LOGICAL_CLEAR_HTTP_CACHE_DOOM_ACTIVE_ENTRIES_AND_CAP_END_TIME: Feature = Feature {
    name: "LogicalClearHttpCacheDoomActiveEntriesAndCapEndTime",
    enabled_by_default: true,
};

/// `kSQLitePersistentCookieStoreEarlyInit`.
pub const SQLITE_PERSISTENT_COOKIE_STORE_EARLY_INIT: Feature = Feature {
    name: "SQLitePersistentCookieStoreEarlyInit",
    enabled_by_default: false,
};

/// `kEarlyCookieLoadOnPreconnect`.
pub const EARLY_COOKIE_LOAD_ON_PRECONNECT: Feature = Feature {
    name: "EarlyCookieLoadOnPreconnect",
    enabled_by_default: false,
};

/// `kEnableErrorCodePropagationForPreconnect`.
pub const ENABLE_ERROR_CODE_PROPAGATION_FOR_PRECONNECT: Feature = Feature {
    name: "EnableErrorCodePropagationForPreconnect",
    enabled_by_default: false,
};

/// `kPermitTcpSocketPoolConnectBackupJobs`.
pub const PERMIT_TCP_SOCKET_POOL_CONNECT_BACKUP_JOBS: Feature = Feature {
    name: "PermitTcpSocketPoolConnectBackupJobs",
    enabled_by_default: true,
};

/// `kIgnoreQuicCryptoConfigMemoryPressure`.
pub const IGNORE_QUIC_CRYPTO_CONFIG_MEMORY_PRESSURE: Feature = Feature {
    name: "IgnoreQuicCryptoConfigMemoryPressure",
    enabled_by_default: true,
};

/// `kIgnoreQuicCryptoConfigMemoryPressureForDoh`.
pub const IGNORE_QUIC_CRYPTO_CONFIG_MEMORY_PRESSURE_FOR_DOH: Feature = Feature {
    name: "IgnoreQuicCryptoConfigMemoryPressureForDoh",
    enabled_by_default: true,
};

/// `kIgnoreMemoryPressureForSslClientSessionCache`.
pub const IGNORE_MEMORY_PRESSURE_FOR_SSL_CLIENT_SESSION_CACHE: Feature = Feature {
    name: "IgnoreMemoryPressureForSslClientSessionCache",
    enabled_by_default: false,
};

/// `kCookieParseRejectEmptyNameAmbiguous`.
pub const COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS: Feature = Feature {
    name: "CookieParseRejectEmptyNameAmbiguous",
    enabled_by_default: true,
};

/// `kEnablePrivateVerificationTokens`.
pub const ENABLE_PRIVATE_VERIFICATION_TOKENS: Feature = Feature {
    name: "EnablePrivateVerificationTokens",
    enabled_by_default: false,
};

/// `kAddTLSServerHandshakePadding`.
pub const ADD_TLS_SERVER_HANDSHAKE_PADDING: Feature = Feature {
    name: "AddTLSServerHandshakePadding",
    enabled_by_default: false,
};

/// `kNoVarySearchCacheLoadOnSeparateTaskRunner`.
pub const NO_VARY_SEARCH_CACHE_LOAD_ON_SEPARATE_TASK_RUNNER: Feature = Feature {
    name: "NoVarySearchCacheLoadOnSeparateTaskRunner",
    enabled_by_default: false,
};

/// `kTestRootStore`.
pub const TEST_ROOT_STORE: Feature = Feature {
    name: "TestRootStore",
    enabled_by_default: false,
};

/// `kCacheCertVerification`.
pub const CACHE_CERT_VERIFICATION: Feature = Feature {
    name: "CacheCertVerification",
    enabled_by_default: true,
};

/// `kEnableBackendCleanupTrackerOnHttpCache`.
pub const ENABLE_BACKEND_CLEANUP_TRACKER_ON_HTTP_CACHE: Feature = Feature {
    name: "EnableBackendCleanupTrackerOnHttpCache",
    enabled_by_default: true,
};

/// `kPartitionWebSocketEndpointLocksByNetworkAnonymizationKey`.
pub const PARTITION_WEB_SOCKET_ENDPOINT_LOCKS_BY_NETWORK_ANONYMIZATION_KEY: Feature = Feature {
    name: "PartitionWebSocketEndpointLocksByNetworkAnonymizationKey",
    enabled_by_default: true,
};

/// `kInitialDelayForBrokenAlternativeService`.
pub const INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE: Feature = Feature {
    name: "InitialDelayForBrokenAlternativeService",
    enabled_by_default: true,
};

/// `kPersistBrokenAlternativeServices`.
pub const PERSIST_BROKEN_ALTERNATIVE_SERVICES: Feature = Feature {
    name: "PersistBrokenAlternativeServices",
    enabled_by_default: true,
};

/// `kMaxDelayForBrokenAlternativeService`.
pub const MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE: Feature = Feature {
    name: "MaxDelayForBrokenAlternativeService",
    enabled_by_default: true,
};

/// `kQuicSocketSendBufferSize`.
pub const QUIC_SOCKET_SEND_BUFFER_SIZE: Feature = Feature {
    name: "QuicSocketSendBufferSize",
    enabled_by_default: false,
};

/// `kShaderDiskCacheBackendExperiment`.
pub const SHADER_DISK_CACHE_BACKEND_EXPERIMENT: Feature = Feature {
    name: "ShaderDiskCacheBackendExperiment",
    enabled_by_default: false,
};

/// `kCookieMonsterPerKeyDelete`.
pub const COOKIE_MONSTER_PER_KEY_DELETE: Feature = Feature {
    name: "CookieMonsterPerKeyDelete",
    enabled_by_default: false,
};

/// `kCookieProcessBoundEncryptOnlyImportant`.
pub const COOKIE_PROCESS_BOUND_ENCRYPT_ONLY_IMPORTANT: Feature = Feature {
    name: "CookieProcessBoundEncryptOnlyImportant",
    enabled_by_default: false,
};

/// `kHttpChunkedDecoderInRust`.
pub const HTTP_CHUNKED_DECODER_IN_RUST: Feature = Feature {
    name: "HttpChunkedDecoderInRust",
    enabled_by_default: false,
};

/// `kPostHandshakeIpPoolingAllEndpoints`.
pub const POST_HANDSHAKE_IP_POOLING_ALL_ENDPOINTS: Feature = Feature {
    name: "PostHandshakeIpPoolingAllEndpoints",
    enabled_by_default: false,
};

/// `kProactiveIpPoolingForInFlightJobs`.
pub const PROACTIVE_IP_POOLING_FOR_IN_FLIGHT_JOBS: Feature = Feature {
    name: "ProactiveIpPoolingForInFlightJobs",
    enabled_by_default: false,
};

/// `kPosixUdpEmulatedConnect`.
pub const POSIX_UDP_EMULATED_CONNECT: Feature = Feature {
    name: "PosixUdpEmulatedConnect",
    enabled_by_default: false,
};

/// `kClearBrokenAlternativeServicesOnDefaultNetworkChange`.
pub const CLEAR_BROKEN_ALTERNATIVE_SERVICES_ON_DEFAULT_NETWORK_CHANGE: Feature = Feature {
    name: "ClearBrokenAlternativeServicesOnDefaultNetworkChange",
    enabled_by_default: false,
};

/// `kRustBrotliInNet`.
pub const RUST_BROTLI_IN_NET: Feature = Feature {
    name: "RustBrotliInNet",
    enabled_by_default: false,
};

/// `kRustZlibInNet`.
pub const RUST_ZLIB_IN_NET: Feature = Feature {
    name: "RustZlibInNet",
    enabled_by_default: false,
};

/// `kRustZlibInWebSockets`.
pub const RUST_ZLIB_IN_WEB_SOCKETS: Feature = Feature {
    name: "RustZlibInWebSockets",
    enabled_by_default: false,
};

/// `kRestrictProxyPorts`.
pub const RESTRICT_PROXY_PORTS: Feature = Feature {
    name: "RestrictProxyPorts",
    enabled_by_default: true,
};

/// `kRejectHttp09FromHttpProxy`.
pub const REJECT_HTTP09_FROM_HTTP_PROXY: Feature = Feature {
    name: "RejectHttp09FromHttpProxy",
    enabled_by_default: true,
};

/// `kValidateNegotiateTargetPrincipalHost`.
pub const VALIDATE_NEGOTIATE_TARGET_PRINCIPAL_HOST: Feature = Feature {
    name: "ValidateNegotiateTargetPrincipalHost",
    enabled_by_default: true,
};

/// `kValidateNegotiateCnameAllowlist`.
pub const VALIDATE_NEGOTIATE_CNAME_ALLOWLIST: Feature = Feature {
    name: "ValidateNegotiateCnameAllowlist",
    enabled_by_default: true,
};

/// `kAssumeQuicBrokenUntilVerifiedOnCurrentNetwork`.
pub const ASSUME_QUIC_BROKEN_UNTIL_VERIFIED_ON_CURRENT_NETWORK: Feature = Feature {
    name: "AssumeQuicBrokenUntilVerifiedOnCurrentNetwork",
    enabled_by_default: false,
};

/// `kAllowInvalidCertificateSerialNumbers`.
pub const ALLOW_INVALID_CERTIFICATE_SERIAL_NUMBERS: Feature = Feature {
    name: "AllowInvalidCertificateSerialNumbers",
    enabled_by_default: false,
};

/// `kQuicDefaultPragueCubic`.
pub const QUIC_DEFAULT_PRAGUE_CUBIC: Feature = Feature {
    name: "QuicDefaultPragueCubic",
    enabled_by_default: false,
};

/// `kBlockCredentialsInPacFileFetcher`.
pub const BLOCK_CREDENTIALS_IN_PAC_FILE_FETCHER: Feature = Feature {
    name: "BlockCredentialsInPacFileFetcher",
    enabled_by_default: true,
};

/// `kRejectNonLeafEcdsaP256ForKnownRoots`.
pub const REJECT_NON_LEAF_ECDSA_P256_FOR_KNOWN_ROOTS: Feature = Feature {
    name: "RejectNonLeafEcdsaP256ForKnownRoots",
    enabled_by_default: true,
};

/// `kWebSocketExtensionParserInRust`.
pub const WEB_SOCKET_EXTENSION_PARSER_IN_RUST: Feature = Feature {
    name: "WebSocketExtensionParserInRust",
    enabled_by_default: false,
};

/// `kCookieIgnoreMaxAgeWithLeadingPlus`.
pub const COOKIE_IGNORE_MAX_AGE_WITH_LEADING_PLUS: Feature = Feature {
    name: "CookieIgnoreMaxAgeWithLeadingPlus",
    enabled_by_default: true,
};

/// `kIPBlockRuleSchemeFixes`.
pub const IP_BLOCK_RULE_SCHEME_FIXES: Feature = Feature {
    name: "IPBlockRuleSchemeFixes",
    enabled_by_default: false,
};

/// `kTLSKeyExchangeECCPreferP384`.
pub const TLS_KEY_EXCHANGE_ECC_PREFER_P384: Feature = Feature {
    name: "TLSKeyExchangeECCPreferP384",
    enabled_by_default: false,
};

/// `kOptimizedAndroidIPSorting`.
pub const OPTIMIZED_ANDROID_IP_SORTING: Feature = Feature {
    name: "OptimizedAndroidIPSorting",
    enabled_by_default: false,
};

/// `kSuppressTLS12FalseStart`.
pub const SUPPRESS_TLS12_FALSE_START: Feature = Feature {
    name: "SuppressTLS12FalseStart",
    enabled_by_default: true,
};

/// `kCleanupLegacyNetworkAnonymizationKeys`.
pub const CLEANUP_LEGACY_NETWORK_ANONYMIZATION_KEYS: Feature = Feature {
    name: "CleanupLegacyNetworkAnonymizationKeys",
    enabled_by_default: false,
};

/// `kDisableNtlmV1`.
pub const DISABLE_NTLM_V1: Feature = Feature {
    name: "DisableNtlmV1",
    enabled_by_default: false,
};

// Options of the enum parameters.

/// `kPreconnectInitialPriorityOptions`.
pub const PRECONNECT_INITIAL_PRIORITY_OPTIONS: [(&str, RequestPriority); 3] = [
    ("idle", RequestPriority::Idle),
    ("low", RequestPriority::Low),
    ("medium", RequestPriority::Medium),
];

/// `kDiskCacheBackendOptions`.
pub const DISK_CACHE_BACKEND_OPTIONS: [(&str, DiskCacheBackend); 4] = [
    ("default", DiskCacheBackend::Default),
    ("simple", DiskCacheBackend::Simple),
    ("blockfile", DiskCacheBackend::Blockfile),
    ("sql", DiskCacheBackend::Sql),
];

/// `kNoVarySearchCacheLoadOnSeparateTaskRunnerOptions`.
pub const NO_VARY_SEARCH_CACHE_LOAD_ON_SEPARATE_TASK_RUNNER_OPTIONS: [(&str, TaskPriority); 3] = [
    ("BEST_EFFORT", TaskPriority::BestEffort),
    ("USER_VISIBLE", TaskPriority::UserVisible),
    ("USER_BLOCKING", TaskPriority::UserBlocking),
];

/// `kShaderDiskCacheBackendTypeOptions`.
pub const SHADER_DISK_CACHE_BACKEND_TYPE_OPTIONS: [(&str, DiskCacheBackend); 2] = [
    ("default", DiskCacheBackend::Default),
    ("simple", DiskCacheBackend::Simple),
];

// Feature parameters.

/// `kUseStaleConnectorsForOptimisticDns`, a parameter of `kOptimisticDnsForTcp`.
pub const USE_STALE_CONNECTORS_FOR_OPTIMISTIC_DNS: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMISTIC_DNS_FOR_TCP,
    name: "use_stale_connectors",
    default: true,
};

/// `kAddressSorterConnectCacheMaxNetworks`, a parameter of `kAddressSorterConnectCache`.
pub const ADDRESS_SORTER_CONNECT_CACHE_MAX_NETWORKS: FeatureParam<usize> = FeatureParam {
    feature: &ADDRESS_SORTER_CONNECT_CACHE,
    name: "AddressSorterConnectCacheMaxNetworks",
    default: 2,
};

/// `kAddressSorterConnectCacheMaxNaksPerNetwork`, a parameter of `kAddressSorterConnectCache`.
pub const ADDRESS_SORTER_CONNECT_CACHE_MAX_NAKS_PER_NETWORK: FeatureParam<usize> = FeatureParam {
    feature: &ADDRESS_SORTER_CONNECT_CACHE,
    name: "AddressSorterConnectCacheMaxNaksPerNetwork",
    default: 16,
};

/// `kAddressSorterConnectCacheMaxPredictionsPerPartition`, a parameter of `kAddressSorterConnectCache`.
pub const ADDRESS_SORTER_CONNECT_CACHE_MAX_PREDICTIONS_PER_PARTITION: FeatureParam<usize> =
    FeatureParam {
        feature: &ADDRESS_SORTER_CONNECT_CACHE,
        name: "AddressSorterConnectCacheMaxPredictionsPerPartition",
        default: 1024,
    };

/// `kDnsPlatformCancelPreviousAttemptOnRetry`, a parameter of `kDnsPlatformFailFastAndRetry`.
pub const DNS_PLATFORM_CANCEL_PREVIOUS_ATTEMPT_ON_RETRY: FeatureParam<bool> = FeatureParam {
    feature: &DNS_PLATFORM_FAIL_FAST_AND_RETRY,
    name: "cancel_previous_attempt_on_retry",
    default: false,
};

/// `kUseDnsHttpsSvcbEnforceSecureResponse`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_ENFORCE_SECURE_RESPONSE: FeatureParam<bool> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbEnforceSecureResponse",
    default: false,
};

/// `kUseDnsHttpsSvcbInsecureExtraTimeMax`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX: FeatureParam<TimeDelta> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbInsecureExtraTimeMax",
    default: TimeDelta::from_millis(50),
};

/// `kUseDnsHttpsSvcbInsecureExtraTimePercent`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_PERCENT: FeatureParam<i32> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbInsecureExtraTimePercent",
    default: 20,
};

/// `kUseDnsHttpsSvcbInsecureExtraTimeMin`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MIN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbInsecureExtraTimeMin",
    default: TimeDelta::from_millis(5),
};

/// `kUseDnsHttpsSvcbSecureExtraTimeMax`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MAX: FeatureParam<TimeDelta> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbSecureExtraTimeMax",
    default: TimeDelta::from_millis(50),
};

/// `kUseDnsHttpsSvcbSecureExtraTimePercent`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_PERCENT: FeatureParam<i32> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbSecureExtraTimePercent",
    default: 20,
};

/// `kUseDnsHttpsSvcbSecureExtraTimeMin`, a parameter of `kUseDnsHttpsSvcb`.
pub const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MIN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &USE_DNS_HTTPS_SVCB,
    name: "UseDnsHttpsSvcbSecureExtraTimeMin",
    default: TimeDelta::from_millis(5),
};

/// `kEnableIntermediateDnsResultsSortTransactionsIndividually`, a parameter of `kEnableIntermediateDnsResults`.
pub const ENABLE_INTERMEDIATE_DNS_RESULTS_SORT_TRANSACTIONS_INDIVIDUALLY: FeatureParam<bool> =
    FeatureParam {
        feature: &ENABLE_INTERMEDIATE_DNS_RESULTS,
        name: "EnableIntermediateDnsResultsSortTransactionsIndividually",
        default: true,
    };

/// `kKeepHostResolverJobAliveForCacheTimeout`, a parameter of `kKeepHostResolverJobAliveForCache`.
pub const KEEP_HOST_RESOLVER_JOB_ALIVE_FOR_CACHE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &KEEP_HOST_RESOLVER_JOB_ALIVE_FOR_CACHE,
    name: "KeepHostResolverJobAliveForCacheTimeout",
    default: TimeDelta::from_secs(2),
};

/// `kIPv6FallbackTime`, a parameter of `kAdjustIPv6FallbackTime`.
pub const IPV6_FALLBACK_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ADJUST_IPV6_FALLBACK_TIME,
    name: "fallback_time",
    default: TimeDelta::from_millis(100),
};

/// `kIPv6FallbackRTTMultiplier`, a parameter of `kIPv6FallbackBasedOnRTT`.
pub const IPV6_FALLBACK_RTT_MULTIPLIER: FeatureParam<f64> = FeatureParam {
    feature: &IPV6_FALLBACK_BASED_ON_RTT,
    name: "IPv6FallbackRTTMultiplier",
    default: 1.1,
};

/// `kIPv6FallbackMin`, a parameter of `kIPv6FallbackBasedOnRTT`.
pub const IPV6_FALLBACK_MIN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &IPV6_FALLBACK_BASED_ON_RTT,
    name: "IPv6FallbackMin",
    default: TimeDelta::from_millis(50),
};

/// `kIPv6FallbackMax`, a parameter of `kIPv6FallbackBasedOnRTT`.
pub const IPV6_FALLBACK_MAX: FeatureParam<TimeDelta> = FeatureParam {
    feature: &IPV6_FALLBACK_BASED_ON_RTT,
    name: "IPv6FallbackMax",
    default: TimeDelta::from_millis(1500),
};

/// `kRendererAccessibleHttpCacheWalMode`, a parameter of `kRendererAccessibleHttpCache`.
pub const RENDERER_ACCESSIBLE_HTTP_CACHE_WAL_MODE: FeatureParam<bool> = FeatureParam {
    feature: &RENDERER_ACCESSIBLE_HTTP_CACHE,
    name: "RendererAccessibleHttpCacheWalMode",
    default: true,
};

/// `kRecentHTTPThresholdInSeconds`, a parameter of `kNetworkQualityEstimator`.
pub const RECENT_HTTP_THRESHOLD_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &NETWORK_QUALITY_ESTIMATOR,
    name: "RecentHTTPThresholdInSeconds",
    default: -1,
};

/// `kRecentTransportThresholdInSeconds`, a parameter of `kNetworkQualityEstimator`.
pub const RECENT_TRANSPORT_THRESHOLD_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &NETWORK_QUALITY_ESTIMATOR,
    name: "RecentTransportThresholdInSeconds",
    default: -1,
};

/// `kRecentEndToEndThresholdInSeconds`, a parameter of `kNetworkQualityEstimator`.
pub const RECENT_END_TO_END_THRESHOLD_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &NETWORK_QUALITY_ESTIMATOR,
    name: "RecentEndToEndThresholdInSeconds",
    default: -1,
};

/// `kCountNewObservationsReceivedComputeEct`, a parameter of `kNetworkQualityEstimator`.
pub const COUNT_NEW_OBSERVATIONS_RECEIVED_COMPUTE_ECT: FeatureParam<i32> = FeatureParam {
    feature: &NETWORK_QUALITY_ESTIMATOR,
    name: "CountNewObservationsReceivedComputeEct",
    default: 50,
};

/// `kObservationBufferSize`, a parameter of `kNetworkQualityEstimator`.
pub const OBSERVATION_BUFFER_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &NETWORK_QUALITY_ESTIMATOR,
    name: "ObservationBufferSize",
    default: 300,
};

/// `kEffectiveConnectionTypeRecomputationInterval`, a parameter of `kNetworkQualityEstimator`.
pub const EFFECTIVE_CONNECTION_TYPE_RECOMPUTATION_INTERVAL: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &NETWORK_QUALITY_ESTIMATOR,
        name: "EffectiveConnectionTypeRecomputationInterval",
        default: TimeDelta::from_secs(10),
    };

/// `kIdleTimeoutInSeconds`, a parameter of `kSearchEnginePreconnect2`.
pub const IDLE_TIMEOUT_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "IdleTimeoutInSeconds",
    default: 30,
};

/// `kShortSessionThreshold`, a parameter of `kSearchEnginePreconnect2`.
pub const SHORT_SESSION_THRESHOLD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "MaxShortSessionThreshold",
    default: TimeDelta::from_secs(30),
};

/// `kMaxPreconnectRetryInterval`, a parameter of `kSearchEnginePreconnect2`.
pub const MAX_PRECONNECT_RETRY_INTERVAL: FeatureParam<i32> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "MaxPreconnectRetryInterval",
    default: 30,
};

/// `kPingIntervalInSeconds`, a parameter of `kSearchEnginePreconnect2`.
pub const PING_INTERVAL_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "PingIntervalInSeconds",
    default: 27,
};

/// `kQuicConnectionOptions`, a parameter of `kSearchEnginePreconnect2`.
pub const QUIC_CONNECTION_OPTIONS: FeatureParam<&'static str> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "QuicConnectionOptions",
    default: "ECCP",
};

/// `kFallbackInLowPowerMode`, a parameter of `kSearchEnginePreconnect2`.
pub const FALLBACK_IN_LOW_POWER_MODE: FeatureParam<bool> = FeatureParam {
    feature: &SEARCH_ENGINE_PRECONNECT2,
    name: "FallbackInLowPowerMode",
    default: false,
};

/// `kQuicPreconnectInitialRttParam`, a parameter of `kQuicPreconnectInitialRtt`.
pub const QUIC_PRECONNECT_INITIAL_RTT_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &QUIC_PRECONNECT_INITIAL_RTT,
    name: "QuicPreconnectInitialRttParam",
    default: TimeDelta::from_millis(25),
};

/// `kPreconnectInitialPriority`, a parameter of `kPreconnectPriorityBoost`.
pub const PRECONNECT_INITIAL_PRIORITY: EnumFeatureParam<RequestPriority> = EnumFeatureParam {
    feature: &PRECONNECT_PRIORITY_BOOST,
    name: "PreconnectInitialPriority",
    default: RequestPriority::Idle,
    options: &PRECONNECT_INITIAL_PRIORITY_OPTIONS,
};

/// `kPromoteActiveQuicJobPriorityOnAttach`, a parameter of `kPreconnectPriorityBoost`.
pub const PROMOTE_ACTIVE_QUIC_JOB_PRIORITY_ON_ATTACH: FeatureParam<bool> = FeatureParam {
    feature: &PRECONNECT_PRIORITY_BOOST,
    name: "PromoteActiveQuicJobPriorityOnAttach",
    default: true,
};

/// `kAvoidEntryCreationForNoStoreCacheSize`, a parameter of `kAvoidEntryCreationForNoStore`.
pub const AVOID_ENTRY_CREATION_FOR_NO_STORE_CACHE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &AVOID_ENTRY_CREATION_FOR_NO_STORE,
    name: "AvoidEntryCreationForNoStoreCacheSize",
    default: 1000,
};

/// `kAsyncDnsQuicJobFastFail`, a parameter of `kAsyncDnsQuicJob`.
pub const ASYNC_DNS_QUIC_JOB_FAST_FAIL: FeatureParam<bool> = FeatureParam {
    feature: &ASYNC_DNS_QUIC_JOB,
    name: "AsyncDnsQuicJobFastFail",
    default: false,
};

/// `kAsyncDnsQuicJobSortTransactionsIndividually`, a parameter of `kAsyncDnsQuicJob`.
pub const ASYNC_DNS_QUIC_JOB_SORT_TRANSACTIONS_INDIVIDUALLY: FeatureParam<bool> = FeatureParam {
    feature: &ASYNC_DNS_QUIC_JOB,
    name: "AsyncDnsQuicJobSortTransactionsIndividually",
    default: true,
};

/// `kAsyncDnsQuicJobKeepHostResolverJobAliveForCache`, a parameter of `kAsyncDnsQuicJob`.
pub const ASYNC_DNS_QUIC_JOB_KEEP_HOST_RESOLVER_JOB_ALIVE_FOR_CACHE: FeatureParam<bool> =
    FeatureParam {
        feature: &ASYNC_DNS_QUIC_JOB,
        name: "AsyncDnsQuicJobKeepHostResolverJobAliveForCache",
        default: true,
    };

/// `kAsyncDnsQuicJobAbortOnNetworkChange`, a parameter of `kAsyncDnsQuicJob`.
pub const ASYNC_DNS_QUIC_JOB_ABORT_ON_NETWORK_CHANGE: FeatureParam<bool> = FeatureParam {
    feature: &ASYNC_DNS_QUIC_JOB,
    name: "AsyncDnsQuicJobAbortOnNetworkChange",
    default: true,
};

/// `kQuicSlowTimerDelay`, a parameter of `kAdjustQuicSlowTimerDelay`.
pub const QUIC_SLOW_TIMER_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ADJUST_QUIC_SLOW_TIMER_DELAY,
    name: "QuicSlowTimerDelay",
    default: TimeDelta::from_millis(300),
};

/// `kQuicSlowTimerRTTMultiplier`, a parameter of `kQuicSlowTimerBasedOnRTT`.
pub const QUIC_SLOW_TIMER_RTT_MULTIPLIER: FeatureParam<f64> = FeatureParam {
    feature: &QUIC_SLOW_TIMER_BASED_ON_RTT,
    name: "QuicSlowTimerRTTMultiplier",
    default: 1.5,
};

/// `kQuicSlowTimerMin`, a parameter of `kQuicSlowTimerBasedOnRTT`.
pub const QUIC_SLOW_TIMER_MIN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &QUIC_SLOW_TIMER_BASED_ON_RTT,
    name: "QuicSlowTimerMin",
    default: TimeDelta::from_millis(50),
};

/// `kQuicSlowTimerMax`, a parameter of `kQuicSlowTimerBasedOnRTT`.
pub const QUIC_SLOW_TIMER_MAX: FeatureParam<TimeDelta> = FeatureParam {
    feature: &QUIC_SLOW_TIMER_BASED_ON_RTT,
    name: "QuicSlowTimerMax",
    default: TimeDelta::from_millis(1500),
};

/// `kMaxReportBodySizeKB`, a parameter of `kExcludeLargeBodyReports`.
pub const MAX_REPORT_BODY_SIZE_KB: FeatureParam<usize> = FeatureParam {
    feature: &EXCLUDE_LARGE_BODY_REPORTS,
    name: "max_report_body_size_kb",
    default: 1024,
};

/// `kDeviceBoundSessionsSigningQuota`, a parameter of `kDeviceBoundSessions`.
pub const DEVICE_BOUND_SESSIONS_SIGNING_QUOTA: FeatureParam<bool> = FeatureParam {
    feature: &DEVICE_BOUND_SESSIONS,
    name: "RefreshQuota",
    default: true,
};

/// `kDeviceBoundSessionsCheckSubdomainRegistration`, a parameter of `kDeviceBoundSessions`.
pub const DEVICE_BOUND_SESSIONS_CHECK_SUBDOMAIN_REGISTRATION: FeatureParam<bool> = FeatureParam {
    feature: &DEVICE_BOUND_SESSIONS,
    name: "CheckSubdomainRegistration",
    default: true,
};

/// `kDeviceBoundSessionsSchemaVersion`, a parameter of `kDeviceBoundSessions`.
pub const DEVICE_BOUND_SESSIONS_SCHEMA_VERSION: FeatureParam<i32> = FeatureParam {
    feature: &DEVICE_BOUND_SESSIONS,
    name: "SchemaVersion",
    default: 3,
};

/// `kDeviceBoundSessionsFederatedRegistrationCheckWellKnown`, a parameter of `kDeviceBoundSessionsFederatedRegistration`.
pub const DEVICE_BOUND_SESSIONS_FEDERATED_REGISTRATION_CHECK_WELL_KNOWN: FeatureParam<bool> =
    FeatureParam {
        feature: &DEVICE_BOUND_SESSIONS_FEDERATED_REGISTRATION,
        name: "CheckWellKnown",
        default: true,
    };

/// `kDiskCacheBackendParam`, a parameter of `kDiskCacheBackendExperiment`.
pub const DISK_CACHE_BACKEND_PARAM: EnumFeatureParam<DiskCacheBackend> = EnumFeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "backend",
    default: DiskCacheBackend::Sql,
    options: &DISK_CACHE_BACKEND_OPTIONS,
};

/// `kDiskCacheBackendResetCacheOnGroupChange`, a parameter of `kDiskCacheBackendExperiment`.
pub const DISK_CACHE_BACKEND_RESET_CACHE_ON_GROUP_CHANGE: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "DiskCacheBackendResetCacheOnGroupChange",
    default: false,
};

/// `kSqlDiskCacheForceCheckpointThreshold`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_FORCE_CHECKPOINT_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheForceCheckpointThreshold",
    default: 2000,
};

/// `kSqlDiskCacheIdleCheckpointThreshold`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_IDLE_CHECKPOINT_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheIdleCheckpointThreshold",
    default: 1000,
};

/// `kSqlDiskCacheOptimisticWriteBufferSize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_OPTIMISTIC_WRITE_BUFFER_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheOptimisticWriteBufferSize",
    default: 32 * 1024 * 1024,
};

/// `kSqlDiskCacheWalMode`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_WAL_MODE: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheWalMode",
    default: false,
};

/// `kSqlDiskCacheSynchronousOff`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SYNCHRONOUS_OFF: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheSynchronousOff",
    default: true,
};

/// `kSqlDiskCacheShardCount`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SHARD_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheShardCount",
    default: 3,
};

/// `kSqlDiskCacheLoadIndexOnInit`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_LOAD_INDEX_ON_INIT: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheLoadIndexOnInit",
    default: false,
};

/// `kSqlDiskCacheMaxWriteBufferTotalSize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_MAX_WRITE_BUFFER_TOTAL_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheMaxWriteBufferTotalSize",
    default: 32 * 1024 * 1024,
};

/// `kSqlDiskCacheMaxWriteBufferSizePerEntry`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_MAX_WRITE_BUFFER_SIZE_PER_ENTRY: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheMaxWriteBufferSizePerEntry",
    default: 512 * 1024,
};

/// `kSqlDiskCacheMaxReadBufferTotalSize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_MAX_READ_BUFFER_TOTAL_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheMaxReadBufferTotalSize",
    default: 32 * 1024 * 1024,
};

/// `kSqlDiskCacheMaxSharedCacheCopyEntrySize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_MAX_SHARED_CACHE_COPY_ENTRY_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheMaxSharedCacheCopyEntrySize",
    default: 1024 * 1024,
};

/// `kSqlDiskCacheSharedCacheReadBufferSize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SHARED_CACHE_READ_BUFFER_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheSharedCacheReadBufferSize",
    default: 512 * 1024,
};

/// `kSqlDiskCacheSerialCheckpoint`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SERIAL_CHECKPOINT: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheSerialCheckpoint",
    default: true,
};

/// `kSqlDiskCacheSerialInitialize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SERIAL_INITIALIZE: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheSerialInitialize",
    default: true,
};

/// `kSqlDiskCacheSizeAndPriorityAwareEviction`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_SIZE_AND_PRIORITY_AWARE_EVICTION: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheSizeAndPriorityAwareEviction",
    default: true,
};

/// `kSqlDiskCacheReleaseMemoryAfterWrites`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_RELEASE_MEMORY_AFTER_WRITES: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheReleaseMemoryAfterWrites",
    default: true,
};

/// `kSqlDiskCacheCacheSize`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_CACHE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheCacheSize",
    default: 0,
};

/// `kSqlDiskCacheConsolidatedInMemoryIndex`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_CONSOLIDATED_IN_MEMORY_INDEX: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheConsolidatedInMemoryIndex",
    default: true,
};

/// `kSqlDiskCacheIncrementalVacuum`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_INCREMENTAL_VACUUM: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheIncrementalVacuum",
    default: true,
};

/// `kSqlDiskCacheIncrementalVacuumPageCount`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_INCREMENTAL_VACUUM_PAGE_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheIncrementalVacuumPageCount",
    default: 100,
};

/// `kSqlDiskCacheReduceUma`, a parameter of `kDiskCacheBackendExperiment`.
pub const SQL_DISK_CACHE_REDUCE_UMA: FeatureParam<bool> = FeatureParam {
    feature: &DISK_CACHE_BACKEND_EXPERIMENT,
    name: "SqlDiskCacheReduceUma",
    default: false,
};

/// `kSimpleCachePrioritizedCachingPrioritizationFactor`, a parameter of `kSimpleCachePrioritizedCaching`.
pub const SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_FACTOR: FeatureParam<i32> =
    FeatureParam {
        feature: &SIMPLE_CACHE_PRIORITIZED_CACHING,
        name: "SimpleCachePrioritizedCachingPrioritizationFactor",
        default: 10,
    };

/// `kSimpleCachePrioritizedCachingPrioritizationPeriod`, a parameter of `kSimpleCachePrioritizedCaching`.
pub const SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_PERIOD: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &SIMPLE_CACHE_PRIORITIZED_CACHING,
        name: "SimpleCachePrioritizedCachingPrioritizationPeriod",
        default: TimeDelta::from_days(1),
    };

/// `kHttpCacheNoVarySearchCacheMaxEntries`, a parameter of `kHttpCacheNoVarySearch`.
pub const HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_ENTRIES: FeatureParam<usize> = FeatureParam {
    feature: &HTTP_CACHE_NO_VARY_SEARCH,
    name: "max_entries",
    default: 1000,
};

/// `kHttpCacheNoVarySearchCacheMaxPartitionEntries`, a parameter of `kHttpCacheNoVarySearch`.
pub const HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_PARTITION_ENTRIES: FeatureParam<usize> =
    FeatureParam {
        feature: &HTTP_CACHE_NO_VARY_SEARCH,
        name: "HttpCacheNoVarySearchCacheMaxPartitionEntries",
        default: 100,
    };

/// `kHttpCacheNoVarySearchCacheMaxPartitions`, a parameter of `kHttpCacheNoVarySearch`.
pub const HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_PARTITIONS: FeatureParam<usize> = FeatureParam {
    feature: &HTTP_CACHE_NO_VARY_SEARCH,
    name: "HttpCacheNoVarySearchCacheMaxPartitions",
    default: 100,
};

/// `kHttpCacheNoVarySearchPersistenceEnabled`, a parameter of `kHttpCacheNoVarySearch`.
pub const HTTP_CACHE_NO_VARY_SEARCH_PERSISTENCE_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &HTTP_CACHE_NO_VARY_SEARCH,
    name: "persistence_enabled",
    default: true,
};

/// `kTcpSocketPoolLimitRandomizationBase`, a parameter of `kTcpSocketPoolLimitRandomization`.
pub const TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_BASE: FeatureParam<f64> = FeatureParam {
    feature: &TCP_SOCKET_POOL_LIMIT_RANDOMIZATION,
    name: "TcpSocketPoolLimitRandomizationBase",
    default: 0.000001,
};

/// `kTcpSocketPoolLimitRandomizationMinimum`, a parameter of `kTcpSocketPoolLimitRandomization`.
pub const TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_MINIMUM: FeatureParam<f64> = FeatureParam {
    feature: &TCP_SOCKET_POOL_LIMIT_RANDOMIZATION,
    name: "TcpSocketPoolLimitRandomizationMinimum",
    default: 0.01,
};

/// `kTcpSocketPoolLimitRandomizationNoise`, a parameter of `kTcpSocketPoolLimitRandomization`.
pub const TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_NOISE: FeatureParam<f64> = FeatureParam {
    feature: &TCP_SOCKET_POOL_LIMIT_RANDOMIZATION,
    name: "TcpSocketPoolLimitRandomizationNoise",
    default: 0.2,
};

/// `kNetTaskSchedulerHttpProxyConnectJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_HTTP_PROXY_CONNECT_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "http_proxy_connect_job",
    default: true,
};

/// `kNetTaskSchedulerHttpStreamFactoryJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_HTTP_STREAM_FACTORY_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "http_stream_factory_job",
    default: true,
};

/// `kNetTaskSchedulerHttpStreamFactoryJobController`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_HTTP_STREAM_FACTORY_JOB_CONTROLLER: FeatureParam<bool> =
    FeatureParam {
        feature: &NET_TASK_SCHEDULER,
        name: "http_stream_factory_job_controller",
        default: true,
    };

/// `kNetTaskSchedulerURLRequestErrorJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_URL_REQUEST_ERROR_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "url_request_error_job",
    default: true,
};

/// `kNetTaskSchedulerURLRequestHttpJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_URL_REQUEST_HTTP_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "url_request_http_job",
    default: true,
};

/// `kNetTaskSchedulerURLRequestJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_URL_REQUEST_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "url_request_job",
    default: true,
};

/// `kNetTaskSchedulerURLRequestRedirectJob`, a parameter of `kNetTaskScheduler`.
pub const NET_TASK_SCHEDULER_URL_REQUEST_REDIRECT_JOB: FeatureParam<bool> = FeatureParam {
    feature: &NET_TASK_SCHEDULER,
    name: "url_request_redirect_job",
    default: true,
};

/// `kAdditionalDelay`, a parameter of `kAdditionalDelayMainJob`.
pub const ADDITIONAL_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ADDITIONAL_DELAY_MAIN_JOB,
    name: "AdditionalDelay",
    default: TimeDelta::from_millis(50),
};

/// `kDelayMainJobWithAvailableSpdySession`, a parameter of `kAdditionalDelayMainJob`.
pub const DELAY_MAIN_JOB_WITH_AVAILABLE_SPDY_SESSION: FeatureParam<bool> = FeatureParam {
    feature: &ADDITIONAL_DELAY_MAIN_JOB,
    name: "DelayMainJobWithAvailableSpdySession",
    default: false,
};

/// `kQuicWaitForNewNetworkTimeoutParam`, a parameter of `kQuicWaitForNewNetworkTimeout`.
pub const QUIC_WAIT_FOR_NEW_NETWORK_TIMEOUT_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &QUIC_WAIT_FOR_NEW_NETWORK_TIMEOUT,
    name: "timeout",
    default: TimeDelta::from_secs(10),
};

/// `kQuicHintHostPortPairs`, a parameter of `kConfigureQuicHints`.
pub const QUIC_HINT_HOST_PORT_PAIRS: FeatureParam<&'static str> = FeatureParam {
    feature: &CONFIGURE_QUIC_HINTS,
    name: "quic_hints",
    default: "",
};

/// `kWildcardQuicHintHostPortPairs`, a parameter of `kConfigureQuicHints`.
pub const WILDCARD_QUIC_HINT_HOST_PORT_PAIRS: FeatureParam<&'static str> = FeatureParam {
    feature: &CONFIGURE_QUIC_HINTS,
    name: "wildcard_quic_hints",
    default: "",
};

/// `kRecentlyAccessedOriginCacheSize`, a parameter of `kUpdateIsMainFrameOriginRecentlyAccessed`.
pub const RECENTLY_ACCESSED_ORIGIN_CACHE_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &UPDATE_IS_MAIN_FRAME_ORIGIN_RECENTLY_ACCESSED,
    name: "cache_size",
    default: 64,
};

/// `kQuicOptions`, a parameter of `kTryQuicByDefault`.
pub const QUIC_OPTIONS: FeatureParam<&'static str> = FeatureParam {
    feature: &TRY_QUIC_BY_DEFAULT,
    name: "quic_options",
    default: "ORIG",
};

/// `kNoIPQuicOption`, a parameter of `kIgnoreIpMatching`.
pub const NO_IP_QUIC_OPTION: FeatureParam<&'static str> = FeatureParam {
    feature: &IGNORE_IP_MATCHING,
    name: "noip_quic_option",
    default: "",
};

/// `kIgnoreIpMatchingWhenFindingExistingSessions`, a parameter of `kIgnoreIpMatching`.
pub const IGNORE_IP_MATCHING_WHEN_FINDING_EXISTING_SESSIONS: FeatureParam<bool> = FeatureParam {
    feature: &IGNORE_IP_MATCHING,
    name: "ignore_ip_matching_when_finding_existing_sessions",
    default: false,
};

/// `kLogicalClearHttpCacheUserVisiblePriority`, a parameter of `kLogicalClearHttpCache`.
pub const LOGICAL_CLEAR_HTTP_CACHE_USER_VISIBLE_PRIORITY: FeatureParam<bool> = FeatureParam {
    feature: &LOGICAL_CLEAR_HTTP_CACHE,
    name: "UserVisiblePriority",
    default: true,
};

/// `kLogicalClearHttpCacheMaxFilters`, a parameter of `kLogicalClearHttpCache`.
pub const LOGICAL_CLEAR_HTTP_CACHE_MAX_FILTERS: FeatureParam<i32> = FeatureParam {
    feature: &LOGICAL_CLEAR_HTTP_CACHE,
    name: "LogicalClearHttpCacheMaxFilters",
    default: 500,
};

/// `kSQLitePersistentCookieStoreEarlyInitCheckDisk`, a parameter of `kSQLitePersistentCookieStoreEarlyInit`.
pub const SQLITE_PERSISTENT_COOKIE_STORE_EARLY_INIT_CHECK_DISK: FeatureParam<bool> = FeatureParam {
    feature: &SQLITE_PERSISTENT_COOKIE_STORE_EARLY_INIT,
    name: "check_disk",
    default: true,
};

/// `kPrivateVerificationTokensCustomIssuer`, a parameter of `kEnablePrivateVerificationTokens`.
pub const PRIVATE_VERIFICATION_TOKENS_CUSTOM_ISSUER: FeatureParam<&'static str> = FeatureParam {
    feature: &ENABLE_PRIVATE_VERIFICATION_TOKENS,
    name: "PrivateVerificationTokensCustomIssuer",
    default: "",
};

/// `kAddTLSServerHandshakePaddingBytes`, a parameter of `kAddTLSServerHandshakePadding`.
pub const ADD_TLS_SERVER_HANDSHAKE_PADDING_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &ADD_TLS_SERVER_HANDSHAKE_PADDING,
    name: "AddTLSServerHandshakePaddingBytes",
    default: 0,
};

/// `kNoVarySearchCacheLoadTaskRunnerPriority`, a parameter of `kNoVarySearchCacheLoadOnSeparateTaskRunner`.
pub const NO_VARY_SEARCH_CACHE_LOAD_TASK_RUNNER_PRIORITY: EnumFeatureParam<TaskPriority> =
    EnumFeatureParam {
        feature: &NO_VARY_SEARCH_CACHE_LOAD_ON_SEPARATE_TASK_RUNNER,
        name: "NoVarySearchCacheLoadTaskRunnerPriority",
        default: TaskPriority::BestEffort,
        options: &NO_VARY_SEARCH_CACHE_LOAD_ON_SEPARATE_TASK_RUNNER_OPTIONS,
    };

/// `kCacheCertVerificationTtlSecs`, a parameter of `kCacheCertVerification`.
pub const CACHE_CERT_VERIFICATION_TTL_SECS: FeatureParam<i32> = FeatureParam {
    feature: &CACHE_CERT_VERIFICATION,
    name: "CacheCertVerificationTtlSecs",
    default: 1800,
};

/// `kInitialDelayForBrokenAlternativeServiceParam`, a parameter of `kInitialDelayForBrokenAlternativeService`.
pub const INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
        name: "InitialDelayForBrokenAlternativeServiceParam",
        default: TimeDelta::from_secs(10),
    };

/// `kMaxDelayForBrokenAlternativeServiceParam`, a parameter of `kMaxDelayForBrokenAlternativeService`.
pub const MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    name: "MaxDelayForBrokenAlternativeServiceParam",
    default: TimeDelta::from_minutes(30),
};

/// `kQuicSocketSendBufferSizeParam`, a parameter of `kQuicSocketSendBufferSize`.
pub const QUIC_SOCKET_SEND_BUFFER_SIZE_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &QUIC_SOCKET_SEND_BUFFER_SIZE,
    name: "QuicSocketSendBufferSizeParam",
    default: -1,
};

/// `kShaderDiskCacheBackendType`, a parameter of `kShaderDiskCacheBackendExperiment`.
pub const SHADER_DISK_CACHE_BACKEND_TYPE: EnumFeatureParam<DiskCacheBackend> = EnumFeatureParam {
    feature: &SHADER_DISK_CACHE_BACKEND_EXPERIMENT,
    name: "type",
    default: DiskCacheBackend::Simple,
    options: &SHADER_DISK_CACHE_BACKEND_TYPE_OPTIONS,
};

/// `kCookieProcessBoundEncryptHttpOnly`, a parameter of `kCookieProcessBoundEncryptOnlyImportant`.
pub const COOKIE_PROCESS_BOUND_ENCRYPT_HTTP_ONLY: FeatureParam<bool> = FeatureParam {
    feature: &COOKIE_PROCESS_BOUND_ENCRYPT_ONLY_IMPORTANT,
    name: "CookieProcessBoundEncryptHttpOnly",
    default: false,
};

/// `kPosixUdpEmulatedConnectForDns`, a parameter of `kPosixUdpEmulatedConnect`.
pub const POSIX_UDP_EMULATED_CONNECT_FOR_DNS: FeatureParam<bool> = FeatureParam {
    feature: &POSIX_UDP_EMULATED_CONNECT,
    name: "PosixUdpEmulatedConnectForDns",
    default: false,
};

/// `kPosixUdpEmulatedConnectForQuic`, a parameter of `kPosixUdpEmulatedConnect`.
pub const POSIX_UDP_EMULATED_CONNECT_FOR_QUIC: FeatureParam<bool> = FeatureParam {
    feature: &POSIX_UDP_EMULATED_CONNECT,
    name: "PosixUdpEmulatedConnectForQuic",
    default: false,
};

/// `kRejectNonLeafEcdsaP256ForKnownRootsCutoffTime`, a parameter of `kRejectNonLeafEcdsaP256ForKnownRoots`.
pub const REJECT_NON_LEAF_ECDSA_P256_FOR_KNOWN_ROOTS_CUTOFF_TIME: FeatureParam<i32> =
    FeatureParam {
        feature: &REJECT_NON_LEAF_ECDSA_P256_FOR_KNOWN_ROOTS,
        name: "RejectNonLeafEcdsaP256ForKnownRootsCutoffTime",
        default: 1805068800,
    };

/// The constants of quiche that the defaults of three parameters use. Quiche
/// is not in this tree, so the caller supplies them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuicDefaults {
    /// `quic::kMaxTimeForCryptoHandshakeSecs`, in seconds.
    pub max_time_for_crypto_handshake_secs: i64,
    /// `quic::kInitialIdleTimeoutSecs`, in seconds.
    pub initial_idle_timeout_secs: i64,
    /// `quic::kDefaultMaxPacketSize`, in bytes.
    pub default_max_packet_size: usize,
}

/// `kQuicHandshakeTimeout`, a parameter of `kExtendQuicHandshakeTimeout`. Its
/// default is `quic::kMaxTimeForCryptoHandshakeSecs` seconds.
pub fn quic_handshake_timeout(features: &FeatureList, quic: &QuicDefaults) -> TimeDelta {
    FeatureParam {
        feature: &EXTEND_QUIC_HANDSHAKE_TIMEOUT,
        name: "QuicHandshakeTimeout",
        default: TimeDelta::from_secs(quic.max_time_for_crypto_handshake_secs),
    }
    .get(features)
}

/// `kMaxIdleTimeBeforeCryptoHandshake`, a parameter of
/// `kExtendQuicHandshakeTimeout`. Its default is `quic::kInitialIdleTimeoutSecs`
/// seconds.
pub fn max_idle_time_before_crypto_handshake(
    features: &FeatureList,
    quic: &QuicDefaults,
) -> TimeDelta {
    FeatureParam {
        feature: &EXTEND_QUIC_HANDSHAKE_TIMEOUT,
        name: "MaxIdleTimeBeforeCryptoHandshake",
        default: TimeDelta::from_secs(quic.initial_idle_timeout_secs),
    }
    .get(features)
}

/// `kQuicMaxPacketSize`, a parameter of `kLowerQuicMaxPacketSize`. Its default
/// is `quic::kDefaultMaxPacketSize`.
pub fn quic_max_packet_size(features: &FeatureList, quic: &QuicDefaults) -> usize {
    FeatureParam {
        feature: &LOWER_QUIC_MAX_PACKET_SIZE,
        name: "mtu",
        default: quic.default_max_packet_size,
    }
    .get(features)
}

/// `net::features::GetQuicPreconnectInitialRtt()`: the initial RTT for a QUIC
/// preconnect, or `None` when the feature is off or the value is not positive
/// and finite.
pub fn get_quic_preconnect_initial_rtt(features: &FeatureList) -> Option<TimeDelta> {
    if !features.is_enabled(&QUIC_PRECONNECT_INITIAL_RTT) {
        return None;
    }
    let initial_rtt = QUIC_PRECONNECT_INITIAL_RTT_PARAM.get(features);
    if initial_rtt <= TimeDelta::ZERO || initial_rtt.is_infinite() {
        return None;
    }
    Some(initial_rtt)
}

/// `net::features::GetPreconnectInitialPriority()`: the priority of a
/// preconnect, or `None` when the feature is off or the priority is `IDLE` or
/// lower.
pub fn get_preconnect_initial_priority(features: &FeatureList) -> Option<RequestPriority> {
    if !features.is_enabled(&PRECONNECT_PRIORITY_BOOST) {
        return None;
    }
    let priority = PRECONNECT_INITIAL_PRIORITY.get(features);
    if priority <= RequestPriority::Idle {
        return None;
    }
    Some(priority)
}

/// `net::features::IsDnsPlatformSupported()`. The platform DNS query is only
/// available on Android, from API level 29. On the Linux and ChromeOS side it
/// is not supported.
pub fn is_dns_platform_supported() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features_with(feature: &Feature, enabled: bool) -> FeatureList {
        let mut list = FeatureList::default();
        list.set_enabled(feature, enabled);
        list
    }

    #[test]
    fn default_states_match_cpp() {
        let list = FeatureList::default();
        assert!(list.is_enabled(&ASYNC_DNS));
        assert!(!list.is_enabled(&OPTIMISTIC_DNS_FOR_QUIC));
        assert!(list.is_enabled(&ASYNC_RETRY_ON_TOO_MANY_CONNECTION_ERRORS));
        assert_eq!("AsyncDns", ASYNC_DNS.name);
        assert_eq!(
            "ForceThirdPartyCookieBlockingEnabled",
            FORCE_THIRD_PARTY_COOKIE_BLOCKING.name
        );
    }

    #[test]
    fn parameter_defaults_and_overrides() {
        let mut list = FeatureList::default();
        assert_eq!(
            TimeDelta::from_millis(50),
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX.get(&list)
        );
        list.set_param(
            &USE_DNS_HTTPS_SVCB,
            "UseDnsHttpsSvcbInsecureExtraTimeMax",
            "2s",
        );
        assert_eq!(
            TimeDelta::from_secs(2),
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX.get(&list)
        );
        // An invalid value gives the default.
        list.set_param(
            &USE_DNS_HTTPS_SVCB,
            "UseDnsHttpsSvcbInsecureExtraTimeMax",
            "soon",
        );
        assert_eq!(
            TimeDelta::from_millis(50),
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX.get(&list)
        );
    }

    #[test]
    fn parameter_of_a_disabled_feature_is_the_default() {
        let mut list = features_with(&USE_DNS_HTTPS_SVCB, false);
        list.set_param(
            &USE_DNS_HTTPS_SVCB,
            "UseDnsHttpsSvcbInsecureExtraTimePercent",
            "7",
        );
        assert_eq!(
            20,
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_PERCENT.get(&list)
        );
    }

    #[test]
    fn size_parameter_rejects_negative_values() {
        let mut list = FeatureList::default();
        let name = ADDRESS_SORTER_CONNECT_CACHE_MAX_NETWORKS.name;
        assert_eq!(2, ADDRESS_SORTER_CONNECT_CACHE_MAX_NETWORKS.get(&list));
        list.set_enabled(&ADDRESS_SORTER_CONNECT_CACHE, true);
        list.set_param(&ADDRESS_SORTER_CONNECT_CACHE, name, "-3");
        assert_eq!(2, ADDRESS_SORTER_CONNECT_CACHE_MAX_NETWORKS.get(&list));
        list.set_param(&ADDRESS_SORTER_CONNECT_CACHE, name, "5");
        assert_eq!(5, ADDRESS_SORTER_CONNECT_CACHE_MAX_NETWORKS.get(&list));
    }

    #[test]
    fn string_parameter_keeps_empty_text() {
        let mut list = FeatureList::default();
        list.set_enabled(&CONFIGURE_QUIC_HINTS, true);
        assert_eq!("", QUIC_HINT_HOST_PORT_PAIRS.get_string(&list));
        list.set_param(&CONFIGURE_QUIC_HINTS, "quic_hints", "a:443");
        assert_eq!("a:443", QUIC_HINT_HOST_PORT_PAIRS.get_string(&list));
    }

    #[test]
    fn enum_parameter_uses_exact_option_text() {
        let mut list = features_with(&SHADER_DISK_CACHE_BACKEND_EXPERIMENT, true);
        assert_eq!(
            DiskCacheBackend::Simple,
            SHADER_DISK_CACHE_BACKEND_TYPE.get(&list)
        );
        list.set_param(&SHADER_DISK_CACHE_BACKEND_EXPERIMENT, "type", "default");
        assert_eq!(
            DiskCacheBackend::Default,
            SHADER_DISK_CACHE_BACKEND_TYPE.get(&list)
        );
        list.set_param(&SHADER_DISK_CACHE_BACKEND_EXPERIMENT, "type", "Default");
        assert_eq!(
            DiskCacheBackend::Simple,
            SHADER_DISK_CACHE_BACKEND_TYPE.get(&list)
        );
    }

    #[test]
    fn time_delta_strings() {
        assert_eq!(
            Some(TimeDelta::from_secs(5400)),
            time_delta_from_string("1h30m")
        );
        assert_eq!(
            Some(TimeDelta::from_millis(1500)),
            time_delta_from_string("1.5s")
        );
        assert_eq!(
            Some(TimeDelta::from_millis(5)),
            time_delta_from_string("5ms")
        );
        assert_eq!(Some(TimeDelta::ZERO), time_delta_from_string("0"));
        assert_eq!(Some(TimeDelta::MAX), time_delta_from_string("inf"));
        assert_eq!(Some(TimeDelta::MIN), time_delta_from_string("-inf"));
        assert_eq!(None, time_delta_from_string(""));
        assert_eq!(None, time_delta_from_string("5"));
        assert_eq!(None, time_delta_from_string("bogus"));
    }

    #[test]
    fn quic_preconnect_initial_rtt() {
        let mut list = FeatureList::default();
        assert_eq!(None, get_quic_preconnect_initial_rtt(&list));
        list.set_enabled(&QUIC_PRECONNECT_INITIAL_RTT, true);
        assert_eq!(
            Some(TimeDelta::from_millis(25)),
            get_quic_preconnect_initial_rtt(&list)
        );
        list.set_param(
            &QUIC_PRECONNECT_INITIAL_RTT,
            "QuicPreconnectInitialRttParam",
            "0s",
        );
        assert_eq!(None, get_quic_preconnect_initial_rtt(&list));
    }

    #[test]
    fn preconnect_initial_priority() {
        let mut list = FeatureList::default();
        assert_eq!(None, get_preconnect_initial_priority(&list));
        list.set_enabled(&PRECONNECT_PRIORITY_BOOST, true);
        // The default is IDLE, which gives no priority.
        assert_eq!(None, get_preconnect_initial_priority(&list));
        list.set_param(
            &PRECONNECT_PRIORITY_BOOST,
            "PreconnectInitialPriority",
            "medium",
        );
        assert_eq!(
            Some(RequestPriority::Medium),
            get_preconnect_initial_priority(&list)
        );
    }

    #[test]
    fn quic_defaults_come_from_the_caller() {
        let quic = QuicDefaults {
            max_time_for_crypto_handshake_secs: 10,
            initial_idle_timeout_secs: 5,
            default_max_packet_size: 1350,
        };
        let list = features_with(&EXTEND_QUIC_HANDSHAKE_TIMEOUT, true);
        assert_eq!(
            TimeDelta::from_secs(10),
            quic_handshake_timeout(&list, &quic)
        );
        assert_eq!(
            TimeDelta::from_secs(5),
            max_idle_time_before_crypto_handshake(&list, &quic)
        );
        assert_eq!(1350, quic_max_packet_size(&FeatureList::default(), &quic));
    }

    #[test]
    fn dns_platform_is_not_supported_on_linux() {
        assert!(!is_dns_platform_supported());
    }

    #[test]
    fn disk_cache_backend_options_are_listed() {
        assert_eq!(4, DISK_CACHE_BACKEND_OPTIONS.len());
        assert_eq!(
            ("sql", DiskCacheBackend::Sql),
            DISK_CACHE_BACKEND_OPTIONS[3]
        );
    }
}
