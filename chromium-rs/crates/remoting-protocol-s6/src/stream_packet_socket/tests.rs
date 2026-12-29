// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`StreamPacketSocket`], ported from
//! `remoting/protocol/stream_packet_socket_unittest.cc`.
//!
//! The C++ test mocks `net::StreamSocket` and subscribes to the signals of
//! `webrtc::AsyncPacketSocket`. Here the stream socket is [`FakeStream`], whose
//! script is in [`FakeState`], and the signals go to one [`Listener`]. Like the
//! C++ mock, the fake panics on a call that the test did not expect.
//!
//! The sizes of the sent data include the terminating NUL, as the C++
//! `sizeof` of the string constants does. The packets that are read do not.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;
use remoting_protocol_s3::stream_packet_processor::StreamPacketProcessor;

use super::*;
use crate::system_clock::SystemClock;

const K_SOCKET_BUFFER_SIZE: i32 = 4096;
const K_LENGTH_HEADER_SIZE: usize = 2;
const K_PARTIAL_WRITE_BYTES: i32 = 2;

const K_DEFAULT_PEER_PORT: u16 = 3478;
const K_OTHER_PEER_PORT: u16 = 1234;
const K_MISMATCHED_PORT: u16 = 4321;

/// `kTestData`, with its NUL.
const K_TEST_DATA: &[u8] = b"test\0";
/// `kFirstPacket`, with its NUL, as sent.
const K_FIRST_PACKET: &[u8] = b"first\0";
/// `kFollowUpPacket`, with its NUL.
const K_FOLLOW_UP_PACKET: &[u8] = b"next\0";
/// `kReplyPacket`, with its NUL.
const K_REPLY_PACKET: &[u8] = b"reply\0";
/// `kPacketOne` and `kPacketTwo`, without a NUL, as the C++ `byte_span_from_cstring`
/// gives them.
const K_PACKET_ONE: &[u8] = b"one";
const K_PACKET_TWO: &[u8] = b"two";
/// `kFirstPacket` and `kSecondPacket` without their NUL, as packets that are read.
const K_FIRST_PAYLOAD: &[u8] = b"first";
const K_SECOND_PAYLOAD: &[u8] = b"second";

/// An incomplete length-prefixed frame: it declares a 16-byte payload and has 1.
const K_INCOMPLETE_FRAME: [u8; 3] = [0x00, 0x10, 0xaa];

fn peer_ip() -> IPAddress {
    IPAddress::from_ipv4(192, 0, 2, 1)
}

fn default_peer() -> IPEndPoint {
    IPEndPoint::new(peer_ip(), K_DEFAULT_PEER_PORT, None)
}

fn buffer_with(data: &[u8]) -> Rc<IOBufferWithSize> {
    let mut buffer = IOBufferWithSize::new(data.len());
    buffer.span_mut().copy_from_slice(data);
    Rc::new(buffer)
}

/// The processor of `FakeStreamPacketProcessor`: a packet is its data.
struct FakeStreamPacketProcessor;

impl StreamPacketProcessor for FakeStreamPacketProcessor {
    fn pack(&self, data: &[u8]) -> Option<Rc<IOBufferWithSize>> {
        Some(buffer_with(data))
    }

    fn unpack(&self, data: &[u8], bytes_consumed: &mut usize) -> Option<Rc<IOBufferWithSize>> {
        *bytes_consumed = data.len();
        Some(buffer_with(data))
    }
}

/// The processor of `LengthPrefixedPacketProcessor`: a 2-byte big-endian length,
/// then the data.
struct LengthPrefixedPacketProcessor;

impl StreamPacketProcessor for LengthPrefixedPacketProcessor {
    fn pack(&self, data: &[u8]) -> Option<Rc<IOBufferWithSize>> {
        let length = u16::try_from(data.len()).ok()?;
        let mut framed = length.to_be_bytes().to_vec();
        framed.extend_from_slice(data);
        Some(buffer_with(&framed))
    }

    fn unpack(&self, data: &[u8], bytes_consumed: &mut usize) -> Option<Rc<IOBufferWithSize>> {
        *bytes_consumed = 0;
        if data.len() < K_LENGTH_HEADER_SIZE {
            return None;
        }
        let payload_len = usize::from(u16::from_be_bytes([data[0], data[1]]));
        if data.len() < K_LENGTH_HEADER_SIZE + payload_len {
            return None;
        }
        *bytes_consumed = K_LENGTH_HEADER_SIZE + payload_len;
        Some(buffer_with(
            &data[K_LENGTH_HEADER_SIZE..K_LENGTH_HEADER_SIZE + payload_len],
        ))
    }
}

