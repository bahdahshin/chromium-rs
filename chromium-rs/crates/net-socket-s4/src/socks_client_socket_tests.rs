// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `socks_client_socket.rs`, the port of
//! `net/socket/socks_client_socket_unittest.cc`.
//!
//! The C++ tests use `MockTCPClientSocket`, `StaticSocketDataProvider` and
//! `MockHostResolver` from `net/socket/socket_test_util`. Those are written
//! here as small fakes: a transport that runs a scripted list of reads and
//! writes, and a resolver with rules. Callbacks are posted to a queue that
//! `wait_for_result` runs, as `TestCompletionCallback::WaitForResult` runs the
//! message loop.
//!
//! `RecordingNetLogObserver` is a recording observer on a `NetLog` of the
//! test's own, so that tests running on several threads do not see each
//! other's events.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_DNS_TIMED_OUT, ERR_IO_PENDING, ERR_NAME_NOT_RESOLVED,
    ERR_READ_IF_READY_NOT_IMPLEMENTED, ERR_SOCKS_CONNECTION_FAILED, ERR_UNEXPECTED, OK,
};
use net_base_s2::request_priority::DEFAULT_PRIORITY;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::address_list::AddressList;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, StringIOBuffer};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::{
    create_failing_service_endpoint_request, EntryStaleness, Host, HostResolver,
    ResolveHostParameters, ResolveHostRequest, ServiceEndpointRequest,
};
use net_dns_s1::host_resolver_results::HostResolverEndpointResult;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::{NetLog, SharedObserver, ThreadSafeObserver};
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_entry::NetLogEntry;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::resolution_details::ResolutionDetails;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::socks_client_socket::SOCKSClientSocket;

/// The traffic annotation of the tests, `TRAFFIC_ANNOTATION_FOR_TESTS`.
fn traffic_annotation_for_tests() -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

/// `kSOCKS4OkRequestLocalHostPort80`: the SOCKS4 request for 127.0.0.1:80,
/// with an empty user ID.
const SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80: [u8; 9] = [0x04, 0x01, 0x00, 0x50, 127, 0, 0, 1, 0];

/// `kSOCKS4OkReply`: a successful SOCKS4 reply.
const SOCKS4_OK_REPLY: [u8; 8] = [0x00, 0x5A, 0x00, 0x00, 0, 0, 0, 0];

/// A task that a fake posts. The tests run them in order.
type Task = Box<dyn FnOnce()>;

/// The queue of posted callbacks, which plays the message loop.
#[derive(Clone, Default)]
struct Tasks(Rc<RefCell<VecDeque<Task>>>);

impl Tasks {
    fn post(&self, task: Task) {
        self.0.borrow_mut().push_back(task);
    }

