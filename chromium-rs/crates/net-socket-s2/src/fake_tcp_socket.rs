// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A scripted [`TcpSocket`] for the tests of the client and server sockets. No
//! network is used. The test sets the results of the calls, and it completes
//! the pending operations itself. Each state logs the calls in order.
//!
//! Two states that are paired with [`connect_pair`] act as the two ends of a
//! loopback connection: the bytes that one side writes arrive in the read
//! buffer of the other.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::address_list::AddressList;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket_descriptor::SocketDescriptor;
use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
use net_socket_s1::socket_tag::SocketTag;

use crate::tcp_socket::{AcceptedTcpSocket, TcpAcceptCallback, TcpSocket, TcpSocketFactory};

/// The state of one fake socket, shared with the test that scripts it.
pub type SharedState = Rc<RefCell<FakeState>>;

/// What the test sets and reads on a fake socket.
#[derive(Default)]
pub struct FakeState {
    /// The calls, in order, as short strings.
    pub log: Vec<String>,
    /// Whether the socket is open.
    pub valid: bool,
    /// Whether the socket is connected: an open socket that is still connecting
    /// is not connected, as in the C++.
    pub connected: bool,
    /// The result of `bind`: `OK`, or an error code.
    pub bind_result: i32,
    /// The address of the last successful `bind`.
    pub bound: Option<IPEndPoint>,
    /// The peer address. `ipv4(2, 80)` if the test does not set it.
    pub peer: Option<IPEndPoint>,
    /// The results of the next connect calls. `ERR_IO_PENDING` keeps the
    /// callback, which the test runs with [`complete_connect`].
    pub connect_results: VecDeque<i32>,
    /// The endpoints of the connect calls, in order.
    pub connected_to: Vec<IPEndPoint>,
    pub pending_connect: Option<CompletionOnceCallback>,
    /// The results of the next read calls. When the list is empty, a read
    /// takes the bytes that the peer wrote, or fails.
    pub read_results: VecDeque<i32>,
    pub pending_read: Option<CompletionOnceCallback>,
    /// The results of the next write calls. When the list is empty, a write
    /// goes to the peer, or fails when there is none.
    pub write_results: VecDeque<i32>,
    pub pending_write: Option<CompletionOnceCallback>,
    /// The results of the next accept calls. When the list is empty, accept
    /// waits for [`complete_accept`].
    pub accept_results: VecDeque<Result<AcceptedTcpSocket, i32>>,
    pub pending_accept: Option<TcpAcceptCallback>,
    /// The bytes that the peer wrote, and that have not been read yet.
    pub inbox: VecDeque<u8>,
    /// The state that receives what this socket writes, if it is paired.
    pub peer_state: Option<SharedState>,
}

/// `127.0.0.<last_octet>` with the port.
pub fn ipv4(last_octet: u8, port: u16) -> IPEndPoint {
    IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, last_octet), port, None)
}

/// A new state, with no socket open.
pub fn new_state() -> SharedState {
    Rc::new(RefCell::new(FakeState::default()))
}

/// Makes the two states the ends of a loopback connection.
pub fn connect_pair(a: &SharedState, b: &SharedState) {
    a.borrow_mut().peer_state = Some(Rc::clone(b));
    b.borrow_mut().peer_state = Some(Rc::clone(a));
}

/// A socket that is open and connected to `peer`, as `accept` returns it. The
/// state is returned with it, so that a test can pair it.
pub fn accepted_socket(peer: IPEndPoint) -> (AcceptedTcpSocket, SharedState) {
    let state = new_state();
    {
        let mut s = state.borrow_mut();
        s.valid = true;
        s.connected = true;
        s.peer = Some(peer.clone());
    }
    let accepted = AcceptedTcpSocket {
        socket: boxed(&state),
        peer_address: peer,
    };
    (accepted, state)
}

/// A boxed fake socket on `state`, with no performance watcher.
pub fn boxed(state: &SharedState) -> Box<dyn TcpSocket> {
    Box::new(FakeSocket {
        state: Rc::clone(state),
        watcher: None,
    })
}

/// Runs the pending connect callback. The state is released first, since the
/// callback may call the socket. A successful connect makes the socket
/// connected before the callback runs, as the kernel does.
pub fn complete_connect(state: &SharedState, result: i32) {
    let callback = {
        let mut s = state.borrow_mut();
        if result == OK {
            s.connected = true;
        }
        s.pending_connect.take()
    };
    if let Some(callback) = callback {
        callback(result);
    }
}

