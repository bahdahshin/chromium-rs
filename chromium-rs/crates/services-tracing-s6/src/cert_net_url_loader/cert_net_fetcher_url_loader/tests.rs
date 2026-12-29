// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `cert_net_fetcher_url_loader_unittest.cc`.
//!
//! The C++ tests run against an embedded HTTP server. Here the server is a fake
//! `URLLoaderFactory` that answers from a table of paths. Its loaders reply
//! through the URLLoaderClient messages, so the `SimpleURLLoader` under test
//! reads the same kinds of messages it reads from the network stack. The fake
//! also keeps a cache for the cacheable path, which is what the C++ `Cache`
//! test checks through the HTTP cache.
//!
//! Each test runs its own creation thread with its own task queue. The queue
//! has a test clock, which only moves when a test advances it.

use super::*;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{mpsc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeProducer, NativeValue, PendingReceiver, PendingRemote,
    Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_request::TrustedUrlRequestParams;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_CONNECTION_REFUSED, ERR_DISALLOWED_URL_SCHEME, ERR_HTTP_RESPONSE_CODE_FAILURE,
    ERR_INSUFFICIENT_RESOURCES, ERR_TIMED_OUT,
};
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// A watcher that posts its `on_ready` on the queue each time it is armed. A
/// reader whose pipe is still empty arms again, so the loop only ends when the
/// loader completes, which the fake does with `on_complete`.
struct QueueWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for QueueWatcher {
    fn arm_or_notify(&self) {
        let on_ready = Rc::clone(&self.on_ready);
        let _task = self.queue.post(move || on_ready());
    }
}

/// The watchers of the test environment.
struct QueueWatchers {
    queue: TaskQueue,
}

impl SimpleWatcherFactory for QueueWatchers {
    fn watch_consumer(
        &self,
        _pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(QueueWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(QueueWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

/// The part of the network stack that the loader needs from the caller: the
/// watchers, and the conversion of a request into the mojom request. The
/// network service sets this on each thread that runs loaders.
struct TestEnvironment {
    queue: TaskQueue,
}

impl SimpleUrlLoaderEnvironment for TestEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(QueueWatchers {
            queue: self.queue.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        let mut mojom = URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            load_flags: request.load_flags,
            credentials_mode: request.credentials_mode,
            ..URLRequest::default()
        };
        mojom.trusted_params =
            request
                .trusted_params
                .as_ref()
                .map(|params| TrustedUrlRequestParams {
                    disable_secure_dns: params.disable_secure_dns,
                    ..TrustedUrlRequestParams::default()
                });
        Some(mojom)
    }
}

/// The capacity of a fake response body pipe.
const BODY_PIPE_CAPACITY: usize = 4096;

/// The state of the fake server. It is shared between the test thread and the
/// creation thread.
#[derive(Default)]
struct FakeServer {
    /// The number of loaders that the factory created.
    created: AtomicUsize,
    /// Whether the server has gone away. Only the cache answers then.
    down: AtomicBool,
    /// The fake cache of the cacheable path, keyed by the path.
    cache: Mutex<HashMap<String, Vec<u8>>>,
    /// Set when a request to `mock.secure.dns.check` had secure DNS disabled.
    secure_dns_disabled: AtomicBool,
    /// Set when such a request had secure DNS enabled.
    secure_dns_enabled: AtomicBool,
}

/// A `URLLoader` that ignores its messages, as the C++ fake does for
/// `FollowRedirect` and `SetPriority`.
struct NoOpLoader;

impl URLLoader for NoOpLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
    }

    fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
}

/// The fake `URLLoaderFactory`. It keeps the pipes it binds, so that they
/// stay open: a client that is dropped would tell the loader that it failed.
struct FakeFactory {
    server: Arc<FakeServer>,
    clients: RefCell<Vec<Remote<dyn URLLoaderClient>>>,
    loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
}

impl FakeFactory {
    fn new(server: Arc<FakeServer>) -> Self {
        Self {
            server,
            clients: RefCell::new(Vec::new()),
            loaders: RefCell::new(Vec::new()),
        }
    }

