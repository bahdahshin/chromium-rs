// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `content_decoding_interceptor`, ported from
//! `services/network/public/cpp/content_decoding_interceptor_unittest.cc`.
//!
//! Three of the 14 C++ tests are not ported: `SimpleGzip`, `SimpleGzipBrotli`
//! and `WrongContentType` read `google.gz` or `google.gz.br`, which are not in
//! the tree.
//!
//! The decoders are fakes. [`FixtureDecoder`] accepts exactly the encoded bytes
//! of one fixture, and writes its plain text. So these tests check the pipes,
//! the completion and the results of the interceptor. They do not check the
//! brotli or zstd codecs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote, Receiver, Remote,
};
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
    Error, ERR_CONTENT_DECODING_FAILED, ERR_FAILED, ERR_INSUFFICIENT_RESOURCES, OK,
};
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s2::filter::filter_source_stream::{
    DecodingSourceStreamFactory, FilterSourceStream, FilterSourceStreamImpl,
};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s15::source_type_mojom_traits::source_type_from_mojom;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::features::{
    RENDERER_SIDE_CONTENT_DECODING, RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING,
};

use crate::content_decoding_interceptor::{
    build_decoding_pipe, ClientType, ContentDecodingInterceptor, ContentDecodingNetworkService,
    InterceptPipes,
};

/// `google.txt`: the plain text of the fixtures.
const PLAIN_TEXT: &[u8] = include_bytes!("../tests/data/decoder/google.txt");
/// `google.br`: the plain text, compressed with brotli.
const BROTLI_DATA: &[u8] = include_bytes!("../tests/data/decoder/google.br");
/// `google.zst`: the plain text, compressed with zstd.
const ZSTD_DATA: &[u8] = include_bytes!("../tests/data/decoder/google.zst");

/// `FilterSourceStreamImpl` that accepts exactly one encoded input, and writes
/// its plain text once the input has ended. Any other input is a decoding error.
struct FixtureDecoder {
    stream_type: SourceStreamType,
    encoded: &'static [u8],
    plain: &'static [u8],
    received: Vec<u8>,
    written: usize,
}

impl FilterSourceStreamImpl for FixtureDecoder {
    fn filter_data(
        &mut self,
        output_buffer: &dyn IOBuffer,
        output_buffer_size: usize,
        input_buffer: &dyn IOBuffer,
        input_buffer_size: usize,
        consumed_bytes: &mut usize,
        upstream_eof_reached: bool,
    ) -> Result<usize, Error> {
        self.received
            .extend_from_slice(input_buffer.first(input_buffer_size));
        *consumed_bytes = input_buffer_size;
        if !upstream_eof_reached {
            return Ok(0);
        }
        if self.received != self.encoded {
            return Err(ERR_CONTENT_DECODING_FAILED);
        }
        let remaining = &self.plain[self.written..];
        if remaining.is_empty() {
            return Ok(0);
        }
        let count = remaining.len().min(output_buffer_size);
        output_buffer.fill(&remaining[..count]);
        self.written += count;
        Ok(count)
    }

    fn get_type_as_string(&self) -> String {
        format!("Fixture{:?}", self.stream_type)
    }
}

/// The decoders of the tests: brotli and zstd accept their fixture.
struct FixtureDecoders;

impl DecodingSourceStreamFactory for FixtureDecoders {
    fn create_brotli_source_stream(
        &self,
        upstream: Box<dyn SourceStream>,
    ) -> Option<Box<dyn SourceStream>> {
        let decoder = FixtureDecoder {
            stream_type: SourceStreamType::Brotli,
            encoded: BROTLI_DATA,
            plain: PLAIN_TEXT,
            received: Vec::new(),
            written: 0,
        };
        Some(Box::new(FilterSourceStream::new(
            SourceStreamType::Brotli,
            upstream,
            Box::new(decoder),
        )))
    }

    /// There is no gzip fixture in the tree, so there is no gzip decoder.
    fn create_gzip_source_stream(
        &self,
        _upstream: Box<dyn SourceStream>,
        _stream_type: SourceStreamType,
    ) -> Option<Box<dyn SourceStream>> {
        None
    }

