// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The transport of a session. Ports `remoting/protocol/transport.{h,cc}`.
//!
//! `JingleTransportInfo` (`remoting/signaling`) is not ported, so it is the
//! associated type `TransportInfo` of [`Transport`].

use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;

/// The role of a transport in a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportRole {
    Server,
    Client,
}

/// The type of a route that a transport uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteType {
    Direct,
    Stun,
    Relay,
}

impl RouteType {
    /// The largest route type. `kMaxValue`.
    pub const MAX_VALUE: RouteType = RouteType::Relay;
}

/// A route of a transport, with the addresses of both ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportRoute {
    pub route_type: RouteType,
    pub remote_address: IPEndPoint,
    pub local_address: IPEndPoint,
}

impl TransportRoute {
    /// The string representation of a route type: "direct", "stun" or "relay".
    pub fn get_type_string(route_type: RouteType) -> &'static str {
        match route_type {
            RouteType::Direct => "direct",
            RouteType::Stun => "stun",
            RouteType::Relay => "relay",
        }
    }
}

impl Default for TransportRoute {
    /// A direct route with empty addresses. The C++ constructor sets `DIRECT`.
    fn default() -> Self {
        Self {
            route_type: RouteType::Direct,
            remote_address: IPEndPoint::default(),
            local_address: IPEndPoint::default(),
        }
    }
}

/// A transport. The methods are the `Transport` interface of the C++ class.
pub trait Transport {
    /// The transport info message, `JingleTransportInfo`.
    type TransportInfo: ?Sized;

    /// Starts the transport. `send_transport_info_callback` delivers each
    /// outgoing transport-info message to the peer.
    fn start(
        &mut self,
        auth_key: &str,
        send_transport_info_callback: Rc<dyn Fn(Box<Self::TransportInfo>)>,
    );

    /// Processes an incoming transport-info message. Returns true if it was
    /// accepted.
    fn process_transport_info(&mut self, transport_info: &Self::TransportInfo) -> bool;
}
