// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/http/http_network_session.h and http_network_session.cc.
//!
//! The session owns the connection pools. The pools themselves are not ported
//! in this crate, so the session holds them as trait objects built by an
//! implementation of [`HttpNetworkSessionPools`]. The C++ classes that are
//! reached through those traits are listed in the crate docs.

use std::collections::BTreeSet;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use net_base_s3::features::ENABLE_TLS13_EARLY_DATA;
use net_base_s4::http_user_agent_settings::HttpUserAgentSettings;
use net_base_s5::proxy_delegate::ProxyDelegate;
use net_cert_s1::cert_verifier::CertVerifier;
use net_cert_s1::quic_context::QuicContext;
use net_cert_s1::sct_auditing_delegate::SCTAuditingDelegate;
use net_cert_s1::ssl_config_service::SSLConfigService;
use net_dns_s1::host_resolver::HostResolver;
use net_http_s2::transport_security_state::TransportSecurityState;
use net_http_s3::http_server_properties::HttpServerProperties;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_socket_s1::client_socket_factory::ClientSocketFactory;
use net_socket_s1::proxy_resolution_service::ProxyResolutionService;
use net_ssl_s1::next_proto::{NextProto, NextProtoVector};
use net_ssl_s1::ssl_config::ApplicationSettings;
use third_party_api::icu::Idna;
use third_party_api::quiche::{
    SettingsMap, SETTINGS_ENABLE_PUSH, SETTINGS_HEADER_TABLE_SIZE, SETTINGS_INITIAL_WINDOW_SIZE,
    SETTINGS_MAX_HEADER_LIST_SIZE,
};
use url_s3::scheme_host_port::SchemeHostPort;

/// Specifies the maximum HPACK dynamic table size the server is allowed to set.
pub const K_SPDY_MAX_HEADER_TABLE_SIZE: u32 = 64 * 1024;

/// The maximum size of header list that the server is allowed to send.
pub const K_SPDY_MAX_HEADER_LIST_SIZE: u32 = 256 * 1024;

/// Maximum receive window of a SPDY session: 15 MB.
pub const K_SPDY_SESSION_MAX_RECV_WINDOW_SIZE: i32 = 15 * 1024 * 1024;

/// Maximum receive window of a SPDY stream: 6 MB.
pub const K_SPDY_STREAM_MAX_RECV_WINDOW_SIZE: i32 = 6 * 1024 * 1024;

/// SETTINGS_ENABLE_PUSH value used by the session: push is disabled.
pub const K_SPDY_DISABLE_PUSH: u32 = 0;

/// Maximum number of capped frames a SPDY session queues (spdy_session.h).
pub const K_SPDY_SESSION_MAX_QUEUED_CAPPED_FRAMES: i32 = 10000;

/// A clock used for SPDY connections. In C++ this is
/// `SpdySessionPool::TimeFunc`, a function returning `base::TimeTicks`. The
/// Rust port uses `Instant` because `TimeTicks` is not ported.
pub type TimeFunc = fn() -> Instant;

/// A reserved-type HTTP/2 frame sent for grease (draft-bishop-httpbis-grease).
/// In C++ this is `SpdySessionPool::GreasedHttp2Frame`, declared in
/// spdy_session_pool.h, which is not ported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GreasedHttp2Frame {
    pub frame_type: u8,
    pub flags: u8,
    pub payload: Vec<u8>,
}

