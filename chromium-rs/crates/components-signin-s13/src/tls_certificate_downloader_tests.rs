// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `tls_certificate_downloader_unittest.cc`.
//!
//! The C++ tests use `TestURLLoaderFactory` and `TestNetworkContext`, which
//! no crate has. The fakes here are written for these tests:
//! - [`FakeLoaderFactory`] is the `URLLoaderFactory` that the network context
//!   gives out. It keeps the requests that have no response, as the C++ one
//!   does, and answers the others through the client: a response head, a body
//!   in a data pipe, and the completion status.
//! - [`FakeNetworkContext`] creates that factory. Its methods other than
//!   `create_url_loader_factory` are not used by the downloader, so they panic.
//!
//! The fakes answer through the queue, so the callbacks of the downloader run
//! when the test runs the queue, as they do in C++.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::{
    self, DataPipeProducer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::originating_process_id::OriginatingProcessId;
// The types of the trait's signatures are declared in the module of the trait.
use chromium_mojom::services::network::public::mojom::network_context::*;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::OK;
use services_network_s4::url_loader_completion_status::from_error_code;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::{SimpleURLLoader, SimpleUrlLoaderEnvironment};
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

use crate::tls_certificate_downloader::{PemBundle, TlsCertificateDownloader};

const TCA_PEM: &[u8] = b"-----BEGIN CERTIFICATE-----\ntca\n";
const OAKCT_PEM: &[u8] = b"-----BEGIN CERTIFICATE-----\noakct\n";

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `net::HTTP_NOT_FOUND`.
const HTTP_NOT_FOUND: i32 = 404;

const TCA_URL: &str = "https://www.gstatic.com/tca.pem";
const OAKCT_URL: &str = "https://www.gstatic.com/oakct.pem";

/// A URL loader that never answers. The C++ `TestURLLoader` does nothing either.
struct NoOpLoader;

impl URLLoader for NoOpLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
    }

    fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
}

/// A request that has no response yet.
struct PendingRequest {
    url: GURL,
    load_flags: i32,
    credentials_mode: CredentialsMode,
    client: Remote<dyn URLLoaderClient>,
    _loader: Receiver<dyn URLLoader>,
}

/// A registered response: the HTTP status and the body.
type Response = (i32, Vec<u8>);

/// The `URLLoaderFactory` of the tests. A request with a registered response is
/// answered. Any other request stays pending until its loader is dropped.
struct FakeLoaderFactory {
    queue: TaskQueue,
    /// The responses, by URL: the HTTP status and the body.
    responses: RefCell<BTreeMap<Vec<u8>, Response>>,
    total_requests: Cell<usize>,
    pending: RefCell<Vec<PendingRequest>>,
    /// The loaders of the answered requests. They stay bound, as the loaders
    /// of the C++ test do, so that the downloader sees no connection error.
    answered_loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
}

impl FakeLoaderFactory {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            responses: RefCell::new(BTreeMap::new()),
            total_requests: Cell::new(0),
            pending: RefCell::new(Vec::new()),
            answered_loaders: RefCell::new(Vec::new()),
        }
    }

    /// `AddResponse(url, body, status)`.
    fn add_response(&self, url: &str, body: &[u8], status: i32) {
        self.responses
            .borrow_mut()
            .insert(gurl(url).spec().to_vec(), (status, body.to_vec()));
    }

    /// `total_requests()`: the requests that were started.
    fn total_requests(&self) -> usize {
        self.total_requests.get()
    }

    /// `NumPending()`: the requests that are not answered and whose loader is
    /// still there.
    fn num_pending(&self) -> usize {
        self.prune_pending();
        self.pending.borrow().len()
    }

    /// Drops the pending requests whose loader was dropped.
    fn prune_pending(&self) {
        self.pending
            .borrow_mut()
            .retain(|request| request.client.is_connected());
    }

    /// The requests that are pending, as `(url, load_flags, credentials_mode)`.
    fn pending_requests(&self) -> Vec<(GURL, i32, CredentialsMode)> {
        self.prune_pending();
        self.pending
            .borrow()
            .iter()
            .map(|request| {
                (
                    request.url.clone(),
                    request.load_flags,
                    request.credentials_mode,
                )
            })
            .collect()
    }
}

