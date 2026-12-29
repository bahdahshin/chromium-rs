// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/configured_proxy_resolution_service.h` and
//! `configured_proxy_resolution_service.cc`, for the parts that have no
//! dependency on the service's state machine. See the crate documentation for
//! what is not here and why.

use std::sync::Arc;

use chromium_base::value::{Dict, List, Value};
use net_base_s2::net_errors::{ERR_NOT_IMPLEMENTED, OK};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::ProxyDeps;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::proxy_delegate::ProxyDelegate;
use net_proxy_resolution_s1::pac_file_data::PacFileData;
use net_proxy_resolution_s1::proxy_config::DnsProbeCondition;
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_list::{ProxyList, ProxyListNetLog};
use net_proxy_resolution_s1::proxy_resolver::{ProxyResolver, ProxyResolverRequest};
use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;
use net_socket_s1::proxy_resolution_service::ProxyResolutionService;
use url_s2::gurl::GURL;

/// `kDefaultNumPacThreads`. Used by the Linux branch of
/// `CreateSystemProxyResolverFactory`, which is not ported yet.
pub const DEFAULT_NUM_PAC_THREADS: usize = 4;

/// `kDelayAfterNetworkChangesMs`: how long the service waits after an IP
/// address change before it runs proxy auto-config again.
pub const DELAY_AFTER_NETWORK_CHANGES_MS: i64 = 2000;

/// `ProxyConfigServiceDirect`: a config getter that always returns direct
/// settings. The implementation is `ProxyConfigServiceDirect` in
/// `net-proxy-resolution-s1`, which does the same thing: the observers are
/// ignored, and `get_latest_proxy_config` returns a direct config as `Valid`.
pub type ProxyConfigServiceDirect =
    net_proxy_resolution_s1::proxy_config_service::ProxyConfigServiceDirect;

/// `ProxyResolverFactory`. The C++ header `proxy_resolver_factory.h` has no
/// crate yet. This trait is what the service calls on the factory it is given.
/// The factory's own `Request` is taken to be a [`ProxyResolverRequest`],
/// since the C++ factory request has the same single call, `GetLoadState`.
pub trait ProxyResolverFactory {
    /// `expects_pac_bytes()`: true if the factory needs the PAC script bytes.
    fn expects_pac_bytes(&self) -> bool;

    /// `CreateProxyResolver`. Returns `OK` and writes `resolver` when the
    /// resolver is ready, or `ERR_IO_PENDING` and writes `request`.
    fn create_proxy_resolver(
        &mut self,
        pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn ProxyResolver>>,
        callback: CompletionOnceCallback,
        request: &mut Option<Box<dyn ProxyResolverRequest>>,
    ) -> i32;
}

/// `ProxyResolverNull`: a proxy resolver that fails every time.
#[derive(Debug, Default)]
pub struct ProxyResolverNull;

impl ProxyResolver for ProxyResolverNull {
    fn get_proxy_for_url(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _results: &mut ProxyInfo,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
        _net_log: &dyn ProxyListNetLog,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }
}

/// `ProxyResolverFromPacString`: a resolver that simulates a PAC script which
/// returns `pac_string` for every URL.
///
/// The C++ `UsePacString` uses the URL parser's default dependencies. Here the
/// caller supplies them as `deps`, through [`ProxyDeps`].
#[derive(Clone, Debug)]
pub struct ProxyResolverFromPacString<D> {
    pac_string: String,
    deps: D,
}

impl<D> ProxyResolverFromPacString<D> {
    /// `ProxyResolverFromPacString(pac_string)`.
    pub fn new(pac_string: &str, deps: D) -> Self {
        ProxyResolverFromPacString {
            pac_string: pac_string.to_owned(),
            deps,
        }
    }
}

impl<D: ProxyDeps> ProxyResolver for ProxyResolverFromPacString<D> {
    fn get_proxy_for_url(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        results: &mut ProxyInfo,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
        _net_log: &dyn ProxyListNetLog,
    ) -> i32 {
        results.use_pac_string(&self.deps, &self.pac_string);
        OK
    }
}

/// `ProxyResolverFromProxyChains`: a resolver that simulates a proxy chain
/// list which returns the same chains for every URL.
#[derive(Clone, Debug, Default)]
pub struct ProxyResolverFromProxyChains {
    proxy_chains: Vec<ProxyChain>,
}

impl ProxyResolverFromProxyChains {
    /// `ProxyResolverFromProxyChains(proxy_chains)`.
    pub fn new(proxy_chains: Vec<ProxyChain>) -> Self {
        ProxyResolverFromProxyChains { proxy_chains }
    }
}

impl ProxyResolver for ProxyResolverFromProxyChains {
    fn get_proxy_for_url(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        results: &mut ProxyInfo,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
        _net_log: &dyn ProxyListNetLog,
    ) -> i32 {
        let mut proxy_list = ProxyList::new();
        for proxy_chain in &self.proxy_chains {
            proxy_list.add_proxy_chain(proxy_chain.clone());
        }
        results.use_proxy_list(&proxy_list);
        OK
    }
}

