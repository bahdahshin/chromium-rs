// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `HttpCacheWriters`, ported from `http_cache_writers_unittest.cc`.
//!
//! The fixture uses fakes in place of the mock disk cache, the mock network
//! transaction and the cache. Tasks run on a queue that
//! [`TaskQueue::run_until_idle`] drains, as the C++ `RunUntilIdle` does. The
//! disk fake applies a write at once and delays only its callback, as
//! `MockDiskEntry` does.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::Feature;
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::net_error_list::{
    Error, ERR_CACHE_READ_FAILURE, ERR_CACHE_WRITE_FAILURE, ERR_INTERNET_DISCONNECTED,
    ERR_IO_PENDING, OK,
};
use net_base_s2::proxy_server::ProxyDeps;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, VectorIOBuffer};
use net_base_s4::load_timing_internal_info::LoadTimingInternalInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_http_s4::disk_cache::{Entry, RangeResult, RangeResultCallback};
use net_http_s4::external::{SSLPrivateKey, WebSocketHandshakeStreamCreateHelper};
use net_http_s4::http_raw_request_headers::RequestHeadersCallback;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s4::http_response_info::{HttpResponseInfo, HttpResponseInfoDeps};
use net_http_s4::http_transaction::{ConnectedCallback, HttpTransaction};
use net_http_s5::http_cache::{
    CacheTransaction, HttpCache, ParallelWritingPattern, TransactionMode,
};
use net_http_s9::partial_data::PartialData;
use net_socket_s1::connection_attempts::ConnectionAttempts;
use net_ssl_s1::x509_certificate::X509Certificate;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};

use super::*;

// The URL, method and body of `kSimpleGET_Transaction`.
const SIMPLE_GET_URL: &str = "http://www.google.com/";
const SIMPLE_GET_DATA: &[u8] = b"<html><body>Google Blah Blah</body></html>";
// The body of `kCompressibleBody`.
const COMPRESSIBLE_BODY: &[u8] = b"The quick brown fox jumps over the lazy dog. \
The quick brown fox jumps over the lazy dog. \
The quick brown fox jumps over the lazy dog. ";
const DEFAULT_BUFFER_SIZE: i32 = 256;
const DEFAULT_PRIORITY: RequestPriority = RequestPriority::Idle;

/// `GenerateCacheKey(url)`: `1/0/` and the URL.
fn generate_cache_key(url: &str) -> Vec<u8> {
    let mut key = b"1/0/".to_vec();
    key.extend_from_slice(url.as_bytes());
    key
}

/// The serialized header block of a response: lines end with NUL, and the
/// block ends with one more NUL, as `URLResponseHead::headers` holds it.
fn raw_headers(text: &str) -> Vec<u8> {
    let mut raw: Vec<u8> = text
        .bytes()
        .map(|b| if b == b'\n' { 0 } else { b })
        .collect();
    if !raw.is_empty() {
        raw.push(0);
    }
    raw
}

/// The fake dependencies: URL authority, IDNA, header and response info
/// dependencies. Dates are not parsed: the fixtures use an entity tag, which
/// is a strong validator on its own. Content types and histograms are not
/// used by the writers.
struct TestDeps;

impl UrlAuthority for TestDeps {
    fn parse_authority(&self, spec: &str) -> Authority {
        let whole = Component {
            begin: 0,
            len: spec.len() as i32,
        };
        let [username, password, hostname, port] =
            parse_authority(spec.as_bytes(), &whole, ParserMode::SpecialUrl);
        Authority {
            username,
            password,
            hostname,
            port,
        }
    }
}

impl Idna for TestDeps {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl ProxyDeps for TestDeps {
    fn idna(&self) -> &dyn Idna {
        self
    }
}

impl HttpResponseInfoDeps for TestDeps {
    fn proxy_deps(&self) -> &dyn ProxyDeps {
        self
    }

    fn create_certificate_from_pickle(
        &self,
        _iter: &mut PickleIterator<'_>,
    ) -> Option<Arc<dyn X509Certificate>> {
        None
    }

    fn persist_certificate(&self, _cert: &dyn X509Certificate, _pickle: &mut Pickle) {}

    fn read_signed_certificate_timestamp_from_pickle(&self, iter: &mut PickleIterator<'_>) -> bool {
        iter.read_string().is_some()
    }

    fn cipher_uses_ecdhe_key_exchange(&self, cipher_suite: u16) -> bool {
        // TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256.
        cipher_suite == 0xcca8
    }
}

impl ResponseHeadersDeps for TestDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// A posted task.
type Task = Box<dyn FnOnce()>;

/// The fake task runner. Posted tasks, and the callbacks of the fake IO, run
/// when `run_until_idle` is called.
#[derive(Clone, Default)]
struct TaskQueue(Rc<RefCell<VecDeque<Task>>>);

impl TaskQueue {
    fn post(&self, task: Box<dyn FnOnce()>) {
        self.0.borrow_mut().push_back(task);
    }

    /// Runs one task. Returns false if there was none.
    fn run_one(&self) -> bool {
        let task = self.0.borrow_mut().pop_front();
        match task {
            Some(task) => {
                task();
                true
            }
            None => false,
        }
    }

    fn run_until_idle(&self) {
        while self.run_one() {}
    }
}

/// A completion callback that stores its result. Each value has its own
/// result: build one per read, never by cloning a value.
#[derive(Default)]
struct TestCallback {
    result: Rc<Cell<Option<i32>>>,
}

impl TestCallback {
    fn callback(&self) -> CompletionOnceCallback {
        let result = self.result.clone();
        Box::new(move |value| result.set(Some(value)))
    }

    fn have_result(&self) -> bool {
        self.result.get().is_some()
    }

    /// `WaitForResult()`: runs the queue until the result is there.
    ///
    /// # Panics
    ///
    /// Panics if no task can give a result (the C++ test would hang).
    fn wait_for_result(&self, queue: &TaskQueue) -> i32 {
        loop {
            if let Some(value) = self.result.get() {
                return value;
            }
            assert!(queue.run_one(), "no result is pending");
        }
    }

