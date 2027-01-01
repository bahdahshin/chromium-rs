// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `socket_bio_adapter.rs`, the port of
//! `net/socket/socket_bio_adapter_unittest.cc`.
//!
//! The socket is a fake that runs the scripted events of the C++
//! `SequencedSocketData` (synchronous and asynchronous results, pauses that
//! `resume` continues, and writes that are matched by prefix), and the socket
//! calls of `MockTCPClientSocket`. Posted steps run on a [`TaskQueue`], which
//! plays the role of `base::RunLoop().RunUntilIdle()`.
//!
//! The BIO errors are on a fake OpenSSL error queue, and `map_open_ssl_error`
//! reads them back, as `MapOpenSSLError` does.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    Error, ERR_CONNECTION_CLOSED, ERR_CONNECTION_RESET, ERR_IO_PENDING,
    ERR_READ_IF_READY_NOT_IMPLEMENTED, ERR_UNEXPECTED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_cert_s4::openssl_ssl_util::{
    map_open_ssl_error, OpenSslErrorQueue, SslErrorCodes, SslErrorReason, ERR_LIB_OFFSET,
    ERR_REASON_MASK, SSL_ERROR_SSL,
};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

use crate::socket_bio_adapter::{BioError, SocketBIOAdapter, SocketBioDelegate, SocketBioHandle};

/// The `ERR_IO_PENDING` of a scripted event that pauses, or that completes
/// later. The same value as the C++ `MockRead(ASYNC, ERR_IO_PENDING, n)`.
const PENDING: i32 = ERR_IO_PENDING;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Sync,
    Async,
}

/// One scripted read or write: the sequence number, the mode, the result, and
/// the data (empty for an error, an EOF or a pause).
///
/// A read with data has `result` equal to the length, as the C++ `MockRead` does.
/// A write with data has `result` equal to `OK`.
#[derive(Clone, Debug)]
struct Ev {
    mode: Mode,
    seq: u32,
    result: i32,
    data: Vec<u8>,
}

fn read_data(mode: Mode, data: &str, seq: u32) -> Ev {
    Ev {
        mode,
        seq,
        result: i32::try_from(data.len()).unwrap_or(i32::MAX),
        data: data.as_bytes().to_vec(),
    }
}

fn read_result(mode: Mode, result: i32, seq: u32) -> Ev {
    Ev {
        mode,
        seq,
        result,
        data: Vec::new(),
    }
}

fn write_data(mode: Mode, data: &str, seq: u32) -> Ev {
    Ev {
        mode,
        seq,
        result: OK,
        data: data.as_bytes().to_vec(),
    }
}

fn write_result(mode: Mode, result: i32, seq: u32) -> Ev {
    Ev {
        mode,
        seq,
        result,
        data: Vec::new(),
    }
}

