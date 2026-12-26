// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/datagram_client_socket.h`.
//!
//! The C++ `base::OnceCallback` is `Box<dyn FnOnce>`, and `base::expected` is
//! `Result`.

use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_errors::Error;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::io_buffer::IOBuffer;

use crate::datagram_socket::DatagramSocket;
use crate::socket::Socket;
use crate::socket_tag::SocketTag;

/// The metadata of one datagram read by [`DatagramClientSocket::read_multiple`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatagramMetadata {
    /// Offset of the datagram in the buffer.
    pub offset: usize,
    /// Length of the datagram.
    pub length: usize,
    /// The TOS byte of the datagram.
    pub tos: u8,
}

/// The metadata of several datagrams.
pub type DatagramsMetadata = Vec<DatagramMetadata>;

/// A connected or unconnected UDP socket.
pub trait DatagramClientSocket: DatagramSocket + Socket {
    /// Connects to `address`. Returns a net error code.
    fn connect(&mut self, address: &IPEndPoint) -> i32;

    /// Connects to `address` over `network`. Returns a net error code.
    fn connect_using_network(&mut self, network: NetworkHandle, address: &IPEndPoint) -> i32;

    /// Connects to `address` over the default network. Returns a net error code.
    fn connect_using_default_network(&mut self, address: &IPEndPoint) -> i32;

    /// Connects to `address` without blocking. Returns `ERR_IO_PENDING` when
    /// `callback` gets the result later.
    fn connect_async(&mut self, address: &IPEndPoint, callback: CompletionOnceCallback) -> i32;

    /// Like [`DatagramClientSocket::connect_async`], over `network`.
    fn connect_using_network_async(
        &mut self,
        network: NetworkHandle,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// Like [`DatagramClientSocket::connect_async`], over the default network.
    fn connect_using_default_network_async(
        &mut self,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// Returns the network the socket is bound to.
    fn get_bound_network(&self) -> NetworkHandle;

    /// Reads several datagrams into `buf`, which holds at most `buf_len` bytes,
    /// with messages of at most `max_message_size` bytes. `callback` gets the
    /// result when it is asynchronous.
    fn read_multiple(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: usize,
        max_message_size: usize,
        callback: Box<dyn FnOnce(Result<DatagramsMetadata, Error>)>,
    ) -> Result<DatagramsMetadata, Error>;

    /// Applies `tag` to this socket.
    fn apply_socket_tag(&mut self, tag: &SocketTag);

    /// Turns on a receive optimization. Does nothing by default.
    fn enable_recv_optimization(&mut self) {}

    /// Sets the multicast interface. Returns a net error code.
    fn set_multicast_interface(&mut self, interface_index: u32) -> i32;

    /// Sets the iOS network service type. Does nothing by default.
    fn set_ios_network_service_type(&mut self, _ios_network_service_type: i32) {}

    /// Registers the payload sent when the QUIC connection closes. Does nothing
    /// by default.
    fn register_quic_connection_close_payload(&mut self, _payload: &mut [u8]) {}

    /// Removes the registered QUIC close payload. Does nothing by default.
    fn unregister_quic_connection_close_payload(&mut self) {}

    /// Allows connects to emulated networks. Does nothing by default.
    fn allow_emulated_connect(&mut self, _allow: bool) {}
}