    /// `GetResult(rv)`: `rv` if it is not pending, else the result.
    fn get_result(&self, queue: &TaskQueue, rv: i32) -> i32 {
        if rv == ERR_IO_PENDING {
            self.wait_for_result(queue)
        } else {
            rv
        }
    }
}

/// The disk entry of the fixture. Its writes are applied at once. Their
/// callbacks are posted, and a deferred write keeps its callback until it is
/// resumed, as `MockDiskEntry` does.
struct FakeDisk {
    queue: TaskQueue,
    streams: [Vec<u8>; 3],
    /// `FAIL_WRITE`: writes fail with `ERR_CACHE_READ_FAILURE`.
    fail_writes: bool,
    /// `SetDefer(DEFER_WRITE)`: the next write keeps its callback.
    defer_next_write: bool,
    /// `resume_callback_` and `resume_return_code_`.
    resume: Option<(CompletionOnceCallback, i32)>,
}

impl FakeDisk {
    /// `ResumeDiskEntryOperation()`.
    fn resume_operation(&mut self) {
        if let Some((callback, rv)) = self.resume.take() {
            self.queue.post(Box::new(move || callback(rv)));
        }
    }
}

impl Entry for FakeDisk {
    fn doom(&mut self) {}

    fn close(&mut self) {}

    fn get_key(&self) -> Vec<u8> {
        generate_cache_key(SIMPLE_GET_URL)
    }

    fn get_last_used(&self) -> Time {
        Time::default()
    }

    fn get_data_size(&self, index: i32) -> i64 {
        self.streams
            .get(index as usize)
            .map_or(0, |stream| stream.len() as i64)
    }

    fn read_data(
        &mut self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let Some(stream) = self.streams.get(index as usize) else {
            return OK;
        };
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(buf_len).unwrap_or(0));
        let rv = match stream.get(start..end.min(stream.len())) {
            Some(data) => {
                buf.fill(data);
                data.len() as i32
            }
            None => ERR_CACHE_READ_FAILURE,
        };
        self.queue.post(Box::new(move || callback(rv)));
        ERR_IO_PENDING
    }

    fn write_data(
        &mut self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        truncate: bool,
    ) -> i32 {
        // The writers always truncate, as the mock asserts.
        assert!(truncate, "MockDiskEntry::WriteData expects truncate");
        if self.fail_writes {
            self.queue
                .post(Box::new(move || callback(ERR_CACHE_READ_FAILURE)));
            return ERR_IO_PENDING;
        }
        let Ok(start) = usize::try_from(offset) else {
            return net_base_s2::net_error_list::ERR_FAILED;
        };
        let Ok(len) = usize::try_from(buf_len) else {
            return net_base_s2::net_error_list::ERR_FAILED;
        };
        let Some(stream) = self.streams.get_mut(index as usize) else {
            return net_base_s2::net_error_list::ERR_FAILED;
        };
        if start > stream.len() {
            return net_base_s2::net_error_list::ERR_FAILED;
        }
        // Resize and copy the bytes, as the mock does.
        stream.resize(start + len, 0);
        if len > 0 {
            let data = buf.first(len);
            stream[start..start + data.len()].copy_from_slice(data);
        }
        if self.defer_next_write {
            self.defer_next_write = false;
            self.resume = Some((callback, buf_len));
            return ERR_IO_PENDING;
        }
        self.queue.post(Box::new(move || callback(buf_len)));
        ERR_IO_PENDING
    }

    fn read_sparse_data(
        &mut self,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        // The writers do not use sparse entries.
        net_base_s2::net_error_list::ERR_FAILED
    }

    fn write_sparse_data(
        &mut self,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        net_base_s2::net_error_list::ERR_FAILED
    }

    fn get_available_range(
        &mut self,
        _offset: i64,
        _len: i32,
        _callback: RangeResultCallback,
    ) -> RangeResult {
        RangeResult::default()
    }

    fn could_be_sparse(&self) -> bool {
        false
    }

    fn cancel_sparse_io(&mut self) {}

    fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> Error {
        OK
    }

    fn set_last_used_time_for_test(&mut self, _time: Time) {}
}

/// The entry that the writers work on: the fake disk and the doomed flag.
struct FakeEntry {
    disk: RefCell<FakeDisk>,
}

impl WriterEntry for FakeEntry {
    fn with_disk_entry(&self, f: &mut dyn FnMut(&mut dyn Entry)) {
        let mut disk = self.disk.borrow_mut();
        f(&mut *disk);
    }

    fn is_doomed(&self) -> bool {
        false
    }

    fn active_entry(&self) -> Option<Rc<net_http_s5::http_cache::ActiveEntry>> {
        None
    }
}

/// The compressor of the fake: it stores its input unchanged, and gives
/// `finalize` a one-byte trailer, so that the finalize write has data. It
/// fails once the input is more than the limit, as zstd does.
struct FakeCompressor {
    total_input: i64,
    max_uncompressed: Option<i64>,
    output: Vec<u8>,
}

impl CacheBodyCompressor for FakeCompressor {
    fn init(&mut self) -> bool {
        true
    }

    fn set_max_uncompressed_size_for_testing(&mut self, size: i64) {
        self.max_uncompressed = Some(size);
    }

    fn compress(&mut self, input: &[u8], _is_last_chunk: bool) -> i32 {
        self.total_input += input.len() as i64;
        if let Some(max) = self.max_uncompressed {
            if self.total_input > max {
                return -1;
            }
        }
        self.output = input.to_vec();
        input.len() as i32
    }

    fn finalize(&mut self) -> i32 {
        self.output = vec![b'E'];
        0
    }

    fn output_buffer(&self) -> Rc<dyn IOBuffer> {
        Rc::new(VectorIOBuffer::new(self.output.clone()))
    }

    fn output_length(&self) -> usize {
        self.output.len()
    }

    fn total_input_bytes(&self) -> i64 {
        self.total_input
    }
}

/// The dependencies of the writers in the fixture.
struct FakeDeps {
    queue: TaskQueue,
    test: TestDeps,
    /// Both zstd features. The compression tests turn them on.
    compression_enabled: Cell<bool>,
}