    /// Runs posted tasks until `done` is true, or the queue is empty.
    fn run_until(&self, done: impl Fn() -> bool) {
        while !done() {
            let task = self.0.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

/// `TestCompletionCallback`: records the result of a callback.
#[derive(Clone, Default)]
struct TestCompletion {
    result: Rc<Cell<Option<i32>>>,
}

impl TestCompletion {
    fn callback(&self) -> CompletionOnceCallback {
        let result = Rc::clone(&self.result);
        Box::new(move |rv| result.set(Some(rv)))
    }

    /// Runs the posted tasks until the callback has run, and returns its
    /// result.
    fn wait_for_result(&self, tasks: &Tasks) -> i32 {
        let result = Rc::clone(&self.result);
        tasks.run_until(|| result.get().is_some());
        self.result.take().unwrap_or(ERR_UNEXPECTED)
    }

    /// The result of `rv`, waiting for the callback if `rv` is pending.
    fn get_result(&self, tasks: &Tasks, rv: i32) -> i32 {
        if rv != ERR_IO_PENDING {
            return rv;
        }
        self.wait_for_result(tasks)
    }
}

/// `MockRead`: one scripted read, with the data it returns. An empty `data`
/// with `eof` set is a read of zero bytes, the end of the stream.
#[derive(Clone)]
struct MockRead {
    is_async: bool,
    data: Vec<u8>,
    eof: bool,
}

impl MockRead {
    fn sync(data: &[u8]) -> Self {
        Self {
            is_async: false,
            data: data.to_vec(),
            eof: false,
        }
    }

    fn asynchronous(data: &[u8]) -> Self {
        Self {
            is_async: true,
            data: data.to_vec(),
            eof: false,
        }
    }

    fn eof(is_async: bool) -> Self {
        Self {
            is_async,
            data: Vec::new(),
            eof: true,
        }
    }
}

/// `MockWrite`: one scripted write. The bytes that the socket writes must
/// match `data`, and the write returns the length of `data`. An empty `data`
/// is a write that returns zero bytes.
#[derive(Clone)]
struct MockWrite {
    is_async: bool,
    data: Vec<u8>,
}

impl MockWrite {
    fn sync(data: &[u8]) -> Self {
        Self {
            is_async: false,
            data: data.to_vec(),
        }
    }

    fn asynchronous(data: &[u8]) -> Self {
        Self {
            is_async: true,
            data: data.to_vec(),
        }
    }
}

/// The transport of the tests: `MockTCPClientSocket` with its
/// `StaticSocketDataProvider`. Its connection state is shared with the test,
/// which checks it as `tcp_sock_->IsConnected()`.
struct MockTcpSocket {
    base: SocketBase,
    tasks: Tasks,
    connected: Rc<Cell<bool>>,
    enable_read_if_ready: bool,
    reads: VecDeque<MockRead>,
    writes: VecDeque<MockWrite>,
    /// Data of a read that did not fit the buffer of the read.
    leftover: Vec<u8>,
    /// Set while a `read_if_ready` waits for data.
    ready_pending: Rc<Cell<bool>>,
    /// Set once the data is ready. The next `read_if_ready` reads it.
    ready: Rc<Cell<bool>>,
    tag: Rc<Cell<SocketTag>>,
    peer: Option<IPEndPoint>,
    net_log: NetLogWithSource<'static>,
}

/// The state of a `MockTcpSocket` that the test keeps.
#[derive(Clone)]
struct MockTcpHandles {
    connected: Rc<Cell<bool>>,
    tag: Rc<Cell<SocketTag>>,
}

impl MockTcpSocket {
    fn new(
        tasks: Tasks,
        reads: Vec<MockRead>,
        writes: Vec<MockWrite>,
        net_log: NetLogWithSource<'static>,
    ) -> (Self, MockTcpHandles) {
        let connected = Rc::new(Cell::new(false));
        let tag = Rc::new(Cell::new(SocketTag));
        let socket = Self {
            base: SocketBase::new(),
            tasks,
            connected: Rc::clone(&connected),
            enable_read_if_ready: false,
            reads: reads.into(),
            writes: writes.into(),
            leftover: Vec::new(),
            ready_pending: Rc::new(Cell::new(false)),
            ready: Rc::new(Cell::new(false)),
            tag: Rc::clone(&tag),
            peer: None,
            net_log,
        };
        (socket, MockTcpHandles { connected, tag })
    }

    /// Returns the data of the next read, copied into `buf`, and the number of
    /// bytes.
    fn take_read(&mut self, buf: &Rc<dyn IOBuffer>, buf_len: i32) -> Result<(bool, i32), i32> {
        let capacity = usize::try_from(buf_len).map_err(|_| ERR_UNEXPECTED)?;
        if self.leftover.is_empty() {
            let Some(read) = self.reads.pop_front() else {
                return Err(ERR_UNEXPECTED);
            };
            if read.eof {
                return Ok((read.is_async, 0));
            }
            self.leftover = read.data;
            if self.leftover.is_empty() {
                return Ok((read.is_async, 0));
            }
            let read_is_async = read.is_async;
            let count = self.copy_leftover(buf, capacity)?;
            return Ok((read_is_async, count));
        }
        let count = self.copy_leftover(buf, capacity)?;
        Ok((false, count))
    }

    fn copy_leftover(&mut self, buf: &Rc<dyn IOBuffer>, capacity: usize) -> Result<i32, i32> {
        let count = self.leftover.len().min(capacity);
        let data: Vec<u8> = self.leftover.drain(..count).collect();
        if !buf.fill(&data) {
            return Err(ERR_UNEXPECTED);
        }
        i32::try_from(count).map_err(|_| ERR_UNEXPECTED)
    }

    /// Runs `callback` with `result` now, or later as a posted task.
    fn finish(&self, is_async: bool, callback: CompletionOnceCallback, result: i32) -> i32 {
        if is_async {
            self.tasks.post(Box::new(move || callback(result)));
            ERR_IO_PENDING
        } else {
            result
        }
    }
}

impl Socket for MockTcpSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        match self.take_read(&buf, buf_len) {
            Ok((is_async, count)) => self.finish(is_async, callback, count),
            Err(error) => error,
        }
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        if !self.enable_read_if_ready {
            return ERR_READ_IF_READY_NOT_IMPLEMENTED;
        }
        // The data is ready, so the read completes now.
        if self.ready.get() {
            self.ready.set(false);
            return match self.take_read(&buf, buf_len) {
                Ok((_, count)) => count,
                Err(error) => error,
            };
        }
        // An asynchronous read waits until its data is ready.
        let next_is_async = self
            .reads
            .front()
            .is_some_and(|read| read.is_async && !read.eof);
        if self.leftover.is_empty() && next_is_async {
            self.ready_pending.set(true);
            let pending = Rc::clone(&self.ready_pending);
            let ready = Rc::clone(&self.ready);
            self.tasks.post(Box::new(move || {
                // A cancelled wait does not complete.
                if pending.get() {
                    pending.set(false);
                    ready.set(true);
                    callback(OK);
                }
            }));
            return ERR_IO_PENDING;
        }
        match self.take_read(&buf, buf_len) {
            Ok((is_async, count)) => self.finish(is_async, callback, count),
            Err(error) => error,
        }
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        self.ready_pending.set(false);
        OK
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let Ok(len) = usize::try_from(buf_len) else {
            return ERR_UNEXPECTED;
        };
        let Some(write) = self.writes.pop_front() else {
            return ERR_UNEXPECTED;
        };
        let Some(written) = buf.span().get(..len) else {
            return ERR_UNEXPECTED;
        };
        // The bytes must be the ones that were scripted.
        let Some(expected) = written.get(..write.data.len()) else {
            return ERR_UNEXPECTED;
        };
        if expected != write.data.as_slice() {
            return ERR_UNEXPECTED;
        }
        let Ok(count) = i32::try_from(write.data.len()) else {
            return ERR_UNEXPECTED;
        };
        self.finish(write.is_async, callback, count)
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }
}

impl StreamSocket for MockTcpSocket {
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    /// Completes the connection on the next task, as the mock does.
    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        let connected = Rc::clone(&self.connected);
        self.tasks.post(Box::new(move || {
            connected.set(true);
            callback(OK);
        }));
        ERR_IO_PENDING
    }

