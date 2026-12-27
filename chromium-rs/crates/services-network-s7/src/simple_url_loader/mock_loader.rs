// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `MockURLLoader` and `MockURLLoaderFactory` of `simple_url_loader_unittest.cc`.
//! A mock loader sends the events of its list, in order, to the client of the
//! loader under test, and waits for the loader to act after each event. This
//! makes it possible to close pipes and to send messages in any order.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::matrix_tests::{Case, ReadAndDiscard};
use super::tests::TestEnvironment;
use super::SimpleUrlLoaderEnvironment;
use crate::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver, PendingRemote,
    Receiver, Remote,
};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{DataElement, URLRequest};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_NETWORK_CHANGED, ERR_TIMED_OUT, OK};
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;

/// `TestLoaderEvent`: one step of a mock loader. The events that no port uses
/// (`kNameNotResolved`, `kReceived401Response` and `kAdvanceOneSecond`) are not
/// here: the name-not-resolved and 401 tests run on the scripted server, and the
/// mock-time timeout tests run on their own event list in `timeout_tests.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Event {
    /// Calls `Read()` on the request body's data pipe getter.
    StartReadLongUploadBody,
    /// Waits for `Read()` to complete with the size of the upload body.
    WaitForLongUploadBodySize,
    /// Reads the whole upload body, which must equal the expected upload body.
    ReadLongUploadBody,
    /// Reads the first byte of the upload body.
    ReadFirstByteOfLongUploadBody,
    /// `OnReceiveRedirect` to `bar://foo/` with a 301.
    ReceivedRedirect,
    /// `OnReceiveResponse` with a 200 and a body pipe.
    ReceivedResponse,
    /// `OnReceiveResponse` with a 501 and a body pipe.
    Received501Response,
    /// `OnReceiveResponse` with a 200 and no body pipe.
    ReceivedResponseNoData,
    /// Writes one byte to the body pipe.
    BodyDataRead,
    /// `OnComplete` with OK.
    ResponseComplete,
    /// `OnComplete` with `ERR_TIMED_OUT`.
    ResponseCompleteFailed,
    /// `OnComplete` with `ERR_NETWORK_CHANGED`.
    ResponseCompleteNetworkChanged,
    /// `OnComplete` with OK and one byte more than was sent.
    ResponseCompleteTruncated,
    /// `OnComplete` with OK and one byte less than was sent.
    ResponseCompleteWithExtraData,
    /// Drops the client pipe.
    ClientPipeClosed,
    /// Drops the body pipe.
    BodyBufferClosed,
}

/// The read-and-discard settings that the C++ `GetURLLoaderFactoryTestConfig`
/// gives a mock factory.
#[derive(Clone, Copy, Debug)]
pub(super) struct MockConfig {
    /// Whether the read-and-discard option must be set on each request.
    pub(super) expect_read_and_discard_option: bool,
    /// How the feature is set. A body pipe is not created when the option is
    /// set, unless the feature is ignored by the URLLoader.
    pub(super) read_and_discard: ReadAndDiscard,
}

impl MockConfig {
    /// `GetURLLoaderFactoryTestConfig()` of the C++ `SimpleURLLoaderTest`.
    pub(super) fn for_case(case: Case) -> Self {
        Self {
            expect_read_and_discard_option: !case.adopt
                && case.is_headers_only()
                && case.read_and_discard != ReadAndDiscard::Disabled,
            read_and_discard: case.read_and_discard,
        }
    }
}

/// The capacity of a mock body pipe, in bytes, as `CreateDataPipe(1024)`.
const BODY_PIPE_CAPACITY: usize = 1024;

/// The capacity of the pipe that the upload is read into, as the default of
/// `CreateDataPipe(nullptr)`. The data is streamed in pieces.
const UPLOAD_PIPE_CAPACITY: usize = 64 * 1024;

