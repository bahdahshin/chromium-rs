// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `SimpleURLLoaderMockTimeTest` and
//! `SimpleURLLoaderNoAdoptInProgressLoadMockTimeTest` cases of
//! `simple_url_loader_unittest.cc`: the timeout tests with a mock clock.
//!
//! The network side is [`MockFactory`], the port of `MockURLLoaderFactory`.
//! Each loader it creates sends the messages of its event list in order, and
//! [`Event::AdvanceOneSecond`] moves the clock of the queue forward. Each event
//! is followed by a run of the queue, as in C++ (`RunUntilIdle`).
//!
//! The C++ tests use `SimpleURLLoaderMockTimeTest::SetUp` to set the tick clock
//! of the timer to the mock clock. `MockTest::new` sets the clock of the queue,
//! which only moves when the test moves it, and `Drop` clears it again.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_factory::{
    kURLLoadOptionReadAndDiscardBody, URLLoaderFactory,
};
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_TIMED_OUT, OK};
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;

use super::matrix_tests::Fixture;
use super::scripted_server::{DownloadType, Helper};
use super::tests::TestEnvironment;
use super::{SimpleURLLoader, SimpleUrlLoaderEnvironment};
use crate::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// `TestLoaderEvent`: the events of the C++ mock loader that these tests use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// `kReceivedRedirect`: a 301 to `bar://foo/`.
    ReceivedRedirect,
    /// `kReceivedResponse`: a 200 with a body pipe.
    ReceivedResponse,
    /// `kReceived501Response`: a 501 with a body pipe.
    Received501Response,
    /// `kBodyDataRead`: writes one byte to the body pipe.
    BodyDataRead,
    /// `kResponseComplete`: `OnComplete` with OK and one byte per `BodyDataRead`.
    ResponseComplete,
    /// `kBodyBufferClosed`: closes the body pipe.
    BodyBufferClosed,
    /// `kAdvanceOneSecond`: moves the clock forward by one second.
    AdvanceOneSecond,
}

/// `MockURLLoader`: sends the events of one loader, in order.
struct MockLoader {
    events: Vec<Event>,
    client: RefCell<Option<Remote<dyn URLLoaderClient>>>,
    /// The body pipe of the response, while it is open.
    body: RefCell<Option<DataPipeProducer>>,
    /// The URLLoader pipe. The C++ mock keeps its receiver for the same reason.
    _receiver: Receiver<dyn URLLoader>,
}

impl MockLoader {
    /// `MockURLLoader::RunTest`. `settle` runs the queue after each event, as
    /// the C++ `RunUntilIdle` does.
    fn run(&self, queue: &TaskQueue, settle: &dyn Fn()) {
        for &event in &self.events {
            match event {
                Event::ReceivedRedirect => {
                    let info = RedirectInfo {
                        status_code: 301,
                        new_method: String::from("GET"),
                        new_url: url_parse_s1::gurl("bar://foo/"),
                        ..RedirectInfo::default()
                    };
                    let head = b"HTTP/1.0 301 The Response Has Moved to Another Server\r\n\
                                 Location: bar://foo/\r\n\r\n";
                    let redirect = URLRequestRedirectInfo {
                        native: bindings::NativeValue::new(info),
                    };
                    let head = response_head(head);
                    self.send(move |c| c.on_receive_redirect(redirect, head));
                }
                Event::ReceivedResponse => self.receive_response(b"HTTP/1.0 200 OK\r\n\r\n"),
                Event::Received501Response => {
                    self.receive_response(b"HTTP/1.0 501 Server Borkage\r\n\r\n");
                }
                Event::BodyDataRead => {
                    let body = self.body.borrow();
                    let producer = body.as_ref().expect("the body pipe is open");
                    // Writing one byte always succeeds for the amount of data
                    // these tests send.
                    assert_eq!(producer.write(b"a").ok(), Some(1));
                }
                Event::ResponseComplete => {
                    let mut status = from_error_code(OK, TimeTicks::default());
                    status.decoded_body_length.size = self.count_body_data_reads() as u64;
                    self.send(move |c| c.on_complete(status));
                }
                Event::BodyBufferClosed => {
                    self.body.borrow_mut().take();
                }
                Event::AdvanceOneSecond => queue.fast_forward_by(TimeDelta::from_secs(1)),
            }
            // Wait for the messages to pass along, to keep the order of events.
            settle();
        }
    }

