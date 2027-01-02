// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/stream_attempt.h` and `net/socket/stream_attempt.cc`.
//!
//! [`StreamAttempt`] is the state that every connection attempt to one IP
//! endpoint has. Its behaviour is the pure virtual methods of the C++ class:
//! they are the [`StreamAttemptImpl`] trait, which a subclass implements. The
//! subclass holds a `StreamAttempt` and gives it back through
//! [`StreamAttemptImpl::base`], and the provided methods of the trait are the
//! C++ non-virtual methods (`Start`, `NotifyOfCompletion`).

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::ConnectTiming;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s5::proxy_delegate::ProxyDelegate;
use net_base_s7::stream_socket_close_reason::{
    stream_socket_close_reason_to_string, StreamSocketCloseReason,
};
use net_cert_s1::cert_verifier::CertVerifier;
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s6::http_network_session::HttpNetworkSession;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_socket_s1::client_socket_factory::ClientSocketFactory;
use net_socket_s1::proxy_resolution_service::ProxyResolutionService;
use net_socket_s1::socket_performance_watcher_factory::SocketPerformanceWatcherFactory;
use net_socket_s1::ssl_client_socket::SSLClientContext;
use net_socket_s1::stream_socket::StreamSocket;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;

/// The identifier of a `perfetto::Track`: its uuid. The trace writer that
/// emits events on the track is not ported, so the identifier is all that the
/// attempt keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceTrack {
    uuid: u64,
}

impl TraceTrack {
    /// Creates the identifier of the track with `uuid`.
    pub fn new(uuid: u64) -> Self {
        Self { uuid }
    }

    /// The uuid of the track.
    pub fn uuid(&self) -> u64 {
        self.uuid
    }
}

/// The monotonic clock, as the C++ `base::TimeTicks::Now()`.
fn time_ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// The `NetworkQualityEstimator` of the C++ code. That class is not ported yet,
/// so this trait is the handle that [`StreamAttemptParams`] holds. Its methods
/// are added with the class.
pub trait NetworkQualityEstimator {}

/// Common parameters for the StreamAttempt classes.
///
/// The fields are the five pointers of the C++ struct. The three that may be
/// null in C++ are `Option`s here.
#[derive(Clone, Copy)]
pub struct StreamAttemptParams<'a> {
    /// The factory of the sockets. Never null.
    pub client_socket_factory: &'a dyn ClientSocketFactory,
    /// The SSL client context. `None` if there is none.
    pub ssl_client_context:
        Option<&'a SSLClientContext<'a, dyn CertVerifier<VerifyResult = CertVerifyResult> + 'a>>,
    /// The factory of the socket performance watchers. `None` if there is none.
    pub socket_performance_watcher_factory:
        Option<&'a dyn SocketPerformanceWatcherFactory<IPAddress>>,
    /// The network quality estimator. `None` if there is none.
    pub network_quality_estimator: Option<&'a dyn NetworkQualityEstimator>,
    /// The NetLog. `None` if there is none.
    pub net_log: Option<&'a NetLog>,
}

impl<'a> StreamAttemptParams<'a> {
    /// `StreamAttemptParams::StreamAttemptParams`, with the five parameters of
    /// the C++ constructor in the same order.
    pub fn new(
        client_socket_factory: &'a dyn ClientSocketFactory,
        ssl_client_context: Option<
            &'a SSLClientContext<'a, dyn CertVerifier<VerifyResult = CertVerifyResult> + 'a>,
        >,
        socket_performance_watcher_factory: Option<
            &'a dyn SocketPerformanceWatcherFactory<IPAddress>,
        >,
        network_quality_estimator: Option<&'a dyn NetworkQualityEstimator>,
        net_log: Option<&'a NetLog>,
    ) -> Self {
        Self {
            client_socket_factory,
            ssl_client_context,
            socket_performance_watcher_factory,
            network_quality_estimator,
            net_log,
        }
    }