impl WritersDeps for FakeDeps {
    fn response_info_deps(&self) -> &dyn HttpResponseInfoDeps {
        &self.test
    }

    fn response_headers_deps(&self) -> &dyn ResponseHeadersDeps {
        &self.test
    }

    fn is_feature_enabled(&self, _feature: &Feature) -> bool {
        self.compression_enabled.get()
    }

    fn create_compressor(&self) -> Box<dyn CacheBodyCompressor> {
        Box::new(FakeCompressor {
            total_input: 0,
            max_uncompressed: None,
            output: Vec::new(),
        })
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.queue.post(task);
    }

    fn now_ticks(&self) -> TimeTicks {
        // The timing of the disk writes is not checked by these tests.
        TimeTicks::default()
    }
}

/// The cache of the fixture: it counts the calls of the writers.
#[derive(Default)]
struct FakeCache {
    done_count: Cell<i32>,
    make_readers_size: Cell<usize>,
    last_success: Cell<bool>,
    last_should_keep_entry: Cell<bool>,
    doom_count: Cell<i32>,
    on_doom_entry: RefCell<Option<Box<dyn FnOnce()>>>,
    compression_max: Cell<Option<i64>>,
}

impl WriterCache for FakeCache {
    fn writers_doom_entry_restart_transactions(&self, _entry: Rc<dyn WriterEntry>) {
        self.doom_count.set(self.doom_count.get() + 1);
        let callback = self.on_doom_entry.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn writers_done_writing_to_entry(
        &self,
        _entry: Rc<dyn WriterEntry>,
        success: bool,
        should_keep_entry: bool,
        make_readers: Vec<Rc<dyn WriterTransaction>>,
    ) {
        self.done_count.set(self.done_count.get() + 1);
        self.make_readers_size.set(make_readers.len());
        self.last_success.set(success);
        self.last_should_keep_entry.set(should_keep_entry);
    }

    fn compression_max_size_for_testing(&self) -> Option<i64> {
        self.compression_max.get()
    }
}

/// A transaction of the fixture, as the writers see it.
struct FakeTransaction {
    id: u64,
    priority: Cell<RequestPriority>,
    partial: Option<Rc<RefCell<PartialData>>>,
    truncated: bool,
    response_info: Option<Rc<HttpResponseInfo>>,
    removed_with: Cell<Option<i32>>,
    disk_write_time: Cell<TimeDelta>,
}

impl FakeTransaction {
    fn set_priority(&self, priority: RequestPriority) {
        self.priority.set(priority);
    }
}

impl CacheTransaction for FakeTransaction {
    fn id(&self) -> u64 {
        self.id
    }

    fn key(&self) -> Vec<u8> {
        generate_cache_key(SIMPLE_GET_URL)
    }

    fn priority(&self) -> RequestPriority {
        self.priority.get()
    }

    fn method(&self) -> String {
        "GET".to_string()
    }

    fn mode(&self) -> TransactionMode {
        TransactionMode::READ_WRITE
    }

    fn partial(&self) -> bool {
        self.partial.is_some()
    }

    fn is_truncated(&self) -> bool {
        self.truncated
    }

    fn response_info(&self) -> Option<Rc<HttpResponseInfo>> {
        self.response_info.clone()
    }

    fn cache_io_callback(&self, _result: Error) {}

    fn reset_cache_pending_state(&self) {}

    fn cancel_entry_lock_timeout(&self) {}

    fn write_mode_transaction_about_to_become_reader(&self) {}

    fn set_validating_cannot_proceed(&self) {}
}

impl WriterTransaction for FakeTransaction {
    fn writer_about_to_be_removed_from_entry(&self, result: i32) {
        self.removed_with.set(Some(result));
    }

    fn add_disk_cache_write_time(&self, elapsed: TimeDelta) {
        self.disk_write_time.set(elapsed);
    }
}

/// The network transaction of the fixture. It serves `body`, or fails every
/// read with `read_error`.
struct FakeNetwork {
    queue: TaskQueue,
    body: Vec<u8>,
    position: usize,
    read_error: Error,
    info: HttpResponseInfo,
}

impl HttpTransaction for FakeNetwork {
    fn start(
        &mut self,
        _request_info: &HttpRequestInfo,
        callback: CompletionOnceCallback,
        _net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        self.queue.post(Box::new(move || callback(OK)));
        ERR_IO_PENDING
    }

    fn restart_ignoring_last_error(&mut self, _callback: CompletionOnceCallback) -> i32 {
        ERR_INTERNET_DISCONNECTED
    }

    fn restart_with_certificate(
        &mut self,
        _client_cert: Option<Arc<dyn X509Certificate>>,
        _client_private_key: Option<Arc<dyn SSLPrivateKey>>,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_INTERNET_DISCONNECTED
    }

    fn restart_with_auth(
        &mut self,
        _credentials: &AuthCredentials,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_INTERNET_DISCONNECTED
    }

    fn is_ready_to_restart_for_auth(&mut self) -> bool {
        false
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        if self.read_error != OK {
            let error = self.read_error;
            self.queue.post(Box::new(move || callback(error)));
            return ERR_IO_PENDING;
        }
        let remaining = &self.body[self.position..];
        let count = remaining.len().min(usize::try_from(buf_len).unwrap_or(0));
        // The consumer's buffer takes the data once, as the network read does.
        buf.fill(&remaining[..count]);
        self.position += count;
        let rv = count as i32;
        self.queue.post(Box::new(move || callback(rv)));
        ERR_IO_PENDING
    }

    fn stop_caching(&mut self) {}

    fn get_total_received_bytes(&self) -> i64 {
        self.position as i64
    }

    fn get_total_sent_bytes(&self) -> i64 {
        0
    }

    fn get_received_body_bytes(&self) -> i64 {
        self.position as i64
    }

    fn done_reading(&mut self) {}

    fn get_response_info(&self) -> Option<&HttpResponseInfo> {
        Some(&self.info)
    }

    fn get_load_state(&self) -> LoadState {
        LoadState::Idle
    }

