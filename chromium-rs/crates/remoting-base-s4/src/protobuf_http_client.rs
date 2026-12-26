// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/protobuf_http_client.h` and
//! `remoting/base/protobuf_http_client.cc`.
//!
//! [`ProtobufHttpClient`] starts the requests of protobuf-over-HTTP calls. A
//! request that needs a token first gets one from the token getter. The
//! request is then sent with a `SimpleURLLoader`, and it stays in the list of
//! pending requests until it finishes or is cancelled.
//!
//! ## Differences from the C++
//!
//! - The C++ is run on one sequence. This port runs on one thread, so the
//!   `SequenceBound` observer and the sequence checks are not needed. The
//!   global client certificate store configuration is per thread, since there
//!   is no process-wide lock in this port.
//! - The C++ token getter is a raw pointer that must outlive the client. Here it
//!   is a `Weak` pointer. If it is gone when a request needs a token, the
//!   request fails with `INTERNAL`, which the C++ does not allow.
//! - A token callback runs as a task on the client's queue, not inside the
//!   getter's `call_with_token`, so the getter is not borrowed while a response
//!   callback runs.
//! - The client certificate observer, `UrlLoaderNetworkServiceObserver`, has its
//!   implementation in no slice. The client takes it as the trait
//!   [`ClientCertObserver`]: it creates one with the factory set by
//!   [`set_create_client_cert_observer`], binds a pipe to it for each request
//!   with `provide_certificate`, and attaches the other end to the request. The
//!   observer itself is the embedder's.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingReceiver};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver;
use net_base_s1::url_util::append_or_replace_query_parameter;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::Error as NetError;
use net_cert_s3::client_cert_store::ClientCertStore;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_host_s9::base::protobuf_http_request_base::{
    start_request, BodyCallback, CreateUrlLoader, ProtobufHttpRequestOps, ProtobufUrlLoader,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use services_network_s7::simple_url_loader::SimpleURLLoader;

/// The header that carries the API key. `kApiKeyHeaderName` in
/// `google_apis/common/api_key_request_util.h`.
const API_KEY_HEADER_NAME: &[u8] = b"X-Goog-Api-Key";

/// The content type of a protobuf request body.
const PROTOBUF_CONTENT_TYPE: &[u8] = b"application/x-protobuf";

/// Creates a client certificate store. `ProtobufHttpClient::CreateClientCertStoreCallback`,
/// which is `UrlLoaderNetworkServiceObserver::CreateClientCertStoreCallback` in C++.
/// Returns `None` if there is no store.
pub type CreateClientCertStoreCallback = Rc<dyn Fn() -> Option<Box<dyn ClientCertStore>>>;

/// The configuration of the client certificate stores. A thread-local in this
/// port, since there is no process-wide lock here.
#[derive(Default)]
struct ClientCertStoreConfig {
    // `None` is the default. The C++ default is `CreateClientCertStoreInstance`,
    // a platform call that this port does not have.
    callback: Option<CreateClientCertStoreCallback>,
    task_runner: Option<TaskQueue>,
}

thread_local! {
    static CLIENT_CERT_STORE_CONFIG: RefCell<ClientCertStoreConfig> =
        RefCell::new(ClientCertStoreConfig::default());
}

/// `SetCreateClientCertStoreCallback`: sets the callback for creating client
/// certificate stores, and the sequence on which the stores are used. `None`
/// resets to the default store, and then `task_runner` must be `None` too.
///
/// # Panics
///
/// Panics if `callback` is `None` and `task_runner` is set (`CHECK` in C++).
pub fn set_create_client_cert_store_callback(
    callback: Option<CreateClientCertStoreCallback>,
    task_runner: Option<TaskQueue>,
) {
    if callback.is_none() {
        assert!(
            task_runner.is_none(),
            "a task runner needs a client certificate store callback"
        );
    }
    CLIENT_CERT_STORE_CONFIG.with(|config| {
        let mut config = config.borrow_mut();
        config.callback = callback;
        config.task_runner = task_runner;
    });
}

/// `GetGlobalClientCertStoreConfig()`: the callback and the task runner that
/// are set. The callback is `None` for the default store.
pub fn get_global_client_cert_store_config(
) -> (Option<CreateClientCertStoreCallback>, Option<TaskQueue>) {
    CLIENT_CERT_STORE_CONFIG.with(|config| {
        let config = config.borrow();
        (config.callback.clone(), config.task_runner.clone())
    })
}

/// The client certificate observer of a client: `UrlLoaderNetworkServiceObserver`
/// in C++. Its implementation is in no slice, so the client takes it as this
/// trait. The client binds one pipe per request with `provide_certificate`, and
/// the observer serves the calls that come through it.
pub trait ClientCertObserver {
    /// `BindReceiver`: serves the calls that come through `receiver`. The
    /// observer keeps the receiver for as long as it serves them.
    fn bind_receiver(&self, receiver: PendingReceiver<dyn URLLoaderNetworkServiceObserver>);
}

/// Creates the client certificate observer of a client, with the store callback
/// that is configured (`None` for the default store). C++ builds the observer
/// with the same callback.
pub type CreateClientCertObserver =
    Rc<dyn Fn(Option<CreateClientCertStoreCallback>) -> Rc<dyn ClientCertObserver>>;

thread_local! {
    static CREATE_CLIENT_CERT_OBSERVER: RefCell<Option<CreateClientCertObserver>> =
        RefCell::new(None);
}

/// Sets the factory of the client certificate observers. Without one, a request
/// with `provide_certificate` gets no observer, so a client certificate request
/// is not answered.
pub fn set_create_client_cert_observer(factory: Option<CreateClientCertObserver>) {
    CREATE_CLIENT_CERT_OBSERVER.with(|cell| *cell.borrow_mut() = factory);
}

/// The client certificate observer of one client, made when it is first needed
/// (`service_observer_` in C++).
type ServiceObserverSlot = Rc<RefCell<Option<Rc<dyn ClientCertObserver>>>>;

/// The client certificate observer of the client. It is made the first time it
/// is needed, with the configured store callback, and then kept, as C++ does.
/// Returns `None` if no factory is set.
fn client_cert_observer(slot: &ServiceObserverSlot) -> Option<Rc<dyn ClientCertObserver>> {
    if let Some(observer) = slot.borrow().as_ref() {
        return Some(observer.clone());
    }
    let factory = CREATE_CLIENT_CERT_OBSERVER.with(|cell| cell.borrow().clone())?;
    // The task runner of the configuration is not used. This port runs on one
    // thread, so the observer is always on the client's queue, which is the C++
    // case where the configured sequence is the current one.
    let (create_store_callback, _task_runner) = get_global_client_cert_store_config();
    let observer = factory(create_store_callback);
    *slot.borrow_mut() = Some(observer.clone());
    Some(observer)
}

/// `provide_certificate`: binds a new pipe to the client certificate observer,
/// and attaches the other end to `trusted_params`.
fn attach_client_cert_observer(
    slot: &ServiceObserverSlot,
    task_queue: &TaskQueue,
    trusted_params: &mut TrustedParams,
) {
    let Some(observer) = client_cert_observer(slot) else {
        return;
    };
    let (remote, receiver) = bindings::pipe::<dyn URLLoaderNetworkServiceObserver>(task_queue);
    observer.bind_receiver(receiver);
    trusted_params.url_loader_network_observer = Some(remote);
}

/// The numeric value of an `OAuthTokenGetter::Status`, as the C++ `%d` prints it.
fn token_status_value(status: TokenStatus) -> i32 {
    match status {
        TokenStatus::Success => 0,
        TokenStatus::NetworkError => 1,
        TokenStatus::AuthError => 2,
    }
}

/// The state of a client that the callbacks of its requests refer to. The
/// callbacks hold a `Weak` pointer to it.
struct ClientState {
    server_endpoint: String,
    url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    // The requests that are in progress, by key. The C++ list keeps the
    // iterators stable, and this map does the same with keys.
    pending_requests: BTreeMap<u64, Rc<dyn Any>>,
    next_request_key: u64,
    // The sequence of the client. Every task of its requests and loaders runs
    // here, so the queue must be one that is kept, not a new one per call.
    task_queue: TaskQueue,
    // Callbacks hold a `Weak` to this, and stop running once it is dropped.
    // `cancel_pending_requests` replaces it, as `InvalidateWeakPtrs` does.
    weak_ptr_token: Rc<()>,
    // The client certificate observer, kept once it is made.
    service_observer: ServiceObserverSlot,
}

/// Helper class for executing REST/Protobuf requests over HTTP.
pub struct ProtobufHttpClient {
    token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
    state: Rc<RefCell<ClientState>>,
}

impl ProtobufHttpClient {
    /// `server_endpoint` is the host name of the server. `token_getter` may be
    /// `None` if none of the requests are authenticated. It must outlive this
    /// client.
    ///
    /// `task_queue` is the sequence of the client, which C++ takes from
    /// `SequencedTaskRunner::GetCurrentDefault()`. The loaders and the retries of
    /// the requests run on it, so the owner runs it (see
    /// [`TaskQueue::run_until_idle`]).
    pub fn new(
        server_endpoint: &str,
        token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            token_getter,
            state: Rc::new(RefCell::new(ClientState {
                server_endpoint: server_endpoint.to_string(),
                url_loader_factory,
                pending_requests: BTreeMap::new(),
                next_request_key: 0,
                task_queue,
                weak_ptr_token: Rc::new(()),
                service_observer: Rc::new(RefCell::new(None)),
            })),
        }
    }

    /// Executes a unary request. The caller is not notified of the result if
    /// [`Self::cancel_pending_requests`] is called or this client is dropped.
    pub fn execute_request<T: ProtobufHttpRequestOps>(&mut self, request: Rc<RefCell<T>>) {
        let authenticated = request.borrow().base().config().authenticated;
        if !authenticated {
            do_execute_request(
                &self.state,
                request,
                TokenStatus::Success,
                &OAuthTokenInfo::default(),
            );
            return;
        }

        // The token getter must be set when a request is authenticated.
        let token_getter = self.token_getter.as_ref().and_then(Weak::upgrade);
        let Some(token_getter) = token_getter else {
            let status = HttpStatus::new(
                Code::INTERNAL,
                "No OAuth token getter is available.".to_string(),
            );
            T::on_auth_failed(&request, &status);
            return;
        };

        let weak_state = Rc::downgrade(&self.state);
        let (weak_token, queue) = {
            let state = self.state.borrow();
            (
                Rc::downgrade(&state.weak_ptr_token),
                state.task_queue.clone(),
            )
        };
        let callback: TokenCallback = Box::new(move |status, token_info| {
            // The getter may answer while it is still in `call_with_token`, and a
            // failed request calls back into the caller right away. So the rest
            // runs as a task, after the getter's borrow has ended.
            let token_info = token_info.clone();
            queue.post(move || {
                // The client may be gone, or its pending requests cancelled.
                let (Some(state), Some(_token)) = (weak_state.upgrade(), weak_token.upgrade())
                else {
                    return;
                };
                do_execute_request(&state, request, status, &token_info);
            });
        });
        // The getter is borrowed only for this call. Its callback runs as a task.
        token_getter.borrow_mut().call_with_token(callback);
    }

    /// Cancels all pending requests. Their callers are not notified.
    pub fn cancel_pending_requests(&mut self) {
        let requests = {
            let mut state = self.state.borrow_mut();
            // The callbacks of the requests stop running.
            state.weak_ptr_token = Rc::new(());
            std::mem::take(&mut state.pending_requests)
        };
        // The requests are dropped outside the borrow, since that can run code.
        drop(requests);
    }

    /// Whether the client has any pending requests.
    pub fn has_pending_requests(&self) -> bool {
        !self.state.borrow().pending_requests.is_empty()
    }
}

