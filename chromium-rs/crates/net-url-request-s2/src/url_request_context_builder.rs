// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the configuration part of `net/url_request/url_request_context_builder.h`
//! and `net/url_request/url_request_context_builder.cc`.
//!
//! The builder stores the settings and the components that the caller gives
//! it. `Build()`, `CreateProxyResolutionService()` and
//! `SetHttpNetworkSessionComponents()` build a `URLRequestContext`, which is
//! not ported, so they are not here. See the crate documentation.

use std::path::PathBuf;
use std::rc::Rc;

use net_base_s4::http_user_agent_settings::HttpUserAgentSettings;
use net_cert_s1::quic_context::QuicContext;
use net_cert_s1::sct_auditing_delegate::SCTAuditingDelegate;
use net_cert_s1::ssl_config_service::SSLConfigService;
use net_dns_s1::host_resolver::HostResolver;
use net_http_s3::http_server_properties::HttpServerProperties;
use net_http_s4::cache_encryption_delegate::CacheEncryptionDelegate;
use net_http_s6::http_network_session::HttpNetworkSessionParams;
use net_log_s1::net_log::NetLog;
use net_proxy_resolution_s1::proxy_config_service::ProxyConfigService;
use net_socket_s1::client_socket_factory::ClientSocketFactory;

/// `URLRequestContextBuilder::HttpCacheParams::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HttpCacheType {
    /// `IN_MEMORY`. The default.
    #[default]
    InMemory,
    /// `DISK`.
    Disk,
    /// `DISK_BLOCKFILE`.
    DiskBlockfile,
    /// `DISK_SIMPLE`.
    DiskSimple,
    /// `DISK_EXPERIMENTAL_SQL`, only when the SQL backend is enabled.
    DiskExperimentalSql,
}

/// `URLRequestContextBuilder::HttpCacheParams`.
///
/// The C++ fields `file_operations_factory` and `app_status_listener_getter`
/// are not here. They are not ported (see the crate documentation).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpCacheParams {
    pub cache_type: HttpCacheType,
    pub max_size: i32,
    pub reset_cache: bool,
    pub path: PathBuf,
    pub no_vary_search_path: PathBuf,
    pub logical_invalidation_path: PathBuf,
}

/// `URLRequestContextBuilder`: the settings and components for a
/// `URLRequestContext`.
///
/// The components are owned by the builder until `Build()` moves them into
/// the context. `Build()` is not ported. See the crate documentation.
///
/// The defaults are set by [`URLRequestContextBuilder::new`] and by the
/// `Default` impl, which both give the C++ member defaults: the HTTP cache and
/// the quick PAC check are on, and everything else is off or empty.
pub struct URLRequestContextBuilder {
    enable_brotli: bool,
    enable_zstd: bool,
    enable_shared_dictionary: bool,
    enable_shared_zstd: bool,
    check_cleartext_permitted: bool,
    require_network_anonymization_key: bool,
    proxy_config_service: Option<Box<dyn ProxyConfigService>>,
    pac_quick_check_enabled: bool,
    ssl_config_service: Option<Box<dyn SSLConfigService>>,
    accept_language: String,
    user_agent: String,
    http_user_agent_settings: Option<Box<dyn HttpUserAgentSettings>>,
    net_log: Option<Rc<NetLog>>,
    host_resolver: Option<Box<dyn HostResolver>>,
    host_mapping_rules: String,
    http_cache_enabled: bool,
    http_cache_params: HttpCacheParams,
    http_network_session_params: HttpNetworkSessionParams,
    transport_security_persister_file_path: PathBuf,
    hsts_policy_bypass_list: Vec<String>,
    sct_auditing_delegate: Option<Box<dyn SCTAuditingDelegate>>,
    quic_context: Option<Box<QuicContext>>,
    http_server_properties: Option<Box<HttpServerProperties>>,
    client_socket_factory: Option<Box<dyn ClientSocketFactory>>,
    cache_encryption_delegate: Option<Box<dyn CacheEncryptionDelegate>>,
}

