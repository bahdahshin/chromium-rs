// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `external_policy_data_fetcher_unittest.cc`.
//!
//! The C++ fixture uses `network::TestURLLoaderFactory`. Here the fake network
//! is [`FakeNetwork`]: it keeps each request until the test answers it, as the
//! C++ fake does. Each answer is delivered on the job queue, and the job queue is
//! run after it, as the mojo calls of the C++ test are delivered before it
//! returns.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{data_pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use net_base_s2::net_error_list::{ERR_CONNECTION_RESET, ERR_NETWORK_CHANGED, OK as NET_OK};
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
use url_parse_s1::gurl;

use crate::external_policy_data_fetcher::{ExternalPolicyDataFetcher, FetchResult, JobId};

const URLS: [&str; 2] = ["http://localhost/data_1", "http://localhost/data_2"];
const MAX_SIZE: i64 = 20;
const PAYLOAD: &[u8] = b"External policy data";
const OVERFLOW_PAYLOAD: &[u8] = b"External policy data+++++++";

/// The environment of the loaders of the tests, which the network stack
/// provides in production. It converts requests to mojom and watches pipes on
/// the job queue.
struct TestEnvironment {
    queue: TaskQueue,
}

/// The watcher of a pipe in the tests. Its callback runs as a task of the queue.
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
        _pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(TestWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &DataPipeProducer,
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
        Some(URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            ..URLRequest::default()
        })
    }
}

/// A request that the fake network has received, and the client that answers it.
struct FakeRequest {
    id: u64,
    url: String,
    client: Remote<dyn URLLoaderClient>,
    _loader: Receiver<dyn URLLoader>,
}

/// The response that a URL gets. The fake keeps it, as the C++ fake does, so
/// that every request to the URL gets the same answer, including the retries.
#[derive(Clone)]
struct StoredResponse {
    /// The HTTP code of the headers, or `None` for a response with no headers.
    code: Option<u16>,
    content: Vec<u8>,
    error_code: i32,
}

/// The loader side of a request. The calls of the loader are not needed here.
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

/// The fake network, as `network::TestURLLoaderFactory`. The answers are
/// delivered on the job queue, as mojo delivers them. A request counts as
/// pending while its client is connected.
struct FakeNetwork {
    queue: TaskQueue,
    requests: RefCell<Vec<FakeRequest>>,
    responses: RefCell<BTreeMap<String, StoredResponse>>,
    next_id: Cell<u64>,
}

impl FakeNetwork {
    fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue,
            requests: RefCell::new(Vec::new()),
            responses: RefCell::new(BTreeMap::new()),
            next_id: Cell::new(0),
        })
    }

    /// `IsPending(url)`.
    fn is_pending(&self, url: &str) -> bool {
        self.requests
            .borrow()
            .iter()
            .any(|request| request.url == url && request.client.is_connected())
    }

    /// `NumPending()`: runs the job queue first, as the C++ method does with
    /// `RunLoop().RunUntilIdle()`, and counts the connected clients.
    fn num_pending(&self) -> usize {
        self.queue.run_until_idle();
        self.requests
            .borrow()
            .iter()
            .filter(|request| request.client.is_connected())
            .count()
    }

    /// `AddResponse(url, content, code)`: stores the response, and answers the
    /// pending requests for `url`. Codes of 400 and more are HTTP errors, which
    /// the loader reports.
    fn add_response_with_code(self: &Rc<Self>, url: &str, content: &[u8], code: u16) {
        self.add_stored(
            url,
            StoredResponse {
                code: Some(code),
                content: content.to_vec(),
                error_code: NET_OK,
            },
        );
    }

    /// `AddResponse(url, content)` for a 200 response.
    fn add_response(self: &Rc<Self>, url: &str, content: &[u8]) {
        self.add_response_with_code(url, content, 200);
    }

    /// `AddResponse(url, URLResponseHead::New(), "", status)`: a response with
    /// no headers and no body, which completes with `error_code`.
    fn add_failed_response(self: &Rc<Self>, url: &str, error_code: i32) {
        self.add_stored(
            url,
            StoredResponse {
                code: None,
                content: Vec::new(),
                error_code,
            },
        );
    }

    fn add_stored(self: &Rc<Self>, url: &str, response: StoredResponse) {
        self.responses
            .borrow_mut()
            .insert(url.to_owned(), response.clone());
        let ids: Vec<u64> = self
            .requests
            .borrow()
            .iter()
            .filter(|request| request.url == url && request.client.is_connected())
            .map(|request| request.id)
            .collect();
        for id in ids {
            self.schedule_answer(id, response.clone());
        }
    }

    /// Posts the answer to request `id` on the job queue.
    fn schedule_answer(self: &Rc<Self>, id: u64, response: StoredResponse) {
        let network: Weak<Self> = Rc::downgrade(self);
        self.queue.post(move || {
            if let Some(network) = network.upgrade() {
                network.deliver(id, &response);
            }
        });
    }

    /// Sends the headers, the body and the completion of `response` to the
    /// client of request `id`.
    fn deliver(&self, id: u64, response: &StoredResponse) {
        let requests = self.requests.borrow();
        let Some(request) = requests.iter().find(|request| request.id == id) else {
            return;
        };
        let head = match response.code {
            Some(code) => URLResponseHead {
                headers: Some(MojomHeaders {
                    headers: format!("HTTP/1.1 {code}\0\0").into_bytes(),
                }),
                ..URLResponseHead::default()
            },
            None => URLResponseHead::default(),
        };
        // The body is a data pipe that is already full and closed.
        let (producer, consumer) = data_pipe(response.content.len().max(1));
        if !response.content.is_empty() {
            assert!(
                matches!(producer.write_all_or_none(&response.content), Ok(true)),
                "the body fits in the data pipe"
            );
        }
        drop(producer);
        // The sizes of the body are the length of the content, as in the C++ fake.
        let body_size = response.content.len() as u64;
        let status = URLLoaderCompletionStatus {
            error_code: response.error_code,
            encoded_body_length: ByteSize { size: body_size },
            decoded_body_length: ByteSize { size: body_size },
            ..URLLoaderCompletionStatus::default()
        };
        request
            .client
            .call(move |client| client.on_receive_response(head, Some(consumer), None));
        request
            .client
            .call(move |client| client.on_complete(status));
    }
}