/// `DoExecuteRequest`: sends the request with the access token in `token_info`,
/// or fails it if the token could not be fetched.
fn do_execute_request<T: ProtobufHttpRequestOps>(
    state: &Rc<RefCell<ClientState>>,
    request: Rc<RefCell<T>>,
    status: TokenStatus,
    token_info: &OAuthTokenInfo,
) {
    if status != TokenStatus::Success {
        let message = format!(
            "Failed to fetch access token. Status: {}",
            token_status_value(status)
        );
        let code = match status {
            TokenStatus::AuthError => Code::UNAUTHENTICATED,
            TokenStatus::NetworkError => Code::NETWORK_ERROR,
            // The success case returns above, so this is not reached.
            TokenStatus::Success => Code::INTERNAL,
        };
        T::on_auth_failed(&request, &HttpStatus::new(code, message));
        return;
    }

    let access_token = if status == TokenStatus::Success {
        token_info.access_token().to_string()
    } else {
        String::new()
    };
    let timeout_duration = request.borrow().get_request_timeout_duration();
    let (
        key,
        loader_factory,
        server_endpoint,
        task_queue,
        service_observer,
        weak_state,
        weak_token,
    ) = {
        let mut client = state.borrow_mut();
        let key = client.next_request_key;
        client.next_request_key += 1;
        // The pending list holds the request until it is finished or cancelled.
        client
            .pending_requests
            .insert(key, request.clone() as Rc<dyn Any>);
        let loader_factory = client
            .url_loader_factory
            .clone()
            .map(|factory| factory as Rc<dyn URLLoaderFactory>);
        (
            key,
            loader_factory,
            client.server_endpoint.clone(),
            client.task_queue.clone(),
            client.service_observer.clone(),
            Rc::downgrade(state),
            Rc::downgrade(&client.weak_ptr_token),
        )
    };
    // The loaders use the server endpoint of the client. The C++ binds the client
    // with `Unretained`, and the endpoint does not change.
    let task_queue_for_start = task_queue.clone();
    let create_url_loader: CreateUrlLoader = Rc::new(move |config| {
        let loader = create_simple_url_loader(
            &server_endpoint,
            &access_token,
            timeout_duration,
            config,
            task_queue.clone(),
            &service_observer,
        );
        Rc::new(SimpleUrlLoaderAdapter { loader }) as Rc<dyn ProtobufUrlLoader>
    });
    let invalidator: Box<dyn FnOnce()> = Box::new(move || {
        let (Some(state), Some(_token)) = (weak_state.upgrade(), weak_token.upgrade()) else {
            return;
        };
        cancel_request(&state, key);
    });
    start_request(
        &request,
        loader_factory,
        create_url_loader,
        invalidator,
        task_queue_for_start,
    );
}

