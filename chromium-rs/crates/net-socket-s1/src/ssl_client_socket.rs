// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/ssl_client_socket.h` and
//! `net/socket/ssl_client_socket.cc`.
//!
//! The `SSLClientSocketImpl` that `SSLClientContext::CreateSSLClientSocket`
//! builds is not in any slice, so the caller passes it in as a closure. The
//! C++ `CertDatabase` singleton is not used: the context does not register
//! itself with the cert database or the config service, the owner calls the
//! `on_*` methods instead. See the crate documentation.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::load_timing_info::ConnectTiming;
use net_base_s2::net_errors::OK;
use net_base_s4::ech_mode::EchMode;
use net_cert_s1::cert_verifier::CertVerifier;
use net_cert_s1::sct_auditing_delegate::SCTAuditingDelegate;
use net_cert_s1::ssl_config_service::{SSLConfigService, SSLContextConfig};
use net_cert_s1::ssl_key_logger::{self, SSLKeyLogger};
use net_http_s2::transport_security_state::TransportSecurityState;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_ssl_s1::next_proto::{next_proto_to_string, NextProtoVector};
use net_ssl_s1::ssl_config::SSLConfig;
use net_ssl_s1::x509_certificate::X509Certificate;

use crate::ssl_client_auth_cache::{CachedClientAuth, SSLClientAuthCache, SSLPrivateKeyRef};
use crate::ssl_socket::SSLSocket;
use crate::stream_socket::StreamSocket;

/// A client socket that uses SSL as the transport layer.
///
/// The SSL handshake occurs within `connect` after a TCP connection is
/// established. If an SSL error occurs during the handshake, `connect` fails.
pub trait SSLClientSocket: SSLSocket {
    /// Called in response to `ERR_ECH_NOT_NEGOTIATED` in `connect`, to decide
    /// how to retry. If this returns a non-empty vector, it is the serialized
    /// updated ECHConfigList from the server, and the connection can be retried
    /// with it. If it returns an empty vector, the server has disabled ECH, and
    /// the connection can be retried with ECH disabled.
    fn get_ech_retry_configs(&mut self) -> Vec<u8>;

    /// Called in response to a connection error in `connect`, when the client
    /// advertised the TLS Trust Anchor IDs extension. If this returns a
    /// non-empty set, it is the Trust Anchor IDs (binary) that the server gave
    /// in the handshake. The connection can be retried with them.
    fn get_server_trust_anchor_ids(&mut self) -> Vec<Vec<u8>>;
}

/// `SSLClientSocket::SetSSLKeyLogger`: logs SSL key material to `logger`. Must
/// be called before any SSLClientSocket is created. `None` turns logging off.
pub fn set_ssl_key_logger(logger: Option<Box<dyn SSLKeyLogger>>) {
    ssl_key_logger::set_ssl_key_logger(logger);
}

/// The decoding of `SSLInfo::connection_status`, which the C++ does with the
/// functions of `net/ssl/ssl_connection_status_flags.h`. Those are in
/// `net-http-s4`, which depends on this crate, so the caller supplies them.
pub trait SSLConnectionStatusFlags {
    /// `SSLConnectionStatusToVersion`, as the `SSLVersion` value.
    fn ssl_version(&self, connection_status: i32) -> i32;
    /// `SSLConnectionStatusToCipherSuite`.
    fn cipher_suite(&self, connection_status: i32) -> u16;
}

/// The values of `Net.SSL.ECHResult`. They are persisted to logs, so they are
/// not to be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ECHResult {
    SuccessInitial = 0,
    ErrorInitial = 1,
    SuccessRetry = 2,
    ErrorRetry = 3,
    SuccessRollback = 4,
    ErrorRollback = 5,
}