    fn create_zstd_source_stream(
        &self,
        upstream: Box<dyn SourceStream>,
    ) -> Option<Box<dyn SourceStream>> {
        let decoder = FixtureDecoder {
            stream_type: SourceStreamType::Zstd,
            encoded: ZSTD_DATA,
            plain: PLAIN_TEXT,
            received: Vec::new(),
            written: 0,
        };
        Some(Box::new(FilterSourceStream::new(
            SourceStreamType::Zstd,
            upstream,
            Box::new(decoder),
        )))
    }
}

/// The network service of the `DecodeOnNetworkService` tests. The real service
/// is not ported. Its decoding is the same pipe as the interceptor's.
struct FakeNetworkService {
    queue: TaskQueue,
    decoders: Rc<dyn DecodingSourceStreamFactory>,
    features: FeatureList,
    interceptor: ContentDecodingInterceptor,
}

impl FakeNetworkService {
    fn new(queue: &TaskQueue) -> Self {
        let decoders: Rc<dyn DecodingSourceStreamFactory> = Rc::new(FixtureDecoders);
        let features = FeatureList::default();
        Self {
            queue: queue.clone(),
            interceptor: ContentDecodingInterceptor::new(
                features.clone(),
                Rc::clone(&decoders),
                Histograms::default(),
                false,
            ),
            decoders,
            features,
        }
    }
}

impl ContentDecodingNetworkService for FakeNetworkService {
    fn decode_content_encoding(
        &self,
        content_encoding_types: Vec<SourceType>,
        source_body: DataPipeConsumer,
        dest_body: DataPipeProducer,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        let types: Vec<SourceStreamType> = content_encoding_types
            .into_iter()
            .map(source_type_from_mojom)
            .collect();
        let Some(pipe) = build_decoding_pipe(
            &types,
            source_body,
            dest_body,
            self.decoders.as_ref(),
            &self.features,
            &self.queue,
        ) else {
            callback(ERR_CONTENT_DECODING_FAILED);
            return;
        };
        // The pipe lives until it completes, as the service's own object does.
        let keep = Rc::clone(&pipe);
        pipe.start(Box::new(move |result: i32| {
            drop(keep);
            callback(result);
        }));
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
        let types: Vec<SourceStreamType> = content_encoding_types
            .into_iter()
            .map(source_type_from_mojom)
            .collect();
        self.interceptor.intercept_pipes(
            &types,
            InterceptPipes {
                source_body,
                dest_body,
                source_url_loader,
                source_url_loader_client,
                dest_url_loader,
                dest_url_loader_client,
            },
            &self.queue,
        );
    }
}

/// A `URLLoaderClient` that records what it receives.
#[derive(Default)]
struct RecordingClient {
    completions: RefCell<Vec<URLLoaderCompletionStatus>>,
    transfer_size_diffs: RefCell<Vec<i32>>,
}

impl URLLoaderClient for RecordingClient {
    fn on_receive_early_hints(&self, _early_hints: EarlyHints) {}

    fn on_receive_response(
        &self,
        _head: URLResponseHead,
        _body: Option<DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
    }

    fn on_receive_redirect(&self, _redirect_info: URLRequestRedirectInfo, _head: URLResponseHead) {}

    fn on_upload_progress(
        &self,
        _current_position: i64,
        _total_size: i64,
        _ack_callback: Box<dyn FnOnce()>,
    ) {
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.transfer_size_diffs
            .borrow_mut()
            .push(transfer_size_diff);
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        self.completions.borrow_mut().push(status);
    }
}

/// A `URLLoader` that records the priorities it is given.
#[derive(Default)]
struct MockURLLoader {
    priorities: RefCell<Vec<(RequestPriority, i32)>>,
}

impl URLLoader for MockURLLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<Url>,
    ) {
    }

    fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        self.priorities
            .borrow_mut()
            .push((priority, intra_priority_value));
    }
}

/// Runs the queue until `done` holds. The time moves a millisecond at a time, so
/// that the polls of the watchers run.
fn run_until(queue: &TaskQueue, mut done: impl FnMut() -> bool) {
    for _ in 0..100_000 {
        queue.run_until_idle();
        if done() {
            return;
        }
        queue.fast_forward_by(TimeDelta::from_millis(1));
    }
    panic!("the condition did not hold");
}