/// The result of one `Read` that the test expects.
enum ReadStep {
    /// Returns `ERR_IO_PENDING`. The buffer and the callback are dropped.
    Pending,
    /// Returns `ERR_IO_PENDING` and keeps the buffer and the callback for the
    /// test to finish the read.
    Hold,
    /// Writes the bytes into the buffer and returns their count.
    Sync(Vec<u8>),
}

/// The result of one `Write` that the test expects.
enum WriteStep {
    /// Returns this result.
    Return(i32),
    /// Returns the length it was asked to write.
    Echo,
    /// Returns `ERR_IO_PENDING` and keeps the callback for the test.
    Hold,
}

/// The script of the stream socket and what it has seen.
#[derive(Default)]
struct FakeState {
    connect_pending: bool,
    connect_callback: Option<CompletionOnceCallback>,
    reads: VecDeque<ReadStep>,
    read_hold: Option<(Rc<dyn IOBuffer>, CompletionOnceCallback)>,
    writes: VecDeque<WriteStep>,
    write_hold: Option<CompletionOnceCallback>,
    peer: Option<IPEndPoint>,
    receive_buffer_size: Option<i32>,
    send_buffer_size: Option<i32>,
}

/// A stream socket that follows the script in [`FakeState`].
struct FakeStream {
    state: Rc<RefCell<FakeState>>,
    base: SocketBase,
    net_log: NetLogWithSource<'static>,
}

impl FakeStream {
    fn new(state: Rc<RefCell<FakeState>>) -> Self {
        Self {
            state,
            base: SocketBase::new(),
            net_log: NetLogWithSource::default(),
        }
    }
}

impl Socket for FakeStream {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let step = self
            .state
            .borrow_mut()
            .reads
            .pop_front()
            .expect("unexpected Read");
        match step {
            ReadStep::Pending => ERR_IO_PENDING,
            ReadStep::Hold => {
                self.state.borrow_mut().read_hold = Some((buf, callback));
                ERR_IO_PENDING
            }
            ReadStep::Sync(bytes) => {
                assert!(buf.fill(&bytes), "the read buffer holds the data");
                i32::try_from(bytes.len()).unwrap_or(i32::MAX)
            }
        }
    }

    fn write(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let step = self
            .state
            .borrow_mut()
            .writes
            .pop_front()
            .expect("unexpected Write");
        match step {
            WriteStep::Return(result) => result,
            WriteStep::Echo => buf_len,
            WriteStep::Hold => {
                self.state.borrow_mut().write_hold = Some(callback);
                ERR_IO_PENDING
            }
        }
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> i32 {
        self.state.borrow_mut().receive_buffer_size = Some(size);
        OK
    }

    fn set_send_buffer_size(&mut self, size: i32) -> i32 {
        self.state.borrow_mut().send_buffer_size = Some(size);
        OK
    }
}

impl StreamSocket for FakeStream {
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        let mut state = self.state.borrow_mut();
        if state.connect_pending {
            state.connect_callback = Some(callback);
            ERR_IO_PENDING
        } else {
            OK
        }
    }

    fn disconnect(&mut self) {}

    fn is_connected(&self) -> bool {
        true
    }

    fn is_connected_and_idle(&self) -> bool {
        true
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.state
            .borrow()
            .peer
            .clone()
            .ok_or(ERR_SOCKET_NOT_CONNECTED)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(IPEndPoint::new(
            IPAddress::from_ipv4(10, 0, 0, 2),
            1000,
            None,
        ))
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

    fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
}

impl BindableStreamSocket for FakeStream {
    fn bind(&mut self, _local: IPEndPoint) -> i32 {
        OK
    }

    fn set_no_delay(&mut self, _no_delay: bool) {}
}

/// A callback that a test sets to run inside a notification. It gets the socket
/// and a count: for the connect, sent-packet and ready-to-send notifications, the
/// number of notifications of that kind so far, the first being 1.
type Hook = Box<dyn Fn(&StreamPacketSocket, usize)>;

/// A callback that a test sets to run when a packet arrives.
type ReceivedHook = Box<dyn Fn(&StreamPacketSocket, &ReceivedIpPacket)>;

/// The notifications that the socket sent to the test, and the hooks that run
/// inside them.
#[derive(Default)]
struct Listener {
    socket: RefCell<Weak<StreamPacketSocket>>,
    connects: Cell<usize>,
    ready_to_send: Cell<usize>,
    sent: RefCell<Vec<SentPacketInfo>>,
    received: RefCell<Vec<ReceivedIpPacket>>,
    closed: RefCell<Vec<i32>>,
    on_connect: RefCell<Option<Hook>>,
    on_ready_to_send: RefCell<Option<Hook>>,
    on_sent: RefCell<Option<Hook>>,
    on_received: RefCell<Option<ReceivedHook>>,
}