    fn get_load_timing_info(&self, _load_timing_info: &mut LoadTimingInfo) -> bool {
        false
    }

    fn populate_load_timing_internal_info(
        &self,
        _load_timing_internal_info: &mut LoadTimingInternalInfo,
    ) {
    }

    fn get_remote_endpoint(&self, _endpoint: &mut IPEndPoint) -> bool {
        false
    }

    fn populate_net_error_details(&self, _details: &mut NetErrorDetails) {}

    /// The mock keeps no priority: the writers' tests do not check it.
    fn set_priority(&mut self, _priority: RequestPriority) {}

    fn set_web_socket_handshake_stream_create_helper(
        &mut self,
        _create_helper: Option<&dyn WebSocketHandshakeStreamCreateHelper>,
    ) {
    }

    fn set_connected_callback(&mut self, _callback: ConnectedCallback) {}

    fn set_request_headers_callback(&mut self, _callback: RequestHeadersCallback) {}

    fn set_early_response_headers_callback(
        &mut self,
        _callback: net_http_s1::http_response_headers::ResponseHeadersCallback,
    ) {
    }

    fn set_response_headers_callback(
        &mut self,
        _callback: net_http_s1::http_response_headers::ResponseHeadersCallback,
    ) {
    }

    fn set_modify_request_headers_callback(
        &mut self,
        _callback: Arc<dyn Fn(&mut HttpRequestHeaders)>,
    ) {
    }

    fn set_is_shared_dictionary_read_allowed_callback(&mut self, _callback: Arc<dyn Fn() -> bool>) {
    }

    fn get_connection_attempts(&self) -> ConnectionAttempts {
        ConnectionAttempts::default()
    }

    fn close_connection_on_destruction(&mut self) {}
}

/// `kSimpleGET_Transaction` with the fixture's response headers.
struct Fixture {
    queue: TaskQueue,
    deps: Rc<FakeDeps>,
    cache: Rc<FakeCache>,
    entry: Rc<FakeEntry>,
    /// The writers. The cache's callback can clear it, as `ResetWriters` does.
    writers: Rc<RefCell<Option<Rc<HttpCacheWriters>>>>,
    /// The response headers of the network transaction, as text.
    response_headers: String,
    body: Vec<u8>,
    did_use_shared_dictionary: bool,
    read_error: Error,
    /// `response_info_`: the response info of the first transaction.
    response_info: HttpResponseInfo,
    transactions: Vec<Rc<FakeTransaction>>,
    next_id: u64,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let disk = FakeDisk {
            queue: queue.clone(),
            streams: [Vec::new(), Vec::new(), Vec::new()],
            fail_writes: false,
            defer_next_write: false,
            resume: None,
        };
        Self {
            queue: queue.clone(),
            deps: Rc::new(FakeDeps {
                queue,
                test: TestDeps,
                compression_enabled: Cell::new(false),
            }),
            cache: Rc::new(FakeCache::default()),
            entry: Rc::new(FakeEntry {
                disk: RefCell::new(disk),
            }),
            writers: Rc::new(RefCell::new(None)),
            response_headers: "Last-Modified: Wed, 28 Nov 2007 00:40:09 GMT\n\
Content-Length: 22\n\
Etag: \"foopy\"\n"
                .to_string(),
            body: SIMPLE_GET_DATA.to_vec(),
            did_use_shared_dictionary: false,
            read_error: OK,
            response_info: HttpResponseInfo::default(),
            transactions: Vec::new(),
            next_id: 1,
        }
    }

    /// The headers of the network transaction: the status line, then the
    /// fixture's headers.
    fn network_info(&self, extra_headers: &str) -> HttpResponseInfo {
        let text = format!(
            "HTTP/1.1 200 OK\n{}{}",
            self.response_headers, extra_headers
        );
        let headers = HttpResponseHeaders::new(&TestDeps, &raw_headers(&text));
        HttpResponseInfo {
            headers: Some(Arc::new(headers)),
            did_use_shared_dictionary: self.did_use_shared_dictionary,
            ..HttpResponseInfo::default()
        }
    }

    /// `CreateWriters()`.
    fn create_writers(&mut self) {
        let writers =
            HttpCacheWriters::new(self.cache.clone(), self.deps.clone(), self.entry.clone());
        *self.writers.borrow_mut() = Some(writers);
    }

    fn writers(&self) -> Rc<HttpCacheWriters> {
        self.writers
            .borrow()
            .clone()
            .unwrap_or_else(|| panic!("the writers were reset"))
    }

    fn writers_is_none(&self) -> bool {
        self.writers.borrow().is_none()
    }

    fn make_transaction(&mut self, priority: RequestPriority) -> Rc<FakeTransaction> {
        let id = self.next_id;
        self.next_id += 1;
        Rc::new(FakeTransaction {
            id,
            priority: Cell::new(priority),
            partial: None,
            truncated: false,
            response_info: None,
            removed_with: Cell::new(None),
            disk_write_time: Cell::new(TimeDelta::default()),
        })
    }

    /// `CreateWritersAddTransaction(pattern, content_encoding_present)`.
    fn create_writers_add_transaction(
        &mut self,
        pattern: ParallelWritingPattern,
        content_encoding_present: bool,
    ) {
        let extra = if content_encoding_present {
            "Content-Encoding: gzip\n"
        } else {
            ""
        };
        // The network transaction gives the response info.
        let info = self.network_info(extra);
        let transaction = self.make_transaction(DEFAULT_PRIORITY);
        self.create_writers();
        let writers = self.writers();
        assert!(writers.is_empty());

        let transaction_info = TransactionInfo::new(
            transaction.partial.clone(),
            transaction.is_truncated(),
            info.clone(),
        );
        let transaction_ref: Rc<dyn WriterTransaction> = transaction.clone();
        writers.add_transaction(
            transaction_ref.clone(),
            pattern,
            transaction.priority(),
            transaction_info,
        );
        let network = self.network(info.clone());
        writers.set_network_transaction(&transaction_ref, network);
        assert!(writers.has_transaction(&*transaction_ref));
        self.response_info = info;
        self.transactions.push(transaction);
    }

