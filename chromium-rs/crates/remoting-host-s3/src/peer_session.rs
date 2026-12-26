// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/peer_session.h`.
//!
//! On multi-process platforms the C++ `PeerSession::EventHandler` is the Mojo
//! interface `mojom::PeerSessionEventHandler`. The port uses the trait below,
//! which is the fallback definition in the C++ header. It has the same three
//! methods. Binding it to Mojo is the caller's job.

use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::remoting::host::mojom::chromoting_host_services::ChromotingSessionServices;
use chromium_proto::remoting::proto::control::PairingResponse;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s2::protocol::transport::{Transport, TransportRoute};
use remoting_base_s2::session_options::SessionOptions;
use remoting_base_s2::source_location::SourceLocation;
use remoting_host_s1::base::desktop_environment_options::DesktopEnvironmentOptions;

/// The events of a peer session.
pub trait EventHandler {
    /// Called after all channels are connected.
    fn on_session_channels_connected(&self);

    /// Called after the connection failed, or after the client closed it.
    /// `error_details` is for logging and debugging only, and must not be
    /// parsed.
    fn on_session_closed(
        &self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );

    /// Called when a channel is connected and its route changes.
    fn on_session_route_change(&self, channel_name: &str, route: &TransportRoute);
}

/// One peer connection from a client to this host.
pub trait PeerSession {
    /// The transport info type of the transport, `JingleTransportInfo` in the
    /// C++, which is not ported.
    type TransportInfo: ?Sized;

    /// Starts the session. `event_handler` must outlive this object.
    fn start(
        &mut self,
        event_handler: Rc<dyn EventHandler>,
        client_jid: &str,
        desktop_environment_options: &DesktopEnvironmentOptions,
        session_policies: &SessionPolicies,
        session_options: &SessionOptions,
    );

    /// Disconnects the peer session, and tears down the transport and the
    /// desktop resources.
    fn disconnect_session(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );

    /// Connects a `ChromotingSessionServices` client.
    fn on_session_services_client_connected(
        &mut self,
        receiver: PendingReceiver<dyn ChromotingSessionServices>,
    );

    /// The transport of the session. `None` if there is none.
    fn transport(&mut self) -> Option<&mut dyn Transport<TransportInfo = Self::TransportInfo>>;
}

/// Answers a pairing request from a client. `None` means the request was
/// refused.
pub type RequestPairingResponseCallback = Box<dyn FnOnce(Option<PairingResponse>)>;

/// The callback for a client's pairing request. It can run many times.
pub type RequestPairingCallback = Rc<dyn Fn(&str, RequestPairingResponseCallback)>;

/// The callback for a client's pairing request. It runs once.
pub type RequestPairingOnceCallback = Box<dyn FnOnce(&str, RequestPairingResponseCallback)>;

/// Creates peer sessions.
pub trait PeerSessionFactory {
    /// The transport info type of the sessions that this factory creates.
    type TransportInfo: ?Sized;

    /// Creates a new peer session.
    fn create(&mut self) -> Box<dyn PeerSession<TransportInfo = Self::TransportInfo>>;

    /// Sets the callback that handles pairing requests from clients.
    fn set_request_pairing_callback(&mut self, request_pairing_cb: RequestPairingCallback);
}