/// The result that a write of `ev` gives: its length, or its error.
fn write_rv(ev: &Ev) -> i32 {
    if ev.result == OK {
        i32::try_from(ev.data.len()).unwrap_or(i32::MAX)
    } else {
        ev.result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IoState {
    Idle,
    Pending,
    Paused,
    Completing,
}

/// A read that is waiting for its result.
struct PendingRead {
    callback: CompletionOnceCallback,
    buf: Rc<dyn IOBuffer>,
    len: i32,
    ready: bool,
}

/// The fake socket: `SequencedSocketData` and `MockTCPClientSocket` in one.
struct FakeSocket {
    base: SocketBase,
    net_log: NetLogWithSource<'static>,
    tasks: TaskQueue,
    me: Weak<RefCell<FakeSocket>>,

    // The script, as SequencedSocketData keeps it.
    reads: VecDeque<Ev>,
    writes: VecDeque<Ev>,
    sequence_number: u32,
    read_state: IoState,
    write_state: IoState,

    // The socket, as MockTCPClientSocket keeps it.
    connected: bool,
    enable_read_if_ready: bool,
    need_read_data: bool,
    read_data: Ev,
    read_offset: usize,
    pending_read: Option<PendingRead>,
    pending_write: Option<CompletionOnceCallback>,
}

type SharedSocket = Rc<RefCell<FakeSocket>>;

impl FakeSocket {
    fn new(
        tasks: &TaskQueue,
        reads: Vec<Ev>,
        writes: Vec<Ev>,
        enable_read_if_ready: bool,
    ) -> SharedSocket {
        Rc::new_cyclic(|me| {
            RefCell::new(FakeSocket {
                base: SocketBase::new(),
                net_log: NetLogWithSource::default(),
                tasks: tasks.clone(),
                me: me.clone(),
                reads: reads.into(),
                writes: writes.into(),
                sequence_number: 0,
                read_state: IoState::Idle,
                write_state: IoState::Idle,
                connected: false,
                enable_read_if_ready,
                need_read_data: true,
                read_data: read_result(Mode::Sync, OK, 0),
                read_offset: 0,
                pending_read: None,
                pending_write: None,
            })
        })
    }

    fn is_paused(&self) -> bool {
        self.write_state == IoState::Paused || self.read_state == IoState::Paused
    }

    /// `SequencedSocketData::PeekRealWrite`: the next write that is not a pause.
    fn peek_real_write(&self) -> Option<&Ev> {
        self.writes.iter().find(|w| w.result != PENDING)
    }

    /// `SequencedSocketData::MaybePostReadCompleteTask`.
    fn maybe_post_read_complete(&mut self) {
        if self.read_state != IoState::Pending {
            return;
        }
        let Some(next) = self.reads.front() else {
            return;
        };
        if next.seq != self.sequence_number {
            return;
        }
        // If the result is ERR_IO_PENDING, then pause.
        if next.result == PENDING {
            self.read_state = IoState::Paused;
            return;
        }
        self.read_state = IoState::Completing;
        let me = self.me.clone();
        self.tasks.post(move || {
            if let Some(this) = me.upgrade() {
                FakeSocket::complete_read(&this);
            }
        });
    }

    /// `SequencedSocketData::MaybePostWriteCompleteTask`.
    fn maybe_post_write_complete(&mut self) {
        if self.write_state != IoState::Pending {
            return;
        }
        let Some(next) = self.writes.front() else {
            return;
        };
        if next.seq != self.sequence_number {
            return;
        }
        // If the result is ERR_IO_PENDING, then pause.
        if next.result == PENDING {
            self.write_state = IoState::Paused;
            return;
        }
        self.write_state = IoState::Completing;
        let me = self.me.clone();
        self.tasks.post(move || {
            if let Some(this) = me.upgrade() {
                FakeSocket::complete_write(&this);
            }
        });
    }

    /// `SequencedSocketData::OnRead`. Returns the next result. A `PENDING`
    /// result means the read waits.
    fn on_read(&mut self) -> Ev {
        assert_eq!(self.read_state, IoState::Idle);
        let Some(next) = self.reads.front().cloned() else {
            panic!("the application read, but there is no read data left");
        };
        assert!(next.seq >= self.sequence_number);

        if next.seq <= self.sequence_number {
            if next.mode == Mode::Sync {
                self.reads.pop_front();
                self.sequence_number += 1;
                self.maybe_post_write_complete();
                return next;
            }
            // If the result is ERR_IO_PENDING, then pause.
            if next.result == PENDING {
                self.read_state = IoState::Paused;
                return read_result(Mode::Sync, PENDING, 0);
            }
            let me = self.me.clone();
            self.tasks.post(move || {
                if let Some(this) = me.upgrade() {
                    FakeSocket::complete_read(&this);
                }
            });
            assert_ne!(self.write_state, IoState::Completing);
            self.read_state = IoState::Completing;
        } else if next.mode == Mode::Sync {
            // The C++ reports this as a failure: synchronous IO while stopped.
            return read_result(Mode::Sync, ERR_UNEXPECTED, 0);
        } else {
            self.read_state = IoState::Pending;
        }
        read_result(Mode::Sync, PENDING, 0)
    }

    /// `SequencedSocketData::OnWrite`. Returns the result of the write, which is
    /// `PENDING` when the write completes later.
    fn on_write(&mut self, data: &[u8]) -> i32 {
        assert_eq!(self.write_state, IoState::Idle);
        assert!(
            self.peek_real_write().is_some() || !self.writes.is_empty(),
            "no more mock data to match write"
        );
        let Some(next) = self.writes.front().cloned() else {
            return ERR_UNEXPECTED;
        };
        assert!(next.seq >= self.sequence_number);

        // The data must match the next write that has data. A write may be
        // shorter than the data written (a partial write).
        if let Some(expected) = self.peek_real_write() {
            if !expected.data.is_empty() {
                let actual = data.get(..expected.data.len()).unwrap_or(data);
                if actual != expected.data.as_slice() {
                    return ERR_UNEXPECTED;
                }
            }
        }

        if next.seq <= self.sequence_number {
            if next.mode == Mode::Sync {
                self.writes.pop_front();
                self.sequence_number += 1;
                self.maybe_post_read_complete();
                return write_rv(&next);
            }
            // If the result is ERR_IO_PENDING, then pause.
            if next.result == PENDING {
                self.write_state = IoState::Paused;
                return PENDING;
            }
            let me = self.me.clone();
            self.tasks.post(move || {
                if let Some(this) = me.upgrade() {
                    FakeSocket::complete_write(&this);
                }
            });
            assert_ne!(self.read_state, IoState::Completing);
            self.write_state = IoState::Completing;
        } else if next.mode == Mode::Sync {
            return ERR_UNEXPECTED;
        } else {
            self.write_state = IoState::Pending;
        }
        self.maybe_post_read_complete();
        PENDING
    }

    /// `SequencedSocketData::OnReadComplete`, run as a posted step.
    fn complete_read(this: &SharedSocket) {
        let data = {
            let mut s = this.borrow_mut();
            assert_eq!(s.read_state, IoState::Completing);
            let data = s.reads.pop_front();
            let Some(data) = data else {
                return;
            };
            s.sequence_number += 1;
            s.read_state = IoState::Idle;
            s.maybe_post_write_complete();
            data
        };
        // The socket's part runs with no borrow held.
        FakeSocket::socket_on_read_complete(this, data);
    }

    /// `SequencedSocketData::OnWriteComplete`, run as a posted step.
    fn complete_write(this: &SharedSocket) {
        let rv = {
            let mut s = this.borrow_mut();
            assert_eq!(s.write_state, IoState::Completing);
            let Some(data) = s.writes.pop_front() else {
                return;
            };
            s.sequence_number += 1;
            s.write_state = IoState::Idle;
            let rv = write_rv(&data);
            s.maybe_post_read_complete();
            rv
        };
        FakeSocket::socket_on_write_complete(this, rv);
    }

    /// `MockTCPClientSocket::OnReadComplete`.
    fn socket_on_read_complete(this: &SharedSocket, data: Ev) {
        let (pending, result) = {
            let mut s = this.borrow_mut();
            let Some(pending) = s.pending_read.take() else {
                return;
            };
            s.read_data = data;
            s.need_read_data = false;
            let result = if pending.ready {
                // The data is read later, by read_if_ready.
                if s.read_data.result > 0 {
                    OK
                } else {
                    s.read_data.result
                }
            } else {
                s.deliver(&pending.buf, pending.len)
            };
            (pending, result)
        };
        (pending.callback)(result);
    }

    /// `MockTCPClientSocket::OnWriteComplete`.
    fn socket_on_write_complete(this: &SharedSocket, rv: i32) {
        let callback = this.borrow_mut().pending_write.take();
        if let Some(callback) = callback {
            callback(rv);
        }
    }

    /// Copies the next bytes of the current read into `buf`, as
    /// `MockTCPClientSocket::ReadImpl` does. Returns the count, or the result.
    fn deliver(&mut self, buf: &Rc<dyn IOBuffer>, buf_len: i32) -> i32 {
        if self.read_data.data.is_empty() {
            // An error or an end of file.
            return self.read_data.result;
        }
        let total = self.read_data.data.len();
        let remaining = total.saturating_sub(self.read_offset);
        if remaining == 0 {
            return 0;
        }
        let count = usize::try_from(buf_len).unwrap_or(0).min(remaining);
        let start = self.read_offset;
        let chunk = self
            .read_data
            .data
            .get(start..start + count)
            .unwrap_or_default()
            .to_vec();
        buf.fill(&chunk);
        self.read_offset += count;
        if self.read_offset == total {
            self.need_read_data = true;
            self.read_offset = 0;
        }
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    /// The read path shared by `Read` and `ReadIfReady`.
    fn read_impl(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        ready: bool,
    ) -> i32 {
        assert!(self.connected, "read before connect");
        if self.need_read_data {
            let ev = self.on_read();
            if ev.result == PENDING {
                self.pending_read = Some(PendingRead {
                    callback,
                    buf,
                    len: buf_len,
                    ready,
                });
                return PENDING;
            }
            self.read_data = ev;
            self.need_read_data = false;
        }
        self.deliver(&buf, buf_len)
    }
}

impl FakeSocket {
    /// `SequencedSocketData::Resume`, with the `MockTCPClientSocket` part.
    fn resume(this: &SharedSocket) {
        enum Next {
            Nothing,
            Write,
            Read,
        }
        let next = {
            let mut s = this.borrow_mut();
            assert!(s.is_paused(), "unable to resume when not paused");
            s.sequence_number += 1;
            if s.read_state == IoState::Paused {
                s.read_state = IoState::Pending;
                s.reads.pop_front();
            } else {
                s.write_state = IoState::Pending;
                s.writes.pop_front();
            }

            let write_due = s.writes.front().is_some_and(|w| w.seq == s.sequence_number);
            if write_due {
                // The next event has not started yet, so it runs now.
                if s.write_state != IoState::Pending {
                    Next::Nothing
                } else {
                    s.write_state = IoState::Completing;
                    Next::Write
                }
            } else {
                assert!(!s.reads.is_empty(), "no read data left to resume");
                if s.read_state != IoState::Pending {
                    Next::Nothing
                } else {
                    s.read_state = IoState::Completing;
                    Next::Read
                }
            }
        };
        match next {
            Next::Nothing => {}
            Next::Write => FakeSocket::complete_write(this),
            Next::Read => FakeSocket::complete_read(this),
        }
    }
}

impl Socket for FakeSocket {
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
        self.read_impl(buf, buf_len, callback, false)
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
        self.read_impl(buf, buf_len, callback, true)
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        assert!(self.connected, "write before connect");
        let len = usize::try_from(buf_len).unwrap_or(0);
        let span = buf.span();
        let data = span.get(..len).unwrap_or(span).to_vec();
        let rv = self.on_write(&data);
        if rv == PENDING {
            self.pending_write = Some(callback);
        }
        rv
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }
}

impl StreamSocket for FakeSocket {
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    fn connect(&mut self, _callback: CompletionOnceCallback) -> i32 {
        self.connected = true;
        OK
    }

    fn disconnect(&mut self) {
        self.connected = false;
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    fn is_connected_and_idle(&self) -> bool {
        self.connected
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_UNEXPECTED)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_UNEXPECTED)
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        true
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

    fn apply_socket_tag(&mut self, _tag: &net_socket_s1::socket_tag::SocketTag) {}
}

/// The fake OpenSSL error queue. Library numbers are allocated from 1, as the
/// first number that the process gives.
#[derive(Default)]
struct ErrQueue {
    errors: RefCell<VecDeque<(u32, String, i32)>>,
    next_library: Cell<i32>,
}

impl OpenSslErrorQueue for ErrQueue {
    fn get_next_error_library(&self) -> i32 {
        let lib = self.next_library.get() + 1;
        self.next_library.set(lib);
        lib
    }

    fn put_error(&self, lib: i32, reason: i32, file: &str, line: i32) {
        let packed = ((lib as u32) << ERR_LIB_OFFSET) | (reason as u32 & ERR_REASON_MASK);
        self.errors
            .borrow_mut()
            .push_back((packed, file.to_owned(), line));
    }

    fn peek_error(&self) -> u32 {
        self.errors.borrow().front().map_or(0, |e| e.0)
    }

    fn get_error_line(&self) -> (u32, Option<String>, i32) {
        match self.errors.borrow_mut().pop_front() {
            Some((packed, file, line)) => (packed, Some(file), line),
            None => (0, None, 0),
        }
    }
}

/// The SSL library of the fake queue. Every reason is `Other`.
struct FakeSslCodes;

impl SslErrorCodes for FakeSslCodes {
    fn lib_ssl(&self) -> i32 {
        2
    }

    fn classify_ssl_reason(&self, _reason: i32) -> SslErrorReason {
        SslErrorReason::Other
    }
}

/// `MapOpenSSLError(SSL_ERROR_SSL, tracer)`.
fn map_error(queue: &ErrQueue) -> Error {
    map_open_ssl_error(queue, &FakeSslCodes, SSL_ERROR_SSL)
}

/// The delegate of the tests. `reset_on_write_ready` is the C++ `unique_ptr`
/// that `OnWriteReady` resets.
#[derive(Default)]
struct Fixture {
    expect_read_ready: Cell<bool>,
    expect_write_ready: Cell<bool>,
    reset_on_write_ready: RefCell<Option<Rc<RefCell<Option<SocketBIOAdapter>>>>>,
}

impl SocketBioDelegate for Fixture {
    fn on_read_ready(&self) {
        assert!(self.expect_read_ready.get(), "unexpected OnReadReady");
        self.expect_read_ready.set(false);
    }

    fn on_write_ready(&self) {
        assert!(self.expect_write_ready.get(), "unexpected OnWriteReady");
        self.expect_write_ready.set(false);
        let holder = self.reset_on_write_ready.borrow().clone();
        if let Some(holder) = holder {
            // Take the adapter out first, so that it is dropped with no borrow
            // of the holder held.
            let adapter = holder.borrow_mut().take();
            drop(adapter);
        }
    }
}

/// `MakeTestSocket`: a connected fake socket with the given script.
fn make_test_socket(
    tasks: &TaskQueue,
    reads: Vec<Ev>,
    writes: Vec<Ev>,
    read_if_ready_supported: bool,
) -> SharedSocket {
    let socket = FakeSocket::new(tasks, reads, writes, read_if_ready_supported);
    assert_eq!(OK, socket.borrow_mut().connect(Box::new(|_| {})));
    socket
}

fn make_adapter(
    tasks: &TaskQueue,
    socket: &SharedSocket,
    read_capacity: i32,
    write_capacity: i32,
    delegate: &Rc<Fixture>,
) -> SocketBIOAdapter {
    let dyn_socket: Rc<RefCell<dyn StreamSocket>> = socket.clone();
    // The weak reference follows the fixture, which the test keeps alive.
    let strong: Rc<dyn SocketBioDelegate> = delegate.clone();
    let weak_delegate: Weak<dyn SocketBioDelegate> = Rc::downgrade(&strong);
    SocketBIOAdapter::new(
        dyn_socket,
        read_capacity,
        write_capacity,
        weak_delegate,
        tasks.clone(),
    )
}

/// `ExpectReadError`.
fn expect_read_error(bio: &SocketBioHandle, queue: &ErrQueue, error: Error) {
    let mut buf = [0u8; 1];
    assert_eq!(bio.read(queue, &mut buf), Err(BioError::Failed));
    assert_eq!(map_error(queue), error);
    assert_eq!(bio.read(queue, &mut buf), Err(BioError::Failed));
    assert_eq!(map_error(queue), error);
}

/// `ExpectBlockingRead`.
fn expect_blocking_read(bio: &SocketBioHandle, queue: &ErrQueue, buf: &mut [u8]) {
    assert_eq!(bio.read(queue, buf), Err(BioError::RetryRead));
    assert_eq!(queue.peek_error(), 0);
    assert_eq!(bio.read(queue, buf), Err(BioError::RetryRead));
    assert_eq!(queue.peek_error(), 0);
}

/// `ExpectWriteError`.
fn expect_write_error(bio: &SocketBioHandle, queue: &ErrQueue, error: Error) {
    assert_eq!(bio.write(queue, b"?"), Err(BioError::Failed));
    assert_eq!(map_error(queue), error);
    assert_eq!(bio.write(queue, b"?"), Err(BioError::Failed));
    assert_eq!(map_error(queue), error);
}

/// `ExpectBlockingWrite`.
fn expect_blocking_write(bio: &SocketBioHandle, queue: &ErrQueue, data: &[u8]) {
    assert_eq!(bio.write(queue, data), Err(BioError::RetryWrite));
    assert_eq!(queue.peek_error(), 0);
    assert_eq!(bio.write(queue, data), Err(BioError::RetryWrite));
    assert_eq!(queue.peek_error(), 0);
}

/// `WaitForReadReady`.
fn wait_for_read_ready(fixture: &Fixture, tasks: &TaskQueue) {
    fixture.expect_read_ready.set(true);
    tasks.run_until_idle();
    assert!(!fixture.expect_read_ready.get());
}

/// `WaitForWriteReady`. `to_resume` is resumed first, if given.
fn wait_for_write_ready(fixture: &Fixture, tasks: &TaskQueue, to_resume: Option<&SharedSocket>) {
    fixture.expect_write_ready.set(true);
    if let Some(socket) = to_resume {
        FakeSocket::resume(socket);
    }
    tasks.run_until_idle();
    assert!(!fixture.expect_write_ready.get());
}

/// `WaitForBothReady`.
fn wait_for_both_ready(fixture: &Fixture, tasks: &TaskQueue) {
    fixture.expect_read_ready.set(true);
    fixture.expect_write_ready.set(true);
    tasks.run_until_idle();
    assert!(!fixture.expect_read_ready.get());
    assert!(!fixture.expect_write_ready.get());
}

fn fixture_and_queue() -> (TaskQueue, Rc<Fixture>, ErrQueue) {
    (
        TaskQueue::default(),
        Rc::new(Fixture::default()),
        ErrQueue::default(),
    )
}

fn read_sync(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![
        read_data(Mode::Sync, "hello", 0),
        read_data(Mode::Sync, "world", 1),
        read_result(Mode::Sync, ERR_CONNECTION_RESET, 2),
    ];
    let socket = make_test_socket(&tasks, reads, Vec::new(), ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();
    assert!(!adapter.has_pending_read_data());

    // Read the data synchronously. Although the buffer has room for both,
    // BIO_read only reports one socket-level read.
    let mut buf = [0u8; 10];
    assert_eq!(bio.read(&queue, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"hello");
    assert!(!adapter.has_pending_read_data());

    // Consume the next portion one byte at a time.
    assert_eq!(bio.read(&queue, &mut buf[..1]), Ok(1));
    assert_eq!(buf[0], b'w');
    assert!(adapter.has_pending_read_data());

    assert_eq!(bio.read(&queue, &mut buf[..1]), Ok(1));
    assert_eq!(buf[0], b'o');
    assert!(adapter.has_pending_read_data());

    // The remainder may be consumed in a single read.
    assert_eq!(bio.read(&queue, &mut buf), Ok(3));
    assert_eq!(&buf[..3], b"rld");
    assert!(!adapter.has_pending_read_data());

    // The error is available synchronously.
    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn read_async(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![
        read_data(Mode::Async, "hello", 0),
        read_data(Mode::Async, "world", 1),
        read_result(Mode::Async, ERR_CONNECTION_RESET, 2),
    ];
    let socket = make_test_socket(&tasks, reads, Vec::new(), ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();
    assert!(!adapter.has_pending_read_data());

    // Attempt to read data. It fails but schedules a read.
    let mut buf = [0u8; 10];
    expect_blocking_read(&bio, &queue, &mut buf);
    assert!(!adapter.has_pending_read_data());

    // After waiting, the data is available if read is used.
    wait_for_read_ready(&fixture, &tasks);
    assert_eq!(adapter.has_pending_read_data(), !ready);

    // The first read is now available synchronously.
    assert_eq!(bio.read(&queue, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"hello");
    assert!(!adapter.has_pending_read_data());

    // The adapter does not schedule another read until BIO_read is next called.
    tasks.run_until_idle();
    assert!(!adapter.has_pending_read_data());

    // This time, under-request the data. The adapter still reads the full
    // amount.
    expect_blocking_read(&bio, &queue, &mut buf[..1]);
    assert!(!adapter.has_pending_read_data());

    wait_for_read_ready(&fixture, &tasks);
    assert_eq!(adapter.has_pending_read_data(), !ready);

    // The next read is now available synchronously.
    assert_eq!(bio.read(&queue, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"world");
    assert!(!adapter.has_pending_read_data());

    // The error is not yet available.
    expect_blocking_read(&bio, &queue, &mut buf);
    wait_for_read_ready(&fixture, &tasks);

    // The error is now available synchronously.
    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn read_eof_sync(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Sync, 0, 0)];
    let socket = make_test_socket(&tasks, reads, Vec::new(), ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);

    // A synchronous end of file is mapped to ERR_CONNECTION_CLOSED.
    expect_read_error(&adapter.bio(), &queue, ERR_CONNECTION_CLOSED);
}

fn read_eof_async(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Async, 0, 0)];
    let socket = make_test_socket(&tasks, reads, Vec::new(), ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();

    // An asynchronous end of file is mapped to ERR_CONNECTION_CLOSED.
    let mut buf = [0u8; 1];
    expect_blocking_read(&bio, &queue, &mut buf);
    wait_for_read_ready(&fixture, &tasks);
    expect_read_error(&bio, &queue, ERR_CONNECTION_CLOSED);
}

fn write_sync(ready: bool) {
    let (tasks, _fixture, queue) = fixture_and_queue();
    let writes = vec![
        write_data(Mode::Sync, "hello", 0),
        write_data(Mode::Sync, "wor", 1),
        write_data(Mode::Sync, "ld", 2),
        write_data(Mode::Sync, "helloworld", 3),
        write_result(Mode::Sync, ERR_CONNECTION_RESET, 4),
    ];
    let socket = make_test_socket(&tasks, Vec::new(), writes, ready);
    let fixture = Rc::new(Fixture::default());
    let adapter = make_adapter(&tasks, &socket, 10, 10, &fixture);
    let bio = adapter.bio();

    // Data enters and leaves the buffer synchronously. The second write takes
    // several socket writes (events 1 and 2).
    assert_eq!(bio.write(&queue, b"hello"), Ok(5));
    assert_eq!(bio.write(&queue, b"world"), Ok(5));

    // A write larger than the buffer writes only part of the data (event 3).
    assert_eq!(bio.write(&queue, b"helloworldhelloworld"), Ok(10));

    // Writing "aaaaa" fails (event 4), but there is a write buffer, so the error
    // is delayed.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));

    // Once the error is registered, later writes fail.
    expect_write_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn write_async(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let writes = vec![
        write_data(Mode::Async, "aaa", 0),
        write_result(Mode::Async, PENDING, 1), // pause
        write_data(Mode::Async, "aabbbbb", 2),
        write_data(Mode::Async, "ccc", 3),
        write_data(Mode::Async, "ddd", 4),
        write_result(Mode::Async, PENDING, 5), // pause
        write_data(Mode::Async, "dd", 6),
        write_data(Mode::Sync, "e", 7),
        write_data(Mode::Sync, "e", 8),
        write_data(Mode::Async, "e", 9),
        write_data(Mode::Async, "ee", 10),
        write_result(Mode::Async, PENDING, 11), // pause
        write_data(Mode::Async, "eff", 12),
        write_data(Mode::Async, "ggggggg", 13),
        write_result(Mode::Async, ERR_CONNECTION_RESET, 14),
    ];
    let socket = make_test_socket(&tasks, Vec::new(), writes, ready);
    let adapter = make_adapter(&tasks, &socket, 10, 10, &fixture);
    let bio = adapter.bio();

    // Data that fits in the buffer is accepted synchronously, even if it is not
    // written synchronously.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));
    assert_eq!(bio.write(&queue, b"bbbbb"), Ok(5));

    // The buffer is full now, so the next write blocks.
    expect_blocking_write(&bio, &queue, b"zzzzz");

    // Let the first socket write complete (event 0) and pause (event 1).
    wait_for_write_ready(&fixture, &tasks, None);
    assert!(socket.borrow().is_paused());

    // The ring buffer now has 3 bytes of space with "aabbbbb" still to be
    // written. Writing 10 bytes takes 3.
    assert_eq!(bio.write(&queue, b"cccccccccc"), Ok(3));

    // Drain the buffer (events 2 and 3).
    wait_for_write_ready(&fixture, &tasks, Some(&socket));

    // The buffer is empty now. Write five bytes, flush three (event 4), and
    // pause (event 5). OnWriteReady is not signaled, since the buffer was not
    // full.
    assert_eq!(bio.write(&queue, b"ddddd"), Ok(5));
    tasks.run_until_idle();
    assert!(socket.borrow().is_paused());

    // The adapter keeps a ring buffer, so 6 bytes fit.
    assert_eq!(bio.write(&queue, b"eeeeee"), Ok(6));

    // The remaining space may be filled in.
    assert_eq!(bio.write(&queue, b"ffffffffff"), Ok(2));

    // Drain to the end of the ring buffer, so it wraps around (events 6 to 10),
    // and pause (event 11).
    wait_for_write_ready(&fixture, &tasks, Some(&socket));
    assert!(socket.borrow().is_paused());

    // The wrapped ring buffer may be appended to.
    assert_eq!(bio.write(&queue, b"gggggggggg"), Ok(7));

    // The buffer is full now, so the next write blocks.
    expect_blocking_write(&bio, &queue, b"zzzzz");

    // Drain the buffer (events 12 and 13).
    wait_for_write_ready(&fixture, &tasks, Some(&socket));

    // Write again so the write error can be discovered.
    assert_eq!(bio.write(&queue, b"hhhhh"), Ok(5));

    // Release the write error (event 14). From now on writes fail. The buffer
    // was not full, so OnWriteReady is not signaled.
    tasks.run_until_idle();
    expect_write_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn write_stops_read(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let writes = vec![write_result(Mode::Sync, ERR_CONNECTION_RESET, 0)];
    let socket = make_test_socket(&tasks, Vec::new(), writes, ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();

    // The write fails, but there is a write buffer, so the error is delayed.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));

    // The write error is surfaced by read. There are no reads in the script, so
    // no socket read may be attempted.
    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn sync_write_interrupts_read(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Sync, PENDING, 0)];
    let writes = vec![write_result(Mode::Sync, ERR_CONNECTION_RESET, 1)];
    let socket = make_test_socket(&tasks, reads, writes, ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();

    // Attempt to read from the transport. It blocks indefinitely.
    let mut buf = [0u8; 1];
    expect_blocking_read(&bio, &queue, &mut buf);

    // Schedule a socket write.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));

    // The write error triggers OnReadReady.
    wait_for_read_ready(&fixture, &tasks);

    // The write error is surfaced by read.
    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn async_write_interrupts_read(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Sync, PENDING, 0)];
    let writes = vec![write_result(Mode::Async, ERR_CONNECTION_RESET, 1)];
    let socket = make_test_socket(&tasks, reads, writes, ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);
    let bio = adapter.bio();

    let mut buf = [0u8; 1];
    expect_blocking_read(&bio, &queue, &mut buf);

    // Schedule a socket write.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));

    // The write error is signaled asynchronously and interrupts the read, so
    // OnReadReady is signaled. The write buffer was not full, so OnWriteReady
    // is not.
    wait_for_read_ready(&fixture, &tasks);

    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn async_write_interrupts_both(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Sync, PENDING, 0)];
    let writes = vec![write_result(Mode::Async, ERR_CONNECTION_RESET, 1)];
    let socket = make_test_socket(&tasks, reads, writes, ready);
    let adapter = make_adapter(&tasks, &socket, 5, 5, &fixture);
    let bio = adapter.bio();

    let mut buf = [0u8; 1];
    expect_blocking_read(&bio, &queue, &mut buf);

    // Schedule a socket write.
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));

    // The write error interrupts the read, so OnReadReady is signaled. The write
    // buffer was full, so OnWriteReady is signaled too.
    wait_for_both_ready(&fixture, &tasks);

    expect_read_error(&bio, &queue, ERR_CONNECTION_RESET);
}

fn delete_on_write_ready(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let reads = vec![read_result(Mode::Sync, PENDING, 0)];
    let writes = vec![write_result(Mode::Async, ERR_CONNECTION_RESET, 1)];
    let socket = make_test_socket(&tasks, reads, writes, ready);
    let adapter = make_adapter(&tasks, &socket, 5, 5, &fixture);
    let bio = adapter.bio();
    let holder = Rc::new(RefCell::new(Some(adapter)));
    *fixture.reset_on_write_ready.borrow_mut() = Some(Rc::clone(&holder));

    // Arrange for OnReadReady and OnWriteReady to be signaled by the write error.
    // OnWriteReady deletes the adapter first, so OnReadReady is not signaled.
    let mut buf = [0u8; 1];
    expect_blocking_read(&bio, &queue, &mut buf);
    assert_eq!(bio.write(&queue, b"aaaaa"), Ok(5));
    wait_for_write_ready(&fixture, &tasks, None);

    assert!(holder.borrow().is_none());
}

fn detached(ready: bool) {
    let (tasks, fixture, queue) = fixture_and_queue();
    let socket = make_test_socket(&tasks, Vec::new(), Vec::new(), ready);
    let adapter = make_adapter(&tasks, &socket, 100, 100, &fixture);

    // Retain another reference to the BIO.
    let bio = adapter.bio();
    // Release the adapter.
    drop(adapter);

    expect_read_error(&bio, &queue, ERR_UNEXPECTED);
    expect_write_error(&bio, &queue, ERR_UNEXPECTED);
}

#[test]
fn read_sync_with_read_if_ready() {
    read_sync(true);
}

#[test]
fn read_sync_without_read_if_ready() {
    read_sync(false);
}

#[test]
fn read_async_with_read_if_ready() {
    read_async(true);
}

#[test]
fn read_async_without_read_if_ready() {
    read_async(false);
}

#[test]
fn read_eof_sync_with_read_if_ready() {
    read_eof_sync(true);
}

#[test]
fn read_eof_sync_without_read_if_ready() {
    read_eof_sync(false);
}

#[test]
fn read_eof_async_with_read_if_ready() {
    read_eof_async(true);
}

#[test]
fn read_eof_async_without_read_if_ready() {
    read_eof_async(false);
}

#[test]
fn write_sync_with_read_if_ready() {
    write_sync(true);
}

#[test]
fn write_sync_without_read_if_ready() {
    write_sync(false);
}

#[test]
fn write_async_with_read_if_ready() {
    write_async(true);
}

#[test]
fn write_async_without_read_if_ready() {
    write_async(false);
}

#[test]
fn write_stops_read_with_read_if_ready() {
    write_stops_read(true);
}

#[test]
fn write_stops_read_without_read_if_ready() {
    write_stops_read(false);
}

#[test]
fn sync_write_interrupts_read_with_read_if_ready() {
    sync_write_interrupts_read(true);
}

#[test]
fn sync_write_interrupts_read_without_read_if_ready() {
    sync_write_interrupts_read(false);
}

#[test]
fn async_write_interrupts_read_with_read_if_ready() {
    async_write_interrupts_read(true);
}

#[test]
fn async_write_interrupts_read_without_read_if_ready() {
    async_write_interrupts_read(false);
}

#[test]
fn async_write_interrupts_both_with_read_if_ready() {
    async_write_interrupts_both(true);
}

#[test]
fn async_write_interrupts_both_without_read_if_ready() {
    async_write_interrupts_both(false);
}

#[test]
fn delete_on_write_ready_with_read_if_ready() {
    delete_on_write_ready(true);
}

#[test]
fn delete_on_write_ready_without_read_if_ready() {
    delete_on_write_ready(false);
}

#[test]
fn detached_with_read_if_ready() {
    detached(true);
}

#[test]
fn detached_without_read_if_ready() {
    detached(false);
}
