// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/host_resolver.h and net/dns/host_resolver.cc.
//!
//! The C++ nested types become module-level items with the same names:
//! `HostResolver::Host` is `Host`, `HostResolver::ManagerOptions` is
//! `ManagerOptions`, and so on. The static functions become free functions
//! with snake_case names.
//!
//! HostResolverManager, HostCache, ContextHostResolver and ResolveContext are
//! not ported in this crate. The factory functions that build them take the
//! `HostResolverConstructors` trait, which the caller supplies.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::OnceLock;

use chromium_base::feature::FeatureList;
use chromium_base::time::{time_delta_from_string, TimeDelta};
use chromium_base::value::{Dict, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::{
    AddressFamily, HostResolverFlags, HOST_RESOLVER_AVOID_MULTICAST, HOST_RESOLVER_CANONNAME,
    HOST_RESOLVER_DEFAULT_FAMILY_SET_DUE_TO_NO_IPV6, HOST_RESOLVER_LOOPBACK_ONLY,
};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_DNS_NAME_HTTPS_ONLY, ERR_INTERNET_DISCONNECTED, ERR_IO_PENDING, ERR_NAME_NOT_RESOLVED,
    ERR_NOT_IMPLEMENTED, OK,
};
use net_base_s2::request_priority::{RequestPriority, DEFAULT_PRIORITY};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::features as net_features;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::address_list::AddressList;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_ssl_s1::resolution_details::ResolutionDetails;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::dns_config_overrides::{DnsConfig, DnsConfigOverrides};
use crate::dns_query_type::{DnsQueryType, DnsQueryTypeSet};
use crate::host_resolver_results::{HostResolverEndpointResult, ServiceEndpoint};
use crate::host_resolver_source::HostResolverSource;
use crate::insecure_dns_mode::InsecureDnsMode;
use crate::mapped_host_resolver::{HostMappingRules, MappedHostResolver};
use crate::mdns_listener_update_type::MdnsListenerUpdateType;
use crate::resolve_error_info::ResolveErrorInfo;

/// Stands in for `net::HostCache`, which is not ported in this crate. Its
/// methods are added with that port.
pub trait HostCache {}

/// Stands in for `net::HostResolverManager`, which is not ported in this crate.
/// Its methods are added with that port.
pub trait HostResolverManager {}

/// Stands in for `net::URLRequestContext`, which is not ported in this crate.
pub trait UrlRequestContext {}

/// `HostCache::EntryStaleness`: how stale a cache entry was when it was used.
/// Only the data is declared here, so that the request traits can return it.
/// The methods of host_cache.h are not in this crate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntryStaleness {
    pub expired_by: TimeDelta,
    pub network_changes: i32,
    pub stale_hits: i32,
    pub age: Option<TimeDelta>,
    pub original_ttl: Option<TimeDelta>,
}

/// `HostResolver::Host`: a host to resolve, either as a scheme, host and port
/// (`url::SchemeHostPort`) or as a host and port pair.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Host {
    SchemeHostPort(SchemeHostPort),
    HostPortPair(HostPortPair),
}

impl Host {
    /// `Host::HasScheme()`.
    pub fn has_scheme(&self) -> bool {
        matches!(self, Host::SchemeHostPort(_))
    }

    /// `Host::GetScheme()`. The scheme is ASCII. For a host without a scheme
    /// this returns an empty slice; the C++ DCHECKs that the scheme exists.
    pub fn get_scheme(&self) -> &[u8] {
        match self {
            Host::SchemeHostPort(scheme_host_port) => scheme_host_port.scheme(),
            Host::HostPortPair(_) => &[],
        }
    }

    /// `Host::GetHostname()`: with brackets around IPv6 literals. A
    /// SchemeHostPort host is canonical and ASCII, so the text is always valid.
    pub fn get_hostname(&self) -> String {
        match self {
            Host::SchemeHostPort(scheme_host_port) => {
                String::from_utf8_lossy(scheme_host_port.host()).into_owned()
            }
            Host::HostPortPair(host_port_pair) => host_port_pair.host_for_url(),
        }
    }

    /// `Host::GetHostnameWithoutBrackets()`: IPv6 literals without brackets.
    pub fn get_hostname_without_brackets(&self) -> &[u8] {
        match self {
            Host::SchemeHostPort(scheme_host_port) => {
                let hostname = scheme_host_port.host();
                if hostname.len() > 2
                    && hostname.first() == Some(&b'[')
                    && hostname.last() == Some(&b']')
                {
                    &hostname[1..hostname.len() - 1]
                } else {
                    hostname
                }
            }
            Host::HostPortPair(host_port_pair) => host_port_pair.host().as_bytes(),
        }
    }

    /// `Host::GetPort()`.
    pub fn get_port(&self) -> u16 {
        match self {
            Host::SchemeHostPort(scheme_host_port) => scheme_host_port.port(),
            Host::HostPortPair(host_port_pair) => host_port_pair.port(),
        }
    }

    /// `Host::AsSchemeHostPort()`. `None` if the host has no scheme; the C++
    /// DCHECKs this.
    pub fn as_scheme_host_port(&self) -> Option<&SchemeHostPort> {
        match self {
            Host::SchemeHostPort(scheme_host_port) => Some(scheme_host_port),
            Host::HostPortPair(_) => None,
        }
    }