/// The response head that the fake sends: the status line, in the serialized
/// form, where each line ends with a NUL and the block ends with one more.
fn response_head(status: i32) -> URLResponseHead {
    let mut headers = format!("HTTP/1.1 {status} Status").into_bytes();
    headers.push(0);
    headers.push(0);
    URLResponseHead {
        headers: Some(HttpResponseHeaders { headers }),
        ..Default::default()
    }
}

/// Sends a response through `client`: the head and the body, then OK.
fn respond(client: &Remote<dyn URLLoaderClient>, status: i32, body: Vec<u8>) {
    let head = response_head(status);
    let body_len = body.len() as u64;
    let (producer, consumer) = bindings::data_pipe(body.len().max(1));
    let written = producer.write_all_or_none(&body);
    assert_eq!(written, Ok(true), "the body fits in the pipe");
    // The producer is dropped here, so the body ends with the response.
    drop(producer);
    client.call(move |c| c.on_receive_response(head, Some(consumer), None));
    let now = TimeTicks::default() + TimeDelta::from_millis(1);
    let mut status = from_error_code(OK, now);
    status.decoded_body_length.size = body_len;
    client.call(move |c| c.on_complete(status));
}

impl URLLoaderFactory for FakeLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.total_requests.set(self.total_requests.get() + 1);
        let receiver = loader.bind(Rc::new(NoOpLoader));
        let client = client.bind();
        let url = gurl(&request.url.url);
        let response = self.responses.borrow().get(url.spec()).cloned();
        match response {
            None => self.pending.borrow_mut().push(PendingRequest {
                url,
                load_flags: request.load_flags,
                credentials_mode: request.credentials_mode,
                client,
                _loader: receiver,
            }),
            Some((status, body)) => {
                self.answered_loaders.borrow_mut().push(receiver);
                // The response comes later, as a task, as it does from a network
                // service: the loader has to finish starting the request first.
                self.queue.post(move || respond(&client, status, body));
            }
        }
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        panic!("the downloader never clones its factory");
    }
}

/// The network context of the tests. It creates one factory, which it binds
/// to the receiver that the downloader gives it.
struct FakeNetworkContext {
    factory: Rc<FakeLoaderFactory>,
    create_factory_count: Cell<i32>,
    receivers: RefCell<Vec<Receiver<dyn URLLoaderFactory>>>,
}

impl FakeNetworkContext {
    fn new(factory: Rc<FakeLoaderFactory>) -> Self {
        Self {
            factory,
            create_factory_count: Cell::new(0),
            receivers: RefCell::new(Vec::new()),
        }
    }

    fn create_factory_count(&self) -> i32 {
        self.create_factory_count.get()
    }
}

/// A method of [`NetworkContext`] that the downloader does not call.
fn not_used(method: &str) -> ! {
    panic!("NetworkContext::{method} is not used by the downloader tests");
}

impl NetworkContext for FakeNetworkContext {
    fn create_url_loader_factory(
        &self,
        url_loader_factory: PendingReceiver<dyn URLLoaderFactory>,
        params: URLLoaderFactoryParams,
    ) {
        // The parameters that the C++ fake checks.
        assert!(matches!(
            params.process_id,
            OriginatingProcessId::BrowserProcessId(_)
        ));
        assert!(!params.is_trusted);
        assert!(params.automatically_assign_isolation_info);
        assert!(!params.is_orb_enabled);
        self.create_factory_count
            .set(self.create_factory_count.get() + 1);
        let factory: Rc<dyn URLLoaderFactory> =
            Rc::clone(&self.factory) as Rc<dyn URLLoaderFactory>;
        self.receivers
            .borrow_mut()
            .push(url_loader_factory.bind(factory));
    }