/// Writes all of `data`, as the C++ `WriteAllData` does.
fn write_all(producer: &DataPipeProducer, data: &[u8]) {
    assert_eq!(producer.write_all_or_none(data), Ok(true));
}

/// Reads the pipe until its producer is gone, and returns the bytes.
fn read_data_pipe(queue: &TaskQueue, consumer: &DataPipeConsumer) -> Vec<u8> {
    let mut data = Vec::new();
    let mut finished = false;
    run_until(queue, || {
        loop {
            match consumer.read(4096) {
                Ok(chunk) if !chunk.is_empty() => data.extend(chunk),
                Ok(_) | Err(bindings::DataPipeError::ShouldWait) => break,
                Err(bindings::DataPipeError::Closed) => {
                    finished = true;
                    break;
                }
            }
        }
        finished
    });
    data
}

/// A data pipe that holds `encoded`, with its producer closed.
fn pipe_with_data(encoded: &[u8]) -> DataPipeConsumer {
    let (producer, consumer) = bindings::data_pipe(encoded.len());
    write_all(&producer, encoded);
    drop(producer);
    consumer
}

fn ok_status(queue: &TaskQueue) -> URLLoaderCompletionStatus {
    from_error_code(OK, queue.now_ticks())
}

fn error_status(queue: &TaskQueue, error: Error) -> URLLoaderCompletionStatus {
    from_error_code(error, queue.now_ticks())
}

/// The endpoints of the original loader. Returns the endpoints, the receiver of
/// the original URL loader, and the remote that sends the original client's
/// messages.
fn original_endpoints(
    queue: &TaskQueue,
) -> (
    URLLoaderClientEndpoints,
    PendingReceiver<dyn URLLoader>,
    Remote<dyn URLLoaderClient>,
) {
    let (loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(queue);
    let (client_remote, client_receiver) = bindings::pipe::<dyn URLLoaderClient>(queue);
    let endpoints = URLLoaderClientEndpoints {
        url_loader: loader_remote,
        url_loader_client: client_receiver,
    };
    (endpoints, loader_receiver, client_remote.bind())
}

/// Binds the client that the caller receives on, and waits for `OnComplete`.
fn expect_complete(
    queue: &TaskQueue,
    client_receiver: PendingReceiver<dyn URLLoaderClient>,
) -> (Rc<RecordingClient>, Receiver<dyn URLLoaderClient>) {
    let client = Rc::new(RecordingClient::default());
    let target: Rc<dyn URLLoaderClient> = client.clone();
    let receiver = client_receiver.bind(target);
    run_until(queue, || !client.completions.borrow().is_empty());
    (client, receiver)
}

/// The shared body of the `SimpleBrotli` and `SimpleZstd` tests.
fn test_simple_decode(encoded: &[u8], types: &[SourceStreamType]) {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let (source_producer, source_consumer) = bindings::data_pipe(encoded.len());
    let (endpoints, _loader_receiver, client_remote) = original_endpoints(&queue);
    let pair = interceptor
        .create_data_pipe_pair(ClientType::Test)
        .expect("the pipe is made");
    let (endpoints, body) = interceptor.intercept(types, endpoints, source_consumer, pair, &queue);

    write_all(&source_producer, encoded);
    drop(source_producer);
    let status = ok_status(&queue);
    client_remote.call(move |client| client.on_complete(status));

    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);

    let (client, _receiver) = expect_complete(&queue, endpoints.url_loader_client);
    let completions = client.completions.borrow();
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].error_code, OK);
    assert_eq!(
        completions[0].decoded_body_length.size,
        PLAIN_TEXT.len() as u64
    );
}

#[test]
fn simple_brotli() {
    test_simple_decode(BROTLI_DATA, &[SourceStreamType::Brotli]);
}

#[test]
fn simple_zstd() {
    test_simple_decode(ZSTD_DATA, &[SourceStreamType::Zstd]);
}