    fn network(&self, info: HttpResponseInfo) -> Box<dyn HttpTransaction> {
        Box::new(FakeNetwork {
            queue: self.queue.clone(),
            body: self.body.clone(),
            position: 0,
            read_error: self.read_error,
            info,
        })
    }

    fn create_writers_add_transaction_priority(
        &mut self,
        priority: RequestPriority,
        pattern: ParallelWritingPattern,
    ) {
        self.create_writers_add_transaction(pattern, false);
        self.transactions[0].set_priority(priority);
    }

    /// `AddTransactionToExistingWriters()`.
    fn add_transaction_to_existing_writers(&mut self) {
        let writers = self.writers();
        let transaction = self.make_transaction(DEFAULT_PRIORITY);
        let info = TransactionInfo::new(
            transaction.partial.clone(),
            transaction.is_truncated(),
            self.response_info.clone(),
        );
        let transaction_ref: Rc<dyn WriterTransaction> = transaction.clone();
        writers.add_transaction(
            transaction_ref,
            ParallelWritingPattern::Join,
            transaction.priority(),
            info,
        );
        self.transactions.push(transaction);
    }

    /// `Read(&result)` on the first transaction: reads until the end.
    fn read(&self) -> Result<Vec<u8>, i32> {
        self.read_from(0)
    }

    fn read_from(&self, index: usize) -> Result<Vec<u8>, i32> {
        let mut content = Vec::new();
        loop {
            let buf = Rc::new(FillOnceIOBuffer::new(DEFAULT_BUFFER_SIZE as usize));
            let callback = TestCallback::default();
            let transaction: Rc<dyn WriterTransaction> = self.transactions[index].clone();
            let mut rv = self.writers().read(
                buf.clone(),
                DEFAULT_BUFFER_SIZE,
                callback.callback(),
                transaction,
            );
            if rv == ERR_IO_PENDING {
                rv = callback.wait_for_result(&self.queue);
                self.queue.run_until_idle();
            }
            if rv > 0 {
                content.extend_from_slice(&buf.span()[..rv as usize]);
            } else if rv < 0 {
                return Err(rv);
            }
            if rv <= 0 {
                return Ok(content);
            }
        }
    }

    /// `Truncated()`: the truncated flag of the stored response info.
    fn truncated(&self) -> bool {
        let data = self.entry.disk.borrow().streams[0].clone();
        if data.is_empty() {
            return false;
        }
        let mut info = HttpResponseInfo::default();
        let mut truncated = false;
        HttpCache::parse_response_info(&TestDeps, &data, &mut info, &mut truncated);
        truncated
    }

    fn should_keep_entry(&self) -> bool {
        self.writers().state.borrow().should_keep_entry
    }

    fn should_truncate(&self) -> bool {
        self.writers().should_truncate()
    }

    fn can_add_writers(&self) -> bool {
        self.writers().can_add_writers().0
    }

    /// `StopCaching()`: the C++ helper passes a transaction, which is `true`
    /// as a `bool`, so the entry is kept.
    fn stop_caching(&self) -> bool {
        self.writers().stop_caching(true)
    }
}

/// `WritersTest::DeleteTransactionType`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeleteTransactionType {
    None,
    Active,
    Waiting,
    Idle,
}

/// A read of `size` bytes by transaction `index`. Returns the result, the
/// buffer and the callback. The result is still pending if the callback has
/// none.
fn start_read(
    fixture: &Fixture,
    index: usize,
    size: usize,
) -> (i32, Rc<FillOnceIOBuffer>, TestCallback) {
    let buf = Rc::new(FillOnceIOBuffer::new(size));
    let callback = TestCallback::default();
    let transaction: Rc<dyn WriterTransaction> = fixture.transactions[index].clone();
    let rv = fixture
        .writers()
        .read(buf.clone(), size as i32, callback.callback(), transaction);
    (rv, buf, callback)
}

/// The first `count` bytes of a buffer, as the consumer reads them.
fn bytes_of(buf: &FillOnceIOBuffer, count: i32) -> Vec<u8> {
    buf.span()[..count as usize].to_vec()
}

impl Fixture {
    /// `CreateWritersAddTransactionPriority(priority, pattern)`.
    fn writers_with_priority(
        &mut self,
        priority: RequestPriority,
        pattern: ParallelWritingPattern,
    ) {
        self.create_writers_add_transaction_priority(priority, pattern);
    }

    /// `UpdateAndVerifyPriority(priority)`.
    fn update_and_verify_priority(&self, priority: RequestPriority) {
        let writers = self.writers();
        writers.update_priority();
        assert_eq!(priority, writers.priority());
    }

    /// `RemoveFirstTransaction()`.
    fn remove_first_transaction(&self) {
        let transaction: Rc<dyn WriterTransaction> = self.transactions[0].clone();
        self.writers().remove_transaction(&transaction, false);
    }

    /// `StopMidRead()`: two reads are started, and the second has begun but
    /// its callback has not run.
    fn stop_mid_read(&mut self) {
        self.create_writers_add_transaction(ParallelWritingPattern::Join, false);
        assert!(!self.writers().is_empty());
        assert_eq!(1, self.transactions.len());

        // Read a few bytes so that truncation is possible.
        let (rv, _buf, callback) = start_read(self, 0, 5);
        assert_eq!(ERR_IO_PENDING, rv);
        assert_eq!(5, callback.get_result(&self.queue, rv));

        // Start reading a few more bytes, and return.
        let buf = Rc::new(FillOnceIOBuffer::new(5));
        let transaction: Rc<dyn WriterTransaction> = self.transactions[0].clone();
        let rv = self.writers().read(buf, 5, Box::new(|_| {}), transaction);
        assert_eq!(ERR_IO_PENDING, rv);
    }

    /// `ReadFewBytes(&result)`: one read of 5 bytes by the first transaction.
    fn read_few_bytes(&self) -> Result<Vec<u8>, i32> {
        let (mut rv, buf, callback) = start_read(self, 0, 5);
        if rv == ERR_IO_PENDING {
            rv = callback.wait_for_result(&self.queue);
            self.queue.run_until_idle();
        }
        if rv > 0 {
            Ok(bytes_of(&buf, rv))
        } else if rv < 0 {
            Err(rv)
        } else {
            Ok(Vec::new())
        }
    }

