// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_context.h` and `.cc`.
//!
//! The C++ class owns about forty services. Each one that has a type in a
//! crate that this crate can depend on is held here as a `Box` of its trait
//! or struct. The C++ raw pointers that the context does not own become
//! `Option<Rc<_>>`, or `Option<Box<_>>` where the owner is the context.
//!
//! The services that are not held yet are listed in `lib.rs`.

use std::rc::Rc;

use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::http_user_agent_settings::HttpUserAgentSettings;
use net_cert_s1::quic_context::QuicContext;
use net_cert_s1::sct_auditing_delegate::SCTAuditingDelegate;
use net_cert_s1::ssl_config_service::SSLConfigService;
use net_device_bound_sessions_s1::session_service::SessionService;
use net_dns_s1::host_resolver::HostResolver;
use net_http_s2::transport_security_state::TransportSecurityState;
use net_http_s3::http_server_properties::HttpServerProperties;
use net_http_s4::cache_encryption_delegate::CacheEncryptionDelegate;
use net_log_s1::net_log::NetLog;
use net_socket_s1::client_socket_factory::ClientSocketFactory;

/// `net::URLRequestContext`. It is built by a builder in another crate, and
/// the services are set with the `set_*` methods, as the C++ builder does.
///
/// The C++ destructor shuts the services down. This is done in `Drop`.
#[derive(Default)]
pub struct URLRequestContext {
    /// `net_log_`: not owned by the context.
    net_log: Option<Rc<NetLog>>,
    host_resolver: Option<Box<dyn HostResolver>>,
    ssl_config_service: Option<Box<dyn SSLConfigService>>,
    http_server_properties: Option<Box<HttpServerProperties>>,
    http_user_agent_settings: Option<Box<dyn HttpUserAgentSettings>>,
    transport_security_state: Option<Box<TransportSecurityState>>,
    sct_auditing_delegate: Option<Box<dyn SCTAuditingDelegate>>,
    quic_context: Option<Box<QuicContext>>,
    client_socket_factory: Option<Box<dyn ClientSocketFactory>>,
    cache_encryption_delegate: Option<Box<dyn CacheEncryptionDelegate>>,
    device_bound_session_service: Option<Box<dyn SessionService>>,
    enable_brotli: bool,
    enable_zstd: bool,
    check_cleartext_permitted: bool,
    require_network_anonymization_key: bool,
    bound_network: NetworkHandle,
}

impl URLRequestContext {
    /// `URLRequestContext(PassKey<URLRequestContextBuilder>)`. The pass key is
    /// not needed here: the builder is the only caller that can reach this.
    /// `bound_network` starts as `kInvalidNetworkHandle`.
    pub fn new() -> Self {
        let mut context = Self::default();
        context.bound_network = INVALID_NETWORK_HANDLE;
        context
    }

    /// `net_log()`.
    pub fn net_log(&self) -> Option<&Rc<NetLog>> {
        self.net_log.as_ref()
    }

    /// `host_resolver()`.
    pub fn host_resolver(&self) -> Option<&dyn HostResolver> {
        self.host_resolver.as_deref()
    }

    /// `ssl_config_service()`.
    pub fn ssl_config_service(&self) -> Option<&dyn SSLConfigService> {
        self.ssl_config_service.as_deref()
    }

    /// `http_server_properties()`.
    pub fn http_server_properties(&self) -> Option<&HttpServerProperties> {
        self.http_server_properties.as_deref()
    }

    /// `transport_security_state()`.
    pub fn transport_security_state(&self) -> Option<&TransportSecurityState> {
        self.transport_security_state.as_deref()
    }

    /// `sct_auditing_delegate()`.
    pub fn sct_auditing_delegate(&self) -> Option<&dyn SCTAuditingDelegate> {
        self.sct_auditing_delegate.as_deref()
    }

    /// `quic_context()`.
    pub fn quic_context(&self) -> Option<&QuicContext> {
        self.quic_context.as_deref()
    }

    /// `http_user_agent_settings()`.
    pub fn http_user_agent_settings(&self) -> Option<&dyn HttpUserAgentSettings> {
        self.http_user_agent_settings.as_deref()
    }

    /// `device_bound_session_service()`.
    pub fn device_bound_session_service(&self) -> Option<&dyn SessionService> {
        self.device_bound_session_service.as_deref()
    }

    /// `enable_brotli()`.
    pub fn enable_brotli(&self) -> bool {
        self.enable_brotli
    }

    /// `enable_zstd()`.
    pub fn enable_zstd(&self) -> bool {
        self.enable_zstd
    }

    /// `check_cleartext_permitted()`.
    pub fn check_cleartext_permitted(&self) -> bool {
        self.check_cleartext_permitted
    }

    /// `require_network_anonymization_key()`.
    pub fn require_network_anonymization_key(&self) -> bool {
        self.require_network_anonymization_key
    }

    /// `bound_network()`.
    pub fn bound_network(&self) -> NetworkHandle {
        self.bound_network
    }

    /// `set_net_log()`. The context does not own the log.
    pub fn set_net_log(&mut self, net_log: Option<Rc<NetLog>>) {
        self.net_log = net_log;
    }

    /// `set_host_resolver()`.
    pub fn set_host_resolver(&mut self, host_resolver: Box<dyn HostResolver>) {
        self.host_resolver = Some(host_resolver);
    }

    /// `set_ssl_config_service()`.
    pub fn set_ssl_config_service(&mut self, service: Box<dyn SSLConfigService>) {
        self.ssl_config_service = Some(service);
    }

    /// `set_http_server_properties()`.
    pub fn set_http_server_properties(
        &mut self,
        http_server_properties: Box<HttpServerProperties>,
    ) {
        self.http_server_properties = Some(http_server_properties);
    }