    /// Sends the status and headers, then the body, then the completion.
    fn respond(
        &self,
        client: PendingRemote<dyn URLLoaderClient>,
        status_line: &str,
        headers: &[&str],
        body: &[u8],
    ) {
        let client = client.bind();
        let head = URLResponseHead {
            headers: Some(MojomHttpResponseHeaders {
                headers: raw_head(status_line, headers),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(BODY_PIPE_CAPACITY);
        if !body.is_empty() {
            let written = producer.write_all_or_none(body);
            assert!(matches!(written, Ok(true)), "the body fits in the pipe");
        }
        // The body pipe is closed after its data, as the network stack closes it.
        drop(producer);
        client.call(move |c| c.on_receive_response(head, Some(consumer), None));
        let mut status = from_error_code(0, TimeTicks::default());
        // The loader checks the body it read against this length.
        status.decoded_body_length.size = body.len() as u64;
        client.call(move |c| c.on_complete(status));
        self.clients.borrow_mut().push(client);
    }

    /// Completes the request with a network error and no response.
    fn fail(&self, client: PendingRemote<dyn URLLoaderClient>, error: i32) {
        let client = client.bind();
        client.call(move |c| c.on_complete(from_error_code(error, TimeTicks::default())));
        self.clients.borrow_mut().push(client);
    }

    /// Holds the client without answering. The request is only finished by
    /// its timeout or by cancellation.
    fn hang(&self, client: PendingRemote<dyn URLLoaderClient>) {
        self.clients.borrow_mut().push(client.bind());
    }
}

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
        self.server.created.fetch_add(1, AtomicOrdering::SeqCst);
        self.loaders
            .borrow_mut()
            .push(loader.bind(Rc::new(NoOpLoader)));

        let (host, path) = split_url(&request.url.url);
        if host == MOCK_SECURE_DNS_HOSTNAME {
            // The C++ interceptor expects secure DNS to be disabled here.
            let disabled = request
                .trusted_params
                .as_ref()
                .is_some_and(|params| params.disable_secure_dns);
            if disabled {
                self.server
                    .secure_dns_disabled
                    .store(true, AtomicOrdering::SeqCst);
            } else {
                self.server
                    .secure_dns_enabled
                    .store(true, AtomicOrdering::SeqCst);
            }
        }

        // The slow path and the mock host of the hanging read never answer.
        if host == MOCK_HANGING_HOST || path.starts_with("/slow/") {
            self.hang(client);
            return;
        }
        if path == "/redirect_https" {
            let info = RedirectInfo {
                status_code: 302,
                new_method: String::from("GET"),
                new_url: url_parse_s1::gurl("https://www.foo/"),
                ..RedirectInfo::default()
            };
            let redirect = URLRequestRedirectInfo {
                native: NativeValue::new(info),
            };
            let head = URLResponseHead {
                headers: Some(MojomHttpResponseHeaders {
                    headers: raw_head("HTTP/1.1 302 Found", &["Location: https://www.foo/"]),
                }),
                ..URLResponseHead::default()
            };
            let client = client.bind();
            client.call(move |c| c.on_receive_redirect(redirect, head));
            self.clients.borrow_mut().push(client);
            return;
        }

        let cacheable = path == CACHEABLE_PATH;
        if cacheable {
            let cached = self
                .server
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(path)
                .cloned();
            if let Some(body) = cached {
                // Served from the cache, even when the server is gone.
                self.respond(client, "HTTP/1.1 200 OK", &[], &body);
                return;
            }
        }
        if self.server.down.load(AtomicOrdering::SeqCst) {
            self.fail(client, ERR_CONNECTION_REFUSED);
            return;
        }
        if path == GZIPPED_PATH {
            // The server sends a gzip stream. The network stack inflates it
            // before the loader reads it, so the fake does that here.
            let stream = gzip_stored(&body_of(path));
            let body = gunzip_stored(&stream).expect("the fake writes a valid stream");
            self.respond(
                client,
                "HTTP/1.1 200 OK",
                &["Content-Encoding: gzip"],
                &body,
            );
            return;
        }
        let (status_line, body) = match path {
            "/404.html" => ("HTTP/1.1 404 OK", body_of(path)),
            "/500.html" => ("HTTP/1.1 500 OK", body_of(path)),
            _ => ("HTTP/1.1 200 OK", body_of(path)),
        };
        if cacheable && status_line.ends_with("200 OK") {
            self.server
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(path.to_string(), body.clone());
        }
        self.respond(client, status_line, &[], &body);
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory per binding, so a clone is never made.
    }
}

/// The host of the hanging read, `kMockURL`.
const MOCK_HANGING_HOST: &str = "mock.hanging.read";

/// The host of the secure DNS test, `kMockSecureDnsHostname`.
const MOCK_SECURE_DNS_HOSTNAME: &str = "mock.secure.dns.check";

/// The path that the cache test fetches twice.
const CACHEABLE_PATH: &str = "/cacheable_1hr.crt";

/// The path of the gzip-encoded response.
const GZIPPED_PATH: &str = "/gzipped_crl";

/// CRC-32 (IEEE, as in gzip), bit by bit.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// A gzip stream of `data` with one stored (uncompressed) deflate block. The
/// C++ server sends a compressed file, which is not in the source tree.
fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let len = u16::try_from(data.len()).expect("the test body fits in one block");
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    // BFINAL is 1 and BTYPE is 00, a stored block.
    out.push(0x01);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&u32::from(len).to_le_bytes());
    out
}

