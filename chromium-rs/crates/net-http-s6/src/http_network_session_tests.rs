// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `HttpNetworkSession` with fake pools. They are not from C++, which
//! has no unit tests for this class.

use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_IO_PENDING};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::Scheme;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::ech_mode::EchMode;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_cert_s1::quic_context::{
    QuicClock, QuicConnectionHelperInterface, QuicConstants, QuicRandom,
};
use net_cert_s1::ssl_config_service::{ObserverList, SSLContextConfig};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s8::http_response_body_drainer::{HttpStream, OneShotTimer};
use net_http_s8::websocket_endpoint_lock_manager::EndpointLock;
use net_log_s1::net_log_source::NetLogSource;
use net_proxy_resolution_s1::proxy_resolution_request::ProxyResolutionRequest;
use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;
use net_socket_s1::datagram_client_socket::DatagramClientSocket;
use net_socket_s1::datagram_socket::BindType;
use third_party_api::quiche::ParsedQuicVersion;
use url_s2::gurl::GURL;

/// The calls that the fakes got, in order.
type Log = Rc<RefCell<Vec<String>>>;

struct Pool {
    name: &'static str,
    log: Log,
}

impl Pool {
    fn call(&self, what: impl std::fmt::Display) {
        self.log.borrow_mut().push(format!("{}: {what}", self.name));
    }
    fn info(&self) -> Value {
        Value::String(self.name.to_string())
    }
}

impl SpdySessionPoolOps for Pool {
    fn close_all_sessions(&mut self) {
        self.call("close all");
    }
    fn close_current_sessions(&mut self, net_error: i32) {
        self.call(format!("close current {net_error}"));
    }
    fn close_current_idle_sessions(&mut self, reason: &str) {
        self.call(format!("close idle {reason}"));
    }
    fn spdy_session_pool_info_to_value(&mut self) -> Value {
        self.info()
    }
}

impl QuicSessionPoolOps for Pool {
    fn close_all_sessions(&mut self, net_error: i32) {
        self.call(format!("close all {net_error}"));
    }
    fn quic_session_pool_info_to_value(&mut self) -> Value {
        self.info()
    }
}

impl HttpStreamPoolOps for Pool {
    fn on_shutting_down(&mut self) {
        self.call("shutting down");
    }
    fn flush_with_error(&mut self, net_error: i32, reason: &str) {
        self.call(format!("flush {net_error} {reason}"));
    }
    fn close_idle_streams(&mut self, reason: &str) {
        self.call(format!("close idle {reason}"));
    }
}

impl ClientSocketPoolManagerOps for Pool {
    fn flush_socket_pools_with_error(&mut self, net_error: i32, reason: &str) {
        self.call(format!("flush {net_error} {reason}"));
    }
    fn close_idle_sockets(&mut self, reason: &str) {
        self.call(format!("close idle {reason}"));
    }
    fn socket_pool_info_to_value(&mut self) -> Value {
        self.info()
    }
}

struct Pools {
    spdy: Pool,
    quic: Pool,
    stream: Pool,
    normal: Pool,
    websocket: Pool,
}

impl HttpNetworkSessionPools for Pools {
    fn spdy_session_pool(&mut self) -> &mut dyn SpdySessionPoolOps {
        &mut self.spdy
    }
    fn quic_session_pool(&mut self) -> &mut dyn QuicSessionPoolOps {
        &mut self.quic
    }
    fn http_stream_pool(&mut self) -> &mut dyn HttpStreamPoolOps {
        &mut self.stream
    }
    fn normal_socket_pool_manager(&mut self) -> &mut dyn ClientSocketPoolManagerOps {
        &mut self.normal
    }
    fn websocket_socket_pool_manager(&mut self) -> &mut dyn ClientSocketPoolManagerOps {
        &mut self.websocket
    }
}

struct NoSockets;

impl ClientSocketFactory for NoSockets {
    fn create_datagram_client_socket(
        &self,
        _bind_type: BindType,
        _target_network: NetworkHandle,
        _net_log: Option<&NetLog>,
        _source: &NetLogSource,
    ) -> Box<dyn DatagramClientSocket> {
        panic!("no test makes a socket")
    }
}

#[derive(Default)]
struct NoProxies(ProxyRetryInfoMap);

impl ProxyResolutionService for NoProxies {
    type Delegate = NoDelegate;

