// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/p2p_socket_type.h`.

use net_base_s2::ip_endpoint::IPEndPoint;

/// `P2PSocketOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum P2PSocketOption {
    /// Receive buffer size.
    RcvBuf,
    /// Send buffer size.
    SndBuf,
    /// DSCP code.
    Dscp,
    /// Enable ECN receiving.
    RecvEcn,
    /// `P2P_SOCKET_OPT_MAX`, the number of options.
    Max,
}

/// `P2PSocketType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum P2PSocketType {
    Udp,
    TcpClient,
    StunTcpClient,
    SslTcpClient,
    StunSslTcpClient,
    TlsClient,
    StunTlsClient,
}

/// `P2P_SOCKET_TYPE_LAST`.
pub const P2P_SOCKET_TYPE_LAST: P2PSocketType = P2PSocketType::StunTlsClient;

/// `P2PHostAndIPEndPoint`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct P2PHostAndIPEndPoint {
    pub hostname: String,
    pub ip_address: IPEndPoint,
}

impl P2PHostAndIPEndPoint {
    pub fn new(hostname: String, ip_address: IPEndPoint) -> Self {
        Self {
            hostname,
            ip_address,
        }
    }
}

/// `P2PSendPacketMetrics`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct P2PSendPacketMetrics {
    pub packet_id: u64,
    /// A sequential packet counter written in the RTP header. -1 when unset.
    pub rtc_packet_id: i32,
    /// The time the packet was sent, from the WebRTC clock. -1 when unset.
    pub send_time_ms: i64,
}

impl Default for P2PSendPacketMetrics {
    fn default() -> Self {
        Self {
            packet_id: 0,
            rtc_packet_id: -1,
            send_time_ms: -1,
        }
    }
}

impl P2PSendPacketMetrics {
    pub fn new(packet_id: u64, rtc_packet_id: i32, send_time_ms: i64) -> Self {
        Self {
            packet_id,
            rtc_packet_id,
            send_time_ms,
        }
    }
}

/// `P2PPortRange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct P2PPortRange {
    pub min_port: u16,
    pub max_port: u16,
}

impl Default for P2PPortRange {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl P2PPortRange {
    /// The C++ DCHECKs are `debug_assert!`s here.
    pub fn new(min_port: u16, max_port: u16) -> Self {
        debug_assert!(min_port <= max_port);
        debug_assert!((min_port == 0 && max_port == 0) || min_port > 0);
        Self { min_port, max_port }
    }
}

/// `P2PPacketInfo`. The C++ type `webrtc::AsyncSocketPacketOptions` is not
/// ported, so the options are a type parameter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct P2PPacketInfo<PacketOptions> {
    pub destination: IPEndPoint,
    pub packet_options: PacketOptions,
    pub packet_id: u64,
}

impl<PacketOptions> P2PPacketInfo<PacketOptions> {
    pub fn new(destination: IPEndPoint, packet_options: PacketOptions, packet_id: u64) -> Self {
        Self {
            destination,
            packet_options,
            packet_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_range_default_is_zero() {
        assert_eq!(P2PPortRange::default(), P2PPortRange::new(0, 0));
        assert_eq!(P2PPortRange::new(1000, 2000).min_port, 1000);
    }

    #[test]
    fn send_metrics_defaults() {
        let metrics = P2PSendPacketMetrics::default();
        assert_eq!(metrics.packet_id, 0);
        assert_eq!(metrics.rtc_packet_id, -1);
        assert_eq!(metrics.send_time_ms, -1);
    }

    #[test]
    fn last_socket_type_is_stun_tls() {
        assert_eq!(P2P_SOCKET_TYPE_LAST, P2PSocketType::StunTlsClient);
    }
}