    /// `set_transport_security_state()`.
    pub fn set_transport_security_state(&mut self, state: Box<TransportSecurityState>) {
        self.transport_security_state = Some(state);
    }

    /// `set_sct_auditing_delegate()`.
    pub fn set_sct_auditing_delegate(&mut self, delegate: Box<dyn SCTAuditingDelegate>) {
        self.sct_auditing_delegate = Some(delegate);
    }

    /// `set_quic_context()`.
    pub fn set_quic_context(&mut self, quic_context: Box<QuicContext>) {
        self.quic_context = Some(quic_context);
    }

    /// `set_http_user_agent_settings()`.
    pub fn set_http_user_agent_settings(
        &mut self,
        http_user_agent_settings: Box<dyn HttpUserAgentSettings>,
    ) {
        self.http_user_agent_settings = Some(http_user_agent_settings);
    }

    /// `set_client_socket_factory()`.
    pub fn set_client_socket_factory(
        &mut self,
        client_socket_factory: Box<dyn ClientSocketFactory>,
    ) {
        self.client_socket_factory = Some(client_socket_factory);
    }

    /// `set_cache_encryption_delegate()`.
    pub fn set_cache_encryption_delegate(
        &mut self,
        cache_encryption_delegate: Box<dyn CacheEncryptionDelegate>,
    ) {
        self.cache_encryption_delegate = Some(cache_encryption_delegate);
    }

    /// `set_device_bound_session_service()`.
    pub fn set_device_bound_session_service(&mut self, service: Box<dyn SessionService>) {
        self.device_bound_session_service = Some(service);
    }

    /// `set_enable_brotli()`.
    pub fn set_enable_brotli(&mut self, enable_brotli: bool) {
        self.enable_brotli = enable_brotli;
    }

    /// `set_enable_zstd()`.
    pub fn set_enable_zstd(&mut self, enable_zstd: bool) {
        self.enable_zstd = enable_zstd;
    }

    /// `set_check_cleartext_permitted()`.
    pub fn set_check_cleartext_permitted(&mut self, check_cleartext_permitted: bool) {
        self.check_cleartext_permitted = check_cleartext_permitted;
    }

    /// `set_require_network_anonymization_key()`.
    pub fn set_require_network_anonymization_key(
        &mut self,
        require_network_anonymization_key: bool,
    ) {
        self.require_network_anonymization_key = require_network_anonymization_key;
    }

    /// `set_bound_network()`.
    pub fn set_bound_network(&mut self, network: NetworkHandle) {
        self.bound_network = network;
    }
}

impl Drop for URLRequestContext {
    /// The C++ destructor, in part. It shuts down the host resolver, and the
    /// device bound session service is dropped. The proxy resolution service,
    /// the reporting service, the network error logging service, the proxy
    /// delegate and the request check are not held or not called yet (see
    /// `lib.rs`).
    fn drop(&mut self) {
        if let Some(host_resolver) = self.host_resolver.as_deref_mut() {
            host_resolver.on_shutdown();
        }
        self.device_bound_session_service = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new context has no services, the flags are off, and the bound
    /// network is `kInvalidNetworkHandle`, as the C++ constructor sets it.
    #[test]
    fn new_context_has_defaults() {
        let context = URLRequestContext::new();
        assert!(context.net_log().is_none());
        assert!(context.host_resolver().is_none());
        assert!(context.ssl_config_service().is_none());
        assert!(context.http_server_properties().is_none());
        assert!(context.transport_security_state().is_none());
        assert!(context.sct_auditing_delegate().is_none());
        assert!(context.quic_context().is_none());
        assert!(context.http_user_agent_settings().is_none());
        assert!(context.device_bound_session_service().is_none());
        assert!(!context.enable_brotli());
        assert!(!context.enable_zstd());
        assert!(!context.check_cleartext_permitted());
        assert!(!context.require_network_anonymization_key());
        assert_eq!(context.bound_network(), INVALID_NETWORK_HANDLE);
    }

    /// Each flag setter stores its value, and the getter returns it.
    #[test]
    fn flag_setters_store_values() {
        let mut context = URLRequestContext::new();
        context.set_enable_brotli(true);
        context.set_enable_zstd(true);
        context.set_check_cleartext_permitted(true);
        context.set_require_network_anonymization_key(true);
        assert!(context.enable_brotli());
        assert!(context.enable_zstd());
        assert!(context.check_cleartext_permitted());
        assert!(context.require_network_anonymization_key());

        context.set_enable_brotli(false);
        assert!(!context.enable_brotli());
        assert!(context.enable_zstd());
    }

    /// `set_bound_network` stores the handle, and an invalid handle can be set
    /// again.
    #[test]
    fn bound_network_setter_stores_handle() {
        let mut context = URLRequestContext::new();
        context.set_bound_network(7);
        assert_eq!(context.bound_network(), 7);
        context.set_bound_network(INVALID_NETWORK_HANDLE);
        assert_eq!(context.bound_network(), INVALID_NETWORK_HANDLE);
    }

    /// `set_net_log` stores the log that the caller owns, and clears it when
    /// it is set to null.
    #[test]
    fn net_log_setter_stores_log() {
        let mut context = URLRequestContext::new();
        let log = Rc::new(NetLog::new());
        context.set_net_log(Some(Rc::clone(&log)));
        match context.net_log() {
            Some(stored) => assert!(Rc::ptr_eq(stored, &log)),
            None => panic!("net log was not stored"),
        }
        context.set_net_log(None);
        assert!(context.net_log().is_none());
    }

    /// A context without services shuts down nothing, and drops cleanly.
    #[test]
    fn empty_context_drops_without_services() {
        let context = URLRequestContext::new();
        drop(context);
    }
}