/// `SSLClientSocket::RecordSSLConnectResult`: records the histograms of the
/// result of an SSL handshake.
///
/// `ech_retry_configs` is `None` for the C++ `std::nullopt`, and `Some` of an
/// empty slice for an empty vector. `ssl_socket` is `None` only for a failed
/// connect; a successful one needs it.
///
/// The C++ histogram macros with a range (`UMA_HISTOGRAM_CUSTOM_TIMES`, and
/// `UMA_HISTOGRAM_ENUMERATION` with its maximum) use the bucket layout of that
/// range. `Histograms::record` keeps each sample as it is, so that layout is
/// not applied here.
///
/// # Panics
///
/// Panics when `result` is `OK` and `ssl_socket` is `None` (the C++ `CHECK`).
#[allow(clippy::too_many_arguments)]
pub fn record_ssl_connect_result(
    histograms: &Histograms,
    ssl_socket: Option<&dyn SSLClientSocket>,
    result: i32,
    is_ech_capable: bool,
    ech_enabled: bool,
    ech_retry_configs: Option<&[u8]>,
    connect_timing: &ConnectTiming,
    status_flags: &dyn SSLConnectionStatusFlags,
) {
    if is_ech_capable && ech_enabled {
        let is_ok = result == OK;
        let ech_result = match ech_retry_configs {
            None => {
                if is_ok {
                    ECHResult::SuccessInitial
                } else {
                    ECHResult::ErrorInitial
                }
            }
            Some([]) => {
                if is_ok {
                    ECHResult::SuccessRollback
                } else {
                    ECHResult::ErrorRollback
                }
            }
            Some(_) => {
                if is_ok {
                    ECHResult::SuccessRetry
                } else {
                    ECHResult::ErrorRetry
                }
            }
        };
        histograms.record("Net.SSL.ECHResult", ech_result as i64);
    }

    if result == OK {
        debug_assert!(!connect_timing.ssl_start.is_null());
        let Some(ssl_socket) = ssl_socket else {
            panic!("RecordSSLConnectResult: CHECK(ssl_socket) failed");
        };
        let connect_duration = connect_timing.ssl_end - connect_timing.ssl_start;
        histograms.record("Net.SSL_Connection_Latency_2", connect_duration.in_millis());

        // The C++ DCHECKs the return value, and uses the struct either way.
        let ssl_info = ssl_socket.get_ssl_info();
        debug_assert!(ssl_info.is_some());
        let ssl_info = ssl_info.unwrap_or_default();

        let version = status_flags.ssl_version(ssl_info.connection_status);
        histograms.record("Net.SSLVersion", i64::from(version));

        let cipher_suite = status_flags.cipher_suite(ssl_info.connection_status);
        histograms.record("Net.SSL_CipherSuite", i64::from(cipher_suite));

        if ssl_info.key_exchange_group != 0 {
            histograms.record(
                "Net.SSL_KeyExchange.ECDHE",
                i64::from(ssl_info.key_exchange_group),
            );
        }

        if ssl_info.server_padding_received {
            histograms.record(
                "Net.SSL_Connection_Latency_ServerPadding",
                connect_duration.in_millis(),
            );
        }
    }

    // The C++ calls std::abs on an int, which is undefined for INT_MIN. The
    // sample here is widened first.
    histograms.record("Net.SSL_Connection_Error", i64::from(result).abs());
}

/// Serializes `next_protos` in the wire format for ALPN: protocols are listed
/// in order, each prefixed by a one-byte length.
///
/// A protocol that is longer than 255 bytes, or empty, is left out. The C++
/// logs a warning for each one, which this port does not.
pub fn serialize_next_protos(next_protos: &NextProtoVector) -> Vec<u8> {
    let mut wire_protos = Vec::new();
    for &next_proto in next_protos {
        let proto = next_proto_to_string(next_proto);
        let Ok(length) = u8::try_from(proto.len()) else {
            continue;
        };
        if length == 0 {
            continue;
        }
        wire_protos.push(length);
        wire_protos.extend_from_slice(proto.as_bytes());
    }
    wire_protos
}

/// `SSLClientContext::Observer`: notified when the SSL configuration changes.
pub trait SSLClientContextObserver {
    /// Called when the SSL configuration for all hosts changed. Newly created
    /// sockets pick up the new configuration. A change that applies to one
    /// server is reported with `on_ssl_config_for_servers_changed` instead.
    fn on_ssl_config_changed(&self, change_type: SSLConfigChangeType);

