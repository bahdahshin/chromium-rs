// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `HttpBasicStream` with a fake state and a fake parser. The C++
//! tests of the stream run it through the whole HTTP stack, which is not in
//! this crate, so the fakes take the calls that the stream makes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::load_timing_internal_info::LoadTimingInternalInfo;
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s4::http_raw_request_headers::{HttpRawRequestHeaders, RequestHeadersCallback};
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_http_s8::http_response_body_drainer::{
    HttpResponseBodyDrainer, OneShotTimer, ResponseDrainerOwner,
};
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_log_s1::network_traffic_annotation::StringLiteralToHash;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, MutableNetworkTrafficAnnotationTag,
    NetworkTrafficAnnotationTag,
};
use net_socket_s1::stream_socket_handle::StreamSocketHandle;
use net_ssl_s1::ssl_info::SSLInfo;

use super::{HttpBasicState, HttpBasicStream, HttpStreamParser};

type Log = Rc<RefCell<Vec<String>>>;

/// A parser that records its calls. Its handshake and read results are set by
/// the test.
struct FakeParser {
    log: Log,
    /// The result of `confirm_handshake`. For `ERR_IO_PENDING`, the callback
    /// is kept in `pending_handshake` for the test to run.
    handshake_rv: i32,
    pending_handshake: Option<CompletionOnceCallback>,
    body_complete: bool,
    received: u64,
    first_response_start: TimeTicks,
    non_informational_start: TimeTicks,
    first_early_hints: TimeTicks,
}

impl HttpStreamParser for FakeParser {
    fn confirm_handshake(&mut self, callback: CompletionOnceCallback) -> i32 {
        self.log.borrow_mut().push("confirm_handshake".to_string());
        if self.handshake_rv == ERR_IO_PENDING {
            self.pending_handshake = Some(callback);
        }
        self.handshake_rv
    }

    fn send_request(
        &mut self,
        request_line: &[u8],
        headers: &HttpRequestHeaders,
        traffic_annotation: net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag,
        _response: Rc<RefCell<HttpResponseInfo>>,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        self.log.borrow_mut().push(format!(
            "send_request {} headers={} tag={}",
            String::from_utf8_lossy(request_line),
            headers.get_header_vector().len(),
            traffic_annotation.unique_id_hash_code != 0,
        ));
        OK
    }

    fn read_response_headers(&mut self, _callback: CompletionOnceCallback) -> i32 {
        self.log
            .borrow_mut()
            .push("read_response_headers".to_string());
        OK
    }

    fn read_response_body(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.log
            .borrow_mut()
            .push(format!("read_response_body {buf_len}"));
        drop(callback);
        0
    }

    fn is_more_data_buffered(&self) -> bool {
        false
    }

    fn is_response_body_complete(&self) -> bool {
        self.body_complete
    }

    fn received_bytes(&self) -> ByteSize {
        ByteSize {
            size: self.received,
        }
    }

    fn sent_bytes(&self) -> ByteSize {
        ByteSize { size: 0 }
    }

    fn first_response_start_time(&self) -> TimeTicks {
        self.first_response_start
    }

    fn non_informational_response_start_time(&self) -> TimeTicks {
        self.non_informational_start
    }

    fn first_early_hints_time(&self) -> TimeTicks {
        self.first_early_hints
    }
}

/// A state that records its calls. It creates a [`FakeParser`] in `initialize`.
struct FakeState {
    log: Log,
    connection: Option<Box<StreamSocketHandle>>,
    is_for_get: bool,
    parser: Option<FakeParser>,
    method: String,
    reused: bool,
    ssl_end: TimeTicks,
    /// The handshake result of the parser that `initialize` makes.
    handshake_rv: i32,
}

impl FakeState {
    /// Makes the parser that `initialize` makes report a pending handshake.
    fn initialize_fake_pending(&mut self) {
        self.handshake_rv = ERR_IO_PENDING;
    }
}

impl HttpBasicState for FakeState {
    fn new(connection: Option<Box<StreamSocketHandle>>, is_for_get_to_http_proxy: bool) -> Self {
        Self {
            log: Rc::new(RefCell::new(Vec::new())),
            connection,
            is_for_get: is_for_get_to_http_proxy,
            parser: None,
            method: String::new(),
            reused: false,
            ssl_end: TimeTicks::default(),
            handshake_rv: OK,
        }
    }