    /// `ReadVerifyTwoDifferentBufferLengths(buffer_lengths)`.
    fn read_verify_two_different_buffer_lengths(&self, buffer_lengths: [i32; 2]) {
        assert_eq!(2, self.transactions.len());
        let writers = self.writers();
        let bufs: Vec<Rc<FillOnceIOBuffer>> = buffer_lengths
            .iter()
            .map(|&len| Rc::new(FillOnceIOBuffer::new(len as usize)))
            .collect();
        let callbacks: Vec<TestCallback> = buffer_lengths
            .iter()
            .map(|_| TestCallback::default())
            .collect();
        // Multiple transactions should be able to read with different sized
        // buffers.
        for i in 0..2 {
            let transaction: Rc<dyn WriterTransaction> = self.transactions[i].clone();
            let rv = writers.read(
                bufs[i].clone(),
                buffer_lengths[i],
                callbacks[i].callback(),
                transaction,
            );
            assert_eq!(ERR_IO_PENDING, rv);
        }
        // If the first buffer is smaller, the second reads only as much.
        let expected_lengths = [buffer_lengths[0], buffer_lengths[0].min(buffer_lengths[1])];
        let mut results: Vec<Vec<u8>> = vec![Vec::new(), Vec::new()];
        for i in 0..2 {
            let rv = callbacks[i].wait_for_result(&self.queue);
            assert_eq!(expected_lengths[i], rv);
            results[i].extend_from_slice(&bufs[i].span()[..expected_lengths[i] as usize]);
        }
        assert_eq!(
            results[0][..expected_lengths[1] as usize].to_vec(),
            results[1]
        );
        assert_eq!(
            SIMPLE_GET_DATA[..expected_lengths[1] as usize].to_vec(),
            results[1]
        );
    }

    /// `ReadAllDeleteTransaction(delete_type)`: every transaction reads at
    /// once, and the delete type decides which transaction is removed.
    fn read_all_delete_transaction(&mut self, delete_type: DeleteTransactionType) {
        assert!(self.transactions.len() >= 3);
        let delete_index = match delete_type {
            DeleteTransactionType::None => usize::MAX,
            DeleteTransactionType::Active => 0,
            DeleteTransactionType::Waiting => 1,
            DeleteTransactionType::Idle => 2,
        };
        let deleting = delete_type != DeleteTransactionType::None;
        let mut results: Vec<Vec<u8>> = vec![Vec::new(); self.transactions.len()];
        let mut rv = 0;
        let mut first_iter = true;
        loop {
            let writers = self.writers();
            let count = self.transactions.len();
            let mut bufs: Vec<Rc<FillOnceIOBuffer>> = Vec::new();
            let callbacks: Vec<TestCallback> = (0..count)
                .map(|_| TestCallback::default())
                .collect::<Vec<_>>();
            for i in 0..count {
                bufs.push(Rc::new(FillOnceIOBuffer::new(DEFAULT_BUFFER_SIZE as usize)));
                // If a transaction was deleted in the first iteration, it does
                // not read in the later ones. An idle transaction does not read.
                if !first_iter && deleting && i == delete_index {
                    continue;
                }
                if delete_type == DeleteTransactionType::Idle && i == delete_index {
                    continue;
                }
                let transaction: Rc<dyn WriterTransaction> = self.transactions[i].clone();
                rv = writers.read(
                    bufs[i].clone(),
                    DEFAULT_BUFFER_SIZE,
                    callbacks[i].callback(),
                    transaction,
                );
                assert_eq!(ERR_IO_PENDING, rv);
            }
            if first_iter && deleting {
                let transaction: Rc<dyn WriterTransaction> =
                    self.transactions[delete_index].clone();
                writers.remove_transaction(&transaction, false);
            }
            // Adding a transaction mid-read succeeds.
            self.add_transaction_to_existing_writers();
            let mut rvs = Vec::new();
            for (i, callback) in callbacks.iter().enumerate() {
                if i == delete_index && deleting {
                    continue;
                }
                rv = callback.wait_for_result(&self.queue);
                rvs.push(rv);
            }
            // All transactions read the same length.
            for pair in rvs.windows(2) {
                assert_eq!(pair[0], pair[1]);
            }
            if rv > 0 {
                for (i, result) in results.iter_mut().enumerate() {
                    if i == delete_index && deleting && delete_type != DeleteTransactionType::Active
                    {
                        continue;
                    }
                    result.extend_from_slice(&bufs[i].span()[..rv as usize]);
                }
            }
            first_iter = false;
            if rv <= 0 {
                break;
            }
        }
        for (i, result) in results.iter().enumerate() {
            if i == delete_index && deleting && delete_type != DeleteTransactionType::Active {
                continue;
            }
            assert_eq!(SIMPLE_GET_DATA, result.as_slice());
        }
        assert_eq!(OK, rv);
    }

    /// `ReadAll()`.
    fn read_all(&mut self) {
        self.read_all_delete_transaction(DeleteTransactionType::None);
    }

    /// `ReadCacheWriteFailure(results)`. Returns the result of the active
    /// transaction.
    fn read_cache_write_failure(&mut self, results: &mut [Vec<u8>]) -> i32 {
        let mut active_transaction_rv;
        let mut first_iter = true;
        loop {
            let writers = self.writers();
            let count = results.len();
            let callbacks: Vec<TestCallback> = (0..count)
                .map(|_| TestCallback::default())
                .collect::<Vec<_>>();
            let mut bufs: Vec<Rc<FillOnceIOBuffer>> = Vec::new();
            // Fail the writes of the cache.
            self.entry.disk.borrow_mut().fail_writes = true;
            for i in 0..self.transactions.len() {
                bufs.push(Rc::new(FillOnceIOBuffer::new(30)));
                if !first_iter && i > 0 {
                    break;
                }
                let transaction: Rc<dyn WriterTransaction> = self.transactions[i].clone();
                let rv = writers.read(bufs[i].clone(), 30, callbacks[i].callback(), transaction);
                assert_eq!(ERR_IO_PENDING, rv);
            }
            active_transaction_rv = 0;
            for (i, callback) in callbacks.iter().enumerate() {
                // Only the active transaction succeeds.
                if i == 0 {
                    active_transaction_rv = callback.wait_for_result(&self.queue);
                    assert!(active_transaction_rv >= 0);
                    results[0].extend_from_slice(&bytes_of(&bufs[0], active_transaction_rv));
                } else if first_iter {
                    let rv = callback.wait_for_result(&self.queue);
                    assert_eq!(ERR_CACHE_WRITE_FAILURE, rv);
                }
            }
            first_iter = false;
            if active_transaction_rv <= 0 {
                break;
            }
        }
        active_transaction_rv
    }