impl Default for URLRequestContextBuilder {
    /// The same as `URLRequestContextBuilder()`.
    fn default() -> Self {
        Self::new()
    }
}

impl URLRequestContextBuilder {
    /// `URLRequestContextBuilder()`. The HTTP cache and the quick PAC check
    /// start enabled, as in the C++ member initializers.
    pub fn new() -> Self {
        Self {
            enable_brotli: false,
            enable_zstd: false,
            enable_shared_dictionary: false,
            enable_shared_zstd: false,
            check_cleartext_permitted: false,
            require_network_anonymization_key: false,
            proxy_config_service: None,
            pac_quick_check_enabled: true,
            ssl_config_service: None,
            accept_language: String::new(),
            user_agent: String::new(),
            http_user_agent_settings: None,
            net_log: None,
            host_resolver: None,
            host_mapping_rules: String::new(),
            http_cache_enabled: true,
            http_cache_params: HttpCacheParams::default(),
            http_network_session_params: HttpNetworkSessionParams::default(),
            transport_security_persister_file_path: PathBuf::new(),
            hsts_policy_bypass_list: Vec::new(),
            sct_auditing_delegate: None,
            quic_context: None,
            http_server_properties: None,
            client_socket_factory: None,
            cache_encryption_delegate: None,
        }
    }

    /// `set_enable_brotli()`.
    pub fn set_enable_brotli(&mut self, enable_brotli: bool) {
        self.enable_brotli = enable_brotli;
    }

    /// `set_enable_zstd()`.
    pub fn set_enable_zstd(&mut self, enable_zstd: bool) {
        self.enable_zstd = enable_zstd;
    }

    /// `set_enable_shared_dictionary()`.
    pub fn set_enable_shared_dictionary(&mut self, enable_shared_dictionary: bool) {
        self.enable_shared_dictionary = enable_shared_dictionary;
    }

    /// `set_enable_shared_zstd()`.
    pub fn set_enable_shared_zstd(&mut self, enable_shared_zstd: bool) {
        self.enable_shared_zstd = enable_shared_zstd;
    }

    /// `set_check_cleartext_permitted()`.
    pub fn set_check_cleartext_permitted(&mut self, value: bool) {
        self.check_cleartext_permitted = value;
    }

    /// `set_require_network_anonymization_key()`.
    pub fn set_require_network_anonymization_key(&mut self, value: bool) {
        self.require_network_anonymization_key = value;
    }

    /// `set_proxy_config_service()`.
    pub fn set_proxy_config_service(&mut self, proxy_config_service: Box<dyn ProxyConfigService>) {
        self.proxy_config_service = Some(proxy_config_service);
    }

    /// `set_pac_quick_check_enabled()`.
    pub fn set_pac_quick_check_enabled(&mut self, pac_quick_check_enabled: bool) {
        self.pac_quick_check_enabled = pac_quick_check_enabled;
    }

    /// `set_ssl_config_service()`.
    pub fn set_ssl_config_service(&mut self, ssl_config_service: Box<dyn SSLConfigService>) {
        self.ssl_config_service = Some(ssl_config_service);
    }

    /// `set_accept_language()`. DCHECKs that no user agent settings object is
    /// set, so that it is a debug assertion here.
    pub fn set_accept_language(&mut self, accept_language: &str) {
        debug_assert!(self.http_user_agent_settings.is_none());
        self.accept_language = accept_language.to_string();
    }

    /// `set_user_agent()`. DCHECKs that no user agent settings object is set.
    pub fn set_user_agent(&mut self, user_agent: &str) {
        debug_assert!(self.http_user_agent_settings.is_none());
        self.user_agent = user_agent.to_string();
    }

    /// `set_http_user_agent_settings()`.
    pub fn set_http_user_agent_settings(
        &mut self,
        http_user_agent_settings: Box<dyn HttpUserAgentSettings>,
    ) {
        self.http_user_agent_settings = Some(http_user_agent_settings);
    }

    /// `set_net_log()`. The C++ holds a raw pointer that the caller owns. Here
    /// the builder holds a shared handle.
    pub fn set_net_log(&mut self, net_log: Rc<NetLog>) {
        self.net_log = Some(net_log);
    }