    fn resolve_proxy(
        &mut self,
        _url: &GURL,
        _method: &str,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _results: &mut ProxyInfo,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolutionRequest>>,
        _net_log: &NetLogWithSource<'_>,
        _priority: RequestPriority,
    ) -> i32 {
        ERR_ABORTED
    }
    fn report_success(&mut self, _proxy_info: &ProxyInfo) {}
    fn set_proxy_delegate(&mut self, _delegate: Option<Rc<RefCell<NoDelegate>>>) {}
    fn on_shutdown(&mut self) {}
    fn clear_bad_proxies_cache(&mut self) {}
    fn proxy_retry_info(&self) -> &ProxyRetryInfoMap {
        &self.0
    }
    fn get_proxy_net_log_values(&mut self) -> Dict {
        Dict::new()
    }
}

#[derive(Default)]
struct FakeSslConfigService(ObserverList);

impl SSLConfigService for FakeSslConfigService {
    fn observers(&self) -> &ObserverList {
        &self.0
    }
    fn get_ssl_context_config(&self) -> SSLContextConfig {
        SSLContextConfig::default()
    }
    fn get_ech_mode(&self, _hostname: &str) -> EchMode {
        panic!("no test asks for the ECH mode")
    }
    fn can_share_connection_with_client_certs(&self, _hostname: &str) -> bool {
        false
    }
}

#[derive(Debug)]
struct Helper;

impl QuicClock for Helper {}
impl QuicRandom for Helper {}
impl QuicConnectionHelperInterface for Helper {
    fn clock(&self) -> &dyn QuicClock {
        self
    }
    fn random_generator(&self) -> &dyn QuicRandom {
        self
    }
}

struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        Some(host.to_vec())
    }
}

struct DropTasks;

impl TaskRunner for DropTasks {
    fn post_delayed_task(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
        // Dropping it now would be against the contract of the trait.
        std::mem::forget(task);
    }
}

type Session<'a> = HttpNetworkSession<'a, NoVerifier, NoProxies, NoDelegate>;

type NoVerifier = dyn CertVerifier<VerifyResult = ()>;
type NoDelegate = dyn ProxyDelegate<
    RequestHeaders = (),
    ResponseHeaders = (),
    ProxyResolutionService = NoProxies,
>;

/// What outlives the session.
struct Deps {
    log: Log,
    features: FeatureList,
    proxies: NoProxies,
    ssl_config: FakeSslConfigService,
    properties: HttpServerProperties,
    quic: QuicContext,
}

impl Deps {
    fn new() -> Self {
        let features = FeatureList::default();
        let constants = QuicConstants {
            ping_timeout_secs: 15,
            max_time_for_crypto_handshake_secs: 10,
            initial_idle_timeout_secs: 5,
            default_max_packet_size: 1350,
        };
        Self {
            log: Log::default(),
            proxies: NoProxies::default(),
            ssl_config: FakeSslConfigService::default(),
            properties: HttpServerProperties::new(
                Box::new(AsciiIdna),
                Histograms::default(),
                &features,
                None,
                Vec::new(),
            ),
            quic: QuicContext::new(Box::new(Helper), &features, &constants),
            features,
        }
    }

    fn session(&self) -> Session<'_> {
        self.session_with(HttpNetworkSessionParams::default())
    }

    fn session_with(&self, params: HttpNetworkSessionParams) -> Session<'_> {
        let pool = |name| Pool {
            name,
            log: self.log.clone(),
        };
        let context = HttpNetworkSessionContext {
            client_socket_factory: &NoSockets,
            host_resolver: None,
            cert_verifier: None,
            transport_security_state: None,
            sct_auditing_delegate: None,
            proxy_resolution_service: &self.proxies,
            proxy_delegate: None,
            http_user_agent_settings: None,
            ssl_config_service: &self.ssl_config,
            http_auth_handler_factory: None,
            net_log: None,
            http_server_properties: &self.properties,
            quic_context: &self.quic,
        };
        let pools = Pools {
            spdy: pool("spdy"),
            quic: pool("quic"),
            stream: pool("stream"),
            normal: pool("normal"),
            websocket: pool("websocket"),
        };
        HttpNetworkSession::new(
            params,
            context,
            Box::new(pools),
            Rc::new(DropTasks),
            &self.features,
        )
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut())
    }
}

fn server(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
}

#[test]
fn close_order() {
    let deps = Deps::new();
    let mut session = deps.session();
    session.close_all_connections(ERR_ABORTED, "why");
    assert_eq!(
        deps.take_log(),
        [
            "normal: flush -3 why",
            "websocket: flush -3 why",
            "stream: flush -3 why",
            "spdy: close current -3",
            "quic: close all -3",
        ]
    );
    let idle = |reason: &str| {
        ["normal", "websocket", "stream", "spdy"].map(|name| format!("{name}: close idle {reason}"))
    };
    session.close_idle_connections("idle");
    assert_eq!(deps.take_log(), idle("idle"));

    assert!(!session.power_suspended());
    session.on_suspend();
    assert!(session.power_suspended());
    assert_eq!(deps.take_log(), idle("Entering suspend mode"));
    session.on_resume();
    assert!(!session.power_suspended());

    drop(session);
    assert_eq!(
        deps.take_log(),
        ["stream: shutting down", "spdy: close all"]
    );
}

