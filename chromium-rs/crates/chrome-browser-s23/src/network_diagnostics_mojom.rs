// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The data types of `chromeos/services/network_health/public/mojom/
//! network_diagnostics.mojom` (module `chromeos.network_diagnostics.mojom`)
//! that `network_diagnostics_routine.{h,cc}` uses: the routine types, verdicts
//! and call sources, the problem lists, the result value and the result.
//!
//! The `NetworkDiagnosticsRoutines` interface is not here: no file of this
//! slice uses it.
//!
//! The mojom `[Default]` value of each enum is its `#[default]` variant. The
//! names drop the mojom `k` prefix.

use chromium_base::time::{Time, TimeDelta};

/// `RoutineType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RoutineType {
    #[default]
    LanConnectivity,
    SignalStrength,
    GatewayCanBePinged,
    HasSecureWiFiConnection,
    DnsResolverPresent,
    DnsLatency,
    DnsResolution,
    CaptivePortal,
    HttpFirewall,
    HttpsFirewall,
    HttpsLatency,
    VideoConferencing,
    ArcHttp,
    ArcDnsResolution,
    ArcPing,
    /// `MinVersion=3`.
    GoogleServicesConnectivity,
}

/// `RoutineVerdict`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RoutineVerdict {
    #[default]
    NoProblem,
    Problem,
    NotRun,
}

/// `RoutineCallSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RoutineCallSource {
    #[default]
    Unknown,
    DiagnosticsUi,
    ChromeNetworkPage,
    CrosHealthd,
    MetricsReporting,
    NetworkHealthSource,
}

/// `LanConnectivityProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LanConnectivityProblem {
    #[default]
    NoLanConnectivity,
}

/// `SignalStrengthProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SignalStrengthProblem {
    #[default]
    WeakSignal,
}

/// `GatewayCanBePingedProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GatewayCanBePingedProblem {
    #[default]
    UnreachableGateway,
    FailedToPingDefaultNetwork,
    DefaultNetworkAboveLatencyThreshold,
    UnsuccessfulNonDefaultNetworksPings,
    NonDefaultNetworksAboveLatencyThreshold,
}

/// `HasSecureWiFiConnectionProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HasSecureWiFiConnectionProblem {
    #[default]
    SecurityTypeNone,
    SecurityTypeWep8021x,
    SecurityTypeWepPsk,
    UnknownSecurityType,
}

/// `DnsResolverPresentProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DnsResolverPresentProblem {
    #[default]
    NoNameServersFound,
    MalformedNameServers,
    /// Deprecated: use `NoNameServersFound`.
    EmptyNameServers,
}

/// `DnsLatencyProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DnsLatencyProblem {
    #[default]
    HostResolutionFailure,
    SlightlyAboveThreshold,
    SignificantlyAboveThreshold,
}

/// `DnsResolutionProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DnsResolutionProblem {
    #[default]
    FailedToResolveHost,
}

/// `CaptivePortalProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaptivePortalProblem {
    #[default]
    NoActiveNetworks,
    UnknownPortalState,
    PortalSuspected,
    Portal,
    ProxyAuthRequired,
    NoInternet,
}

/// `HttpFirewallProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HttpFirewallProblem {
    #[default]
    DnsResolutionFailuresAboveThreshold,
    FirewallDetected,
    PotentialFirewall,
}

/// `HttpsFirewallProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HttpsFirewallProblem {
    #[default]
    HighDnsResolutionFailureRate,
    FirewallDetected,
    PotentialFirewall,
}

/// `HttpsLatencyProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HttpsLatencyProblem {
    #[default]
    FailedDnsResolutions,
    FailedHttpsRequests,
    HighLatency,
    VeryHighLatency,
}

/// `VideoConferencingProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VideoConferencingProblem {
    #[default]
    UdpFailure,
    TcpFailure,
    MediaFailure,
}

/// `ArcHttpProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArcHttpProblem {
    #[default]
    FailedToGetArcServiceManager,
    FailedToGetNetInstanceForHttpTest,
    HighLatency,
    VeryHighLatency,
    FailedHttpRequests,
}

/// `ArcDnsResolutionProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArcDnsResolutionProblem {
    #[default]
    FailedToGetArcServiceManager,
    FailedToGetNetInstanceForDnsResolutionTest,
    HighLatency,
    VeryHighLatency,
    FailedDnsQueries,
}

/// `ArcPingProblem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArcPingProblem {
    #[default]
    FailedToGetArcServiceManager,
    FailedToGetNetInstanceForPingTest,
    GetManagedPropertiesTimeoutFailure,
    UnreachableGateway,
    FailedToPingDefaultNetwork,
    DefaultNetworkAboveLatencyThreshold,
    UnsuccessfulNonDefaultNetworksPings,
    NonDefaultNetworksAboveLatencyThreshold,
}