    // The methods below are generated from the trait. The downloader does not
    // call them.
    fn set_client(
        &self,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::network_context_client::NetworkContextClient>,
    ) {
        not_used("set_client")
    }
    fn create_socket_factory(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::socket_factory::SocketFactory,
        >,
    ) {
        not_used("create_socket_factory")
    }
    fn reset_url_loader_factories(&self) {
        not_used("reset_url_loader_factories")
    }
    fn cancel_keepalive_requests(
        &self,
        _tokens: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("cancel_keepalive_requests")
    }
    fn get_via_oblivious_http(
        &self,
        _request: chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpRequest,
        _client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::oblivious_http_request::ObliviousHttpClient>,
    ) {
        not_used("get_via_oblivious_http")
    }
    fn get_cookie_manager(
        &self,
        _cookie_manager: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::cookie_manager::CookieManager,
        >,
    ) {
        not_used("get_cookie_manager")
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
        not_used("get_restricted_cookie_manager")
    }
    fn get_restricted_device_bound_session_manager(
        &self,
        _manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::restricted_device_bound_sessions::RestrictedDeviceBoundSessionManager>,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
    ) {
        not_used("get_restricted_device_bound_session_manager")
    }
    fn get_trust_token_query_answerer(
        &self,
        _trust_token_query_answerer: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenQueryAnswerer>,
        _top_frame_origin: chromium_mojom::url::mojom::origin::Origin,
    ) {
        not_used("get_trust_token_query_answerer")
    }
    fn clear_trust_token_data(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_trust_token_data")
    }
    fn clear_trust_token_session_only_data(&self, _callback: Box<dyn FnOnce(bool)>) {
        not_used("clear_trust_token_session_only_data")
    }
    fn get_stored_trust_token_counts(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::trust_tokens::StoredTrustTokensForIssuer>)>,
    ) {
        not_used("get_stored_trust_token_counts")
    }
    fn get_private_state_token_redemption_records(
        &self,
        _callback: Box<dyn FnOnce(BTreeMap<chromium_mojom::url::mojom::origin::Origin, Vec<chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord>>)>,
    ) {
        not_used("get_private_state_token_redemption_records")
    }
    fn delete_stored_trust_tokens(
        &self,
        _issuer: chromium_mojom::url::mojom::origin::Origin,
        _callback: Box<dyn FnOnce(chromium_mojom::services::network::public::mojom::trust_tokens::DeleteStoredTrustTokensStatus)>,
    ) {
        not_used("delete_stored_trust_tokens")
    }
    fn set_block_trust_tokens(&self, _block: bool) {
        not_used("set_block_trust_tokens")
    }
    fn clear_networking_history_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_networking_history_between")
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
        not_used("clear_http_cache")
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
        not_used("clear_http_cache_logically")
    }
    fn compute_http_cache_size(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(bool, i64)>,
    ) {
        not_used("compute_http_cache_size")
    }
    fn notify_browser_idle(&self) {
        not_used("notify_browser_idle")
    }
    fn notify_external_cache_hit(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _http_method: String,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _include_credentials: bool,
    ) {
        not_used("notify_external_cache_hit")
    }
    fn clear_host_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_host_cache")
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
        not_used("clear_http_auth_cache")
    }
    fn clear_cors_preflight_cache(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_cors_preflight_cache")
    }
    fn clear_reporting_cache_reports(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_reporting_cache_reports")
    }
    fn clear_reporting_cache_clients(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_reporting_cache_clients")
    }
    fn clear_network_error_logging(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_network_error_logging")
    }
    fn clear_domain_reliability(
        &self,
        _filter: Option<
            chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter,
        >,
        _mode: NetworkContext_DomainReliabilityClearMode,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_domain_reliability")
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
        not_used("clear_shared_dictionary_cache")
    }
    fn clear_shared_dictionary_cache_for_isolation_key(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("clear_shared_dictionary_cache_for_isolation_key")
    }
    fn clear_shared_dictionary_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        not_used("clear_shared_dictionary_session_only_data")
    }
    fn clear_device_bound_sessions_session_only_data(&self, _callback: Box<dyn FnOnce()>) {
        not_used("clear_device_bound_sessions_session_only_data")
    }
    fn register_http_cache_client(
        &self,
        _key: chromium_mojom::services::network::public::mojom::network_isolation_key::NetworkIsolationKey,
        _shared_http_cache_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::shared_http_cache_client::SharedHttpCacheClientFactory>,
    ) {
        not_used("register_http_cache_client")
    }
    fn set_document_reporting_endpoints(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _isolation_info: chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo,
        _endpoints: BTreeMap<String, String>,
    ) {
        not_used("set_document_reporting_endpoints")
    }
    fn send_reports_and_remove_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        not_used("send_reports_and_remove_source")
    }
    fn send_reports_for_source(
        &self,
        _reporting_source: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        not_used("send_reports_for_source")
    }
    fn queue_report(
        &self,
        r#_type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _reporting_source: Option<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _body: chromium_base::value::Dict,
    ) {
        not_used("queue_report")
    }
    fn queue_enterprise_report(
        &self,
        r#_type: String,
        _group: String,
        _url: chromium_mojom::url::mojom::url::Url,
        _body: chromium_base::value::Dict,
    ) {
        not_used("queue_enterprise_report")
    }
    fn queue_signed_exchange_report(
        &self,
        _report: SignedExchangeReport,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        not_used("queue_signed_exchange_report")
    }
    fn close_all_connections(&self, _callback: Box<dyn FnOnce()>) {
        not_used("close_all_connections")
    }
    fn close_idle_connections(&self, _callback: Box<dyn FnOnce()>) {
        not_used("close_idle_connections")
    }
    fn set_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _conditions: Vec<MatchedNetworkConditions>,
        _block_p2p: bool,
    ) {
        not_used("set_network_conditions")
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
        not_used("set_socket_layer_network_conditions")
    }
    fn clear_socket_layer_network_conditions(
        &self,
        _throttling_profile_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _throttling_client_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        not_used("clear_socket_layer_network_conditions")
    }
    fn set_accept_language(&self, _new_accept_language: String) {
        not_used("set_accept_language")
    }
    fn set_enable_referrers(&self, _enable_referrers: bool) {
        not_used("set_enable_referrers")
    }
    fn set_ct_policy(
        &self,
        _ct_policy: chromium_mojom::services::network::public::mojom::ct_policy::CTPolicy,
    ) {
        not_used("set_ct_policy")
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
        not_used("create_udp_socket")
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
        not_used("create_restricted_udp_socket")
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
        not_used("create_tcp_server_socket")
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
        not_used("create_tcp_connected_socket")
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
        not_used("create_tcp_bound_socket")
    }
    fn create_proxy_resolving_socket_factory(
        &self,
        _factory: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::proxy_resolving_socket::ProxyResolvingSocketFactory>,
    ) {
        not_used("create_proxy_resolving_socket_factory")
    }
    fn look_up_proxy_for_url(
        &self,
        _url: chromium_mojom::url::mojom::url::Url,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _proxy_lookup_client: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::proxy_lookup_client::ProxyLookupClient>,
    ) {
        not_used("look_up_proxy_for_url")
    }
    fn force_reload_proxy_config(&self, _callback: Box<dyn FnOnce()>) {
        not_used("force_reload_proxy_config")
    }
    fn clear_bad_proxies_cache(&self, _callback: Box<dyn FnOnce()>) {
        not_used("clear_bad_proxies_cache")
    }
    fn get_proxy_settings(&self, _callback: Box<dyn FnOnce(chromium_base::value::Dict)>) {
        not_used("get_proxy_settings")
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
        not_used("create_web_socket")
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
        not_used("create_web_transport")
    }
    fn create_net_log_exporter(
        &self,
        _receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::net_log::NetLogExporter,
        >,
    ) {
        not_used("create_net_log_exporter")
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
        not_used("preconnect_sockets")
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
        not_used("create_p2_p_socket_manager")
    }
    fn create_mdns_responder(
        &self,
        _responder_receiver: bindings::PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder,
        >,
    ) {
        not_used("create_mdns_responder")
    }
    fn resolve_host(
        &self,
        _host: chromium_mojom::services::network::public::mojom::host_resolver::HostResolverHost,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _optional_parameters: Option<
            chromium_mojom::services::network::public::mojom::host_resolver::ResolveHostParameters,
        >,
        _response_client: bindings::PendingRemote<
            dyn chromium_mojom::services::network::public::mojom::host_resolver::ResolveHostClient,
        >,
    ) {
        not_used("resolve_host")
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
        not_used("create_host_resolver")
    }
    fn verify_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        not_used("verify_cert")
    }
    fn verify_cert_for_signed_exchange(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _host_port: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32, chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult, bool)>,
    ) {
        not_used("verify_cert_for_signed_exchange")
    }
    fn verify2_qwac_cert_binding(
        &self,
        _binding: String,
        _hostname: String,
        _tls_certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _callback: Box<dyn FnOnce(Option<chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate>)>,
    ) {
        not_used("verify2_qwac_cert_binding")
    }
    fn add_hsts(
        &self,
        _host: String,
        _expiry: chromium_base::time::Time,
        _include_subdomains: bool,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("add_hsts")
    }
    fn is_hsts_active_for_host(
        &self,
        _host: String,
        _is_top_level_nav: bool,
        _callback: Box<dyn FnOnce(bool)>,
    ) {
        not_used("is_hsts_active_for_host")
    }
    fn get_hsts_state(
        &self,
        _domain: String,
        _callback: Box<dyn FnOnce(chromium_base::value::Dict)>,
    ) {
        not_used("get_hsts_state")
    }
    fn set_cors_origin_access_lists_for_origin(
        &self,
        _source_origin: chromium_mojom::url::mojom::origin::Origin,
        _allow_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _block_patterns: Vec<chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern>,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("set_cors_origin_access_lists_for_origin")
    }
    fn delete_dynamic_data_for_host(&self, _host: String, _callback: Box<dyn FnOnce(bool)>) {
        not_used("delete_dynamic_data_for_host")
    }
    fn set_split_auth_cache_by_network_anonymization_key(
        &self,
        _split_auth_cache_by_network_anonymization_key: bool,
    ) {
        not_used("set_split_auth_cache_by_network_anonymization_key")
    }
    fn save_http_auth_cache_proxy_entries(
        &self,
        _callback: Box<
            dyn FnOnce(
                chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            ),
        >,
    ) {
        not_used("save_http_auth_cache_proxy_entries")
    }
    fn load_http_auth_cache_proxy_entries(
        &self,
        _cache_key: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("load_http_auth_cache_proxy_entries")
    }
    fn add_auth_cache_entry(
        &self,
        _challenge: chromium_mojom::services::network::public::mojom::auth::AuthChallengeInfo,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
        _credentials: chromium_mojom::services::network::public::mojom::auth::AuthCredentials,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("add_auth_cache_entry")
    }
    fn set_cors_non_wildcard_request_headers_support(&self, _value: bool) {
        not_used("set_cors_non_wildcard_request_headers_support")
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
        not_used("lookup_proxy_auth_credentials")
    }
    fn reinitialize_key_pinning_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        not_used("reinitialize_key_pinning_for_testing")
    }
    fn verify_certificate_for_testing(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        _hostname: String,
        _ocsp_response: String,
        _sct_list: String,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        not_used("verify_certificate_for_testing")
    }
    fn get_trust_anchor_i_ds_for_testing(&self, _callback: Box<dyn FnOnce(Vec<Vec<u8>>)>) {
        not_used("get_trust_anchor_i_ds_for_testing")
    }
    fn add_domain_reliability_context_for_testing(
        &self,
        _origin: chromium_mojom::url::mojom::origin::Origin,
        _upload_url: chromium_mojom::url::mojom::url::Url,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("add_domain_reliability_context_for_testing")
    }
    fn force_domain_reliability_uploads_for_testing(&self, _callback: Box<dyn FnOnce()>) {
        not_used("force_domain_reliability_uploads_for_testing")
    }
    fn set_sct_auditing_mode(&self, _mode: SCTAuditingMode) {
        not_used("set_sct_auditing_mode")
    }
    fn add_reporting_api_observer(
        &self,
        _observer: bindings::PendingRemote<dyn chromium_mojom::services::network::public::mojom::reporting_service::ReportingApiObserver>,
    ) {
        not_used("add_reporting_api_observer")
    }
    fn get_shared_dictionary_usage_info(
        &self,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::services::network::public::mojom::shared_dictionary_usage_info::SharedDictionaryUsageInfo>)>,
    ) {
        not_used("get_shared_dictionary_usage_info")
    }
    fn get_shared_dictionary_info(
        &self,
        _isolation_key: chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey,
        _callback: Box<dyn FnOnce(Vec<SharedDictionaryInfo>)>,
    ) {
        not_used("get_shared_dictionary_info")
    }
    fn get_shared_dictionary_origins_between(
        &self,
        _start_time: chromium_base::time::Time,
        _end_time: chromium_base::time::Time,
        _callback: Box<dyn FnOnce(Vec<chromium_mojom::url::mojom::origin::Origin>)>,
    ) {
        not_used("get_shared_dictionary_origins_between")
    }
    fn set_shared_dictionary_cache_max_size(
        &self,
        _cache_max_size: Option<chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize>,
    ) {
        not_used("set_shared_dictionary_cache_max_size")
    }
    fn preload_shared_dictionary_info_for_document(
        &self,
        _urls: Vec<chromium_mojom::url::mojom::url::Url>,
        _preload_handle: bindings::PendingReceiver<dyn PreloadedSharedDictionaryInfoHandle>,
    ) {
        not_used("preload_shared_dictionary_info_for_document")
    }
    fn has_preloaded_shared_dictionary_info_for_testing(&self, _callback: Box<dyn FnOnce(bool)>) {
        not_used("has_preloaded_shared_dictionary_info_for_testing")
    }
    fn flush_cached_client_cert_if_needed(
        &self,
        _host: chromium_mojom::services::network::public::mojom::network_param::HostPortPair,
        _certificate: Option<
            chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
        >,
    ) {
        not_used("flush_cached_client_cert_if_needed")
    }
    fn flush_matching_cached_client_cert(
        &self,
        _certificate: chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate,
    ) {
        not_used("flush_matching_cached_client_cert")
    }
    fn flush_client_cert_cache(&self) {
        not_used("flush_client_cert_cache")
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
        not_used("clear_client_cert_cache")
    }
    fn restrict_network_for_ids(
        &self,
        _ids_to_patterns: Vec<IdAndAllowlistedPatterns>,
        _callback: Box<dyn FnOnce()>,
    ) {
        not_used("restrict_network_for_ids")
    }
    fn clear_network_restrictions(
        &self,
        _network_restrictions_ids: Vec<
            chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
        >,
    ) {
        not_used("clear_network_restrictions")
    }
    fn prefetch(
        &self,
        _request_id: i32,
        _options: u32,
        _request: chromium_mojom::services::network::public::mojom::url_request::URLRequest,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
        _network_restrictions_id: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
    ) {
        not_used("prefetch")
    }
    fn get_device_bound_session_manager(
        &self,
        _device_bound_session_manager: bindings::PendingReceiver<dyn chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionManager>,
    ) {
        not_used("get_device_bound_session_manager")
    }
    fn add_quic_hints(
        &self,
        _origins: Vec<chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort>,
        _network_anonymization_key: chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey,
    ) {
        not_used("add_quic_hints")
    }
    fn add_wildcard_quic_hints(&self, _hints: Vec<WildcardQuicHint>) {
        not_used("add_wildcard_quic_hints")
    }
    fn set_try_quic_by_default(&self, _enable: bool) {
        not_used("set_try_quic_by_default")
    }
    fn set_variations_headers(
        &self,
        _variations_headers: Option<
            chromium_mojom::components::variations::variations::VariationsHeaders,
        >,
    ) {
        not_used("set_variations_headers")
    }
    fn clone(&self, _receiver: bindings::PendingReceiver<dyn NetworkContext>) {
        not_used("clone")
    }
}