    /// `StreamAttemptParams::FromHttpNetworkSession`.
    ///
    /// The C++ reads the SSL client context, the socket performance watcher
    /// factory and the network quality estimator of the session too.
    /// `HttpNetworkSession` of this port has none of them, so those three are
    /// `None` here. The client socket factory and the NetLog come from the session.
    pub fn from_http_network_session<CV, PRS, PD>(
        session: &'a HttpNetworkSession<'a, CV, PRS, PD>,
    ) -> Self
    where
        CV: CertVerifier + ?Sized,
        PRS: ProxyResolutionService + ?Sized,
        PD: ProxyDelegate + ?Sized,
    {
        Self::new(
            session.context().client_socket_factory,
            None,
            None,
            None,
            session.net_log(),
        )
    }
}

/// The state of a connection attempt to one IP endpoint, as the base class
/// `StreamAttempt` has it. The subclass implements [`StreamAttemptImpl`].
pub struct StreamAttempt<'a> {
    params: &'a StreamAttemptParams<'a>,
    ip_endpoint: IPEndPoint,
    target_network: NetworkHandle,
    /// The trace track of the attempt. `None` when the attempt was made with
    /// [`StreamAttempt::new`], which has no track.
    track: Option<TraceTrack>,
    net_log: NetLogWithSource<'a>,
    net_log_attempt_event_type: NetLogEventType,
    /// Consumed when the attempt completes.
    callback: Option<CompletionOnceCallback>,
    stream_socket: Option<Box<dyn StreamSocket>>,
    connect_timing: ConnectTiming,
    cancel_reason: Option<StreamSocketCloseReason>,
}

impl<'a> StreamAttempt<'a> {
    /// Creates the state of an attempt. `params` must outlive the attempt.
    ///
    /// The NetLog of the attempt is `net_log` if one is given, and otherwise a
    /// new source of `net_log_source_type` on the NetLog of `params`.
    pub fn new(
        params: &'a StreamAttemptParams<'a>,
        ip_endpoint: IPEndPoint,
        target_network: NetworkHandle,
        net_log_source_type: NetLogSourceType,
        net_log_attempt_event_type: NetLogEventType,
        net_log: Option<NetLogWithSource<'a>>,
    ) -> Self {
        Self::create(
            params,
            ip_endpoint,
            target_network,
            None,
            net_log_source_type,
            net_log_attempt_event_type,
            net_log,
        )
    }

    /// Creates the state of an attempt on `track`, as the C++ constructor does.
    /// The other parameters are those of [`StreamAttempt::new`].
    pub fn new_with_track(
        params: &'a StreamAttemptParams<'a>,
        ip_endpoint: IPEndPoint,
        target_network: NetworkHandle,
        track: TraceTrack,
        net_log_source_type: NetLogSourceType,
        net_log_attempt_event_type: NetLogEventType,
        net_log: Option<NetLogWithSource<'a>>,
    ) -> Self {
        Self::create(
            params,
            ip_endpoint,
            target_network,
            Some(track),
            net_log_source_type,
            net_log_attempt_event_type,
            net_log,
        )
    }

    fn create(
        params: &'a StreamAttemptParams<'a>,
        ip_endpoint: IPEndPoint,
        target_network: NetworkHandle,
        track: Option<TraceTrack>,
        net_log_source_type: NetLogSourceType,
        net_log_attempt_event_type: NetLogEventType,
        net_log: Option<NetLogWithSource<'a>>,
    ) -> Self {
        let net_log = match net_log {
            Some(net_log) => net_log,
            None => NetLogWithSource::make(params.net_log, net_log_source_type),
        };
        Self {
            params,
            ip_endpoint,
            target_network,
            track,
            net_log,
            net_log_attempt_event_type,
            callback: None,
            stream_socket: None,
            connect_timing: ConnectTiming::default(),
            cancel_reason: None,
        }
    }