/// `ProxyResolverFactoryForNullResolver`: always creates a
/// [`ProxyResolverNull`].
#[derive(Debug, Default)]
pub struct ProxyResolverFactoryForNullResolver;

impl ProxyResolverFactory for ProxyResolverFactoryForNullResolver {
    fn expects_pac_bytes(&self) -> bool {
        false
    }

    fn create_proxy_resolver(
        &mut self,
        _pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn ProxyResolver>>,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
    ) -> i32 {
        *resolver = Some(Box::new(ProxyResolverNull));
        OK
    }
}

/// `ProxyResolverFactoryForPacResult`: always creates a
/// [`ProxyResolverFromPacString`].
#[derive(Clone, Debug)]
pub struct ProxyResolverFactoryForPacResult<D> {
    pac_string: String,
    deps: D,
}

impl<D> ProxyResolverFactoryForPacResult<D> {
    /// `ProxyResolverFactoryForPacResult(pac_string)`.
    pub fn new(pac_string: &str, deps: D) -> Self {
        ProxyResolverFactoryForPacResult {
            pac_string: pac_string.to_owned(),
            deps,
        }
    }
}

impl<D: ProxyDeps + Clone + 'static> ProxyResolverFactory for ProxyResolverFactoryForPacResult<D> {
    fn expects_pac_bytes(&self) -> bool {
        false
    }

    fn create_proxy_resolver(
        &mut self,
        _pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn ProxyResolver>>,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
    ) -> i32 {
        *resolver = Some(Box::new(ProxyResolverFromPacString::new(
            &self.pac_string,
            self.deps.clone(),
        )));
        OK
    }
}

/// `ProxyResolverFactoryForProxyChains`: always creates a
/// [`ProxyResolverFromProxyChains`].
#[derive(Clone, Debug, Default)]
pub struct ProxyResolverFactoryForProxyChains {
    proxy_chains: Vec<ProxyChain>,
}

impl ProxyResolverFactoryForProxyChains {
    /// `ProxyResolverFactoryForProxyChains(proxy_chains)`.
    pub fn new(proxy_chains: Vec<ProxyChain>) -> Self {
        ProxyResolverFactoryForProxyChains { proxy_chains }
    }
}

impl ProxyResolverFactory for ProxyResolverFactoryForProxyChains {
    fn expects_pac_bytes(&self) -> bool {
        false
    }

    fn create_proxy_resolver(
        &mut self,
        _pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn ProxyResolver>>,
        _callback: CompletionOnceCallback,
        _request: &mut Option<Box<dyn ProxyResolverRequest>>,
    ) -> i32 {
        *resolver = Some(Box::new(ProxyResolverFromProxyChains::new(
            self.proxy_chains.clone(),
        )));
        OK
    }
}

/// `ConfiguredProxyResolutionService::SystemProxyResolver`: adapts the native
/// system resolution, `service`, to the configured service's resolver jobs.
/// Its `GetProxyForURL` is not ported: see the crate documentation.
pub struct SystemProxyResolver<D: ProxyDelegate + ?Sized> {
    service: Box<dyn ProxyResolutionService<Delegate = D>>,
}

impl<D: ProxyDelegate + ?Sized> SystemProxyResolver<D> {
    /// `SystemProxyResolver(system_proxy_service)`.
    pub fn new(system_proxy_service: Box<dyn ProxyResolutionService<Delegate = D>>) -> Self {
        SystemProxyResolver {
            service: system_proxy_service,
        }
    }

    /// `OnShutdown`: passes the shutdown to the system service.
    pub fn on_shutdown(&mut self) {
        self.service.on_shutdown();
    }
}

/// `NetLogProxyConfigChangedParams`: the parameters of a `PROXY_CONFIG_CHANGED`
/// event. `old_config` is absent for the first notification.
pub fn net_log_proxy_config_changed_params(
    old_config: Option<&ProxyConfigWithAnnotation>,
    new_config: &ProxyConfigWithAnnotation,
) -> Dict {
    let mut dict = Dict::new();
    if let Some(old_config) = old_config {
        dict.insert("old_config".to_owned(), old_config.value().to_value());
    }
    dict.insert("new_config".to_owned(), new_config.value().to_value());
    dict
}

/// `NetLogBadProxyListParams`: the parameters of a `BAD_PROXY_LIST_REPORTED`
/// event. Lists the debug strings of the proxies in `retry_info`.
pub fn net_log_bad_proxy_list_params(retry_info: &ProxyRetryInfoMap) -> Dict {
    let list: List = retry_info
        .keys()
        .map(|proxy_chain| Value::String(proxy_chain.to_debug_string()))
        .collect();
    let mut dict = Dict::new();
    dict.insert("bad_proxy_list".to_owned(), Value::List(list));
    dict
}