    /// `Host::AsHostPortPair()`. `None` if the host has a scheme; the C++
    /// DCHECKs this.
    pub fn as_host_port_pair(&self) -> Option<&HostPortPair> {
        match self {
            Host::SchemeHostPort(_) => None,
            Host::HostPortPair(host_port_pair) => Some(host_port_pair),
        }
    }
}

impl std::fmt::Display for Host {
    /// `Host::ToString()`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Host::SchemeHostPort(scheme_host_port) => {
                write!(
                    f,
                    "{}",
                    String::from_utf8_lossy(&scheme_host_port.serialize())
                )
            }
            Host::HostPortPair(host_port_pair) => write!(f, "{host_port_pair}"),
        }
    }
}

/// `HostResolver::ResolveHostRequest`: a request to resolve one host.
pub trait ResolveHostRequest {
    /// Starts the request. Returns OK, ERR_IO_PENDING (the callback will run
    /// later), or an error.
    fn start(&mut self, callback: CompletionOnceCallback) -> i32;
    fn get_address_results(&self) -> &AddressList;
    fn get_endpoint_results(&self) -> &[HostResolverEndpointResult];
    fn get_text_results(&self) -> &[String];
    fn get_hostname_results(&self) -> &[HostPortPair];
    fn get_dns_alias_results(&self) -> &BTreeSet<String>;
    fn get_resolve_error_info(&self) -> ResolveErrorInfo;
    fn get_stale_info(&self) -> &Option<EntryStaleness>;
    /// The default does nothing, as in C++.
    fn change_request_priority(&mut self, _priority: RequestPriority) {}
    fn get_resolution_details(&self) -> Option<ResolutionDetails>;
}

/// `HostResolver::ProbeRequest`: a request to probe DNS-over-HTTPS.
pub trait ProbeRequest {
    fn start(&mut self) -> i32;
}

/// `HostResolver::ServiceEndpointRequest::Delegate`.
pub trait ServiceEndpointRequestDelegate {
    fn on_service_endpoints_updated(&self);
    fn on_service_endpoint_request_finished(&self, rv: i32);
}

/// `HostResolver::ServiceEndpointRequest`. The delegate is kept by the request,
/// so it is passed as an `Rc`; the delegate methods take `&self`.
pub trait ServiceEndpointRequest {
    fn start(&mut self, delegate: Rc<dyn ServiceEndpointRequestDelegate>) -> i32;
    fn get_endpoint_results(&mut self) -> &[ServiceEndpoint];
    fn get_dns_alias_results(&mut self) -> &BTreeSet<String>;
    fn endpoints_crypto_ready(&mut self) -> bool;
    fn get_resolve_error_info(&mut self) -> ResolveErrorInfo;
    fn get_stale_info(&self) -> Option<&EntryStaleness>;
    fn is_stale_while_refreshing(&self) -> bool;
    fn change_request_priority(&mut self, priority: RequestPriority);
    fn get_resolution_details(&self) -> Option<ResolutionDetails>;
    /// The default is the empty string, as in C++.
    fn debug_string(&self) -> String {
        String::new()
    }
}

/// `HostResolver::MdnsListener::Delegate`.
pub trait MdnsListenerDelegate {
    fn on_address_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        address: IPEndPoint,
    );
    fn on_text_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        text_records: Vec<String>,
    );
    fn on_hostname_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        host: HostPortPair,
    );
    fn on_unhandled_result(&self, update_type: MdnsListenerUpdateType, result_type: DnsQueryType);
}

/// `HostResolver::MdnsListener`.
pub trait MdnsListener {
    fn start(&mut self, delegate: Rc<dyn MdnsListenerDelegate>) -> i32;
}

/// `HostResolver::HttpsSvcbOptions`: the extra time to wait for an HTTPS
/// (SVCB) DNS answer after the other answers of a task have arrived.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HttpsSvcbOptions {
    pub insecure_extra_time_max: TimeDelta,
    pub insecure_extra_time_percent: i32,
    pub insecure_extra_time_min: TimeDelta,
    pub secure_extra_time_max: TimeDelta,
    pub secure_extra_time_percent: i32,
    pub secure_extra_time_min: TimeDelta,
}

/// The JSON keys read by `HttpsSvcbOptions::from_dict`.
const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX_KEY: &str = "insecure_extra_time_max";
const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_PERCENT_KEY: &str = "insecure_extra_time_percent";
const USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MIN_KEY: &str = "insecure_extra_time_min";
const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MAX_KEY: &str = "secure_extra_time_max";
const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_PERCENT_KEY: &str = "secure_extra_time_percent";
const USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MIN_KEY: &str = "secure_extra_time_min";

/// `GetTimeDeltaFromDictString`: sets `out` if `key` holds a string that
/// parses as a TimeDelta. Otherwise `out` is unchanged.
fn get_time_delta_from_dict_string(args: &Dict, key: &str, out: &mut TimeDelta) {
    if let Some(value_string) = args.get(key).and_then(Value::as_str) {
        if let Some(parsed) = time_delta_from_string(value_string) {
            *out = parsed;
        }
    }
}