/// `CancelRequest`: removes the request with `key` from the pending list.
fn cancel_request(state: &Rc<RefCell<ClientState>>, key: u64) {
    let request = state.borrow_mut().pending_requests.remove(&key);
    // The request is dropped outside the borrow.
    drop(request);
}

/// `CreateSimpleUrlLoader`: builds the request and its `SimpleURLLoader`.
///
/// A request with `provide_certificate` gets a pipe to the client certificate
/// observer. Without a factory set, it gets none. See the module documentation.
fn create_simple_url_loader(
    server_endpoint: &str,
    access_token: &str,
    timeout_duration: TimeDelta,
    config: &ProtobufHttpRequestConfig,
    task_queue: TaskQueue,
    service_observer: &ServiceObserverSlot,
) -> SimpleURLLoader {
    let url = format!("https://{server_endpoint}{}", config.path);
    let mut resource_request = ResourceRequest {
        load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
        credentials_mode: CredentialsMode::kOmit,
        method: config.method.as_bytes().to_vec(),
        ..ResourceRequest::default()
    };

    if !access_token.is_empty() {
        let value = format!("Bearer {access_token}");
        resource_request
            .headers
            .set_header(b"Authorization", value.as_bytes());
    }
    if !config.api_key.is_empty() {
        add_api_key_to_request(&mut resource_request.headers, config.api_key.as_bytes());
    }
    if config.provide_certificate {
        let trusted_params = resource_request
            .trusted_params
            .get_or_insert_with(TrustedParams::default);
        attach_client_cert_observer(service_observer, &task_queue, trusted_params);
    }

    let mut resource_url = url_parse_s1::gurl(&url);
    if !config.has_request_body() {
        // `CHECK` in C++: a bodyless request must not carry a message.
        assert!(config.request_message.is_none());
        // A bodyless GET may lose its content type on the way, so `alt=proto`
        // asks for a binary protobuf response.
        resource_url = append_or_replace_query_parameter(
            &url_parse_s1::Url::default(),
            &resource_url,
            "alt",
            Some("proto"),
        );
    }
    resource_request.url = resource_url;

    let loader = SimpleURLLoader::create(
        task_queue,
        Box::new(resource_request),
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: config.traffic_annotation.unique_id_hash_code as u32,
        },
    );
    if timeout_duration != TimeDelta::ZERO {
        loader.set_timeout_duration(timeout_duration);
    }
    if config.has_request_body() {
        // `CHECK` in C++: a request with a body must have a message.
        assert!(config.request_message.is_some());
        if let Some(request_message) = config.request_message.as_ref() {
            loader.attach_string_for_upload(
                request_message.serialize_as_string(),
                Some(PROTOBUF_CONTENT_TYPE),
            );
        }
    }
    loader.set_allow_http_error_results(true);
    loader
}