/// The URL loader factory of the fake network.
struct FakeFactory(Rc<FakeNetwork>);

/// The pending form of [`FakeFactory`].
struct PendingFakeFactory(Rc<FakeNetwork>);

impl URLLoaderFactory for FakeFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let network = &self.0;
        let id = network.next_id.get();
        network.next_id.set(id + 1);
        let url = request.url.url.clone();
        network.requests.borrow_mut().push(FakeRequest {
            id,
            url: url.clone(),
            client: client.bind(),
            _loader: loader.bind(Rc::new(FakeLoader)),
        });
        let stored = network.responses.borrow().get(&url).cloned();
        if let Some(response) = stored {
            network.schedule_answer(id, response);
        }
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
}

impl SharedURLLoaderFactory for FakeFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(PendingFakeFactory(self.0.clone()))
    }
}

impl PendingSharedURLLoaderFactory for PendingFakeFactory {
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        Rc::new(FakeFactory(self.0))
    }
}

/// One finished callback: the job index, its result and its data.
type Callback = (usize, FetchResult, Option<Vec<u8>>);

/// The fixture of the C++ `ExternalPolicyDataFetcherTest`.
struct Fixture {
    owner_queue: TaskQueue,
    job_queue: TaskQueue,
    network: Rc<FakeNetwork>,
    fetcher: ExternalPolicyDataFetcher,
    jobs: Rc<RefCell<BTreeMap<usize, JobId>>>,
    callbacks: Rc<RefCell<Vec<Callback>>>,
}

impl Fixture {
    fn new() -> Self {
        let owner_queue = TaskQueue::default();
        let job_queue = TaskQueue::default();
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: job_queue.clone(),
        }));
        let network = FakeNetwork::new(job_queue.clone());
        let factory: Rc<dyn SharedURLLoaderFactory> = Rc::new(FakeFactory(network.clone()));
        let owner: Rc<dyn SequencedTaskRunner> = Rc::new(owner_queue.clone());
        let fetcher = ExternalPolicyDataFetcher::new(Some(factory), owner, job_queue.clone());
        Self {
            owner_queue,
            job_queue,
            network,
            fetcher,
            jobs: Rc::new(RefCell::new(BTreeMap::new())),
            callbacks: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// `StartJob(index)`: the job runs, as `RunLoop().RunUntilIdle()` does.
    fn start_job(&mut self, index: usize) {
        let callbacks = self.callbacks.clone();
        let jobs = self.jobs.clone();
        let job = self.fetcher.start_job(
            &gurl(URLS[index]),
            MAX_SIZE,
            Box::new(move |result, data| {
                callbacks.borrow_mut().push((index, result, data));
                jobs.borrow_mut().remove(&index);
            }),
        );
        self.jobs.borrow_mut().insert(index, job);
        self.job_queue.run_until_idle();
    }

    /// `CancelJob(index)`.
    fn cancel_job(&mut self, index: usize) {
        let job = self
            .jobs
            .borrow_mut()
            .remove(&index)
            .expect("the job of the index was started");
        self.fetcher.cancel_job(job);
    }

    /// `owner_task_runner_->RunUntilIdle()`.
    fn run_owner(&self) {
        self.owner_queue.run_until_idle();
    }

    /// `GetAndResetCallbackCount()`, and the callbacks that were counted.
    fn take_callbacks(&self) -> Vec<Callback> {
        std::mem::take(&mut *self.callbacks.borrow_mut())
    }
}