/// Runs the queue until `done` holds. Fails if the queue runs out of work first.
fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        queue.run_until_idle();
    }
    assert!(done(), "the download did not finish");
}

/// A `TestFuture`: the callback stores its value, and the test waits for it.
type Slot = Rc<RefCell<Option<Option<PemBundle>>>>;

fn future_callback(slot: &Slot) -> Box<dyn FnOnce(Option<PemBundle>)> {
    let slot = Rc::clone(slot);
    Box::new(move |bundle: Option<PemBundle>| {
        *slot.borrow_mut() = Some(bundle);
    })
}

/// Waits for the value of `slot`, and takes it.
fn get(queue: &TaskQueue, slot: &Slot) -> Option<PemBundle> {
    run_until(queue, || slot.borrow().is_some());
    slot.borrow_mut().take().unwrap_or(None)
}

fn is_ready(slot: &Slot) -> bool {
    slot.borrow().is_some()
}

/// The environment of the simple URL loader in the tests. Its watchers report
/// readiness through the queue, and it converts requests to the mojom type.
struct FakeEnvironment {
    queue: TaskQueue,
}

struct FakeWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for FakeWatcher {
    fn arm_or_notify(&self) {
        let on_ready = self.on_ready.clone();
        self.queue.post(move || on_ready());
    }
}

