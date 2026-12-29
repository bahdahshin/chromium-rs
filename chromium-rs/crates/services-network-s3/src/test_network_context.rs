// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A test double of `mojom::NetworkContext`, for the tests of the crate.
//!
//! The C++ test uses `TestNetworkContextWithHostResolver`, which resolves hosts
//! through `net::HostResolver::CreateStandaloneResolver` with mapping rules.
//! This fake does not use that resolver. It applies the rules that the test
//! uses: a host that is in the mapping resolves to its address, and any other
//! host fails with `ERR_NAME_NOT_RESOLVED`, as the `^NOTFOUND` rule does. A
//! request for the host and port set by `set_reset_client_for` drops its
//! client, which breaks the pipe.
//!
//! Only `resolve_host` does anything. The other methods of the trait panic,
//! and no test that uses this fake calls them.

use std::cell::RefCell;
use std::collections::BTreeMap;

// The types of the trait's signatures are declared in the module of the trait.
use chromium_mojom::services::network::public::mojom::network_context::*;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote};
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    HostResolverHost, ResolveHostClient, ResolveHostParameters,
};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::network_param::ResolveErrorInfo;
use net_base_s2::net_error_list::{ERR_NAME_NOT_RESOLVED, OK};

/// The fake network context of the tests. Replies are posted on `queue`, so
/// they arrive when the queue runs, as the replies of a real context do.
pub struct FakeNetworkContext {
    queue: TaskQueue,
    /// Host name and IPv4 address, from the `MAP` rules of the test.
    mapping: Vec<(String, [u8; 4])>,
    /// The host and port whose client is dropped instead of answered.
    reset_client_for: RefCell<Option<(String, u16)>>,
}

impl FakeNetworkContext {
    /// A context that resolves the hosts of `mapping`, and no others.
    pub fn new(queue: TaskQueue, mapping: Vec<(String, [u8; 4])>) -> Self {
        Self {
            queue,
            mapping,
            reset_client_for: RefCell::new(None),
        }
    }

    /// `TestNetworkContextWithHostResolver::SetResetClientFor()`.
    pub fn set_reset_client_for(&self, host: &str, port: u16) {
        *self.reset_client_for.borrow_mut() = Some((host.to_owned(), port));
    }

    /// The address of `host`, if the mapping has it.
    fn lookup(&self, host: &str) -> Option<[u8; 4]> {
        self.mapping
            .iter()
            .find(|(name, _)| name == host)
            .map(|(_, address)| *address)
    }
}

impl FakeNetworkContext {
    /// `TestNetworkContextWithHostResolver::ResolveHost()`.
    pub fn resolve_host_fake(
        &self,
        host: HostResolverHost,
        _network_anonymization_key: NetworkAnonymizationKey,
        _optional_parameters: Option<ResolveHostParameters>,
        response_client: PendingRemote<dyn ResolveHostClient>,
    ) {
        let HostResolverHost::HostPortPair(pair) = host else {
            panic!("the fake resolves only host and port pairs");
        };
        let reset = self
            .reset_client_for
            .borrow()
            .as_ref()
            .is_some_and(|(host, port)| *host == pair.host && *port == pair.port);
        if reset {
            // The pipe breaks when the client is dropped, before any reply.
            self.queue.post(move || drop(response_client));
            return;
        }
        let (result, addresses) = match self.lookup(&pair.host) {
            Some(address) => (
                OK,
                AddressList {
                    addresses: vec![IPEndPoint {
                        address: IPAddress {
                            address_bytes: address.to_vec(),
                        },
                        port: pair.port,
                    }],
                    dns_aliases: Vec::new(),
                },
            ),
            None => (ERR_NAME_NOT_RESOLVED, AddressList::default()),
        };
        let error_info = ResolveErrorInfo {
            error: result,
            is_secure_network_error: false,
        };
        let client = response_client.bind();
        client.call(move |c| c.on_complete(result, error_info, addresses, Vec::new()));
    }
}

