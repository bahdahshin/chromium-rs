// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/content_decoding_interceptor.{h,cc}`.
//!
//! The interceptor sits between a URL loader and its client, and decodes the
//! response body (gzip, brotli, zstd) on the way. The body is read from a data
//! pipe, decoded with a `net::FilterSourceStream` chain, and written to a second
//! data pipe that the client reads.
//!
//! Differences from the C++:
//!
//! - The C++ class is a static interface. Here the functions are methods of
//!   [`ContentDecodingInterceptor`], which holds what the C++ reads from globals:
//!   the feature list, the UMA histograms, the decoders, and whether the process
//!   is the browser process.
//! - The decoders are the [`DecodingSourceStreamFactory`] of `net-dns-s2`. No
//!   brotli, gzip or zstd decoder is in the tree.
//! - Mojo pipes run on a [`TaskQueue`], as in the other crates. The worker task
//!   runner of the C++ is a `TaskQueue` that the caller gives.
//! - The data pipes of `chromium-mojom` do not notify. The watchers of this
//!   module check their pipes again every millisecond of the task queue's time
//!   while they are armed.
//! - The functions that take an endpoint or a body take them by value and give
//!   back the new ones, where the C++ modifies a `ScopedDataPipeConsumerHandle&`
//!   or a `URLLoaderClientEndpointsPtr&` in place.
//! - The `NOTREACHED()` methods of the interceptor drop the message in Rust,
//!   because the peer can send it and a peer message must not panic.
//! - A `CHECK` on a caller's argument is an `assert!`. A negative pipe size in
//!   the feature parameter uses the default size, where the C++ `CHECK`s.
//! - When the decoders for `types` cannot be made, the body is finished with
//!   `ERR_CONTENT_DECODING_FAILED`. The C++ passes a null stream on.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver, PendingRemote,
    Receiver, Remote,
};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::network_service::NetworkService;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::source_type::SourceType;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url;
use net_base_s2::net_error_list::{
    ERR_CONTENT_DECODING_FAILED, ERR_FAILED, ERR_INSUFFICIENT_RESOURCES, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s2::filter::filter_source_stream::{
    create_decoding_source_stream, DecodingSourceStreamFactory,
};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s15::source_type_mojom_traits::source_type_to_mojom;
use services_network_s4::data_pipe_to_source_stream::{
    DataPipeConsumerHandle, DataPipeToSourceStream, MojoResult, SimpleWatcher, WritableIOBuffer,
};
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::features::{
    RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING,
    RENDERER_SIDE_CONTENT_DECODING_PIPE_SIZE,
};
use services_network_s7::loading_params::{
    get_data_pipe_default_allocation_size, DataPipeAllocationSize,
};
use services_network_s9::net_adapters::DataPipeProducerHandle;
use services_network_s9::source_stream_to_data_pipe::SourceStreamToDataPipe;

/// `ContentDecodingInterceptor::DataPipePair`: the producer that the
/// interceptor writes into, and the consumer that the caller reads from.
pub type DataPipePair = (DataPipeProducer, DataPipeConsumer);

/// The largest read of the body pipe, in bytes.
const READ_CHUNK_SIZE: usize = 64 * 1024;

/// How often an armed watcher looks at its pipe again.
const POLL_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// `ContentDecodingInterceptor::ClientType`: the component that asks for a
/// data pipe. It names the UMA histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientType {
    Test,
    URLLoaderThrottle,
    CommitNavigation,
    Download,
    NavigationPreload,
    SignedExchange,
    DevTools,
}

impl ClientType {
    /// The suffix of the histogram names, from `kClientTypeToMetricsSuffix`.
    fn metrics_suffix(self) -> &'static str {
        match self {
            ClientType::Test => "Test",
            ClientType::URLLoaderThrottle => "URLLoaderThrottle",
            ClientType::CommitNavigation => "CommitNavigation",
            ClientType::Download => "Download",
            ClientType::NavigationPreload => "NavigationPreload",
            ClientType::SignedExchange => "SignedExchange",
            ClientType::DevTools => "DevTools",
        }
    }
}

/// `ContentDecodingInterceptor::SetIsNetworkServiceRunningInTheCurrentProcessKey`.
/// The C++ constructor is private, and only `NetworkService` is a friend. This
/// crate cannot express that, so only the network service's code should make
/// one.
#[derive(Clone, Copy, Debug, Default)]
pub struct SetIsNetworkServiceRunningInTheCurrentProcessKey(());