struct FakeWatcherFactory {
    queue: TaskQueue,
}

impl SimpleWatcherFactory for FakeWatcherFactory {
    fn watch_consumer(
        &self,
        _pipe: &bindings::DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

impl SimpleUrlLoaderEnvironment for FakeEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(FakeWatcherFactory {
            queue: self.queue.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        Some(URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            load_flags: request.load_flags,
            credentials_mode: request.credentials_mode,
            ..Default::default()
        })
    }
}

/// The fixture: the queue, the factory and the downloader's URLs.
struct Fixture {
    queue: TaskQueue,
    factory: Rc<FakeLoaderFactory>,
    tca_url: GURL,
    oakct_url: GURL,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        // The environment is per thread, and each test runs on its own thread.
        SimpleURLLoader::set_environment(Rc::new(FakeEnvironment {
            queue: queue.clone(),
        }));
        let factory = Rc::new(FakeLoaderFactory::new(queue.clone()));
        Self {
            queue,
            factory,
            tca_url: gurl(TCA_URL),
            oakct_url: gurl(OAKCT_URL),
        }
    }

    fn add_valid_responses(&self) {
        self.factory.add_response(TCA_URL, TCA_PEM, HTTP_OK);
        self.factory.add_response(OAKCT_URL, OAKCT_PEM, HTTP_OK);
    }

