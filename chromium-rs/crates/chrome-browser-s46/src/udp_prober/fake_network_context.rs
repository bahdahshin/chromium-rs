// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the UDP part of `chrome/browser/ash/net/network_diagnostics/fake_network_context.{h,cc}`,
//! for the tests of the UDP prober. The TCP part of the C++ fake is not ported
//! yet. Every other `NetworkContext` method panics, as the C++ base class's
//! `NOTREACHED()` does.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    HostResolverHost, ResolveHostClient, ResolveHostParameters,
};
use chromium_mojom::services::network::public::mojom::host_resolver_endpoint_result::HostResolverEndpointResult;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey;
use chromium_mojom::services::network::public::mojom::network_context::*;
use chromium_mojom::services::network::public::mojom::network_param::ResolveErrorInfo;
use chromium_mojom::services::network::public::mojom::udp_socket::{UDPSocket, UDPSocketListener};

use super::fake_udp_socket::{fake_unused, FakeUdpSocket};

/// `FakeNetworkContext::DnsResult`.
#[derive(Clone)]
pub struct DnsResult {
    pub result: i32,
    pub resolve_error_info: ResolveErrorInfo,
    pub resolved_addresses: AddressList,
    pub alternative_endpoints: Vec<HostResolverEndpointResult>,
}

impl DnsResult {
    /// `DnsResult(result, resolve_error_info, resolved_addresses, alternative_endpoints)`.
    pub fn new(
        result: i32,
        resolve_error_info: ResolveErrorInfo,
        resolved_addresses: AddressList,
        alternative_endpoints: Vec<HostResolverEndpointResult>,
    ) -> Self {
        Self {
            result,
            resolve_error_info,
            resolved_addresses,
            alternative_endpoints,
        }
    }
}

/// `FakeNetworkContext`. The methods take `&self`, since the tests share the
/// fake with the prober. The fields that the C++ sets through `set_*` are cells.
#[derive(Default)]
pub struct FakeNetworkContext {
    /// Fake DNS lookup result. Persists across resolutions.
    fake_dns_result: RefCell<Option<DnsResult>>,
    /// Fake DNS lookup results. Each resolution pops the front entry.
    fake_dns_results: RefCell<VecDeque<DnsResult>>,
    /// Provides the UDP socket functionality for tests.
    fake_udp_socket: RefCell<Option<Rc<FakeUdpSocket>>>,
    host_resolution_disconnect: Cell<bool>,
    udp_connection_attempt_disconnect: Cell<bool>,
}

impl FakeNetworkContext {
    /// `FakeNetworkContext()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set_fake_dns_result()`: one result for every resolution.
    pub fn set_fake_dns_result(&self, fake_dns_result: Option<DnsResult>) {
        assert!(self.fake_dns_results.borrow().is_empty());
        *self.fake_dns_result.borrow_mut() = fake_dns_result;
    }

    /// `set_disconnect_during_host_resolution()`.
    pub fn set_disconnect_during_host_resolution(&self, disconnect: bool) {
        self.host_resolution_disconnect.set(disconnect);
    }

    /// `set_disconnect_during_udp_connection_attempt()`.
    pub fn set_disconnect_during_udp_connection_attempt(&self, disconnect: bool) {
        self.udp_connection_attempt_disconnect.set(disconnect);
    }

    /// `SetUdpConnectCode()`: creates the fake socket, with this connect code.
    pub fn set_udp_connect_code(&self, udp_connect_code: i32) {
        let socket = FakeUdpSocket::new();
        socket.set_udp_connect_code(udp_connect_code);
        *self.fake_udp_socket.borrow_mut() = Some(socket);
    }

    /// `SetUdpSendCode()`.
    pub fn set_udp_send_code(&self, udp_send_code: i32) {
        self.socket().set_udp_send_code(udp_send_code);
    }

    /// `SetDisconnectDuringUdpSendAttempt()`.
    pub fn set_disconnect_during_udp_send_attempt(&self, disconnect: bool) {
        self.socket()
            .set_disconnect_during_udp_send_attempt(disconnect);
    }

    /// `SetUdpOnReceivedCode()`.
    pub fn set_udp_on_received_code(&self, udp_on_received_code: i32) {
        self.socket().set_udp_on_received_code(udp_on_received_code);
    }

