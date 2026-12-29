// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/ice_config_fetcher_default_unittest.cc`.
//!
//! The C++ tests answer the request through `ProtobufHttpTestResponder`, which
//! is a `network::TestURLLoaderFactory` with the proto responses. Here
//! `FakeNetwork` is that factory: it keeps each request that the URL loader
//! factory starts, and answers it with the HTTP status and body that the test
//! gives.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MutableTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement, DataElementBytes, URLRequest, URLRequestBody,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::remoting::base::protobuf_http_client_messages::Status as ProtobufStatus;
use chromium_proto::remoting::proto::remoting::v1::duration::Duration;
use chromium_proto::remoting::proto::remoting::v1::network_traversal_messages::{
    GetIceConfigResponse, IceServer,
};
use chromium_proto::wire::Message;
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_request_headers::Iterator as RequestHeaderIterator;
use remoting_base_s1::http_status::Code as HttpCode;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher;
use remoting_protocol_s1::ice_config::IceConfig;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

use super::IceConfigFetcherDefault;

/// The HTTP status of the test response, which the fetcher reads from the
/// response headers. `AddResponse` of the C++ responder uses 200.
const HTTP_OK: u16 = 200;
/// `net::HTTP_INTERNAL_SERVER_ERROR`, the status of `AddError`.
const HTTP_INTERNAL_SERVER_ERROR: u16 = 500;
/// The API key of the fake key cache. The C++ test uses the key of the build.
const FAKE_API_KEY: &str = "fake_remoting_api_key";

/// An API key cache with the remoting key set. The other keys are not set.
struct FakeApiKeys;