impl HttpsSvcbOptions {
    /// `HttpsSvcbOptions::FromDict()`: each key that is present and has the
    /// right type replaces the default.
    pub fn from_dict(dict: &Dict) -> Self {
        let mut options = Self::default();
        get_time_delta_from_dict_string(
            dict,
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX_KEY,
            &mut options.insecure_extra_time_max,
        );
        options.insecure_extra_time_percent = dict
            .get(USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_PERCENT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(options.insecure_extra_time_percent);
        get_time_delta_from_dict_string(
            dict,
            USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MIN_KEY,
            &mut options.insecure_extra_time_min,
        );
        get_time_delta_from_dict_string(
            dict,
            USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MAX_KEY,
            &mut options.secure_extra_time_max,
        );
        options.secure_extra_time_percent = dict
            .get(USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_PERCENT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(options.secure_extra_time_percent);
        get_time_delta_from_dict_string(
            dict,
            USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MIN_KEY,
            &mut options.secure_extra_time_min,
        );
        options
    }

    /// `HttpsSvcbOptions::FromFeatures()`: the values of the feature
    /// parameters in `features`.
    pub fn from_features(features: &FeatureList) -> Self {
        Self {
            insecure_extra_time_max: net_features::USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MAX
                .get(features),
            insecure_extra_time_percent:
                net_features::USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_PERCENT.get(features),
            insecure_extra_time_min: net_features::USE_DNS_HTTPS_SVCB_INSECURE_EXTRA_TIME_MIN
                .get(features),
            secure_extra_time_max: net_features::USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MAX
                .get(features),
            secure_extra_time_percent: net_features::USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_PERCENT
                .get(features),
            secure_extra_time_min: net_features::USE_DNS_HTTPS_SVCB_SECURE_EXTRA_TIME_MIN
                .get(features),
        }
    }
}

/// `HostResolver::ManagerOptions`: the options of a HostResolverManager. The
/// DNS config overrides are generic over the `DnsConfig` trait.
#[derive(Clone, Debug)]
pub struct ManagerOptions<C: DnsConfig> {
    pub max_concurrent_resolves: usize,
    pub max_system_retry_attempts: usize,
    pub insecure_dns_mode: InsecureDnsMode,
    pub additional_types_via_insecure_dns_enabled: bool,
    pub dns_config_overrides: DnsConfigOverrides<C>,
    pub check_ipv6_on_wifi: bool,
    pub https_svcb_options: Option<HttpsSvcbOptions>,
}

/// `ManagerOptions::kDefaultParallelism`.
pub const DEFAULT_PARALLELISM: usize = 0;

/// `HostResolverSystemTask::Params::kDefaultRetryAttempts`: the C++ value
/// `size_t(-1)`.
pub const DEFAULT_SYSTEM_RETRY_ATTEMPTS: usize = usize::MAX;

impl<C: DnsConfig> Default for ManagerOptions<C> {
    fn default() -> Self {
        Self {
            max_concurrent_resolves: DEFAULT_PARALLELISM,
            max_system_retry_attempts: DEFAULT_SYSTEM_RETRY_ATTEMPTS,
            insecure_dns_mode: InsecureDnsMode::Disabled,
            additional_types_via_insecure_dns_enabled: true,
            dns_config_overrides: DnsConfigOverrides::default(),
            check_ipv6_on_wifi: true,
            https_svcb_options: None,
        }
    }
}

/// `HostResolver::ResolveHostParameters::CacheUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheUsage {
    #[default]
    Allowed,
    StaleAllowed,
    StaleAllowedWhileRefreshing,
    Disallowed,
}

/// `HostResolver::ResolveHostParameters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolveHostParameters {
    pub dns_query_type: DnsQueryType,
    pub initial_priority: RequestPriority,
    pub source: HostResolverSource,
    pub cache_usage: CacheUsage,
    pub include_canonical_name: bool,
    pub loopback_only: bool,
    pub is_speculative: bool,
    pub avoid_multicast_resolution: bool,
    pub secure_dns_policy: SecureDnsPolicy,
}

impl Default for ResolveHostParameters {
    fn default() -> Self {
        Self {
            dns_query_type: DnsQueryType::Unspecified,
            initial_priority: DEFAULT_PRIORITY,
            source: HostResolverSource::Any,
            cache_usage: CacheUsage::Allowed,
            include_canonical_name: false,
            loopback_only: false,
            is_speculative: false,
            avoid_multicast_resolution: false,
            secure_dns_policy: SecureDnsPolicy::Allow,
        }
    }
}

/// `HostResolver::HasConnectionEndpointMetadata`: a type with a
/// `ConnectionEndpointMetadata` field named `metadata`.
pub trait HasConnectionEndpointMetadata {
    fn connection_endpoint_metadata(&self) -> &ConnectionEndpointMetadata;
}

impl HasConnectionEndpointMetadata for HostResolverEndpointResult {
    fn connection_endpoint_metadata(&self) -> &ConnectionEndpointMetadata {
        &self.metadata
    }
}

impl HasConnectionEndpointMetadata for ServiceEndpoint {
    fn connection_endpoint_metadata(&self) -> &ConnectionEndpointMetadata {
        &self.metadata
    }
}

/// `HostResolver`: resolves hosts. The methods with default bodies are the
/// C++ virtual methods that have a default implementation.
pub trait HostResolver {
    fn on_shutdown(&mut self);