/// The calls that the decoding functions make on the network service. A
/// `mojo::Remote<NetworkService>` implements it, and so does a fake in tests.
pub trait ContentDecodingNetworkService {
    /// `NetworkService::DecodeContentEncoding`. `callback` gets the result.
    fn decode_content_encoding(
        &self,
        content_encoding_types: Vec<SourceType>,
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
        callback: Box<dyn FnOnce(i32)>,
    );

    /// `NetworkService::InterceptUrlLoaderForBodyDecoding`. It has the eight
    /// arguments of the mojom method.
    #[allow(clippy::too_many_arguments)]
    fn intercept_url_loader_for_body_decoding(
        &self,
        content_encoding_types: Vec<SourceType>,
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
        source_url_loader: PendingRemote<dyn URLLoader>,
        source_url_loader_client: PendingReceiver<dyn URLLoaderClient>,
        dest_url_loader: PendingReceiver<dyn URLLoader>,
        dest_url_loader_client: PendingRemote<dyn URLLoaderClient>,
    );
}

impl ContentDecodingNetworkService for Remote<dyn NetworkService> {
    fn decode_content_encoding(
        &self,
        content_encoding_types: Vec<SourceType>,
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.call(move |service| {
            service.decode_content_encoding(
                content_encoding_types,
                source_body,
                dest_body,
                callback,
            )
        });
    }

    fn intercept_url_loader_for_body_decoding(
        &self,
        content_encoding_types: Vec<SourceType>,
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
        source_url_loader: PendingRemote<dyn URLLoader>,
        source_url_loader_client: PendingReceiver<dyn URLLoaderClient>,
        dest_url_loader: PendingReceiver<dyn URLLoader>,
        dest_url_loader_client: PendingRemote<dyn URLLoaderClient>,
    ) {
        self.call(move |service| {
            service.intercept_url_loader_for_body_decoding(
                content_encoding_types,
                source_body,
                dest_body,
                source_url_loader,
                source_url_loader_client,
                dest_url_loader,
                dest_url_loader_client,
            )
        });
    }
}

/// The pipes of one body interception. The C++ `Intercept` takes them as eight
/// arguments.
pub struct InterceptPipes {
    /// The body that the original URL loader writes.
    pub source_body: DataPipeConsumer,
    /// The pipe that the decoded body is written to.
    pub dest_body: DataPipeProducer,
    /// The original URL loader, which the interceptor forwards priorities to.
    pub source_url_loader: PendingRemote<dyn URLLoader>,
    /// The original client, which sends messages to the interceptor.
    pub source_url_loader_client: PendingReceiver<dyn URLLoaderClient>,
    /// The URL loader that the caller uses.
    pub dest_url_loader: PendingReceiver<dyn URLLoader>,
    /// The client that the caller receives messages on.
    pub dest_url_loader_client: PendingRemote<dyn URLLoaderClient>,
}

/// `ContentDecodingInterceptor`: the static functions of the C++ class, with
/// the state that they read from globals.
pub struct ContentDecodingInterceptor {
    features: FeatureList,
    decoders: Rc<dyn DecodingSourceStreamFactory>,
    histograms: Histograms,
    is_browser_process: bool,
    network_service_in_current_process: Cell<bool>,
}

impl ContentDecodingInterceptor {
    /// Makes the functions of one process. `is_browser_process` is true in the
    /// browser process, where decoding is allowed only if the network service
    /// runs in the same process.
    pub fn new(
        features: FeatureList,
        decoders: Rc<dyn DecodingSourceStreamFactory>,
        histograms: Histograms,
        is_browser_process: bool,
    ) -> Self {
        Self {
            features,
            decoders,
            histograms,
            is_browser_process,
            network_service_in_current_process: Cell::new(false),
        }
    }

    /// `CreateDataPipePair(client_type)`. Returns `None` if the feature forces
    /// a failure for testing, or if the pipe cannot be made.
    pub fn create_data_pipe_pair(&self, client_type: ClientType) -> Option<DataPipePair> {
        if RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING.get(&self.features) {
            return None;
        }
        let started = Instant::now();
        let (producer, consumer) = bindings::data_pipe(self.renderer_side_pipe_size());
        let suffix = client_type.metrics_suffix();
        self.histograms.record(
            &format!("Network.ContentDecodingInterceptor.CreateDataPipeSuccess.{suffix}"),
            1,
        );
        let elapsed = i64::try_from(started.elapsed().as_micros()).unwrap_or(i64::MAX);
        self.histograms.record(
            &format!("Network.ContentDecodingInterceptor.CreateDataPipeSuccessTime.{suffix}"),
            elapsed,
        );
        Some((producer, consumer))
    }

