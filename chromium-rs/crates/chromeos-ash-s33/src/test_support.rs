// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of the boca request ports.
//!
//! The C++ tests send each request through a `RequestSender` to an embedded
//! HTTP server. Here the URL loader factory is a fake: it records each request
//! it receives, and it answers through the client pipe with the status and the
//! body of the test's responder. The `SimpleURLLoader` runs on the same task
//! queue as the test, so `run_until_idle` delivers the answer, as the C++ test
//! waits for its future.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders, HttpRequestHeadersUpdateParams,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement, DataElementBytes, URLRequest, URLRequestBody,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::base_requests::{RequestSender, UrlFetchRequestBase};
use services_network_s1::data_element::DataElement as NetworkDataElement;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// `net::OK`.
const NET_OK: i32 = 0;
/// `net::ERR_INVALID_URL`.
const ERR_INVALID_URL: i32 = net_base_s2::net_error_list::ERR_INVALID_URL;

/// A request as the fake server received it.
#[derive(Clone, Debug)]
pub(crate) struct RecordedRequest {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) headers: Vec<HttpRequestHeaderKeyValuePair>,
    pub(crate) body: Option<Vec<u8>>,
}

impl RecordedRequest {
    /// The value of the header `name`, if the request has it.
    pub(crate) fn header(&self, name: &str) -> Option<Vec<u8>> {
        self.headers
            .iter()
            .find(|header| header.key == name)
            .map(|header| header.value.clone())
    }
}

/// Gives the status and the body of the answer to a request.
pub(crate) type Responder = Rc<dyn Fn(&RecordedRequest) -> (u16, Vec<u8>)>;

/// The URL loader factory of the test. It records the requests and answers
/// each one through its client.
pub(crate) struct FakeServer {
    responder: Responder,
    requests: RefCell<Vec<RecordedRequest>>,
    /// The loaders of the requests, which must stay bound until the test ends.
    loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
}

impl FakeServer {
    pub(crate) fn new(responder: Responder) -> Self {
        Self {
            responder,
            requests: RefCell::new(Vec::new()),
            loaders: RefCell::new(Vec::new()),
        }
    }

    /// The requests received so far, in order.
    pub(crate) fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.borrow().clone()
    }
}

impl URLLoaderFactory for FakeServer {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let body = match request
            .request_body
            .as_ref()
            .and_then(|body| body.elements.first())
        {
            Some(DataElement::Bytes(bytes)) => Some(bytes.data.clone()),
            _ => None,
        };
        let recorded = RecordedRequest {
            method: request.method.clone(),
            url: request.url.url.clone(),
            headers: request.headers.headers.clone(),
            body,
        };
        let client = client.bind();
        if recorded.url.is_empty() {
            // The network stack cannot load an empty URL, and it reports
            // `ERR_INVALID_URL` without a response.
            self.loaders
                .borrow_mut()
                .push(loader.bind(Rc::new(FakeLoader)));
            let completion = from_error_code(ERR_INVALID_URL, TimeTicks::default());
            client.call(move |c| c.on_complete(completion));
            return;
        }
        let (status, response_body) = (self.responder)(&recorded);
        self.requests.borrow_mut().push(recorded);
        self.loaders
            .borrow_mut()
            .push(loader.bind(Rc::new(FakeLoader)));

        let head = URLResponseHead {
            headers: Some(MojomResponseHeaders {
                headers: format!("HTTP/1.1 {status} Test\0\0").into_bytes(),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(response_body.len().max(1));
        let written = producer.write(&response_body);
        debug_assert_eq!(written.ok(), Some(response_body.len()));
        drop(producer);
        let mut completion = from_error_code(NET_OK, TimeTicks::default());
        completion.decoded_body_length.size = response_body.len() as u64;
        client.call(move |c| c.on_receive_response(head, Some(consumer), None));
        client.call(move |c| c.on_complete(completion));
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory, so the receiver of a clone is dropped.
        drop(factory);
    }
}

/// The loader of a request. The fake answers through the client, not through
/// the loader, so the loader has no calls to make.
struct FakeLoader;

impl URLLoader for FakeLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
    }

    fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
}

/// The request sender of the tests: the task queue of the test, and the fake
/// server as its URL loader factory.
pub(crate) struct FakeSender {
    queue: TaskQueue,
    factory: Rc<dyn URLLoaderFactory>,
}

impl RequestSender for FakeSender {
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        }
    }

    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        Some(self.factory.clone())
    }

    fn task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn blocking_task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn request_finished(&self, _request: &UrlFetchRequestBase) {}
}

/// The watcher of the tests: it wakes its reader on the queue.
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

/// The environment that `SimpleURLLoader` uses in the tests.
struct FakeEnvironment {
    queue: TaskQueue,
}

impl SimpleWatcherFactory for FakeEnvironment {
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
        _pipe: &bindings::DataPipeProducer,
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
        Rc::new(FakeEnvironment {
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
                    NetworkDataElement::Bytes(bytes) => {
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

/// A test run: the queue of the test, the fake server, and the sender that
/// sends the requests to the server.
pub(crate) struct Harness {
    pub(crate) queue: TaskQueue,
    pub(crate) server: Rc<FakeServer>,
    pub(crate) sender: Rc<dyn RequestSender>,
}

/// Makes the harness of one test. It sets the environment of the loaders of
/// this thread, which runs on the queue of the harness.
pub(crate) fn new_harness(responder: Responder) -> Harness {
    let queue = TaskQueue::default();
    SimpleURLLoader::set_environment(Rc::new(FakeEnvironment {
        queue: queue.clone(),
    }));
    let server = Rc::new(FakeServer::new(responder));
    let factory: Rc<dyn URLLoaderFactory> = server.clone();
    let sender: Rc<dyn RequestSender> = Rc::new(FakeSender {
        queue: queue.clone(),
        factory,
    });
    Harness {
        queue,
        server,
        sender,
    }
}