impl ApiKeyCache for FakeApiKeys {
    fn has_api_key_configured(&self) -> bool {
        true
    }
    fn api_key(&self) -> &str {
        ""
    }
    fn api_key_non_stable(&self) -> &str {
        ""
    }
    fn api_key_remoting(&self) -> &str {
        FAKE_API_KEY
    }
    fn api_key_soda(&self) -> &str {
        ""
    }
    fn api_key_partial_translate(&self) -> &str {
        ""
    }
    fn api_key_sharing(&self) -> &str {
        ""
    }
    fn api_key_read_aloud(&self) -> &str {
        ""
    }
    fn api_key_fresnel(&self) -> &str {
        ""
    }
    fn api_key_boca(&self) -> &str {
        ""
    }
    fn api_key_cros_system_geo(&self) -> &str {
        ""
    }
    fn api_key_cros_chrome_geo(&self) -> &str {
        ""
    }
    fn cdm_server_certificate(&self) -> &str {
        ""
    }
    fn metrics_key(&self) -> &str {
        ""
    }
    fn has_oauth_client_configured(&self) -> bool {
        false
    }
    fn get_client_id(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn get_client_secret(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn is_google_chrome_api_key_used(&self) -> bool {
        false
    }
    fn set_api_key(&mut self, _api_key: &str) {}
    fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
    fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
}

/// A request that has not been answered yet.
struct PendingLoad {
    headers: Vec<HttpRequestHeaderKeyValuePair>,
    _loader: Receiver<dyn URLLoader>,
    client: Remote<dyn URLLoaderClient>,
}

/// The URL loader factory of the test. It records each request that is started,
/// and answers the requests with the test's status and body.
#[derive(Default)]
struct FakeNetwork {
    pending: RefCell<Vec<PendingLoad>>,
}

impl FakeNetwork {
    /// `GetNumPending()`: the requests that wait for an answer. A request whose
    /// client pipe has gone is dropped, as the C++ fake drops it.
    fn num_pending(&self) -> usize {
        self.pending
            .borrow_mut()
            .retain(|load| load.client.is_connected());
        self.pending.borrow().len()
    }

    /// `GetMostRecentPendingRequest().request.headers.GetHeader(key)`.
    fn most_recent_header(&self, key: &str) -> Option<Vec<u8>> {
        let pending = self.pending.borrow();
        let load = pending.last()?;
        load.headers
            .iter()
            .find(|pair| pair.key.eq_ignore_ascii_case(key))
            .map(|pair| pair.value.clone())
    }

    /// `AddResponseToMostRecentRequestUrl` and `AddErrorToMostRecentRequestUrl`:
    /// answers the most recent request with the HTTP status `code` and `body`.
    fn answer_most_recent(&self, code: u16, body: &[u8]) {
        let load = self
            .pending
            .borrow_mut()
            .pop()
            .expect("a request is pending");
        let head = URLResponseHead {
            headers: Some(HttpResponseHeaders {
                headers: format!("HTTP/1.1 {code}\0Status: test\0\0").into_bytes(),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(body.len().max(1));
        let written = producer.write(body);
        assert_eq!(written.ok(), Some(body.len()));
        drop(producer);
        let mut status: URLLoaderCompletionStatus = from_error_code(NET_OK, TimeTicks::default());
        status.decoded_body_length.size = body.len() as u64;
        load.client
            .call(move |c| c.on_receive_response(head, Some(consumer), None));
        load.client.call(move |c| c.on_complete(status));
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
        let load = PendingLoad {
            headers: request.headers.headers.clone(),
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

/// The environment of the simple URL loader, which the network stack provides
/// in production. It converts requests to mojom and watches the pipes.
struct TestEnvironment {
    queue: TaskQueue,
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
        let mut mojom = URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            ..URLRequest::default()
        };
        let mut headers = HttpRequestHeaders::default();
        let mut it = RequestHeaderIterator::new(&request.headers);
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
}

/// The fetcher, its network and its queue, as one test sees them.
struct Fixture {
    network: Rc<FakeNetwork>,
    queue: TaskQueue,
    fetcher: IceConfigFetcherDefault,
}

impl Fixture {
    fn new() -> Self {
        let network = Rc::new(FakeNetwork::default());
        let queue = TaskQueue::default();
        let network_dyn: Rc<dyn SharedURLLoaderFactory> = network.clone();
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
        }));
        let fetcher = IceConfigFetcherDefault::new(
            network_dyn,
            None::<std::rc::Weak<RefCell<dyn OAuthTokenGetter>>>,
            Rc::new(FakeApiKeys),
            queue.clone(),
        );
        Self {
            network,
            queue,
            fetcher,
        }
    }

    /// `SendRequest`: starts a fetch, and records each callback call. The
    /// returned cell holds the calls, in order.
    fn send_request(&mut self) -> Rc<RefCell<Vec<Option<IceConfig>>>> {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let sink = calls.clone();
        self.fetcher.get_ice_config(Box::new(move |config| {
            sink.borrow_mut().push(config);
        }));
        // The C++ request is started at once. Here the loaders run on the queue.
        self.queue.run_until_idle();
        calls
    }

    /// Answers the most recent request, and runs the tasks that the answer posts.
    fn answer(&self, code: u16, body: &[u8]) {
        self.network.answer_most_recent(code, body);
        self.queue.run_until_idle();
    }
}

/// `SuccessfulRequest`: the response of the service becomes an ICE config with
/// one TURN server and one STUN server.
#[test]
fn successful_request() {
    let mut fixture = Fixture::new();
    let calls = fixture.send_request();

    let api_key = fixture.network.most_recent_header("x-goog-api-key");
    assert!(api_key.is_some_and(|key| !key.is_empty()));

    // Fill out the response.
    let response = GetIceConfigResponse {
        lifetime_duration: Some(Duration {
            seconds: Some(43200),
            ..Duration::default()
        }),
        servers: vec![
            IceServer {
                urls: vec!["turns:the_server.com".to_string()],
                username: Some("123".to_string()),
                credential: Some("abc".to_string()),
                ..IceServer::default()
            },
            IceServer {
                urls: vec!["stun:stun_server.com:18344".to_string()],
                ..IceServer::default()
            },
        ],
        ..GetIceConfigResponse::default()
    };
    fixture.answer(HTTP_OK, &response.encode());

    let calls = calls.borrow();
    assert_eq!(calls.len(), 1);
    let Some(Some(received_config)) = calls.first() else {
        panic!("the callback must receive a config");
    };
    assert_eq!(received_config.turn_servers.len(), 1);
    assert_eq!(received_config.stun_servers.len(), 1);
}

/// `FailedRequest`: an error of the service gives no config.
#[test]
fn failed_request() {
    let mut fixture = Fixture::new();
    let calls = fixture.send_request();

    assert!(0 < fixture.network.num_pending());
    // `AddErrorToMostRecentRequestUrl(HttpStatus(INVALID_ARGUMENT, ""))`: the
    // HTTP status is 500 and the body is the serialized status.
    let status = ProtobufStatus {
        code: HttpCode::INVALID_ARGUMENT.0,
        message: String::new(),
        ..ProtobufStatus::default()
    };
    fixture.answer(HTTP_INTERNAL_SERVER_ERROR, &status.encode());

    let calls = calls.borrow();
    assert_eq!(calls.len(), 1);
    assert!(matches!(calls.first(), Some(None)));
}