/// The bytes that a read of an upload pipe takes at once.
const UPLOAD_READ_SIZE: usize = 32 * 1024;

/// `MockURLLoader`: sends the events of one loader, in order.
pub(super) struct MockLoader {
    events: Vec<Event>,
    /// `client_`: taken when the test drops the client pipe.
    client: RefCell<Option<Remote<dyn URLLoaderClient>>>,
    /// `body_stream_`: the body pipe of the response, while it is open.
    body: RefCell<Option<DataPipeProducer>>,
    /// `data_pipe_getter_`: the getter of the request body, when it is one
    /// data pipe element.
    data_pipe_getter: RefCell<Option<Remote<dyn chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter>>>,
    /// `upload_data_pipe_`: the pipe that the last read of the upload fills.
    upload_pipe: RefCell<Option<DataPipeConsumer>>,
    /// The size that the last read of the upload reported.
    upload_size: Rc<Cell<Option<u64>>>,
    /// The body of the upload, which the reads must give back.
    expected_upload: Vec<u8>,
    /// `should_create_data_pipe_`: whether the response has a body pipe.
    should_create_data_pipe: bool,
    /// The URLLoader pipe. The C++ mock keeps its receiver for the same reason.
    _receiver: Receiver<dyn URLLoader>,
}

impl MockLoader {
    /// `MockURLLoader::RunTest`. `settle` runs the queue after each event, as
    /// the C++ `RunUntilIdle` does.
    fn run(&self, settle: &dyn Fn()) {
        for &event in &self.events {
            match event {
                Event::StartReadLongUploadBody => {
                    let getter = self.data_pipe_getter.borrow_mut().take();
                    let Some(getter) = getter else {
                        panic!("the request has no data pipe getter");
                    };
                    let (producer, consumer) = bindings::data_pipe(UPLOAD_PIPE_CAPACITY);
                    *self.upload_pipe.borrow_mut() = Some(consumer);
                    let size = self.upload_size.clone();
                    size.set(None);
                    // The getter reports the size once it has started the read.
                    getter.call(move |getter| {
                        getter.read(
                            producer,
                            Box::new(move |result: Result<ByteSize, i32>| {
                                if let Ok(byte_size) = result {
                                    size.set(Some(byte_size.size));
                                }
                            }),
                        );
                    });
                    // Keep the getter for later reads of the same body.
                    *self.data_pipe_getter.borrow_mut() = Some(getter);
                    // Continue instead of waiting, as the C++ does.
                    continue;
                }
                Event::WaitForLongUploadBodySize => {
                    // The read was posted to the queue: run it.
                    settle();
                    assert_eq!(
                        Some(self.expected_upload.len() as u64),
                        self.upload_size.get(),
                        "the read of the upload body completes with its size"
                    );
                }
                Event::ReadLongUploadBody => {
                    let body = self.read_upload_pipe(usize::MAX, settle);
                    assert_eq!(self.expected_upload, body, "the upload body");
                }
                Event::ReadFirstByteOfLongUploadBody => {
                    let byte = self.read_upload_pipe(1, settle);
                    assert_eq!(1, byte.len(), "expected to read one byte of data");
                    assert_eq!(self.expected_upload.first(), byte.first());
                }
                Event::ReceivedRedirect => {
                    let info = RedirectInfo {
                        status_code: 301,
                        new_method: String::from("GET"),
                        new_url: url_parse_s1::gurl("bar://foo/"),
                        ..RedirectInfo::default()
                    };
                    let head = response_head(
                        b"HTTP/1.0 301 The Response Has Moved to Another Server\r\nLocation: bar://foo/\r\n\r\n",
                    );
                    let redirect = URLRequestRedirectInfo {
                        native: bindings::NativeValue::new(info),
                    };
                    self.send(move |c| c.on_receive_redirect(redirect, head));
                }
                Event::ReceivedResponse => self.receive_response(b"HTTP/1.0 200 OK\r\n\r\n"),
                Event::Received501Response => {
                    self.receive_response(b"HTTP/1.0 501 Server Borkage\r\n\r\n");
                }
                Event::ReceivedResponseNoData => {
                    let head = response_head(b"HTTP/1.0 200 OK\r\n\r\n");
                    self.send(move |c| c.on_receive_response(head, None, None));
                }
                Event::BodyDataRead => {
                    if self.should_create_data_pipe {
                        let body = self.body.borrow();
                        let producer = body.as_ref().expect("the body pipe is open");
                        // Writing one byte always succeeds for the amount of
                        // data these tests send.
                        assert_eq!(producer.write(b"a").ok(), Some(1));
                    }
                }
                Event::ResponseComplete => {
                    let mut status = from_error_code(OK, TimeTicks::default());
                    status.decoded_body_length.size = self.count_body_data_reads() as u64;
                    self.send(move |c| c.on_complete(status));
                }
                Event::ResponseCompleteFailed => {
                    let mut status = from_error_code(ERR_TIMED_OUT, TimeTicks::default());
                    status.decoded_body_length.size = self.count_body_data_reads() as u64;
                    self.send(move |c| c.on_complete(status));
                }
                Event::ResponseCompleteNetworkChanged => {
                    let mut status = from_error_code(ERR_NETWORK_CHANGED, TimeTicks::default());
                    status.decoded_body_length.size = self.count_body_data_reads() as u64;
                    self.send(move |c| c.on_complete(status));
                }
                Event::ResponseCompleteTruncated => {
                    let mut status = from_error_code(OK, TimeTicks::default());
                    status.decoded_body_length.size = self.count_body_data_reads() as u64 + 1;
                    self.send(move |c| c.on_complete(status));
                }
                Event::ResponseCompleteWithExtraData => {
                    let sent = self.count_body_data_reads() as u64;
                    assert!(sent > 0, "make sure the length does not underflow");
                    let mut status = from_error_code(OK, TimeTicks::default());
                    status.decoded_body_length.size = sent - 1;
                    self.send(move |c| c.on_complete(status));
                }
                Event::ClientPipeClosed => {
                    assert!(self.client.borrow().is_some(), "the client pipe is bound");
                    self.client.borrow_mut().take();
                }
                Event::BodyBufferClosed => {
                    self.body.borrow_mut().take();
                }
            }
            // Wait for Mojo to pass along the message, to ensure expected ordering.
            settle();
        }
    }