/// Self-contained structure with all the simple configuration options
/// supported by the HttpNetworkSession.
#[derive(Clone)]
pub struct HttpNetworkSessionParams {
    pub ignore_certificate_errors: bool,
    pub testing_fixed_http_port: u16,
    pub testing_fixed_https_port: u16,
    pub enable_user_alternate_protocol_ports: bool,
    /// Use SPDY ping frames to test for connection health after idle.
    pub enable_spdy_ping_based_connection_checking: bool,
    pub enable_http2: bool,
    pub spdy_session_max_recv_window_size: i32,
    /// Maximum number of capped frames that can be queued at any time.
    pub spdy_session_max_queued_capped_frames: i32,
    /// Whether SPDY pools should mark sessions as going away upon relevant
    /// network changes (instead of closing them). The default is OS specific.
    pub spdy_go_away_on_ip_change: bool,
    /// HTTP/2 connection settings. Unknown settings are still sent to the
    /// server.
    pub http2_settings: SettingsMap,
    /// If true, a setting parameter with a reserved identifier is sent in
    /// every initial SETTINGS frame.
    pub enable_http2_settings_grease: bool,
    /// If set, an HTTP/2 frame with a reserved frame type is sent after every
    /// SETTINGS frame and before every DATA frame.
    pub greased_http2_frame: Option<GreasedHttp2Frame>,
    /// If true, a request without a body has its HEADERS frame without
    /// END_STREAM, closed by a subsequent empty DATA frame.
    pub http2_end_stream_with_data_frame: bool,
    /// Source of time for SPDY connections.
    pub time_func: TimeFunc,
    /// Whether to enable HTTP/2 Alt-Svc entries.
    pub enable_http2_alternative_service: bool,
    /// Enables 0-RTT support.
    pub enable_early_data: bool,
    /// Enables QUIC support.
    pub enable_quic: bool,
    /// If non-empty, QUIC is only spoken to hosts in this list.
    pub quic_host_allowlist: BTreeSet<String>,
    pub key_auth_cache_server_entries_by_network_anonymization_key: bool,
    /// If true, PRIORITY_UPDATE frames are sent until the SETTINGS frame
    /// arrives.
    pub enable_priority_update: bool,
    /// If true, objects used by an HttpNetworkTransaction are asked not to
    /// perform disruptive work after an IP address change.
    pub ignore_ip_address_changes: bool,
    /// Whether to use the ALPN information in the DNS HTTPS record.
    pub use_dns_https_svcb_alpn: bool,
}

impl HttpNetworkSessionParams {
    /// Equivalent of the C++ default constructor, which reads
    /// `features::kEnableTLS13EarlyData` from the feature list. Use
    /// [`Default::default`] when no feature list is available; it leaves
    /// `enable_early_data` false.
    pub fn from_feature_list(feature_list: &FeatureList) -> Self {
        Self {
            enable_early_data: feature_list.is_enabled(&ENABLE_TLS13_EARLY_DATA),
            ..Self::default()
        }
    }
}

impl Default for HttpNetworkSessionParams {
    fn default() -> Self {
        Self {
            ignore_certificate_errors: false,
            testing_fixed_http_port: 0,
            testing_fixed_https_port: 0,
            enable_user_alternate_protocol_ports: false,
            enable_spdy_ping_based_connection_checking: true,
            enable_http2: true,
            spdy_session_max_recv_window_size: K_SPDY_SESSION_MAX_RECV_WINDOW_SIZE,
            spdy_session_max_queued_capped_frames: K_SPDY_SESSION_MAX_QUEUED_CAPPED_FRAMES,
            spdy_go_away_on_ip_change: cfg!(any(
                target_os = "android",
                target_os = "windows",
                target_os = "ios"
            )),
            http2_settings: SettingsMap::new(),
            enable_http2_settings_grease: false,
            greased_http2_frame: None,
            http2_end_stream_with_data_frame: false,
            time_func: Instant::now,
            enable_http2_alternative_service: false,
            enable_early_data: false,
            enable_quic: true,
            quic_host_allowlist: BTreeSet::new(),
            key_auth_cache_server_entries_by_network_anonymization_key: false,
            enable_priority_update: false,
            ignore_ip_address_changes: false,
            use_dns_https_svcb_alpn: true,
        }
    }
}