    /// `SetUdpOnReceivedData()`.
    pub fn set_udp_on_received_data(&self, udp_on_received_data: &[u8]) {
        self.socket().set_udp_on_received_data(udp_on_received_data);
    }

    /// `SetDisconnectDuringUdpReceiveAttempt()`.
    pub fn set_disconnect_during_udp_receive_attempt(&self, disconnect: bool) {
        self.socket()
            .set_disconnect_during_udp_receive_attempt(disconnect);
    }

    /// `SetTaskEnvironmentForTesting()`: the clock that the delays move.
    pub fn set_task_environment_for_testing(&self, queue: TaskQueue) {
        self.socket().set_task_environment_for_testing(queue);
    }

    /// `SetUdpConnectionDelay()`.
    pub fn set_udp_connection_delay(&self, connection_delay: TimeDelta) {
        self.socket().set_udp_connection_delay(connection_delay);
    }

    /// `SetUdpSendDelay()`.
    pub fn set_udp_send_delay(&self, send_delay: TimeDelta) {
        self.socket().set_udp_send_delay(send_delay);
    }

    /// `SetUdpReceiveDelay()`.
    pub fn set_udp_receive_delay(&self, receive_delay: TimeDelta) {
        self.socket().set_udp_receive_delay(receive_delay);
    }

    /// The fake socket. The C++ `CHECK`s that it exists.
    fn socket(&self) -> Rc<FakeUdpSocket> {
        self.fake_udp_socket
            .borrow()
            .clone()
            .expect("SetUdpConnectCode must be called first")
    }
}

impl NetworkContext for FakeNetworkContext {
    fn resolve_host(
        &self,
        _host: HostResolverHost,
        _network_anonymization_key: NetworkAnonymizationKey,
        _optional_parameters: Option<ResolveHostParameters>,
        response_client: PendingRemote<dyn ResolveHostClient>,
    ) {
        if self.host_resolution_disconnect.get() {
            drop(response_client);
            return;
        }
        let client = response_client.bind();
        let dns = match self.fake_dns_result.borrow().as_ref() {
            Some(result) => result.clone(),
            None => self
                .fake_dns_results
                .borrow_mut()
                .pop_front()
                .expect("a fake DNS result must be set"),
        };
        client.call(move |client| {
            client.on_complete(
                dns.result,
                dns.resolve_error_info,
                dns.resolved_addresses,
                dns.alternative_endpoints,
            );
        });
    }

    fn create_udp_socket(
        &self,
        receiver: PendingReceiver<dyn UDPSocket>,
        listener: Option<PendingRemote<dyn UDPSocketListener>>,
    ) {
        if self.udp_connection_attempt_disconnect.get() {
            drop(receiver);
            drop(listener);
            return;
        }
        // The C++ fake never sets its own connect code, so it is always OK here.
        // The socket's connect code decides the result of the connection.
        let socket = self.socket();
        socket.bind_receiver(receiver);
        socket.bind_remote(listener);
    }