/// `CreateDnsConditionNetLogParam`: the parameters of a DNS probe condition
/// event.
pub fn create_dns_condition_net_log_param(dns_condition: &DnsProbeCondition) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "dns_condition".to_owned(),
        Value::Dict(dns_condition.to_dict()),
    );
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_log_s1::net_log_event_type::NetLogEventType;
    use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfo;
    use url_parse_s1::gurl;

    fn pac_script() -> Arc<PacFileData> {
        PacFileData::from_utf8("function FindProxyForURL(url, host) { return \"DIRECT\"; }")
    }

    fn url() -> GURL {
        gurl("https://example.com/")
    }

    fn callback() -> CompletionOnceCallback {
        Box::new(|_: i32| {})
    }

    #[test]
    fn constants_match_the_cpp() {
        assert_eq!(4, DEFAULT_NUM_PAC_THREADS);
        assert_eq!(2000, DELAY_AFTER_NETWORK_CHANGES_MS);
    }

    #[test]
    fn null_resolver_fails_with_not_implemented() {
        let mut resolver = ProxyResolverNull;
        let mut results = ProxyInfo::new();
        let mut request = None;
        let rv = resolver.get_proxy_for_url(
            &url(),
            &NetworkAnonymizationKey::new(),
            &mut results,
            callback(),
            &mut request,
            &NoNetLog,
        );
        assert_eq!(ERR_NOT_IMPLEMENTED, rv);
        assert!(request.is_none());
    }

    #[test]
    fn proxy_chains_resolver_returns_every_chain_in_order() {
        let chain = ProxyChain::direct();
        let mut resolver = ProxyResolverFromProxyChains::new(vec![chain.clone()]);
        let mut results = ProxyInfo::new();
        let mut request = None;
        let rv = resolver.get_proxy_for_url(
            &url(),
            &NetworkAnonymizationKey::new(),
            &mut results,
            callback(),
            &mut request,
            &NoNetLog,
        );
        assert_eq!(OK, rv);
        assert_eq!(1, results.proxy_list().size());
        assert_eq!(Some(&chain), results.proxy_list().first());
    }

    #[test]
    fn null_resolver_factory_creates_a_null_resolver() {
        let mut factory = ProxyResolverFactoryForNullResolver;
        assert!(!factory.expects_pac_bytes());
        let mut resolver = None;
        let mut request = None;
        let rv =
            factory.create_proxy_resolver(&pac_script(), &mut resolver, callback(), &mut request);
        assert_eq!(OK, rv);
        assert!(resolver.is_some());
    }

    #[test]
    fn proxy_chains_factory_creates_a_chain_resolver() {
        let mut factory = ProxyResolverFactoryForProxyChains::new(vec![ProxyChain::direct()]);
        assert!(!factory.expects_pac_bytes());
        let mut resolver = None;
        let mut request = None;
        let rv =
            factory.create_proxy_resolver(&pac_script(), &mut resolver, callback(), &mut request);
        assert_eq!(OK, rv);
        let mut results = ProxyInfo::new();
        let Some(resolver) = resolver.as_mut() else {
            panic!("the factory did not create a resolver");
        };
        let rv = resolver.get_proxy_for_url(
            &url(),
            &NetworkAnonymizationKey::new(),
            &mut results,
            callback(),
            &mut request,
            &NoNetLog,
        );
        assert_eq!(OK, rv);
        assert_eq!(1, results.proxy_list().size());
    }

    #[test]
    fn proxy_config_changed_params_omit_a_missing_old_config() {
        let new_config = ProxyConfigWithAnnotation::create_direct();
        let dict = net_log_proxy_config_changed_params(None, &new_config);
        assert!(!dict.contains_key("old_config"));
        assert!(dict.contains_key("new_config"));

        let old_config = ProxyConfigWithAnnotation::create_direct();
        let dict = net_log_proxy_config_changed_params(Some(&old_config), &new_config);
        assert!(dict.contains_key("old_config"));
        assert!(dict.contains_key("new_config"));
    }

    #[test]
    fn bad_proxy_list_params_lists_each_bad_proxy() {
        let empty = ProxyRetryInfoMap::new();
        let dict = net_log_bad_proxy_list_params(&empty);
        assert_eq!(Some(&Value::List(Vec::new())), dict.get("bad_proxy_list"));

        let mut retry_info = ProxyRetryInfoMap::new();
        retry_info.insert(ProxyChain::direct(), ProxyRetryInfo::default());
        let dict = net_log_bad_proxy_list_params(&retry_info);
        assert_eq!(
            Some(&Value::List(vec![Value::String(
                ProxyChain::direct().to_debug_string()
            )])),
            dict.get("bad_proxy_list")
        );
    }

    #[test]
    fn dns_condition_param_has_the_condition_dict() {
        let condition = DnsProbeCondition::default();
        let dict = create_dns_condition_net_log_param(&condition);
        assert_eq!(
            Some(&Value::Dict(condition.to_dict())),
            dict.get("dns_condition")
        );
    }

    /// A net log that records nothing, for the resolvers that take one.
    struct NoNetLog;

    impl ProxyListNetLog for NoNetLog {
        fn add_event_with_string_params(
            &self,
            _event_type: NetLogEventType,
            _name: &str,
            _value: &str,
        ) {
        }
    }
}
