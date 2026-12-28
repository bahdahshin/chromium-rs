// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/udp_server_socket.{h,cc}`, for Linux and ChromeOS.
//!
//! The C++ constructor builds its `UDPSocket` with `DatagramSocket::DEFAULT_BIND`,
//! the net log and the source. Here the caller builds the inner socket, which
//! must have been made with the default bind type.

use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s1::diff_serv_code_point::{DiffServCodePoint, DscpAndEcn, EcnCodePoint};

use crate::datagram_server_socket::{DatagramServerSocket, RecvFromCallback};
use crate::udp_socket::{UdpSocket, UdpSocketFactory};

/// A UDP socket that receives from many senders.
pub struct UDPServerSocket<S: UdpSocket> {
    socket: S,
    allow_address_reuse: bool,
    allow_broadcast: bool,
    allow_address_sharing_for_multicast: bool,
}

impl<S: UdpSocket> UDPServerSocket<S> {
    /// Wraps `socket`, which must have been made with the default bind type.
    pub fn new(socket: S) -> Self {
        UDPServerSocket {
            socket,
            allow_address_reuse: false,
            allow_broadcast: false,
            allow_address_sharing_for_multicast: false,
        }
    }

    /// `UDPServerSocket(net_log, source)`: the inner socket is made by
    /// `factory` with the default bind type.
    pub fn with_socket_factory<F: UdpSocketFactory<Socket = S>>(
        factory: &F,
        net_log: Option<&NetLog>,
        source: &NetLogSource,
    ) -> Self {
        Self::new(factory.create_default_bind(net_log, source))
    }
}

impl<S: UdpSocket> DatagramSocket for UDPServerSocket<S> {
    fn close(&mut self) {
        self.socket.close();
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.socket.get_peer_address()
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.socket.get_local_address()
    }

    /// The C++ calls `UseNonBlockingIO` only on Windows. On Linux this does
    /// nothing.
    fn use_non_blocking_io(&mut self) {}

    fn set_do_not_fragment(&mut self) -> Result<(), i32> {
        self.socket.set_do_not_fragment()
    }

    fn set_recv_tos(&mut self) -> Result<(), i32> {
        self.socket.set_recv_tos()
    }

    fn set_tos(&mut self, dscp: DiffServCodePoint, ecn: EcnCodePoint) -> Result<(), i32> {
        self.socket.set_tos(dscp, ecn)
    }

    fn set_msg_confirm(&mut self, confirm: bool) {
        self.socket.set_msg_confirm(confirm);
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        self.socket.net_log()
    }

    fn get_last_tos(&self) -> DscpAndEcn {
        self.socket.get_last_tos()
    }
}

impl<S: UdpSocket> DatagramServerSocket for UDPServerSocket<S> {
    /// Opens and binds the socket. The options set before the call (address
    /// reuse, broadcast and multicast sharing) are applied first. Each
    /// failure closes the socket, except the bind, as in the C++.
    fn listen(&mut self, address: &IPEndPoint) -> Result<(), i32> {
        self.socket.open(address.get_family())?;

        if self.allow_address_reuse {
            if let Err(rv) = self.socket.allow_address_reuse() {
                self.socket.close();
                return Err(rv);
            }
        }
        if self.allow_broadcast {
            if let Err(rv) = self.socket.set_broadcast(true) {
                self.socket.close();
                return Err(rv);
            }
        }
        if self.allow_address_sharing_for_multicast {
            if let Err(rv) = self.socket.allow_address_sharing_for_multicast() {
                self.socket.close();
                return Err(rv);
            }
        }
        self.socket.bind(address)
    }

    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        self.socket.recv_from(buf, buf_len, callback)
    }

    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
    ) -> Result<i32, i32> {
        self.socket.send_to(buf, buf_len, address, callback)
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> Result<(), i32> {
        self.socket.set_receive_buffer_size(size)
    }

    fn set_send_buffer_size(&mut self, size: i32) -> Result<(), i32> {
        self.socket.set_send_buffer_size(size)
    }

    fn allow_address_reuse(&mut self) {
        self.allow_address_reuse = true;
    }

    fn allow_broadcast(&mut self) {
        self.allow_broadcast = true;
    }

    fn allow_address_sharing_for_multicast(&mut self) {
        self.allow_address_sharing_for_multicast = true;
    }

    fn join_group(&self, group_address: &IPAddress) -> Result<(), i32> {
        self.socket.join_group(group_address)
    }

    fn leave_group(&self, group_address: &IPAddress) -> Result<(), i32> {
        self.socket.leave_group(group_address)
    }

    fn set_multicast_interface(&mut self, interface_index: u32) -> Result<(), i32> {
        self.socket.set_multicast_interface(interface_index)
    }

    fn set_multicast_time_to_live(&mut self, time_to_live: i32) -> Result<(), i32> {
        self.socket.set_multicast_time_to_live(time_to_live)
    }

    fn set_multicast_loopback_mode(&mut self, loopback: bool) -> Result<(), i32> {
        self.socket.set_multicast_loopback_mode(loopback)
    }

    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> Result<(), i32> {
        self.socket.set_diff_serv_code_point(dscp)
    }

    fn detach_from_thread(&mut self) {
        self.socket.detach_from_thread();
    }
}
