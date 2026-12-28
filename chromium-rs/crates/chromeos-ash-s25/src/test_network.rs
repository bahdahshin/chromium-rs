// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes of the network for the requests of the Spotlight API. The URL
//! loader factory records the requests that reach it, and answers them through
//! the client pipe, as the `network::TestURLLoaderFactory` of the C++ tests
//! does. The C++ tests send the requests to a `net::EmbeddedTestServer`; here
//! the answer is given by the test.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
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

/// A request that the fake has not answered yet.
struct PendingLoad {
    url: String,
    method: String,
    headers: Vec<HttpRequestHeaderKeyValuePair>,
    /// The bytes of the upload, when the request has one.
    body: Option<Vec<u8>>,
    _loader: Receiver<dyn URLLoader>,
    client: Remote<dyn URLLoaderClient>,
}

/// The method, URL, headers and upload of a request that the fake received.
pub(crate) struct RecordedRequest {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) headers: Vec<HttpRequestHeaderKeyValuePair>,
    pub(crate) body: Option<Vec<u8>>,
}

/// The factory of the fake. Its clones share the pending requests.
#[derive(Default)]
pub(crate) struct FakeNetwork {
    pending: RefCell<Vec<PendingLoad>>,
}

impl FakeNetwork {
    /// The number of requests that wait for an answer.
    pub(crate) fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }

    /// The request at `index` among the pending ones, if there is one.
    pub(crate) fn recorded_request(&self, index: usize) -> Option<RecordedRequest> {
        let pending = self.pending.borrow();
        let load = pending.get(index)?;
        Some(RecordedRequest {
            method: load.method.clone(),
            url: load.url.clone(),
            headers: load.headers.clone(),
            body: load.body.clone(),
        })
    }

    /// Answers the first pending request for `url` with `net_error`, the HTTP
    /// status `status` and `body`. Returns false when no request for `url`
    /// waits. The caller runs the queue, which delivers the answer.
    pub(crate) fn simulate_response(
        &self,
        url: &str,
        net_error: i32,
        status: u16,
        body: &[u8],
    ) -> bool {
        let load = {
            let mut pending = self.pending.borrow_mut();
            let Some(index) = pending.iter().position(|load| load.url == url) else {
                return false;
            };
            pending.remove(index)
        };
        let head = URLResponseHead {
            headers: Some(MojomResponseHeaders {
                headers: format!("HTTP/1.1 {status} Test\0\0").into_bytes(),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(body.len().max(1));
        let written = producer.write(body);
        debug_assert_eq!(written.ok(), Some(body.len()));
        drop(producer);
        let mut completion: URLLoaderCompletionStatus =
            from_error_code(net_error, TimeTicks::default());
        completion.decoded_body_length.size = body.len() as u64;
        load.client
            .call(move |c| c.on_receive_response(head, Some(consumer), None));
        load.client.call(move |c| c.on_complete(completion));
        true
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
        let load = PendingLoad {
            url: request.url.url.clone(),
            method: request.method.clone(),
            headers: request.headers.headers.clone(),
            body,
            _loader: loader.bind(Rc::new(FakeLoader)),
            client: client.bind(),
        };
        self.pending.borrow_mut().push(load);
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory, so a clone's receiver is dropped.
        drop(factory);
    }
}

/// The loader of a request. The fake does not answer through it.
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

/// The watcher of the fake: it wakes its reader on the queue.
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

/// The environment that `SimpleURLLoader` uses in the tests. It is set for each
/// test thread with [`install_environment`].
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

/// Sets the environment of the loaders of this thread, which runs on `queue`.
pub(crate) fn install_environment(queue: &TaskQueue) {
    SimpleURLLoader::set_environment(Rc::new(FakeEnvironment {
        queue: queue.clone(),
    }));
}

/// A `RequestSender` that sends its requests through a [`FakeNetwork`] and runs
/// its tasks on one queue. It stands for the C++ `RequestSender` with a
/// `DummyAuthService` and a test URL loader factory.
pub(crate) struct NetworkSender {
    queue: TaskQueue,
    network: Rc<FakeNetwork>,
}

impl NetworkSender {
    pub(crate) fn new(queue: &TaskQueue, network: &Rc<FakeNetwork>) -> Self {
        Self {
            queue: queue.clone(),
            network: Rc::clone(network),
        }
    }
}

impl RequestSender for NetworkSender {
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        }
    }

    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        let factory: Rc<dyn URLLoaderFactory> = self.network.clone();
        Some(factory)
    }

    fn task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn blocking_task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn request_finished(&self, _request: &UrlFetchRequestBase) {}
}

/// The only request that the network has received. The test checks its parts.
pub(crate) fn only_request(network: &FakeNetwork) -> RecordedRequest {
    assert_eq!(network.num_pending(), 1);
    let Some(sent) = network.recorded_request(0) else {
        panic!("the request reached the network");
    };
    sent
}

/// The value of the header `name` of a request, compared without case, as HTTP
/// header names are.
pub(crate) fn header_value<'a>(
    headers: &'a [HttpRequestHeaderKeyValuePair],
    name: &str,
) -> Option<&'a [u8]> {
    headers
        .iter()
        .find(|header| header.key.eq_ignore_ascii_case(name))
        .map(|header| header.value.as_slice())
}