/// Structure with references to the dependencies of the HttpNetworkSession.
/// These objects must all outlive the HttpNetworkSession.
///
/// Dependencies that are required in C++ (the constructor DCHECKs or CHECKs
/// them, or dereferences them) are plain references here. The others are
/// `Option`s, and `None` is the C++ `nullptr`.
pub struct HttpNetworkSessionContext<'a, CV, PRS, PD>
where
    CV: CertVerifier + ?Sized,
    PRS: ProxyResolutionService + ?Sized,
    PD: ProxyDelegate + ?Sized,
{
    pub client_socket_factory: &'a dyn ClientSocketFactory,
    pub host_resolver: Option<&'a dyn HostResolver>,
    pub cert_verifier: Option<&'a CV>,
    pub transport_security_state: Option<&'a TransportSecurityState>,
    pub sct_auditing_delegate: Option<&'a dyn SCTAuditingDelegate>,
    pub proxy_resolution_service: &'a PRS,
    pub proxy_delegate: Option<&'a PD>,
    pub http_user_agent_settings: Option<&'a dyn HttpUserAgentSettings>,
    pub ssl_config_service: &'a dyn SSLConfigService,
    pub http_server_properties: &'a HttpServerProperties,
    pub quic_context: &'a QuicContext,
}

/// The SPDY session pool, as used by the HttpNetworkSession. The pool itself
/// (spdy_session_pool.h) is not ported.
pub trait SpdySessionPoolOps {
    fn close_all_sessions(&mut self);
    fn close_current_sessions(&mut self, net_error: i32);
    fn close_current_idle_sessions(&mut self, net_log_reason_utf8: &str);
    fn spdy_session_pool_info_to_value(&mut self) -> Value;
}

/// The QUIC session pool, as used by the HttpNetworkSession. The pool itself
/// (quic_session_pool.h) is not ported. The C++ code closes sessions with
/// `quic::QUIC_PEER_GOING_AWAY`; the implementation supplies that code.
pub trait QuicSessionPoolOps {
    fn close_all_sessions(&mut self, net_error: i32);
    fn quic_session_pool_info_to_value(&mut self) -> Value;
}

/// The HttpStreamPool, as used by the HttpNetworkSession. The pool itself
/// (http_stream_pool.h) is not ported.
pub trait HttpStreamPoolOps {
    fn on_shutting_down(&mut self);
    fn flush_with_error(&mut self, net_error: i32, net_log_reason_utf8: &str);
    fn close_idle_streams(&mut self, net_log_reason_utf8: &str);
}

/// A ClientSocketPoolManager, as used by the HttpNetworkSession. The manager
/// itself (client_socket_pool_manager.h) is not ported.
pub trait ClientSocketPoolManagerOps {
    fn flush_socket_pools_with_error(&mut self, net_error: i32, net_log_reason_utf8: &str);
    fn close_idle_sockets(&mut self, net_log_reason_utf8: &str);
    fn socket_pool_info_to_value(&mut self) -> Value;
}

/// Builds and gives access to the pools an HttpNetworkSession owns. In C++ the
/// session constructor creates these; here an implementation does, and the
/// session owns the result for its whole lifetime.
pub trait HttpNetworkSessionPools {
    fn spdy_session_pool(&mut self) -> &mut dyn SpdySessionPoolOps;
    fn quic_session_pool(&mut self) -> &mut dyn QuicSessionPoolOps;
    fn http_stream_pool(&mut self) -> &mut dyn HttpStreamPoolOps;
    fn normal_socket_pool_manager(&mut self) -> &mut dyn ClientSocketPoolManagerOps;
    fn websocket_socket_pool_manager(&mut self) -> &mut dyn ClientSocketPoolManagerOps;
}

/// The socket pool a request uses: normal or WebSocket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketPoolType {
    Normal = 0,
    WebSocket = 1,
}

impl SocketPoolType {
    pub const MAX_VALUE: SocketPoolType = SocketPoolType::WebSocket;
}

