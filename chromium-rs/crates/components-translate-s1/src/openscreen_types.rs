// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the openscreen types that the files of
//! `components/openscreen_platform` use: `IPAddress`, `IPEndpoint`,
//! `UdpPacket`, `Error`, `UdpSocket` and `UdpSocket::Client`.
//!
//! Openscreen is not in the source tree, and its headers are not compared here.
//! The values of the constants that are not known (such as
//! `UdpPacket::kUdpMaxPacketSize`) are parameters of the callers.

/// `openscreen::IPAddress::Version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpVersion {
    V4,
    V6,
}

/// `openscreen::IPAddress`: an IPv4 or IPv6 address with its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpAddress {
    V4([u8; 4]),
    V6([u8; 16]),
}

impl IpAddress {
    /// `IPAddress(Version, const uint8_t*)`: copies the bytes of the version's
    /// size from `bytes`. Returns `None` if `bytes` is shorter than that size.
    pub fn from_version_and_bytes(version: IpVersion, bytes: &[u8]) -> Option<Self> {
        match version {
            IpVersion::V4 => Some(Self::V4(bytes.get(..4)?.try_into().ok()?)),
            IpVersion::V6 => Some(Self::V6(bytes.get(..16)?.try_into().ok()?)),
        }
    }

    /// `IPAddress::version()`.
    pub fn version(&self) -> IpVersion {
        match self {
            Self::V4(_) => IpVersion::V4,
            Self::V6(_) => IpVersion::V6,
        }
    }

    pub fn is_v4(&self) -> bool {
        matches!(self, Self::V4(_))
    }

    pub fn is_v6(&self) -> bool {
        matches!(self, Self::V6(_))
    }

    /// The bytes of the address, in network order.
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::V4(bytes) => bytes,
            Self::V6(bytes) => bytes,
        }
    }
}

/// `openscreen::IPEndpoint`: an address and a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IpEndpoint {
    pub address: IpAddress,
    pub port: u16,
}

/// `openscreen::UdpPacket`: the data of one datagram and where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UdpPacket {
    data: Vec<u8>,
    source: Option<IpEndpoint>,
}

impl UdpPacket {
    pub fn new(data: Vec<u8>) -> Self {
        Self { data, source: None }
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `set_source`.
    pub fn set_source(&mut self, source: IpEndpoint) {
        self.source = Some(source);
    }

    /// `source()`, or `None` if it was not set.
    pub fn source(&self) -> Option<IpEndpoint> {
        self.source
    }
}

/// The codes of `openscreen::Error` that the UDP socket uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    /// `kAgain`.
    Again,
    /// `kSocketBindFailure`.
    SocketBindFailure,
    /// `kSocketOptionSettingFailure`.
    SocketOptionSettingFailure,
    /// `kSocketReadFailure`.
    SocketReadFailure,
    /// `kSocketSendFailure`.
    SocketSendFailure,
}

/// `openscreen::Error`: a code with a message, which may be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenscreenError {
    pub code: ErrorCode,
    pub message: String,
}

impl OpenscreenError {
    /// `Error(code)`, without a message.
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            message: String::new(),
        }
    }

    /// `Error(code, message)`.
    pub fn with_message(code: ErrorCode, message: String) -> Self {
        Self { code, message }
    }
}

/// `openscreen::UdpSocket::DscpMode`, for the modes that these files name. The
/// values are the DSCP code points of RFC 2474 and RFC 3246, which the
/// `net::DiffServCodePoint` values also have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DscpMode {
    BestEffort,
    Af41,
    Ef,
}

impl DscpMode {
    /// The DSCP code point of the mode.
    pub fn code_point(self) -> u8 {
        match self {
            Self::BestEffort => 0,
            Self::Af41 => 34,
            Self::Ef => 46,
        }
    }
}

/// `openscreen::UdpSocket`: the socket interface that the platform implements.
pub trait OpenscreenUdpSocket {
    fn is_ipv4(&self) -> bool;
    fn is_ipv6(&self) -> bool;
    fn get_local_endpoint(&self) -> IpEndpoint;
    fn bind(&self);
    fn set_multicast_outbound_interface(&self, ifindex: u32);
    fn join_multicast_group(&self, address: &IpAddress, ifindex: u32);
    fn send_message(&self, data: &[u8], dest: &IpEndpoint);
    fn set_dscp(&self, state: DscpMode);
}

/// `openscreen::UdpSocket::Client`: receives the events of a socket.
pub trait OpenscreenUdpSocketClient {
    fn on_bound(&self, socket: &dyn OpenscreenUdpSocket);
    fn on_error(&self, socket: &dyn OpenscreenUdpSocket, error: OpenscreenError);
    fn on_send_error(&self, socket: &dyn OpenscreenUdpSocket, error: OpenscreenError);
    fn on_read(&self, socket: &dyn OpenscreenUdpSocket, packet: Result<UdpPacket, OpenscreenError>);
}