    /// A downloader that uses the test factory directly.
    fn create_downloader(&self) -> TlsCertificateDownloader {
        let downloader = TlsCertificateDownloader::new(
            self.tca_url.clone(),
            self.oakct_url.clone(),
            None,
            self.queue.clone(),
        );
        downloader.set_url_loader_factory_for_testing(Some(
            Rc::clone(&self.factory) as Rc<dyn URLLoaderFactory>
        ));
        downloader
    }

    fn expected_bundle() -> PemBundle {
        PemBundle {
            tca_pem: TCA_PEM.to_vec(),
            oakct_pem: OAKCT_PEM.to_vec(),
        }
    }
}

#[test]
fn downloads_both_certificates() {
    let fixture = Fixture::new();
    fixture.add_valid_responses();
    let downloader = fixture.create_downloader();

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));
    assert!(!is_ready(&slot));

    let result = get(&fixture.queue, &slot);
    assert_eq!(result, Some(Fixture::expected_bundle()));
    assert_eq!(fixture.factory.total_requests(), 2);
}

#[test]
fn creates_factory_from_network_context() {
    let fixture = Fixture::new();
    fixture.add_valid_responses();
    let network_context = Rc::new(FakeNetworkContext::new(Rc::clone(&fixture.factory)));
    let getter_context = Rc::clone(&network_context);
    let downloader = TlsCertificateDownloader::new(
        fixture.tca_url.clone(),
        fixture.oakct_url.clone(),
        Some(Rc::new(move || {
            Some(Rc::clone(&getter_context) as Rc<dyn NetworkContext>)
        })),
        fixture.queue.clone(),
    );

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));
    assert!(get(&fixture.queue, &slot).is_some());
    assert_eq!(network_context.create_factory_count(), 1);

    // The factory is reused for subsequent downloads.
    let slot2: Slot = Rc::default();
    downloader.download(future_callback(&slot2));
    assert!(get(&fixture.queue, &slot2).is_some());
    assert_eq!(network_context.create_factory_count(), 1);
}