#[test]
fn success() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture.network.add_response(URLS[0], PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);
}

#[test]
fn max_size_exceeded() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture.network.add_response(URLS[0], OVERFLOW_PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::MaxSizeExceeded, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn connection_interrupted() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture
        .network
        .add_failed_response(URLS[0], ERR_CONNECTION_RESET);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::ConnectionInterrupted, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn network_error() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture
        .network
        .add_failed_response(URLS[0], ERR_NETWORK_CHANGED);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::NetworkError, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn server_error() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    // net::HTTP_INTERNAL_SERVER_ERROR
    fixture.network.add_response_with_code(URLS[0], &[], 500);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::ServerError, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn client_error() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    // net::HTTP_BAD_REQUEST
    fixture.network.add_response_with_code(URLS[0], &[], 400);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::ClientError, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn http_error() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    // net::HTTP_MULTIPLE_CHOICES
    fixture.network.add_response_with_code(URLS[0], &[], 300);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::HttpError, callbacks[0].1);
    assert_eq!(None, callbacks[0].2);
}

#[test]
fn canceled() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture.cancel_job(0);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    assert!(fixture.take_callbacks().is_empty());
}

#[test]
fn successful_canceled() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    assert!(fixture.network.is_pending(URLS[0]));
    fixture.network.add_response(URLS[0], PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    // The successful result has not reached the owner sequence yet.
    fixture.cancel_job(0);
    fixture.run_owner();
    assert!(fixture.take_callbacks().is_empty());
}

#[test]
fn parallel_jobs() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    fixture.start_job(1);
    assert!(fixture.network.is_pending(URLS[0]));
    assert!(fixture.network.is_pending(URLS[1]));

    fixture.network.add_response(URLS[0], PAYLOAD);
    assert_eq!(1, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);

    assert_eq!(1, fixture.network.num_pending());
    assert!(fixture.network.is_pending(URLS[1]));

    fixture.network.add_response(URLS[1], PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(1, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);
}

#[test]
fn parallel_jobs_finishing_out_of_order() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    fixture.start_job(1);
    assert!(fixture.network.is_pending(URLS[0]));
    assert!(fixture.network.is_pending(URLS[1]));

    fixture.network.add_response(URLS[1], PAYLOAD);
    assert_eq!(1, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(1, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);

    assert_eq!(1, fixture.network.num_pending());
    assert!(fixture.network.is_pending(URLS[0]));

    fixture.network.add_response(URLS[0], PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(0, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);
}

#[test]
fn parallel_jobs_with_cancel() {
    let mut fixture = Fixture::new();
    fixture.start_job(0);
    fixture.start_job(1);
    assert!(fixture.network.is_pending(URLS[0]));
    assert!(fixture.network.is_pending(URLS[1]));

    fixture.cancel_job(0);
    assert_eq!(1, fixture.network.num_pending());
    assert!(fixture.take_callbacks().is_empty());
    assert_eq!(1, fixture.network.num_pending());
    assert!(fixture.network.is_pending(URLS[1]));

    fixture.network.add_response(URLS[1], PAYLOAD);
    assert_eq!(0, fixture.network.num_pending());
    fixture.run_owner();
    let callbacks = fixture.take_callbacks();
    assert_eq!(1, callbacks.len());
    assert_eq!(1, callbacks[0].0);
    assert_eq!(FetchResult::Success, callbacks[0].1);
    assert_eq!(Some(PAYLOAD.to_vec()), callbacks[0].2);
}