impl Listener {
    /// The socket, while it is alive.
    fn socket(&self) -> Option<Rc<StreamPacketSocket>> {
        self.socket.borrow().upgrade()
    }

    fn sent_count(&self) -> usize {
        self.sent.borrow().len()
    }

    fn closed_errors(&self) -> Vec<i32> {
        self.closed.borrow().clone()
    }

    fn set_on_connect(&self, hook: impl Fn(&StreamPacketSocket, usize) + 'static) {
        *self.on_connect.borrow_mut() = Some(Box::new(hook));
    }

    fn set_on_ready_to_send(&self, hook: impl Fn(&StreamPacketSocket, usize) + 'static) {
        *self.on_ready_to_send.borrow_mut() = Some(Box::new(hook));
    }

    fn set_on_sent(&self, hook: impl Fn(&StreamPacketSocket, usize) + 'static) {
        *self.on_sent.borrow_mut() = Some(Box::new(hook));
    }

    fn set_on_received(&self, hook: impl Fn(&StreamPacketSocket, &ReceivedIpPacket) + 'static) {
        *self.on_received.borrow_mut() = Some(Box::new(hook));
    }
}

impl AsyncPacketSocketListener for Listener {
    fn on_connect(&self) {
        let count = self.connects.get() + 1;
        self.connects.set(count);
        if let (Some(socket), Some(hook)) = (self.socket(), self.on_connect.borrow().as_ref()) {
            hook(&socket, count);
        }
    }

    fn on_ready_to_send(&self) {
        let count = self.ready_to_send.get() + 1;
        self.ready_to_send.set(count);
        if let (Some(socket), Some(hook)) = (self.socket(), self.on_ready_to_send.borrow().as_ref())
        {
            hook(&socket, count);
        }
    }

    fn on_sent_packet(&self, packet: SentPacketInfo) {
        self.sent.borrow_mut().push(packet);
        let count = self.sent_count();
        if let (Some(socket), Some(hook)) = (self.socket(), self.on_sent.borrow().as_ref()) {
            hook(&socket, count);
        }
    }

    fn on_packet_received(&self, packet: ReceivedIpPacket) {
        self.received.borrow_mut().push(packet.clone());
        if let (Some(socket), Some(hook)) = (self.socket(), self.on_received.borrow().as_ref()) {
            hook(&socket, &packet);
        }
    }

    fn on_closed(&self, error: i32) {
        self.closed.borrow_mut().push(error);
    }
}

/// One socket, its listener, the script of its stream socket, and its task
/// queue.
struct Harness {
    queue: Rc<TaskQueue>,
    socket: Rc<StreamPacketSocket>,
    listener: Rc<Listener>,
    stream: Rc<RefCell<FakeState>>,
    /// The stream socket, until `init` gives it to the socket.
    fake: Option<Box<FakeStream>>,
}

impl Harness {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let socket = Rc::new(StreamPacketSocket::new(queue.clone()));
        let listener = Rc::new(Listener::default());
        *listener.socket.borrow_mut() = Rc::downgrade(&socket);
        socket.set_listener(listener.clone());
        let stream = Rc::new(RefCell::new(FakeState::default()));
        let fake = Some(Box::new(FakeStream::new(stream.clone())));
        Self {
            queue,
            socket,
            listener,
            stream,
            fake,
        }
    }

    /// `Init` with the stream socket of this harness.
    fn init(&mut self, processor: Rc<dyn StreamPacketProcessor>) -> bool {
        let fake = self.fake.take().expect("the stream socket is given once");
        self.socket.init(fake, processor)
    }

    /// `InitSocket()` of the C++ test: a connect that completes, and a read that
    /// stays pending.
    fn init_socket(&mut self) {
        self.stream.borrow_mut().reads.push_back(ReadStep::Pending);
        assert!(self.init(Rc::new(FakeStreamPacketProcessor)));
    }

    /// `InitSocket()` with a pending read, which the test finishes.
    fn init_with_pending_read(&mut self, processor: Rc<dyn StreamPacketProcessor>) {
        self.stream.borrow_mut().reads.push_back(ReadStep::Hold);
        assert!(self.init(processor));
        assert!(self.stream.borrow().read_hold.is_some());
    }

    /// Takes the pending read, with its buffer and its callback.
    fn take_read(&self) -> (Rc<dyn IOBuffer>, CompletionOnceCallback) {
        self.stream
            .borrow_mut()
            .read_hold
            .take()
            .expect("a read is pending")
    }

    fn take_write(&self) -> CompletionOnceCallback {
        self.stream
            .borrow_mut()
            .write_hold
            .take()
            .expect("a write is pending")
    }

    fn take_connect(&self) -> CompletionOnceCallback {
        self.stream
            .borrow_mut()
            .connect_callback
            .take()
            .expect("a connect is pending")
    }

    fn set_peer(&self, peer: IPEndPoint) {
        self.stream.borrow_mut().peer = Some(peer);
    }

    /// `ExpectPeerAddress()` with the default peer.
    fn expect_default_peer(&self) {
        self.set_peer(default_peer());
    }

    /// Runs the posted tasks, as `FlushCurrentTaskQueue()` and `RunLoop` do.
    fn run_tasks(&self) {
        self.queue.run_until_idle();
    }

    /// The errors that the close notifications have carried so far.
    fn closed_errors(&self) -> Vec<i32> {
        self.listener.closed_errors()
    }
}