#[test]
fn no_network_context_fails_asynchronously() {
    let fixture = Fixture::new();
    let downloader = TlsCertificateDownloader::new(
        fixture.tca_url.clone(),
        fixture.oakct_url.clone(),
        Some(Rc::new(|| None)),
        fixture.queue.clone(),
    );

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));
    assert!(!is_ready(&slot));

    assert_eq!(get(&fixture.queue, &slot), None);
}

#[test]
fn tca_download_fails_returns_nullopt() {
    let fixture = Fixture::new();
    fixture.factory.add_response(TCA_URL, b"", HTTP_NOT_FOUND);
    let downloader = fixture.create_downloader();

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));

    assert_eq!(get(&fixture.queue, &slot), None);
    // The other download is cancelled.
    assert_eq!(fixture.factory.num_pending(), 0);
}

#[test]
fn oakct_download_fails_returns_nullopt() {
    let fixture = Fixture::new();
    fixture.factory.add_response(OAKCT_URL, b"", HTTP_NOT_FOUND);
    let downloader = fixture.create_downloader();

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));

    assert_eq!(get(&fixture.queue, &slot), None);
    assert_eq!(fixture.factory.num_pending(), 0);
}

#[test]
fn oversized_response_returns_nullopt() {
    let fixture = Fixture::new();
    fixture
        .factory
        .add_response(TCA_URL, &vec![b'a'; 64 * 1024 + 1], HTTP_OK);
    fixture.factory.add_response(OAKCT_URL, OAKCT_PEM, HTTP_OK);
    let downloader = fixture.create_downloader();

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));

    assert_eq!(get(&fixture.queue, &slot), None);
}