    /// `OnReceiveResponse` with a body pipe. The mock always creates the pipe,
    /// since the read-and-discard option is not set in these tests.
    fn receive_response(&self, head: &[u8]) {
        let (producer, consumer) = bindings::data_pipe(BODY_PIPE_CAPACITY);
        *self.body.borrow_mut() = Some(producer);
        let head = response_head(head);
        self.send(move |c| c.on_receive_response(head, Some(consumer), None));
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

/// The capacity of a mock body pipe, in bytes.
const BODY_PIPE_CAPACITY: usize = 4 * 1024;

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

/// `MockURLLoaderFactory`. Each request gets the next list of events that
/// `AddEvents` gave, and the loaders run in the order they were created.
struct MockFactory {
    /// `test_events_`: the event list of each loader that will be created.
    pending: RefCell<VecDeque<Vec<Event>>>,
    /// `url_loader_queue_`: the loaders that were created and have not run.
    loaders: RefCell<VecDeque<Rc<MockLoader>>>,
    /// The URLLoader pipes of the loaders, which stay open while they run.
    kept: RefCell<Vec<Rc<MockLoader>>>,
}

impl URLLoaderFactory for MockFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        options: u32,
        _request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let events = self
            .pending
            .borrow_mut()
            .pop_front()
            .expect("an event list was added for each loader");
        // The C++ mock expects the read-and-discard option not to be set.
        assert_eq!(options & kURLLoadOptionReadAndDiscardBody, 0);
        let receiver = loader.bind(Rc::new(NoOpLoader));
        let mock = Rc::new(MockLoader {
            events,
            client: RefCell::new(Some(client.bind())),
            body: RefCell::new(None),
            _receiver: receiver,
        });
        self.loaders.borrow_mut().push_back(mock);
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory per run, so a clone is never made.
    }
}

/// The `on_ready` calls that armed watchers hold until the test wakes them.
type Parked = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;

/// The environment of the mock-time tests. Its watchers do not post a call as
/// soon as they are armed: they wait until the test moves the pipes
/// ([`MockTest::settle`]). A watcher that posts at once would keep `RunUntilIdle`
/// busy forever while a body pipe stays open and empty, which a `mojo::SimpleWatcher`
/// does not do.
struct MockEnvironment {
    queue: TaskQueue,
    parked: Parked,
}

/// A watcher that parks its `on_ready` in [`MockEnvironment::parked`].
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

impl SimpleUrlLoaderEnvironment for MockEnvironment {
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

/// The state of one mock-time test: the queue, the mock factory and the
/// environment of the loader.
struct MockTest {
    queue: TaskQueue,
    env: Rc<MockEnvironment>,
    factory: Rc<MockFactory>,
    dir: PathBuf,
}

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

impl MockTest {
    /// `AddEvents` for each event list, in order.
    fn new(event_lists: Vec<Vec<Event>>) -> Self {
        let queue = TaskQueue::default();
        let env = Rc::new(MockEnvironment {
            queue: queue.clone(),
            parked: Rc::new(RefCell::new(Vec::new())),
        });
        SimpleURLLoader::set_environment(env.clone());
        // The mock time tests do not set the read-and-discard feature.
        SimpleURLLoader::set_read_and_discard_body_enabled(false);
        // `SimpleURLLoaderMockTimeTest::SetUp`: the timer uses the mock clock.
        SimpleURLLoader::set_timeout_tick_clock_for_test(Some(Rc::new(queue.clone())));
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "simple-url-loader-mock-time-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("test directory");
        Self {
            queue,
            env,
            factory: Rc::new(MockFactory {
                pending: RefCell::new(event_lists.into()),
                loaders: RefCell::new(VecDeque::new()),
                kept: RefCell::new(Vec::new()),
            }),
            dir,
        }
    }