/// Decodes a gzip stream that has one stored block, and checks its trailer.
/// Returns `None` for any other stream.
fn gunzip_stored(stream: &[u8]) -> Option<Vec<u8>> {
    if stream.get(..3)? != [0x1f, 0x8b, 8] {
        return None;
    }
    let rest = stream.get(10..)?;
    if *rest.first()? != 0x01 {
        return None;
    }
    let len = u16::from_le_bytes([*rest.get(1)?, *rest.get(2)?]);
    let nlen = u16::from_le_bytes([*rest.get(3)?, *rest.get(4)?]);
    if nlen != !len {
        return None;
    }
    let end = 5 + usize::from(len);
    let data = rest.get(5..end)?;
    let trailer = rest.get(end..)?;
    if trailer.len() != 8
        || trailer.get(..4)? != crc32(data).to_le_bytes()
        || trailer.get(4..)? != u32::from(len).to_le_bytes()
    {
        return None;
    }
    Some(data.to_vec())
}

/// The body that the test server sends for a path: `-name-` and a newline,
/// with the last path segment as the name, without a query string.
fn body_of(path: &str) -> Vec<u8> {
    let without_query = path.split('?').next().unwrap_or(path);
    let name = without_query.rsplit('/').next().unwrap_or("");
    format!("-{name}-\n").into_bytes()
}

/// Splits a URL into its host and its path, with the query string.
fn split_url(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    }
}

/// The serialized header block: the status line, then each header, each
/// ending with a NUL byte, and a final NUL.
fn raw_head(status_line: &str, headers: &[&str]) -> Vec<u8> {
    let mut block = Vec::new();
    block.extend_from_slice(status_line.as_bytes());
    block.push(0);
    for header in headers {
        block.extend_from_slice(header.as_bytes());
        block.push(0);
    }
    block.push(0);
    block
}

thread_local! {
    /// The queue of the creation thread, which the tests advance.
    static CREATION_QUEUE: RefCell<Option<TaskQueue>> = const { RefCell::new(None) };
    /// The receiving end of the factory pipe that the fetcher uses. Dropping it
    /// disconnects the factory.
    static FACTORY_RECEIVER: RefCell<Option<Receiver<dyn URLLoaderFactory>>> =
        const { RefCell::new(None) };
}