/// The wire bytes of `one`, `two` and the incomplete frame.
fn wire_with_two_packets_and_incomplete() -> Vec<u8> {
    let processor = LengthPrefixedPacketProcessor;
    let mut wire = processor.pack(K_PACKET_ONE).expect("packs").span().to_vec();
    wire.extend_from_slice(processor.pack(K_PACKET_TWO).expect("packs").span());
    wire.extend_from_slice(&K_INCOMPLETE_FRAME);
    wire
}

/// The wire bytes of `one` and the incomplete frame.
fn wire_with_one_packet_and_incomplete() -> Vec<u8> {
    let processor = LengthPrefixedPacketProcessor;
    let mut wire = processor.pack(K_PACKET_ONE).expect("packs").span().to_vec();
    wire.extend_from_slice(&K_INCOMPLETE_FRAME);
    wire
}

#[test]
fn set_option_uninitialized() {
    let h = Harness::new();
    // Should return -1 instead of crashing.
    assert_eq!(h.socket.set_option(SocketOption::NoDelay, 1), -1);
    assert_eq!(h.socket.set_option(SocketOption::Dscp, 1), -1);
}

#[test]
fn set_option_initialized() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(
        h.socket
            .set_option(SocketOption::RcvBuf, K_SOCKET_BUFFER_SIZE),
        0
    );
    assert_eq!(
        h.stream.borrow().receive_buffer_size,
        Some(K_SOCKET_BUFFER_SIZE)
    );

    assert_eq!(
        h.socket
            .set_option(SocketOption::SndBuf, K_SOCKET_BUFFER_SIZE),
        0
    );
    assert_eq!(
        h.stream.borrow().send_buffer_size,
        Some(K_SOCKET_BUFFER_SIZE)
    );

    assert_eq!(h.socket.set_option(SocketOption::NoDelay, 1), -1);
}

#[test]
fn send_fails_when_not_connected() {
    let h = Harness::new();
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        -1
    );
    assert_eq!(h.socket.get_error(), errno::ENOTCONN);
}

#[test]
fn send_to_fails_with_address_mismatch() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    h.set_peer(IPEndPoint::new(
        IPAddress::from_ipv4(192, 168, 1, 1),
        K_OTHER_PEER_PORT,
        None,
    ));

    let mismatched_address =
        SocketAddress::new(IPAddress::from_ipv4(10, 0, 0, 1), K_MISMATCHED_PORT);
    assert_eq!(
        h.socket.send_to(
            K_TEST_DATA,
            &mismatched_address,
            AsyncSocketPacketOptions::default()
        ),
        -1
    );
    assert_eq!(h.socket.get_error(), errno::ENOTCONN);
}

#[test]
fn send_large_packet_fails() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    let large_data = vec![b'a'; K_MAX_SEND_BUFFER_SIZE + 1];
    assert_eq!(
        h.socket
            .send(&large_data, AsyncSocketPacketOptions::default()),
        -1
    );
    assert_eq!(h.socket.get_error(), errno::EMSGSIZE);
}

#[test]
fn send_empty_packet_fails() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    assert_eq!(h.socket.send(&[], AsyncSocketPacketOptions::default()), -1);
    assert_eq!(h.socket.get_error(), errno::EINVAL);
}

#[test]
fn send_success() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    // We expect Write to be called once, and it writes all of the data.
    h.stream.borrow_mut().writes.push_back(WriteStep::Echo);

    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        i64::try_from(K_TEST_DATA.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.socket.get_state(), State::Connected);
}