    /// `ReadNetworkFailure(results, error)`: every transaction gets the error.
    fn read_network_failure(&mut self, count: usize, error: Error) -> Error {
        let writers = self.writers();
        let callbacks: Vec<TestCallback> = (0..count)
            .map(|_| TestCallback::default())
            .collect::<Vec<_>>();
        for (i, callback) in callbacks.iter().enumerate() {
            let buf = Rc::new(FillOnceIOBuffer::new(30));
            let transaction: Rc<dyn WriterTransaction> = self.transactions[i].clone();
            let rv = writers.read(buf, 30, callback.callback(), transaction);
            assert_eq!(ERR_IO_PENDING, rv);
        }
        for callback in &callbacks {
            let rv = callback.wait_for_result(&self.queue);
            assert_eq!(error, rv);
        }
        error
    }

    /// `ReadCompressed(size)`: one read, returning its result.
    fn read_once(&self, index: usize, size: usize) -> i32 {
        let (rv, _buf, callback) = start_read(self, index, size);
        callback.get_result(&self.queue, rv)
    }

    /// The response info of the fixture, after a change of the fixture's
    /// headers for the compression tests.
    fn use_compression_fixture(&mut self) {
        self.deps.compression_enabled.set(true);
        self.did_use_shared_dictionary = true;
        self.response_headers = "Cache-Control: max-age=10000\n".to_string();
        self.body = COMPRESSIBLE_BODY.to_vec();
    }
}

#[test]
fn add_transaction() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    // keep_entry is true by default.
    assert!(f.should_keep_entry());
}

#[test]
fn add_many_transactions() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    for _ in 0..5 {
        f.add_transaction_to_existing_writers();
    }
    assert_eq!(6, f.writers().get_transactions_count());
}

#[test]
fn add_transactions_exclusive() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::NotJoinRange, false);
    assert!(!f.writers().is_empty());
    // An exclusive writer cannot take more writers.
    assert!(!f.can_add_writers());
}

#[test]
fn stop_caching_multiple_writers() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    // Caching cannot stop while other writers are there.
    assert!(!f.stop_caching());
    assert!(f.can_add_writers());
}

#[test]
fn stop_caching() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.stop_caching());
    assert!(!f.can_add_writers());
}

#[test]
fn make_readers() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    let remaining = f.read().unwrap_or_else(|rv| panic!("read failed: {rv}"));
    assert!(remaining.len() <= SIMPLE_GET_DATA.len());
    assert_eq!(1, f.cache.done_count.get());
    assert!(!f.truncated());
    assert_eq!(2, f.cache.make_readers_size.get());
}

#[test]
fn stop_caching_mid_read_keep_entry() {
    let mut f = Fixture::new();
    f.stop_mid_read();
    // Stop caching and keep the entry after the transaction finishes.
    f.writers().stop_caching(true);
    // Cannot add more writers while in the network read-only state.
    assert!(!f.can_add_writers());
    // Complete the pending read.
    f.queue.run_until_idle();
    // Read the rest: the cache entry is truncated.
    let _remaining = f.read();
    assert_eq!(1, f.cache.done_count.get());
    assert!(f.truncated());
}

#[test]
fn stop_caching_mid_read_drop_entry() {
    let mut f = Fixture::new();
    f.stop_mid_read();
    f.writers().stop_caching(false);
    // Cannot add more writers while in the network read-only state.
    assert!(!f.can_add_writers());
    // Complete the pending read.
    f.queue.run_until_idle();
    // Read the rest: the cache entry is not truncated.
    let _remaining = f.read();
    assert_eq!(1, f.cache.done_count.get());
    assert!(!f.truncated());
}

#[test]
fn remove_idle_transaction() {
    let mut f = Fixture::new();
    f.writers_with_priority(RequestPriority::Highest, ParallelWritingPattern::Join);
    f.update_and_verify_priority(RequestPriority::Highest);
    f.add_transaction_to_existing_writers();
    f.update_and_verify_priority(RequestPriority::Highest);
    assert!(!f.writers().is_empty());
    assert_eq!(2, f.writers().get_transactions_count());
    f.remove_first_transaction();
    assert_eq!(1, f.writers().get_transactions_count());
    f.update_and_verify_priority(DEFAULT_PRIORITY);
}

#[test]
fn read() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    let content = f.read().unwrap_or_else(|rv| panic!("read failed: {rv}"));
    assert_eq!(SIMPLE_GET_DATA, content.as_slice());
}

#[test]
fn read_multiple() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    f.read_all();
    assert_eq!(1, f.cache.done_count.get());
}

#[test]
fn read_multiple_different_buffer_sizes() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.read_verify_two_different_buffer_lengths([20, 10]);
}

#[test]
fn read_multiple_different_buffer_sizes1() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.read_verify_two_different_buffer_lengths([10, 20]);
}

#[test]
fn read_multiple_delete_active_transaction() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    f.read_all_delete_transaction(DeleteTransactionType::Active);
    assert_eq!(1, f.cache.done_count.get());
}

#[test]
fn mid_read_delete_active_transaction() {
    let mut f = Fixture::new();
    f.stop_mid_read();
    // Remove the transaction while the read is pending.
    f.remove_first_transaction();
    assert_eq!(1, f.cache.done_count.get());
    assert!(f.truncated());
    assert!(f.writers().is_empty());
}