/// A running fetcher on its own creation thread, with its fake server.
struct Fixture {
    server: Arc<FakeServer>,
    fetcher: Arc<CertNetFetcherUrlLoader>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Fixture {
    /// Creates the fetcher on a new creation thread, and binds the fake factory.
    fn start() -> Self {
        let server = Arc::new(FakeServer::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread_server = Arc::clone(&server);
        let thread_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let queue = TaskQueue::default();
            CREATION_QUEUE.with(|q| *q.borrow_mut() = Some(queue.clone()));
            SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
                queue: queue.clone(),
            }));
            let fetcher = Arc::new(CertNetFetcherUrlLoader::new(&queue));
            let (remote, receiver) = pipe::<dyn URLLoaderFactory>(&queue);
            let target: Rc<dyn URLLoaderFactory> =
                Rc::new(FakeFactory::new(Arc::clone(&thread_server)));
            FACTORY_RECEIVER.with(|slot| *slot.borrow_mut() = Some(receiver.bind(target)));
            // The reconnector binds a new fake factory on the same server.
            let reconnect_server = Arc::clone(&thread_server);
            let reconnect: Rc<dyn Fn(PendingReceiver<dyn URLLoaderFactory>)> =
                Rc::new(move |receiver| {
                    let target: Rc<dyn URLLoaderFactory> =
                        Rc::new(FakeFactory::new(Arc::clone(&reconnect_server)));
                    let bound = receiver.bind(target);
                    FACTORY_RECEIVER.with(|slot| *slot.borrow_mut() = Some(bound));
                });
            fetcher.set_url_loader_factory_and_reconnector(remote, Some(reconnect));
            let _sent = ready_tx.send(Arc::clone(&fetcher));
            while !thread_stop.load(AtomicOrdering::SeqCst) {
                queue.run_until_remote_task(Duration::from_millis(1));
            }
        });
        let fetcher = ready_rx.recv().expect("the creation thread starts");
        Self {
            server,
            fetcher,
            stop,
            thread: Some(thread),
        }
    }

    /// The URL of `path` on the test host.
    fn url(&self, path: &str) -> GURL {
        url_parse_s1::gurl(&format!("http://test.example{path}"))
    }

    /// Waits until the creation thread has run every task that was posted
    /// before this call.
    fn flush(&self) {
        let (done_tx, done_rx) = mpsc::channel();
        let _posted = self.fetcher.task_runner.post(move || {
            // A second hop on the queue runs after the tasks that the first one
            // started, such as the loaders that a fetch creates.
            CREATION_QUEUE.with(|q| {
                if let Some(queue) = q.borrow().as_ref() {
                    let _task = queue.post(move || {
                        let _sent = done_tx.send(());
                    });
                }
            });
        });
        done_rx.recv().expect("the creation thread is running");
    }

    /// The number of loaders that the factory created, `NumCreatedRequests`.
    fn num_created_requests(&self) -> i32 {
        self.flush();
        self.server.created.load(AtomicOrdering::SeqCst) as i32
    }

    /// Runs `f` on the creation thread and waits for it.
    fn run_on_creation_thread(&self, f: impl FnOnce() + Send + 'static) {
        let _posted = self.fetcher.task_runner.post(f);
        self.flush();
    }

    /// `ShutdownFetcher`: shuts the fetcher down on the creation thread.
    fn shutdown_fetcher(&self) {
        let fetcher = Arc::clone(&self.fetcher);
        self.run_on_creation_thread(move || fetcher.shutdown());
    }

    /// `ResetTestURLLoaderFactory`: disconnects the factory on the creation
    /// thread. The fetcher binds a new one with its next fetch.
    fn reset_url_loader_factory(&self) {
        self.run_on_creation_thread(|| {
            let receiver = FACTORY_RECEIVER.with(|slot| slot.borrow_mut().take());
            drop(receiver);
        });
    }

    /// Moves the creation thread's test clock forward, which runs the timers
    /// that are due.
    fn advance_clock(&self, delta: TimeDelta) {
        self.run_on_creation_thread(move || {
            CREATION_QUEUE.with(|q| {
                if let Some(queue) = q.borrow().as_ref() {
                    queue.fast_forward_by(delta);
                }
            });
        });
    }

    /// `ResetTestUtil` followed by stopping the creation thread.
    fn stop_thread(&mut self) {
        self.stop.store(true, AtomicOrdering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _joined = thread.join();
        }
    }
}

impl Drop for Fixture {
    /// `TeardownOnNetworkThread`: shuts the fetcher down, then stops the
    /// creation thread.
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.shutdown_fetcher();
            self.stop_thread();
        }
    }
}