#[test]
fn protocols() {
    let deps = Deps::new();
    let session = deps.session();
    assert_eq!(
        *session.get_alpn_protos(),
        [NextProto::ProtoHTTP2, NextProto::ProtoHTTP11]
    );
    assert!(session
        .get_application_settings()
        .contains_key(&NextProto::ProtoHTTP2));
    let session = deps.session_with(HttpNetworkSessionParams {
        enable_http2: false,
        ..Default::default()
    });
    assert_eq!(*session.get_alpn_protos(), [NextProto::ProtoHTTP11]);
    assert!(session.get_application_settings().is_empty());
}

#[test]
fn quic_info() {
    let mut deps = Deps::new();
    let quic = deps.quic.params_mut();
    quic.supported_versions = vec![ParsedQuicVersion::rfc_v1()];
    quic.connection_options = vec![u32::from_le_bytes(*b"TIME"), u32::from_le_bytes(*b"TBBR")];
    quic.origins_to_force_quic_on = BTreeSet::from([server("https", "a.test", 443)]);
    quic.max_packet_length = 1251;
    quic.idle_connection_timeout = TimeDelta::from_millis(29_999);
    quic.initial_rtt_for_handshake = TimeDelta::from_millis(57);
    quic.max_migrations_to_non_default_network_on_write_error = 5;
    let mut session = deps.session();
    let Value::Dict(dict) = session.quic_info_to_value() else {
        panic!("the info is a dictionary");
    };
    let text = |text: &str| Value::String(text.to_string());
    assert_eq!(dict.len(), 25);
    for (key, value) in [
        ("sessions", text("quic")),
        ("quic_enabled", Value::Bool(true)),
        (
            "connection_options",
            Value::List(vec![text("TIME"), text("TBBR")]),
        ),
        (
            "origins_to_force_quic_on",
            Value::List(vec![text("https://a.test")]),
        ),
        ("max_packet_length", Value::Int(1251)),
        ("idle_connection_timeout_seconds", Value::Int(29)),
        ("ping_timeout_seconds", Value::Int(15)),
        ("initial_rtt_for_handshake_milliseconds", Value::Int(57)),
        (
            "max_num_migrations_to_non_default_network_on_write_error",
            Value::Int(5),
        ),
    ] {
        assert_eq!(dict.get(key), Some(&value), "{key}");
    }
    drop(session);

    // Every number of milliseconds is exact.
    for ms in 0..2_000 {
        let quic = deps.quic.params_mut();
        quic.force_quic_everywhere = true;
        quic.retransmittable_on_wire_timeout = TimeDelta::from_millis(ms);
        let mut session = deps.session();
        let Value::Dict(dict) = session.quic_info_to_value() else {
            panic!("the info is a dictionary");
        };
        assert_eq!(
            dict.get("retransmittable_on_wire_timeout_milliseconds"),
            Some(&Value::Int(ms as i32))
        );
        assert_eq!(
            dict.get("origins_to_force_quic_on"),
            Some(&Value::List(vec![text("<everywhere>")]))
        );
    }
}

fn proxy(scheme: Scheme) -> ProxyInfo {
    let mut info = ProxyInfo::default();
    info.use_proxy_chain(ProxyChain::from_scheme_and_host(
        scheme,
        HostPortPair::new("proxy.test", 443),
    ));
    info
}

#[test]
fn should_force_quic() {
    let mut deps = Deps::new();
    let listed = server("https", "a.test", 443);
    let other = server("https", "b.test", 443);
    let plain = server("http", "a.test", 80);
    let direct = ProxyInfo::direct();
    deps.quic.params_mut().origins_to_force_quic_on =
        BTreeSet::from([listed.clone(), plain.clone()]);
    {
        let mut session = deps.session();
        assert!(session.should_force_quic(&listed, &direct, false));
        assert!(!session.should_force_quic(&listed, &direct, true));
        assert!(!session.should_force_quic(&other, &direct, false));
        assert!(!session.should_force_quic(&plain, &direct, false));
        assert!(session.should_force_quic(&listed, &proxy(Scheme::Quic), false));
        assert!(!session.should_force_quic(&listed, &proxy(Scheme::Https), false));

        // A proxy info without a chain, and one with an invalid chain.
        let mut invalid = ProxyInfo::default();
        invalid.use_proxy_chain(ProxyChain::new());
        for info in [ProxyInfo::default(), invalid] {
            let result = catch_unwind(AssertUnwindSafe(|| {
                session.should_force_quic(&listed, &info, false)
            }));
            assert!(result.is_err());
        }

        session.disable_quic();
        assert!(!session.should_force_quic(&listed, &direct, false));
    }
    deps.quic.params_mut().force_quic_everywhere = true;
    let session = deps.session();
    assert!(session.should_force_quic(&other, &direct, false));
    assert!(!session.should_force_quic(&plain, &direct, false));
}

