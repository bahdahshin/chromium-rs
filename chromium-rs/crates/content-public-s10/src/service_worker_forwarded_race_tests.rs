// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/service_worker/forwarded_race_network_request_url_loader_factory_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::Feature;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

use crate::service_worker_forwarded_race::{
    RaceNetworkRequestHost, ServiceWorkerForwardedRaceNetworkRequestURLLoaderFactory as Factory,
    SERVICE_WORKER_RACE_NETWORK_REQUEST_CLOSE_UNCONSUMED_CLIENT_PIPE,
};

/// What the tests need of the browser process. It keeps the feature states and
/// the bad messages that are reported.
#[derive(Default)]
struct TestHost {
    features: RefCell<FeatureList>,
    bad_messages: RefCell<Vec<String>>,
}

impl RaceNetworkRequestHost for TestHost {
    fn is_enabled(&self, feature: &Feature) -> bool {
        self.features.borrow().is_enabled(feature)
    }

    fn uma_histogram_boolean(&self, _name: &str, _sample: bool) {}

    fn report_bad_message(&self, reason: &str) {
        self.bad_messages.borrow_mut().push(reason.to_owned());
    }

    fn dump_without_crashing(&self, _url: &str, _is_main_resource: bool) {}
}

/// `network::TestURLLoaderFactory`: counts the requests that it has received and
/// keeps them pending. The forwarded factory never clones its fallback.
#[derive(Default)]
struct FallbackFactory {
    pending: RefCell<Vec<PendingFactoryRequest>>,
}

/// A `CreateLoaderAndStart` request that the fallback factory got: the receiver
/// of the loader and the remote of the client.
type PendingFactoryRequest = (
    PendingReceiver<dyn URLLoader>,
    PendingRemote<dyn URLLoaderClient>,
);

impl FallbackFactory {
    fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }
}

impl URLLoaderFactory for FallbackFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        _request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.pending.borrow_mut().push((loader, client));
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        unreachable!("the forwarded factory does not clone its fallback factory");
    }
}

impl SharedURLLoaderFactory for FallbackFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        unreachable!("the forwarded factory does not clone its fallback factory");
    }
}

#[derive(Default)]
struct LoaderState {
    called_follow_redirect: Cell<bool>,
    called_set_priority: Cell<bool>,
    priority: Cell<Option<RequestPriority>>,
}

/// Records the calls that reach a URLLoader.
struct LoaderTarget {
    state: Rc<LoaderState>,
}

impl URLLoader for LoaderTarget {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<Url>,
    ) {
        self.state.called_follow_redirect.set(true);
    }

    fn set_priority(&self, priority: RequestPriority, _intra_priority_value: i32) {
        self.state.called_set_priority.set(true);
        self.state.priority.set(Some(priority));
    }
}

/// `MockURLLoader`: a URLLoader bound to a receiver.
struct MockURLLoader {
    state: Rc<LoaderState>,
    _receiver: Receiver<dyn URLLoader>,
}

impl MockURLLoader {
    fn new(receiver: PendingReceiver<dyn URLLoader>) -> Self {
        let state = Rc::new(LoaderState::default());
        let bound = receiver.bind(Rc::new(LoaderTarget {
            state: state.clone(),
        }));
        Self {
            state,
            _receiver: bound,
        }
    }
}

/// The client that receives the response of the fused pipe.
/// `network::TestURLLoaderClient`.
#[derive(Default)]
struct TestURLLoaderClient {
    received_response: Rc<Cell<bool>>,
    receivers: RefCell<Vec<Receiver<dyn URLLoaderClient>>>,
}

struct ClientTarget {
    received_response: Rc<Cell<bool>>,
}

impl URLLoaderClient for ClientTarget {
    fn on_receive_early_hints(&self, _early_hints: EarlyHints) {
        unreachable!("the test only receives a response");
    }

    fn on_receive_response(
        &self,
        _head: URLResponseHead,
        _body: Option<chromium_mojom::bindings::DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
        self.received_response.set(true);
    }

    fn on_receive_redirect(
        &self,
        _redirect_info: chromium_mojom::services::network::public::mojom::url_loader::URLRequestRedirectInfo,
        _head: URLResponseHead,
    ) {
        unreachable!("the test only receives a response");
    }

    fn on_upload_progress(
        &self,
        _current_position: i64,
        _total_size: i64,
        _callback: Box<dyn FnOnce()>,
    ) {
        unreachable!("the test only receives a response");
    }