    /// `GetRendererSideContentDecodingPipeSize()`. A zero or negative parameter
    /// means the default size.
    fn renderer_side_pipe_size(&self) -> usize {
        let value = RENDERER_SIDE_CONTENT_DECODING_PIPE_SIZE.get(&self.features);
        if let Ok(size) = usize::try_from(value) {
            if size != 0 {
                return size;
            }
        }
        let default =
            get_data_pipe_default_allocation_size(DataPipeAllocationSize::LargerSizeIfPossible);
        usize::try_from(default).unwrap_or(usize::MAX)
    }

    /// `Intercept(types, endpoints, body, data_pipe_pair, worker)`. Returns the
    /// endpoints and the body that the caller uses now. The original ones go to
    /// the interceptor.
    ///
    /// # Panics
    ///
    /// Panics if `types` is empty, as the C++ `CHECK` does.
    pub fn intercept(
        &self,
        types: &[SourceStreamType],
        endpoints: URLLoaderClientEndpoints,
        body: DataPipeConsumer,
        data_pipe_pair: DataPipePair,
        worker: &TaskQueue,
    ) -> (URLLoaderClientEndpoints, DataPipeConsumer) {
        let mut endpoints = endpoints;
        let mut body = body;
        self.intercept_with_swap(
            types,
            data_pipe_pair,
            |new_endpoints, new_body| {
                std::mem::swap(&mut endpoints, new_endpoints);
                std::mem::swap(&mut body, new_body);
            },
            worker,
        );
        (endpoints, body)
    }

    /// `Intercept(types, data_pipe_pair, swap_callback, worker)`. `swap_callback`
    /// gets the endpoints and the body that the caller will use. It swaps them
    /// with the ones it keeps, and the interceptor then takes what is left.
    ///
    /// # Panics
    ///
    /// Panics if `types` is empty, as the C++ `CHECK` does.
    pub fn intercept_with_swap(
        &self,
        types: &[SourceStreamType],
        data_pipe_pair: DataPipePair,
        swap_callback: impl FnOnce(&mut URLLoaderClientEndpoints, &mut DataPipeConsumer),
        worker: &TaskQueue,
    ) {
        assert!(!types.is_empty(), "CHECK(!types.empty()) failed");
        let (producer, consumer) = data_pipe_pair;
        let (dest_loader_remote, dest_loader_receiver) = bindings::pipe::<dyn URLLoader>(worker);
        let (dest_client_remote, dest_client_receiver) =
            bindings::pipe::<dyn URLLoaderClient>(worker);
        let mut endpoints = URLLoaderClientEndpoints {
            url_loader: dest_loader_remote,
            url_loader_client: dest_client_receiver,
        };
        let mut body = consumer;
        swap_callback(&mut endpoints, &mut body);
        self.intercept_pipes(
            types,
            InterceptPipes {
                source_body: body,
                dest_body: producer,
                source_url_loader: endpoints.url_loader,
                source_url_loader_client: endpoints.url_loader_client,
                dest_url_loader: dest_loader_receiver,
                dest_url_loader_client: dest_client_remote,
            },
            worker,
        );
    }

    /// `Intercept(types, source_body, dest_body, ..., worker)`. The interceptor is
    /// created and started on `worker`.
    ///
    /// # Panics
    ///
    /// Panics if the process may not decode, as the C++ `CHECK` does.
    pub fn intercept_pipes(
        &self,
        types: &[SourceStreamType],
        pipes: InterceptPipes,
        worker: &TaskQueue,
    ) {
        assert!(
            self.is_in_content_decoding_allowed_process(),
            "CHECK(IsInContentDecodingAllowedProcess()) failed"
        );
        let types = types.to_vec();
        let features = self.features.clone();
        let decoders = Rc::clone(&self.decoders);
        let task_queue = worker.clone();
        worker.post(move || {
            create_and_start(&features, decoders, &types, pipes, task_queue);
        });
    }

