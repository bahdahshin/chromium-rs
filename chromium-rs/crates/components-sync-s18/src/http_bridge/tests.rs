// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `http_bridge_unittest.cc`.
//!
//! The C++ tests run against a real IO thread, an `EmbeddedTestServer` and
//! `network::TestSharedURLLoaderFactory`. Here the IO thread is a thread with a
//! [`TaskQueue`]. The network is a fake that answers as the test server does:
//! `127.0.0.1` answers with `/echo` and `/echoall`, and any other host does not
//! resolve, as it does when the test server is not started. The shunted bridges
//! of the C++ are the fake with a fixed 200 response, or with no response.
//! Gzip is a small LZ77 codec of this file, which stands in for zlib: it is used
//! only in these tests, and it compresses the test payloads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chromium_base::task::{RemotePoster, TaskQueue};
use components_safe_browsing_s4::variations_http_headers::{InIncognito, SignedIn};
use components_sync_s4::engine::net::http_post_provider::HttpPostProvider;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_NAME_NOT_RESOLVED, OK};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{Builder, HttpResponseHeaders};
use net_http_s1::http_version::HttpVersion;
use services_network_s6::resource_request::ResourceRequest;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::{
    GzipCodec, HttpBridge, HttpBridgeEnv, HttpBridgeHandle, PendingSharedURLLoaderFactory,
    SharedURLLoaderFactory, SimpleUrlLoader, UmaSink,
};

const USER_AGENT: &str = "user-agent";

/// The port of the test server. The C++ test server picks a free port.
const SERVER_PORT: u16 = 8080;

/// The URL of the test server at `path`, as `test_server_.GetURL(path)`.
fn server_url(path: &str) -> GURL {
    gurl(&format!("http://127.0.0.1:{SERVER_PORT}{path}"))
}

// ---------------------------------------------------------------------------
// Gzip stand-in: an LZ77 codec. Token 0 is a literal run (length byte, bytes);
// token 1 is a match (distance as two bytes, little endian, and length byte).

const MIN_MATCH: usize = 4;
const MAX_MATCH: usize = 255;
const MAX_DISTANCE: usize = 65_535;