#[test]
fn on_complete_before_on_finish_decode() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let types = [SourceStreamType::Brotli];
    let (source_producer, source_consumer) = bindings::data_pipe(BROTLI_DATA.len());
    let (endpoints, _loader_receiver, client_remote) = original_endpoints(&queue);
    let pair = interceptor
        .create_data_pipe_pair(ClientType::Test)
        .expect("the pipe is made");
    let (endpoints, body) = interceptor.intercept(&types, endpoints, source_consumer, pair, &queue);

    // OnComplete arrives before the decoding finishes.
    let status = ok_status(&queue);
    client_remote.call(move |client| client.on_complete(status));
    queue.run_until_idle();

    write_all(&source_producer, BROTLI_DATA);
    drop(source_producer);
    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);

    let (client, _receiver) = expect_complete(&queue, endpoints.url_loader_client);
    let completions = client.completions.borrow();
    assert_eq!(completions[0].error_code, OK);
    assert_eq!(
        completions[0].decoded_body_length.size,
        PLAIN_TEXT.len() as u64
    );
}

#[test]
fn url_loader_error() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let types = [SourceStreamType::Brotli];
    let (source_producer, source_consumer) = bindings::data_pipe(BROTLI_DATA.len());
    let (endpoints, _loader_receiver, client_remote) = original_endpoints(&queue);
    let pair = interceptor
        .create_data_pipe_pair(ClientType::Test)
        .expect("the pipe is made");
    let (endpoints, body) = interceptor.intercept(&types, endpoints, source_consumer, pair, &queue);

    write_all(&source_producer, BROTLI_DATA);
    drop(source_producer);
    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);

    let status = error_status(&queue, ERR_FAILED);
    client_remote.call(move |client| client.on_complete(status));

    let (client, _receiver) = expect_complete(&queue, endpoints.url_loader_client);
    let completions = client.completions.borrow();
    assert_eq!(completions[0].error_code, ERR_FAILED);
    assert_eq!(completions[0].decoded_body_length.size, 0);
}

#[test]
fn set_priority() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let types = [SourceStreamType::Brotli];
    let (source_producer, source_consumer) = bindings::data_pipe(BROTLI_DATA.len());
    let (endpoints, source_loader_receiver, client_remote) = original_endpoints(&queue);
    let pair = interceptor
        .create_data_pipe_pair(ClientType::Test)
        .expect("the pipe is made");
    let (endpoints, body) = interceptor.intercept(&types, endpoints, source_consumer, pair, &queue);

    // The original URL loader is a mock that records the priority.
    let mock = Rc::new(MockURLLoader::default());
    let mock_target: Rc<dyn URLLoader> = mock.clone();
    let _source_loader = source_loader_receiver.bind(mock_target);

    let loader_remote = endpoints.url_loader.bind();
    loader_remote.call(|loader| loader.set_priority(RequestPriority::kHighest, 10));
    run_until(&queue, || !mock.priorities.borrow().is_empty());
    assert_eq!(
        *mock.priorities.borrow(),
        vec![(RequestPriority::kHighest, 10)]
    );

    write_all(&source_producer, BROTLI_DATA);
    drop(source_producer);
    let status = ok_status(&queue);
    client_remote.call(move |client| client.on_complete(status));
    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);

    let (client, _receiver) = expect_complete(&queue, endpoints.url_loader_client);
    let completions = client.completions.borrow();
    assert_eq!(completions[0].error_code, OK);
    assert_eq!(
        completions[0].decoded_body_length.size,
        PLAIN_TEXT.len() as u64
    );
}

#[test]
fn on_transfer_size_updated() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let types = [SourceStreamType::Brotli];
    let (source_producer, source_consumer) = bindings::data_pipe(BROTLI_DATA.len());
    let (endpoints, _loader_receiver, client_remote) = original_endpoints(&queue);
    let pair = interceptor
        .create_data_pipe_pair(ClientType::Test)
        .expect("the pipe is made");
    let (endpoints, body) = interceptor.intercept(&types, endpoints, source_consumer, pair, &queue);

    client_remote.call(|client| client.on_transfer_size_updated(123));

    write_all(&source_producer, BROTLI_DATA);
    drop(source_producer);
    let status = ok_status(&queue);
    client_remote.call(move |client| client.on_complete(status));
    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);

    let (client, _receiver) = expect_complete(&queue, endpoints.url_loader_client);
    assert_eq!(*client.transfer_size_diffs.borrow(), vec![123]);
    let completions = client.completions.borrow();
    assert_eq!(completions[0].error_code, OK);
    assert_eq!(
        completions[0].decoded_body_length.size,
        PLAIN_TEXT.len() as u64
    );
}