    /// `InterceptOnNetworkService(network_service, types, endpoints, body,
    /// data_pipe_pair)`. The network service decodes the body. The new pipes are
    /// made on `queue`.
    pub fn intercept_on_network_service(
        &self,
        network_service: &dyn ContentDecodingNetworkService,
        types: &[SourceStreamType],
        endpoints: URLLoaderClientEndpoints,
        body: DataPipeConsumer,
        data_pipe_pair: DataPipePair,
        queue: &TaskQueue,
    ) -> (URLLoaderClientEndpoints, DataPipeConsumer) {
        let (producer, consumer) = data_pipe_pair;
        let (new_loader_remote, new_loader_receiver) = bindings::pipe::<dyn URLLoader>(queue);
        let (new_client_remote, new_client_receiver) = bindings::pipe::<dyn URLLoaderClient>(queue);
        network_service.intercept_url_loader_for_body_decoding(
            source_type_list_to_mojom(types),
            body,
            producer,
            endpoints.url_loader,
            endpoints.url_loader_client,
            new_loader_receiver,
            new_client_remote,
        );
        let endpoints = URLLoaderClientEndpoints {
            url_loader: new_loader_remote,
            url_loader_client: new_client_receiver,
        };
        (endpoints, consumer)
    }

    /// `DecodeOnNetworkService(network_service, types, body, client_type,
    /// callback)`. Returns the body that the caller reads now. `callback` gets
    /// `ERR_FAILED` if the network service does not answer, and it is run once.
    pub fn decode_on_network_service(
        &self,
        network_service: &dyn ContentDecodingNetworkService,
        types: &[SourceStreamType],
        body: DataPipeConsumer,
        client_type: ClientType,
        callback: Box<dyn FnOnce(i32)>,
    ) -> DataPipeConsumer {
        let Some((producer, consumer)) = self.create_data_pipe_pair(client_type) else {
            callback(ERR_INSUFFICIENT_RESOURCES);
            return body;
        };
        let callback = wrap_with_default_invoke(callback, ERR_FAILED);
        network_service.decode_content_encoding(
            source_type_list_to_mojom(types),
            body,
            producer,
            callback,
        );
        consumer
    }

    /// `SetIsNetworkServiceRunningInTheCurrentProcess(value, key)`.
    pub fn set_is_network_service_running_in_the_current_process(
        &self,
        value: bool,
        _key: SetIsNetworkServiceRunningInTheCurrentProcessKey,
    ) {
        self.network_service_in_current_process.set(value);
    }

    /// `IsInContentDecodingAllowedProcess()`: allowed if the network service runs
    /// here, and in every process that is not the browser process.
    fn is_in_content_decoding_allowed_process(&self) -> bool {
        self.network_service_in_current_process.get() || !self.is_browser_process
    }
}

/// `network::mojom::SourceType` for each stream type, through the typemap of
/// `source_type_mojom_traits`.
fn source_type_list_to_mojom(types: &[SourceStreamType]) -> Vec<SourceType> {
    types
        .iter()
        .map(|&stream_type| source_type_to_mojom(stream_type))
        .collect()
}