    fn disconnect(&mut self) {
        self.connected.set(false);
    }

    fn is_connected(&self) -> bool {
        self.connected.get()
    }

    fn is_connected_and_idle(&self) -> bool {
        self.connected.get()
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.peer.clone().ok_or(ERR_UNEXPECTED)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.peer.clone().ok_or(ERR_UNEXPECTED)
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        false
    }

    fn get_negotiated_protocol(&self) -> NextProto {
        NextProto::ProtoUnknown
    }

    fn get_ssl_info(&self) -> Option<SSLInfo> {
        None
    }

    fn get_total_received_bytes(&self) -> i64 {
        0
    }

    fn apply_socket_tag(&mut self, tag: &SocketTag) {
        self.tag.set(*tag);
    }
}

/// `MockHostResolver`: every host resolves to 127.0.0.1, except the hosts with
/// a simulated timeout, and IPv6 literals, which have no IPv4 address. The
/// results are delivered as posted tasks.
struct MockHostResolver {
    tasks: Tasks,
    timeouts: RefCell<BTreeSet<String>>,
    last_secure_dns_policy: Cell<SecureDnsPolicy>,
}

impl MockHostResolver {
    fn new(tasks: Tasks) -> Self {
        Self {
            tasks,
            timeouts: RefCell::new(BTreeSet::new()),
            last_secure_dns_policy: Cell::new(SecureDnsPolicy::Allow),
        }
    }

    /// `rules()->AddSimulatedTimeoutFailure(host)`.
    fn add_simulated_timeout_failure(&self, host: &str) {
        self.timeouts.borrow_mut().insert(host.to_string());
    }

    fn last_secure_dns_policy(&self) -> SecureDnsPolicy {
        self.last_secure_dns_policy.get()
    }

    /// The result of a request for `host`: an address, or an error with its
    /// resolve error info.
    fn resolve(&self, host: &str) -> (i32, AddressList, ResolveErrorInfo) {
        if self.timeouts.borrow().contains(host) {
            return (
                ERR_NAME_NOT_RESOLVED,
                AddressList::new(),
                ResolveErrorInfo::new(ERR_DNS_TIMED_OUT, false),
            );
        }
        // An IPv6 literal has no IPv4 address to give.
        if host.contains(':') {
            return (
                ERR_NAME_NOT_RESOLVED,
                AddressList::new(),
                ResolveErrorInfo::new(ERR_NAME_NOT_RESOLVED, false),
            );
        }
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 1), 0, None);
        (
            OK,
            AddressList::from_endpoint(endpoint),
            ResolveErrorInfo::new(OK, false),
        )
    }

    fn request(&self, host: &str) -> Box<dyn ResolveHostRequest> {
        let (result, addresses, error_info) = self.resolve(host);
        Box::new(FakeRequest {
            tasks: self.tasks.clone(),
            result,
            addresses,
            error_info,
            empty: BTreeSet::new(),
            cancellations: None,
            started: false,
        })
    }
}

