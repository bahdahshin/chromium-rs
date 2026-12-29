// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/stream_socket.h` and `net/socket/stream_socket.cc`.

use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_errors::OK;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_extras_s1::net_log_with_source::NetLogWithSource;

use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::ssl_info::SSLInfo;

use crate::socket::Socket;
use crate::socket_tag::SocketTag;

/// A callback that runs before each connect and returns a net error code.
pub type BeforeConnectCallback = Rc<dyn Fn() -> i32>;

/// A connected or connectable stream socket.
pub trait StreamSocket: Socket {
    /// Sets a callback that runs before each connect. The C++ base class has no
    /// behaviour for it and reaches `NOTREACHED()`, so every socket implements
    /// it here.
    fn set_before_connect_callback(&mut self, before_connect_callback: BeforeConnectCallback);

    /// Connects the socket. Returns `ERR_IO_PENDING` when `callback` gets the
    /// result later.
    fn connect(&mut self, callback: CompletionOnceCallback) -> i32;

    /// Finishes the handshake for a socket that is already connected. The base
    /// class returns `OK` and never calls `callback`.
    fn confirm_handshake(&mut self, _callback: CompletionOnceCallback) -> i32 {
        OK
    }

    /// Disconnects the socket.
    fn disconnect(&mut self);

    /// Returns true if the socket is connected.
    fn is_connected(&self) -> bool;

    /// Returns true if the socket is connected and has no pending data.
    fn is_connected_and_idle(&self) -> bool;

    /// Returns the remote address.
    fn get_peer_address(&self) -> Result<IPEndPoint, i32>;

    /// Returns the local address.
    fn get_local_address(&self) -> Result<IPEndPoint, i32>;

    /// Returns the NetLog of this socket.
    fn net_log(&self) -> &NetLogWithSource<'_>;

    /// Returns true if the socket has ever been used.
    fn was_ever_used(&self) -> bool;

    /// Returns the protocol negotiated on this socket.
    fn get_negotiated_protocol(&self) -> NextProto;

    /// Returns the application settings the peer sent, if any. The base class
    /// returns `None`.
    fn get_peer_application_settings(&self) -> Option<&str> {
        None
    }

    /// Returns the SSL state of this socket, or `None` if the socket has none.
    fn get_ssl_info(&self) -> Option<SSLInfo>;

    /// Returns what the server asked for when it asked for a client
    /// certificate. Only for a TLS socket whose `connect` gave
    /// `ERR_SSL_CLIENT_AUTH_CERT_NEEDED`. The base class reaches `NOTREACHED()`,
    /// so the default is `None`.
    fn get_ssl_cert_request_info(&self) -> Option<SSLCertRequestInfo> {
        None
    }

    /// Returns the number of bytes received so far.
    fn get_total_received_bytes(&self) -> i64;

    /// Applies `tag` to this socket.
    fn apply_socket_tag(&mut self, tag: &SocketTag);
}