/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun`: the returned callback runs
/// `callback` with its argument. If it is dropped without running, `callback`
/// runs with `default`.
fn wrap_with_default_invoke(callback: Box<dyn FnOnce(i32)>, default: i32) -> Box<dyn FnOnce(i32)> {
    let guard = DefaultInvoke {
        callback: Some(callback),
        default,
    };
    Box::new(move |result: i32| {
        let mut guard = guard;
        guard.run(result);
    })
}

/// The state of [`wrap_with_default_invoke`].
struct DefaultInvoke {
    callback: Option<Box<dyn FnOnce(i32)>>,
    default: i32,
}

impl DefaultInvoke {
    fn run(&mut self, result: i32) {
        if let Some(callback) = self.callback.take() {
            callback(result);
        }
    }
}

impl Drop for DefaultInvoke {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(self.default);
        }
    }
}

/// The pieces of the interceptor that run on the worker queue.
fn create_and_start(
    features: &FeatureList,
    decoders: Rc<dyn DecodingSourceStreamFactory>,
    types: &[SourceStreamType],
    pipes: InterceptPipes,
    worker: TaskQueue,
) {
    let interceptor = Rc::new(Interceptor {
        features: features.clone(),
        decoders,
        worker,
        source_url_loader: pipes.source_url_loader.bind(),
        destination_url_loader_client: pipes.dest_url_loader_client.bind(),
        source_url_client_receiver: RefCell::new(None),
        dest_url_loader_receiver: RefCell::new(None),
        source_stream_to_data_pipe: RefCell::new(None),
        decode_result: Cell::new(None),
        completion_status: RefCell::new(None),
    });

    // The interceptor is owned by the receiver of the destination URL loader, as
    // `MakeSelfOwnedReceiver` does. The receiver's target holds only a `Weak`.
    // The disconnect handler holds the strong reference, and it runs when the
    // caller closes its end.
    let destination: Rc<dyn URLLoader> = Rc::new(DestinationUrlLoader {
        interceptor: Rc::downgrade(&interceptor),
    });
    let dest_receiver = pipes.dest_url_loader.bind(destination);
    let owner = Rc::clone(&interceptor);
    dest_receiver.set_disconnect_handler(move || drop(owner));
    *interceptor.dest_url_loader_receiver.borrow_mut() = Some(dest_receiver);

    let source: Rc<dyn URLLoaderClient> = Rc::new(SourceUrlLoaderClient {
        interceptor: Rc::downgrade(&interceptor),
    });
    let source_receiver = pipes.source_url_loader_client.bind(source);
    *interceptor.source_url_client_receiver.borrow_mut() = Some(source_receiver);

    interceptor.start(types, pipes.source_body, pipes.dest_body);
}

/// `ContentDecodingInterceptor::Interceptor`: a `URLLoaderClient` for the
/// original loader, and a `URLLoader` for the caller. It forwards the messages
/// of the one to the other, and decodes the body in between.
struct Interceptor {
    features: FeatureList,
    decoders: Rc<dyn DecodingSourceStreamFactory>,
    worker: TaskQueue,
    /// The original URL loader, for the priority changes.
    source_url_loader: Remote<dyn URLLoader>,
    /// The caller's client.
    destination_url_loader_client: Remote<dyn URLLoaderClient>,
    /// Receives the messages of the original client. Bound in `create_and_start`.
    source_url_client_receiver: RefCell<Option<Receiver<dyn URLLoaderClient>>>,
    /// Receives the calls of the caller. Bound in `create_and_start`.
    dest_url_loader_receiver: RefCell<Option<Receiver<dyn URLLoader>>>,
    /// The decoding pipe. Dropped when the decoding finishes.
    source_stream_to_data_pipe: RefCell<Option<Rc<SourceStreamToDataPipe>>>,
    /// The result of the decoding, once it finishes.
    decode_result: Cell<Option<DecodeResult>>,
    /// The completion status of the original loader, once it arrives.
    completion_status: RefCell<Option<URLLoaderCompletionStatus>>,
}

/// `Interceptor::DecodeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DecodeResult {
    net_err: i32,
    transferred_bytes: u64,
}

impl Interceptor {
    /// `Interceptor::Start`: decodes `source_body` into `dest_body`.
    fn start(
        self: &Rc<Self>,
        types: &[SourceStreamType],
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
    ) {
        let Some(pipe) = build_decoding_pipe(
            types,
            source_body,
            dest_body,
            self.decoders.as_ref(),
            &self.features,
            &self.worker,
        ) else {
            self.on_finish_decode(ERR_CONTENT_DECODING_FAILED);
            return;
        };
        *self.source_stream_to_data_pipe.borrow_mut() = Some(Rc::clone(&pipe));
        let weak = Rc::downgrade(self);
        pipe.start(Box::new(move |net_err: i32| {
            if let Some(interceptor) = weak.upgrade() {
                interceptor.on_finish_decode(net_err);
            }
        }));
    }

    /// `OnFinishDecode(net_err)`: the decoding finished.
    fn on_finish_decode(&self, net_err: i32) {
        let transferred_bytes = self
            .source_stream_to_data_pipe
            .borrow()
            .as_ref()
            .map_or(0, |pipe| pipe.transferred_bytes());
        self.decode_result.set(Some(DecodeResult {
            net_err,
            transferred_bytes,
        }));
        // The C++ resets `source_stream_to_data_pipe_` here. The borrow ends
        // before the pipe is dropped.
        let pipe = self.source_stream_to_data_pipe.borrow_mut().take();
        drop(pipe);
        self.maybe_send_on_complete();
    }

    /// `MaybeSendOnComplete()`: sends `OnComplete` to the caller once both the
    /// decoding and the original request are complete.
    fn maybe_send_on_complete(&self) {
        let Some(decode_result) = self.decode_result.get() else {
            return;
        };
        let Some(mut status) = self.completion_status.borrow().clone() else {
            return;
        };
        if status.error_code == OK {
            if decode_result.net_err != OK {
                status = from_error_code(decode_result.net_err, self.worker.now_ticks());
            } else {
                status.decoded_body_length = ByteSize {
                    size: decode_result.transferred_bytes,
                };
            }
        }
        self.destination_url_loader_client
            .call(move |client| client.on_complete(status));
    }