impl HostResolver for MockHostResolver {
    fn on_shutdown(&mut self) {}

    fn create_request(
        &self,
        host: SchemeHostPort,
        _network_anonymization_key: NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: NetLogWithSource<'_>,
        _optional_parameters: Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        self.request(&String::from_utf8_lossy(host.host()))
    }

    fn create_request_for_host_port(
        &self,
        host: &HostPortPair,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: &NetLogWithSource<'_>,
        optional_parameters: &Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        let policy = optional_parameters
            .map(|parameters| parameters.secure_dns_policy)
            .unwrap_or(SecureDnsPolicy::Allow);
        self.last_secure_dns_policy.set(policy);
        self.request(host.host())
    }

    fn create_service_endpoint_request(
        &self,
        _host: Host,
        _network_anonymization_key: NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: NetLogWithSource<'_>,
        _parameters: ResolveHostParameters,
    ) -> Box<dyn ServiceEndpointRequest> {
        create_failing_service_endpoint_request(ERR_UNEXPECTED)
    }

    fn is_happy_eyeballs_v3_enabled(&self) -> bool {
        false
    }
}

/// A request of `MockHostResolver`. Its result is delivered by a posted task.
/// A request of `HangingHostResolver` never completes, and counts as cancelled
/// when it is dropped while pending.
struct FakeRequest {
    tasks: Tasks,
    result: i32,
    addresses: AddressList,
    error_info: ResolveErrorInfo,
    empty: BTreeSet<String>,
    cancellations: Option<Rc<Cell<u32>>>,
    started: bool,
}

impl Drop for FakeRequest {
    fn drop(&mut self) {
        if let (Some(cancellations), true) = (&self.cancellations, self.started) {
            cancellations.set(cancellations.get() + 1);
        }
    }
}

impl ResolveHostRequest for FakeRequest {
    fn start(&mut self, callback: CompletionOnceCallback) -> i32 {
        self.started = true;
        if self.cancellations.is_some() {
            // The hanging resolver never calls back.
            return ERR_IO_PENDING;
        }
        let result = self.result;
        self.tasks.post(Box::new(move || callback(result)));
        ERR_IO_PENDING
    }

    fn get_address_results(&self) -> &AddressList {
        &self.addresses
    }

    fn get_endpoint_results(&self) -> &[HostResolverEndpointResult] {
        &[]
    }

    fn get_text_results(&self) -> &[String] {
        &[]
    }

    fn get_hostname_results(&self) -> &[HostPortPair] {
        &[]
    }

    fn get_dns_alias_results(&self) -> &BTreeSet<String> {
        &self.empty
    }

    fn get_resolve_error_info(&self) -> ResolveErrorInfo {
        self.error_info
    }

    fn get_stale_info(&self) -> &Option<EntryStaleness> {
        &None
    }

    fn get_resolution_details(&self) -> Option<ResolutionDetails> {
        None
    }
}

/// `HangingHostResolver`: a resolver whose requests never complete, and which
/// counts the requests that are cancelled.
struct HangingHostResolver {
    cancellations: Rc<Cell<u32>>,
}

impl HangingHostResolver {
    fn new() -> Self {
        Self {
            cancellations: Rc::new(Cell::new(0)),
        }
    }

    fn num_cancellations(&self) -> u32 {
        self.cancellations.get()
    }
}

impl HostResolver for HangingHostResolver {
    fn on_shutdown(&mut self) {}

    fn create_request(
        &self,
        _host: SchemeHostPort,
        _network_anonymization_key: NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: NetLogWithSource<'_>,
        _optional_parameters: Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        self.hanging_request()
    }

    fn create_request_for_host_port(
        &self,
        _host: &HostPortPair,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: &NetLogWithSource<'_>,
        _optional_parameters: &Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        self.hanging_request()
    }

    fn create_service_endpoint_request(
        &self,
        _host: Host,
        _network_anonymization_key: NetworkAnonymizationKey,
        _target_network: NetworkHandle,
        _net_log: NetLogWithSource<'_>,
        _parameters: ResolveHostParameters,
    ) -> Box<dyn ServiceEndpointRequest> {
        create_failing_service_endpoint_request(ERR_UNEXPECTED)
    }

    fn is_happy_eyeballs_v3_enabled(&self) -> bool {
        false
    }
}

impl HangingHostResolver {
    fn hanging_request(&self) -> Box<dyn ResolveHostRequest> {
        Box::new(FakeRequest {
            tasks: Tasks::default(),
            result: ERR_UNEXPECTED,
            addresses: AddressList::new(),
            error_info: ResolveErrorInfo::new(OK, false),
            empty: BTreeSet::new(),
            cancellations: Some(Rc::clone(&self.cancellations)),
            started: false,
        })
    }
}