/// Runs the pending read callback, as [`complete_connect`] does.
pub fn complete_read(state: &SharedState, result: i32) {
    let callback = state.borrow_mut().pending_read.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

/// Runs the pending accept callback with `result`.
pub fn complete_accept(state: &SharedState, result: Result<AcceptedTcpSocket, i32>) {
    let callback = state.borrow_mut().pending_accept.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

/// Makes the sockets that the factory creates. A performance watcher is kept
/// by the socket, as in the C++.
pub struct FakeFactory {
    pub state: SharedState,
}

impl TcpSocketFactory for FakeFactory {
    fn create(
        &self,
        socket_performance_watcher: Option<Box<dyn SocketPerformanceWatcher>>,
        _net_log: Option<&NetLog>,
        _source: &NetLogSource,
    ) -> Box<dyn TcpSocket> {
        Box::new(FakeSocket {
            state: Rc::clone(&self.state),
            watcher: socket_performance_watcher,
        })
    }
}

/// The fake socket. It holds the state that the test reads and sets.
pub struct FakeSocket {
    state: SharedState,
    watcher: Option<Box<dyn SocketPerformanceWatcher>>,
}

fn log(state: &SharedState, entry: String) {
    state.borrow_mut().log.push(entry);
}

impl TcpSocket for FakeSocket {
    fn net_log(&self) -> NetLogWithSource<'static> {
        NetLogWithSource::default()
    }

    fn adopt_unconnected_socket(&mut self, _socket: SocketDescriptor) -> Result<(), i32> {
        log(&self.state, "adopt".to_string());
        self.state.borrow_mut().valid = true;
        Ok(())
    }

    fn open(&mut self, _family: AddressFamily) -> Result<(), i32> {
        log(&self.state, "open".to_string());
        self.state.borrow_mut().valid = true;
        Ok(())
    }

    fn is_valid(&self) -> bool {
        self.state.borrow().valid
    }

    fn set_ipv6_only(&mut self, ipv6_only: bool) -> Result<(), i32> {
        log(&self.state, format!("ipv6_only={ipv6_only}"));
        Ok(())
    }

    fn set_default_options_for_server(&mut self) -> Result<(), i32> {
        log(&self.state, "options".to_string());
        Ok(())
    }

    fn set_default_options_for_client(&mut self) {
        log(&self.state, "client_options".to_string());
    }

    fn bind(&mut self, address: &IPEndPoint) -> Result<(), i32> {
        log(&self.state, format!("bind {}", address.port()));
        let code = self.state.borrow().bind_result;
        if code != OK {
            return Err(code);
        }
        self.state.borrow_mut().bound = Some(address.clone());
        Ok(())
    }

    fn bind_to_network(&mut self, _network: NetworkHandle) -> Result<(), i32> {
        Ok(())
    }

    fn listen(&mut self, backlog: i32) -> Result<(), i32> {
        log(&self.state, format!("listen={backlog}"));
        Ok(())
    }

    fn close(&mut self) {
        log(&self.state, "close".to_string());
        let mut s = self.state.borrow_mut();
        s.valid = false;
        s.connected = false;
        // A closed socket never runs its callbacks.
        s.pending_connect = None;
        s.pending_read = None;
        s.pending_write = None;
        s.pending_accept = None;
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(self
            .state
            .borrow()
            .bound
            .clone()
            .unwrap_or_else(|| ipv4(1, 0)))
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Ok(self
            .state
            .borrow()
            .peer
            .clone()
            .unwrap_or_else(|| ipv4(2, 80)))
    }

    fn connect(&mut self, endpoint: &IPEndPoint, callback: CompletionOnceCallback) -> i32 {
        log(&self.state, format!("connect {}", endpoint.port()));
        let mut s = self.state.borrow_mut();
        s.connected_to.push(endpoint.clone());
        let result = s.connect_results.pop_front().unwrap_or(ERR_FAILED);
        if result == ERR_IO_PENDING {
            s.pending_connect = Some(callback);
        } else if result == OK {
            s.connected = true;
        }
        result
    }

    fn is_connected(&self) -> bool {
        let s = self.state.borrow();
        s.valid && s.connected
    }

    fn is_connected_and_idle(&self) -> bool {
        self.is_connected()
    }

    fn set_keep_alive(&mut self, _enable: bool, _delay: i32) -> bool {
        true
    }

    fn set_no_delay(&mut self, _no_delay: bool) -> bool {
        true
    }

    fn socket_performance_watcher(&mut self) -> Option<&mut dyn SocketPerformanceWatcher> {
        self.watcher
            .as_deref_mut()
            .map(|watcher| watcher as &mut dyn SocketPerformanceWatcher)
    }

    fn start_logging_multiple_connect_attempts(&mut self, _addresses: &AddressList) {
        log(&self.state, "start_logging".to_string());
    }

    fn end_logging_multiple_connect_attempts(&mut self, result: i32) {
        log(&self.state, format!("end_logging {result}"));
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let scripted = self.state.borrow_mut().read_results.pop_front();
        if let Some(result) = scripted {
            if result == ERR_IO_PENDING {
                self.state.borrow_mut().pending_read = Some(callback);
            }
            return result;
        }
        // The bytes that the peer wrote. The buffer must accept them.
        let data: Vec<u8> = {
            let mut s = self.state.borrow_mut();
            let count = usize::try_from(buf_len).unwrap_or(0).min(s.inbox.len());
            s.inbox.drain(..count).collect()
        };
        if data.is_empty() || !buf.fill(&data) {
            return ERR_FAILED;
        }
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.read(buf, buf_len, callback)
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        self.state.borrow_mut().pending_read = None;
        OK
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let scripted = self.state.borrow_mut().write_results.pop_front();
        if let Some(result) = scripted {
            if result == ERR_IO_PENDING {
                self.state.borrow_mut().pending_write = Some(callback);
            }
            return result;
        }
        let Some(peer) = self.state.borrow().peer_state.clone() else {
            return ERR_FAILED;
        };
        let count = usize::try_from(buf_len).unwrap_or(0);
        let data = buf.first(count).to_vec();
        peer.borrow_mut().inbox.extend(data.iter().copied());
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn socket_descriptor_for_testing(&self) -> SocketDescriptor {
        -1
    }

    fn apply_socket_tag(&mut self, _tag: &SocketTag) {}

    fn accept(&mut self, callback: TcpAcceptCallback) -> Result<AcceptedTcpSocket, i32> {
        let next = self.state.borrow_mut().accept_results.pop_front();
        match next {
            Some(result) => result,
            None => {
                self.state.borrow_mut().pending_accept = Some(callback);
                Err(ERR_IO_PENDING)
            }
        }
    }

    fn detach_from_thread(&mut self) {}
}