    /// `set_host_resolver()`. DCHECKs that the other host resolver settings
    /// are not set.
    pub fn set_host_resolver(&mut self, host_resolver: Box<dyn HostResolver>) {
        debug_assert!(self.host_mapping_rules.is_empty());
        self.host_resolver = Some(host_resolver);
    }

    /// `set_host_mapping_rules()`. DCHECKs that no host resolver is set.
    pub fn set_host_mapping_rules(&mut self, host_mapping_rules: String) {
        debug_assert!(self.host_resolver.is_none());
        self.host_mapping_rules = host_mapping_rules;
    }

    /// `EnableHttpCache()`.
    pub fn enable_http_cache(&mut self, params: HttpCacheParams) {
        self.http_cache_enabled = true;
        self.http_cache_params = params;
    }

    /// `DisableHttpCache()`.
    pub fn disable_http_cache(&mut self) {
        self.http_cache_enabled = false;
        self.http_cache_params = HttpCacheParams::default();
    }

    /// `set_http_network_session_params()`.
    pub fn set_http_network_session_params(
        &mut self,
        http_network_session_params: HttpNetworkSessionParams,
    ) {
        self.http_network_session_params = http_network_session_params;
    }

    /// `set_transport_security_persister_file_path()`.
    pub fn set_transport_security_persister_file_path(&mut self, path: PathBuf) {
        self.transport_security_persister_file_path = path;
    }

    /// `set_hsts_policy_bypass_list()`.
    pub fn set_hsts_policy_bypass_list(&mut self, hsts_policy_bypass_list: Vec<String>) {
        self.hsts_policy_bypass_list = hsts_policy_bypass_list;
    }

    /// `SetSpdyAndQuicEnabled()`: sets HTTP/2 and QUIC in the session params.
    pub fn set_spdy_and_quic_enabled(&mut self, spdy_enabled: bool, quic_enabled: bool) {
        self.http_network_session_params.enable_http2 = spdy_enabled;
        self.http_network_session_params.enable_quic = quic_enabled;
    }

    /// `set_sct_auditing_delegate()`.
    pub fn set_sct_auditing_delegate(
        &mut self,
        sct_auditing_delegate: Box<dyn SCTAuditingDelegate>,
    ) {
        self.sct_auditing_delegate = Some(sct_auditing_delegate);
    }

    /// `set_quic_context()`.
    pub fn set_quic_context(&mut self, quic_context: Box<QuicContext>) {
        self.quic_context = Some(quic_context);
    }

    /// `SetHttpServerProperties()`.
    pub fn set_http_server_properties(
        &mut self,
        http_server_properties: Box<HttpServerProperties>,
    ) {
        self.http_server_properties = Some(http_server_properties);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_and_default_have_the_cpp_member_defaults() {
        for builder in [
            URLRequestContextBuilder::new(),
            URLRequestContextBuilder::default(),
        ] {
            // `pac_quick_check_enabled_ = true` and `http_cache_enabled_ = true`.
            assert!(builder.pac_quick_check_enabled);
            assert!(builder.http_cache_enabled);
            // The other flags are false.
            assert!(!builder.enable_brotli);
            assert!(!builder.enable_zstd);
            assert!(!builder.enable_shared_dictionary);
            assert!(!builder.enable_shared_zstd);
            assert!(!builder.check_cleartext_permitted);
            assert!(!builder.require_network_anonymization_key);
            assert_eq!(
                HttpCacheType::InMemory,
                builder.http_cache_params.cache_type
            );
        }
    }

    #[test]
    fn disable_http_cache_resets_the_cache_params() {
        let mut builder = URLRequestContextBuilder::new();
        builder.enable_http_cache(HttpCacheParams {
            cache_type: HttpCacheType::Disk,
            max_size: 1024,
            ..HttpCacheParams::default()
        });
        assert!(builder.http_cache_enabled);
        builder.disable_http_cache();
        assert!(!builder.http_cache_enabled);
        assert_eq!(HttpCacheParams::default(), builder.http_cache_params);
    }
}
