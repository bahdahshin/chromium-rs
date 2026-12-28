// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `net/socket/udp_socket.h`.
//!
//! That header is a `typedef` of `UDPSocketPosix` (`net/socket/udp_socket_posix.h`,
//! on Linux). That class has no crate in `INDEX.tsv`, so the trait
//! [`UdpSocket`] holds the calls that `UDPServerSocket` makes on it. The
//! caller supplies the implementation over the real socket API.

use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s1::diff_serv_code_point::DiffServCodePoint;

use crate::datagram_server_socket::RecvFromCallback;

/// `UDPSocketPosix(DatagramSocket::DEFAULT_BIND, net_log, source)`: makes the
/// platform UDP socket. The posix one is in no slice, so the caller supplies
/// it.
pub trait UdpSocketFactory {
    /// The socket that the factory makes.
    type Socket: UdpSocket;

    /// Creates a socket that binds with the default bind type.
    fn create_default_bind(&self, net_log: Option<&NetLog>, source: &NetLogSource) -> Self::Socket;
}

/// The part of `UDPSocketPosix` that `UDPServerSocket` uses. Its methods have
/// the same meaning as the ones of [`crate::datagram_server_socket::DatagramServerSocket`].
pub trait UdpSocket: DatagramSocket {
    /// Opens a socket of `address_family`.
    fn open(&mut self, address_family: AddressFamily) -> Result<(), i32>;

    /// Lets the socket share its local address with other processes.
    fn allow_address_reuse(&mut self) -> Result<(), i32>;

    /// Allows broadcast packets, or not.
    fn set_broadcast(&mut self, broadcast: bool) -> Result<(), i32>;

    /// Lets the socket share its local address for multicast.
    fn allow_address_sharing_for_multicast(&mut self) -> Result<(), i32>;

    /// Binds the socket to `address`.
    fn bind(&mut self, address: &IPEndPoint) -> Result<(), i32>;

    /// Reads a datagram. Same contract as
    /// [`crate::datagram_server_socket::DatagramServerSocket::recv_from`].
    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32>;

    /// Sends a datagram. Same contract as
    /// [`crate::datagram_server_socket::DatagramServerSocket::send_to`].
    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
    ) -> Result<i32, i32>;

    /// Sets the receive buffer size, in bytes.
    fn set_receive_buffer_size(&mut self, size: i32) -> Result<(), i32>;

    /// Sets the send buffer size, in bytes.
    fn set_send_buffer_size(&mut self, size: i32) -> Result<(), i32>;

    /// Joins a multicast group.
    fn join_group(&self, group_address: &IPAddress) -> Result<(), i32>;

    /// Leaves a multicast group.
    fn leave_group(&self, group_address: &IPAddress) -> Result<(), i32>;

    /// Sets the multicast interface. Index 0 means the default interface.
    fn set_multicast_interface(&mut self, interface_index: u32) -> Result<(), i32>;

    /// Sets the multicast time-to-live.
    fn set_multicast_time_to_live(&mut self, time_to_live: i32) -> Result<(), i32>;

    /// Sets the multicast loopback flag.
    fn set_multicast_loopback_mode(&mut self, loopback: bool) -> Result<(), i32>;

    /// Sets the Differentiated Services Code Point.
    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> Result<(), i32>;

    /// Resets the thread that the thread-safety checks use.
    fn detach_from_thread(&mut self);
}