/// Adds the default HTTP/2 settings. Push is always disabled, and the header
/// table size, stream window and header list size get their defaults unless
/// the caller set them.
fn add_default_http2_settings(mut http2_settings: SettingsMap) -> SettingsMap {
    http2_settings.insert(SETTINGS_ENABLE_PUSH, K_SPDY_DISABLE_PUSH);
    http2_settings
        .entry(SETTINGS_HEADER_TABLE_SIZE)
        .or_insert(K_SPDY_MAX_HEADER_TABLE_SIZE);
    http2_settings
        .entry(SETTINGS_INITIAL_WINDOW_SIZE)
        .or_insert(K_SPDY_STREAM_MAX_RECV_WINDOW_SIZE as u32);
    http2_settings
        .entry(SETTINGS_MAX_HEADER_LIST_SIZE)
        .or_insert(K_SPDY_MAX_HEADER_LIST_SIZE);
    http2_settings
}

/// Whether the scheme is cryptographic (https or wss), as GURL does.
fn scheme_is_cryptographic(scheme: &[u8]) -> bool {
    matches!(scheme, b"https" | b"wss")
}

/// Holds the session objects used by HttpNetworkTransaction objects.
pub struct HttpNetworkSession<'a, CV, PRS, PD>
where
    CV: CertVerifier + ?Sized,
    PRS: ProxyResolutionService + ?Sized,
    PD: ProxyDelegate + ?Sized,
{
    params: HttpNetworkSessionParams,
    context: HttpNetworkSessionContext<'a, CV, PRS, PD>,
    pools: Box<dyn HttpNetworkSessionPools + 'a>,
    next_protos: NextProtoVector,
    application_settings: ApplicationSettings,
    power_suspended: bool,
}