    /// The stream socket of the attempt, if it has one.
    pub fn stream_socket(&self) -> Option<&dyn StreamSocket> {
        self.stream_socket.as_deref()
    }

    /// `ReleaseStreamSocket`: takes the socket out of the attempt.
    pub fn release_stream_socket(&mut self) -> Option<Box<dyn StreamSocket>> {
        self.stream_socket.take()
    }

    /// The remote endpoint of the attempt.
    pub fn ip_endpoint(&self) -> &IPEndPoint {
        &self.ip_endpoint
    }

    /// The network that the attempt uses.
    pub fn target_network(&self) -> NetworkHandle {
        self.target_network
    }

    /// `track()`: the trace track of the attempt. `None` if the attempt was made
    /// with [`StreamAttempt::new`].
    pub fn track(&self) -> Option<TraceTrack> {
        self.track
    }

    /// The NetLog of the attempt.
    pub fn net_log(&self) -> &NetLogWithSource<'a> {
        &self.net_log
    }

    /// The connect timing of the attempt. It is complete only after the attempt
    /// completed. The DNS fields are never set.
    pub fn connect_timing(&self) -> &ConnectTiming {
        &self.connect_timing
    }

    /// `params()`: the parameters of the attempt.
    pub fn params(&self) -> &StreamAttemptParams<'a> {
        self.params
    }

    /// `SetCancelReason`. The reason is set once.
    pub fn set_cancel_reason(&mut self, cancel_reason: StreamSocketCloseReason) {
        assert!(
            self.cancel_reason.is_none(),
            "the cancel reason is already set"
        );
        self.cancel_reason = Some(cancel_reason);
    }

    /// `SetStreamSocket`.
    pub fn set_stream_socket(&mut self, stream_socket: Box<dyn StreamSocket>) {
        self.stream_socket = Some(stream_socket);
    }

    /// The connect timing, for changes. `mutable_connect_timing`.
    pub fn mutable_connect_timing(&mut self) -> &mut ConnectTiming {
        &mut self.connect_timing
    }

    /// `LogCompletion`: sets the time the connect ended, and logs the end of the
    /// attempt with `rv` and the cancel reason, if any.
    fn log_completion(&mut self, rv: i32) {
        self.connect_timing.connect_end = time_ticks_now();
        let cancel_reason = self.cancel_reason;
        self.net_log
            .end_event_with_params(self.net_log_attempt_event_type, || {
                let mut dict = Dict::new();
                dict.insert("net_error".to_owned(), Value::Int(rv));
                if let Some(reason) = cancel_reason {
                    dict.insert(
                        "cancel_reason".to_owned(),
                        Value::String(stream_socket_close_reason_to_string(reason).to_owned()),
                    );
                }
                dict
            });
    }
}

impl Drop for StreamAttempt<'_> {
    /// Logs the attempt as aborted if it was still in progress.
    fn drop(&mut self) {
        if self.callback.is_some() {
            self.log_completion(ERR_ABORTED);
        }
    }
}

/// The behaviour of a connection attempt: the pure virtual methods of the C++
/// `StreamAttempt`, and the non-virtual methods built on them.
pub trait StreamAttemptImpl {
    /// The state of the attempt.
    fn base(&self) -> &StreamAttempt<'_>;

    /// The state of the attempt, for changes.
    fn base_mut(&mut self) -> &mut StreamAttempt<'_>;

    /// `StartInternal`: starts the attempt. Returns `ERR_IO_PENDING` if the
    /// attempt completes later, through [`StreamAttemptImpl::notify_of_completion`].
    fn start_internal(&mut self) -> i32;

    /// `GetNetLogStartParams`: the parameters of the start event.
    fn get_net_log_start_params(&self) -> Dict;

    /// `GetLoadState`: the load state of the attempt.
    fn get_load_state(&self) -> LoadState;