    fn on_transfer_size_updated(&self, _transfer_size_diff: i32) {
        unreachable!("the test only receives a response");
    }

    fn on_complete(&self, _status: URLLoaderCompletionStatus) {
        unreachable!("the test only receives a response");
    }
}

impl TestURLLoaderClient {
    /// `CreateRemote()`: a remote whose calls reach this client.
    fn create_remote(&self, queue: &TaskQueue) -> PendingRemote<dyn URLLoaderClient> {
        let (remote, receiver) = pipe::<dyn URLLoaderClient>(queue);
        self.receivers
            .borrow_mut()
            .push(receiver.bind(Rc::new(ClientTarget {
                received_response: self.received_response.clone(),
            })));
        remote
    }

    fn has_received_response(&self) -> bool {
        self.received_response.get()
    }
}

struct Env {
    queue: TaskQueue,
    host: Rc<TestHost>,
    fallback: Rc<FallbackFactory>,
}

impl Env {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            host: Rc::new(TestHost::default()),
            fallback: Rc::new(FallbackFactory::default()),
        }
    }

    fn factory(
        &self,
        client_receiver: PendingReceiver<dyn URLLoaderClient>,
        is_main_resource: bool,
    ) -> Factory {
        Factory::new(
            client_receiver,
            self.fallback.clone(),
            is_main_resource,
            self.queue.clone(),
            self.host.clone(),
        )
    }

    /// `factory.Clone(factory_remote.BindNewPipeAndPassReceiver())`.
    fn clone_factory(&self, factory: &Factory) -> Remote<dyn URLLoaderFactory> {
        let (remote, receiver) = pipe::<dyn URLLoaderFactory>(&self.queue);
        URLLoaderFactory::clone(factory, receiver);
        remote.bind()
    }

    fn run(&self) {
        self.queue.run_until_idle();
    }
}

fn request(url: &str) -> URLRequest {
    URLRequest {
        url: Url {
            url: url.to_owned(),
        },
        ..Default::default()
    }
}

/// Sends `CreateLoaderAndStart` to the factory with `client`. Returns the remote
/// of the loader, which the test uses to send its calls.
fn start_loader(
    env: &Env,
    factory_remote: &Remote<dyn URLLoaderFactory>,
    url: &str,
    client: PendingRemote<dyn URLLoaderClient>,
) -> Remote<dyn URLLoader> {
    let (loader_remote, loader_receiver) = pipe::<dyn URLLoader>(&env.queue);
    let req = request(url);
    factory_remote.call(move |factory| {
        factory.create_loader_and_start(
            loader_receiver,
            0,
            0,
            req,
            client,
            MutableNetworkTrafficAnnotationTag::default(),
        );
    });
    env.run();
    loader_remote.bind()
}

