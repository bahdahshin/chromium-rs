// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The network of the metadata server test: a URL loader factory that holds
//! each request, and the environment of the simple URL loader.
//!
//! The C++ test uses `network::TestURLLoaderFactory`. Here [`FakeNetwork`]
//! records each request that is started, and answers the most recent one with
//! the status and body that the test gives. The environment, which the network
//! stack provides in production, converts requests to mojom and runs the
//! watchers on the queue.

use std::cell::{Cell, RefCell};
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
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_request_headers::Iterator as RequestHeaderIterator;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// A request that has not been answered yet.
struct PendingLoad {
    url: String,
    _loader: Receiver<dyn URLLoader>,
    client: Remote<dyn URLLoaderClient>,
}

/// The URL loader factory of the test.
#[derive(Default)]
pub(super) struct FakeNetwork {
    /// The requests that are started and not answered yet.
    pending: RefCell<Vec<PendingLoad>>,
    /// The number of requests that were started, answered or not.
    started: Cell<usize>,
}

impl FakeNetwork {
    /// The number of requests that were started.
    pub(super) fn request_count(&self) -> usize {
        self.started.get()
    }

    /// The URL of the most recent request that is waiting for an answer.
    pub(super) fn most_recent_url(&self) -> Option<String> {
        self.pending.borrow().last().map(|load| load.url.clone())
    }

    /// Answers the most recent request with the HTTP status `code` and `body`.
    pub(super) fn answer_most_recent(&self, code: u16, body: &[u8]) {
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

/// The loader that the factory returns. The client does not change the
/// request, so its calls do nothing.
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
        self.started.set(self.started.get() + 1);
        let load = PendingLoad {
            url: request.url.url.clone(),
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

/// The environment of the simple URL loader of this thread.
pub(super) struct TestEnvironment {
    pub(super) queue: TaskQueue,
}

/// A watcher that reports its pipe as ready on the next task of the queue.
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