    /// Reads up to `max` bytes of the upload pipe, and keeps reading until the
    /// pipe is closed, as the C++ loop does (or until one read is done when
    /// `max` is 1). Waits for the getter to write, between reads.
    fn read_upload_pipe(&self, max: usize, settle: &dyn Fn()) -> Vec<u8> {
        let pipe = self.upload_pipe.borrow();
        let consumer = pipe.as_ref().expect("an upload read was started");
        let mut body = Vec::new();
        let mut idle_rounds = 0;
        loop {
            let want = (max - body.len()).min(UPLOAD_READ_SIZE);
            match consumer.read(want) {
                Ok(chunk) => {
                    body.extend(chunk);
                    idle_rounds = 0;
                    if body.len() >= max {
                        return body;
                    }
                }
                Err(DataPipeError::Closed) => return body,
                Err(DataPipeError::ShouldWait) => {
                    settle();
                    idle_rounds += 1;
                    assert!(idle_rounds < 10_000, "the upload body does not come");
                }
            }
        }
    }

    /// `OnReceiveResponse` with a body pipe, when the mock creates one.
    fn receive_response(&self, head: &[u8]) {
        let head = response_head(head);
        let consumer = if self.should_create_data_pipe {
            let (producer, consumer) = bindings::data_pipe(BODY_PIPE_CAPACITY);
            *self.body.borrow_mut() = Some(producer);
            Some(consumer)
        } else {
            None
        };
        self.send(move |c| c.on_receive_response(head, consumer, None));
    }