#[test]
fn set_priority_forwarded() {
    let env = Env::new();
    let (_client_remote, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let factory = env.factory(client_receiver, true);
    let loader_receiver = factory.init_url_loader_new_pipe_and_pass_receiver();
    let mock_loader = MockURLLoader::new(loader_receiver);
    let factory_remote = env.clone_factory(&factory);

    let (client, _client_receiver_for_request) = pipe::<dyn URLLoaderClient>(&env.queue);
    let loader = start_loader(
        &env,
        &factory_remote,
        "https://example.com/navigation",
        client,
    );

    // Call SetPriority on the renderer remote. It should be forwarded.
    loader.call(|loader| loader.set_priority(RequestPriority::kHighest, 0));
    env.run();

    assert!(mock_loader.state.called_set_priority.get());
    assert_eq!(
        mock_loader.state.priority.get(),
        Some(RequestPriority::kHighest)
    );
}

#[test]
fn follow_redirect_blocked() {
    let env = Env::new();
    let (_client_remote, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let factory = env.factory(client_receiver, true);
    let loader_receiver = factory.init_url_loader_new_pipe_and_pass_receiver();
    let mock_loader = MockURLLoader::new(loader_receiver);
    let factory_remote = env.clone_factory(&factory);

    let (client, _client_receiver_for_request) = pipe::<dyn URLLoaderClient>(&env.queue);
    let loader = start_loader(
        &env,
        &factory_remote,
        "https://example.com/navigation",
        client,
    );

    // Call FollowRedirect on the renderer remote. It should be blocked.
    loader.call(|loader| loader.follow_redirect(Default::default(), None));
    env.run();

    assert_eq!(
        env.host.bad_messages.borrow().as_slice(),
        ["URLLoaderProxy: FollowRedirect is forbidden from renderer."]
    );
    assert!(!mock_loader.state.called_follow_redirect.get());
}

#[test]
fn subresource_fuses_directly() {
    let env = Env::new();
    let (_client_remote, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    // is_main_resource = false (subresource)
    let factory = env.factory(client_receiver, false);
    let loader_receiver = factory.init_url_loader_new_pipe_and_pass_receiver();
    let mock_loader = MockURLLoader::new(loader_receiver);
    let factory_remote = env.clone_factory(&factory);

    let (client, _client_receiver_for_request) = pipe::<dyn URLLoaderClient>(&env.queue);
    let loader = start_loader(
        &env,
        &factory_remote,
        "https://example.com/subresource",
        client,
    );

    // Call FollowRedirect. It should be forwarded directly and NOT blocked.
    loader.call(|loader| loader.follow_redirect(Default::default(), None));
    env.run();

    assert!(mock_loader.state.called_follow_redirect.get());
    assert!(env.host.bad_messages.borrow().is_empty());
}

#[test]
fn take_url_loader_before_create_loader_and_start() {
    let env = Env::new();
    let (_client_remote, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let factory = env.factory(client_receiver, false);
    let loader_receiver = factory.init_url_loader_new_pipe_and_pass_receiver();
    let mock_loader = MockURLLoader::new(loader_receiver);

    let taken_loader = factory
        .take_url_loader()
        .expect("the loader is not fused yet")
        .bind();
    assert!(taken_loader.is_connected());
    taken_loader.call(|loader| loader.follow_redirect(Default::default(), None));
    env.run();
    assert!(mock_loader.state.called_follow_redirect.get());

    // A subsequent CreateLoaderAndStart() (e.g. from waitUntil) delegates to
    // `fallback_factory_`.
    let factory_remote = env.clone_factory(&factory);
    let (client, _client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let _fallback_loader = start_loader(
        &env,
        &factory_remote,
        "https://example.com/subresource",
        client,
    );

    assert_eq!(1, env.fallback.num_pending());
}

#[test]
fn disconnect_before_fuse_closes_client_immediately() {
    let env = Env::new();
    env.host.features.borrow_mut().set_enabled(
        &SERVICE_WORKER_RACE_NETWORK_REQUEST_CLOSE_UNCONSUMED_CLIENT_PIPE,
        true,
    );
    let (client_pending, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let client_remote = client_pending.bind();
    let factory = env.factory(client_receiver, true);
    let factory_remote = env.clone_factory(&factory);

    // Dropping the factory remote without calling `CreateLoaderAndStart` closes
    // `client_receiver_` immediately so the browser aborts any unconsumed stream.
    drop(factory_remote);
    env.run();

    assert!(!client_remote.is_connected());
}

#[test]
fn disconnect_after_fuse_leaves_fused_client_connected() {
    let env = Env::new();
    env.host.features.borrow_mut().set_enabled(
        &SERVICE_WORKER_RACE_NETWORK_REQUEST_CLOSE_UNCONSUMED_CLIENT_PIPE,
        true,
    );
    let (client_pending, client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
    let client_remote = client_pending.bind();
    let factory = env.factory(client_receiver, true);
    let _mock_loader = MockURLLoader::new(factory.init_url_loader_new_pipe_and_pass_receiver());
    let factory_remote = env.clone_factory(&factory);

    let fused_client = TestURLLoaderClient::default();
    let _loader = start_loader(
        &env,
        &factory_remote,
        "https://example.com/navigation",
        fused_client.create_remote(&env.queue),
    );

    // Dropping the factory remote after `CreateLoaderAndStart` fused the pipes
    // must not disturb the fused client channel.
    drop(factory_remote);
    env.run();

    client_remote.call(|client| {
        // `network::CreateURLResponseHead(net::HTTP_OK)`: the status line and the
        // `Content-type` header, as `AssembleRawHeaders` writes them, with a NUL
        // byte at the end of each line and one more at the end of the block.
        let head = URLResponseHead {
            headers: Some(HttpResponseHeaders {
                headers: b"HTTP/1.1 200 OK\0Content-type: text/html\0\0".to_vec(),
            }),
            ..Default::default()
        };
        client.on_receive_response(head, None, None);
    });
    env.run();

    assert!(fused_client.has_received_response());
    assert!(client_remote.is_connected());
}