    /// Creates a request for a host with a scheme.
    fn create_request(
        &self,
        host: SchemeHostPort,
        network_anonymization_key: NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: NetLogWithSource<'_>,
        optional_parameters: Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest>;

    /// Creates a request for a host and port pair (the C++ overload that takes
    /// a `HostPortPair`).
    fn create_request_for_host_port(
        &self,
        host: &HostPortPair,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: &NetLogWithSource<'_>,
        optional_parameters: &Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest>;

    fn create_service_endpoint_request(
        &self,
        host: Host,
        network_anonymization_key: NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: NetLogWithSource<'_>,
        parameters: ResolveHostParameters,
    ) -> Box<dyn ServiceEndpointRequest>;

    /// The C++ default is NOTREACHED. This returns a request that fails with
    /// ERR_NOT_IMPLEMENTED.
    fn create_doh_probe_request(&self) -> Box<dyn ProbeRequest> {
        create_failing_probe_request(ERR_NOT_IMPLEMENTED)
    }

    /// The C++ default is NOTREACHED. This returns a listener that fails with
    /// ERR_NOT_IMPLEMENTED.
    fn create_mdns_listener(
        &self,
        host: &HostPortPair,
        query_type: DnsQueryType,
    ) -> Box<dyn MdnsListener> {
        let _ = (host, query_type);
        create_failing_mdns_listener(ERR_NOT_IMPLEMENTED)
    }

    /// The C++ default returns nullptr.
    fn get_host_cache(&mut self) -> Option<&mut dyn HostCache> {
        None
    }

    /// The C++ default returns an empty dictionary.
    fn get_dns_config_as_value(&self) -> Dict {
        Dict::new()
    }

    /// The C++ default is NOTREACHED. This does nothing.
    fn set_request_context(&mut self, request_context: Option<&dyn UrlRequestContext>) {
        let _ = request_context;
    }

    fn is_happy_eyeballs_v3_enabled(&self) -> bool;

    /// The C++ default is NOTREACHED. This returns None.
    fn get_manager_for_testing(&mut self) -> Option<&mut dyn HostResolverManager> {
        None
    }

    /// The C++ default is NOTREACHED. This returns None.
    fn get_context_for_testing(&self) -> Option<&dyn UrlRequestContext> {
        None
    }

    /// The C++ default returns kInvalidNetworkHandle.
    fn get_target_network_for_testing(&self) -> NetworkHandle {
        INVALID_NETWORK_HANDLE
    }
}

/// `HostResolver::Factory`: builds resolvers. The default methods build them
/// with the constructors of `Constructors`.
pub trait HostResolverFactory {
    type Constructors: HostResolverConstructors;

    fn constructors(&self) -> &Self::Constructors;

    fn create_resolver(
        &self,
        manager: Rc<<Self::Constructors as HostResolverConstructors>::Manager>,
        host_mapping_rules: &str,
        enable_caching: bool,
        enable_stale: bool,
    ) -> Box<dyn HostResolver> {
        create_resolver(
            self.constructors(),
            manager,
            host_mapping_rules,
            enable_caching,
            enable_stale,
        )
    }

    fn create_standalone_resolver(
        &self,
        net_log: Option<&NetLog>,
        options: &ManagerOptions<<Self::Constructors as HostResolverConstructors>::Config>,
        host_mapping_rules: &str,
        enable_caching: bool,
        enable_stale: bool,
    ) -> Box<dyn HostResolver> {
        create_standalone_resolver(
            self.constructors(),
            net_log,
            Some(options.clone()),
            host_mapping_rules,
            enable_caching,
            enable_stale,
        )
    }
}

/// The constructors that the factory functions need. They stand in for the
/// classes that are not ported in this crate.
pub trait HostResolverConstructors {
    /// The DNS config type of the overrides.
    type Config: DnsConfig;
    /// `HostResolverManager`.
    type Manager;
    /// `ContextHostResolver`. It must be a HostResolver that can be boxed.
    type ContextResolver: HostResolver + 'static;

    /// `new HostResolverManager(options, NetworkChangeNotifier::
    /// GetSystemDnsConfigNotifier(), net_log)`.
    fn new_manager(
        &self,
        options: ManagerOptions<Self::Config>,
        net_log: Option<&NetLog>,
    ) -> Self::Manager;

    /// `ContextHostResolver(manager, ResolveContext(nullptr, enable_caching))`.
    fn new_context_resolver(
        &self,
        manager: Rc<Self::Manager>,
        enable_caching: bool,
    ) -> Self::ContextResolver;

    /// `StaleHostResolver(resolver, StaleHostResolver::StaleOptions())`.
    fn new_stale_resolver(&self, resolver: Box<dyn HostResolver>) -> Box<dyn HostResolver>;

    /// The rules for a `MappedHostResolver`, empty at first.
    fn new_host_mapping_rules(&self) -> Box<dyn HostMappingRules>;
}

/// `HostResolver::CreateResolver(manager, host_mapping_rules, enable_caching,
/// enable_stale)`.
pub fn create_resolver<C: HostResolverConstructors>(
    constructors: &C,
    manager: Rc<C::Manager>,
    host_mapping_rules: &str,
    enable_caching: bool,
    enable_stale: bool,
) -> Box<dyn HostResolver> {
    let context_resolver = constructors.new_context_resolver(manager, enable_caching);
    wrap_resolver(
        constructors,
        Box::new(context_resolver),
        host_mapping_rules,
        enable_stale,
    )
}

/// `HostResolver::CreateStandaloneResolver(net_log, options, host_mapping_rules,
/// enable_caching, enable_stale)`. A missing `options` means the defaults.
pub fn create_standalone_resolver<C: HostResolverConstructors>(
    constructors: &C,
    net_log: Option<&NetLog>,
    options: Option<ManagerOptions<C::Config>>,
    host_mapping_rules: &str,
    enable_caching: bool,
    enable_stale: bool,
) -> Box<dyn HostResolver> {
    let context_resolver =
        create_standalone_context_resolver(constructors, net_log, options, enable_caching);
    wrap_resolver(
        constructors,
        Box::new(context_resolver),
        host_mapping_rules,
        enable_stale,
    )
}

/// The shared tail of CreateResolver and CreateStandaloneResolver: optional
/// stale wrapper, then optional host mapping rules.
fn wrap_resolver<C: HostResolverConstructors>(
    constructors: &C,
    context_resolver: Box<dyn HostResolver>,
    host_mapping_rules: &str,
    enable_stale: bool,
) -> Box<dyn HostResolver> {
    let resolver = if enable_stale {
        constructors.new_stale_resolver(context_resolver)
    } else {
        context_resolver
    };
    if host_mapping_rules.is_empty() {
        return resolver;
    }
    let mut remapped_resolver =
        MappedHostResolver::new(resolver, constructors.new_host_mapping_rules());
    remapped_resolver.set_rules_from_string(host_mapping_rules);
    Box::new(remapped_resolver)
}

/// `HostResolver::CreateStandaloneContextResolver(net_log, options,
/// enable_caching)`.
pub fn create_standalone_context_resolver<C: HostResolverConstructors>(
    constructors: &C,
    net_log: Option<&NetLog>,
    options: Option<ManagerOptions<C::Config>>,
    enable_caching: bool,
) -> C::ContextResolver {
    let manager = constructors.new_manager(options.unwrap_or_default(), net_log);
    constructors.new_context_resolver(Rc::new(manager), enable_caching)
}

/// `HostResolver::CreateStandaloneNetworkBoundResolver()`.
///
/// Only the Android branch builds a network-bound resolver. On the Linux and
/// ChromeOS side the C++ code calls NOTIMPLEMENTED() and returns nullptr, so
/// this returns `None`. The arguments are not used.
pub fn create_standalone_network_bound_resolver(
    net_log: Option<&NetLog>,
    target_network: NetworkHandle,
    options: Option<ManagerOptions<impl DnsConfig>>,
    host_mapping_rules: &str,
    enable_caching: bool,
) -> Option<Box<dyn HostResolver>> {
    let _ = (
        net_log,
        target_network,
        options,
        host_mapping_rules,
        enable_caching,
    );
    None
}

/// `HostResolver::DnsQueryTypeSetToAddressFamily()`.
pub fn dns_query_type_set_to_address_family(dns_query_types: DnsQueryTypeSet) -> AddressFamily {
    if dns_query_types.has_all(&[DnsQueryType::A, DnsQueryType::Aaaa]) {
        return AddressFamily::Unspecified;
    }
    if dns_query_types.has(DnsQueryType::Aaaa) {
        return AddressFamily::Ipv6;
    }
    AddressFamily::Ipv4
}

/// `HostResolver::ParametersToHostResolverFlags()`.
pub fn parameters_to_host_resolver_flags(parameters: &ResolveHostParameters) -> HostResolverFlags {
    let mut flags: HostResolverFlags = 0;
    if parameters.include_canonical_name {
        flags |= HOST_RESOLVER_CANONNAME;
    }
    if parameters.loopback_only {
        flags |= HOST_RESOLVER_LOOPBACK_ONLY;
    }
    if parameters.avoid_multicast_resolution {
        flags |= HOST_RESOLVER_AVOID_MULTICAST;
    }
    flags
}

/// `HostResolver::SquashErrorCode()`: keeps the few errors that callers may
/// see, and turns every other error into ERR_NAME_NOT_RESOLVED.
pub fn squash_error_code(error: i32) -> i32 {
    if error == OK
        || error == ERR_IO_PENDING
        || error == ERR_INTERNET_DISCONNECTED
        || error == ERR_NAME_NOT_RESOLVED
        || error == ERR_DNS_NAME_HTTPS_ONLY
    {
        error
    } else {
        ERR_NAME_NOT_RESOLVED
    }
}

/// `HostResolver::EndpointResultToAddressList()`. The first endpoint that is
/// not an alternative (not from an HTTPS record) gives the IP endpoints. The
/// aliases are set on the list. If there is no such endpoint the list is empty
/// and has no aliases.
pub fn endpoint_result_to_address_list(
    endpoints: &[HostResolverEndpointResult],
    aliases: &BTreeSet<String>,
) -> AddressList {
    let mut list = AddressList::new();
    let Some(authority_endpoint) = endpoints
        .iter()
        .find(|endpoint| !endpoint.metadata.is_alternative())
    else {
        return list;
    };
    *list.endpoints_mut() = authority_endpoint.ip_endpoints.clone();
    let aliases_vector: Vec<String> = aliases.iter().cloned().collect();
    list.set_dns_aliases(aliases_vector);
    list
}

/// `HostResolver::AllAlternativeEndpointsHaveEch()`. True iff there is at
/// least one alternative endpoint and every alternative endpoint has an ECH
/// config list.
pub fn all_alternative_endpoints_have_ech<T: HasConnectionEndpointMetadata>(
    endpoints: &[T],
) -> bool {
    let mut has_alternative = false;
    for endpoint in endpoints {
        let metadata = endpoint.connection_endpoint_metadata();
        if metadata.is_alternative() {
            has_alternative = true;
            if metadata.ech_config_list.is_empty() {
                // There is a non-ECH SVCB/HTTPS route.
                return false;
            }
        }
    }
    has_alternative
}

/// `HostResolver::MayUseNAT64ForIPv4Literal()`.
pub fn may_use_nat64_for_ipv4_literal(
    flags: HostResolverFlags,
    source: HostResolverSource,
    ip_address: &IPAddress,
) -> bool {
    (flags & HOST_RESOLVER_DEFAULT_FAMILY_SET_DUE_TO_NO_IPV6) == 0
        && ip_address.is_valid()
        && ip_address.is_ipv4()
        && !ip_address.is_loopback()
        && source != HostResolverSource::LocalOnly
}

/// The task runners that `get_task_runner` picks from. The task runner
/// types of base/task are not ported in this crate.
pub trait TaskRunnerSource {
    type TaskRunner;
    /// `net::IsOnNetTaskSchedulerThread()`.
    fn is_on_net_task_scheduler_thread(&self) -> bool;
    /// `net::GetTaskRunner(priority)`.
    fn net_task_runner(&self, priority: RequestPriority) -> Self::TaskRunner;
    /// `base::SingleThreadTaskRunner::GetCurrentDefault()`.
    fn current_default_task_runner(&self) -> Self::TaskRunner;
}

/// `HostResolver::GetTaskRunner(priority)`. `net_task_scheduler_enabled` is
/// the value of `features::kNetTaskSchedulerHostResolver`.
pub fn get_task_runner<S: TaskRunnerSource>(
    source: &S,
    net_task_scheduler_enabled: bool,
    priority: RequestPriority,
) -> S::TaskRunner {
    if net_task_scheduler_enabled && source.is_on_net_task_scheduler_thread() {
        return source.net_task_runner(priority);
    }
    source.current_default_task_runner()
}

/// Shared implementation of the failing requests. The C++ class
/// FailingRequestImpl implements both ResolveHostRequest and ProbeRequest.
struct FailingRequestImpl {
    error: i32,
}

fn empty_address_list() -> &'static AddressList {
    static EMPTY: OnceLock<AddressList> = OnceLock::new();
    EMPTY.get_or_init(AddressList::new)
}

fn no_stale_info() -> &'static Option<EntryStaleness> {
    static NONE: Option<EntryStaleness> = None;
    &NONE
}

