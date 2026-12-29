// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/datagram_server_socket.h`.
//!
//! Functions that return a net error code return `Result<(), i32>`, where the
//! `Err` holds the code. Functions with an output value return it in `Ok`.

use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s1::diff_serv_code_point::DiffServCodePoint;

/// Completion callback of [`DatagramServerSocket::recv_from`]. It gets the
/// number of bytes read and the sender address, or the net error.
pub type RecvFromCallback = Box<dyn FnOnce(Result<(i32, IPEndPoint), i32>)>;

/// A datagram socket that receives from many senders, as a server does.
pub trait DatagramServerSocket: DatagramSocket {
    /// Initializes this socket as a server socket listening at `address`.
    fn listen(&mut self, address: &IPEndPoint) -> Result<(), i32>;

    /// Reads from the socket and receives the sender address.
    ///
    /// `buf_len` is the most data to read. Returns the bytes read and the
    /// sender address. `Err(ERR_IO_PENDING)` means the result comes later
    /// through `callback`, and the caller keeps `buf` alive until then.
    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32>;

    /// Sends `buf_len` bytes of `buf` to `address`. Returns the number of
    /// bytes sent. `Err(ERR_IO_PENDING)` means `callback` gets the result
    /// later, and the caller keeps `buf` alive until then.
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

    /// Lets the socket share its local address with other processes. If
    /// several processes are bound to the same address, behaviour is
    /// undefined. Call before `listen`.
    fn allow_address_reuse(&mut self);

    /// Allows sending and receiving packets to and from broadcast addresses.
    /// Call before `listen`.
    fn allow_broadcast(&mut self);

    /// Lets the socket share its local address and receive the same multicast
    /// messages as other sockets that share it. Call before `listen`.
    fn allow_address_sharing_for_multicast(&mut self);

    /// Joins the multicast group `group_address`.
    fn join_group(&self, group_address: &IPAddress) -> Result<(), i32>;

    /// Leaves the multicast group `group_address`. A group that was not joined
    /// is ignored.
    fn leave_group(&self, group_address: &IPAddress) -> Result<(), i32>;

    /// Sets the interface for multicast. Index 0 means the default interface.
    /// Call before bind.
    fn set_multicast_interface(&mut self, interface_index: u32) -> Result<(), i32>;

    /// Sets the time-to-live of multicast packets, 0 to 255. The default is 1.
    /// Call before bind.
    fn set_multicast_time_to_live(&mut self, time_to_live: i32) -> Result<(), i32>;

    /// Sets whether the host receives its own multicast packets. The default
    /// is true. Call before bind.
    fn set_multicast_loopback_mode(&mut self, loopback: bool) -> Result<(), i32>;

    /// Sets the Differentiated Services Code Point. May do nothing on some
    /// platforms.
    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> Result<(), i32>;

    /// Resets the thread that the thread-safety checks use.
    fn detach_from_thread(&mut self);
}
