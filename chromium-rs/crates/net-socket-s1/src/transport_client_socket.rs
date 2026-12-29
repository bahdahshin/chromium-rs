// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/transport_client_socket.h` and
//! `net/socket/transport_client_socket.cc`.

use net_base_s2::ip_endpoint::IPEndPoint;

use crate::stream_socket::StreamSocket;

/// A TCP-style stream socket that can bind to a local address.
pub trait TransportClientSocket: StreamSocket {
    /// Binds the socket to `local_addr`. Returns a net error code.
    fn bind(&mut self, local_addr: &IPEndPoint) -> i32;

    /// Turns TCP_NODELAY on or off. Returns false when the socket does not
    /// support it, which is the default. The C++ logs `NOTIMPLEMENTED()` here.
    fn set_no_delay(&mut self, _no_delay: bool) -> bool {
        false
    }

    /// Turns TCP keep-alive on or off with the delay in seconds. Returns false
    /// when the socket does not support it, which is the default.
    fn set_keep_alive(&mut self, _enable: bool, _delay_secs: i32) -> bool {
        false
    }
}