/// `StartRequest`: a caIssuers fetch with default parameters.
fn start_request(fetcher: &dyn CertNetFetcher, url: &GURL) -> Box<dyn CertNetFetcherRequest> {
    fetcher.fetch_ca_issuers(url, CERT_NET_FETCHER_DEFAULT, CERT_NET_FETCHER_DEFAULT)
}

/// `VerifySuccess`: waits, and checks the error and the body.
fn verify_success(expected_body: &str, request: &mut dyn CertNetFetcherRequest) {
    let (error, body) = request.wait_for_result();
    assert_eq!(error, OK);
    assert_eq!(expected_body.as_bytes(), body.as_slice());
}

/// `VerifyFailure`: waits, and checks the error and that the body is empty.
fn verify_failure(expected_error: Error, request: &mut dyn CertNetFetcherRequest) {
    let (error, body) = request.wait_for_result();
    assert_eq!(expected_error, error);
    assert!(body.is_empty(), "a failed request has no body");
}

#[test]
fn parallel_fetch_no_duplicates() {
    let f = Fixture::start();
    // Three URLs with three different content types.
    let mut request1 = start_request(f.fetcher.as_ref(), &f.url("/cert.crt"));
    let mut request2 = start_request(f.fetcher.as_ref(), &f.url("/root.crl"));
    let mut request3 = start_request(f.fetcher.as_ref(), &f.url("/certs.p7c"));

    verify_success("-cert.crt-\n", request1.as_mut());
    verify_success("-root.crl-\n", request2.as_mut());
    verify_success("-certs.p7c-\n", request3.as_mut());

    assert_eq!(3, f.num_created_requests());
}

#[test]
fn content_type_doesnt_matter() {
    let f = Fixture::start();
    let mut request = start_request(f.fetcher.as_ref(), &f.url("/foo.txt"));
    verify_success("-foo.txt-\n", request.as_mut());
}

#[test]
fn http_status_code() {
    let f = Fixture::start();
    {
        let mut request = start_request(f.fetcher.as_ref(), &f.url("/404.html"));
        verify_failure(ERR_HTTP_RESPONSE_CODE_FAILURE, request.as_mut());
    }
    {
        let mut request = start_request(f.fetcher.as_ref(), &f.url("/500.html"));
        verify_failure(ERR_HTTP_RESPONSE_CODE_FAILURE, request.as_mut());
    }
}

#[test]
fn content_disposition() {
    let f = Fixture::start();
    let mut request = start_request(f.fetcher.as_ref(), &f.url("/downloadable.js"));
    verify_success("-downloadable.js-\n", request.as_mut());
}

#[test]
fn cache() {
    let f = Fixture::start();
    let url = f.url(CACHEABLE_PATH);
    {
        let mut request = start_request(f.fetcher.as_ref(), &url);
        verify_success("-cacheable_1hr.crt-\n", request.as_mut());
    }
    assert_eq!(1, f.num_created_requests());

    // Kill the server. The second fetch fails unless the cache serves it.
    f.server.down.store(true, AtomicOrdering::SeqCst);

    {
        let mut request = start_request(f.fetcher.as_ref(), &url);
        verify_success("-cacheable_1hr.crt-\n", request.as_mut());
    }
    assert_eq!(2, f.num_created_requests());
}

#[test]
fn too_large() {
    let f = Fixture::start();
    // The body of this file is 12 bytes. A limit of 11 fails it.
    let url = f.url("/certs.p7c");
    let mut request = f
        .fetcher
        .fetch_ca_issuers(&url, CERT_NET_FETCHER_DEFAULT, 11);
    verify_failure(ERR_INSUFFICIENT_RESOURCES, request.as_mut());
}

#[test]
fn hang() {
    let f = Fixture::start();
    // The timeout is 10 ms, and the response takes 5 seconds: the request
    // times out. The clock moves past the timeout once the request is started.
    let url = f.url("/slow/certs.p7c?5");
    let mut request = f
        .fetcher
        .fetch_ca_issuers(&url, 10, CERT_NET_FETCHER_DEFAULT);
    f.advance_clock(TimeDelta::from_millis(1000));
    verify_failure(ERR_TIMED_OUT, request.as_mut());
}