    /// Called when the SSL configuration for `servers` changed. Newly created
    /// sockets to any server in `servers` pick up the new configuration.
    fn on_ssl_config_for_servers_changed(&self, servers: &BTreeSet<HostPortPair>);
}

/// `SSLClientContext::SSLConfigChangeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SSLConfigChangeType {
    /// The SSL config changed.
    SSLConfigChanged,
    /// The cert database (trust store) changed.
    CertDatabaseChanged,
    /// The cert verifier changed.
    CertVerifierChanged,
}

/// The session cache, which is `SSLClientSessionCache` in `net-http-s8`. That
/// crate depends on this one through `net-http-s4`, so the context takes these
/// calls as a trait.
pub trait SSLClientSessionCache {
    /// `SSLClientSessionCache::Flush`: drops every session.
    fn flush(&self);
    /// `SSLClientSessionCache::FlushForServers`.
    fn flush_for_servers(&self, servers: &BTreeSet<HostPortPair>);
}

/// `NetLogX509CertificateList`, in `net/cert/x509_certificate_net_log_param.h`.
/// That is in `net-cert-s2`, which depends on this crate, so the caller gives
/// the function.
pub type NetLogX509CertificateList = fn(&dyn X509Certificate) -> Value;

/// Shared state and configuration across multiple SSL client sockets.
///
/// The C++ constructor registers the context with the config service, the
/// cert verifier and the cert database, and then unregisters in the destructor.
/// This port does not register: the owner calls [`SSLClientContext::on_ssl_context_config_changed`],
/// [`SSLClientContext::on_cert_verifier_changed`], [`SSLClientContext::on_trust_store_changed`]
/// and [`SSLClientContext::on_client_cert_store_changed`] when those change.
///
/// The C++ `CHECK`s that the cert verifier and the transport security state are
/// not null. Here they are references, so the check cannot fail.
pub struct SSLClientContext<'a, CV: CertVerifier + ?Sized> {
    config: SSLContextConfig,
    ssl_config_service: Option<&'a dyn SSLConfigService>,
    cert_verifier: &'a CV,
    transport_security_state: &'a TransportSecurityState,
    ssl_client_session_cache: Option<&'a dyn SSLClientSessionCache>,
    sct_auditing_delegate: Option<&'a dyn SCTAuditingDelegate>,
    net_log_certificate_list: NetLogX509CertificateList,
    ssl_client_auth_cache: SSLClientAuthCache,
    observers: ObserverList<dyn SSLClientContextObserver>,
}

impl<'a, CV: CertVerifier + ?Sized> SSLClientContext<'a, CV> {
    /// Creates a context. `ssl_config_service` may be `None` to always use the
    /// default SSL context config. `ssl_client_session_cache` may be `None` to
    /// disable session caching. `sct_auditing_delegate` may be `None` to disable
    /// SCT auditing. `net_log_certificate_list` writes certificates to the NetLog.
    pub fn new(
        ssl_config_service: Option<&'a dyn SSLConfigService>,
        cert_verifier: &'a CV,
        transport_security_state: &'a TransportSecurityState,
        ssl_client_session_cache: Option<&'a dyn SSLClientSessionCache>,
        sct_auditing_delegate: Option<&'a dyn SCTAuditingDelegate>,
        net_log_certificate_list: NetLogX509CertificateList,
    ) -> Self {
        let config = match ssl_config_service {
            Some(service) => service.get_ssl_context_config(),
            None => SSLContextConfig::default(),
        };
        Self {
            config,
            ssl_config_service,
            cert_verifier,
            transport_security_state,
            ssl_client_session_cache,
            sct_auditing_delegate,
            net_log_certificate_list,
            ssl_client_auth_cache: SSLClientAuthCache::new(),
            observers: ObserverList::default(),
        }
    }

    /// The current SSL context config.
    pub fn config(&self) -> &SSLContextConfig {
        &self.config
    }

