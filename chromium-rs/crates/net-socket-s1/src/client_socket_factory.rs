// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/client_socket_factory.h`.
//!
//! Three items are not here yet. `CreateTransportClientSocket` needs
//! `TCPClientSocket`, which is planned in `net-socket-s2`, and
//! `NetworkQualityEstimator`, which is in `net-nqe-s2`, a crate that depends on
//! this one. `CreateSSLClientSocket` is not in the trait, because adding a
//! required method would break two implementors. The work it does is
//! `SSLClientContext::create_ssl_client_socket` in `ssl_client_socket`.
//! `GetDefaultFactory` needs `DefaultClientSocketFactory`, which needs the same
//! TCP socket and `UDPClientSocket`, which has no crate.

use net_base_s3::network_handle::NetworkHandle;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;

use crate::datagram_client_socket::DatagramClientSocket;
use crate::datagram_socket::BindType;

/// Creates the sockets that the network stack uses.
pub trait ClientSocketFactory {
    /// Creates a UDP socket that binds with `bind_type`, on `target_network`.
    fn create_datagram_client_socket(
        &self,
        bind_type: BindType,
        target_network: NetworkHandle,
        net_log: Option<&NetLog>,
        source: &NetLogSource,
    ) -> Box<dyn DatagramClientSocket>;
}