#[test]
fn read_multiple_delete_waiting_transaction() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    f.read_all_delete_transaction(DeleteTransactionType::Waiting);
}

#[test]
fn read_multiple_delete_idle_transaction() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    f.read_all_delete_transaction(DeleteTransactionType::Idle);
}

#[test]
fn read_multiple_cache_write_failed() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    let mut contents = vec![Vec::new(); 3];
    let rv = f.read_cache_write_failure(&mut contents);
    assert_eq!(OK, rv);
    // Only the active transaction succeeds.
    assert_eq!(SIMPLE_GET_DATA, contents[0].as_slice());
}

#[test]
fn read_multiple_network_read_failed() {
    let mut f = Fixture::new();
    f.read_error = ERR_INTERNET_DISCONNECTED;
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert!(f.can_add_writers());
    f.add_transaction_to_existing_writers();
    f.add_transaction_to_existing_writers();
    let rv = f.read_network_failure(3, ERR_INTERNET_DISCONNECTED);
    assert_eq!(ERR_INTERNET_DISCONNECTED, rv);
}

#[test]
fn get_load_state() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    assert_eq!(LoadState::Idle, f.writers().get_load_state());
}

#[test]
fn truncate_entry_fail() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    assert!(!f.writers().is_empty());
    f.remove_first_transaction();
    // Nothing was written to the entry, so there is no truncation.
    assert!(!f.should_truncate());
    assert!(!f.should_keep_entry());
}

#[test]
fn stop_caching_with_keep_entry() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::NotJoinRange, false);
    assert!(!f.writers().network_read_only());
    f.writers().stop_caching(true);
    assert!(f.writers().network_read_only());
    assert!(f.should_keep_entry());
}

#[test]
fn stop_caching_with_not_keep_entry() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::NotJoinRange, false);
    assert!(!f.writers().network_read_only());
    f.writers().stop_caching(false);
    assert!(f.writers().network_read_only());
    assert!(!f.should_keep_entry());
}

#[test]
fn content_encoding_should_not_truncate() {
    let mut f = Fixture::new();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, true);
    let result = f.read_few_bytes();
    assert!(result.is_ok());
    // A response with Content-Encoding is not truncated.
    assert!(!f.should_truncate());
    assert!(!f.should_keep_entry());
}

#[test]
fn remove_transaction_with_success_while_compressing_dooms_entry() {
    let mut f = Fixture::new();
    f.use_compression_fixture();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    let rv = f.read_once(0, 64);
    assert_eq!(64, rv);
    assert!(f.writers().compressing_for_cache());
    let transaction: Rc<dyn WriterTransaction> = f.transactions[0].clone();
    f.writers().remove_transaction(&transaction, true);
    assert_eq!(1, f.cache.done_count.get());
    assert!(!f.cache.last_success.get());
    assert!(!f.cache.last_should_keep_entry.get());
}

#[test]
fn stop_caching_during_compressed_metadata_write_dooms_entry() {
    let mut f = Fixture::new();
    f.use_compression_fixture();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    let rv = f.read_once(0, 512);
    assert_eq!(COMPRESSIBLE_BODY.len() as i32, rv);
    assert!(f.writers().compressing_for_cache());

    // Defer the finalize write.
    f.entry.disk.borrow_mut().defer_next_write = true;
    let eof = TestCallback::default();
    let buf = Rc::new(FillOnceIOBuffer::new(512));
    let transaction: Rc<dyn WriterTransaction> = f.transactions[0].clone();
    let rv = f
        .writers()
        .read(buf, 512, eof.callback(), transaction.clone());
    assert_eq!(ERR_IO_PENDING, rv);
    f.queue.run_until_idle();
    assert!(f.entry.disk.borrow().resume.is_some());

    // Resume the finalize write and defer the metadata write (index 0).
    f.entry.disk.borrow_mut().resume_operation();
    f.entry.disk.borrow_mut().defer_next_write = true;
    f.queue.run_until_idle();
    assert!(!eof.have_result());
    assert!(!f.entry.disk.borrow().streams[0].is_empty());

    // StopCaching(true) during the metadata write must still doom the entry.
    assert!(f.writers().stop_caching(true));
    assert!(!f.should_keep_entry());
    assert_eq!(1, f.cache.doom_count.get());

    // Completing the metadata write finishes with success = false.
    f.entry.disk.borrow_mut().resume_operation();
    assert_eq!(0, eof.wait_for_result(&f.queue));
    assert_eq!(1, f.cache.done_count.get());
    assert!(!f.cache.last_success.get());
    assert!(!f.cache.last_should_keep_entry.get());
}

#[test]
fn stop_caching_while_compressing_reentrant_destruction_safe() {
    let mut f = Fixture::new();
    f.use_compression_fixture();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    let rv = f.read_once(0, 512);
    assert_eq!(COMPRESSIBLE_BODY.len() as i32, rv);
    assert!(f.writers().compressing_for_cache());
    // The doom resets the writers, as the cache may destroy them.
    let slot = f.writers.clone();
    *f.cache.on_doom_entry.borrow_mut() = Some(Box::new(move || {
        *slot.borrow_mut() = None;
    }));
    assert!(f.stop_caching());
    assert!(f.writers_is_none());
    assert_eq!(1, f.cache.doom_count.get());
}

#[test]
fn on_cache_write_failure_reentrant_destruction_safe() {
    let mut f = Fixture::new();
    f.use_compression_fixture();
    f.create_writers_add_transaction(ParallelWritingPattern::Join, false);
    // A compression limit fails a cache write, while the doom resets the writers.
    f.cache.compression_max.set(Some(64));
    let slot = f.writers.clone();
    *f.cache.on_doom_entry.borrow_mut() = Some(Box::new(move || {
        *slot.borrow_mut() = None;
    }));
    let (rv, _buf, _callback) = start_read(&f, 0, 512);
    assert_eq!(ERR_IO_PENDING, rv);
    f.queue.run_until_idle();
    assert!(f.writers_is_none());
    assert_eq!(1, f.cache.doom_count.get());
}