    /// `CountBytesToSend`: the number of `BodyDataRead` events.
    fn count_body_data_reads(&self) -> usize {
        self.events
            .iter()
            .filter(|&&e| e == Event::BodyDataRead)
            .count()
    }

    fn send(&self, call: impl FnOnce(&(dyn URLLoaderClient + 'static)) + 'static) {
        if let Some(client) = self.client.borrow().as_ref() {
            client.call(call);
        }
    }
}

/// A URLResponseHead with the raw status line and headers `head`.
fn response_head(head: &[u8]) -> URLResponseHead {
    URLResponseHead {
        headers: Some(HttpResponseHeaders {
            headers: head.to_vec(),
        }),
        ..URLResponseHead::default()
    }
}

/// The URLLoader of a mock loader. `FollowRedirect` does nothing in the C++
/// mock, so the mock sends the messages after a redirect without a new request.
struct NoOpLoader;

impl URLLoader for NoOpLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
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

/// The `on_ready` calls that armed watchers hold until the test settles.
pub(super) type Parked = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;

/// The environment of the mock tests. Its watchers do not post a call as soon
/// as they are armed: they wait until [`settle`] wakes them. A watcher that
/// posted at once would keep the queue busy forever while a body pipe stays
/// open and empty, which a `mojo::SimpleWatcher` does not do.
pub(super) struct ParkingEnvironment {
    pub(super) queue: TaskQueue,
    pub(super) parked: Parked,
}

/// A watcher that parks its `on_ready` in the environment's [`Parked`] list.
struct ParkingWatcher {
    parked: Parked,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for ParkingWatcher {
    fn arm_or_notify(&self) {
        self.parked.borrow_mut().push(self.on_ready.clone());
    }
}

struct ParkingWatchers {
    parked: Parked,
}

impl SimpleWatcherFactory for ParkingWatchers {
    fn watch_consumer(
        &self,
        _pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(ParkingWatcher {
            parked: self.parked.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(ParkingWatcher {
            parked: self.parked.clone(),
            on_ready,
        })
    }
}

impl SimpleUrlLoaderEnvironment for ParkingEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(ParkingWatchers {
            parked: self.parked.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        TestEnvironment {
            queue: self.queue.clone(),
        }
        .to_mojom_url_request(request)
    }

    fn response_code(&self, head: &URLResponseHead) -> Option<i32> {
        TestEnvironment {
            queue: self.queue.clone(),
        }
        .response_code(head)
    }
}

/// Runs the queue, then wakes each watcher that is armed once, and runs the
/// queue again. A reader whose pipe is still empty arms again and waits for the
/// next call, so the queue always becomes idle.
pub(super) fn settle(queue: &TaskQueue, parked: &Parked) {
    queue.run_until_idle();
    let woken: Vec<Rc<dyn Fn()>> = std::mem::take(&mut *parked.borrow_mut());
    for on_ready in woken {
        queue.post(move || on_ready());
    }
    queue.run_until_idle();
}

/// `MockURLLoaderFactory`. Each request gets the next list of events that
/// `add_events` gave, and the loaders run in the order they were created.
pub(super) struct MockFactory {
    config: MockConfig,
    /// `test_events_`: the event list of each loader that will be created.
    pending: RefCell<VecDeque<Vec<Event>>>,
    /// `url_loader_queue_`: the loaders that were created and have not run.
    loaders: RefCell<VecDeque<Rc<MockLoader>>>,
    /// The URLLoader pipes of the loaders, which stay open while they run.
    kept: RefCell<Vec<Rc<MockLoader>>>,
    /// `requested_urls_`: the URLs of the requests that were started.
    requested: RefCell<Vec<String>>,
    /// The body that the upload reads must give back.
    expected_upload: Vec<u8>,
    /// Set by [`MockFactory::disconnect_after_first_request`]: the requests
    /// after the first one find the factory disconnected.
    disconnect_after_first: Cell<bool>,
}

impl MockFactory {
    pub(super) fn new(config: MockConfig, expected_upload: Vec<u8>) -> Rc<Self> {
        Rc::new(Self {
            config,
            pending: RefCell::new(VecDeque::new()),
            loaders: RefCell::new(VecDeque::new()),
            kept: RefCell::new(Vec::new()),
            requested: RefCell::new(Vec::new()),
            expected_upload,
            disconnect_after_first: Cell::new(false),
        })
    }

    /// `set_close_new_binding_on_clone`: the requests after the first one find
    /// the factory disconnected, so their loader and client pipes close at once
    /// without any event. A retry is the only request that is made after the first.
    pub(super) fn disconnect_after_first_request(&self) {
        self.disconnect_after_first.set(true);
    }

    /// `AddEvents`: a loader that sends `events`.
    pub(super) fn add_events(&self, events: &[Event]) {
        self.pending.borrow_mut().push_back(events.to_vec());
    }

    /// `requested_urls()`.
    pub(super) fn requested_urls(&self) -> Vec<String> {
        self.requested.borrow().clone()
    }

    /// `RunTest`: starts the download of `start`, then runs every loader in the
    /// order it was created. With `wait_for_completion`, the queue runs until the
    /// download is done. All events must have been used by the end.
    pub(super) fn run_test(
        &self,
        queue: &TaskQueue,
        parked: &Parked,
        start: impl FnOnce(),
        wait_for_completion: bool,
    ) {
        start();
        // Wait for the first URLLoader to start receiving messages.
        settle(queue, parked);
        loop {
            let next = self.loaders.borrow_mut().pop_front();
            let Some(loader) = next else { break };
            loader.run(&|| settle(queue, parked));
            self.kept.borrow_mut().push(loader);
        }
        if wait_for_completion {
            // `Wait()`: the download finishes, or no event is left to run.
            for _ in 0..4 {
                settle(queue, parked);
            }
        }
        assert!(self.pending.borrow().is_empty(), "all events were used");
    }
}

impl URLLoaderFactory for MockFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        options: u32,
        mut request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let first = self.requested.borrow().is_empty();
        self.requested.borrow_mut().push(request.url.url.clone());
        if !first && self.disconnect_after_first.get() {
            // The disconnected factory: both pipes close, and no event runs.
            drop(client);
            drop(loader);
            return;
        }
        let events = self
            .pending
            .borrow_mut()
            .pop_front()
            .expect("an event list was added for each loader");
        let option_set = (options
            & chromium_mojom::services::network::public::mojom::url_loader_factory::kURLLoadOptionReadAndDiscardBody)
            != 0;
        assert_eq!(
            self.config.expect_read_and_discard_option, option_set,
            "the read-and-discard option"
        );
        let should_create_data_pipe =
            !(option_set && self.config.read_and_discard != ReadAndDiscard::EnabledButIgnored);
        // A request body with one data pipe element gives its getter to the loader.
        let data_pipe_getter =
            request
                .request_body
                .take()
                .and_then(|body| match body.elements.into_iter().next() {
                    Some(DataElement::DataPipe(pipe)) => Some(pipe.data_pipe_getter.bind()),
                    _ => None,
                });
        let receiver = loader.bind(Rc::new(NoOpLoader));
        let mock = Rc::new(MockLoader {
            events,
            client: RefCell::new(Some(client.bind())),
            body: RefCell::new(None),
            data_pipe_getter: RefCell::new(data_pipe_getter),
            upload_pipe: RefCell::new(None),
            upload_size: Rc::new(Cell::new(None)),
            expected_upload: self.expected_upload.clone(),
            should_create_data_pipe,
            _receiver: receiver,
        });
        self.loaders.borrow_mut().push_back(mock);
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory per run, so a clone is never made.
    }
}
