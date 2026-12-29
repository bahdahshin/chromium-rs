// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A fake network for the tests of this crate. It stands in for
//! `network::TestURLLoaderFactory` of `services/network/test`, which no crate
//! has.
//!
//! A request is answered with the response that was added for its URL. Without
//! one, the request waits, until [`FakeUrlLoaderFactory::simulate_response_for_pending_request`]
//! answers it, as in the C++ factory. The answer is delivered through the
//! client's `Remote`, so it arrives after the call that made the request has
//! returned.

use std::cell::RefCell;

use chromium_base::value::Value;
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote, Remote,
};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::{SimpleURLLoader, SimpleUrlLoaderEnvironment};
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// The status and body of a response.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reply {
    body: Vec<u8>,
    status: i32,
}

/// A request that waits for its response.
struct PendingRequest {
    url: String,
    client: Remote<dyn URLLoaderClient>,
}

#[derive(Default)]
struct State {
    responses: BTreeMap<String, Reply>,
    pending: Vec<PendingRequest>,
    /// The receiving ends of the loaders. They are kept open, so that the
    /// loader under test does not see its pipe close.
    loaders: Vec<PendingReceiver<dyn URLLoader>>,
    total_requests: usize,
    interceptor: Option<Interceptor>,
}

/// Sees each request before it is answered.
type Interceptor = Box<dyn Fn(&URLRequest)>;

/// A `URLLoaderFactory` that answers requests from a table of responses.
#[derive(Default)]
pub struct FakeUrlLoaderFactory {
    state: RefCell<State>,
}

impl FakeUrlLoaderFactory {
    /// A new fake, as the shared handle that the loaders take.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// This fake as the factory that the loaders use.
    pub fn as_factory(self: &Rc<Self>) -> Rc<dyn URLLoaderFactory> {
        self.clone()
    }

    /// Adds a response for `url`. The first request for `url` that waits is
    /// answered with it now. The C++ factory answers every waiting request for
    /// `url`; the tests here never have more than one.
    pub fn add_response(&self, url: &str, body: &[u8], status: i32) {
        let reply = Reply {
            body: body.to_vec(),
            status,
        };
        self.state
            .borrow_mut()
            .responses
            .insert(url.to_owned(), reply.clone());
        self.simulate_response_for_pending_request(url, body, status);
    }

    /// Answers the first waiting request for `url` with `body` and `status`.
    /// Does nothing if no request waits for `url`.
    pub fn simulate_response_for_pending_request(&self, url: &str, body: &[u8], status: i32) {
        let found = {
            let mut state = self.state.borrow_mut();
            state
                .pending
                .iter()
                .position(|request| request.url == url)
                .map(|index| state.pending.remove(index))
        };
        if let Some(request) = found {
            send_reply(
                request.client,
                Reply {
                    body: body.to_vec(),
                    status,
                },
            );
        }
    }

    /// The number of requests that the factory has been asked to start.
    pub fn total_requests(&self) -> usize {
        self.state.borrow().total_requests
    }

    /// Calls `interceptor` for each request, before it is answered.
    pub fn set_interceptor(&self, interceptor: impl Fn(&URLRequest) + 'static) {
        self.state.borrow_mut().interceptor = Some(Box::new(interceptor));
    }
}