    /// `OnTransferSizeUpdated`: forwarded to the caller.
    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.destination_url_loader_client
            .call(move |client| client.on_transfer_size_updated(transfer_size_diff));
    }

    /// `OnComplete(status)` from the original loader.
    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        *self.completion_status.borrow_mut() = Some(status);
        self.maybe_send_on_complete();
    }

    /// `SetPriority`: forwarded to the original loader. Nothing happens if the
    /// original loader is not connected.
    fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        self.source_url_loader
            .call(move |loader| loader.set_priority(priority, intra_priority_value));
    }
}

/// The `URLLoaderClient` of the original loader. It holds a `Weak` to the
/// interceptor, so the receiver does not keep the interceptor alive.
struct SourceUrlLoaderClient {
    interceptor: Weak<Interceptor>,
}

impl URLLoaderClient for SourceUrlLoaderClient {
    /// The C++ `NOTREACHED()`: the interceptor exists only after the response, so
    /// the message is dropped.
    fn on_receive_early_hints(&self, _early_hints: EarlyHints) {}

    /// The C++ `NOTREACHED()`: the message is dropped.
    fn on_receive_response(
        &self,
        _head: URLResponseHead,
        _body: Option<DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
    }

    /// The C++ `NOTREACHED()`: the message is dropped.
    fn on_receive_redirect(&self, _redirect_info: URLRequestRedirectInfo, _head: URLResponseHead) {}

    /// The C++ `NOTREACHED()`: the message and its acknowledgement are dropped.
    fn on_upload_progress(
        &self,
        _current_position: i64,
        _total_size: i64,
        _ack_callback: Box<dyn FnOnce()>,
    ) {
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        if let Some(interceptor) = self.interceptor.upgrade() {
            interceptor.on_transfer_size_updated(transfer_size_diff);
        }
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        if let Some(interceptor) = self.interceptor.upgrade() {
            interceptor.on_complete(status);
        }
    }
}

/// The `URLLoader` that the caller uses. It holds a `Weak` to the interceptor.
struct DestinationUrlLoader {
    interceptor: Weak<Interceptor>,
}

impl URLLoader for DestinationUrlLoader {
    /// The C++ `NOTREACHED()`: redirects are handled before interception, so the
    /// call is dropped.
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<Url>,
    ) {
    }

    fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        if let Some(interceptor) = self.interceptor.upgrade() {
            interceptor.set_priority(priority, intra_priority_value);
        }
    }
}

/// Builds the decoding pipe of `Interceptor::Start`: the body is read from
/// `source`, decoded with `types`, and written to `dest`. The pipe is not
/// started. Returns `None` if the decoders cannot be made.
pub(crate) fn build_decoding_pipe(
    types: &[SourceStreamType],
    source: DataPipeConsumer,
    dest: DataPipeProducer,
    decoders: &dyn DecodingSourceStreamFactory,
    features: &FeatureList,
    worker: &TaskQueue,
) -> Option<Rc<SourceStreamToDataPipe>> {
    let body = Rc::new_cyclic(|weak: &Weak<RefCell<DataPipeToSourceStream>>| {
        let core = Rc::new(BodyWatchCore {
            shared: Rc::new(ConsumerShared {
                pipe: source,
                inbox: RefCell::new(Vec::new()),
                end_of_data: Cell::new(false),
            }),
            queue: worker.clone(),
            stream: weak.clone(),
            state: WatchState::default(),
        });
        RefCell::new(DataPipeToSourceStream::new(
            Box::new(ConsumerAdapter {
                shared: Rc::clone(&core.shared),
                staged: Vec::new(),
            }),
            Box::new(BodyWatcher(core)),
        ))
    });
    let body_source = Box::new(BodySource {
        stream: body,
        queue: worker.clone(),
    });
    let decoded = create_decoding_source_stream(body_source, types, decoders)?;

    let dest_shared = Rc::new(ProducerShared {
        pipe: dest,
        pending: RefCell::new(Vec::new()),
    });
    let slot: Rc<RefCell<Option<Weak<SourceStreamToDataPipe>>>> = Rc::new(RefCell::new(None));
    let dest_watcher = Box::new(DestWatcher(Rc::new(DestWatchCore {
        shared: Rc::clone(&dest_shared),
        queue: worker.clone(),
        pipe: Rc::clone(&slot),
        state: WatchState::default(),
    })));
    let pipe = Rc::new(SourceStreamToDataPipe::new(
        decoded,
        Box::new(ProducerAdapter(dest_shared)),
        dest_watcher,
        features.clone(),
    ));
    *slot.borrow_mut() = Some(Rc::downgrade(&pipe));
    Some(pipe)
}