#[test]
fn create_data_pipe_failure() {
    let mut features = FeatureList::default();
    features.set_enabled(&RENDERER_SIDE_CONTENT_DECODING, true);
    features.set_param(
        &RENDERER_SIDE_CONTENT_DECODING,
        RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING.name,
        "true",
    );
    let interceptor = ContentDecodingInterceptor::new(
        features,
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    assert!(interceptor
        .create_data_pipe_pair(ClientType::Test)
        .is_none());
}

#[test]
fn decode_on_network_service() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let network = FakeNetworkService::new(&queue);
    let body = pipe_with_data(BROTLI_DATA);

    let result: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let body = interceptor.decode_on_network_service(
        &network,
        &[SourceStreamType::Brotli],
        body,
        ClientType::Test,
        Box::new(move |error| sink.set(Some(error))),
    );
    run_until(&queue, || result.get().is_some());
    assert_eq!(result.get(), Some(OK));
    assert_eq!(read_data_pipe(&queue, &body), PLAIN_TEXT);
}

#[test]
fn decode_on_network_service_wrong_type() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let network = FakeNetworkService::new(&queue);
    let body = pipe_with_data(BROTLI_DATA);

    let result: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let body = interceptor.decode_on_network_service(
        &network,
        &[SourceStreamType::Zstd],
        body,
        ClientType::Test,
        Box::new(move |error| sink.set(Some(error))),
    );
    run_until(&queue, || result.get().is_some());
    assert_eq!(result.get(), Some(ERR_CONTENT_DECODING_FAILED));
    assert!(read_data_pipe(&queue, &body).is_empty());
}

#[test]
fn decode_on_network_service_create_data_pipe_failure() {
    let queue = TaskQueue::default();
    let mut features = FeatureList::default();
    features.set_enabled(&RENDERER_SIDE_CONTENT_DECODING, true);
    features.set_param(
        &RENDERER_SIDE_CONTENT_DECODING,
        RENDERER_SIDE_CONTENT_DECODING_FORCE_MOJO_FAILURE_FOR_TESTING.name,
        "true",
    );
    let interceptor = ContentDecodingInterceptor::new(
        features,
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let network = FakeNetworkService::new(&queue);
    let body = pipe_with_data(BROTLI_DATA);

    let result: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let body = interceptor.decode_on_network_service(
        &network,
        &[SourceStreamType::Brotli],
        body,
        ClientType::Test,
        Box::new(move |error| sink.set(Some(error))),
    );
    // The pipe could not be made, so the callback ran at once.
    assert_eq!(result.get(), Some(ERR_INSUFFICIENT_RESOURCES));
    // The body is the one that was given, and it is unchanged.
    assert_eq!(read_data_pipe(&queue, &body), BROTLI_DATA);
}

#[test]
fn decode_on_network_service_disconnected() {
    let queue = TaskQueue::default();
    let interceptor = ContentDecodingInterceptor::new(
        FeatureList::default(),
        Rc::new(FixtureDecoders),
        Histograms::default(),
        false,
    );
    let body = pipe_with_data(BROTLI_DATA);

    let (network_pending, network_receiver) = bindings::pipe::<dyn NetworkService>(&queue);
    let network: Remote<dyn NetworkService> = network_pending.bind();

    let result: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let body = interceptor.decode_on_network_service(
        &network,
        &[SourceStreamType::Brotli],
        body,
        ClientType::Test,
        Box::new(move |error| sink.set(Some(error))),
    );
    // The network service goes away before it answers.
    drop(network_receiver);
    run_until(&queue, || result.get().is_some());
    assert_eq!(result.get(), Some(ERR_FAILED));
    assert!(read_data_pipe(&queue, &body).is_empty());
}