impl NetworkContext for FakeNetworkContext {
    fn resolve_host(
        &self,
        host: HostResolverHost,
        network_anonymization_key: NetworkAnonymizationKey,
        optional_parameters: Option<ResolveHostParameters>,
        response_client: PendingRemote<dyn ResolveHostClient>,
    ) {
        self.resolve_host_fake(
            host,
            network_anonymization_key,
            optional_parameters,
            response_client,
        );
    }
    fn set_client(
        &self,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::network_context_client::NetworkContextClient>,
    ) {
        panic!("NetworkContext::set_client is not used by this test");
    }
    fn create_socket_factory(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::socket_factory::SocketFactory,
        >,
    ) {
        panic!("NetworkContext::create_socket_factory is not used by this test");
    }
    fn create_url_loader_factory(
        &self,
        _url_loader_factory: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory>,
        _params: URLLoaderFactoryParams,
    ) {
        panic!("NetworkContext::create_url_loader_factory is not used by this test");
    }
    fn reset_url_loader_factories(&self) {
        panic!("NetworkContext::reset_url_loader_factories is not used by this test");
    }
    fn cancel_keepalive_requests(
        &self,
        _tokens: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::cancel_keepalive_requests is not used by this test");
    }
    fn get_via_oblivious_http(
        &self,
        _request: chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpRequest,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpClient>,
    ) {
        panic!("NetworkContext::get_via_oblivious_http is not used by this test");
    }
    fn get_cookie_manager(
        &self,
        _cookie_manager: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::cookie_manager::CookieManager,
        >,
    ) {
        panic!("NetworkContext::get_cookie_manager is not used by this test");
    }
    fn get_restricted_cookie_manager(
        &self,
        _restricted_cookie_manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_cookie_manager::RestrictedCookieManager>,
        _role: chromium_mojom::services::network::public::mojom::restricted_cookie_manager::RestrictedCookieManagerRole,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _cookie_setting_overrides: chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides,
        _devtools_cookie_setting_overrides: chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides,
        _prefer_bound_cookie_context: bool,
        _is_storage_access_potentially_allowed: bool,
        _cookie_observer: Option<bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessObserver>>,
    ) {
        panic!("NetworkContext::get_restricted_cookie_manager is not used by this test");
    }
    fn get_restricted_device_bound_session_manager(
        &self,
        _manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_device_bound_sessions::RestrictedDeviceBoundSessionManager>,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
    ) {
        panic!(
            "NetworkContext::get_restricted_device_bound_session_manager is not used by this test"
        );
    }
    fn get_trust_token_query_answerer(
        &self,
        _trust_token_query_answerer: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenQueryAnswerer>,
        _top_frame_origin: chromium_mojom::url::mojom::origin::Origin,
    ) {
        panic!("NetworkContext::get_trust_token_query_answerer is not used by this test");
    }
    fn clear_trust_token_data(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_trust_token_data is not used by this test");
    }
    fn clear_trust_token_session_only_data(&self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("NetworkContext::clear_trust_token_session_only_data is not used by this test");
    }
    fn get_stored_trust_token_counts(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::trust_tokens::StoredTrustTokensForIssuer>)>,
    ) {
        panic!("NetworkContext::get_stored_trust_token_counts is not used by this test");
    }
    fn get_private_state_token_redemption_records(
        &self,
        _callback: Box<dyn FnOnce(BTreeMap<chromium_mojom::url::mojom::origin::Origin, Vec<chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord>>)>,
    ) {
        panic!(
            "NetworkContext::get_private_state_token_redemption_records is not used by this test"
        );
    }
    fn delete_stored_trust_tokens(
        &self,
        _issuer: chromium_mojom::url::mojom::origin::Origin,
        _callback: Box<dyn FnOnce(chromium_mojom::services::network::public::mojom::trust_tokens::DeleteStoredTrustTokensStatus)>,
    ) {
        panic!("NetworkContext::delete_stored_trust_tokens is not used by this test");
    }
    fn set_block_trust_tokens(&self, _block: bool) {
        panic!("NetworkContext::set_block_trust_tokens is not used by this test");
    }
    fn clear_networking_history_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_networking_history_between is not used by this test");
    }
    fn clear_http_cache(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_http_cache is not used by this test");
    }
    fn clear_http_cache_logically(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_http_cache_logically is not used by this test");
    }
    fn compute_http_cache_size(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(bool, i64)>,
    ) {
        panic!("NetworkContext::compute_http_cache_size is not used by this test");
    }
    fn notify_browser_idle(&self) {
        panic!("NetworkContext::notify_browser_idle is not used by this test");
    }
    fn notify_external_cache_hit(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _http_method: String,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _include_credentials: bool,
    ) {
        panic!("NetworkContext::notify_external_cache_hit is not used by this test");
    }
    fn clear_host_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_host_cache is not used by this test");
    }
    fn clear_http_auth_cache(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_http_auth_cache is not used by this test");
    }
    fn clear_cors_preflight_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_cors_preflight_cache is not used by this test");
    }
    fn clear_reporting_cache_reports(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_reporting_cache_reports is not used by this test");
    }
    fn clear_reporting_cache_clients(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_reporting_cache_clients is not used by this test");
    }
    fn clear_network_error_logging(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_network_error_logging is not used by this test");
    }
    fn clear_domain_reliability(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _mode: NetworkContext_DomainReliabilityClearMode,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_domain_reliability is not used by this test");
    }
    fn clear_shared_dictionary_cache(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_shared_dictionary_cache is not used by this test");
    }
    fn clear_shared_dictionary_cache_for_isolation_key(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_shared_dictionary_cache_for_isolation_key is not used by this test");
    }
    fn clear_shared_dictionary_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        panic!(
            "NetworkContext::clear_shared_dictionary_session_only_data is not used by this test"
        );
    }
    fn clear_device_bound_sessions_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::clear_device_bound_sessions_session_only_data is not used by this test");
    }
    fn register_http_cache_client(
        &self,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _shared_http_cache_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::shared_http_cache_client::SharedHttpCacheClientFactory>,
    ) {
        panic!("NetworkContext::register_http_cache_client is not used by this test");
    }
    fn set_document_reporting_endpoints(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _endpoints: BTreeMap<String, String>,
    ) {
        panic!("NetworkContext::set_document_reporting_endpoints is not used by this test");
    }
    fn send_reports_and_remove_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("NetworkContext::send_reports_and_remove_source is not used by this test");
    }
    fn send_reports_for_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("NetworkContext::send_reports_for_source is not used by this test");
    }
    fn queue_report(
        &self,
        _type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _reporting_source: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _body: chromium_base::value::Dict,
    ) {
        panic!("NetworkContext::queue_report is not used by this test");
    }
    fn queue_enterprise_report(
        &self,
        _type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _body: chromium_base::value::Dict,
    ) {
        panic!("NetworkContext::queue_enterprise_report is not used by this test");
    }
    fn queue_signed_exchange_report(
        &self,
        _report: SignedExchangeReport,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        panic!("NetworkContext::queue_signed_exchange_report is not used by this test");
    }
    fn close_all_connections(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::close_all_connections is not used by this test");
    }
    fn close_idle_connections(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::close_idle_connections is not used by this test");
    }
    fn set_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _conditions: Vec<MatchedNetworkConditions>,
        _block_p2p: bool,
    ) {
        panic!("NetworkContext::set_network_conditions is not used by this test");
    }
    fn set_socket_layer_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _client_order: u64,
        _latency: chromium_base::time::TimeDelta,
        _download_throughput_bytes_per_second: f64,
        _upload_throughput_bytes_per_second: f64,
    ) {
        panic!("NetworkContext::set_socket_layer_network_conditions is not used by this test");
    }
    fn clear_socket_layer_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("NetworkContext::clear_socket_layer_network_conditions is not used by this test");
    }
    fn set_accept_language(&self, _new_accept_language: String) {
        panic!("NetworkContext::set_accept_language is not used by this test");
    }
    fn set_enable_referrers(&self, _enable_referrers: bool) {
        panic!("NetworkContext::set_enable_referrers is not used by this test");
    }
    fn set_ct_policy(
        &self,
        _ct_policy: chromium_mojom::services::network::public::mojom::ct_policy::CTPolicy,
    ) {
        panic!("NetworkContext::set_ct_policy is not used by this test");
    }
    fn create_udp_socket(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::udp_socket::UDPSocket,
        >,
        _listener: Option<
            bindings::PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::udp_socket::UDPSocketListener,
            >,
        >,
    ) {
        panic!("NetworkContext::create_udp_socket is not used by this test");
    }
    fn create_restricted_udp_socket(
        &self,
        _addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _mode: chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocketMode,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _params: Option<chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocketParams>,
        _receiver: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocket>,
        _listener: Option<
            bindings::PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::udp_socket::UDPSocketListener,
            >,
        >,
        _allow_multicast: bool,
        _allow_source_specific_multicast: bool,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
            ),
        >,
    ) {
        panic!("NetworkContext::create_restricted_udp_socket is not used by this test");
    }
    fn create_tcp_server_socket(
        &self,
        _local_addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _options: chromium_mojom::services::network::public::mojom::tcp_socket::TCPServerSocketOptions,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _socket: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPServerSocket,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
            ),
        >,
    ) {
        panic!("NetworkContext::create_tcp_server_socket is not used by this test");
    }
    fn create_tcp_connected_socket(
        &self,
        _local_addr: Option<
            chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        >,
        _remote_addr_list: chromium_mojom::services::network::public::mojom::address_list::AddressList,
        _tcp_connected_socket_options: Option<
            chromium_mojom::services::network::public::mojom::tcp_socket::TCPConnectedSocketOptions,
        >,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _socket: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPConnectedSocket,
        >,
        _observer: Option<
            bindings::PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::tcp_socket::SocketObserver,
            >,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
                Option<bindings::DataPipeConsumer>,
                Option<bindings::DataPipeProducer>,
            ),
        >,
    ) {
        panic!("NetworkContext::create_tcp_connected_socket is not used by this test");
    }
    fn create_tcp_bound_socket(
        &self,
        _local_addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _socket: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPBoundSocket,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
            ),
        >,
    ) {
        panic!("NetworkContext::create_tcp_bound_socket is not used by this test");
    }
    fn create_proxy_resolving_socket_factory(
        &self,
        _factory: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::proxy_resolving_socket::ProxyResolvingSocketFactory>,
    ) {
        panic!("NetworkContext::create_proxy_resolving_socket_factory is not used by this test");
    }
    fn look_up_proxy_for_url(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _proxy_lookup_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::proxy_lookup_client::ProxyLookupClient>,
    ) {
        panic!("NetworkContext::look_up_proxy_for_url is not used by this test");
    }
    fn force_reload_proxy_config(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::force_reload_proxy_config is not used by this test");
    }
    fn clear_bad_proxies_cache(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::clear_bad_proxies_cache is not used by this test");
    }
    fn get_proxy_settings(&self, _callback: Box<dyn FnOnce(chromium_base::value::Dict)>) {
        panic!("NetworkContext::get_proxy_settings is not used by this test");
    }
    fn create_web_socket(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _requested_protocols: Vec<String>,
        _storage_access_api_status: chromium_mojom::services::network::public::mojom::storage_access_api::StorageAccessApiStatus,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _additional_headers: Vec<
            chromium_mojom::services::network::public::mojom::websocket::HttpHeader,
        >,
        _process_id: chromium_mojom::services::network::public::mojom::originating_process_id::OriginatingProcessId,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _client_security_state: chromium_mojom::services::network::public::mojom::client_security_state::ClientSecurityState,
        _options: u32,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _handshake_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::websocket::WebSocketHandshakeClient>,
        _url_loader_network_observer: Option<bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver>>,
        _auth_handler: Option<bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::websocket::WebSocketAuthenticationHandler>>,
        _header_client: Option<bindings::PendingRemote<dyn TrustedHeaderClient>>,
        _throttling_profile_id: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _target_address_space: chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace,
        _target_network: Option<i64>,
    ) {
        panic!("NetworkContext::create_web_socket is not used by this test");
    }
    fn create_web_transport(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _fingerprints: Vec<chromium_mojom::services::network::public::mojom::web_transport::WebTransportCertificateFingerprint>,
        _application_protocols: Vec<String>,
        _congestion_control: chromium_mojom::services::network::public::mojom::web_transport::WebTransportCongestionControl,
        _anticipated_concurrent_incoming_unidirectional_streams: Option<u16>,
        _anticipated_concurrent_incoming_bidirectional_streams: Option<u16>,
        _additional_headers: chromium_mojom::services::network::public::mojom::web_transport::WebTransportHttpRequestHeaders,
        _throttling_profile_id: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _handshake_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::web_transport::WebTransportHandshakeClient>,
        _url_loader_network_observer: Option<bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver>>,
        _client_security_state: chromium_mojom::services::network::public::mojom::client_security_state::ClientSecurityState,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("NetworkContext::create_web_transport is not used by this test");
    }
    fn create_net_log_exporter(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::net_log::NetLogExporter,
        >,
    ) {
        panic!("NetworkContext::create_net_log_exporter is not used by this test");
    }
    fn preconnect_sockets(
        &self,
        _num_streams: u32,
        _url: chromium_mojom::url::mojom::url::Url,
        _credentials_mode: chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _keepalive_config: Option<chromium_mojom::services::network::public::mojom::connection_change_observer_client::ConnectionKeepAliveConfig>,
        _observer_client: Option<bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::connection_change_observer_client::ConnectionChangeObserverClient>>,
    ) {
        panic!("NetworkContext::preconnect_sockets is not used by this test");
    }
    fn create_p2_p_socket_manager(
        &self,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _devtools_token: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::p2p_trusted::P2PTrustedSocketManagerClient>,
        _trusted_socket_manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::p2p_trusted::P2PTrustedSocketManager>,
        _socket_manager: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::p2p::P2PSocketManager,
        >,
    ) {
        panic!("NetworkContext::create_p2_p_socket_manager is not used by this test");
    }
    fn create_mdns_responder(
        &self,
        _responder_receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder,
        >,
    ) {
        panic!("NetworkContext::create_mdns_responder is not used by this test");
    }
    fn create_host_resolver(
        &self,
        _config_overrides: Option<
            chromium_mojom::services::network::public::mojom::host_resolver::DnsConfigOverrides,
        >,
        _host_resolver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::host_resolver::HostResolver,
        >,
    ) {
        panic!("NetworkContext::create_host_resolver is not used by this test");
    }
    fn verify_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        panic!("NetworkContext::verify_cert is not used by this test");
    }
    fn verify_cert_for_signed_exchange(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        panic!("NetworkContext::verify_cert_for_signed_exchange is not used by this test");
    }
    fn verify2_qwac_cert_binding(
        &self,
        _binding: String,
        _hostname: String,
        _tls_certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _callback: Box<dyn FnOnce(Option<chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate>)>,
    ) {
        panic!("NetworkContext::verify2_qwac_cert_binding is not used by this test");
    }
    fn add_hsts(
        &self,
        _host: String,
        _expiry: chromium_base::time::Time,
        _include_subdomains: bool,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::add_hsts is not used by this test");
    }
    fn is_hsts_active_for_host(
        &self,
        _host: String,
        _is_top_level_nav: bool,
        _callback: Box<dyn FnOnce(bool)>,
    ) {
        panic!("NetworkContext::is_hsts_active_for_host is not used by this test");
    }
    fn get_hsts_state(
        &self,
        _domain: String,
        _callback: Box<dyn FnOnce(chromium_base::value::Dict)>,
    ) {
        panic!("NetworkContext::get_hsts_state is not used by this test");
    }
    fn set_cors_origin_access_lists_for_origin(
        &self,
        _source_origin: chromium_mojom::url::mojom::origin::Origin,
        _allow_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _block_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::set_cors_origin_access_lists_for_origin is not used by this test");
    }
    fn delete_dynamic_data_for_host(&self, _host: String, _callback: Box<dyn FnOnce(bool)>) {
        panic!("NetworkContext::delete_dynamic_data_for_host is not used by this test");
    }
    fn set_split_auth_cache_by_network_anonymization_key(
        &self,
        _split_auth_cache_by_network_anonymization_key: bool,
    ) {
        panic!("NetworkContext::set_split_auth_cache_by_network_anonymization_key is not used by this test");
    }
    fn save_http_auth_cache_proxy_entries(
        &self,
        _callback: Box<
            dyn FnOnce(
                chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            ),
        >,
    ) {
        panic!("NetworkContext::save_http_auth_cache_proxy_entries is not used by this test");
    }
    fn load_http_auth_cache_proxy_entries(
        &self,
        _cache_key: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::load_http_auth_cache_proxy_entries is not used by this test");
    }
    fn add_auth_cache_entry(
        &self,
        _challenge: chromium_mojom::services::network::public::mojom::auth::AuthChallengeInfo,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _credentials: chromium_mojom::services::network::public::mojom::auth::AuthCredentials,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::add_auth_cache_entry is not used by this test");
    }
    fn set_cors_non_wildcard_request_headers_support(&self, _value: bool) {
        panic!("NetworkContext::set_cors_non_wildcard_request_headers_support is not used by this test");
    }
    fn lookup_proxy_auth_credentials(
        &self,
        _proxy_server: chromium_mojom::services::network::public::mojom::network_param::ProxyServer,
        _auth_scheme: String,
        _realm: String,
        _callback: Box<
            dyn FnOnce(
                Option<chromium_mojom::services::network::public::mojom::auth::AuthCredentials>,
            ),
        >,
    ) {
        panic!("NetworkContext::lookup_proxy_auth_credentials is not used by this test");
    }
    fn reinitialize_key_pinning_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        panic!("NetworkContext::reinitialize_key_pinning_for_testing is not used by this test");
    }
    fn verify_certificate_for_testing(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _hostname: String,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        panic!("NetworkContext::verify_certificate_for_testing is not used by this test");
    }
    fn get_trust_anchor_i_ds_for_testing(&self, _callback: Box<dyn FnOnce(Vec<Vec<u8>>)>) {
        panic!("NetworkContext::get_trust_anchor_i_ds_for_testing is not used by this test");
    }
    fn add_domain_reliability_context_for_testing(
        &self,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _upload_url: chromium_mojom::url::mojom::url::Url,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!(
            "NetworkContext::add_domain_reliability_context_for_testing is not used by this test"
        );
    }
    fn force_domain_reliability_uploads_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        panic!(
            "NetworkContext::force_domain_reliability_uploads_for_testing is not used by this test"
        );
    }
    fn set_sct_auditing_mode(&self, _mode: SCTAuditingMode) {
        panic!("NetworkContext::set_sct_auditing_mode is not used by this test");
    }
    fn add_reporting_api_observer(
        &self,
        _observer: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::reporting_service::ReportingApiObserver>,
    ) {
        panic!("NetworkContext::add_reporting_api_observer is not used by this test");
    }
    fn get_shared_dictionary_usage_info(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::shared_dictionary_usage_info::SharedDictionaryUsageInfo>)>,
    ) {
        panic!("NetworkContext::get_shared_dictionary_usage_info is not used by this test");
    }
    fn get_shared_dictionary_info(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce(Vec<SharedDictionaryInfo>)>,
    ) {
        panic!("NetworkContext::get_shared_dictionary_info is not used by this test");
    }
    fn get_shared_dictionary_origins_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::url::mojom::origin::Origin>)>,
    ) {
        panic!("NetworkContext::get_shared_dictionary_origins_between is not used by this test");
    }
    fn set_shared_dictionary_cache_max_size(
        &self,
        _cache_max_size: Option<chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize>,
    ) {
        panic!("NetworkContext::set_shared_dictionary_cache_max_size is not used by this test");
    }
    fn preload_shared_dictionary_info_for_document(
        &self,
        _urls: Vec<chromium_mojom::url::mojom::url::Url>,
        _preload_handle: bindings::PendingReceiver<dyn PreloadedSharedDictionaryInfoHandle>,
    ) {
        panic!(
            "NetworkContext::preload_shared_dictionary_info_for_document is not used by this test"
        );
    }
    fn has_preloaded_shared_dictionary_info_for_testing(&self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("NetworkContext::has_preloaded_shared_dictionary_info_for_testing is not used by this test");
    }
    fn flush_cached_client_cert_if_needed(
        &self,
        _host: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _certificate: Option<
            chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        >,
    ) {
        panic!("NetworkContext::flush_cached_client_cert_if_needed is not used by this test");
    }
    fn flush_matching_cached_client_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
    ) {
        panic!("NetworkContext::flush_matching_cached_client_cert is not used by this test");
    }
    fn flush_client_cert_cache(&self) {
        panic!("NetworkContext::flush_client_cert_cache is not used by this test");
    }
    fn clear_client_cert_cache(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::clear_client_cert_cache is not used by this test");
    }
    fn restrict_network_for_ids(
        &self,
        _ids_to_patterns: Vec<IdAndAllowlistedPatterns>,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("NetworkContext::restrict_network_for_ids is not used by this test");
    }
    fn clear_network_restrictions(
        &self,
        _network_restrictions_ids: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
    ) {
        panic!("NetworkContext::clear_network_restrictions is not used by this test");
    }
    fn prefetch(
        &self,
        _request_id: i32,
        _options: u32,
        _request: chromium_mojom::services::network::public::mojom::url_request::URLRequest,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("NetworkContext::prefetch is not used by this test");
    }
    fn get_device_bound_session_manager(
        &self,
        _device_bound_session_manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionManager>,
    ) {
        panic!("NetworkContext::get_device_bound_session_manager is not used by this test");
    }
    fn add_quic_hints(
        &self,
        _origins: Vec<chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort>,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        panic!("NetworkContext::add_quic_hints is not used by this test");
    }
    fn add_wildcard_quic_hints(&self, _hints: Vec<WildcardQuicHint>) {
        panic!("NetworkContext::add_wildcard_quic_hints is not used by this test");
    }
    fn set_try_quic_by_default(&self, _enable: bool) {
        panic!("NetworkContext::set_try_quic_by_default is not used by this test");
    }
    fn set_variations_headers(
        &self,
        _variations_headers: Option<
            chromium_mojom::components::variations::variations::VariationsHeaders,
        >,
    ) {
        panic!("NetworkContext::set_variations_headers is not used by this test");
    }
    fn clone(&self, _receiver: bindings::PendingReceiver<dyn NetworkContext>) {
        panic!("NetworkContext::clone is not used by this test");
    }
}