/// `RecordingNetLogObserver`: keeps the entries of a `NetLog`.
#[derive(Default)]
struct RecordingObserver {
    entries: Vec<NetLogEntry>,
}

impl ThreadSafeObserver for RecordingObserver {
    fn on_add_entry(&mut self, entry: &NetLogEntry) {
        self.entries.push(entry.clone());
    }
}

/// Whether the entry at `offset` (negative counts from the end) has this type
/// and phase. `LogContainsEvent` of `test_net_log_util`.
fn log_contains_event(
    entries: &[NetLogEntry],
    offset: i32,
    expected: NetLogEventType,
    phase: NetLogEventPhase,
) -> bool {
    let index = if offset >= 0 {
        usize::try_from(offset).ok()
    } else {
        entries
            .len()
            .checked_sub(usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX))
    };
    index
        .and_then(|index| entries.get(index))
        .is_some_and(|entry| entry.r#type == expected && entry.phase == phase)
}

fn log_contains_begin_event(
    entries: &[NetLogEntry],
    offset: i32,
    expected: NetLogEventType,
) -> bool {
    log_contains_event(entries, offset, expected, NetLogEventPhase::Begin)
}

fn log_contains_end_event(entries: &[NetLogEntry], offset: i32, expected: NetLogEventType) -> bool {
    log_contains_event(entries, offset, expected, NetLogEventPhase::End)
}

/// The test fixture, `SOCKSClientSocketTest`.
struct Fixture {
    tasks: Tasks,
    callback: TestCompletion,
}

impl Fixture {
    fn new() -> Self {
        Self {
            tasks: Tasks::default(),
            callback: TestCompletion::default(),
        }
    }
}

/// A fresh NetLog for one test, with its observer. The NetLog is leaked so that
/// the sockets can refer to it for the whole test.
fn new_net_log() -> (&'static NetLog, Arc<Mutex<RecordingObserver>>) {
    let log: &'static NetLog = Box::leak(Box::new(NetLog::new()));
    let observer: Arc<Mutex<RecordingObserver>> = Arc::default();
    let shared: SharedObserver = observer.clone();
    log.add_observer(shared, NetLogCaptureMode::Default);
    (log, observer)
}

fn entries_of(observer: &Arc<Mutex<RecordingObserver>>) -> Vec<NetLogEntry> {
    observer
        .lock()
        .map(|observer| observer.entries.clone())
        .unwrap_or_default()
}