/// The body pipe, read by the watcher and by the adapter. The watcher moves what
/// the pipe has into `inbox`, so the adapter can hand out a slice.
struct ConsumerShared {
    pipe: DataPipeConsumer,
    inbox: RefCell<Vec<u8>>,
    /// The producer is gone and every byte was read.
    end_of_data: Cell<bool>,
}

impl ConsumerShared {
    /// Reads from the pipe into the inbox, unless the inbox has data.
    fn refill(&self) {
        if self.end_of_data.get() || !self.inbox.borrow().is_empty() {
            return;
        }
        match self.pipe.read(READ_CHUNK_SIZE) {
            Ok(chunk) => self.inbox.borrow_mut().extend(chunk),
            Err(DataPipeError::ShouldWait) => {}
            Err(DataPipeError::Closed) => self.end_of_data.set(true),
        }
    }
}

/// `DataPipeConsumerHandle` for the body pipe, with two-phase reads.
struct ConsumerAdapter {
    shared: Rc<ConsumerShared>,
    /// The bytes of the last `begin_read_data`, which stay until `end_read_data`.
    staged: Vec<u8>,
}

impl DataPipeConsumerHandle for ConsumerAdapter {
    fn begin_read_data(&mut self) -> Result<&[u8], MojoResult> {
        if self.staged.is_empty() {
            self.shared.refill();
            self.staged = std::mem::take(&mut *self.shared.inbox.borrow_mut());
        }
        if !self.staged.is_empty() {
            return Ok(&self.staged);
        }
        if self.shared.end_of_data.get() {
            Err(MojoResult::FailedPrecondition)
        } else {
            Err(MojoResult::ShouldWait)
        }
    }

    fn end_read_data(&mut self, num_bytes_consumed: usize) {
        let count = num_bytes_consumed.min(self.staged.len());
        self.staged.drain(..count);
    }
}

/// The state of an armed watcher. A new arm or a cancel makes older polls stale.
#[derive(Default)]
struct WatchState {
    armed: Cell<bool>,
    generation: Cell<u64>,
}

impl WatchState {
    /// Arms the watcher, and returns the generation of this arm. Returns `None`
    /// if it is armed already.
    fn arm(&self) -> Option<u64> {
        if self.armed.get() {
            return None;
        }
        self.armed.set(true);
        self.generation.set(self.generation.get().wrapping_add(1));
        Some(self.generation.get())
    }

    fn cancel(&self) {
        self.armed.set(false);
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    fn is_current(&self, generation: u64) -> bool {
        self.armed.get() && self.generation.get() == generation
    }

    /// Disarms the watcher if `generation` is still current. Returns whether it was.
    fn fire(&self, generation: u64) -> bool {
        if self.is_current(generation) {
            self.armed.set(false);
            true
        } else {
            false
        }
    }
}

/// The body watcher's state, shared with its polls.
struct BodyWatchCore {
    shared: Rc<ConsumerShared>,
    queue: TaskQueue,
    stream: Weak<RefCell<DataPipeToSourceStream>>,
    state: WatchState,
}

/// `mojo::SimpleWatcher` of the body pipe, for readable and for peer closed.
struct BodyWatcher(Rc<BodyWatchCore>);

impl SimpleWatcher for BodyWatcher {
    fn arm_or_notify(&mut self) {
        let Some(generation) = self.0.state.arm() else {
            return;
        };
        let core = Rc::clone(&self.0);
        self.0.queue.post(move || poll_body(&core, generation));
    }

    fn cancel(&mut self) {
        self.0.state.cancel();
    }
}

/// One poll of an armed body watcher. Runs the callback of the stream once the
/// pipe is readable or closed, and polls again otherwise.
fn poll_body(core: &Rc<BodyWatchCore>, generation: u64) {
    if !core.state.is_current(generation) {
        return;
    }
    core.shared.refill();
    let result = if !core.shared.inbox.borrow().is_empty() {
        MojoResult::Ok
    } else if core.shared.end_of_data.get() {
        MojoResult::FailedPrecondition
    } else {
        let next = Rc::clone(core);
        core.queue
            .post_delayed(POLL_INTERVAL, move || poll_body(&next, generation));
        return;
    };
    if !core.state.fire(generation) {
        return;
    }
    if let Some(stream) = core.stream.upgrade() {
        stream.borrow_mut().on_readable(result);
    }
}

/// The source stream of the decoder chain: it reads the body through the
/// [`DataPipeToSourceStream`].
struct BodySource {
    stream: Rc<RefCell<DataPipeToSourceStream>>,
    queue: TaskQueue,
}

impl SourceStream for BodySource {
    fn stream_type(&self) -> SourceStreamType {
        self.stream.borrow().stream_type()
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        // A pending read completes in a task, so that the stream is not borrowed
        // while the caller's callback runs, and the caller may read again.
        let queue = self.queue.clone();
        let deferred: CompletionOnceCallback = Box::new(move |result: i32| {
            queue.post(move || callback(result));
        });
        let buffer: Rc<dyn WritableIOBuffer> = Rc::new(FillBuffer(dest_buffer));
        self.stream.borrow_mut().read(buffer, buffer_size, deferred)
    }

