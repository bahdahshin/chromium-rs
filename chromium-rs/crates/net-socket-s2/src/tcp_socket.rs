// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `net/socket/tcp_socket.h`.
//!
//! That header is a `typedef` of `TCPSocketPosix` (`net/socket/tcp_socket_posix.h`,
//! on Linux). That class has no crate in `INDEX.tsv`, so this trait holds the
//! calls that the server socket and the client socket make on it. An
//! implementation over the real socket API is supplied by the caller.

use std::rc::Rc;

use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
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

/// A TCP socket that was accepted from a listening socket.
pub struct AcceptedTcpSocket {
    /// The accepted socket.
    pub socket: Box<dyn TcpSocket>,
    /// The address of the peer.
    pub peer_address: IPEndPoint,
}

/// Completion callback of [`TcpSocket::accept`].
pub type TcpAcceptCallback = Box<dyn FnOnce(Result<AcceptedTcpSocket, i32>)>;

/// `TCPSocket::Create(socket_performance_watcher, net_log, source)`: makes the
/// platform TCP socket. The posix one is in no slice, so the caller supplies
/// it. The constructors of the client and server sockets that take a NetLog
/// call it.
pub trait TcpSocketFactory {
    /// Creates a socket that is not opened yet.
    fn create(
        &self,
        socket_performance_watcher: Option<Box<dyn SocketPerformanceWatcher>>,
        net_log: Option<&NetLog>,
        source: &NetLogSource,
    ) -> Box<dyn TcpSocket>;
}

/// The part of `TCPSocketPosix` that `TCPServerSocket` and `TCPClientSocket`
/// use. Calls that return `int` in C++ return a net error code here, and the
/// ones that are not errors return the plain value.
pub trait TcpSocket {
    /// The NetLog of the socket, with its source.
    fn net_log(&self) -> NetLogWithSource<'static>;

    /// Takes an opened socket that is not connected, which may be bound or
    /// listening already.
    fn adopt_unconnected_socket(&mut self, socket: SocketDescriptor) -> Result<(), i32>;

    /// Opens a socket of `family`.
    fn open(&mut self, family: AddressFamily) -> Result<(), i32>;

    /// Returns whether the socket descriptor is open.
    fn is_valid(&self) -> bool;

    /// Sets whether an IPv6 socket accepts IPv4 connections.
    fn set_ipv6_only(&mut self, ipv6_only: bool) -> Result<(), i32>;

    /// Sets the options that a listening socket needs.
    fn set_default_options_for_server(&mut self) -> Result<(), i32>;

    /// Sets the options that a client socket needs.
    fn set_default_options_for_client(&mut self);

    /// Binds to `address`.
    fn bind(&mut self, address: &IPEndPoint) -> Result<(), i32>;

    /// Binds the socket to `network`, so all its traffic uses that network.
    fn bind_to_network(&mut self, network: NetworkHandle) -> Result<(), i32>;

    /// Starts listening with a queue of `backlog` connections.
    fn listen(&mut self, backlog: i32) -> Result<(), i32>;

    /// Closes the socket.
    fn close(&mut self);

    /// Returns the local address.
    fn get_local_address(&self) -> Result<IPEndPoint, i32>;

    /// Returns the address of the peer.
    fn get_peer_address(&self) -> Result<IPEndPoint, i32>;

    /// Starts a connection to `endpoint`. Returns `ERR_IO_PENDING` and later
    /// calls `callback`, or the result at once.
    fn connect(&mut self, endpoint: &IPEndPoint, callback: CompletionOnceCallback) -> i32;

    /// Returns whether the socket is connected.
    fn is_connected(&self) -> bool;

    /// Returns whether the socket is connected and has no data to read.
    fn is_connected_and_idle(&self) -> bool;

    /// Turns the keep-alive option on or off with `delay` seconds. Returns
    /// whether the option was set.
    fn set_keep_alive(&mut self, enable: bool, delay: i32) -> bool;

    /// Turns TCP_NODELAY on or off. Returns whether the option was set.
    fn set_no_delay(&mut self, no_delay: bool) -> bool;

    /// The watcher that gets the round trip times, if there is one.
    fn socket_performance_watcher(&mut self) -> Option<&mut dyn SocketPerformanceWatcher>;

    /// Starts recording the attempts that a connect makes to `addresses`.
    fn start_logging_multiple_connect_attempts(&mut self, addresses: &AddressList);

    /// Ends the recording that
    /// [`TcpSocket::start_logging_multiple_connect_attempts`] started, with
    /// the result of the connect.
    fn end_logging_multiple_connect_attempts(&mut self, result: i32);

    /// Reads up to `buf_len` bytes into `buf`. Returns the number of bytes,
    /// or a negative net error, or `ERR_IO_PENDING` with `callback` later.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// Reads without blocking. See [`crate::tcp_socket::TcpSocket::read`].
    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// Cancels a pending `read_if_ready`.
    fn cancel_read_if_ready(&mut self) -> i32;

    /// Writes up to `buf_len` bytes from `buf`. Returns the number of bytes,
    /// or a negative net error, or `ERR_IO_PENDING` with `callback` later.
    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;

    /// Sets the receive buffer size. Returns a net error code.
    fn set_receive_buffer_size(&mut self, size: i32) -> i32;

    /// Sets the send buffer size. Returns a net error code.
    fn set_send_buffer_size(&mut self, size: i32) -> i32;

    /// Returns the socket descriptor, for tests. Does not release it.
    fn socket_descriptor_for_testing(&self) -> SocketDescriptor;

    /// Applies `tag` to the socket.
    fn apply_socket_tag(&mut self, tag: &SocketTag);

    /// Accepts a connection. Returns it at once, or `Err(ERR_IO_PENDING)` and
    /// later calls `callback`.
    fn accept(&mut self, callback: TcpAcceptCallback) -> Result<AcceptedTcpSocket, i32>;

    /// Resets the thread that the thread-safety checks use.
    fn detach_from_thread(&mut self);
}