impl ResolveHostRequest for FailingRequestImpl {
    fn start(&mut self, _callback: CompletionOnceCallback) -> i32 {
        self.error
    }
    fn get_address_results(&self) -> &AddressList {
        empty_address_list()
    }
    fn get_endpoint_results(&self) -> &[HostResolverEndpointResult] {
        &[]
    }
    fn get_text_results(&self) -> &[String] {
        &[]
    }
    fn get_hostname_results(&self) -> &[HostPortPair] {
        &[]
    }
    fn get_dns_alias_results(&self) -> &BTreeSet<String> {
        crate::dns_alias_utility::empty_dns_aliases()
    }
    fn get_resolve_error_info(&self) -> ResolveErrorInfo {
        ResolveErrorInfo::new(self.error, false)
    }
    fn get_stale_info(&self) -> &Option<EntryStaleness> {
        no_stale_info()
    }
    fn get_resolution_details(&self) -> Option<ResolutionDetails> {
        None
    }
}

impl ProbeRequest for FailingRequestImpl {
    fn start(&mut self) -> i32 {
        self.error
    }
}

/// `FailingServiceEndpointRequestImpl`.
struct FailingServiceEndpointRequestImpl {
    error: i32,
}

impl ServiceEndpointRequest for FailingServiceEndpointRequestImpl {
    fn start(&mut self, _delegate: Rc<dyn ServiceEndpointRequestDelegate>) -> i32 {
        self.error
    }
    fn get_endpoint_results(&mut self) -> &[ServiceEndpoint] {
        &[]
    }
    fn get_dns_alias_results(&mut self) -> &BTreeSet<String> {
        crate::dns_alias_utility::empty_dns_aliases()
    }
    fn endpoints_crypto_ready(&mut self) -> bool {
        false
    }
    fn get_resolve_error_info(&mut self) -> ResolveErrorInfo {
        ResolveErrorInfo::new(self.error, false)
    }
    fn get_stale_info(&self) -> Option<&EntryStaleness> {
        None
    }
    fn is_stale_while_refreshing(&self) -> bool {
        false
    }
    fn change_request_priority(&mut self, _priority: RequestPriority) {}
    fn get_resolution_details(&self) -> Option<ResolutionDetails> {
        None
    }
}