/// Sends `reply` to the client: the response head with a body pipe, then the
/// body, then the completion status. The body pipe stays open until the
/// completion status has been sent.
fn send_reply(client: Remote<dyn URLLoaderClient>, reply: Reply) {
    let head = URLResponseHead {
        headers: Some(HttpResponseHeaders {
            headers: format!("HTTP/1.1 {} Status\0\0", reply.status).into_bytes(),
        }),
        ..URLResponseHead::default()
    };
    let capacity = reply.body.len().max(1);
    let (producer, consumer) = bindings::data_pipe(capacity);
    let _ = producer.write_all_or_none(&reply.body);
    // The body length is reported in both fields, as the network service
    // does for a body without encoding. The loader checks the decoded length
    // against what it read from the pipe.
    let body_size = || ByteSize {
        size: reply.body.len() as u64,
    };
    let status = URLLoaderCompletionStatus {
        error_code: 0,
        encoded_body_length: body_size(),
        decoded_body_length: body_size(),
        ..URLLoaderCompletionStatus::default()
    };
    // The head and the completion are separate messages, as on the wire. The
    // body pipe and the remote are kept alive until the completion is sent.
    let client = Rc::new(client);
    let completion_client = client.clone();
    client.call(move |c| c.on_receive_response(head, Some(consumer), None));
    completion_client.call(move |c| {
        c.on_complete(status);
        drop(producer);
    });
}

impl URLLoaderFactory for FakeUrlLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let url = request.url.url.clone();
        let client = client.bind();
        let reply = {
            let mut state = self.state.borrow_mut();
            state.total_requests += 1;
            state.loaders.push(loader);
            if let Some(interceptor) = state.interceptor.as_ref() {
                interceptor(&request);
            }
            state.responses.get(&url).cloned()
        };
        match reply {
            Some(reply) => send_reply(client, reply),
            None => self
                .state
                .borrow_mut()
                .pending
                .push(PendingRequest { url, client }),
        }
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one fake per run, so a clone is never made.
        drop(factory);
    }
}

/// A user pref store that keeps its values in memory. It is always loaded.
/// Keys are stored as they are given, without splitting dotted paths. This is
/// the `TestingPrefServiceSimple` store of the C++ tests.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<chromium_base::value::Dict>,
    observers: chromium_base::observers::ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }
    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }
    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }
    fn get_value(&self, key: &str) -> Option<Value> {
        self.values.borrow().get(key).cloned()
    }
    fn get_values(&self) -> chromium_base::value::Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }
    fn remove_value(&self, key: &str, flags: u32) {
        if self.values.borrow_mut().remove(key).is_some() {
            self.report_value_changed(key, flags);
        }
    }
    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match self.values.borrow_mut().get_mut(key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }
    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }
    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_owned(), value);
    }
    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.values
            .borrow_mut()
            .retain(|key, _| !key.starts_with(prefix));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }
    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
    fn schedule_pending_lossy_writes(&self) {}
    fn on_store_deletion_from_disk(&self) {}
    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A pref service with the preferences that `setup` registers, and an
/// in-memory user store. This is `TestingPrefServiceSimple`.
pub fn make_prefs(setup: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// Reports the watched pipes as ready again on the queue, when they are armed.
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

struct TestWatchers {
    queue: TaskQueue,
}

impl SimpleWatcherFactory for TestWatchers {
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

/// The services that `SimpleURLLoader` takes from the caller in these tests.
struct TestEnvironment {
    queue: TaskQueue,
}

impl SimpleUrlLoaderEnvironment for TestEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(TestWatchers {
            queue: self.queue.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        // The requests of these tests have no body.
        if request.request_body.is_some() {
            return None;
        }
        let mut mojom = URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            ..URLRequest::default()
        };
        let mut headers = HttpRequestHeaders::default();
        let mut iterator = net_http_s1::http_request_headers::Iterator::new(&request.headers);
        while iterator.get_next() {
            headers.headers.push(HttpRequestHeaderKeyValuePair {
                key: String::from_utf8(iterator.name().to_vec()).ok()?,
                value: iterator.value().to_vec(),
            });
        }
        mojom.headers = headers;
        mojom.enable_upload_progress = request.enable_upload_progress;
        Some(mojom)
    }
}

/// Makes the loaders of this thread use the test environment, on `queue`. The
/// environment is per thread, so each test calls this.
pub fn install_simple_url_loader_environment(queue: &TaskQueue) {
    SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
        queue: queue.clone(),
    }));
}