impl<'a, CV, PRS, PD> HttpNetworkSession<'a, CV, PRS, PD>
where
    CV: CertVerifier + ?Sized,
    PRS: ProxyResolutionService + ?Sized,
    PD: ProxyDelegate + ?Sized,
{
    /// Creates a session with the given params, dependencies and pools.
    ///
    /// The C++ constructor also sets the QUIC limits on the
    /// HttpServerProperties; that is done by the caller, because it needs
    /// mutable access to the properties.
    pub fn new(
        params: HttpNetworkSessionParams,
        context: HttpNetworkSessionContext<'a, CV, PRS, PD>,
        pools: Box<dyn HttpNetworkSessionPools + 'a>,
    ) -> Self {
        let mut next_protos = NextProtoVector::new();
        let mut application_settings = ApplicationSettings::new();
        if params.enable_http2 {
            next_protos.push(NextProto::ProtoHTTP2);
            application_settings.insert(NextProto::ProtoHTTP2, Vec::new());
        }
        next_protos.push(NextProto::ProtoHTTP11);
        Self {
            params,
            context,
            pools,
            next_protos,
            application_settings,
            power_suspended: false,
        }
    }

    /// The HTTP/2 settings the session sends, with the defaults applied.
    pub fn effective_http2_settings(&self) -> SettingsMap {
        add_default_http2_settings(self.params.http2_settings.clone())
    }

    pub fn http_server_properties(&self) -> &'a HttpServerProperties {
        self.context.http_server_properties
    }

    pub fn cert_verifier(&self) -> Option<&'a CV> {
        self.context.cert_verifier
    }

    pub fn proxy_resolution_service(&self) -> &'a PRS {
        self.context.proxy_resolution_service
    }

    pub fn ssl_config_service(&self) -> &'a dyn SSLConfigService {
        self.context.ssl_config_service
    }

    pub fn host_resolver(&self) -> Option<&'a dyn HostResolver> {
        self.context.host_resolver
    }

    pub fn spdy_session_pool(&mut self) -> &mut dyn SpdySessionPoolOps {
        self.pools.spdy_session_pool()
    }

    pub fn quic_session_pool(&mut self) -> &mut dyn QuicSessionPoolOps {
        self.pools.quic_session_pool()
    }

    pub fn http_stream_pool(&mut self) -> &mut dyn HttpStreamPoolOps {
        self.pools.http_stream_pool()
    }

    pub fn power_suspended(&self) -> bool {
        self.power_suspended
    }

    /// The original params used to construct this session.
    pub fn params(&self) -> &HttpNetworkSessionParams {
        &self.params
    }

    /// The original context used to construct this session.
    pub fn context(&self) -> &HttpNetworkSessionContext<'a, CV, PRS, PD> {
        &self.context
    }

    /// Protocols to be used with ALPN.
    pub fn get_alpn_protos(&self) -> &NextProtoVector {
        &self.next_protos
    }

    /// ALPS data to be sent to the server for each NextProto. Data might be
    /// empty.
    pub fn get_application_settings(&self) -> &ApplicationSettings {
        &self.application_settings
    }

    /// Summary of the state of the normal socket pools.
    pub fn socket_pool_info_to_value(&mut self) -> Value {
        self.pools
            .normal_socket_pool_manager()
            .socket_pool_info_to_value()
    }

    /// Summary of the state of the SPDY sessions.
    pub fn spdy_session_pool_info_to_value(&mut self) -> Value {
        self.pools
            .spdy_session_pool()
            .spdy_session_pool_info_to_value()
    }

    pub fn set_tls13_early_data_enabled(&mut self, enabled: bool) {
        self.params.enable_early_data = enabled;
    }

    /// Whether QUIC is enabled for new streams.
    pub fn is_quic_enabled(&self) -> bool {
        self.params.enable_quic
    }

    /// Disables QUIC for new streams.
    pub fn disable_quic(&mut self) {
        self.params.enable_quic = false;
    }

    /// Whether QUIC is forcibly used for `destination`.
    pub fn should_force_quic(
        &self,
        destination: &SchemeHostPort,
        proxy_info: &ProxyInfo,
        is_websocket: bool,
    ) -> bool {
        if !self.is_quic_enabled() {
            return false;
        }
        if is_websocket {
            return false;
        }
        if !proxy_info.is_direct()
            && !proxy_info
                .proxy_chain()
                .and_then(|chain| chain.last())
                .is_some_and(|server| server.is_quic())
        {
            return false;
        }
        let quic_params = self.context.quic_context.params();
        (quic_params.force_quic_everywhere
            || quic_params.origins_to_force_quic_on.contains(destination))
            && scheme_is_cryptographic(destination.scheme())
    }

    /// Ignores certificate errors on new connection attempts.
    pub fn ignore_certificate_errors_for_testing(&mut self) {
        self.params.ignore_certificate_errors = true;
    }

    /// Rewrites the port of `endpoint` when a testing fixed port is set.
    pub fn apply_testing_fixed_port(&self, endpoint: &mut SchemeHostPort, idna: &dyn Idna) {
        let using_ssl = scheme_is_cryptographic(endpoint.scheme());
        if !using_ssl && self.params.testing_fixed_http_port != 0 {
            *endpoint = SchemeHostPort::new(
                idna,
                endpoint.scheme(),
                endpoint.host(),
                self.params.testing_fixed_http_port,
            );
        } else if using_ssl && self.params.testing_fixed_https_port != 0 {
            *endpoint = SchemeHostPort::new(
                idna,
                endpoint.scheme(),
                endpoint.host(),
                self.params.testing_fixed_https_port,
            );
        }
    }

    /// Closes every connection in the session's pools.
    pub fn close_all_connections(&mut self, net_error: i32, net_log_reason_utf8: &str) {
        self.pools
            .normal_socket_pool_manager()
            .flush_socket_pools_with_error(net_error, net_log_reason_utf8);
        self.pools
            .websocket_socket_pool_manager()
            .flush_socket_pools_with_error(net_error, net_log_reason_utf8);
        self.pools
            .http_stream_pool()
            .flush_with_error(net_error, net_log_reason_utf8);
        self.pools
            .spdy_session_pool()
            .close_current_sessions(net_error);
        self.pools.quic_session_pool().close_all_sessions(net_error);
    }

    /// Closes the idle connections in the session's pools.
    pub fn close_idle_connections(&mut self, net_log_reason_utf8: &str) {
        self.pools
            .normal_socket_pool_manager()
            .close_idle_sockets(net_log_reason_utf8);
        self.pools
            .websocket_socket_pool_manager()
            .close_idle_sockets(net_log_reason_utf8);
        self.pools
            .http_stream_pool()
            .close_idle_streams(net_log_reason_utf8);
        self.pools
            .spdy_session_pool()
            .close_current_idle_sessions(net_log_reason_utf8);
    }

    /// Called when the power is suspended: marks the session and closes idle
    /// connections.
    pub fn on_suspend(&mut self) {
        self.power_suspended = true;
        self.close_idle_connections("Entering suspend mode");
    }

    /// Called when the power is resumed.
    pub fn on_resume(&mut self) {
        self.power_suspended = false;
    }
}