    /// The config service, if any.
    pub fn ssl_config_service(&self) -> Option<&'a dyn SSLConfigService> {
        self.ssl_config_service
    }

    /// The cert verifier. Its verify results are not used by the context.
    pub fn cert_verifier(&self) -> &'a CV {
        self.cert_verifier
    }

    /// The transport security state.
    pub fn transport_security_state(&self) -> &'a TransportSecurityState {
        self.transport_security_state
    }

    /// The session cache, if any.
    pub fn ssl_client_session_cache(&self) -> Option<&'a dyn SSLClientSessionCache> {
        self.ssl_client_session_cache
    }

    /// The SCT auditing delegate, if any.
    pub fn sct_auditing_delegate(&self) -> Option<&'a dyn SCTAuditingDelegate> {
        self.sct_auditing_delegate
    }

    /// The ECH mode for `hostname`. Without a config service, it is
    /// `EchMode::Opportunistic`.
    pub fn get_ech_mode(&self, hostname: &str) -> EchMode {
        match self.ssl_config_service {
            Some(service) => service.get_ech_mode(hostname),
            None => EchMode::Opportunistic,
        }
    }

    /// True when ECH is enabled for `hostname`.
    pub fn is_ech_enabled(&self, hostname: &str) -> bool {
        self.get_ech_mode(hostname) != EchMode::Disabled
    }

    /// `SSLClientContext::CreateSSLClientSocket`. `make_socket` builds the
    /// socket, as the C++ `SSLClientSocketImpl` does, from this context.
    pub fn create_ssl_client_socket<'s>(
        &'s self,
        stream_socket: Box<dyn StreamSocket>,
        host_and_port: &HostPortPair,
        ssl_config: &SSLConfig,
        make_socket: impl FnOnce(
            &'s SSLClientContext<'a, CV>,
            Box<dyn StreamSocket>,
            &HostPortPair,
            &SSLConfig,
        ) -> Box<dyn SSLClientSocket + 's>,
    ) -> Box<dyn SSLClientSocket + 's> {
        make_socket(self, stream_socket, host_and_port, ssl_config)
    }

    /// Looks up the client certificate preference for `server`. Returns `None`
    /// when no preference is configured, which means client certificate
    /// requests are reported as `ERR_SSL_CLIENT_AUTH_CERT_NEEDED`. The
    /// certificate and the key in the result may be `None`: that is the
    /// preference to send no certificate.
    pub fn get_client_certificate(&self, server: &HostPortPair) -> Option<CachedClientAuth> {
        self.ssl_client_auth_cache.lookup(server)
    }

    /// Configures all later connections to `server` to authenticate with
    /// `client_cert` and `private_key`. Calls `on_ssl_config_for_servers_changed`
    /// on the observers. `now` is the time the decision is added: the C++ reads
    /// `base::Time::Now()`, and `chromium-base` has no clock.
    pub fn set_client_certificate(
        &mut self,
        server: &HostPortPair,
        client_cert: Option<Arc<dyn X509Certificate>>,
        private_key: Option<SSLPrivateKeyRef>,
        now: Time,
    ) {
        self.ssl_client_auth_cache
            .add(server, client_cert, private_key, now);

        if let Some(cache) = self.ssl_client_session_cache {
            // Session resumption bypasses client certificate negotiation, so
            // flush all associated sessions when preferences change.
            cache.flush_for_servers(&BTreeSet::from([server.clone()]));
        }
        self.notify_ssl_config_for_servers_changed(&BTreeSet::from([server.clone()]));
    }

    /// Clears the preference for `server`. Returns true if one was removed.
    /// Calls `on_ssl_config_for_servers_changed` when one was.
    pub fn clear_client_certificate(&mut self, server: &HostPortPair) -> bool {
        if !self.ssl_client_auth_cache.remove(server) {
            return false;
        }

        if let Some(cache) = self.ssl_client_session_cache {
            cache.flush_for_servers(&BTreeSet::from([server.clone()]));
        }
        self.notify_ssl_config_for_servers_changed(&BTreeSet::from([server.clone()]));
        true
    }

    /// Adds an observer. The list holds it weakly, so a dropped observer is
    /// skipped.
    pub fn add_observer(&self, observer: &Rc<dyn SSLClientContextObserver>) {
        self.observers.add(observer);
    }

    /// Removes an observer added with `add_observer`.
    pub fn remove_observer(&self, observer: &Rc<dyn SSLClientContextObserver>) {
        self.observers.remove(observer);
    }

    /// `OnSSLContextConfigChanged`: the config service changed.
    pub fn on_ssl_context_config_changed(&mut self) {
        if let Some(service) = self.ssl_config_service {
            self.config = service.get_ssl_context_config();
        }
        if let Some(cache) = self.ssl_client_session_cache {
            cache.flush();
        }
        self.notify_ssl_config_changed(SSLConfigChangeType::SSLConfigChanged);
    }

    /// `OnCertVerifierChanged`.
    pub fn on_cert_verifier_changed(&mut self) {
        self.notify_ssl_config_changed(SSLConfigChangeType::CertVerifierChanged);
    }

    /// `OnTrustStoreChanged`: the cert database changed its trust store.
    pub fn on_trust_store_changed(&mut self) {
        self.notify_ssl_config_changed(SSLConfigChangeType::CertDatabaseChanged);
    }

    /// `OnClientCertStoreChanged`: the client cert store changed, so every
    /// cached client certificate preference is cleared.
    pub fn on_client_cert_store_changed(&mut self) {
        let servers = self.ssl_client_auth_cache.get_cached_servers();
        if servers.is_empty() {
            return;
        }
        self.ssl_client_auth_cache.clear();
        if let Some(cache) = self.ssl_client_session_cache {
            cache.flush_for_servers(&servers);
        }
        self.notify_ssl_config_for_servers_changed(&servers);
    }

    /// Clears the preference for `host` if its cached certificate is not
    /// `certificate`. The NetLog entry says whether it was cleared.
    pub fn clear_client_certificate_if_needed(
        &mut self,
        host: &HostPortPair,
        certificate: Option<&Arc<dyn X509Certificate>>,
    ) {
        let cached = self.ssl_client_auth_cache.lookup(host);
        let needs_clear = match &cached {
            None => false,
            Some(cached) => !are_certificates_equal(
                cached.certificate.as_deref(),
                certificate.map(|c| c.as_ref()),
                true,
            ),
        };
        if !needs_clear {
            // No cached client certificate preference for this host, or it matches.
            self.log_clear_cached_client_cert(host, certificate, false);
            return;
        }

        self.log_clear_cached_client_cert(host, certificate, true);

        self.ssl_client_auth_cache.remove(host);

        if let Some(cache) = self.ssl_client_session_cache {
            cache.flush_for_servers(&BTreeSet::from([host.clone()]));
        }

        self.notify_ssl_config_for_servers_changed(&BTreeSet::from([host.clone()]));
    }

    /// Clears the preferences whose cached certificate matches `certificate`
    /// (without the chain).
    pub fn clear_matching_client_certificate(&mut self, certificate: &Arc<dyn X509Certificate>) {
        let mut cleared_servers = BTreeSet::new();
        for server in self.ssl_client_auth_cache.get_cached_servers() {
            if let Some(cached) = self.ssl_client_auth_cache.lookup(&server) {
                if are_certificates_equal(
                    cached.certificate.as_deref(),
                    Some(certificate.as_ref()),
                    false,
                ) {
                    cleared_servers.insert(server);
                }
            }
        }

        self.log_clear_matching_cached_client_cert(&cleared_servers, certificate);

        if cleared_servers.is_empty() {
            return;
        }

        for server_to_clear in &cleared_servers {
            self.ssl_client_auth_cache.remove(server_to_clear);
        }

        if let Some(cache) = self.ssl_client_session_cache {
            cache.flush_for_servers(&cleared_servers);
        }

        self.notify_ssl_config_for_servers_changed(&cleared_servers);
    }

    /// Clears the preferences set between `begin_time` (inclusive) and
    /// `end_time` (exclusive) for the servers that `server_filter` accepts.
    pub fn clear_client_certificates(
        &mut self,
        begin_time: Time,
        end_time: Time,
        server_filter: &dyn Fn(&HostPortPair) -> bool,
    ) {
        let cleared_servers: BTreeSet<HostPortPair> = self
            .ssl_client_auth_cache
            .get_cached_servers_added_between(begin_time, end_time)
            .into_iter()
            .filter(|server| server_filter(server))
            .collect();

        if cleared_servers.is_empty() {
            return;
        }

        for server_to_clear in &cleared_servers {
            self.ssl_client_auth_cache.remove(server_to_clear);
        }

        if let Some(cache) = self.ssl_client_session_cache {
            // Session resumption bypasses client certificate negotiation, so
            // flush all associated sessions when preferences change.
            cache.flush_for_servers(&cleared_servers);
        }

        self.notify_ssl_config_for_servers_changed(&cleared_servers);
    }

    /// The servers that have a client certificate preference, for the tests.
    pub fn get_client_certificate_cached_servers_for_testing(&self) -> BTreeSet<HostPortPair> {
        self.ssl_client_auth_cache.get_cached_servers()
    }

    fn notify_ssl_config_changed(&self, change_type: SSLConfigChangeType) {
        self.observers.notify(|observer| {
            observer.on_ssl_config_changed(change_type);
        });
    }

    fn notify_ssl_config_for_servers_changed(&self, servers: &BTreeSet<HostPortPair>) {
        self.observers.notify(|observer| {
            observer.on_ssl_config_for_servers_changed(servers);
        });
    }

    fn log_clear_cached_client_cert(
        &self,
        host: &HostPortPair,
        certificate: Option<&Arc<dyn X509Certificate>>,
        is_cleared: bool,
    ) {
        let certificates = self.certificate_list(certificate.map(|c| c.as_ref()));
        NetLog::get().add_global_entry_with_params(NetLogEventType::ClearCachedClientCert, || {
            dict([
                ("host", Value::String(host.to_string())),
                ("certificates", certificates),
                ("is_cleared", Value::Bool(is_cleared)),
            ])
        });
    }

    fn log_clear_matching_cached_client_cert(
        &self,
        hosts: &BTreeSet<HostPortPair>,
        certificate: &Arc<dyn X509Certificate>,
    ) {
        let hosts_values: Vec<Value> = hosts
            .iter()
            .map(|host| Value::String(host.to_string()))
            .collect();
        let certificates = self.certificate_list(Some(certificate.as_ref()));
        NetLog::get().add_global_entry_with_params(
            NetLogEventType::ClearMatchingCachedClientCert,
            || {
                dict([
                    ("hosts", Value::List(hosts_values)),
                    ("certificates", certificates),
                ])
            },
        );
    }

    /// `cert ? NetLogX509CertificateList(cert) : base::ListValue()`.
    fn certificate_list(&self, certificate: Option<&dyn X509Certificate>) -> Value {
        match certificate {
            Some(cert) => (self.net_log_certificate_list)(cert),
            None => Value::List(Vec::new()),
        }
    }
}