#[test]
fn can_download_again_after_failure() {
    let fixture = Fixture::new();
    fixture.factory.add_response(TCA_URL, b"", HTTP_NOT_FOUND);
    let downloader = fixture.create_downloader();

    let slot1: Slot = Rc::default();
    downloader.download(future_callback(&slot1));
    assert_eq!(get(&fixture.queue, &slot1), None);

    fixture.add_valid_responses();
    let slot2: Slot = Rc::default();
    downloader.download(future_callback(&slot2));
    let result = get(&fixture.queue, &slot2);
    assert_eq!(result.map(|bundle| bundle.tca_pem), Some(TCA_PEM.to_vec()));
    assert_eq!(fixture.factory.total_requests(), 4);
}

#[test]
fn reentrant_download_from_callback() {
    let fixture = Fixture::new();
    fixture.add_valid_responses();
    let downloader = Rc::new(fixture.create_downloader());

    let slot: Slot = Rc::default();
    let second = Rc::clone(&downloader);
    let second_slot = Rc::clone(&slot);
    downloader.download(Box::new(move |_bundle: Option<PemBundle>| {
        // Starts another download from the callback of the first one.
        second.download(future_callback(&second_slot));
    }));

    assert_eq!(get(&fixture.queue, &slot), Some(Fixture::expected_bundle()));
    assert_eq!(fixture.factory.total_requests(), 4);
}

#[test]
fn coalesces_concurrent_downloads() {
    let fixture = Fixture::new();
    fixture.add_valid_responses();
    let downloader = fixture.create_downloader();

    let slot1: Slot = Rc::default();
    let slot2: Slot = Rc::default();
    downloader.download(future_callback(&slot1));
    downloader.download(future_callback(&slot2));

    assert!(!is_ready(&slot1));
    assert!(!is_ready(&slot2));

    assert_eq!(
        get(&fixture.queue, &slot1),
        Some(Fixture::expected_bundle())
    );
    assert_eq!(
        get(&fixture.queue, &slot2),
        Some(Fixture::expected_bundle())
    );

    // Only one pair of network requests should have been made.
    assert_eq!(fixture.factory.total_requests(), 2);
}

#[test]
fn concurrent_downloads_fail_together() {
    let fixture = Fixture::new();
    fixture.factory.add_response(TCA_URL, b"", HTTP_NOT_FOUND);
    let downloader = fixture.create_downloader();

    let slot1: Slot = Rc::default();
    let slot2: Slot = Rc::default();
    downloader.download(future_callback(&slot1));
    downloader.download(future_callback(&slot2));

    assert_eq!(get(&fixture.queue, &slot1), None);
    assert_eq!(get(&fixture.queue, &slot2), None);
    assert_eq!(fixture.factory.num_pending(), 0);
}

#[test]
fn load_flags_always_bypass_http_cache() {
    let fixture = Fixture::new();
    let downloader = fixture.create_downloader();

    let slot: Slot = Rc::default();
    downloader.download(future_callback(&slot));
    // No response is registered, so both requests stay pending.
    fixture.queue.run_until_idle();

    let pending = fixture.factory.pending_requests();
    assert_eq!(pending.len(), 2);
    for (_, load_flags, credentials_mode) in pending {
        assert_ne!(load_flags & LOAD_BYPASS_CACHE, 0);
        assert_ne!(load_flags & LOAD_DISABLE_CACHE, 0);
        assert_eq!(credentials_mode, CredentialsMode::kOmit);
    }
}