#[test]
fn testing_fixed_ports() {
    let deps = Deps::new();
    let session = deps.session_with(HttpNetworkSessionParams {
        testing_fixed_http_port: 8080,
        testing_fixed_https_port: 8443,
        ..Default::default()
    });
    for (scheme, port) in [("http", 8080), ("ws", 8080), ("https", 8443), ("wss", 8443)] {
        let mut endpoint = server(scheme, "a.test", 1);
        session.apply_testing_fixed_port(&mut endpoint, &AsciiIdna);
        assert_eq!(endpoint, server(scheme, "a.test", port));
    }
    let session = deps.session();
    let mut endpoint = server("https", "a.test", 1);
    session.apply_testing_fixed_port(&mut endpoint, &AsciiIdna);
    assert_eq!(endpoint, server("https", "a.test", 1));
}

#[test]
fn websocket_locks_are_partitioned_by_default() {
    let mut deps = Deps::new();
    let transient = NetworkAnonymizationKey::create_transient();
    for enabled in [true, false] {
        let feature = &PARTITION_WEB_SOCKET_ENDPOINT_LOCKS_BY_NETWORK_ANONYMIZATION_KEY;
        if !enabled {
            deps.features.set_enabled(feature, false);
        }
        let session = deps.session();
        let manager = session.websocket_endpoint_lock_manager();
        let lock = |nak: &NetworkAnonymizationKey| {
            let endpoint = IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None);
            EndpointLock::new(manager, endpoint, nak.clone())
        };
        let mut first = lock(&NetworkAnonymizationKey::default());
        let mut second = lock(&transient);
        assert_eq!(first.lock_endpoint(Box::new(|| ())), 0);
        let expected = if enabled { 0 } else { ERR_IO_PENDING };
        assert_eq!(second.lock_endpoint(Box::new(|| ())), expected);
    }
}

type ReadCallback = Rc<RefCell<Option<Box<dyn FnOnce(i32)>>>>;

struct Stream {
    callback: ReadCallback,
    log: Log,
}

impl HttpStream for Stream {
    fn read_response_body(&mut self, _buf_len: usize, callback: Box<dyn FnOnce(i32)>) -> i32 {
        *self.callback.borrow_mut() = Some(callback);
        ERR_IO_PENDING
    }
    fn is_response_body_complete(&self) -> bool {
        true
    }
    fn can_reuse_connection(&self) -> bool {
        true
    }
    fn close(&mut self, not_reusable: bool) {
        self.log
            .borrow_mut()
            .push(format!("drained, not reusable: {not_reusable}"));
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.log.borrow_mut().push("stream dropped".to_string());
    }
}

struct Timer;

impl OneShotTimer for Timer {
    fn start(&mut self, _delay: TimeDelta, _task: Box<dyn FnOnce()>) {}
    fn stop(&mut self) {}
}

#[test]
fn the_session_owns_the_drainers() {
    let deps = Deps::new();
    let session = deps.session();
    let start = || {
        let callback = ReadCallback::default();
        let stream = Stream {
            callback: callback.clone(),
            log: deps.log.clone(),
        };
        session.start_response_drainer(HttpResponseBodyDrainer::new(
            Box::new(stream),
            Box::new(Timer),
        ));
        callback
    };
    // The first one finishes, and leaves the session.
    let read = start().borrow_mut().take().expect("the read has started");
    assert_eq!(deps.take_log(), Vec::<String>::new());
    read(0);
    assert_eq!(
        deps.take_log(),
        ["drained, not reusable: false", "stream dropped"]
    );
    // The second one is dropped by the session, after the stream pool shuts
    // down and before the SPDY sessions close.
    let late = start();
    drop(session);
    assert_eq!(
        deps.take_log(),
        ["stream: shutting down", "stream dropped", "spdy: close all"]
    );
    // A late read finds nobody.
    let read = late.borrow_mut().take().expect("the read has started");
    read(0);
    assert!(deps.take_log().is_empty());
}