#[test]
fn gzip() {
    let f = Fixture::start();
    let mut request = start_request(f.fetcher.as_ref(), &f.url("/gzipped_crl"));
    verify_success("-gzipped_crl-\n", request.as_mut());
}

#[test]
fn https_not_allowed() {
    let f = Fixture::start();
    let url = url_parse_s1::gurl("https://foopy/foo.crt");
    let mut request = start_request(f.fetcher.as_ref(), &url);
    verify_failure(ERR_DISALLOWED_URL_SCHEME, request.as_mut());

    // No request was created because the URL scheme was unsupported.
    assert_eq!(0, f.num_created_requests());
}

#[test]
fn redirect_to_https_not_allowed() {
    let f = Fixture::start();
    let mut request = start_request(f.fetcher.as_ref(), &f.url("/redirect_https"));
    verify_failure(ERR_DISALLOWED_URL_SCHEME, request.as_mut());
    assert_eq!(1, f.num_created_requests());
}

#[test]
fn cancel_https_not_allowed() {
    let f = Fixture::start();
    let url = url_parse_s1::gurl("https://foopy/foo.crt");
    let request = start_request(f.fetcher.as_ref(), &url);
    // Cancel right away. The check of the scheme may or may not have run.
    drop(request);
    f.flush();
}

#[test]
fn reconnects_after_url_loader_factory_disconnection() {
    let f = Fixture::start();
    let cert_url = f.url("/cert.crt");
    let mut request1 = start_request(f.fetcher.as_ref(), &cert_url);

    // Disconnect the factory. The fetcher binds a new one for the next fetches.
    f.reset_url_loader_factory();

    let root_url = f.url("/root.crl");
    let mut request2 = start_request(f.fetcher.as_ref(), &root_url);
    let mut request3 = start_request(f.fetcher.as_ref(), &f.url("/certs.p7c"));

    verify_success("-root.crl-\n", request2.as_mut());
    verify_success("-certs.p7c-\n", request3.as_mut());

    // The first request may have finished before the disconnection, or it may
    // have failed with it. Either result is allowed.
    let _first = request1.wait_for_result();

    assert!(f.num_created_requests() >= 2);

    f.reset_url_loader_factory();

    // The requests work again after a second disconnection.
    let mut request4 = start_request(f.fetcher.as_ref(), &cert_url);
    let mut request5 = start_request(f.fetcher.as_ref(), &root_url);
    verify_success("-cert.crt-\n", request4.as_mut());
    verify_success("-root.crl-\n", request5.as_mut());
}

#[test]
fn cancel_before_running_message_loop() {
    let f = Fixture::start();
    let mut request1 = start_request(f.fetcher.as_ref(), &f.url("/cert.crt"));
    let request2 = start_request(f.fetcher.as_ref(), &f.url("/root.crl"));
    let mut request3 = start_request(f.fetcher.as_ref(), &f.url("/certs.p7c"));

    // Cancel the second request.
    drop(request2);

    verify_success("-cert.crt-\n", request1.as_mut());
    verify_success("-certs.p7c-\n", request3.as_mut());
}

#[test]
fn cancel_after_running_message_loop() {
    let f = Fixture::start();
    let mut request1 = start_request(f.fetcher.as_ref(), &f.url("/cert.crt"));
    let request2 = start_request(f.fetcher.as_ref(), &f.url("/certs.p7c"));
    let url3 = url_parse_s1::gurl("ftp://www.not.supported.com/foo");
    let mut request3 = start_request(f.fetcher.as_ref(), &url3);

    // The ftp request fails at once: it never connects.
    verify_failure(ERR_DISALLOWED_URL_SCHEME, request3.as_mut());

    // Cancel the second outstanding request.
    drop(request2);

    verify_success("-cert.crt-\n", request1.as_mut());
}