/// `SOCKSClientSocketTest::BuildMockSocket`: a SOCKS socket on top of a
/// connected mock transport.
fn build_mock_socket<'a>(
    fixture: &Fixture,
    reads: Vec<MockRead>,
    writes: Vec<MockWrite>,
    host_resolver: &'a dyn HostResolver,
    hostname: &str,
    port: u16,
    net_log: Option<&'static NetLog>,
) -> (SOCKSClientSocket<'a>, MockTcpHandles) {
    let log = match net_log {
        Some(log) => NetLogWithSource::make(Some(log), NetLogSourceType::Socket),
        None => NetLogWithSource::default(),
    };
    let (mut socket, handles) = MockTcpSocket::new(fixture.tasks.clone(), reads, writes, log);
    socket.enable_read_if_ready = true;

    let completion = TestCompletion::default();
    let rv = socket.connect(completion.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    assert_eq!(completion.wait_for_result(&fixture.tasks), OK);
    assert!(socket.is_connected());

    // The SOCKS socket takes ownership of the transport, and the handles keep
    // its connection state.
    let sock = SOCKSClientSocket::new(
        Box::new(socket),
        log,
        &HostPortPair::new(hostname, port),
        &NetworkAnonymizationKey::new(),
        DEFAULT_PRIORITY,
        host_resolver,
        SecureDnsPolicy::Allow,
        &traffic_annotation_for_tests(),
    );
    (sock, handles)
}

/// A socket that has no data to read or write, for the tests that stop before
/// the handshake.
fn no_reads() -> Vec<MockRead> {
    Vec::new()
}

fn no_writes() -> Vec<MockWrite> {
    Vec::new()
}

// Tests a complete handshake and the disconnection.
#[test]
fn complete_handshake() {
    // Run the test twice. Once with ReadIfReady() and once with Read().
    for use_read_if_ready in [true, false] {
        let fixture = Fixture::new();
        let host_resolver = MockHostResolver::new(fixture.tasks.clone());
        let payload_write = b"random data";
        let payload_read = b"moar random data";

        let writes = vec![
            MockWrite::asynchronous(&SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80),
            MockWrite::asynchronous(payload_write),
        ];
        let reads = vec![
            MockRead::asynchronous(&SOCKS4_OK_REPLY),
            MockRead::asynchronous(payload_read),
        ];
        let (log, observer) = new_net_log();

        let (mut user_sock, tcp) = build_mock_socket(
            &fixture,
            reads,
            writes,
            &host_resolver,
            "localhost",
            80,
            Some(log),
        );

        // At this state the TCP connection is completed but not the SOCKS
        // handshake.
        assert!(tcp.connected.get());
        assert!(!user_sock.is_connected());

        let rv = user_sock.connect(fixture.callback.callback());
        assert_eq!(rv, ERR_IO_PENDING);

        let entries = entries_of(&observer);
        assert!(log_contains_begin_event(
            &entries,
            0,
            NetLogEventType::SocksConnect
        ));
        assert!(!user_sock.is_connected());

        let rv = fixture.callback.wait_for_result(&fixture.tasks);
        assert_eq!(rv, OK);
        assert!(user_sock.is_connected());
        let entries = entries_of(&observer);
        assert!(log_contains_end_event(
            &entries,
            -1,
            NetLogEventType::SocksConnect
        ));

        let write_buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(payload_write.to_vec()));
        let len = i32::try_from(payload_write.len()).unwrap_or(0);
        let rv = user_sock.write(
            write_buffer,
            len,
            fixture.callback.callback(),
            &traffic_annotation_for_tests(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        let rv = fixture.callback.wait_for_result(&fixture.tasks);
        assert_eq!(rv, len);

        let read_buffer = Rc::new(FillOnceIOBuffer::new(payload_read.len()));
        let read_len = i32::try_from(payload_read.len()).unwrap_or(0);
        let rv = if use_read_if_ready {
            let rv =
                user_sock.read_if_ready(read_buffer.clone(), read_len, fixture.callback.callback());
            assert_eq!(rv, ERR_IO_PENDING);
            let rv = fixture.callback.wait_for_result(&fixture.tasks);
            assert_eq!(rv, OK);
            user_sock.read_if_ready(read_buffer.clone(), read_len, fixture.callback.callback())
        } else {
            let rv = user_sock.read(read_buffer.clone(), read_len, fixture.callback.callback());
            assert_eq!(rv, ERR_IO_PENDING);
            fixture.callback.wait_for_result(&fixture.tasks)
        };
        assert_eq!(read_len, rv);
        assert_eq!(payload_read.as_slice(), read_buffer.span());

        user_sock.disconnect();
        assert!(!tcp.connected.get());
        assert!(!user_sock.is_connected());
    }
}

#[test]
fn cancel_pending_read_if_ready() {
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    let payload_read = b"random data";

    let writes = vec![MockWrite::asynchronous(
        &SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80,
    )];
    let reads = vec![
        MockRead::asynchronous(&SOCKS4_OK_REPLY),
        MockRead::asynchronous(payload_read),
    ];
    let (mut user_sock, tcp) = build_mock_socket(
        &fixture,
        reads,
        writes,
        &host_resolver,
        "localhost",
        80,
        None,
    );

    // At this state the TCP connection is completed but not the SOCKS
    // handshake.
    assert!(tcp.connected.get());
    assert!(!user_sock.is_connected());

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let rv = fixture.callback.wait_for_result(&fixture.tasks);
    assert_eq!(rv, OK);
    assert!(user_sock.is_connected());

    let buffer = Rc::new(FillOnceIOBuffer::new(payload_read.len()));
    let len = i32::try_from(payload_read.len()).unwrap_or(0);
    let rv = user_sock.read_if_ready(buffer, len, fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let rv = user_sock.cancel_read_if_ready();
    assert_eq!(rv, OK);

    user_sock.disconnect();
    assert!(!tcp.connected.get());
    assert!(!user_sock.is_connected());
}

// List of responses from the socks server and the errors they should
// throw up are tested here.
#[test]
fn handshake_failures() {
    let tests: [([u8; 8], i32); 2] = [
        // Failure of the server response code
        (
            [0x01, 0x5A, 0x00, 0x00, 0, 0, 0, 0],
            ERR_SOCKS_CONNECTION_FAILED,
        ),
        // Failure of the null byte
        (
            [0x00, 0x5B, 0x00, 0x00, 0, 0, 0, 0],
            ERR_SOCKS_CONNECTION_FAILED,
        ),
    ];

    for (fail_reply, fail_code) in tests {
        let fixture = Fixture::new();
        let host_resolver = MockHostResolver::new(fixture.tasks.clone());
        let writes = vec![MockWrite::sync(&SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80)];
        let reads = vec![MockRead::sync(&fail_reply)];
        let (log, observer) = new_net_log();

        let (mut user_sock, tcp) = build_mock_socket(
            &fixture,
            reads,
            writes,
            &host_resolver,
            "socks.test",
            80,
            Some(log),
        );

        let rv = user_sock.connect(fixture.callback.callback());
        assert_eq!(rv, ERR_IO_PENDING);

        let entries = entries_of(&observer);
        assert!(log_contains_begin_event(
            &entries,
            0,
            NetLogEventType::SocksConnect
        ));

        let rv = fixture.callback.wait_for_result(&fixture.tasks);
        assert_eq!(rv, fail_code);
        assert!(!user_sock.is_connected());
        assert!(tcp.connected.get());
        let entries = entries_of(&observer);
        assert!(log_contains_end_event(
            &entries,
            -1,
            NetLogEventType::SocksConnect
        ));
    }
}

// Tests scenario when the server sends the handshake response in
// more than one packet.
#[test]
fn partial_server_reads() {
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    let partial_reply1 = [0x00u8];
    let partial_reply2 = [0x5A, 0x00, 0x00, 0, 0, 0, 0];

    let writes = vec![MockWrite::asynchronous(
        &SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80,
    )];
    let reads = vec![
        MockRead::asynchronous(&partial_reply1),
        MockRead::asynchronous(&partial_reply2),
    ];
    let (log, observer) = new_net_log();

    let (mut user_sock, _tcp) = build_mock_socket(
        &fixture,
        reads,
        writes,
        &host_resolver,
        "localhost",
        80,
        Some(log),
    );

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let entries = entries_of(&observer);
    assert!(log_contains_begin_event(
        &entries,
        0,
        NetLogEventType::SocksConnect
    ));

    let rv = fixture.callback.wait_for_result(&fixture.tasks);
    assert_eq!(rv, OK);
    assert!(user_sock.is_connected());
    let entries = entries_of(&observer);
    assert!(log_contains_end_event(
        &entries,
        -1,
        NetLogEventType::SocksConnect
    ));
}

// Tests scenario when the client sends the handshake request in
// more than one packet.
#[test]
fn partial_client_writes() {
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    let partial_request1 = [0x04u8, 0x01];
    let partial_request2 = [0x00u8, 0x50, 127, 0, 0, 1, 0];

    let writes = vec![
        MockWrite::asynchronous(&partial_request1),
        // simulate some empty writes
        MockWrite::asynchronous(&[]),
        MockWrite::asynchronous(&[]),
        MockWrite::asynchronous(&partial_request2),
    ];
    let reads = vec![MockRead::asynchronous(&SOCKS4_OK_REPLY)];
    let (log, observer) = new_net_log();

    let (mut user_sock, _tcp) = build_mock_socket(
        &fixture,
        reads,
        writes,
        &host_resolver,
        "localhost",
        80,
        Some(log),
    );

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let entries = entries_of(&observer);
    assert!(log_contains_begin_event(
        &entries,
        0,
        NetLogEventType::SocksConnect
    ));

    let rv = fixture.callback.wait_for_result(&fixture.tasks);
    assert_eq!(rv, OK);
    assert!(user_sock.is_connected());
    let entries = entries_of(&observer);
    assert!(log_contains_end_event(
        &entries,
        -1,
        NetLogEventType::SocksConnect
    ));
}

// Tests the case when the server sends a smaller sized handshake data
// and closes the connection.
#[test]
fn failed_socket_read() {
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    let writes = vec![MockWrite::asynchronous(
        &SOCKS4_OK_REQUEST_LOCAL_HOST_PORT_80,
    )];
    let reads = vec![
        MockRead::asynchronous(&SOCKS4_OK_REPLY[..SOCKS4_OK_REPLY.len() - 2]),
        // close connection unexpectedly
        MockRead::eof(false),
    ];
    let (log, observer) = new_net_log();

    let (mut user_sock, _tcp) = build_mock_socket(
        &fixture,
        reads,
        writes,
        &host_resolver,
        "localhost",
        80,
        Some(log),
    );

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let entries = entries_of(&observer);
    assert!(log_contains_begin_event(
        &entries,
        0,
        NetLogEventType::SocksConnect
    ));

    let rv = fixture.callback.wait_for_result(&fixture.tasks);
    assert_eq!(rv, ERR_CONNECTION_CLOSED);
    assert!(!user_sock.is_connected());
    let entries = entries_of(&observer);
    assert!(log_contains_end_event(
        &entries,
        -1,
        NetLogEventType::SocksConnect
    ));
}

// Tries to connect to an unknown hostname. Should fail rather than
// falling back to SOCKS4a.
#[test]
fn failed_dns() {
    let hostname = "unresolved.ipv4.address";
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    host_resolver.add_simulated_timeout_failure(hostname);
    let (log, observer) = new_net_log();

    let (mut user_sock, _tcp) = build_mock_socket(
        &fixture,
        no_reads(),
        no_writes(),
        &host_resolver,
        hostname,
        80,
        Some(log),
    );

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);
    let entries = entries_of(&observer);
    assert!(log_contains_begin_event(
        &entries,
        0,
        NetLogEventType::SocksConnect
    ));

    let rv = fixture.callback.wait_for_result(&fixture.tasks);
    assert_eq!(rv, ERR_NAME_NOT_RESOLVED);
    assert_eq!(user_sock.get_resolve_error_info().error, ERR_DNS_TIMED_OUT);
    assert!(!user_sock.is_connected());
    let entries = entries_of(&observer);
    assert!(log_contains_end_event(
        &entries,
        -1,
        NetLogEventType::SocksConnect
    ));
}

// Calls Disconnect() while a host resolve is in progress. The outstanding host
// resolve should be cancelled.
#[test]
fn disconnect_while_host_resolve_in_progress() {
    let fixture = Fixture::new();
    let hanging_resolver = HangingHostResolver::new();

    // Doesn't matter what the socket data is, we will never use it -- garbage.
    let writes = vec![MockWrite::sync(&[])];
    let reads = vec![MockRead::sync(&[])];

    let (mut user_sock, tcp) =
        build_mock_socket(&fixture, reads, writes, &hanging_resolver, "foo", 80, None);

    // Start connecting (will get stuck waiting for the host to resolve).
    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(rv, ERR_IO_PENDING);

    assert!(!user_sock.is_connected());
    assert!(!user_sock.is_connected_and_idle());

    // Disconnect the SOCKS socket -- this should cancel the outstanding resolve.
    assert_eq!(0, hanging_resolver.num_cancellations());
    user_sock.disconnect();
    assert_eq!(1, hanging_resolver.num_cancellations());

    assert!(!user_sock.is_connected());
    assert!(!user_sock.is_connected_and_idle());
    assert!(!tcp.connected.get());
}

// Tries to connect to an IPv6 IP.  Should fail, as SOCKS4 does not support
// IPv6.
#[test]
fn no_ipv6() {
    let host_name = "::1";
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());

    let (mut user_sock, _tcp) = build_mock_socket(
        &fixture,
        no_reads(),
        no_writes(),
        &host_resolver,
        host_name,
        80,
        None,
    );

    let rv = user_sock.connect(fixture.callback.callback());
    assert_eq!(
        ERR_NAME_NOT_RESOLVED,
        fixture.callback.get_result(&fixture.tasks, rv)
    );
}

#[test]
fn tag() {
    let fixture = Fixture::new();
    let host_resolver = MockHostResolver::new(fixture.tasks.clone());
    let (mut tagging_sock, tcp) = MockTcpSocket::new(
        fixture.tasks.clone(),
        no_reads(),
        no_writes(),
        NetLogWithSource::default(),
    );
    let _ = tagging_sock.connect(fixture.callback.callback());

    assert_eq!(tcp.tag.get(), SocketTag);
    let socket = SOCKSClientSocket::new(
        Box::new(tagging_sock),
        NetLogWithSource::default(),
        &HostPortPair::new("localhost", 80),
        &NetworkAnonymizationKey::new(),
        DEFAULT_PRIORITY,
        &host_resolver,
        SecureDnsPolicy::Allow,
        &traffic_annotation_for_tests(),
    );
    // The tag is set only on Android, and only when applied.
    assert_eq!(tcp.tag.get(), SocketTag);
    drop(socket);
}

#[test]
fn set_secure_dns_policy() {
    for secure_dns_policy in [SecureDnsPolicy::Allow, SecureDnsPolicy::Disable] {
        let fixture = Fixture::new();
        let host_resolver = MockHostResolver::new(fixture.tasks.clone());
        let (transport, _tcp) = MockTcpSocket::new(
            fixture.tasks.clone(),
            no_reads(),
            no_writes(),
            NetLogWithSource::default(),
        );
        let mut socket = SOCKSClientSocket::new(
            Box::new(transport),
            NetLogWithSource::default(),
            &HostPortPair::new("doh.test", 80),
            &NetworkAnonymizationKey::new(),
            DEFAULT_PRIORITY,
            &host_resolver,
            secure_dns_policy,
            &traffic_annotation_for_tests(),
        );

        assert_eq!(ERR_IO_PENDING, socket.connect(fixture.callback.callback()));
        assert_eq!(secure_dns_policy, host_resolver.last_secure_dns_policy());
    }
}
