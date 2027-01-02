// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `websocket_stream_socket.rs`, the port of
//! `net/socket/websocket_stream_socket_unittest.cc`.
//!
//! The C++ test runs a mock TCP socket with `SequencedSocketData`, in mock
//! time. Here the mock socket connects as the C++ `MockConnect` does, and the
//! time of the endpoint lock is the [`TaskQueue`] clock.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s8::websocket_endpoint_lock_manager::{TaskRunner, WebSocketEndpointLockManager};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

use crate::websocket_stream_socket::WebSocketStreamSocket;

/// Whether the mock connect completes during the call, or later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IoMode {
    Sync,
    Async,
}

/// The cases of `kConnectTimingAndResults`.
const CONNECT_TIMING_AND_RESULTS: [(IoMode, i32); 4] = [
    (IoMode::Sync, net_base_s2::net_error_list::OK),
    (IoMode::Sync, ERR_FAILED),
    (IoMode::Async, net_base_s2::net_error_list::OK),
    (IoMode::Async, ERR_FAILED),
];

/// Runs `test` once for each case, as the C++ `TEST_P` does.
fn for_each_case(test: impl Fn(IoMode, i32)) {
    for (io_mode, connect_result) in CONNECT_TIMING_AND_RESULTS {
        test(io_mode, connect_result);
    }
}

/// The task runner of the endpoint lock, on the mock clock of the fixture.
struct QueueTaskRunner(Rc<TaskQueue>);

impl TaskRunner for QueueTaskRunner {
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        let _ = self.0.post_delayed(delay, task);
    }
}

/// The mock TCP socket. `MockConnect(io_mode, connect_result)`: a connect
/// returns the result at once, or posts it to the queue.
struct MockConnectSocket {
    base: SocketBase,
    queue: Rc<TaskQueue>,
    io_mode: IoMode,
    connect_result: i32,
    net_log: NetLogWithSource<'static>,
}

impl Socket for MockConnectSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    /// Not used by these tests.
    fn read(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_FAILED
    }

    /// Not used by these tests.
    fn write(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        ERR_FAILED
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        ERR_FAILED
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        ERR_FAILED
    }
}

impl StreamSocket for MockConnectSocket {
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        match self.io_mode {
            IoMode::Sync => self.connect_result,
            IoMode::Async => {
                let result = self.connect_result;
                let _ = self.queue.post(move || callback(result));
                ERR_IO_PENDING
            }
        }
    }

    fn disconnect(&mut self) {}

    fn is_connected(&self) -> bool {
        false
    }

    fn is_connected_and_idle(&self) -> bool {
        false
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_FAILED)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_FAILED)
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

/// The fixture: the lock manager, and the clock that runs its tasks.
struct Fixture {
    queue: Rc<TaskQueue>,
    lock_manager: WebSocketEndpointLockManager,
}

impl Fixture {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let runner: Rc<dyn TaskRunner> = Rc::new(QueueTaskRunner(Rc::clone(&queue)));
        let lock_manager = WebSocketEndpointLockManager::new(runner, true);
        Self {
            queue,
            lock_manager,
        }
    }

    fn localhost() -> IPEndPoint {
        IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None)
    }

    fn create_socket(&self, io_mode: IoMode, connect_result: i32) -> WebSocketStreamSocket {
        let tcp_socket = MockConnectSocket {
            base: SocketBase::default(),
            queue: Rc::clone(&self.queue),
            io_mode,
            connect_result,
            net_log: NetLogWithSource::default(),
        };
        WebSocketStreamSocket::new(
            &self.lock_manager,
            &Self::localhost(),
            Box::new(tcp_socket),
            &NetworkAnonymizationKey::default(),
            NetLogWithSource::default(),
        )
    }

    /// `FastForwardBy(base::Minutes(1))`, which is much longer than the unlock
    /// delay, then runs the tasks that are due.
    fn fast_forward_by_one_minute(&self) {
        self.queue.fast_forward_by(TimeDelta::from_secs(60));
        self.queue.run_until_idle();
    }
}

/// The result of a connect, recorded by its callback.
type Completion = Rc<Cell<Option<i32>>>;

fn recording(completion: &Completion) -> CompletionOnceCallback {
    let recorded = Rc::clone(completion);
    Box::new(move |result| recorded.set(Some(result)))
}

#[test]
fn one_socket() {
    for_each_case(|io_mode, connect_result| {
        let fixture = Fixture::new();
        assert!(fixture.lock_manager.is_empty());
        let mut socket = fixture.create_socket(io_mode, connect_result);
        let completion: Completion = Rc::new(Cell::new(None));
        match io_mode {
            IoMode::Sync => {
                assert_eq!(socket.connect(recording(&completion)), connect_result);
                assert!(!fixture.lock_manager.is_empty());
                assert_eq!(completion.get(), None);
            }
            IoMode::Async => {
                assert_eq!(socket.connect(recording(&completion)), ERR_IO_PENDING);
                // With one socket, even in the async case, the lock should be
                // obtained synchronously.
                assert!(!fixture.lock_manager.is_empty());
                fixture.queue.run_until_idle();
                assert_eq!(completion.get(), Some(connect_result));
            }
        }
    });
}

#[test]
fn two_sockets() {
    for_each_case(|io_mode, connect_result| {
        let fixture = Fixture::new();
        assert!(fixture.lock_manager.is_empty());

        let mut socket1 = fixture.create_socket(io_mode, connect_result);
        let completion1: Completion = Rc::new(Cell::new(None));
        match io_mode {
            IoMode::Sync => {
                assert_eq!(socket1.connect(recording(&completion1)), connect_result);
            }
            IoMode::Async => {
                assert_eq!(socket1.connect(recording(&completion1)), ERR_IO_PENDING);
                fixture.queue.run_until_idle();
                assert_eq!(completion1.get(), Some(connect_result));
            }
        }
        assert!(!fixture.lock_manager.is_empty());

        let mut socket2 = fixture.create_socket(io_mode, connect_result);
        let completion2: Completion = Rc::new(Cell::new(None));
        assert_eq!(socket2.connect(recording(&completion2)), ERR_IO_PENDING);

        // `socket1` should be preventing `socket2` from getting the lock.
        fixture.fast_forward_by_one_minute();
        assert_eq!(completion2.get(), None);
        // Lock should still be held.
        assert!(!fixture.lock_manager.is_empty());

        // Destroying the first socket should release the lock, albeit after
        // some delay.
        drop(socket1);
        fixture.fast_forward_by_one_minute();
        assert_eq!(completion2.get(), Some(connect_result));
        // The lock should still be held, by the second socket.
        assert!(!fixture.lock_manager.is_empty());
        drop(socket2);
    });
}
