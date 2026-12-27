// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/server_socket.h` and of the two functions of
//! `net/socket/server_socket.cc` that are not pure virtual.
//!
//! No crate has `server_socket.h` in `INDEX.tsv`, so the interface is the
//! trait here. The other functions are the default methods.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::ERR_ADDRESS_INVALID;
use net_socket_s1::stream_socket::StreamSocket;

/// A connection that a server socket accepted.
pub struct AcceptedSocket {
    /// The new connection.
    pub socket: Box<dyn StreamSocket>,
    /// The address of the peer.
    pub peer_address: IPEndPoint,
}

/// Completion callback of [`ServerSocket::accept`]. It gets the accepted
/// connection, or the net error.
pub type AcceptCallback = Box<dyn FnOnce(Result<AcceptedSocket, i32>)>;

/// A socket that listens for connections.
pub trait ServerSocket {
    /// Listens at `address`. `ipv6_only` is `None` when the C++ passes
    /// `std::nullopt`.
    fn listen(
        &mut self,
        address: &IPEndPoint,
        backlog: i32,
        ipv6_only: Option<bool>,
    ) -> Result<(), i32>;

    /// Listens at the IP literal `address_string` and `port`. Returns
    /// `ERR_ADDRESS_INVALID` if the literal is not an IP address.
    fn listen_with_address_and_port(
        &mut self,
        address_string: &str,
        port: u16,
        backlog: i32,
    ) -> Result<(), i32> {
        let ip_address = IPAddress::from_ip_literal(address_string).ok_or(ERR_ADDRESS_INVALID)?;
        self.listen(&IPEndPoint::new(ip_address, port, None), backlog, None)
    }

    /// Returns the address that the socket is bound to.
    fn get_local_address(&self) -> Result<IPEndPoint, i32>;

    /// Accepts a connection. Returns it at once, or `Err(ERR_IO_PENDING)` and
    /// later calls `callback` with the result.
    ///
    /// The C++ has two overloads. The one without a peer address output is
    /// this one: the peer address is always returned, and a caller that does
    /// not want it ignores it.
    fn accept(&mut self, callback: AcceptCallback) -> Result<AcceptedSocket, i32>;
}