    fn description(&self) -> String {
        self.stream.borrow().description()
    }

    fn may_have_more_bytes(&self) -> bool {
        self.stream.borrow().may_have_more_bytes()
    }
}

/// The output of a body read, as a [`WritableIOBuffer`]. The bytes are filled
/// into the read's buffer, which the stream owns for one read.
struct FillBuffer(Rc<dyn IOBuffer>);

impl WritableIOBuffer for FillBuffer {
    fn size(&self) -> i32 {
        self.0.size()
    }

    fn copy_prefix_from(&self, src: &[u8]) {
        self.0.fill(src);
    }
}

/// The producer end of the decoded pipe, shared with the watcher.
struct ProducerShared {
    pipe: DataPipeProducer,
    /// Bytes that the pipe did not take yet.
    pending: RefCell<Vec<u8>>,
}

impl ProducerShared {
    /// Writes as many pending bytes as the pipe takes.
    fn flush(&self) {
        let mut pending = self.pending.borrow_mut();
        if pending.is_empty() {
            return;
        }
        if let Ok(written) = self.pipe.write(pending.as_slice()) {
            pending.drain(..written);
        }
    }

    /// `Ok` once nothing is pending, `FailedPrecondition` if the consumer is gone,
    /// and `None` while the pipe still waits.
    fn writable_result(&self) -> Option<MojoResult> {
        if self.pending.borrow().is_empty() {
            Some(MojoResult::Ok)
        } else if self.pipe.peer_closed() {
            Some(MojoResult::FailedPrecondition)
        } else {
            None
        }
    }
}

/// `DataPipeProducerHandle` for the decoded pipe. The pipe's free space is not
/// known, so `begin_write_data` promises the size asked for. The bytes that the
/// pipe does not take wait in `pending`, and no write begins while they wait.
struct ProducerAdapter(Rc<ProducerShared>);

impl DataPipeProducerHandle for ProducerAdapter {
    fn begin_write_data(&mut self, max_bytes: usize) -> Result<usize, MojoResult> {
        self.0.flush();
        if self.0.pipe.peer_closed() {
            return Err(MojoResult::FailedPrecondition);
        }
        if !self.0.pending.borrow().is_empty() {
            return Err(MojoResult::ShouldWait);
        }
        Ok(max_bytes)
    }

    fn end_write_data(&mut self, bytes: &[u8]) {
        self.0.pending.borrow_mut().extend_from_slice(bytes);
        self.0.flush();
    }
}

/// The state of the destination watcher, shared with its polls.
struct DestWatchCore {
    shared: Rc<ProducerShared>,
    queue: TaskQueue,
    /// The pipe that the watcher reports to. Set once the pipe is made.
    pipe: Rc<RefCell<Option<Weak<SourceStreamToDataPipe>>>>,
    state: WatchState,
}

/// `mojo::SimpleWatcher` of the decoded pipe, for writable and for peer closed.
struct DestWatcher(Rc<DestWatchCore>);

impl SimpleWatcher for DestWatcher {
    fn arm_or_notify(&mut self) {
        let Some(generation) = self.0.state.arm() else {
            return;
        };
        let core = Rc::clone(&self.0);
        self.0.queue.post(move || poll_dest(&core, generation));
    }

    fn cancel(&mut self) {
        self.0.state.cancel();
    }
}

/// One poll of an armed destination watcher. Reports to the pipe once it is
/// writable, and polls again otherwise.
fn poll_dest(core: &Rc<DestWatchCore>, generation: u64) {
    if !core.state.is_current(generation) {
        return;
    }
    core.shared.flush();
    let Some(result) = core.shared.writable_result() else {
        let next = Rc::clone(core);
        core.queue
            .post_delayed(POLL_INTERVAL, move || poll_dest(&next, generation));
        return;
    };
    if !core.state.fire(generation) {
        return;
    }
    let pipe = core.pipe.borrow().as_ref().and_then(Weak::upgrade);
    if let Some(pipe) = pipe {
        pipe.on_data_pipe_writable(result);
    }
}