/// `GoogleServicesConnectivityProblemType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GoogleServicesConnectivityProblemType {
    #[default]
    InternalError = 0,
    UnknownError = 1,
    ConnectionFailure = 2,
    ConnectionTimeout = 3,
    DnsResolutionError = 4,
    SslConnectionError = 5,
    PeerCertificateError = 6,
    HttpError = 7,
    NoNetworkError = 8,
}

/// `GoogleServicesConnectivityProxyProblemType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GoogleServicesConnectivityProxyProblemType {
    #[default]
    ProxyDnsResolutionError = 0,
    ProxyConnectionFailure = 1,
}

/// `GoogleServicesConnectivityErrorDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleServicesConnectivityErrorDetails {
    pub error_message: String,
    pub resolution_message: Option<String>,
}

/// `GoogleServicesConnectivityConnectionErrorInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleServicesConnectivityConnectionErrorInfo {
    pub hostname: String,
    pub error_details: GoogleServicesConnectivityErrorDetails,
    pub timestamp_start: Option<Time>,
    pub timestamp_end: Option<Time>,
}

/// `GoogleServicesConnectivityConnectionError`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleServicesConnectivityConnectionError {
    pub problem_type: GoogleServicesConnectivityProblemType,
    pub proxy: Option<String>,
    pub connection_info: GoogleServicesConnectivityConnectionErrorInfo,
}

/// `GoogleServicesConnectivityProxyConnectionError`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleServicesConnectivityProxyConnectionError {
    pub problem_type: GoogleServicesConnectivityProxyProblemType,
    pub proxy: String,
    pub connection_info: GoogleServicesConnectivityConnectionErrorInfo,
}

/// `GoogleServicesConnectivityNoValidProxyError`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleServicesConnectivityNoValidProxyError {
    pub hostname: Option<String>,
    pub proxy: Option<String>,
    pub error_details: GoogleServicesConnectivityErrorDetails,
}

/// `GoogleServicesConnectivityProblem`: a union of the three error records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoogleServicesConnectivityProblem {
    ConnectionError(GoogleServicesConnectivityConnectionError),
    ProxyConnectionError(GoogleServicesConnectivityProxyConnectionError),
    NoValidProxyError(GoogleServicesConnectivityNoValidProxyError),
}

/// `RoutineProblems`: a union with one list of problems per routine type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoutineProblems {
    LanConnectivityProblems(Vec<LanConnectivityProblem>),
    SignalStrengthProblems(Vec<SignalStrengthProblem>),
    GatewayCanBePingedProblems(Vec<GatewayCanBePingedProblem>),
    HasSecureWiFiConnectionProblems(Vec<HasSecureWiFiConnectionProblem>),
    DnsResolverPresentProblems(Vec<DnsResolverPresentProblem>),
    DnsLatencyProblems(Vec<DnsLatencyProblem>),
    DnsResolutionProblems(Vec<DnsResolutionProblem>),
    CaptivePortalProblems(Vec<CaptivePortalProblem>),
    HttpFirewallProblems(Vec<HttpFirewallProblem>),
    HttpsFirewallProblems(Vec<HttpsFirewallProblem>),
    HttpsLatencyProblems(Vec<HttpsLatencyProblem>),
    VideoConferencingProblems(Vec<VideoConferencingProblem>),
    ArcHttpProblems(Vec<ArcHttpProblem>),
    ArcDnsResolutionProblems(Vec<ArcDnsResolutionProblem>),
    ArcPingProblems(Vec<ArcPingProblem>),
    /// `MinVersion=3`.
    GoogleServicesConnectivityProblems(Vec<GoogleServicesConnectivityProblem>),
}

/// `HttpsLatencyResultValue`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HttpsLatencyResultValue {
    pub latency: TimeDelta,
}

/// `RoutineResultValue`: a union with one member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutineResultValue {
    HttpsLatencyResultValue(HttpsLatencyResultValue),
}

/// `RoutineResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutineResult {
    /// The result of the routine.
    pub verdict: RoutineVerdict,
    /// The list of detected problems, if any.
    pub problems: Option<RoutineProblems>,
    /// The timestamp when the routine was completed.
    pub timestamp: Time,
    /// Routine specific result values.
    pub result_value: Option<RoutineResultValue>,
    /// The source that invoked the routine.
    pub source: RoutineCallSource,
}

impl Default for RoutineResult {
    /// The mojom default: the verdict and the source take their `[Default]`
    /// values, the timestamp is null, and the optional members are unset.
    fn default() -> Self {
        Self {
            verdict: RoutineVerdict::default(),
            problems: None,
            timestamp: Time::default(),
            result_value: None,
            source: RoutineCallSource::default(),
        }
    }
}