/// `FailingMdnsListenerImpl`.
struct FailingMdnsListenerImpl {
    error: i32,
}

impl MdnsListener for FailingMdnsListenerImpl {
    fn start(&mut self, _delegate: Rc<dyn MdnsListenerDelegate>) -> i32 {
        self.error
    }
}

/// `HostResolver::CreateFailingRequest(error)`.
pub fn create_failing_request(error: i32) -> Box<dyn ResolveHostRequest> {
    Box::new(FailingRequestImpl { error })
}

/// `HostResolver::CreateFailingProbeRequest(error)`.
pub fn create_failing_probe_request(error: i32) -> Box<dyn ProbeRequest> {
    Box::new(FailingRequestImpl { error })
}

/// `HostResolver::CreateFailingServiceEndpointRequest(error)`.
pub fn create_failing_service_endpoint_request(error: i32) -> Box<dyn ServiceEndpointRequest> {
    Box::new(FailingServiceEndpointRequestImpl { error })
}

/// `HostResolver::CreateFailingMdnsListener(error)`.
pub fn create_failing_mdns_listener(error: i32) -> Box<dyn MdnsListener> {
    Box::new(FailingMdnsListenerImpl { error })
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::address_family::HOST_RESOLVER_CANONNAME;
    use third_party_api::icu::Idna;

    /// The IDNA of an ASCII host is the host itself.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn scheme_host(host: &str, port: u16) -> SchemeHostPort {
        SchemeHostPort::new(&AsciiIdna, b"https", host.as_bytes(), port)
    }

    /// Metadata with an ALPN list is an alternative endpoint.
    fn alternative_metadata(ech: Vec<u8>) -> ConnectionEndpointMetadata {
        ConnectionEndpointMetadata::new(vec!["h2".to_string()], ech, String::new())
    }

    fn endpoint(last: u8, metadata: ConnectionEndpointMetadata) -> HostResolverEndpointResult {
        HostResolverEndpointResult {
            ip_endpoints: vec![IPEndPoint::new(
                IPAddress::from_ipv4(10, 0, 0, last),
                443,
                None,
            )],
            metadata,
        }
    }

    #[test]
    fn squash_keeps_only_the_listed_errors() {
        assert_eq!(squash_error_code(OK), OK);
        assert_eq!(squash_error_code(ERR_IO_PENDING), ERR_IO_PENDING);
        assert_eq!(
            squash_error_code(ERR_INTERNET_DISCONNECTED),
            ERR_INTERNET_DISCONNECTED
        );
        assert_eq!(
            squash_error_code(ERR_DNS_NAME_HTTPS_ONLY),
            ERR_DNS_NAME_HTTPS_ONLY
        );
        assert_eq!(squash_error_code(-7), ERR_NAME_NOT_RESOLVED);
    }

    #[test]
    fn parameters_become_flags() {
        let mut parameters = ResolveHostParameters::default();
        assert_eq!(parameters_to_host_resolver_flags(&parameters), 0);
        parameters.include_canonical_name = true;
        assert_eq!(
            parameters_to_host_resolver_flags(&parameters),
            HOST_RESOLVER_CANONNAME
        );
    }

    #[test]
    fn query_type_set_to_family() {
        assert_eq!(
            dns_query_type_set_to_address_family(DnsQueryTypeSet::from_types(&[
                DnsQueryType::A,
                DnsQueryType::Aaaa
            ])),
            AddressFamily::Unspecified
        );
        assert_eq!(
            dns_query_type_set_to_address_family(DnsQueryTypeSet::from_types(&[
                DnsQueryType::Aaaa
            ])),
            AddressFamily::Ipv6
        );
        assert_eq!(
            dns_query_type_set_to_address_family(DnsQueryTypeSet::from_types(&[DnsQueryType::A])),
            AddressFamily::Ipv4
        );
    }

    #[test]
    fn nat64_only_for_public_ipv4_literals() {
        let public = IPAddress::from_ipv4(8, 8, 8, 8);
        let loopback = IPAddress::ipv4_localhost();
        assert!(may_use_nat64_for_ipv4_literal(
            0,
            HostResolverSource::Any,
            &public
        ));
        assert!(!may_use_nat64_for_ipv4_literal(
            0,
            HostResolverSource::Any,
            &loopback
        ));
        assert!(!may_use_nat64_for_ipv4_literal(
            0,
            HostResolverSource::LocalOnly,
            &public
        ));
        assert!(!may_use_nat64_for_ipv4_literal(
            HOST_RESOLVER_DEFAULT_FAMILY_SET_DUE_TO_NO_IPV6,
            HostResolverSource::Any,
            &public
        ));
        assert!(!may_use_nat64_for_ipv4_literal(
            0,
            HostResolverSource::Any,
            &IPAddress::new(&[])
        ));
    }

    #[test]
    fn endpoints_use_the_first_non_alternative() {
        let endpoints = vec![
            endpoint(1, alternative_metadata(vec![])),
            endpoint(2, ConnectionEndpointMetadata::default()),
            endpoint(3, ConnectionEndpointMetadata::default()),
        ];
        let aliases: BTreeSet<String> = ["alias.test".to_string()].into_iter().collect();
        let list = endpoint_result_to_address_list(&endpoints, &aliases);
        assert_eq!(list.endpoints(), endpoints[1].ip_endpoints.as_slice());
        assert_eq!(list.dns_aliases(), &["alias.test".to_string()]);
    }

    #[test]
    fn endpoints_with_only_alternatives_give_an_empty_list() {
        let endpoints = vec![endpoint(1, alternative_metadata(vec![]))];
        let aliases: BTreeSet<String> = ["alias.test".to_string()].into_iter().collect();
        let list = endpoint_result_to_address_list(&endpoints, &aliases);
        assert!(list.endpoints().is_empty());
        assert!(list.dns_aliases().is_empty());
    }

    #[test]
    fn ech_needs_an_alternative_and_ech_on_each() {
        let none: Vec<HostResolverEndpointResult> = Vec::new();
        assert!(!all_alternative_endpoints_have_ech(&none));

        let with_ech = vec![endpoint(1, alternative_metadata(vec![1, 2, 3]))];
        assert!(all_alternative_endpoints_have_ech(&with_ech));

        let mixed = vec![
            endpoint(1, alternative_metadata(vec![1])),
            endpoint(2, alternative_metadata(vec![])),
        ];
        assert!(!all_alternative_endpoints_have_ech(&mixed));

        let no_alternatives = vec![endpoint(1, ConnectionEndpointMetadata::default())];
        assert!(!all_alternative_endpoints_have_ech(&no_alternatives));
    }

    #[test]
    fn host_with_scheme_accessors() {
        let host = Host::SchemeHostPort(scheme_host("[::1]", 8443));
        assert!(host.has_scheme());
        assert_eq!(host.get_scheme(), b"https");
        assert_eq!(host.get_hostname(), "[::1]");
        assert_eq!(host.get_hostname_without_brackets(), b"::1");
        assert_eq!(host.get_port(), 8443);
        assert!(host.as_scheme_host_port().is_some());
        assert!(host.as_host_port_pair().is_none());
    }

    #[test]
    fn host_with_host_port_pair_accessors() {
        let host = Host::HostPortPair(HostPortPair::new("example.test", 80));
        assert!(!host.has_scheme());
        assert!(host.get_scheme().is_empty());
        assert_eq!(host.get_hostname(), "example.test");
        assert_eq!(host.get_hostname_without_brackets(), b"example.test");
        assert_eq!(host.get_port(), 80);
        assert!(host.as_host_port_pair().is_some());
        assert!(host.as_scheme_host_port().is_none());
        assert_eq!(host.to_string(), "example.test:80");
    }

    #[test]
    fn https_svcb_options_from_dict() {
        let mut dict = Dict::new();
        dict.insert("insecure_extra_time_percent".to_string(), Value::Int(25));
        dict.insert(
            "secure_extra_time_min".to_string(),
            Value::String("2s".to_string()),
        );
        dict.insert(
            "secure_extra_time_max".to_string(),
            Value::String("bogus".to_string()),
        );
        let options = HttpsSvcbOptions::from_dict(&dict);
        assert_eq!(options.insecure_extra_time_percent, 25);
        assert_eq!(options.secure_extra_time_min, TimeDelta::from_secs(2));
        assert_eq!(options.secure_extra_time_max, TimeDelta::default());
        assert_eq!(options.secure_extra_time_percent, 0);
    }

    #[test]
    fn failing_request_reports_its_error() {
        let mut request = create_failing_request(ERR_NAME_NOT_RESOLVED);
        assert_eq!(
            request.get_resolve_error_info(),
            ResolveErrorInfo::new(ERR_NAME_NOT_RESOLVED, false)
        );
        assert!(request.get_address_results().is_empty());
        assert!(request.get_dns_alias_results().is_empty());
        assert!(request.get_stale_info().is_none());
        assert!(request.get_resolution_details().is_none());
        assert_eq!(request.start(Box::new(|_| {})), ERR_NAME_NOT_RESOLVED);
    }

    #[test]
    fn failing_mdns_listener_reports_its_error() {
        struct Nothing;
        impl MdnsListenerDelegate for Nothing {
            fn on_address_result(&self, _: MdnsListenerUpdateType, _: DnsQueryType, _: IPEndPoint) {
            }
            fn on_text_result(&self, _: MdnsListenerUpdateType, _: DnsQueryType, _: Vec<String>) {}
            fn on_hostname_result(
                &self,
                _: MdnsListenerUpdateType,
                _: DnsQueryType,
                _: HostPortPair,
            ) {
            }
            fn on_unhandled_result(&self, _: MdnsListenerUpdateType, _: DnsQueryType) {}
        }
        let mut listener = create_failing_mdns_listener(ERR_NAME_NOT_RESOLVED);
        assert_eq!(listener.start(Rc::new(Nothing)), ERR_NAME_NOT_RESOLVED);
    }

    struct FakeSource;

    impl TaskRunnerSource for FakeSource {
        type TaskRunner = &'static str;
        fn is_on_net_task_scheduler_thread(&self) -> bool {
            true
        }
        fn net_task_runner(&self, _priority: RequestPriority) -> &'static str {
            "net"
        }
        fn current_default_task_runner(&self) -> &'static str {
            "current"
        }
    }

    #[test]
    fn task_runner_choice() {
        assert_eq!(get_task_runner(&FakeSource, true, DEFAULT_PRIORITY), "net");
        assert_eq!(
            get_task_runner(&FakeSource, false, DEFAULT_PRIORITY),
            "current"
        );
    }
}