    fn initialize(
        &mut self,
        request_info: &HttpRequestInfo,
        _priority: RequestPriority,
        _net_log: &NetLogWithSource<'_>,
    ) {
        self.method = request_info.method.clone();
        self.log
            .borrow_mut()
            .push(format!("initialize {}", self.method));
        self.parser = Some(FakeParser {
            log: Rc::clone(&self.log),
            handshake_rv: self.handshake_rv,
            pending_handshake: None,
            body_complete: false,
            received: 0,
            first_response_start: TimeTicks::default(),
            non_informational_start: TimeTicks::default(),
            first_early_hints: TimeTicks::default(),
        });
    }

    fn parser(&self) -> Option<&dyn HttpStreamParser> {
        self.parser.as_ref().map(|p| p as &dyn HttpStreamParser)
    }

    fn parser_mut(&mut self) -> Option<&mut dyn HttpStreamParser> {
        self.parser.as_mut().map(|p| p as &mut dyn HttpStreamParser)
    }

    fn close(&mut self, not_reusable: bool) {
        self.log.borrow_mut().push(format!("close {not_reusable}"));
    }

    fn is_for_get_to_http_proxy(&self) -> bool {
        self.is_for_get
    }

    fn connection(&self) -> Option<&StreamSocketHandle> {
        self.connection.as_deref()
    }

    fn release_connection(&mut self) -> Option<Box<StreamSocketHandle>> {
        self.connection.take()
    }

    fn generate_request_line(&self) -> Vec<u8> {
        format!("{} / HTTP/1.1", self.method).into_bytes()
    }

    fn traffic_annotation(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag::from(test_annotation())
    }

    fn is_connection_reused(&self) -> bool {
        self.reused
    }

    fn set_connection_reused(&mut self) {
        self.reused = true;
    }

    fn can_reuse_connection(&self) -> bool {
        self.connection.is_some()
    }

    fn get_load_timing_info(&self, load_timing_info: &mut LoadTimingInfo) -> bool {
        if self.connection.is_none() {
            return false;
        }
        load_timing_info.connect_timing.ssl_end = self.ssl_end;
        load_timing_info.connect_timing.connect_end = self.ssl_end;
        true
    }

    fn get_ssl_info(&mut self, _ssl_info: &mut SSLInfo) {}

    fn get_remote_endpoint(&mut self, _endpoint: &mut IPEndPoint) -> i32 {
        ERR_IO_PENDING
    }

    fn get_dns_aliases(&self) -> &std::collections::BTreeSet<String> {
        static EMPTY: std::sync::OnceLock<std::collections::BTreeSet<String>> =
            std::sync::OnceLock::new();
        EMPTY.get_or_init(std::collections::BTreeSet::new)
    }
}

fn test_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("http_basic_stream_test"), "")
}

fn request_info(method: &str) -> HttpRequestInfo {
    HttpRequestInfo {
        method: method.to_string(),
        traffic_annotation: MutableNetworkTrafficAnnotationTag::from(test_annotation()),
        ..HttpRequestInfo::default()
    }
}

fn new_stream(clock: &TestClock) -> HttpBasicStream<FakeState> {
    let clock: Rc<dyn Clock> = Rc::new(clock.clone());
    HttpBasicStream::new(Some(Box::new(StreamSocketHandle::new())), false, clock)
}

fn net_log() -> NetLogWithSource<'static> {
    NetLogWithSource::make(None, NetLogSourceType::None)
}

fn log_of(stream: &HttpBasicStream<FakeState>) -> Vec<String> {
    stream.state.log.borrow().clone()
}

fn noop() -> CompletionOnceCallback {
    Box::new(|_| {})
}

#[test]
fn early_send_initializes_without_confirming_the_handshake() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));
    let rv = stream.initialize_stream(true, RequestPriority::Medium, &net_log(), noop());
    assert_eq!(rv, OK);
    assert_eq!(log_of(&stream), ["initialize GET"]);
}

#[test]
fn synchronous_handshake_returns_ok_and_does_not_run_the_callback() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));

    let result = Rc::new(Cell::new(i32::MIN));
    let result_for_callback = Rc::clone(&result);
    let callback: CompletionOnceCallback = Box::new(move |rv| result_for_callback.set(rv));
    let rv = stream.initialize_stream(false, RequestPriority::Medium, &net_log(), callback);
    assert_eq!(rv, OK);
    assert_eq!(log_of(&stream), ["initialize GET", "confirm_handshake"]);
    // The time is recorded only when the handshake completes later.
    assert!(stream.confirm_handshake_end.get().is_null());
    assert_eq!(result.get(), i32::MIN);
}