#[test]
fn close() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    // Set a non-zero error first and verify Close() preserves it.
    h.socket.set_error(errno::EMSGSIZE);
    assert_eq!(h.socket.close(), 0);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.socket.get_error(), errno::EMSGSIZE);
    // SetOption should return -1 on closed socket.
    assert_eq!(
        h.socket
            .set_option(SocketOption::RcvBuf, K_SOCKET_BUFFER_SIZE),
        -1
    );
}

#[test]
fn close_from_connect_callback_skips_read() {
    let mut h = Harness::new();
    h.stream.borrow_mut().connect_pending = true;
    assert!(h.init(Rc::new(FakeStreamPacketProcessor)));
    assert_eq!(h.socket.get_state(), State::Connecting);

    h.listener.set_on_connect(|socket, _| {
        socket.close();
    });

    let connect_callback = h.take_connect();
    connect_callback(OK);
    assert_eq!(h.socket.get_state(), State::Closed);
    h.run_tasks();
    assert!(h.closed_errors().is_empty());
}

#[test]
fn async_connect_failure_notifies_close_async() {
    let mut h = Harness::new();
    h.stream.borrow_mut().connect_pending = true;
    assert!(h.init(Rc::new(FakeStreamPacketProcessor)));
    assert_eq!(h.socket.get_state(), State::Connecting);

    let connect_callback = h.take_connect();
    connect_callback(ERR_CONNECTION_RESET);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.socket.get_error(), errno::ECONNRESET);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn send_write_error_returns_error_and_notifies_close_async() {
    let mut h = Harness::new();
    h.init_socket();
    assert_eq!(h.socket.get_state(), State::Connected);

    h.stream
        .borrow_mut()
        .writes
        .push_back(WriteStep::Return(ERR_CONNECTION_RESET));

    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        -1
    );
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.socket.get_error(), errno::ECONNRESET);
    assert_eq!(h.listener.ready_to_send.get(), 0);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.listener.ready_to_send.get(), 0);
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn send_to_write_error_returns_error_and_notifies_close_async() {
    let mut h = Harness::new();
    h.init_socket();
    h.expect_default_peer();

    h.stream
        .borrow_mut()
        .writes
        .push_back(WriteStep::Return(ERR_CONNECTION_RESET));

    let remote_address = SocketAddress::new(peer_ip(), K_DEFAULT_PEER_PORT);
    assert_eq!(
        h.socket.send_to(
            K_TEST_DATA,
            &remote_address,
            AsyncSocketPacketOptions::default()
        ),
        -1
    );
    assert_eq!(h.socket.get_error(), errno::ECONNRESET);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn send_partial_write_then_error_returns_error() {
    let mut h = Harness::new();
    h.init_socket();

    {
        let mut stream = h.stream.borrow_mut();
        stream
            .writes
            .push_back(WriteStep::Return(K_PARTIAL_WRITE_BYTES));
        stream
            .writes
            .push_back(WriteStep::Return(ERR_CONNECTION_RESET));
    }

    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        -1
    );
    assert_eq!(h.listener.sent_count(), 0);
    assert_eq!(h.listener.ready_to_send.get(), 0);
    assert!(h.closed_errors().is_empty());
    assert_eq!(h.socket.get_error(), errno::ECONNRESET);

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
    assert_eq!(h.listener.ready_to_send.get(), 0);
}

#[test]
fn send_from_sent_packet_callback_while_pending() {
    let mut h = Harness::new();
    h.init_socket();

    {
        let mut stream = h.stream.borrow_mut();
        stream.writes.push_back(WriteStep::Echo);
        stream.writes.push_back(WriteStep::Hold);
    }

    h.listener.set_on_sent(|socket, count| {
        if count == 1 {
            assert_eq!(
                socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
                i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
            );
        }
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.listener.sent_count(), 1);
    assert_eq!(h.listener.ready_to_send.get(), 0);
    let second_write_callback = h.take_write();

    second_write_callback(i32::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i32::MAX));
    assert_eq!(h.listener.sent_count(), 2);
    assert_eq!(h.listener.ready_to_send.get(), 1);
}