fn lz77_compress(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut literals: Vec<u8> = Vec::new();
    let flush = |literals: &mut Vec<u8>, out: &mut Vec<u8>| {
        for chunk in literals.chunks(255) {
            out.push(0);
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        literals.clear();
    };
    let mut pos = 0;
    while pos < input.len() {
        let mut best = (0usize, 0usize);
        let start = pos.saturating_sub(MAX_DISTANCE);
        for candidate in start..pos {
            let mut len = 0;
            while len < MAX_MATCH
                && pos + len < input.len()
                && input[candidate + len] == input[pos + len]
            {
                len += 1;
            }
            if len > best.1 {
                best = (pos - candidate, len);
            }
        }
        if best.1 >= MIN_MATCH {
            flush(&mut literals, &mut out);
            let distance = best.0 as u16;
            out.push(1);
            out.extend_from_slice(&distance.to_le_bytes());
            out.push(best.1 as u8);
            pos += best.1;
        } else {
            literals.push(input[pos]);
            pos += 1;
        }
    }
    flush(&mut literals, &mut out);
    out
}

fn lz77_uncompress(input: &[u8]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut pos = 0;
    while pos < input.len() {
        match input[pos] {
            0 => {
                let len = *input.get(pos + 1)? as usize;
                let bytes = input.get(pos + 2..pos + 2 + len)?;
                out.extend_from_slice(bytes);
                pos += 2 + len;
            }
            1 => {
                let distance = u16::from_le_bytes([*input.get(pos + 1)?, *input.get(pos + 2)?]);
                let len = *input.get(pos + 3)? as usize;
                let distance = distance as usize;
                if distance == 0 || distance > out.len() {
                    return None;
                }
                for _ in 0..len {
                    let byte = out[out.len() - distance];
                    out.push(byte);
                }
                pos += 4;
            }
            _ => return None,
        }
    }
    Some(out)
}

struct Lz77Gzip;

impl GzipCodec for Lz77Gzip {
    fn gzip_compress(&self, input: &[u8]) -> Option<Vec<u8>> {
        Some(lz77_compress(input))
    }
}

/// `compression::GzipUncompress` for the test payloads.
fn gzip_uncompress(input: &[u8]) -> Option<Vec<u8>> {
    lz77_uncompress(input)
}

struct NoUma;

impl UmaSink for NoUma {
    fn record_boolean(&self, _name: &str, _value: bool) {}
    fn record_sparse(&self, _name: &str, _value: i32) {}
}

fn env() -> Arc<HttpBridgeEnv> {
    Arc::new(HttpBridgeEnv {
        gzip: Arc::new(Lz77Gzip),
        uma: Arc::new(NoUma),
    })
}

// ---------------------------------------------------------------------------
// The IO thread: a TaskQueue on a thread of its own.

struct IoThread {
    poster: RemotePoster,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl IoThread {
    fn start() -> Self {
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let join = thread::spawn(move || {
            let queue = TaskQueue::default();
            if sender.send(queue.remote_poster()).is_err() {
                return;
            }
            while !thread_stop.load(Ordering::SeqCst) {
                queue.run_until_remote_task(Duration::from_millis(5));
            }
        });
        let poster = receiver.recv().expect("the IO thread sends its poster");
        IoThread {
            poster,
            stop,
            join: Some(join),
        }
    }

    fn poster(&self) -> RemotePoster {
        self.poster.clone()
    }

    fn post(&self, task: impl FnOnce() + Send + 'static) {
        assert!(self.poster.post(task));
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for IoThread {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A one-shot event that a test waits for on another thread.
#[derive(Default)]
struct TestEvent {
    signaled: Mutex<bool>,
    changed: Condvar,
}

impl TestEvent {
    fn signal(&self) {
        *lock(&self.signaled) = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut signaled = lock(&self.signaled);
        while !*signaled {
            signaled = self
                .changed
                .wait(signaled)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------------------------------------------------------------------------
// The fake network.

/// What the fake network answers.
#[derive(Clone, Copy)]
enum Behaviour {
    /// The test server: `/echo`, with `?status=N`, and `/echoall`.
    Server,
    /// `ShuntedHttpBridge`: a 200 response with the body "success!", or no
    /// response at all.
    Shunt { never_finishes: bool },
}

struct FakeFactory {
    poster: RemotePoster,
    behaviour: Behaviour,
}

struct FakePending {
    poster: RemotePoster,
    behaviour: Behaviour,
}

impl PendingSharedURLLoaderFactory for FakePending {
    fn create_factory(self: Box<Self>) -> Box<dyn SharedURLLoaderFactory> {
        Box::new(FakeFactory {
            poster: self.poster,
            behaviour: self.behaviour,
        })
    }
}

impl SharedURLLoaderFactory for FakeFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(FakePending {
            poster: self.poster.clone(),
            behaviour: self.behaviour,
        })
    }

    fn create_simple_url_loader_with_variations_header(
        &self,
        request: ResourceRequest,
        _in_incognito: InIncognito,
        _signed_in: SignedIn,
        _annotation: &str,
    ) -> Box<dyn SimpleUrlLoader> {
        let headers = request
            .headers
            .get_header_vector()
            .iter()
            .map(|pair| (pair.key.clone(), pair.value.clone()))
            .collect();
        Box::new(FakeLoader {
            poster: self.poster.clone(),
            behaviour: self.behaviour,
            url: request.url,
            headers,
            upload: Vec::new(),
            content_type: String::new(),
            progress: None,
            response: None,
            net_error: OK,
        })
    }
}

/// A response that the fake loader has finished with.
struct FakeResponse {
    headers: Arc<HttpResponseHeaders>,
    body: Vec<u8>,
}

struct FakeLoader {
    poster: RemotePoster,
    behaviour: Behaviour,
    /// The URL and the headers of the request. A `ResourceRequest` is not
    /// `Send`, so the loader keeps only these.
    url: GURL,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    upload: Vec<u8>,
    content_type: String,
    progress: Option<Box<dyn Fn(u64, u64) + Send + Sync>>,
    response: Option<FakeResponse>,
    net_error: i32,
}

impl FakeLoader {
    /// The response of the fake network to this request, and its body. `None`
    /// means that the request never finishes.
    fn answer(&self) -> Option<(i32, Option<FakeResponse>, i32)> {
        match self.behaviour {
            Behaviour::Shunt { never_finishes } => {
                if never_finishes {
                    return None;
                }
                Some((OK, Some(response(200, b"success!".to_vec())), OK))
            }
            Behaviour::Server => Some(self.answer_server()),
        }
    }

    fn answer_server(&self) -> (i32, Option<FakeResponse>, i32) {
        let spec = String::from_utf8_lossy(self.url.spec()).into_owned();
        let host_is_server = spec.starts_with(&format!("http://127.0.0.1:{SERVER_PORT}/"));
        if !host_is_server {
            // The host does not resolve, as it does when no server runs there.
            return (OK, None, ERR_NAME_NOT_RESOLVED);
        }
        let path_and_query = &spec[format!("http://127.0.0.1:{SERVER_PORT}").len()..];
        let (path, query) = match path_and_query.split_once('?') {
            Some((path, query)) => (path, query),
            None => (path_and_query, ""),
        };
        let status = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("status="))
            .and_then(|code| code.parse::<i32>().ok())
            .unwrap_or(200);
        let content_type = self.content_type.clone();
        match path {
            "/echo" => (
                OK,
                Some(response_with_type(
                    status,
                    &content_type,
                    self.upload.clone(),
                )),
                OK,
            ),
            "/echoall" => {
                let mut body = String::new();
                for (name, value) in &self.headers {
                    body.push_str(&String::from_utf8_lossy(name));
                    body.push_str(": ");
                    body.push_str(&String::from_utf8_lossy(value));
                    body.push_str("\r\n");
                }
                // The network stack adds this header to every request.
                body.push_str("Accept-Encoding: gzip, deflate\r\n\r\n");
                let mut bytes = body.into_bytes();
                bytes.extend_from_slice(&self.upload);
                (
                    OK,
                    Some(response_with_type(status, &content_type, bytes)),
                    OK,
                )
            }
            _ => (OK, Some(response(404, Vec::new())), OK),
        }
    }
}

/// A response with the given status, and the body.
fn response(status: i32, body: Vec<u8>) -> FakeResponse {
    let status_line = format!("{status} OK");
    let headers = Builder::new(HttpVersion::new(1, 1), status_line.as_bytes()).build();
    FakeResponse { headers, body }
}

/// A response with the given status, a Content-type header and the body.
fn response_with_type(status: i32, content_type: &str, body: Vec<u8>) -> FakeResponse {
    let status_line = format!("{status} OK");
    let mut builder = Builder::new(HttpVersion::new(1, 1), status_line.as_bytes());
    builder.add_header(b"Content-type", content_type.as_bytes());
    FakeResponse {
        headers: builder.build(),
        body,
    }
}

impl SimpleUrlLoader for FakeLoader {
    fn attach_string_for_upload(&mut self, data: Vec<u8>, content_type: &str) {
        self.upload = data;
        self.content_type = content_type.to_string();
    }

    fn set_allow_http_error_results(&mut self, _allow: bool) {
        // Every status is returned as a result by the fake, as the bridge expects.
    }

    fn set_on_upload_progress_callback(&mut self, callback: Box<dyn Fn(u64, u64) + Send + Sync>) {
        self.progress = Some(callback);
    }

    fn download_to_string_of_unbounded_size_until_crash_and_die(
        &mut self,
        _factory: &dyn SharedURLLoaderFactory,
        on_complete: Box<dyn FnOnce(Option<Vec<u8>>) + Send>,
    ) {
        // The answer comes later, on the network thread, as a real request does.
        let Some((_, response, net_error)) = self.answer() else {
            return;
        };
        self.net_error = net_error;
        let body = response.as_ref().map(|r| r.body.clone());
        let size = body.as_ref().map_or(0, Vec::len) as u64;
        self.response = response;
        if let Some(progress) = self.progress.take() {
            self.poster.post(move || progress(size, size));
        }
        self.poster.post(move || on_complete(body));
    }

    fn response_headers(&self) -> Option<Arc<HttpResponseHeaders>> {
        self.response.as_ref().map(|r| Arc::clone(&r.headers))
    }

    fn net_error(&self) -> i32 {
        self.net_error
    }

    fn final_url(&self) -> GURL {
        self.url.clone()
    }
}

// ---------------------------------------------------------------------------
// Helpers that build bridges as the C++ fixture does.

/// `BuildBridge()`: a bridge that sends to the fake test server.
fn build_bridge(io: &IoThread) -> HttpBridge {
    HttpBridge::new(
        USER_AGENT,
        env(),
        io.poster(),
        Some(Box::new(FakePending {
            poster: io.poster(),
            behaviour: Behaviour::Server,
        })),
    )
}

/// `ShuntedHttpBridge(test, never_finishes)`.
fn shunted_bridge(io: &IoThread, never_finishes: bool) -> HttpBridge {
    HttpBridge::new(
        USER_AGENT,
        env(),
        io.poster(),
        Some(Box::new(FakePending {
            poster: io.poster(),
            behaviour: Behaviour::Shunt { never_finishes },
        })),
    )
}

/// The payload of the C++ tests: `SetPostPayload(type, 2, " ")` sends the
/// bytes of " " and a NUL terminator.
const SHUNT_PAYLOAD: &[u8] = b" \0";

/// Sends one POST and returns (success, os_error, response_code).
fn post(bridge: &mut HttpBridge) -> (bool, i32, i32) {
    let mut os_error = 0;
    let mut response_code = 0;
    let success = bridge.make_synchronous_post(&mut os_error, &mut response_code);
    (success, os_error, response_code)
}

// ---------------------------------------------------------------------------
// The tests.

/// `TestMakeSynchronousPostShunted`.
#[test]
fn test_make_synchronous_post_shunted() {
    let io = IoThread::start();
    let mut http_bridge = shunted_bridge(&io, false);
    http_bridge.set_url(&gurl("http://www.google.com:9999"));
    http_bridge.set_post_payload("text/plain", SHUNT_PAYLOAD);

    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(success);
    assert_eq!(200, response_code);
    assert_eq!(0, os_error);

    assert_eq!(8, http_bridge.get_response_content_length());
    assert_eq!(
        "success!",
        String::from_utf8_lossy(http_bridge.get_response_content())
    );
}

/// `CompressedRequestPayloadCheck`: the round trip of a compressed body.
#[test]
fn compressed_request_payload_check() {
    let io = IoThread::start();
    let mut http_bridge = build_bridge(&io);

    let payload = "this should be echoed back, this should be echoed back.";
    http_bridge.set_url(&server_url("/echo"));
    http_bridge.set_post_payload("application/x-www-form-urlencoded", payload.as_bytes());
    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(success);
    assert_eq!(200, response_code);
    assert_eq!(0, os_error);

    // Verifying compression, check if the actual payload is compressed correctly.
    assert!(payload.len() > http_bridge.get_response_content_length());
    let compressed_payload = http_bridge.get_response_content();
    let uncompressed_payload = gzip_uncompress(compressed_payload);
    assert_eq!(Some(payload.as_bytes().to_vec()), uncompressed_payload);
}

/// `CompressedRequestHeaderCheck`: the headers of the compressed request.
#[test]
fn compressed_request_header_check() {
    let io = IoThread::start();
    let mut http_bridge = build_bridge(&io);

    http_bridge.set_url(&server_url("/echoall"));

    // The payload includes the NUL terminator, as in the C++ `length() + 1`.
    let test_payload = b"###TEST PAYLOAD###\0";
    http_bridge.set_post_payload("text/html", test_payload);

    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(success);
    assert_eq!(200, response_code);
    assert_eq!(0, os_error);

    let response = String::from_utf8_lossy(http_bridge.get_response_content()).into_owned();
    assert!(response.contains("Content-Encoding: gzip"));
    assert!(response.contains("Accept-Encoding: gzip, deflate"));
    assert!(response.contains(&format!("User-Agent: {USER_AGENT}")));
}

/// `TestExtraRequestHeaders`.
#[test]
fn test_extra_request_headers() {
    let io = IoThread::start();
    let mut http_bridge = build_bridge(&io);

    http_bridge.set_url(&server_url("/echoall"));
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"test", b"fnord");
    http_bridge.set_extra_request_headers(&headers);

    let test_payload = b"###TEST PAYLOAD###\0";
    http_bridge.set_post_payload("text/html", test_payload);

    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(success);
    assert_eq!(200, response_code);
    assert_eq!(0, os_error);

    let response = String::from_utf8_lossy(http_bridge.get_response_content()).into_owned();
    assert!(response.contains("fnord"));
}

/// `TestResponseHeader`.
#[test]
fn test_response_header() {
    let io = IoThread::start();
    let mut http_bridge = build_bridge(&io);

    http_bridge.set_url(&server_url("/echoall"));

    let test_payload = b"###TEST PAYLOAD###\0";
    http_bridge.set_post_payload("text/html", test_payload);

    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(success);
    assert_eq!(200, response_code);
    assert_eq!(0, os_error);

    assert_eq!(
        "text/html",
        http_bridge.get_response_header_value("Content-type")
    );
    assert!(http_bridge
        .get_response_header_value("invalid-header")
        .is_empty());
}

/// `HttpErrors`: the error statuses are results, and they are returned.
#[test]
fn http_errors() {
    let io = IoThread::start();
    // A sample collection of HTTP errors that can be relevant to sync engine.
    let http_errors = [400, 401, 404, 409, 500, 502, 503, 504];
    for code in http_errors {
        let mut http_bridge = build_bridge(&io);
        http_bridge.set_url(&server_url(&format!("/echo?status={code}")));

        let test_payload = b"###TEST PAYLOAD###\0";
        http_bridge.set_post_payload("text/html", test_payload);

        let (success, os_error, response_code) = post(&mut http_bridge);
        assert!(success, "Sync failed for HTTP code status {code}");
        assert_eq!(code, response_code);
        assert_eq!(0, os_error);
    }
}

/// `NetErrorUnreached`: the test server is not started, so the request fails.
#[test]
fn net_error_unreached() {
    let io = IoThread::start();
    // The test deliberately does not start the test server.
    let mut http_bridge = build_bridge(&io);

    http_bridge.set_url(&gurl("http://anything:9999"));

    let test_payload = b"###TEST PAYLOAD###\0";
    http_bridge.set_post_payload("text/html", test_payload);

    let (success, os_error, response_code) = post(&mut http_bridge);
    assert!(!success);
    assert_eq!(-1, response_code);
    assert_ne!(0, os_error);
}

/// `Abort`: the request is aborted before the post runs.
#[test]
fn abort() {
    let io = IoThread::start();
    let mut http_bridge = shunted_bridge(&io, true);
    http_bridge.set_url(&gurl("http://www.google.com:9999"));
    http_bridge.set_post_payload("text/plain", SHUNT_PAYLOAD);
    let handle: HttpBridgeHandle = http_bridge.handle();

    io.post(move || handle.abort());
    let (success, os_error, _) = post(&mut http_bridge);
    assert!(!success);
    assert_eq!(ERR_ABORTED, os_error);
}

/// `AbortLate`: aborting a finished request does nothing.
#[test]
fn abort_late() {
    let io = IoThread::start();
    let mut http_bridge = shunted_bridge(&io, false);
    http_bridge.set_url(&gurl("http://www.google.com:9999"));
    http_bridge.set_post_payload("text/plain", SHUNT_PAYLOAD);

    let (success, _, _) = post(&mut http_bridge);
    assert!(success);
    // Ensures no double free of the loader, and no second completion.
    http_bridge.abort();
}

/// `AbortAndReleaseBeforeFetchComplete`: the bridge is released on the sync
/// thread before the completion callback of the fetch runs. The completion
/// callback still runs, and nothing fails.
#[test]
fn abort_and_release_before_fetch_complete() {
    let mut io = IoThread::start();

    // The bridge that the sync thread makes, for the main thread to reach.
    let bridge_for_race_test: Arc<Mutex<Option<HttpBridgeHandle>>> = Arc::new(Mutex::new(None));
    let signal_when_created = Arc::new(TestEvent::default());
    let signal_when_released = Arc::new(TestEvent::default());

    // The sync thread blocks in MakeSynchronousPost, until the fetch is aborted.
    let sync_poster = io.poster();
    let sync_bridge_slot = Arc::clone(&bridge_for_race_test);
    let sync_created = Arc::clone(&signal_when_created);
    let sync_released = Arc::clone(&signal_when_released);
    let sync_thread = thread::spawn(move || {
        let mut http_bridge = HttpBridge::new(
            USER_AGENT,
            env(),
            sync_poster.clone(),
            Some(Box::new(FakePending {
                poster: sync_poster,
                behaviour: Behaviour::Shunt {
                    never_finishes: true,
                },
            })),
        );
        http_bridge.set_url(&gurl("http://www.google.com:9999"));
        http_bridge.set_post_payload("text/plain", SHUNT_PAYLOAD);
        *lock(&sync_bridge_slot) = Some(http_bridge.handle());
        sync_created.signal();

        let _ = post(&mut http_bridge);
        *lock(&sync_bridge_slot) = None;
        drop(http_bridge);
        sync_released.signal();
    });

    // Stop the IO thread so that the order of the operations is ours: the
    // waiter runs first, and the post of the sync thread waits behind it.
    let io_waiter = Arc::new(TestEvent::default());
    let waiter = Arc::clone(&io_waiter);
    io.post(move || waiter.wait());

    signal_when_created.wait(); // Wait till there is a bridge to abort.
    let handle = lock(&bridge_for_race_test)
        .clone()
        .expect("the sync thread stored its bridge");

    // Schedule the fetch completion callback (but don't run it yet).
    let completion_handle = handle.clone();
    io.post(move || completion_handle.on_url_load_complete(Some(b"success!".to_vec())));

    // Abort the fetch. This is smart enough to handle the case where the bridge
    // is released on the sync thread before the completion callback runs.
    handle.abort();

    // Wait until the sync thread releases its reference on the bridge.
    signal_when_released.wait();
    assert!(lock(&bridge_for_race_test).is_none());

    // Unleash the hounds. The completion callback runs after the abort, and it
    // does nothing, as the abort has already reported the result.
    io_waiter.signal();

    // Done.
    sync_thread.join().ok();
    io.stop();
}

// ---------------------------------------------------------------------------
// The fake behaviour, checked on its own. The C++ tests depend on it.

#[test]
fn lz77_round_trips_and_compresses_repeats() {
    let payload = b"this should be echoed back, this should be echoed back.";
    let compressed = lz77_compress(payload);
    assert!(compressed.len() < payload.len());
    assert_eq!(Some(payload.to_vec()), lz77_uncompress(&compressed));
    assert_eq!(None, lz77_uncompress(&[7, 0]));
}