#[test]
fn pending_handshake_runs_the_callback_and_records_the_time() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));

    let result = Rc::new(Cell::new(i32::MIN));
    let result_for_callback = Rc::clone(&result);
    // Make the parser report a pending handshake.
    stream.state.initialize_fake_pending();
    let callback: CompletionOnceCallback = Box::new(move |rv| result_for_callback.set(rv));
    let rv = stream.initialize_stream(false, RequestPriority::Medium, &net_log(), callback);
    assert_eq!(rv, ERR_IO_PENDING);
    assert_eq!(log_of(&stream), ["initialize GET", "confirm_handshake"]);

    clock.advance(TimeDelta::from_secs(3));
    let callback = stream
        .state
        .parser
        .as_mut()
        .and_then(|p| p.pending_handshake.take())
        .expect("the handshake callback was kept");
    callback(OK);
    assert_eq!(result.get(), OK);
    assert_eq!(stream.confirm_handshake_end.get(), clock.now_ticks());
}

#[test]
fn failed_handshake_does_not_record_the_time() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));
    stream.state.initialize_fake_pending();
    let rv = stream.initialize_stream(false, RequestPriority::Medium, &net_log(), noop());
    assert_eq!(rv, ERR_IO_PENDING);
    clock.advance(TimeDelta::from_secs(1));
    let callback = stream
        .state
        .parser
        .as_mut()
        .and_then(|p| p.pending_handshake.take())
        .expect("the handshake callback was kept");
    callback(-100);
    assert!(stream.confirm_handshake_end.get().is_null());
}

#[test]
fn load_timing_moves_ssl_end_to_the_confirmed_handshake() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));
    stream.state.initialize_fake_pending();
    stream.state.ssl_end = TimeTicks::from_origin(TimeDelta::from_secs(1));
    let rv = stream.initialize_stream(false, RequestPriority::Medium, &net_log(), noop());
    assert_eq!(rv, ERR_IO_PENDING);
    clock.advance(TimeDelta::from_secs(2));
    let callback = stream
        .state
        .parser
        .as_mut()
        .and_then(|p| p.pending_handshake.take())
        .expect("the handshake callback was kept");
    callback(OK);

    if let Some(parser) = stream.state.parser.as_mut() {
        parser.first_response_start = TimeTicks::from_origin(TimeDelta::from_secs(7));
        parser.non_informational_start = TimeTicks::from_origin(TimeDelta::from_secs(8));
        parser.first_early_hints = TimeTicks::from_origin(TimeDelta::from_secs(9));
    }
    let mut info = LoadTimingInfo::default();
    assert!(stream.get_load_timing_info(&mut info));
    let confirmed = clock.now_ticks();
    assert_eq!(info.connect_timing.ssl_end, confirmed);
    assert_eq!(info.connect_timing.connect_end, confirmed);
    assert_eq!(
        info.receive_headers_start,
        TimeTicks::from_origin(TimeDelta::from_secs(7))
    );
    assert_eq!(
        info.receive_non_informational_headers_start,
        TimeTicks::from_origin(TimeDelta::from_secs(8))
    );
    assert_eq!(
        info.first_early_hints_time,
        TimeTicks::from_origin(TimeDelta::from_secs(9))
    );
}

#[test]
fn load_timing_fails_without_a_parser() {
    let clock = TestClock::default();
    let stream = new_stream(&clock);
    let mut info = LoadTimingInfo::default();
    assert!(!stream.get_load_timing_info(&mut info));
}

#[test]
fn send_request_reports_raw_headers_and_sends_the_request_line() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("POST"));
    stream.initialize_stream(true, RequestPriority::Medium, &net_log(), noop());

    let seen: Arc<Mutex<Vec<HttpRawRequestHeaders>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_for_callback = Arc::clone(&seen);
    let callback: RequestHeadersCallback = Arc::new(move |raw| {
        seen_for_callback
            .lock()
            .expect("the test lock is not poisoned")
            .push(raw);
    });
    stream.set_request_headers_callback(callback);

    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Accept", b"*/*");
    headers.set_header(b"Host", b"example.test");
    let response = Rc::new(RefCell::new(HttpResponseInfo::default()));
    let rv = stream.send_request(&headers, response, noop());
    assert_eq!(rv, OK);

    let seen = seen.lock().expect("the test lock is not poisoned");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].request_line(), b"POST / HTTP/1.1");
    let pairs = seen[0].headers();
    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[0].0, b"Accept");
    assert_eq!(pairs[0].1, b"*/*");
    assert_eq!(pairs[1].0, b"Host");
    assert_eq!(pairs[1].1, b"example.test");
    assert_eq!(
        log_of(&stream).last().map(String::as_str),
        Some("send_request POST / HTTP/1.1 headers=2 tag=true")
    );
}