#[test]
fn send_from_sent_packet_callback_sync_fires_ready_to_send_once() {
    let mut h = Harness::new();
    h.init_socket();

    {
        let mut stream = h.stream.borrow_mut();
        stream.writes.push_back(WriteStep::Echo);
        stream.writes.push_back(WriteStep::Echo);
    }

    h.listener.set_on_sent(|socket, count| {
        if count == 1 {
            assert_eq!(
                socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
                i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
            );
        }
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.listener.sent_count(), 2);
    assert_eq!(h.listener.ready_to_send.get(), 1);
}

#[test]
fn send_from_ready_to_send_callback_drains_cleanly() {
    let mut h = Harness::new();
    h.init_socket();

    {
        let mut stream = h.stream.borrow_mut();
        stream.writes.push_back(WriteStep::Echo);
        stream.writes.push_back(WriteStep::Echo);
    }

    h.listener.set_on_ready_to_send(|socket, count| {
        if count == 1 {
            assert_eq!(
                socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
                i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
            );
        }
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.listener.sent_count(), 2);
    assert_eq!(h.listener.ready_to_send.get(), 2);
}

#[test]
fn close_from_sent_packet_callback_stops_writing() {
    let mut h = Harness::new();
    h.init_socket();
    h.stream.borrow_mut().writes.push_back(WriteStep::Echo);

    h.listener.set_on_sent(|socket, _| {
        assert_eq!(
            socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
            i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
        );
        socket.close();
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.listener.sent_count(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.listener.ready_to_send.get(), 0);

    h.run_tasks();
    assert!(h.closed_errors().is_empty());
}

#[test]
fn close_from_async_sent_packet_callback_stops_writing() {
    let mut h = Harness::new();
    h.init_socket();
    h.stream.borrow_mut().writes.push_back(WriteStep::Hold);

    h.listener.set_on_sent(|socket, _| {
        assert_eq!(
            socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
            i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
        );
        socket.close();
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    let write_callback = h.take_write();

    write_callback(i32::try_from(K_FIRST_PACKET.len()).unwrap_or(i32::MAX));
    assert_eq!(h.listener.sent_count(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.listener.ready_to_send.get(), 0);

    h.run_tasks();
    assert!(h.closed_errors().is_empty());
}

#[test]
fn close_cancels_pending_close_notification() {
    let mut h = Harness::new();
    h.init_socket();
    h.stream
        .borrow_mut()
        .writes
        .push_back(WriteStep::Return(ERR_CONNECTION_RESET));

    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        -1
    );
    assert!(h.closed_errors().is_empty());

    h.socket.close();
    h.run_tasks();
    assert!(h.closed_errors().is_empty());
}

#[test]
fn destroy_cancels_pending_close_notification() {
    let mut h = Harness::new();
    h.init_socket();
    h.stream
        .borrow_mut()
        .writes
        .push_back(WriteStep::Return(ERR_CONNECTION_RESET));

    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        -1
    );
    assert!(h.closed_errors().is_empty());

    let listener = h.listener.clone();
    drop(h.socket);
    h.queue.run_until_idle();
    assert!(listener.closed_errors().is_empty());
}

#[test]
fn read_net_error_notifies_close_async() {
    let mut h = Harness::new();
    h.init_with_pending_read(Rc::new(FakeStreamPacketProcessor));
    let (_read_buffer, read_callback) = h.take_read();

    read_callback(ERR_SOCKET_NOT_CONNECTED);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.socket.get_error(), errno::ENOTCONN);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ENOTCONN]);
}

#[test]
fn read_eof_maps_to_conn_reset_and_notifies_close_async() {
    let mut h = Harness::new();
    h.init_with_pending_read(Rc::new(FakeStreamPacketProcessor));
    let (_read_buffer, read_callback) = h.take_read();

    read_callback(0);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert_eq!(h.socket.get_error(), errno::ECONNRESET);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn async_read_write_error_stops_processing_remaining_data() {
    let mut h = Harness::new();
    h.init_with_pending_read(Rc::new(LengthPrefixedPacketProcessor));
    h.expect_default_peer();

    h.listener.set_on_received(|socket, _| {
        // The reply is written, and that write fails.
        let reply_send_result = socket.send(K_REPLY_PACKET, AsyncSocketPacketOptions::default());
        assert_eq!(reply_send_result, -1);
    });
    h.stream
        .borrow_mut()
        .writes
        .push_back(WriteStep::Return(ERR_CONNECTION_RESET));

    let (read_buffer, read_callback) = h.take_read();
    let wire = wire_with_two_packets_and_incomplete();
    assert!(read_buffer.fill(&wire));
    drop(read_buffer);

    read_callback(i32::try_from(wire.len()).unwrap_or(i32::MAX));

    assert_eq!(h.listener.received.borrow().len(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert!(h.closed_errors().is_empty());

    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn sync_read_write_error_stops_processing_remaining_data() {
    let mut h = Harness::new();
    let wire = wire_with_two_packets_and_incomplete();
    {
        let mut stream = h.stream.borrow_mut();
        stream.connect_pending = true;
        stream.reads.push_back(ReadStep::Sync(wire.clone()));
        stream
            .writes
            .push_back(WriteStep::Return(ERR_CONNECTION_RESET));
    }
    assert!(h.init(Rc::new(LengthPrefixedPacketProcessor)));
    h.expect_default_peer();

    h.listener.set_on_received(|socket, _| {
        assert_eq!(
            socket.send(K_REPLY_PACKET, AsyncSocketPacketOptions::default()),
            -1
        );
    });

    let connect_callback = h.take_connect();
    connect_callback(OK);
    assert_eq!(h.listener.received.borrow().len(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);
    assert!(h.closed_errors().is_empty());
    h.run_tasks();
    assert_eq!(h.closed_errors(), vec![errno::ECONNRESET]);
}

#[test]
fn close_from_read_callback_stops_processing_remaining_data() {
    let mut h = Harness::new();
    h.init_with_pending_read(Rc::new(LengthPrefixedPacketProcessor));
    h.expect_default_peer();

    h.listener.set_on_received(|socket, _| {
        socket.close();
    });

    let (read_buffer, read_callback) = h.take_read();
    let wire = wire_with_two_packets_and_incomplete();
    assert!(read_buffer.fill(&wire));
    drop(read_buffer);

    read_callback(i32::try_from(wire.len()).unwrap_or(i32::MAX));
    assert_eq!(h.listener.received.borrow().len(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);

    h.run_tasks();
    assert!(h.closed_errors().is_empty());
}

#[test]
fn read_callback_closing_socket_stops_processing() {
    // The C++ test destroys the socket inside the callback. A Rust caller cannot
    // drop the handle that a notification runs under, so this test closes the
    // socket there instead. Processing must stop in the same way.
    let mut h = Harness::new();
    h.init_with_pending_read(Rc::new(LengthPrefixedPacketProcessor));
    h.expect_default_peer();

    h.listener.set_on_received(|socket, _| {
        socket.close();
    });

    let wire = wire_with_one_packet_and_incomplete();
    let (read_buffer, read_callback) = h.take_read();
    assert!(read_buffer.fill(&wire));
    drop(read_buffer);

    read_callback(i32::try_from(wire.len()).unwrap_or(i32::MAX));
    assert_eq!(h.listener.received.borrow().len(), 1);
    assert_eq!(h.socket.get_state(), State::Closed);
}

#[test]
fn sequential_reads_consume_packets_once() {
    let processor = LengthPrefixedPacketProcessor;
    let first_frame = processor
        .pack(K_FIRST_PAYLOAD)
        .expect("packs")
        .span()
        .to_vec();
    let second_frame = processor
        .pack(K_SECOND_PAYLOAD)
        .expect("packs")
        .span()
        .to_vec();

    let mut h = Harness::new();
    {
        let mut stream = h.stream.borrow_mut();
        stream.reads.push_back(ReadStep::Hold);
        stream.reads.push_back(ReadStep::Hold);
        stream.reads.push_back(ReadStep::Pending);
    }
    assert!(h.init(Rc::new(LengthPrefixedPacketProcessor)));
    h.expect_default_peer();

    // The received payloads are kept as the strings that they spell.
    let received: Rc<RefCell<Vec<Vec<u8>>>> = Rc::new(RefCell::new(Vec::new()));
    let received_in_hook = received.clone();
    h.listener.set_on_received(move |_, packet| {
        received_in_hook.borrow_mut().push(packet.payload.clone());
    });

    let (read_buffer1, read_callback1) = h.take_read();
    assert!(read_buffer1.fill(&first_frame));
    read_callback1(i32::try_from(first_frame.len()).unwrap_or(i32::MAX));

    let (read_buffer2, read_callback2) = h.take_read();
    assert!(read_buffer2.fill(&second_frame));
    read_callback2(i32::try_from(second_frame.len()).unwrap_or(i32::MAX));

    let received = received.borrow();
    assert_eq!(received.len(), 2);
    assert_eq!(received[0], K_FIRST_PAYLOAD);
    assert_eq!(received[1], K_SECOND_PAYLOAD);
}

/// The option bits of the tests. The WebRTC values are not in this tree, so
/// these are other bits with the same meaning.
struct TestTcpOptions;

impl PacketSocketOptionValues for TestTcpOptions {
    const OPT_TLS: i32 = 1;
    const OPT_TLS_FAKE: i32 = 2;
    const OPT_TLS_INSECURE: i32 = 4;
    const OPT_STUN: i32 = 8;
}

/// The factory of the address tests. It counts the sockets it makes, which
/// must be none when an address is rejected before the socket is made.
#[derive(Default)]
struct CountingFactory {
    created: Cell<usize>,
}

impl TcpClientSocketFactory for CountingFactory {
    fn create(&self, _remote: IPEndPoint) -> Box<dyn BindableStreamSocket> {
        self.created.set(self.created.get() + 1);
        Box::new(FakeStream::new(Rc::new(RefCell::new(FakeState::default()))))
    }
}

#[test]
fn init_client_tcp_rejects_an_address_that_is_not_ip() {
    let queue = Rc::new(TaskQueue::default());
    let socket = StreamPacketSocket::new(queue);
    let factory = CountingFactory::default();
    let options = PacketSocketTcpOptions {
        opts: TestTcpOptions::OPT_STUN,
    };
    let ip_local = SocketAddress::new(IPAddress::from_ipv4(127, 0, 0, 1), 0);
    let ip_remote = SocketAddress::new(IPAddress::from_ipv4(127, 0, 0, 1), K_DEFAULT_PEER_PORT);
    let empty = SocketAddress::new(IPAddress::default(), 0);

    // An empty local address, an empty remote address, and both.
    assert!(!socket.init_client_tcp::<TestTcpOptions>(&factory, &empty, &ip_remote, &options));
    assert!(!socket.init_client_tcp::<TestTcpOptions>(&factory, &ip_local, &empty, &options));
    assert!(!socket.init_client_tcp::<TestTcpOptions>(&factory, &empty, &empty, &options));
    assert_eq!(factory.created.get(), 0);
    assert_eq!(socket.get_state(), State::Closed);
}

#[test]
fn sent_packet_send_time_is_read_from_the_clock() {
    let mut h = Harness::new();
    h.init_socket();
    h.stream.borrow_mut().writes.push_back(WriteStep::Echo);

    let before = SystemClock.now_ticks().since_origin().in_millis();
    assert_eq!(
        h.socket
            .send(K_TEST_DATA, AsyncSocketPacketOptions::default()),
        i64::try_from(K_TEST_DATA.len()).unwrap_or(i64::MAX)
    );
    let after = SystemClock.now_ticks().since_origin().in_millis();

    let sent = h.listener.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert!(before <= sent[0].send_time_ms);
    assert!(sent[0].send_time_ms <= after);
}

#[test]
fn received_packet_arrival_time_is_read_from_the_clock() {
    let frame = LengthPrefixedPacketProcessor
        .pack(K_FIRST_PAYLOAD)
        .expect("packs")
        .span()
        .to_vec();
    let mut h = Harness::new();
    {
        let mut stream = h.stream.borrow_mut();
        stream.peer = Some(default_peer());
        stream.reads.push_back(ReadStep::Sync(frame));
        stream.reads.push_back(ReadStep::Pending);
    }

    let before = SystemClock.now_ticks().since_origin().in_micros();
    assert!(h.init(Rc::new(LengthPrefixedPacketProcessor)));
    let after = SystemClock.now_ticks().since_origin().in_micros();

    let received = h.listener.received.borrow();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].payload, K_FIRST_PAYLOAD);
    assert!(before <= received[0].arrival_time_us);
    assert!(received[0].arrival_time_us <= after);
}

#[test]
fn send_returns_full_size_when_a_later_packet_closes_the_socket() {
    // The first packet is written and notified. A second packet is queued from
    // that notification, and it is written and notified too. Closing the socket
    // in the second notification leaves the first packet fully written, so its
    // `send()` returns its size, as the C++ `BytesRemaining() == 0` does.
    let mut h = Harness::new();
    h.init_socket();
    {
        let mut stream = h.stream.borrow_mut();
        stream.writes.push_back(WriteStep::Echo);
        stream.writes.push_back(WriteStep::Echo);
    }
    h.listener.set_on_sent(|socket, count| {
        if count == 1 {
            assert_eq!(
                socket.send(K_FOLLOW_UP_PACKET, AsyncSocketPacketOptions::default()),
                i64::try_from(K_FOLLOW_UP_PACKET.len()).unwrap_or(i64::MAX)
            );
        } else if count == 2 {
            assert_eq!(socket.close(), 0);
        }
    });

    assert_eq!(
        h.socket
            .send(K_FIRST_PACKET, AsyncSocketPacketOptions::default()),
        i64::try_from(K_FIRST_PACKET.len()).unwrap_or(i64::MAX)
    );
    assert_eq!(h.listener.sent_count(), 2);
    assert_eq!(h.socket.get_state(), State::Closed);
}
