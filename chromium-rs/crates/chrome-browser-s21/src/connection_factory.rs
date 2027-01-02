// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/engine/connection_factory.{h,cc}`.
//!
//! These are interfaces. The C++ constructors and destructors have no body, so
//! they have no counterpart here. The nested `ConnectionFactory::ConnectionListener`
//! is the top-level trait [`ConnectionListener`].

use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::network::public::mojom::proxy_resolving_socket::ProxyResolvingSocketFactory;
use google_apis_youtube_music_s1::mcs_proto::LoginRequest;
use net_base_s2::ip_endpoint::IPEndPoint;
use url_s2::gurl::GURL;

use crate::connection_handler::{ConnectionHandler, ProtoReceivedCallback, ProtoSentCallback};

/// `GetProxyResolvingFactoryCallback`: gets the receiver of a proxy resolving
/// socket factory.
pub type GetProxyResolvingFactoryCallback =
    Rc<dyn Fn(PendingReceiver<dyn ProxyResolvingSocketFactory>)>;

/// `ConnectionFactory::BuildLoginRequestCallback`: fills in the login request.
pub type BuildLoginRequestCallback = Rc<dyn Fn(&mut LoginRequest)>;

/// `ConnectionFactory::ConnectionResetReason`: why a connection is reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionResetReason {
    /// The login response had an error.
    LoginFailure,
    /// A close command was received.
    CloseCommand,
    /// The heartbeat was not acknowledged in time.
    HeartbeatFailure,
    /// A socket error.
    SocketFailure,
    /// The network changed.
    NetworkChange,
}

/// `ConnectionFactory::ConnectionListener`: told about the endpoint connection.
pub trait ConnectionListener {
    /// The handshake with `current_server` is done, and the connection is active.
    /// `ip_endpoint` is the resolved address and port.
    fn on_connected(&self, current_server: &GURL, ip_endpoint: &IPEndPoint);

    /// The connection was interrupted.
    fn on_disconnected(&self);
}

/// `ConnectionFactory`: opens and keeps the MCS connection.
pub trait ConnectionFactory {
    /// Creates the connection handler with a disconnected socket. Call it once.
    /// `read_callback` gets each received message, and `write_callback` is called
    /// each time a message is sent.
    fn initialize(
        &self,
        request_builder: BuildLoginRequestCallback,
        read_callback: ProtoReceivedCallback,
        write_callback: ProtoSentCallback,
    );

    /// The connection handler, which exists once `initialize` has been called.
    fn get_connection_handler(&self) -> Option<&dyn ConnectionHandler>;

    /// Opens a connection and starts the login handshake. `initialize` must have
    /// been called.
    fn connect(&self);

    /// Whether the MCS endpoint is reachable with an active connection.
    fn is_endpoint_reachable(&self) -> bool;

    /// A debug string that describes the connection state.
    fn get_connection_state_string(&self) -> String;

    /// Resets the connection, for example after a close command from the server.
    /// If the last connection was made recently, the old backoff is restored.
    /// Otherwise a new backoff starts.
    fn signal_connection_reset(&self, reason: ConnectionResetReason);

    /// Sets the connection listener, or removes it with `None`. Only one listener
    /// is supported at a time.
    fn set_connection_listener(&self, listener: Option<Rc<dyn ConnectionListener>>);
}
