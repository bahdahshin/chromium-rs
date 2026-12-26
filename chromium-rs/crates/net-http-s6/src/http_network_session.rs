// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/http/http_network_session.h and http_network_session.cc.
//!
//! The session owns the connection pools. The pools themselves are not ported
//! in this crate, so the session holds them as trait objects built by an
//! implementation of [`HttpNetworkSessionPools`]. The C++ classes that are
//! reached through those traits are listed in the crate docs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::value::{Dict, List, Value};
use net_base_s3::features::{
    ENABLE_TLS13_EARLY_DATA, PARTITION_WEB_SOCKET_ENDPOINT_LOCKS_BY_NETWORK_ANONYMIZATION_KEY,
};
use net_base_s4::http_user_agent_settings::HttpUserAgentSettings;
use net_base_s5::proxy_delegate::ProxyDelegate;
use net_cert_s1::cert_verifier::CertVerifier;
use net_cert_s1::quic_context::{QuicContext, QuicParams};
use net_cert_s1::sct_auditing_delegate::SCTAuditingDelegate;
use net_cert_s1::ssl_config_service::SSLConfigService;
use net_dns_s1::host_resolver::HostResolver;
use net_http_s2::transport_security_state::TransportSecurityState;
use net_http_s3::http_server_properties::HttpServerProperties;
use net_http_s7::http_auth_handler_factory::HttpAuthHandlerFactory;
use net_http_s8::http_auth_cache::HttpAuthCache;
use net_http_s8::http_response_body_drainer::{HttpResponseBodyDrainer, ResponseDrainerOwner};
use net_http_s8::ssl_client_session_cache::{
    Config as SslSessionCacheConfig, SSLClientSessionCache,
};
use net_http_s8::websocket_endpoint_lock_manager::{TaskRunner, WebSocketEndpointLockManager};
use net_log_s1::net_log::NetLog;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_socket_s1::client_socket_factory::ClientSocketFactory;
use net_socket_s1::proxy_resolution_service::ProxyResolutionService;
use net_ssl_s1::next_proto::{NextProto, NextProtoVector};
use net_ssl_s1::ssl_config::ApplicationSettings;
use third_party_api::icu::Idna;
use third_party_api::quiche::{
    parsed_quic_version_to_string, quic_tag_to_string, SettingsMap, SETTINGS_ENABLE_PUSH,
    SETTINGS_HEADER_TABLE_SIZE, SETTINGS_INITIAL_WINDOW_SIZE, SETTINGS_MAX_HEADER_LIST_SIZE,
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
    pub http_auth_handler_factory: Option<&'a dyn HttpAuthHandlerFactory<'a>>,
    pub net_log: Option<&'a NetLog>,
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

/// The response drainers of a session: `response_drainers_`. A drainer removes
/// itself from here through [`ResponseDrainerOwner`].
#[derive(Default)]
pub struct ResponseDrainers {
    drainers: RefCell<BTreeMap<u64, HttpResponseBodyDrainer>>,
}

impl ResponseDrainerOwner for ResponseDrainers {
    /// `RemoveResponseDrainer()`. The drainer is dropped after the borrow ends.
    fn remove_response_drainer(&self, drainer_id: u64) {
        let removed = self.drainers.borrow_mut().remove(&drainer_id);
        debug_assert!(removed.is_some(), "the drainer is not registered");
        drop(removed);
    }
}

/// Sets the QUIC limits that the C++ constructor sets on the
/// HttpServerProperties. The session holds the properties by shared reference,
/// so the caller must call this before it creates the session.
pub fn apply_quic_limits_to_http_server_properties(
    properties: &mut HttpServerProperties,
    features: &FeatureList,
    quic_params: &QuicParams,
) {
    properties.set_max_server_configs_stored_in_properties(
        quic_params.max_server_configs_stored_in_properties,
    );
    properties.set_broken_alternative_services_delay_params(
        features,
        quic_params.initial_delay_for_broken_alternative_service,
        quic_params.exponential_backoff_on_initial_delay,
    );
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
    net_log: Option<&'a NetLog>,
    http_auth_handler_factory: Option<&'a dyn HttpAuthHandlerFactory<'a>>,
    http_auth_cache: HttpAuthCache,
    ssl_client_session_cache: SSLClientSessionCache,
    websocket_endpoint_lock_manager: WebSocketEndpointLockManager,
    response_drainers: Rc<ResponseDrainers>,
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
    ///
    /// `task_runner` runs the delayed unlocks of the WebSocket endpoint locks.
    /// `features` says whether these locks are partitioned by network
    /// anonymization key, which is the default. The C++ lock manager reads the
    /// feature itself.
    pub fn new(
        params: HttpNetworkSessionParams,
        context: HttpNetworkSessionContext<'a, CV, PRS, PD>,
        pools: Box<dyn HttpNetworkSessionPools + 'a>,
        task_runner: Rc<dyn TaskRunner>,
        features: &FeatureList,
    ) -> Self {
        let mut next_protos = NextProtoVector::new();
        let mut application_settings = ApplicationSettings::new();
        if params.enable_http2 {
            next_protos.push(NextProto::ProtoHTTP2);
            application_settings.insert(NextProto::ProtoHTTP2, Vec::new());
        }
        next_protos.push(NextProto::ProtoHTTP11);
        let http_auth_cache =
            HttpAuthCache::new(params.key_auth_cache_server_entries_by_network_anonymization_key);
        Self {
            params,
            net_log: context.net_log,
            http_auth_handler_factory: context.http_auth_handler_factory,
            context,
            pools,
            http_auth_cache,
            ssl_client_session_cache: SSLClientSessionCache::new(SslSessionCacheConfig::default()),
            websocket_endpoint_lock_manager: WebSocketEndpointLockManager::new(
                task_runner,
                features
                    .is_enabled(&PARTITION_WEB_SOCKET_ENDPOINT_LOCKS_BY_NETWORK_ANONYMIZATION_KEY),
            ),
            response_drainers: Rc::new(ResponseDrainers::default()),
            next_protos,
            application_settings,
            power_suspended: false,
        }
    }

    /// The HTTP/2 settings the session sends, with the defaults applied.
    pub fn effective_http2_settings(&self) -> SettingsMap {
        add_default_http2_settings(self.params.http2_settings.clone())
    }

    /// `http_auth_cache()`.
    pub fn http_auth_cache(&mut self) -> &mut HttpAuthCache {
        &mut self.http_auth_cache
    }

    /// `websocket_endpoint_lock_manager()`.
    pub fn websocket_endpoint_lock_manager(&self) -> &WebSocketEndpointLockManager {
        &self.websocket_endpoint_lock_manager
    }

    /// `net_log()`.
    pub fn net_log(&self) -> Option<&'a NetLog> {
        self.net_log
    }

    /// `http_auth_handler_factory()`.
    pub fn http_auth_handler_factory(&self) -> Option<&'a dyn HttpAuthHandlerFactory<'a>> {
        self.http_auth_handler_factory
    }

    /// `StartResponseDrainer()`. The session owns the drainer until it finishes.
    pub fn start_response_drainer(&self, drainer: HttpResponseBodyDrainer) {
        let id = drainer.id();
        let previous = self
            .response_drainers
            .drainers
            .borrow_mut()
            .insert(id, drainer.clone());
        debug_assert!(previous.is_none(), "the drainer is already registered");
        let owner: Rc<dyn ResponseDrainerOwner> = Rc::clone(&self.response_drainers) as _;
        drainer.start(owner);
    }

    /// `ClearSSLSessionCache()`.
    pub fn clear_ssl_session_cache(&mut self) {
        self.ssl_client_session_cache.flush();
    }

    /// `QuicInfoToValue()`. The QUIC parameters come from the QuicContext.
    pub fn quic_info_to_value(&mut self) -> Value {
        let quic_enabled = self.is_quic_enabled();
        let sessions = self
            .pools
            .quic_session_pool()
            .quic_session_pool_info_to_value();
        let quic_context = self.context.quic_context;
        let quic = quic_context.params();
        let secs = |delta: chromium_base::time::TimeDelta| delta.in_secs() as i32;
        let millis = |delta: chromium_base::time::TimeDelta| delta.in_millis() as i32;
        let mut dict = Dict::new();
        dict.insert("sessions".to_string(), sessions);
        dict.insert("quic_enabled".to_string(), Value::Bool(quic_enabled));
        let connection_options: List = quic
            .connection_options
            .iter()
            .map(|tag| Value::String(quic_tag_to_string(*tag)))
            .collect();
        dict.insert(
            "connection_options".to_string(),
            Value::List(connection_options),
        );
        let supported_versions: List = quic
            .supported_versions
            .iter()
            .map(|version| Value::String(parsed_quic_version_to_string(*version).to_string()))
            .collect();
        dict.insert(
            "supported_versions".to_string(),
            Value::List(supported_versions),
        );
        let origins: List = if quic.force_quic_everywhere {
            vec![Value::String("<everywhere>".to_string())]
        } else {
            quic.origins_to_force_quic_on
                .iter()
                .map(|origin| {
                    Value::String(String::from_utf8_lossy(&origin.serialize()).into_owned())
                })
                .collect()
        };
        dict.insert("origins_to_force_quic_on".to_string(), Value::List(origins));
        dict.insert(
            "max_packet_length".to_string(),
            Value::Int(quic.max_packet_length as i32),
        );
        dict.insert(
            "max_server_configs_stored_in_properties".to_string(),
            Value::Int(quic.max_server_configs_stored_in_properties as i32),
        );
        dict.insert(
            "idle_connection_timeout_seconds".to_string(),
            Value::Int(secs(quic.idle_connection_timeout)),
        );
        dict.insert(
            "ping_timeout_seconds".to_string(),
            Value::Int(secs(quic.ping_timeout)),
        );
        dict.insert(
            "reduced_ping_timeout_seconds".to_string(),
            Value::Int(secs(quic.reduced_ping_timeout)),
        );
        dict.insert(
            "retry_without_alt_svc_on_quic_errors".to_string(),
            Value::Bool(quic.retry_without_alt_svc_on_quic_errors),
        );
        dict.insert(
            "close_sessions_on_ip_change".to_string(),
            Value::Bool(quic.close_sessions_on_ip_change),
        );
        dict.insert(
            "goaway_sessions_on_ip_change".to_string(),
            Value::Bool(quic.goaway_sessions_on_ip_change),
        );
        dict.insert(
            "migrate_sessions_on_network_change_v2".to_string(),
            Value::Bool(quic.migrate_sessions_on_network_change_v2),
        );
        dict.insert(
            "migrate_sessions_early_v2".to_string(),
            Value::Bool(quic.migrate_sessions_early_v2),
        );
        dict.insert(
            "retransmittable_on_wire_timeout_milliseconds".to_string(),
            Value::Int(millis(quic.retransmittable_on_wire_timeout)),
        );
        dict.insert(
            "retry_on_alternate_network_before_handshake".to_string(),
            Value::Bool(quic.retry_on_alternate_network_before_handshake),
        );
        dict.insert(
            "migrate_idle_sessions".to_string(),
            Value::Bool(quic.migrate_idle_sessions),
        );
        dict.insert(
            "idle_session_migration_period_seconds".to_string(),
            Value::Int(secs(quic.idle_session_migration_period)),
        );
        dict.insert(
            "max_time_on_non_default_network_seconds".to_string(),
            Value::Int(secs(quic.max_time_on_non_default_network)),
        );
        dict.insert(
            "max_num_migrations_to_non_default_network_on_write_error".to_string(),
            Value::Int(quic.max_migrations_to_non_default_network_on_write_error as i32),
        );
        dict.insert(
            "max_num_migrations_to_non_default_network_on_path_degrading".to_string(),
            Value::Int(quic.max_migrations_to_non_default_network_on_path_degrading as i32),
        );
        dict.insert(
            "allow_server_migration".to_string(),
            Value::Bool(quic.allow_server_migration),
        );
        dict.insert(
            "estimate_initial_rtt".to_string(),
            Value::Bool(quic.estimate_initial_rtt),
        );
        dict.insert(
            "initial_rtt_for_handshake_milliseconds".to_string(),
            Value::Int(millis(quic.initial_rtt_for_handshake)),
        );
        Value::Dict(dict)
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
        self.get_socket_pool_manager(SocketPoolType::Normal)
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
    ///
    /// # Panics
    ///
    /// Panics if QUIC may be used and `proxy_info` has no proxy chain, or an
    /// invalid one. C++ then fails a `CHECK`, or reads an empty value.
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
        if !proxy_info.is_direct() {
            let last = proxy_info.proxy_chain().and_then(|chain| chain.last());
            assert!(last.is_some(), "ShouldForceQuic: no valid proxy chain");
            if !last.is_some_and(|server| server.is_quic()) {
                return false;
            }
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

    /// `GetSocketPoolManager(pool_type)`.
    fn get_socket_pool_manager(
        &mut self,
        pool_type: SocketPoolType,
    ) -> &mut dyn ClientSocketPoolManagerOps {
        match pool_type {
            SocketPoolType::Normal => self.pools.normal_socket_pool_manager(),
            SocketPoolType::WebSocket => self.pools.websocket_socket_pool_manager(),
        }
    }

    /// Closes every connection in the session's pools.
    pub fn close_all_connections(&mut self, net_error: i32, net_log_reason_utf8: &str) {
        self.get_socket_pool_manager(SocketPoolType::Normal)
            .flush_socket_pools_with_error(net_error, net_log_reason_utf8);
        self.get_socket_pool_manager(SocketPoolType::WebSocket)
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
        self.get_socket_pool_manager(SocketPoolType::Normal)
            .close_idle_sockets(net_log_reason_utf8);
        self.get_socket_pool_manager(SocketPoolType::WebSocket)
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
        let drainers = std::mem::take(&mut *self.response_drainers.drainers.borrow_mut());
        drop(drainers);
        self.pools.spdy_session_pool().close_all_sessions();
    }
}

#[cfg(test)]
#[path = "http_network_session_tests.rs"]
mod session_tests;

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