    /// `GetInfoAsValue`: the state of the attempt, for `net-internals`.
    fn get_info_as_value(&self) -> Dict;

    /// `GetCertRequestInfo`: if the attempt failed with
    /// `ERR_SSL_CLIENT_AUTH_CERT_NEEDED`, the request. Otherwise `None`.
    fn get_cert_request_info(&self) -> Option<Rc<SSLCertRequestInfo>> {
        None
    }

    /// `Start`. Returns `ERR_IO_PENDING` when the attempt completes later, and
    /// then `callback` is called with the result. Otherwise the attempt completed
    /// synchronously, and `callback` is never called.
    fn start(&mut self, callback: CompletionOnceCallback) -> i32 {
        let net_log = *self.base().net_log();
        let event_type = self.base().net_log_attempt_event_type;
        net_log.begin_event_with_params(event_type, || self.get_net_log_start_params());
        let rv = self.start_internal();
        if rv != ERR_IO_PENDING {
            self.base_mut().log_completion(rv);
        } else {
            self.base_mut().callback = Some(callback);
        }
        rv
    }

    /// `NotifyOfCompletion`: called by the subclass when the attempt completes.
    /// Calls the callback of [`StreamAttemptImpl::start`] with `rv`. The
    /// attempt may be dropped by the callback.
    fn notify_of_completion(&mut self, rv: i32) {
        assert!(
            self.base().callback.is_some(),
            "the attempt completed without a callback"
        );
        self.base_mut().log_completion(rv);
        let callback = self.base_mut().callback.take();
        if let Some(callback) = callback {
            callback(rv);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NetworkQualityEstimator, StreamAttempt, StreamAttemptParams, TraceTrack};
    use chromium_base::value::Value;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::ip_endpoint::IPEndPoint;
    use net_base_s2::net_error_list::ERR_FAILED;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s3::network_handle::NetworkHandle;
    use net_cert_s1::cert_verifier::{
        CertVerifier, Config, Observer as CertVerifierObserver, Request, RequestParams,
        VerifiedCertCallback,
    };
    use net_cert_s2::cert_verify_result::CertVerifyResult;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_http_s2::transport_security_state::TransportSecurityState;
    use net_log_s1::net_log::NetLog;
    use net_log_s1::net_log_event_type::NetLogEventType;
    use net_log_s1::net_log_source::NetLogSource;
    use net_log_s1::net_log_source_type::NetLogSourceType;
    use net_socket_s1::client_socket_factory::ClientSocketFactory;
    use net_socket_s1::datagram_client_socket::DatagramClientSocket;
    use net_socket_s1::datagram_socket::BindType;
    use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
    use net_socket_s1::socket_performance_watcher_factory::{
        Protocol, SocketPerformanceWatcherFactory,
    };
    use net_socket_s1::ssl_client_socket::SSLClientContext;
    use std::sync::Arc;
    use third_party_api::crypto::{Digest, HashKind};

    /// A watcher factory that makes no watchers. The tests here do not connect.
    struct NoWatchers;

    impl SocketPerformanceWatcherFactory<IPAddress> for NoWatchers {
        fn create_socket_performance_watcher(
            &self,
            _protocol: Protocol,
            _ip_address: &IPAddress,
        ) -> Box<dyn SocketPerformanceWatcher> {
            panic!("no test makes a watcher")
        }
    }

    /// A network quality estimator with no methods yet.
    struct FakeEstimator;

    impl NetworkQualityEstimator for FakeEstimator {}

    /// A cert verifier that the SSL client context never calls in these tests.
    /// The context only stores its configuration here.
    struct UnusedCertVerifier;

    impl CertVerifier for UnusedCertVerifier {
        type VerifyResult = CertVerifyResult;

        fn verify(
            &self,
            _params: &RequestParams,
            _verify_result: &mut CertVerifyResult,
            _callback: CompletionOnceCallback,
            _out_req: &mut Option<Box<dyn Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            ERR_FAILED
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn net_ssl_s1::x509_certificate::X509Certificate>,
            callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            callback(None);
        }

        fn set_config(&self, _config: &Config) {}

        fn add_observer(&self, _observer: &Arc<dyn CertVerifierObserver>) {}

        fn remove_observer(&self, _observer: &Arc<dyn CertVerifierObserver>) {}
    }

    /// A digest that the transport security state does not use in these tests.
    struct UnusedDigest;

    impl Digest for UnusedDigest {
        fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    /// A factory that makes no sockets. The tests here do not start an attempt.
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

    #[test]
    fn trace_track_keeps_its_uuid() {
        let track = TraceTrack::new(7);
        assert_eq!(track.uuid(), 7);
        assert_eq!(track, TraceTrack::new(7));
        assert_ne!(track, TraceTrack::new(8));
    }

    #[test]
    fn attempt_from_new_has_no_track() {
        let factory = NoSockets;
        let params = StreamAttemptParams::new(&factory, None, None, None, None);
        let attempt = StreamAttempt::new(
            &params,
            IPEndPoint::default(),
            0,
            NetLogSourceType::Socket,
            NetLogEventType::TcpConnectAttempt,
            None,
        );
        assert_eq!(attempt.track(), None);
    }

    #[test]
    fn attempt_with_track_keeps_the_track() {
        let factory = NoSockets;
        let params = StreamAttemptParams::new(&factory, None, None, None, None);
        let attempt = StreamAttempt::new_with_track(
            &params,
            IPEndPoint::default(),
            0,
            TraceTrack::new(42),
            NetLogSourceType::Socket,
            NetLogEventType::TcpConnectAttempt,
            None,
        );
        assert_eq!(attempt.track(), Some(TraceTrack::new(42)));
        assert_eq!(attempt.target_network(), 0);
        assert!(attempt.stream_socket().is_none());
    }
    #[test]
    fn params_keep_every_field() {
        let factory = NoSockets;
        // The context is generic over the verifier. It is used as a trait object,
        // the type that the params hold.
        let verifier: &dyn CertVerifier<VerifyResult = CertVerifyResult> = &UnusedCertVerifier;
        let transport_security_state = TransportSecurityState::new(Arc::new(UnusedDigest));
        let context = SSLClientContext::new(
            None,
            verifier,
            &transport_security_state,
            None,
            None,
            |_| Value::List(Vec::new()),
        );
        let watchers = NoWatchers;
        let estimator = FakeEstimator;
        let net_log = NetLog::new();

        let params = StreamAttemptParams::new(
            &factory,
            Some(&context),
            Some(&watchers),
            Some(&estimator),
            Some(&net_log),
        );
        assert!(std::ptr::addr_eq(params.client_socket_factory, &factory));
        let stored_context = params.ssl_client_context.expect("the context is stored");
        assert!(std::ptr::addr_eq(stored_context, &context));
        let stored_watchers = params
            .socket_performance_watcher_factory
            .expect("the watcher factory is stored");
        assert!(std::ptr::addr_eq(stored_watchers, &watchers));
        let stored_estimator = params
            .network_quality_estimator
            .expect("the estimator is stored");
        assert!(std::ptr::addr_eq(stored_estimator, &estimator));
        assert!(std::ptr::eq(
            params.net_log.expect("the NetLog is stored"),
            &net_log
        ));
    }

    #[test]
    fn params_without_optional_fields_store_none() {
        let factory = NoSockets;
        let params = StreamAttemptParams::new(&factory, None, None, None, None);
        assert!(std::ptr::addr_eq(params.client_socket_factory, &factory));
        assert!(params.ssl_client_context.is_none());
        assert!(params.socket_performance_watcher_factory.is_none());
        assert!(params.network_quality_estimator.is_none());
        assert!(params.net_log.is_none());
    }
}