/// Builds a `Dict` from its entries.
fn dict<const N: usize>(entries: [(&str, Value); N]) -> Dict {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

/// `AreCertificatesEqual`: two absent certificates are equal, and two present
/// ones are equal when they match, with the chain or without it.
fn are_certificates_equal(
    first: Option<&dyn X509Certificate>,
    second: Option<&dyn X509Certificate>,
    include_chain: bool,
) -> bool {
    match (first, second) {
        (None, None) => true,
        (Some(first), Some(second)) => {
            if include_chain {
                first.equals_including_chain(second)
            } else {
                first.equals_excluding_chain(second)
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use net_base_s2::net_error_list::ERR_FAILED;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_cert_s1::cert_verifier::{
        CertVerifier, Config, Observer as CertVerifierObserver, Request, RequestParams,
        VerifiedCertCallback,
    };
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_ssl_s1::next_proto::NextProto;
    use std::cell::RefCell;
    use third_party_api::crypto::{Digest, HashKind};

    #[test]
    fn serialize_next_protos_matches_cpp_test() {
        // TEST(SSLClientSocket, SerializeNextProtos)
        let next_protos = vec![NextProto::ProtoHTTP11, NextProto::ProtoHTTP2];
        let serialized = serialize_next_protos(&next_protos);
        assert_eq!(serialized.len(), 12);
        assert_eq!(serialized[0], 8); // length("http/1.1")
        assert_eq!(serialized[1], b'h');
        assert_eq!(serialized[2], b't');
        assert_eq!(serialized[3], b't');
        assert_eq!(serialized[4], b'p');
        assert_eq!(serialized[5], b'/');
        assert_eq!(serialized[6], b'1');
        assert_eq!(serialized[7], b'.');
        assert_eq!(serialized[8], b'1');
        assert_eq!(serialized[9], 2); // length("h2")
        assert_eq!(serialized[10], b'h');
        assert_eq!(serialized[11], b'2');
    }

    #[test]
    fn unknown_protocol_is_serialized_by_its_name() {
        // `next_proto_to_string` gives "unknown" for ProtoUnknown, which is not
        // empty, so it is kept, as in the C++.
        let protos = vec![NextProto::ProtoUnknown];
        assert_eq!(serialize_next_protos(&protos), b"\x07unknown".to_vec());
    }

    #[test]
    fn empty_list_gives_nothing() {
        assert!(serialize_next_protos(&Vec::new()).is_empty());
    }

    #[test]
    fn absent_certificates_are_equal() {
        assert!(are_certificates_equal(None, None, true));
        assert!(are_certificates_equal(None, None, false));
    }

    /// A cert verifier that the context never calls in these tests. The
    /// context only stores client certificate preferences.
    struct UnusedCertVerifier;

    impl CertVerifier for UnusedCertVerifier {
        type VerifyResult = ();

        fn verify(
            &self,
            _params: &RequestParams,
            _verify_result: &mut (),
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
            _tls_cert: &Arc<dyn X509Certificate>,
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

    #[derive(Debug, PartialEq)]
    enum ObserverCall {
        ConfigChanged(SSLConfigChangeType),
        ServersChanged(BTreeSet<HostPortPair>),
    }

    /// Records each notification, in the order it arrives.
    #[derive(Default)]
    struct RecordingContextObserver {
        calls: RefCell<Vec<ObserverCall>>,
    }

    impl SSLClientContextObserver for RecordingContextObserver {
        fn on_ssl_config_changed(&self, change_type: SSLConfigChangeType) {
            self.calls
                .borrow_mut()
                .push(ObserverCall::ConfigChanged(change_type));
        }

        fn on_ssl_config_for_servers_changed(&self, servers: &BTreeSet<HostPortPair>) {
            self.calls
                .borrow_mut()
                .push(ObserverCall::ServersChanged(servers.clone()));
        }
    }

    #[test]
    fn clear_client_certificates_in_time_range() {
        // TEST_F(SSLClientSocketMockTimeTest, ClearClientCertificatesInTimeRange)
        let verifier = UnusedCertVerifier;
        let transport_security_state = TransportSecurityState::new(Arc::new(UnusedDigest));
        let mut context = SSLClientContext::new(
            None,
            &verifier,
            &transport_security_state,
            None,
            None,
            |_| Value::List(Vec::new()),
        );

        let start = Time::UNIX_EPOCH;
        let old_server = HostPortPair::new("old.test", 443);
        let new_server = HostPortPair::new("new.test", 443);
        context.set_client_certificate(&old_server, None, None, start);
        context.set_client_certificate(&new_server, None, None, start + TimeDelta::from_hours(2));

        let observer = Rc::new(RecordingContextObserver::default());
        let observer_dyn: Rc<dyn SSLClientContextObserver> = observer.clone();
        context.add_observer(&observer_dyn);

        // Only the decisions made within the time range are cleared.
        context.clear_client_certificates(
            start + TimeDelta::from_hours(1),
            Time::MAX,
            &|_: &HostPortPair| true,
        );
        assert_eq!(
            context.get_client_certificate_cached_servers_for_testing(),
            BTreeSet::from([old_server])
        );
        assert_eq!(
            *observer.calls.borrow(),
            vec![ObserverCall::ServersChanged(BTreeSet::from([new_server]))]
        );

        context.remove_observer(&observer_dyn);
    }
}