    fn set_client(
        &self,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::network_context_client::NetworkContextClient>,
    ) {
        fake_unused("set_client")
    }
    fn create_socket_factory(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::socket_factory::SocketFactory,
        >,
    ) {
        fake_unused("create_socket_factory")
    }
    fn create_url_loader_factory(
        &self,
        _url_loader_factory: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory>,
        _params: URLLoaderFactoryParams,
    ) {
        fake_unused("create_url_loader_factory")
    }
    fn reset_url_loader_factories(&self) {
        fake_unused("reset_url_loader_factories")
    }
    fn cancel_keepalive_requests(
        &self,
        _tokens: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("cancel_keepalive_requests")
    }
    fn get_via_oblivious_http(
        &self,
        _request: chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpRequest,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpClient>,
    ) {
        fake_unused("get_via_oblivious_http")
    }
    fn get_cookie_manager(
        &self,
        _cookie_manager: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::cookie_manager::CookieManager,
        >,
    ) {
        fake_unused("get_cookie_manager")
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
        fake_unused("get_restricted_cookie_manager")
    }
    fn get_restricted_device_bound_session_manager(
        &self,
        _manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_device_bound_sessions::RestrictedDeviceBoundSessionManager>,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
    ) {
        fake_unused("get_restricted_device_bound_session_manager")
    }
    fn get_trust_token_query_answerer(
        &self,
        _trust_token_query_answerer: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenQueryAnswerer>,
        _top_frame_origin: chromium_mojom::url::mojom::origin::Origin,
    ) {
        fake_unused("get_trust_token_query_answerer")
    }
    fn clear_trust_token_data(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_trust_token_data")
    }
    fn clear_trust_token_session_only_data(&self, _callback: Box<dyn FnOnce(bool)>) {
        fake_unused("clear_trust_token_session_only_data")
    }
    fn get_stored_trust_token_counts(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::trust_tokens::StoredTrustTokensForIssuer>)>,
    ) {
        fake_unused("get_stored_trust_token_counts")
    }
    fn get_private_state_token_redemption_records(
        &self,
        _callback: Box<dyn FnOnce(BTreeMap<chromium_mojom::url::mojom::origin::Origin, Vec<chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord>>)>,
    ) {
        fake_unused("get_private_state_token_redemption_records")
    }
    fn delete_stored_trust_tokens(
        &self,
        _issuer: chromium_mojom::url::mojom::origin::Origin,
        _callback: Box<dyn FnOnce(chromium_mojom::services::network::public::mojom::trust_tokens::DeleteStoredTrustTokensStatus)>,
    ) {
        fake_unused("delete_stored_trust_tokens")
    }
    fn set_block_trust_tokens(&self, _block: bool) {
        fake_unused("set_block_trust_tokens")
    }
    fn clear_networking_history_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_networking_history_between")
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
        fake_unused("clear_http_cache")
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
        fake_unused("clear_http_cache_logically")
    }
    fn compute_http_cache_size(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(bool, i64)>,
    ) {
        fake_unused("compute_http_cache_size")
    }
    fn notify_browser_idle(&self) {
        fake_unused("notify_browser_idle")
    }
    fn notify_external_cache_hit(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _http_method: String,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _include_credentials: bool,
    ) {
        fake_unused("notify_external_cache_hit")
    }
    fn clear_host_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_host_cache")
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
        fake_unused("clear_http_auth_cache")
    }
    fn clear_cors_preflight_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_cors_preflight_cache")
    }
    fn clear_reporting_cache_reports(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_reporting_cache_reports")
    }
    fn clear_reporting_cache_clients(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_reporting_cache_clients")
    }
    fn clear_network_error_logging(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_network_error_logging")
    }
    fn clear_domain_reliability(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _mode: NetworkContext_DomainReliabilityClearMode,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_domain_reliability")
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
        fake_unused("clear_shared_dictionary_cache")
    }
    fn clear_shared_dictionary_cache_for_isolation_key(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("clear_shared_dictionary_cache_for_isolation_key")
    }
    fn clear_shared_dictionary_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("clear_shared_dictionary_session_only_data")
    }
    fn clear_device_bound_sessions_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("clear_device_bound_sessions_session_only_data")
    }
    fn register_http_cache_client(
        &self,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _shared_http_cache_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::shared_http_cache_client::SharedHttpCacheClientFactory>,
    ) {
        fake_unused("register_http_cache_client")
    }
    fn set_document_reporting_endpoints(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _endpoints: BTreeMap<String, String>,
    ) {
        fake_unused("set_document_reporting_endpoints")
    }
    fn send_reports_and_remove_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        fake_unused("send_reports_and_remove_source")
    }
    fn send_reports_for_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        fake_unused("send_reports_for_source")
    }
    fn queue_report(
        &self,
        _report_type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _reporting_source: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _body: chromium_base::value::Dict,
    ) {
        fake_unused("queue_report")
    }
    fn queue_enterprise_report(
        &self,
        _report_type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _body: chromium_base::value::Dict,
    ) {
        fake_unused("queue_enterprise_report")
    }
    fn queue_signed_exchange_report(
        &self,
        _report: SignedExchangeReport,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        fake_unused("queue_signed_exchange_report")
    }
    fn close_all_connections(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("close_all_connections")
    }
    fn close_idle_connections(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("close_idle_connections")
    }
    fn set_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _conditions: Vec<MatchedNetworkConditions>,
        _block_p2p: bool,
    ) {
        fake_unused("set_network_conditions")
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
        fake_unused("set_socket_layer_network_conditions")
    }
    fn clear_socket_layer_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        fake_unused("clear_socket_layer_network_conditions")
    }
    fn set_accept_language(&self, _new_accept_language: String) {
        fake_unused("set_accept_language")
    }
    fn set_enable_referrers(&self, _enable_referrers: bool) {
        fake_unused("set_enable_referrers")
    }
    fn set_ct_policy(
        &self,
        _ct_policy: chromium_mojom::services::network::public::mojom::ct_policy::CTPolicy,
    ) {
        fake_unused("set_ct_policy")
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
        fake_unused("create_restricted_udp_socket")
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
        fake_unused("create_tcp_server_socket")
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
        fake_unused("create_tcp_connected_socket")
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
        fake_unused("create_tcp_bound_socket")
    }
    fn create_proxy_resolving_socket_factory(
        &self,
        _factory: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::proxy_resolving_socket::ProxyResolvingSocketFactory>,
    ) {
        fake_unused("create_proxy_resolving_socket_factory")
    }
    fn look_up_proxy_for_url(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _proxy_lookup_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::proxy_lookup_client::ProxyLookupClient>,
    ) {
        fake_unused("look_up_proxy_for_url")
    }
    fn force_reload_proxy_config(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("force_reload_proxy_config")
    }
    fn clear_bad_proxies_cache(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("clear_bad_proxies_cache")
    }
    fn get_proxy_settings(&self, _callback: Box<dyn FnOnce(chromium_base::value::Dict)>) {
        fake_unused("get_proxy_settings")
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
        fake_unused("create_web_socket")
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
        fake_unused("create_web_transport")
    }
    fn create_net_log_exporter(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::net_log::NetLogExporter,
        >,
    ) {
        fake_unused("create_net_log_exporter")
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
        fake_unused("preconnect_sockets")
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
        fake_unused("create_p2_p_socket_manager")
    }
    fn create_mdns_responder(
        &self,
        _responder_receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder,
        >,
    ) {
        fake_unused("create_mdns_responder")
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
        fake_unused("create_host_resolver")
    }
    fn verify_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        fake_unused("verify_cert")
    }
    fn verify_cert_for_signed_exchange(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        fake_unused("verify_cert_for_signed_exchange")
    }
    fn verify2_qwac_cert_binding(
        &self,
        _binding: String,
        _hostname: String,
        _tls_certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _callback: Box<dyn FnOnce(Option<chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate>)>,
    ) {
        fake_unused("verify2_qwac_cert_binding")
    }
    fn add_hsts(
        &self,
        _host: String,
        _expiry: chromium_base::time::Time,
        _include_subdomains: bool,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("add_hsts")
    }
    fn is_hsts_active_for_host(
        &self,
        _host: String,
        _is_top_level_nav: bool,
        _callback: Box<dyn FnOnce(bool)>,
    ) {
        fake_unused("is_hsts_active_for_host")
    }
    fn get_hsts_state(
        &self,
        _domain: String,
        _callback: Box<dyn FnOnce(chromium_base::value::Dict)>,
    ) {
        fake_unused("get_hsts_state")
    }
    fn set_cors_origin_access_lists_for_origin(
        &self,
        _source_origin: chromium_mojom::url::mojom::origin::Origin,
        _allow_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _block_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("set_cors_origin_access_lists_for_origin")
    }
    fn delete_dynamic_data_for_host(&self, _host: String, _callback: Box<dyn FnOnce(bool)>) {
        fake_unused("delete_dynamic_data_for_host")
    }
    fn set_split_auth_cache_by_network_anonymization_key(
        &self,
        _split_auth_cache_by_network_anonymization_key: bool,
    ) {
        fake_unused("set_split_auth_cache_by_network_anonymization_key")
    }
    fn save_http_auth_cache_proxy_entries(
        &self,
        _callback: Box<
            dyn FnOnce(
                chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            ),
        >,
    ) {
        fake_unused("save_http_auth_cache_proxy_entries")
    }
    fn load_http_auth_cache_proxy_entries(
        &self,
        _cache_key: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("load_http_auth_cache_proxy_entries")
    }
    fn add_auth_cache_entry(
        &self,
        _challenge: chromium_mojom::services::network::public::mojom::auth::AuthChallengeInfo,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _credentials: chromium_mojom::services::network::public::mojom::auth::AuthCredentials,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("add_auth_cache_entry")
    }
    fn set_cors_non_wildcard_request_headers_support(&self, _value: bool) {
        fake_unused("set_cors_non_wildcard_request_headers_support")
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
        fake_unused("lookup_proxy_auth_credentials")
    }
    fn reinitialize_key_pinning_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("reinitialize_key_pinning_for_testing")
    }
    fn verify_certificate_for_testing(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _hostname: String,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        fake_unused("verify_certificate_for_testing")
    }
    fn get_trust_anchor_i_ds_for_testing(&self, _callback: Box<dyn FnOnce(Vec<Vec<u8>>)>) {
        fake_unused("get_trust_anchor_i_ds_for_testing")
    }
    fn add_domain_reliability_context_for_testing(
        &self,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _upload_url: chromium_mojom::url::mojom::url::Url,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("add_domain_reliability_context_for_testing")
    }
    fn force_domain_reliability_uploads_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        fake_unused("force_domain_reliability_uploads_for_testing")
    }
    fn set_sct_auditing_mode(&self, _mode: SCTAuditingMode) {
        fake_unused("set_sct_auditing_mode")
    }
    fn add_reporting_api_observer(
        &self,
        _observer: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::reporting_service::ReportingApiObserver>,
    ) {
        fake_unused("add_reporting_api_observer")
    }
    fn get_shared_dictionary_usage_info(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::shared_dictionary_usage_info::SharedDictionaryUsageInfo>)>,
    ) {
        fake_unused("get_shared_dictionary_usage_info")
    }
    fn get_shared_dictionary_info(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce(Vec<SharedDictionaryInfo>)>,
    ) {
        fake_unused("get_shared_dictionary_info")
    }
    fn get_shared_dictionary_origins_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::url::mojom::origin::Origin>)>,
    ) {
        fake_unused("get_shared_dictionary_origins_between")
    }
    fn set_shared_dictionary_cache_max_size(
        &self,
        _cache_max_size: Option<chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize>,
    ) {
        fake_unused("set_shared_dictionary_cache_max_size")
    }
    fn preload_shared_dictionary_info_for_document(
        &self,
        _urls: Vec<chromium_mojom::url::mojom::url::Url>,
        _preload_handle: bindings::PendingReceiver<dyn PreloadedSharedDictionaryInfoHandle>,
    ) {
        fake_unused("preload_shared_dictionary_info_for_document")
    }
    fn has_preloaded_shared_dictionary_info_for_testing(&self, _callback: Box<dyn FnOnce(bool)>) {
        fake_unused("has_preloaded_shared_dictionary_info_for_testing")
    }
    fn flush_cached_client_cert_if_needed(
        &self,
        _host: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _certificate: Option<
            chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        >,
    ) {
        fake_unused("flush_cached_client_cert_if_needed")
    }
    fn flush_matching_cached_client_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
    ) {
        fake_unused("flush_matching_cached_client_cert")
    }
    fn flush_client_cert_cache(&self) {
        fake_unused("flush_client_cert_cache")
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
        fake_unused("clear_client_cert_cache")
    }
    fn restrict_network_for_ids(
        &self,
        _ids_to_patterns: Vec<IdAndAllowlistedPatterns>,
        _callback: Box<dyn FnOnce()>,
    ) {
        fake_unused("restrict_network_for_ids")
    }
    fn clear_network_restrictions(
        &self,
        _network_restrictions_ids: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
    ) {
        fake_unused("clear_network_restrictions")
    }
    fn prefetch(
        &self,
        _request_id: i32,
        _options: u32,
        _request: chromium_mojom::services::network::public::mojom::url_request::URLRequest,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        fake_unused("prefetch")
    }
    fn get_device_bound_session_manager(
        &self,
        _device_bound_session_manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionManager>,
    ) {
        fake_unused("get_device_bound_session_manager")
    }
    fn add_quic_hints(
        &self,
        _origins: Vec<chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort>,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        fake_unused("add_quic_hints")
    }
    fn add_wildcard_quic_hints(&self, _hints: Vec<WildcardQuicHint>) {
        fake_unused("add_wildcard_quic_hints")
    }
    fn set_try_quic_by_default(&self, _enable: bool) {
        fake_unused("set_try_quic_by_default")
    }
    fn set_variations_headers(
        &self,
        _variations_headers: Option<
            chromium_mojom::components::variations::variations::VariationsHeaders,
        >,
    ) {
        fake_unused("set_variations_headers")
    }
    fn clone(&self, _receiver: bindings::PendingReceiver<dyn NetworkContext>) {
        fake_unused("clone")
    }
}