#[test]
fn parallel_fetch_duplicates() {
    let f = Fixture::start();
    let url1 = f.url("/cert.crt");
    let url2 = f.url("/root.crl");

    // The fake answers at once, so the creation thread waits at this gate until
    // all six requests are issued. The C++ server is slower than the test.
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    let _gate = f.fetcher.task_runner.post(move || {
        let _released = gate_rx.recv();
    });

    // Three requests for url1, and three for url2.
    let request1 = start_request(f.fetcher.as_ref(), &url1);
    let mut request2 = start_request(f.fetcher.as_ref(), &url2);
    let request3 = start_request(f.fetcher.as_ref(), &url1);
    let mut request4 = start_request(f.fetcher.as_ref(), &url2);
    let mut request5 = start_request(f.fetcher.as_ref(), &url2);
    let mut request6 = start_request(f.fetcher.as_ref(), &url1);
    gate_tx
        .send(())
        .expect("the creation thread waits at the gate");

    // Cancel all but one of the requests for url1.
    drop(request1);
    drop(request3);

    verify_success("-root.crl-\n", request2.as_mut());
    verify_success("-root.crl-\n", request4.as_mut());
    verify_success("-root.crl-\n", request5.as_mut());
    verify_success("-cert.crt-\n", request6.as_mut());

    // Six requests were issued, but only two loaders were started.
    assert_eq!(2, f.num_created_requests());
}

#[test]
fn cancel_then_start() {
    let f = Fixture::start();
    let url = f.url("/cert.crt");

    let request1 = start_request(f.fetcher.as_ref(), &url);
    drop(request1);

    let mut request2 = start_request(f.fetcher.as_ref(), &url);
    let request3 = start_request(f.fetcher.as_ref(), &url);
    drop(request3);

    // All but |request2| were cancelled.
    verify_success("-cert.crt-\n", request2.as_mut());
}

#[test]
fn cancel_all() {
    let f = Fixture::start();
    let url = f.url("/cert.crt");
    // The creation thread waits at this gate, so that none of the three
    // requests is answered or cancelled before all of them are issued.
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    let _gate = f.fetcher.task_runner.post(move || {
        let _released = gate_rx.recv();
    });
    let mut requests: Vec<Box<dyn CertNetFetcherRequest>> = (0..3)
        .map(|_| start_request(f.fetcher.as_ref(), &url))
        .collect();

    // Cancel all the requests.
    requests.clear();
    gate_tx
        .send(())
        .expect("the creation thread waits at the gate");

    // The cancellations are run on the creation thread before the count.
    assert_eq!(1, f.num_created_requests());
}

#[test]
fn requests_after_shutdown() {
    let f = Fixture::start();
    f.shutdown_fetcher();

    let url = f.url("/cert.crt");
    let mut request = start_request(f.fetcher.as_ref(), &url);
    verify_failure(ERR_ABORTED, request.as_mut());
    assert_eq!(0, f.num_created_requests());
}

#[test]
fn request_after_shutdown_and_network_thread_stopped() {
    let mut f = Fixture::start();
    f.shutdown_fetcher();

    // Keep the fetcher alive after the creation thread stops.
    let fetcher_ref = Arc::clone(&f.fetcher);
    f.stop_thread();

    let url = f.url("/cert.crt");
    let mut request = start_request(fetcher_ref.as_ref(), &url);
    verify_failure(ERR_ABORTED, request.as_mut());
}

#[test]
fn shutdown_cancels_requests() {
    let f = Fixture::start();
    // The mock host never answers.
    let url = url_parse_s1::gurl(&format!("http://{MOCK_HANGING_HOST}/"));
    let mut request = start_request(f.fetcher.as_ref(), &url);

    f.shutdown_fetcher();
    verify_failure(ERR_ABORTED, request.as_mut());
}

#[test]
fn secure_dns_disabled() {
    let f = Fixture::start();
    let url = url_parse_s1::gurl(&format!("http://{MOCK_SECURE_DNS_HOSTNAME}/cert.crt"));
    let mut request = start_request(f.fetcher.as_ref(), &url);
    let _result = request.wait_for_result();

    // The factory saw the request, with secure DNS disabled.
    assert!(f.server.secure_dns_disabled.load(AtomicOrdering::SeqCst));
    assert!(!f.server.secure_dns_enabled.load(AtomicOrdering::SeqCst));
}