#[test]
fn byte_counts_are_zero_before_initialize_and_follow_the_parser_after() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    assert_eq!(stream.get_total_received_bytes().size, 0);
    assert_eq!(stream.get_total_sent_bytes().size, 0);

    stream.register_request(&request_info("GET"));
    stream.initialize_stream(true, RequestPriority::Medium, &net_log(), noop());
    if let Some(parser) = stream.state.parser.as_mut() {
        parser.received = 1234;
    }
    assert_eq!(stream.get_total_received_bytes().size, 1234);
    assert_eq!(stream.get_total_sent_bytes().size, 0);
}

#[test]
fn renew_stream_for_auth_moves_the_connection_to_a_new_stream() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));
    stream.initialize_stream(true, RequestPriority::Medium, &net_log(), noop());
    if let Some(parser) = stream.state.parser.as_mut() {
        parser.body_complete = true;
    }

    let renewed = stream.renew_stream_for_auth();
    assert!(renewed.state.connection.is_some());
    assert!(stream.state.connection.is_none());
    assert!(renewed.state.parser.is_none());
    assert!(!renewed.state.is_for_get);
}

#[test]
fn net_error_details_report_http_1_1() {
    let clock = TestClock::default();
    let stream = new_stream(&clock);
    let mut details = NetErrorDetails::default();
    stream.populate_net_error_details(&mut details);
    assert_eq!(details.connection_info, HttpConnectionInfo::Http11);
}

#[test]
fn internal_load_timing_copies_the_resolution_details() {
    let clock = TestClock::default();
    let stream = new_stream(&clock);
    let mut info = LoadTimingInternalInfo::default();
    stream.populate_load_timing_internal_info(&mut info);
    assert_eq!(info.resolution_details, None);
}

#[test]
fn accept_ch_via_alps_is_empty() {
    let clock = TestClock::default();
    let stream = new_stream(&clock);
    assert_eq!(stream.get_accept_ch_via_alps(), "");
}

/// A response body drainer's owner. It keeps the drainers it starts, as the
/// session's set does, and records the ids that the drainers remove.
struct FakeOwner {
    kept: RefCell<Vec<HttpResponseBodyDrainer>>,
    removed: RefCell<Vec<u64>>,
}

impl ResponseDrainerOwner for FakeOwner {
    fn remove_response_drainer(&self, drainer_id: u64) {
        self.removed.borrow_mut().push(drainer_id);
        self.kept
            .borrow_mut()
            .retain(|drainer| drainer.id() != drainer_id);
    }
}

/// A timer that never fires in these tests.
struct FakeTimer;

impl OneShotTimer for FakeTimer {
    fn start(&mut self, _delay: TimeDelta, _task: Box<dyn FnOnce()>) {}

    fn stop(&mut self) {}
}

#[test]
fn drain_reads_the_body_and_removes_the_drainer() {
    let clock = TestClock::default();
    let mut stream = new_stream(&clock);
    stream.register_request(&request_info("GET"));
    stream.initialize_stream(true, RequestPriority::Medium, &net_log(), noop());
    if let Some(parser) = stream.state.parser.as_mut() {
        // The body is complete, so the drainer reads nothing more.
        parser.body_complete = true;
    }
    let log = Rc::clone(&stream.state.log);
    let owner = Rc::new(FakeOwner {
        kept: RefCell::new(Vec::new()),
        removed: RefCell::new(Vec::new()),
    });
    let drainer = Box::new(stream).drain(Box::new(FakeTimer));
    let id = drainer.id();
    // The owner keeps the drainer before it starts, as `StartResponseDrainer` does.
    owner.kept.borrow_mut().push(drainer.clone());
    let owner_dyn: Rc<dyn ResponseDrainerOwner> = Rc::clone(&owner) as _;
    drainer.start(owner_dyn);
    assert_eq!(*owner.removed.borrow(), [id]);
    assert!(owner.kept.borrow().is_empty());
    assert!(log
        .borrow()
        .iter()
        .any(|entry| entry == "close false" || entry == "close true"));
}
