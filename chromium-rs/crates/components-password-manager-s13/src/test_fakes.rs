// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of this crate: a sequenced task runner that runs its
//! tasks in `run_until_idle()`, a password store that records the calls made
//! on it, a smart bubble statistics store, a network context that answers
//! the HSTS query, and a `FormFetcherClient`.
//!
//! The traits have methods that the tests of this crate never call. Those
//! panic when they are called, so a test that reaches them fails.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::network_context::*;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService as StoreSyncService,
};
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use net_http_s4::external::SequencedTaskRunner;
use url_s2::gurl::GURL;

use components_autofill_s14::save_password_progress_logger::StringId;
use components_password_manager_s4::browser::password_form::Store;

use crate::form_fetcher_impl::{FormFetcherClient, FormFetcherLogger};

/// The call of a fake that the tests of this crate never make.
pub(crate) fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

// Task runner.

/// A sequenced task runner that keeps its tasks until `run_until_idle()`.
#[derive(Default)]
pub(crate) struct FakeTaskRunner {
    tasks: RefCell<VecDeque<OnceClosure>>,
}

impl SequencedTaskRunner for FakeTaskRunner {
    fn post_task(&self, task: OnceClosure) {
        self.tasks.borrow_mut().push_back(task);
    }
}

impl FakeTaskRunner {
    /// Runs the posted tasks, including the ones that they post, until none is
    /// left. The borrow of the queue ends before each task runs.
    pub(crate) fn run_until_idle(&self) {
        loop {
            let task = self.tasks.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

// Network context.

/// The answer of `is_hsts_active_for_host`.
#[derive(Clone, Copy)]
pub(crate) enum Reply {
    /// Answers with this value.
    Answer(bool),
}

/// A `NetworkContext` that answers only `is_hsts_active_for_host`.
pub(crate) struct FakeNetworkContext {
    pub(crate) reply: Reply,
    /// The hosts that `is_hsts_active_for_host` was called with.
    pub(crate) hosts: RefCell<Vec<(String, bool)>>,
}

impl FakeNetworkContext {
    pub(crate) fn new(reply: Reply) -> Self {
        Self {
            reply,
            hosts: RefCell::new(Vec::new()),
        }
    }
}

impl NetworkContext for FakeNetworkContext {
    fn set_client(
        &self,
        _client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::network_context_client::NetworkContextClient>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_socket_factory(
        &self,
        _receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::socket_factory::SocketFactory,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_url_loader_factory(
        &self,
        _url_loader_factory: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory>,
        _params: URLLoaderFactoryParams,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn reset_url_loader_factories(&self) {
        panic!("not used by the form fetcher tests")
    }
    fn cancel_keepalive_requests(
        &self,
        _tokens: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_via_oblivious_http(
        &self,
        _request: chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpRequest,
        _client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpClient>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_cookie_manager(
        &self,
        _cookie_manager: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::cookie_manager::CookieManager,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_restricted_cookie_manager(
        &self,
        _restricted_cookie_manager: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_cookie_manager::RestrictedCookieManager>,
        _role: chromium_mojom::services::network::public::mojom::restricted_cookie_manager::RestrictedCookieManagerRole,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _cookie_setting_overrides: chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides,
        _devtools_cookie_setting_overrides: chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides,
        _prefer_bound_cookie_context: bool,
        _is_storage_access_potentially_allowed: bool,
        _cookie_observer: Option<chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessObserver>>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_restricted_device_bound_session_manager(
        &self,
        _manager: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_device_bound_sessions::RestrictedDeviceBoundSessionManager>,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_trust_token_query_answerer(
        &self,
        _trust_token_query_answerer: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenQueryAnswerer>,
        _top_frame_origin: chromium_mojom::url::mojom::origin::Origin,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_trust_token_data(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_trust_token_session_only_data(&self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("not used by the form fetcher tests")
    }
    fn get_stored_trust_token_counts(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::trust_tokens::StoredTrustTokensForIssuer>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_private_state_token_redemption_records(
        &self,
        _callback: Box<dyn FnOnce(BTreeMap<chromium_mojom::url::mojom::origin::Origin, Vec<chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord>>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn delete_stored_trust_tokens(
        &self,
        _issuer: chromium_mojom::url::mojom::origin::Origin,
        _callback: Box<dyn FnOnce(chromium_mojom::services::network::public::mojom::trust_tokens::DeleteStoredTrustTokensStatus)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_block_trust_tokens(&self, _block: bool) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_networking_history_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn compute_http_cache_size(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(bool, i64)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn notify_browser_idle(&self) {
        panic!("not used by the form fetcher tests")
    }
    fn notify_external_cache_hit(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _http_method: String,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _include_credentials: bool,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_host_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn clear_cors_preflight_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_reporting_cache_reports(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_reporting_cache_clients(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_network_error_logging(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_domain_reliability(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _mode: NetworkContext_DomainReliabilityClearMode,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn clear_shared_dictionary_cache_for_isolation_key(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_shared_dictionary_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_device_bound_sessions_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn register_http_cache_client(
        &self,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _shared_http_cache_client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::shared_http_cache_client::SharedHttpCacheClientFactory>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_document_reporting_endpoints(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _endpoints: BTreeMap<String, String>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn send_reports_and_remove_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn send_reports_for_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn queue_enterprise_report(
        &self,
        _type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _body: chromium_base::value::Dict,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn queue_signed_exchange_report(
        &self,
        _report: SignedExchangeReport,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn close_all_connections(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn close_idle_connections(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn set_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _conditions: Vec<MatchedNetworkConditions>,
        _block_p2p: bool,
    ) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn clear_socket_layer_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_accept_language(&self, _new_accept_language: String) {
        panic!("not used by the form fetcher tests")
    }
    fn set_enable_referrers(&self, _enable_referrers: bool) {
        panic!("not used by the form fetcher tests")
    }
    fn set_ct_policy(
        &self,
        _ct_policy: chromium_mojom::services::network::public::mojom::ct_policy::CTPolicy,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_udp_socket(
        &self,
        _receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::udp_socket::UDPSocket,
        >,
        _listener: Option<
            chromium_mojom::bindings::PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::udp_socket::UDPSocketListener,
            >,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_restricted_udp_socket(
        &self,
        _addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _mode: chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocketMode,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _params: Option<chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocketParams>,
        _receiver: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocket>,
        _listener: Option<
            chromium_mojom::bindings::PendingRemote<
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
        panic!("not used by the form fetcher tests")
    }
    fn create_tcp_server_socket(
        &self,
        _local_addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _options: chromium_mojom::services::network::public::mojom::tcp_socket::TCPServerSocketOptions,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _socket: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPServerSocket,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
            ),
        >,
    ) {
        panic!("not used by the form fetcher tests")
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
        _socket: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPConnectedSocket,
        >,
        _observer: Option<
            chromium_mojom::bindings::PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::tcp_socket::SocketObserver,
            >,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
                Option<chromium_mojom::bindings::DataPipeConsumer>,
                Option<chromium_mojom::bindings::DataPipeProducer>,
            ),
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_tcp_bound_socket(
        &self,
        _local_addr: chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _socket: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::tcp_socket::TCPBoundSocket,
        >,
        _callback: Box<
            dyn FnOnce(
                i32,
                Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
            ),
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_proxy_resolving_socket_factory(
        &self,
        _factory: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::proxy_resolving_socket::ProxyResolvingSocketFactory>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn look_up_proxy_for_url(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _proxy_lookup_client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::proxy_lookup_client::ProxyLookupClient>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn force_reload_proxy_config(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_bad_proxies_cache(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn get_proxy_settings(&self, _callback: Box<dyn FnOnce(chromium_base::value::Dict)>) {
        panic!("not used by the form fetcher tests")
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
        _handshake_client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::websocket::WebSocketHandshakeClient>,
        _url_loader_network_observer: Option<chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver>>,
        _auth_handler: Option<chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::websocket::WebSocketAuthenticationHandler>>,
        _header_client: Option<chromium_mojom::bindings::PendingRemote<dyn TrustedHeaderClient>>,
        _throttling_profile_id: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _target_address_space: chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace,
        _target_network: Option<i64>,
    ) {
        panic!("not used by the form fetcher tests")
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
        _handshake_client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::web_transport::WebTransportHandshakeClient>,
        _url_loader_network_observer: Option<chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver>>,
        _client_security_state: chromium_mojom::services::network::public::mojom::client_security_state::ClientSecurityState,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_net_log_exporter(
        &self,
        _receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::net_log::NetLogExporter,
        >,
    ) {
        panic!("not used by the form fetcher tests")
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
        _observer_client: Option<chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::connection_change_observer_client::ConnectionChangeObserverClient>>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_p2_p_socket_manager(
        &self,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _devtools_token: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _client: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::p2p_trusted::P2PTrustedSocketManagerClient>,
        _trusted_socket_manager: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::p2p_trusted::P2PTrustedSocketManager>,
        _socket_manager: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::p2p::P2PSocketManager,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_mdns_responder(
        &self,
        _responder_receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn resolve_host(
        &self,
        _host: chromium_mojom::services::network::public::mojom::host_resolver::HostResolverHost,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _optional_parameters: Option<
            chromium_mojom::services::network::public::mojom::host_resolver::ResolveHostParameters,
        >,
        _response_client: chromium_mojom::bindings::PendingRemote<
            dyn chromium_mojom::services::network::public::mojom::host_resolver::ResolveHostClient,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn create_host_resolver(
        &self,
        _config_overrides: Option<
            chromium_mojom::services::network::public::mojom::host_resolver::DnsConfigOverrides,
        >,
        _host_resolver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::host_resolver::HostResolver,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn verify_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn verify_cert_for_signed_exchange(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn verify2_qwac_cert_binding(
        &self,
        _binding: String,
        _hostname: String,
        _tls_certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _callback: Box<dyn FnOnce(Option<chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn add_hsts(
        &self,
        _host: String,
        _expiry: chromium_base::time::Time,
        _include_subdomains: bool,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_hsts_state(
        &self,
        _domain: String,
        _callback: Box<dyn FnOnce(chromium_base::value::Dict)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_cors_origin_access_lists_for_origin(
        &self,
        _source_origin: chromium_mojom::url::mojom::origin::Origin,
        _allow_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _block_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn delete_dynamic_data_for_host(&self, _host: String, _callback: Box<dyn FnOnce(bool)>) {
        panic!("not used by the form fetcher tests")
    }
    fn set_split_auth_cache_by_network_anonymization_key(
        &self,
        _split_auth_cache_by_network_anonymization_key: bool,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn save_http_auth_cache_proxy_entries(
        &self,
        _callback: Box<
            dyn FnOnce(
                chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            ),
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn load_http_auth_cache_proxy_entries(
        &self,
        _cache_key: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn add_auth_cache_entry(
        &self,
        _challenge: chromium_mojom::services::network::public::mojom::auth::AuthChallengeInfo,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _credentials: chromium_mojom::services::network::public::mojom::auth::AuthCredentials,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_cors_non_wildcard_request_headers_support(&self, _value: bool) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn reinitialize_key_pinning_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn verify_certificate_for_testing(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _hostname: String,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_trust_anchor_i_ds_for_testing(&self, _callback: Box<dyn FnOnce(Vec<Vec<u8>>)>) {
        panic!("not used by the form fetcher tests")
    }
    fn add_domain_reliability_context_for_testing(
        &self,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _upload_url: chromium_mojom::url::mojom::url::Url,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn force_domain_reliability_uploads_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        panic!("not used by the form fetcher tests")
    }
    fn set_sct_auditing_mode(&self, _mode: SCTAuditingMode) {
        panic!("not used by the form fetcher tests")
    }
    fn add_reporting_api_observer(
        &self,
        _observer: chromium_mojom::bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::reporting_service::ReportingApiObserver>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_shared_dictionary_usage_info(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::shared_dictionary_usage_info::SharedDictionaryUsageInfo>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_shared_dictionary_info(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce(Vec<SharedDictionaryInfo>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_shared_dictionary_origins_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::url::mojom::origin::Origin>)>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn set_shared_dictionary_cache_max_size(
        &self,
        _cache_max_size: Option<chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn preload_shared_dictionary_info_for_document(
        &self,
        _urls: Vec<chromium_mojom::url::mojom::url::Url>,
        _preload_handle: chromium_mojom::bindings::PendingReceiver<
            dyn PreloadedSharedDictionaryInfoHandle,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn has_preloaded_shared_dictionary_info_for_testing(&self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("not used by the form fetcher tests")
    }
    fn flush_cached_client_cert_if_needed(
        &self,
        _host: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _certificate: Option<
            chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn flush_matching_cached_client_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn flush_client_cert_cache(&self) {
        panic!("not used by the form fetcher tests")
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
        panic!("not used by the form fetcher tests")
    }
    fn restrict_network_for_ids(
        &self,
        _ids_to_patterns: Vec<IdAndAllowlistedPatterns>,
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clear_network_restrictions(
        &self,
        _network_restrictions_ids: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn prefetch(
        &self,
        _request_id: i32,
        _options: u32,
        _request: chromium_mojom::services::network::public::mojom::url_request::URLRequest,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn get_device_bound_session_manager(
        &self,
        _device_bound_session_manager: chromium_mojom::bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionManager>,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn add_quic_hints(
        &self,
        _origins: Vec<chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort>,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn add_wildcard_quic_hints(&self, _hints: Vec<WildcardQuicHint>) {
        panic!("not used by the form fetcher tests")
    }
    fn set_try_quic_by_default(&self, _enable: bool) {
        panic!("not used by the form fetcher tests")
    }
    fn set_variations_headers(
        &self,
        _variations_headers: Option<
            chromium_mojom::components::variations::variations::VariationsHeaders,
        >,
    ) {
        panic!("not used by the form fetcher tests")
    }
    fn clone(&self, _receiver: chromium_mojom::bindings::PendingReceiver<dyn NetworkContext>) {
        panic!("not used by the form fetcher tests")
    }

    fn is_hsts_active_for_host(
        &self,
        host: String,
        is_top_level_nav: bool,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.hosts.borrow_mut().push((host, is_top_level_nav));
        match self.reply {
            Reply::Answer(answer) => callback(answer),
        }
    }
}

// Smart bubble statistics.

/// The statistics store of a password store. It records the `GetSiteStats()`
/// requests, and the tests answer them.
#[derive(Default)]
pub(crate) struct FakeSmartBubbleStatsStore {
    /// The origin and the consumer of each `get_site_stats()` request.
    pub(crate) site_stats_requests: Vec<(GURL, Weak<dyn PasswordStoreConsumer>)>,
    /// The origin of each `remove_site_stats()` call.
    pub(crate) removed_site_stats: Vec<GURL>,
}

impl SmartBubbleStatsStore<dyn PasswordStoreConsumer> for FakeSmartBubbleStatsStore {
    fn add_site_stats(&mut self, _stats: &InteractionsStats) {
        not_used("add_site_stats")
    }

    fn remove_site_stats(&mut self, origin_domain: &GURL) {
        self.removed_site_stats.push(origin_domain.clone());
    }

    fn get_site_stats(&mut self, origin_domain: &GURL, consumer: Weak<dyn PasswordStoreConsumer>) {
        self.site_stats_requests
            .push((origin_domain.clone(), consumer));
    }

    fn remove_statistics_by_origin_and_time(
        &mut self,
        _origin_filter: Option<&dyn Fn(&GURL) -> bool>,
        _delete_begin: Time,
        _delete_end: Time,
        _completion: Option<Box<dyn FnOnce()>>,
    ) {
        not_used("remove_statistics_by_origin_and_time")
    }
}

// Password store.

/// A password store that records the calls that the tests check. `GetLogins()`
/// does not reply: the tests deliver the replies themselves, through the
/// consumer that was recorded.
#[derive(Default)]
pub(crate) struct FakeStore {
    /// The digest and the consumer of each `GetLogins()` call.
    pub(crate) get_logins_calls:
        RefCell<Vec<(PasswordFormDigest, Weak<dyn PasswordStoreConsumer>)>>,
    /// The credentials of each `AddLogin()` call.
    pub(crate) add_login_calls: RefCell<Vec<StoredCredential>>,
    /// The credentials of each `UpdateLogin()` call.
    pub(crate) update_login_calls: RefCell<Vec<StoredCredential>>,
    /// The credentials of each `RemoveLogin()` call.
    pub(crate) remove_login_calls: RefCell<Vec<StoredCredential>>,
    pub(crate) smart_bubble_stats: Rc<RefCell<FakeSmartBubbleStatsStore>>,
    /// When set, `update_logins()` keeps its completion instead of running it.
    pub(crate) hold_updates: Cell<bool>,
    /// The completions of the held `update_logins()` calls.
    pub(crate) held_update_completions: RefCell<Vec<OnceClosure>>,
}

impl KeyedService for FakeStore {}

impl FakeStore {
    /// The consumer of the newest `GetLogins()` call for `digest`, if any.
    pub(crate) fn newest_consumer_for(
        &self,
        digest: &PasswordFormDigest,
    ) -> Option<Weak<dyn PasswordStoreConsumer>> {
        self.get_logins_calls
            .borrow()
            .iter()
            .rev()
            .find(|(called, _)| called == digest)
            .map(|(_, consumer)| consumer.clone())
    }

    /// The number of `GetLogins()` calls for `digest`.
    pub(crate) fn get_logins_count_for(&self, digest: &PasswordFormDigest) -> usize {
        self.get_logins_calls
            .borrow()
            .iter()
            .filter(|(called, _)| called == digest)
            .count()
    }
}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        not_used("get_error")
    }

    fn add_login(&self, form: StoredCredential, _completion: OnceClosure) {
        self.add_login_calls.borrow_mut().push(form);
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, form: StoredCredential, _completion: OnceClosure) {
        self.update_login_calls.borrow_mut().push(form);
    }

    fn update_logins(&self, forms: Vec<StoredCredential>, completion: OnceClosure) {
        self.update_login_calls.borrow_mut().extend(forms);
        if self.hold_updates.get() {
            self.held_update_completions.borrow_mut().push(completion);
        } else {
            completion();
        }
    }

    fn update_login_with_primary_key(
        &self,
        _new_form: StoredCredential,
        _old_primary_key: &StoredCredential,
        _completion: OnceClosure,
    ) {
        not_used("update_login_with_primary_key")
    }

    fn remove_login(&self, form: &StoredCredential) {
        self.remove_login_calls
            .borrow_mut()
            .push(clone_stored_credential(form));
    }

    fn remove_logins_created_between(
        &self,
        _delete_begin: Time,
        _delete_end: Time,
        _completion: Option<Box<dyn FnOnce(bool)>>,
    ) {
        not_used("remove_logins_created_between")
    }

    fn disable_auto_sign_in_for_origins(
        &self,
        _origin_filter: &dyn Fn(&GURL) -> bool,
        _completion: Option<OnceClosure>,
    ) {
        not_used("disable_auto_sign_in_for_origins")
    }

    fn unblocklist(&self, _form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
        not_used("unblocklist")
    }

    fn get_logins(&self, form: &PasswordFormDigest, consumer: Weak<dyn PasswordStoreConsumer>) {
        self.get_logins_calls
            .borrow_mut()
            .push((form.clone(), consumer));
    }

    fn get_autofillable_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_autofillable_logins")
    }

    fn get_all_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_all_logins")
    }

    fn get_all_logins_with_affiliation_and_branding_information(
        &self,
        _consumer: Weak<dyn PasswordStoreConsumer>,
    ) {
        not_used("get_all_logins_with_affiliation_and_branding_information")
    }

    fn add_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("add_observer")
    }

    fn remove_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("remove_observer")
    }

    fn get_smart_bubble_stats_store(
        &self,
    ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>> {
        self.smart_bubble_stats.clone()
    }

    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
        not_used("create_sync_controller_delegate")
    }

    fn on_sync_service_initialized(&self, _sync_service: &dyn StoreSyncService) {
        not_used("on_sync_service_initialized")
    }

    fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
        not_used("add_sync_enabled_or_disabled_callback")
    }

    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
        not_used("get_backend_for_testing")
    }
}

// Client.

/// The `FormFetcherClient` of the tests: the stores, the account storage flag,
/// the network context and the task runner.
pub(crate) struct FakeFormFetcherClient {
    pub(crate) profile_store: Option<Rc<FakeStore>>,
    pub(crate) account_store: Option<Rc<FakeStore>>,
    pub(crate) account_storage_active: Cell<bool>,
    pub(crate) network_context: Option<Rc<FakeNetworkContext>>,
    pub(crate) task_runner: Rc<FakeTaskRunner>,
    /// The messages of the logger, when logging is active.
    pub(crate) log_messages: Option<Rc<RefCell<Vec<String>>>>,
}

/// The logger of a [`FakeFormFetcherClient`]. It records each message as text.
pub(crate) struct RecordingLogger {
    pub(crate) messages: Rc<RefCell<Vec<String>>>,
}

impl FormFetcherLogger for RecordingLogger {
    fn log_message(&self, message: StringId) {
        self.messages
            .borrow_mut()
            .push(format!("message {message:?}"));
    }

    fn log_number(&self, label: StringId, number: i32) {
        self.messages
            .borrow_mut()
            .push(format!("number {label:?} {number}"));
    }

    fn log_number_results_for_store(&self, store: Store, count: usize) {
        let name = if store == Store::PROFILE_STORE {
            "profile"
        } else {
            "account"
        };
        self.messages
            .borrow_mut()
            .push(format!("results {name} {count}"));
    }
}

impl FormFetcherClient for FakeFormFetcherClient {
    fn logger(&self) -> Option<Box<dyn FormFetcherLogger + '_>> {
        self.log_messages.as_ref().map(|messages| {
            Box::new(RecordingLogger {
                messages: Rc::clone(messages),
            }) as Box<dyn FormFetcherLogger + '_>
        })
    }

    fn profile_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>> {
        self.profile_store
            .clone()
            .map(|store| store as Rc<dyn PasswordStoreInterface>)
    }

    fn account_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>> {
        self.account_store
            .clone()
            .map(|store| store as Rc<dyn PasswordStoreInterface>)
    }

    fn is_account_storage_active(&self) -> bool {
        self.account_storage_active.get()
    }

    fn network_context(&self) -> Option<Rc<dyn NetworkContext>> {
        self.network_context
            .clone()
            .map(|context| context as Rc<dyn NetworkContext>)
    }

    fn task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
        self.task_runner.clone()
    }
}