    /// `CreateHelper` (or `CreateStreamHelper`) for `foo://bar/`. For an
    /// adopting case the first loader is started here, as the C++ helper does.
    fn helper(
        &self,
        download_type: DownloadType,
        adopt: bool,
    ) -> (Rc<RefCell<Helper>>, Option<Rc<dyn URLLoaderFactory>>) {
        let request = ResourceRequest {
            url: url_parse_s1::gurl("foo://bar/"),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        let original_url = request.url.clone();
        let factory: Rc<dyn URLLoaderFactory> = self.factory.clone();
        let loader = if adopt {
            let mojom = self
                .env
                .to_mojom_url_request(&request)
                .expect("request converts");
            let (loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(&self.queue);
            let (client_remote, client_receiver) =
                bindings::pipe::<dyn URLLoaderClient>(&self.queue);
            factory.create_loader_and_start(
                loader_receiver,
                0,
                0,
                mojom,
                client_remote,
                Default::default(),
            );
            SimpleURLLoader::create_adopting(
                self.queue.clone(),
                original_url,
                URLLoaderClientEndpoints {
                    url_loader: loader_remote,
                    url_loader_client: client_receiver,
                },
            )
        } else {
            SimpleURLLoader::create(self.queue.clone(), Box::new(request), Default::default())
        };
        let helper = Helper::new(download_type, loader, &self.dir);
        (helper, (!adopt).then_some(factory))
    }

    /// `RunTest`: starts the download, then runs the events of each loader in
    /// the order the loaders were created, and waits for the download to finish.
    fn run(&self, helper: &Rc<RefCell<Helper>>, factory: Option<Rc<dyn URLLoaderFactory>>) {
        Helper::start(helper, factory, None);
        // Wait for the first URLLoader to start receiving messages.
        self.settle();
        loop {
            let next = self.factory.loaders.borrow_mut().pop_front();
            let Some(loader) = next else {
                break;
            };
            loader.run(&self.queue, &|| self.settle());
            self.factory.kept.borrow_mut().push(loader);
        }
        // `Wait()`: the download finishes, or no event is left to run.
        for _ in 0..4 {
            self.settle();
        }
        assert!(helper.borrow().done(), "the download did not finish");
        // All event lists were used by the time the loaders have run.
        assert!(self.factory.pending.borrow().is_empty());
    }

    /// Runs the queue, then wakes each watcher that is armed once, and runs the
    /// queue again. A reader whose pipe is still empty arms again, and waits for
    /// the next call, so the queue always becomes idle.
    fn settle(&self) {
        self.queue.run_until_idle();
        let woken: Vec<Rc<dyn Fn()>> = std::mem::take(&mut *self.env.parked.borrow_mut());
        for on_ready in woken {
            self.queue.post(move || on_ready());
        }
        self.queue.run_until_idle();
    }

    /// The loader of `helper`, which the test sets up.
    fn with_loader<R>(helper: &Rc<RefCell<Helper>>, f: impl FnOnce(&SimpleURLLoader) -> R) -> R {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        f(guard.as_ref().expect("the loader is alive"))
    }
}

impl Drop for MockTest {
    fn drop(&mut self) {
        // `SimpleURLLoaderMockTimeTest::TearDown`.
        SimpleURLLoader::set_timeout_tick_clock_for_test(None);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The loader parameters of `SimpleURLLoaderMockTimeTest`: `adopt` is false
/// and true. The no-adopt fixture runs only with false.
const ADOPT_VALUES: [bool; 2] = [false, true];

/// `SimpleURLLoaderMockTimeTest::TimeoutTriggered`: the time advanced equals the
/// timeout, so the request fails.
#[test]
fn timeout_triggered() {
    for adopt in ADOPT_VALUES {
        let test = MockTest::new(vec![vec![
            Event::AdvanceOneSecond,
            Event::ReceivedResponse,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]]);
        let (helper, factory) = test.helper(DownloadType::ToString, adopt);
        MockTest::with_loader(&helper, |l| l.set_timeout_duration(TimeDelta::from_secs(1)));

        test.run(&helper, factory);

        assert_eq!(Fixture::net_error(&helper), ERR_TIMED_OUT);
        assert_eq!(Fixture::completion_error_code(&helper), None);
    }
}

/// `StreamResumeAfterTimeout`: the request fails with a timeout, and the stream
/// resume closure is called after the timeout. The loader is alive throughout.
#[test]
fn stream_resume_after_timeout() {
    for adopt in ADOPT_VALUES {
        let test = MockTest::new(vec![vec![
            Event::ReceivedResponse,
            Event::BodyDataRead,
            Event::AdvanceOneSecond,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]]);
        let (helper, factory) = test.helper(DownloadType::AsStream, adopt);
        MockTest::with_loader(&helper, |l| l.set_timeout_duration(TimeDelta::from_secs(1)));
        helper.borrow_mut().capture_resume = true;

        test.run(&helper, factory);

        assert_eq!(Fixture::net_error(&helper), ERR_TIMED_OUT);
        assert_eq!(Fixture::completion_error_code(&helper), None);

        let captured = helper.borrow_mut().take_captured_resume();
        let captured = captured.expect("a resume was captured");
        // Make sure no pending task results in a crash.
        test.queue.post(captured);
        test.queue.run_until_idle();
    }
}

/// `TimeoutNotTriggered`: less time is advanced than the timeout, so the request
/// succeeds.
#[test]
fn timeout_not_triggered() {
    for adopt in ADOPT_VALUES {
        let test = MockTest::new(vec![vec![
            Event::AdvanceOneSecond,
            Event::ReceivedResponse,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]]);
        let (helper, factory) = test.helper(DownloadType::ToString, adopt);
        MockTest::with_loader(&helper, |l| l.set_timeout_duration(TimeDelta::from_secs(2)));

        test.run(&helper, factory);

        assert_eq!(Fixture::net_error(&helper), OK);
        assert_eq!(Fixture::completion_error_code(&helper), Some(OK));
        assert_eq!(Fixture::response_code(&helper), Some(200));
    }
}

/// `TimeNotSetAndTimeAdvanced`: time passes without a timeout set, so no timer
/// is started and the request succeeds.
#[test]
fn time_not_set_and_time_advanced() {
    for adopt in ADOPT_VALUES {
        let test = MockTest::new(vec![vec![
            Event::AdvanceOneSecond,
            Event::ReceivedResponse,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]]);
        let (helper, factory) = test.helper(DownloadType::ToString, adopt);

        test.run(&helper, factory);

        assert_eq!(Fixture::net_error(&helper), OK);
        assert_eq!(Fixture::completion_error_code(&helper), Some(OK));
        assert_eq!(Fixture::response_code(&helper), Some(200));
    }
}

/// `TimeoutAfterRedirectTriggered`: time passes before and after a redirect. The
/// redirect does not reset the timer, so the request times out.
#[test]
fn timeout_after_redirect_triggered() {
    for adopt in ADOPT_VALUES {
        let test = MockTest::new(vec![vec![
            Event::AdvanceOneSecond,
            Event::ReceivedRedirect,
            Event::AdvanceOneSecond,
            Event::ReceivedResponse,
            Event::BodyBufferClosed,
            Event::ResponseComplete,
        ]]);
        let (helper, factory) = test.helper(DownloadType::ToString, adopt);
        MockTest::with_loader(&helper, |l| l.set_timeout_duration(TimeDelta::from_secs(2)));

        test.run(&helper, factory);

        assert_eq!(Fixture::net_error(&helper), ERR_TIMED_OUT);
        assert_eq!(Fixture::completion_error_code(&helper), None);
    }
}

/// `TimeoutAfterRetryNotTriggered`: a failure is retried. The retry restarts the
/// timer, so the second attempt gets its full time and succeeds. Upload methods
/// and retries do not work with an adopted load, so only `adopt` is false.
#[test]
fn timeout_after_retry_not_triggered() {
    let test = MockTest::new(vec![
        vec![Event::AdvanceOneSecond, Event::Received501Response],
        vec![
            Event::AdvanceOneSecond,
            Event::ReceivedResponse,
            Event::BodyBufferClosed,
            Event::ResponseComplete,
        ],
    ]);
    let (helper, factory) = test.helper(DownloadType::ToString, false);
    MockTest::with_loader(&helper, |l| {
        l.set_timeout_duration(TimeDelta::from_secs(2));
        l.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
    });

    test.run(&helper, factory);

    assert_eq!(Fixture::net_error(&helper), OK);
    assert_eq!(Fixture::completion_error_code(&helper), Some(OK));
    assert_eq!(Fixture::response_code(&helper), Some(200));
}

/// `TimeoutAfterRetryTriggered`: a failure is retried, and enough time passes
/// after the retry to trigger the timeout. The retry has started its timer.
#[test]
fn timeout_after_retry_triggered() {
    let test = MockTest::new(vec![
        vec![Event::AdvanceOneSecond, Event::Received501Response],
        vec![
            Event::AdvanceOneSecond,
            Event::AdvanceOneSecond,
            Event::BodyBufferClosed,
            Event::ResponseComplete,
        ],
    ]);
    let (helper, factory) = test.helper(DownloadType::ToString, false);
    MockTest::with_loader(&helper, |l| {
        l.set_timeout_duration(TimeDelta::from_millis(1900));
        l.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
    });

    test.run(&helper, factory);

    assert_eq!(Fixture::net_error(&helper), ERR_TIMED_OUT);
    assert_eq!(Fixture::completion_error_code(&helper), None);
}
