// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/p2p_socket_client_delegate.h`.
//! It has no code of its own, so this is the interface only.

use chromium_base::time::TimeTicks;
use chromium_mojom::services::network::public::mojom::p2p::P2PSendPacketMetrics;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `sharing::P2PSocketClientDelegate`.
pub trait P2PSocketClientDelegate {
    /// Called after the socket has been opened, with the local endpoint address.
    /// With several interfaces, the local address is not reliable.
    fn on_open(&self, local_address: &IPEndPoint, remote_address: &IPEndPoint);

    /// Called once for each send, after the send is complete.
    fn on_send_complete(&self, send_metrics: &P2PSendPacketMetrics);

    /// Called if a non-retryable error occurs.
    fn on_error(&self);

    /// Called when data is received on the socket.
    fn on_data_received(&self, address: &IPEndPoint, data: &[u8], timestamp: TimeTicks);
}