/// `google_apis::AddAPIKeyToRequest` for headers: an empty key is not added.
fn add_api_key_to_request(headers: &mut HttpRequestHeaders, api_key: &[u8]) {
    if api_key.is_empty() {
        return;
    }
    headers.set_header(API_KEY_HEADER_NAME, api_key);
}

/// The URL loader of a request, which is a `SimpleURLLoader` here.
struct SimpleUrlLoaderAdapter {
    loader: SimpleURLLoader,
}

impl ProtobufUrlLoader for SimpleUrlLoaderAdapter {
    fn net_error(&self) -> NetError {
        self.loader.net_error()
    }

    fn response_code(&self) -> Option<i32> {
        self.loader.with_response_info(|head| {
            head.and_then(|head| head.headers.as_ref())
                .and_then(|headers| status_code_of(&headers.headers))
        })
    }

    fn download_to_string(
        &self,
        loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        on_body: BodyCallback,
        max_body_size: usize,
    ) {
        self.loader
            .download_to_string(loader_factory, on_body, max_body_size);
    }
}

/// The response code in the status line of raw response headers, as
/// `HttpResponseHeaders::response_code()` reads it. Returns `None` if the status
/// line is not valid.
fn status_code_of(headers: &[u8]) -> Option<i32> {
    let line = headers.split(|&byte| byte == b'\n').next()?;
    let text = std::str::from_utf8(line).ok()?;
    let mut parts = text.split_ascii_whitespace();
    let version = parts.next()?;
    if !version.starts_with("HTTP/") {
        return None;
    }
    parts.next()?.parse().ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use chromium_base::time::TimeTicks as Ticks;
    use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
    use chromium_mojom::services::network::public::mojom::http_request_headers::{
        HttpRequestHeaderKeyValuePair, HttpRequestHeaders,
    };
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MutableTag;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::{
        DataElement, DataElementBytes, URLRequest, URLRequestBody,
    };
    use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
    use chromium_proto::wire::{self, Message};
    use net_base_s2::net_error_list::OK as NET_OK;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, StringLiteralToHash,
    };
    use remoting_base_s1::http_status::Code as HttpCode;
    use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
    use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
    use services_network_s4::url_loader_completion_status::from_error_code;
    use services_network_s6::resource_request::ResourceRequest;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_url_loader::SimpleURLLoader;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

    const TEST_ENDPOINT: &str = "test.com";
    const TEST_RPC_PATH: &str = "/v1/echo:echo";
    const TEST_FULL_URL: &str = "https://test.com/v1/echo:echo";
    const REQUEST_TEXT: &str = "This is a request";
    const RESPONSE_TEXT: &str = "This is a response";
    const FAKE_ACCESS_TOKEN: &str = "fake_access_token";

    /// A message with one string field, number 1. It stands in for the test
    /// protos `EchoRequest` and `EchoResponse`, which have that field and no
    /// other, and which no crate has.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Echo {
        text: String,
        unknown_fields: Vec<u8>,
    }

    impl Message for Echo {
        fn merge_field(
            &mut self,
            number: u32,
            wire: u8,
            r: &mut wire::Reader<'_>,
        ) -> Result<bool, wire::Error> {
            match number {
                1 => wire::get_plain::<wire::Str>(
                    &mut self.text,
                    1,
                    wire,
                    r,
                    &mut self.unknown_fields,
                ),
                _ => Ok(false),
            }
        }
        fn unknown_mut(&mut self) -> &mut Vec<u8> {
            &mut self.unknown_fields
        }
        fn encode_to(&self, w: &mut Vec<u8>) {
            wire::put_plain::<wire::Str>(w, 1, &self.text);
            w.extend_from_slice(&self.unknown_fields);
        }
        fn default_instance() -> &'static Self {
            static DEFAULT: std::sync::LazyLock<Echo> = std::sync::LazyLock::new(Echo::default);
            &DEFAULT
        }
    }

    fn serialized_echo(text: &str) -> Vec<u8> {
        Echo {
            text: text.to_string(),
            ..Echo::default()
        }
        .encode()
    }

    /// A token getter that answers each call with a fixed status and token. The
    /// callback runs when `call_with_token` is called, as the C++ mock does.
    pub(crate) struct FakeTokenGetter {
        pub(crate) status: TokenStatus,
        pub(crate) token: OAuthTokenInfo,
        pub(crate) calls: usize,
        // When set, the callbacks are kept, and the test runs them.
        pub(crate) hold: bool,
        pub(crate) held: Vec<TokenCallback>,
    }

    impl FakeTokenGetter {
        pub(crate) fn new(status: TokenStatus, token: OAuthTokenInfo) -> Self {
            Self {
                status,
                token,
                calls: 0,
                hold: false,
                held: Vec::new(),
            }
        }
    }

    impl OAuthTokenGetter for FakeTokenGetter {
        fn call_with_token(&mut self, on_access_token: TokenCallback) {
            self.calls += 1;
            if self.hold {
                self.held.push(on_access_token);
            } else {
                on_access_token(self.status, &self.token);
            }
        }

        fn invalidate_cache(&mut self) {}
    }

    /// The network side: records each request, and answers when the test says
    /// so. This is the `network::TestURLLoaderFactory` of the C++ test.
    #[derive(Default)]
    pub(crate) struct FakeNetwork {
        pending: RefCell<Vec<PendingLoad>>,
    }

    /// A request that has not been answered yet.
    struct PendingLoad {
        url: String,
        method: String,
        headers: Vec<HttpRequestHeaderKeyValuePair>,
        body: Option<Vec<u8>>,
        _loader: Receiver<dyn URLLoader>,
        client: Remote<dyn URLLoaderClient>,
    }

    impl FakeNetwork {
        /// Drops the loads whose loader has gone, as the C++ fake does when the
        /// pipe of the client is closed.
        fn prune(&self) {
            self.pending
                .borrow_mut()
                .retain(|load| load.client.is_connected());
        }

        pub(crate) fn num_pending(&self) -> usize {
            self.prune();
            self.pending.borrow().len()
        }

        fn is_pending(&self, url: &str) -> bool {
            self.prune();
            self.pending.borrow().iter().any(|load| load.url == url)
        }

        pub(crate) fn header_value(&self, index: usize, key: &str) -> Option<Vec<u8>> {
            let pending = self.pending.borrow();
            let load = pending.get(index)?;
            load.headers
                .iter()
                .find(|pair| pair.key.eq_ignore_ascii_case(key))
                .map(|pair| pair.value.clone())
        }

        /// Answers the pending request for `url` with `body` and the HTTP
        /// status `code`. The caller runs the tasks that the answer posts.
        fn add_response(&self, url: &str, body: &[u8], code: u16) {
            let load = {
                let mut pending = self.pending.borrow_mut();
                let index = pending.iter().position(|load| load.url == url);
                let Some(index) = index else {
                    panic!("no pending request for {url}");
                };
                pending.remove(index)
            };
            let head = URLResponseHead {
                headers: Some(HttpResponseHeaders {
                    headers: format!("HTTP/1.1 {code} Status\r\n\r\n").into_bytes(),
                }),
                ..URLResponseHead::default()
            };
            let (producer, consumer) = bindings::data_pipe(body.len().max(1));
            let written = producer.write(body);
            debug_assert_eq!(written.ok(), Some(body.len()));
            drop(producer);
            let mut status: URLLoaderCompletionStatus = from_error_code(NET_OK, Ticks::default());
            status.decoded_body_length.size = body.len() as u64;
            load.client
                .call(move |c| c.on_receive_response(head, Some(consumer), None));
            load.client.call(move |c| c.on_complete(status));
        }
    }

    /// The environment of the loader, which the network stack provides in
    /// production. It converts requests to mojom and watches the pipes.
    pub(crate) struct TestEnvironment {
        pub(crate) queue: TaskQueue,
    }

    struct TestWatcher {
        queue: TaskQueue,
        on_ready: Rc<dyn Fn()>,
    }

    impl SimpleWatcher for TestWatcher {
        fn arm_or_notify(&self) {
            let on_ready = self.on_ready.clone();
            self.queue.post(move || on_ready());
        }
    }

    impl SimpleWatcherFactory for TestEnvironment {
        fn watch_consumer(
            &self,
            _pipe: &bindings::DataPipeConsumer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }

        fn watch_producer(
            &self,
            _pipe: &bindings::DataPipeProducer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }
    }

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(TestEnvironment {
                queue: self.queue.clone(),
            })
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            let mut mojom = URLRequest::default();
            mojom.method = String::from_utf8(request.method.clone()).ok()?;
            mojom.url = chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            };
            let mut headers = HttpRequestHeaders::default();
            let mut it = net_http_s1::http_request_headers::Iterator::new(&request.headers);
            while it.get_next() {
                headers.headers.push(HttpRequestHeaderKeyValuePair {
                    key: String::from_utf8(it.name().to_vec()).ok()?,
                    value: it.value().to_vec(),
                });
            }
            mojom.headers = headers;
            mojom.request_body = request.request_body.as_ref().map(|body| URLRequestBody {
                elements: body
                    .elements()
                    .iter()
                    .filter_map(|element| match element {
                        services_network_s1::data_element::DataElement::Bytes(bytes) => {
                            Some(DataElement::Bytes(DataElementBytes {
                                data: bytes.bytes().to_vec(),
                            }))
                        }
                        _ => None,
                    })
                    .collect(),
                ..URLRequestBody::default()
            });
            Some(mojom)
        }

        fn response_code(&self, head: &URLResponseHead) -> Option<i32> {
            status_code_of(&head.headers.as_ref()?.headers)
        }
    }

    struct FakeLoader;

    impl URLLoader for FakeLoader {
        fn follow_redirect(
            &self,
            _headers_update_params: chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams,
            _new_url: Option<chromium_mojom::url::mojom::url::Url>,
        ) {
        }

        fn set_priority(
            &self,
            _priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
            _intra_priority_value: i32,
        ) {
        }
    }

    impl URLLoaderFactory for FakeNetwork {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableTag,
        ) {
            let body = match request
                .request_body
                .as_ref()
                .and_then(|body| body.elements.first())
            {
                Some(DataElement::Bytes(bytes)) => Some(bytes.data.clone()),
                _ => None,
            };
            let headers = request.headers.headers.clone();
            let load = PendingLoad {
                url: request.url.url.clone(),
                method: request.method.clone(),
                headers,
                body,
                _loader: loader.bind(Rc::new(FakeLoader)),
                client: client.bind(),
            };
            self.pending.borrow_mut().push(load);
        }

        fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
            drop(factory);
        }
    }

    impl SharedURLLoaderFactory for FakeNetwork {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            panic!("the fake network is not cloned in these tests");
        }
    }

    /// The client, the token getter and the network of one test.
    struct Fixture {
        token: Rc<RefCell<FakeTokenGetter>>,
        _token_dyn: Rc<RefCell<dyn OAuthTokenGetter>>,
        network: Rc<FakeNetwork>,
        client: ProtobufHttpClient,
        queue: TaskQueue,
    }

    impl Fixture {
        fn new(status: TokenStatus) -> Self {
            let token = Rc::new(RefCell::new(FakeTokenGetter {
                status,
                token: OAuthTokenInfo::new(FAKE_ACCESS_TOKEN),
                calls: 0,
                hold: false,
                held: Vec::new(),
            }));
            let network = Rc::new(FakeNetwork::default());
            let token_dyn: Rc<RefCell<dyn OAuthTokenGetter>> = token.clone();
            let network_dyn: Rc<dyn SharedURLLoaderFactory> = network.clone();
            let queue = TaskQueue::default();
            let client = ProtobufHttpClient::new(
                TEST_ENDPOINT,
                Some(Rc::downgrade(&token_dyn)),
                Some(network_dyn),
                queue.clone(),
            );
            SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
                queue: queue.clone(),
            }));
            Self {
                token,
                // Keeps the getter alive, as the owner of the C++ client does.
                _token_dyn: token_dyn,
                network,
                client,
                queue,
            }
        }

        /// A request for `TEST_RPC_PATH` with `REQUEST_TEXT`, that is
        /// authenticated and POSTs.
        fn request(&self) -> Rc<RefCell<ProtobufHttpRequest>> {
            request_with(|_| {})
        }

        /// Executes `request`, and runs the tasks that it posts, as the message
        /// loop of the C++ test does.
        fn send(&mut self, request: Rc<RefCell<ProtobufHttpRequest>>) {
            self.client.execute_request(request);
            self.run_tasks();
        }

        /// Runs the tasks of the client's sequence until none is left.
        fn run_tasks(&self) {
            self.queue.run_until_idle();
        }

        /// Answers the pending request for `url`, and runs the tasks that the
        /// answer posts, as the C++ `RunLoop` does.
        fn respond(&self, url: &str, body: &[u8], code: u16) {
            self.network.add_response(url, body, code);
            self.run_tasks();
        }
    }

    /// The request of the tests, with `customize` applied to its config. The
    /// callback of the request records the result, which the tests read.
    fn request_with(
        customize: impl FnOnce(&mut ProtobufHttpRequestConfig),
    ) -> Rc<RefCell<ProtobufHttpRequest>> {
        let mut config = ProtobufHttpRequestConfig::new(define_network_traffic_annotation(
            StringLiteralToHash::new("remoting_protobuf_http_client_test"),
            "",
        ));
        config.request_message = Some(Box::new(Echo {
            text: REQUEST_TEXT.to_string(),
            ..Echo::default()
        }));
        config.path = TEST_RPC_PATH.to_string();
        customize(&mut config);
        Rc::new(RefCell::new(ProtobufHttpRequest::new(Box::new(config))))
    }

    /// Sets the response callback of `request`, which records the code and the
    /// response text into the returned cell.
    /// The code and the response text of a finished request.
    type Outcome = Option<(HttpCode, Option<String>)>;

    fn record_response(request: &Rc<RefCell<ProtobufHttpRequest>>) -> Rc<RefCell<Outcome>> {
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        request
            .borrow_mut()
            .set_response_callback::<Echo>(Box::new(move |status, response| {
                *sink.borrow_mut() = Some((status.error_code(), response.map(|r| r.text.clone())));
            }));
        result
    }

    /// A client certificate observer that keeps each receiver it is bound.
    #[derive(Default)]
    struct FakeClientCertObserver {
        receivers: RefCell<Vec<PendingReceiver<dyn URLLoaderNetworkServiceObserver>>>,
    }

    impl ClientCertObserver for FakeClientCertObserver {
        fn bind_receiver(&self, receiver: PendingReceiver<dyn URLLoaderNetworkServiceObserver>) {
            self.receivers.borrow_mut().push(receiver);
        }
    }

    /// One observer that the factory made: whether the store callback was given,
    /// and the observer.
    type MadeObserver = (bool, Rc<FakeClientCertObserver>);

    #[test]
    fn provide_certificate_makes_one_observer_per_client_with_store_callback() {
        let made: Rc<RefCell<Vec<MadeObserver>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = made.clone();
        let factory: CreateClientCertObserver =
            Rc::new(move |create_store: Option<CreateClientCertStoreCallback>| {
                let observer = Rc::new(FakeClientCertObserver::default());
                sink.borrow_mut()
                    .push((create_store.is_some(), observer.clone()));
                observer as Rc<dyn ClientCertObserver>
            });
        let store: CreateClientCertStoreCallback = Rc::new(|| None);
        set_create_client_cert_store_callback(Some(store), None);
        set_create_client_cert_observer(Some(factory));

        let mut f = Fixture::new(TokenStatus::Success);
        f.send(request_with(|config| config.provide_certificate = true));
        assert_eq!(f.network.num_pending(), 1);
        // The observer is made when the first request needs it.
        assert_eq!(made.borrow().len(), 1);
        assert!(made.borrow()[0].0, "the store callback is passed in");
        assert_eq!(made.borrow()[0].1.receivers.borrow().len(), 1);

        // The next request has a pipe of its own, on the same observer.
        f.send(request_with(|config| config.provide_certificate = true));
        assert_eq!(f.network.num_pending(), 2);
        assert_eq!(made.borrow().len(), 1);
        assert_eq!(made.borrow()[0].1.receivers.borrow().len(), 2);

        // A request without `provide_certificate` gets no pipe.
        f.send(request_with(|_| {}));
        assert_eq!(f.network.num_pending(), 3);
        assert_eq!(made.borrow()[0].1.receivers.borrow().len(), 2);

        // The attached end of the pipe is in the trusted parameters.
        let slot = f.client.state.borrow().service_observer.clone();
        let mut trusted = TrustedParams::default();
        attach_client_cert_observer(&slot, &f.queue, &mut trusted);
        assert!(trusted.url_loader_network_observer.is_some());
        assert_eq!(made.borrow()[0].1.receivers.borrow().len(), 3);

        set_create_client_cert_observer(None);
        set_create_client_cert_store_callback(None, None);
    }

    #[test]
    fn provide_certificate_without_factory_makes_no_observer() {
        set_create_client_cert_observer(None);
        let mut f = Fixture::new(TokenStatus::Success);
        f.send(request_with(|config| config.provide_certificate = true));
        assert_eq!(f.network.num_pending(), 1);
        let slot = f.client.state.borrow().service_observer.clone();
        assert!(slot.borrow().is_none());
    }

    #[test]
    fn send_request_and_decode_response() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        // The request is sent with the token, and its body is the message.
        assert!(f.network.is_pending(TEST_FULL_URL));
        assert_eq!(f.network.num_pending(), 1);
        assert_eq!(
            f.network.header_value(0, "Authorization"),
            Some(format!("Bearer {FAKE_ACCESS_TOKEN}").into_bytes())
        );
        assert_eq!(
            f.network.header_value(0, "Content-Type"),
            Some(b"application/x-protobuf".to_vec())
        );
        // The body is the serialized request message.
        let body = f.network.pending.borrow()[0].body.clone();
        let body = body.expect("a POST has a body");
        assert_eq!(
            Echo::decode(&body).map(|message| message.text),
            Ok(REQUEST_TEXT.to_string())
        );

        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn send_get_request_and_decode_response() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = request_with(|config| {
            config.method = "GET".to_string();
            config.request_message = None;
        });
        let result = record_response(&request);
        f.send(request);

        let expected_url = format!("{TEST_FULL_URL}?alt=proto");
        assert!(f.network.is_pending(&expected_url));
        assert_eq!(f.network.num_pending(), 1);
        assert_eq!(f.network.pending.borrow()[0].method, "GET");
        assert!(f.network.pending.borrow()[0].body.is_none());
        assert_eq!(f.network.header_value(0, "Content-Type"), None);
        assert_eq!(
            f.network.header_value(0, "Authorization"),
            Some(format!("Bearer {FAKE_ACCESS_TOKEN}").into_bytes())
        );

        f.respond(&expected_url, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn send_get_request_with_query_params_appends_alt_proto() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = request_with(|config| {
            config.method = "GET".to_string();
            config.request_message = None;
            config.path = format!("{TEST_RPC_PATH}?foo=bar");
        });
        let result = record_response(&request);
        f.send(request);

        let expected_url = format!("{TEST_FULL_URL}?foo=bar&alt=proto");
        assert!(f.network.is_pending(&expected_url));
        assert_eq!(f.network.num_pending(), 1);
        f.respond(&expected_url, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn send_unauthenticated_request_token_getter_not_called() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = request_with(|config| config.authenticated = false);
        f.send(request);

        assert!(f.network.is_pending(TEST_FULL_URL));
        assert_eq!(f.network.num_pending(), 1);
        assert_eq!(f.network.header_value(0, "Authorization"), None);
        assert_eq!(f.token.borrow().calls, 0);
    }

    #[test]
    fn response_callback_can_use_the_token_getter() {
        // The getter answers at once with an error, and the response callback
        // runs during that answer. The getter must not be borrowed then.
        let mut f = Fixture::new(TokenStatus::AuthError);
        let request = f.request();
        let token = f.token.clone();
        let called = Rc::new(RefCell::new(false));
        let sink = called.clone();
        request
            .borrow_mut()
            .set_response_callback::<Echo>(Box::new(move |status, _response| {
                assert_eq!(status.error_code(), HttpCode::UNAUTHENTICATED);
                // The getter was asked once, and it can be borrowed here.
                assert_eq!(token.borrow().calls, 1);
                *sink.borrow_mut() = true;
            }));
        f.send(request);

        assert!(*called.borrow());
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn failed_to_fetch_auth_token_rejects_with_unauthorized_error() {
        let mut f = Fixture::new(TokenStatus::AuthError);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        assert_eq!(
            result.borrow().as_ref().map(|r| r.0),
            Some(HttpCode::UNAUTHENTICATED)
        );
        assert_eq!(result.borrow().as_ref().and_then(|r| r.1.clone()), None);
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn failed_to_fetch_auth_token_rejects_with_network_error() {
        let mut f = Fixture::new(TokenStatus::NetworkError);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        assert_eq!(
            result.borrow().as_ref().map(|r| r.0),
            Some(HttpCode::NETWORK_ERROR)
        );
        assert_eq!(result.borrow().as_ref().and_then(|r| r.1.clone()), None);
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn failed_to_parse_response_gets_invalid_response_error() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        f.respond(TEST_FULL_URL, b"Invalid content", 200);
        assert_eq!(
            result.borrow().as_ref().map(|r| r.0),
            Some(HttpCode::INTERNAL)
        );
        assert_eq!(result.borrow().as_ref().and_then(|r| r.1.clone()), None);
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn server_responds_with_error_status_message() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        // The code and the message of the status are both checked, as the C++
        // `EqualsToStatus` matcher does.
        let result: Rc<RefCell<Option<HttpStatus>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        request
            .borrow_mut()
            .set_response_callback::<Echo>(Box::new(move |status, response| {
                assert!(response.is_none());
                *sink.borrow_mut() = Some(status.clone());
            }));
        f.send(request);

        let status = chromium_proto::remoting::base::protobuf_http_client_messages::Status {
            code: HttpCode::FAILED_PRECONDITION.0,
            message: "Unauthenticated error message".to_string(),
            unknown_fields: Vec::new(),
        };
        f.respond(TEST_FULL_URL, &status.encode(), 500);
        let recorded = result.borrow().clone();
        assert_eq!(
            recorded
                .as_ref()
                .map(|s| (s.error_code(), s.error_message().to_string())),
            Some((
                HttpCode::FAILED_PRECONDITION,
                "Unauthenticated error message".to_string(),
            ))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn server_responds_with_http_error_code() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        f.respond(TEST_FULL_URL, b"", 401);
        assert_eq!(
            result.borrow().as_ref().map(|r| r.0),
            Some(HttpCode::UNAUTHENTICATED)
        );
        assert_eq!(result.borrow().as_ref().and_then(|r| r.1.clone()), None);
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn cancel_pending_requests_before_token_callback_callback_not_called() {
        let mut f = Fixture::new(TokenStatus::Success);
        f.token.borrow_mut().hold = true;
        let request = f.request();
        let result = record_response(&request);
        f.send(request);
        f.client.cancel_pending_requests();

        // The token arrives after the cancel: nothing is sent.
        let held: Vec<TokenCallback> = std::mem::take(&mut f.token.borrow_mut().held);
        assert_eq!(held.len(), 1);
        for callback in held {
            callback(
                TokenStatus::Success,
                &OAuthTokenInfo::new(FAKE_ACCESS_TOKEN),
            );
        }
        assert!(!f.network.is_pending(TEST_FULL_URL));
        assert!(!f.client.has_pending_requests());
        assert_eq!(*result.borrow(), None);
    }

    #[test]
    fn cancel_pending_requests_after_token_callback_callback_not_called() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        f.send(request);

        assert!(f.network.is_pending(TEST_FULL_URL));
        assert_eq!(f.network.num_pending(), 1);
        f.client.cancel_pending_requests();
        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert!(!f.client.has_pending_requests());
        assert_eq!(*result.borrow(), None);
    }

    #[test]
    fn request_timeout_returns_deadline_exceeded() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        request
            .borrow_mut()
            .set_timeout_duration(TimeDelta::from_secs(15));
        let result = record_response(&request);
        f.send(request);

        assert!(f.network.is_pending(TEST_FULL_URL));
        assert_eq!(f.network.num_pending(), 1);
        f.queue.fast_forward_by(TimeDelta::from_secs(16));
        assert_eq!(
            result.borrow().as_ref().map(|r| r.0),
            Some(HttpCode::DEADLINE_EXCEEDED)
        );
        assert!(!f.client.has_pending_requests());
    }

    /// Sends a request with the simple retry policy, and answers its first
    /// attempt with a failure. The retry is started by fast-forwarding the clock.
    fn send_retried_request(f: &mut Fixture) -> Rc<RefCell<Outcome>> {
        let request = request_with(|config| config.use_simple_retry_policy());
        let result = record_response(&request);
        f.send(request);

        assert!(f.network.is_pending(TEST_FULL_URL));
        assert_eq!(f.network.num_pending(), 1);
        result
    }

    #[test]
    fn simple_request_url_loader_returns_retriable_error_retries_request() {
        let mut f = Fixture::new(TokenStatus::Success);
        let result = send_retried_request(&mut f);

        f.respond(TEST_FULL_URL, b"", 503);
        assert!(f.client.has_pending_requests());
        assert_eq!(*result.borrow(), None);

        // The request is retried after fast-forwarding.
        f.queue.fast_forward_by(TimeDelta::from_secs(10));
        assert!(f.network.is_pending(TEST_FULL_URL));

        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn simple_request_server_returns_retriable_error_retries_request() {
        let mut f = Fixture::new(TokenStatus::Success);
        let result = send_retried_request(&mut f);

        let status = chromium_proto::remoting::base::protobuf_http_client_messages::Status {
            code: HttpCode::UNAVAILABLE.0,
            message: "Service unavailable".to_string(),
            unknown_fields: Vec::new(),
        };
        f.respond(TEST_FULL_URL, &status.encode(), 500);
        assert!(f.client.has_pending_requests());
        assert_eq!(*result.borrow(), None);

        f.queue.fast_forward_by(TimeDelta::from_secs(10));
        assert!(f.network.is_pending(TEST_FULL_URL));

        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn simple_request_server_returns_http_internal_server_error_retries_request() {
        let mut f = Fixture::new(TokenStatus::Success);
        let result = send_retried_request(&mut f);

        f.respond(TEST_FULL_URL, b"", 500);
        assert!(f.client.has_pending_requests());
        assert_eq!(*result.borrow(), None);

        f.queue.fast_forward_by(TimeDelta::from_secs(10));
        assert!(f.network.is_pending(TEST_FULL_URL));

        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn simple_request_maximum_number_of_retries_reached_runs_callback_with_error() {
        let mut f = Fixture::new(TokenStatus::Success);
        let result = send_retried_request(&mut f);

        // Every retry in the next ten minutes gets a 503 too.
        let mut retries = 0;
        f.respond(TEST_FULL_URL, b"", 503);
        for _ in 0..600 {
            f.queue.fast_forward_by(TimeDelta::from_secs(1));
            if f.network.is_pending(TEST_FULL_URL) {
                retries += 1;
                f.respond(TEST_FULL_URL, b"", 503);
            }
        }

        assert!(retries > 0);
        assert_eq!(*result.borrow(), Some((HttpCode::UNAVAILABLE, None)));
        assert!(!f.client.has_pending_requests());
    }

    #[test]
    fn deletes_request_holder_when_request_is_canceled() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        let scoped_holder = ProtobufHttpRequestOps::create_scoped_request(&request);
        f.send(request);

        assert!(f.client.has_pending_requests());
        assert!(f.network.is_pending(TEST_FULL_URL));
        drop(scoped_holder);
        assert!(!f.network.is_pending(TEST_FULL_URL));
        assert!(!f.client.has_pending_requests());

        // A late answer does not reach the callback.
        assert_eq!(*result.borrow(), None);
    }

    #[test]
    fn deletes_request_holder_after_response_is_received() {
        let mut f = Fixture::new(TokenStatus::Success);
        let request = f.request();
        let result = record_response(&request);
        let scoped_holder = ProtobufHttpRequestOps::create_scoped_request(&request);
        f.send(request);

        assert!(f.client.has_pending_requests());
        assert!(f.network.is_pending(TEST_FULL_URL));
        f.respond(TEST_FULL_URL, &serialized_echo(RESPONSE_TEXT), 200);
        assert!(!f.network.is_pending(TEST_FULL_URL));
        assert!(!f.client.has_pending_requests());
        assert_eq!(
            *result.borrow(),
            Some((HttpCode::OK, Some(RESPONSE_TEXT.to_string())))
        );
        drop(scoped_holder);
    }
}