impl<CV, PRS, PD> Drop for HttpNetworkSession<'_, CV, PRS, PD>
where
    CV: CertVerifier + ?Sized,
    PRS: ProxyResolutionService + ?Sized,
    PD: ProxyDelegate + ?Sized,
{
    fn drop(&mut self) {
        self.pools.http_stream_pool().on_shutting_down();
        self.pools.spdy_session_pool().close_all_sessions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_defaults_match_chromium() {
        let params = HttpNetworkSessionParams::default();
        assert!(!params.ignore_certificate_errors);
        assert_eq!(0, params.testing_fixed_http_port);
        assert_eq!(0, params.testing_fixed_https_port);
        assert!(params.enable_spdy_ping_based_connection_checking);
        assert!(params.enable_http2);
        assert_eq!(15 * 1024 * 1024, params.spdy_session_max_recv_window_size);
        assert_eq!(10000, params.spdy_session_max_queued_capped_frames);
        assert!(params.quic_host_allowlist.is_empty());
        assert!(params.enable_quic);
        assert!(!params.enable_early_data);
        assert!(params.use_dns_https_svcb_alpn);
        assert!(!params.ignore_ip_address_changes);
        assert!(params.greased_http2_frame.is_none());
    }

    #[test]
    fn default_http2_settings_are_applied() {
        let settings = add_default_http2_settings(SettingsMap::new());
        assert_eq!(
            Some(&K_SPDY_DISABLE_PUSH),
            settings.get(&SETTINGS_ENABLE_PUSH)
        );
        assert_eq!(
            Some(&K_SPDY_MAX_HEADER_TABLE_SIZE),
            settings.get(&SETTINGS_HEADER_TABLE_SIZE)
        );
        assert_eq!(
            Some(&(K_SPDY_STREAM_MAX_RECV_WINDOW_SIZE as u32)),
            settings.get(&SETTINGS_INITIAL_WINDOW_SIZE)
        );
        assert_eq!(
            Some(&K_SPDY_MAX_HEADER_LIST_SIZE),
            settings.get(&SETTINGS_MAX_HEADER_LIST_SIZE)
        );
    }

    #[test]
    fn default_http2_settings_keep_caller_values_except_push() {
        let mut caller = SettingsMap::new();
        caller.insert(SETTINGS_ENABLE_PUSH, 1);
        caller.insert(SETTINGS_HEADER_TABLE_SIZE, 7);
        let settings = add_default_http2_settings(caller);
        assert_eq!(
            Some(&K_SPDY_DISABLE_PUSH),
            settings.get(&SETTINGS_ENABLE_PUSH)
        );
        assert_eq!(Some(&7), settings.get(&SETTINGS_HEADER_TABLE_SIZE));
    }

    #[test]
    fn cryptographic_schemes() {
        assert!(scheme_is_cryptographic(b"https"));
        assert!(scheme_is_cryptographic(b"wss"));
        assert!(!scheme_is_cryptographic(b"http"));
        assert!(!scheme_is_cryptographic(b"ws"));
    }
}
