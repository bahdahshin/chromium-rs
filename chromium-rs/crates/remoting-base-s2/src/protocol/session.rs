// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A session with a peer. Ports `remoting/protocol/session.h`.
//!
//! The C++ class keeps raw pointers to the event handler, the transport and the
//! plugins, which the caller owns. The port keeps weak pointers to them, so that
//! the session does not keep them alive. `Authenticator` and `SessionPlugin` are
//! not ported, so they are associated types.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_base_s1::errors::ErrorCode;

use super::transport::Transport;
use crate::source_location::SourceLocation;

/// The state of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Created, but not connecting yet.
    Initializing,
    /// Sent session-initiate, but has not received session-accept.
    Connecting,
    /// Received session-initiate, but has not sent session-accept.
    Accepting,
    /// Session has been accepted and is pending authentication.
    Accepted,
    /// Session has started authenticating.
    Authenticating,
    /// Session has been connected and authenticated.
    Authenticated,
    /// Session has been closed.
    Closed,
    /// Connection has failed.
    Failed,
}

/// Receives the state changes of a session. `Session::EventHandler`.
pub trait SessionEventHandler {
    /// Called after the session state has changed. It is safe to destroy the
    /// session from within the handler if `state` is `Authenticating`, `Closed`
    /// or `Failed`.
    fn on_session_state_change(&self, state: State);
}

pub trait Session {
    /// The authenticator of the session.
    type Authenticator: ?Sized;
    /// A plugin that handles attachments.
    type SessionPlugin: ?Sized;
    /// The transport of the session.
    type Transport: Transport + ?Sized;

    /// Sets the event handler of this session. The session keeps only a weak
    /// pointer, so the handler must be kept alive by its owner.
    fn set_event_handler(&mut self, event_handler: Weak<dyn SessionEventHandler>);

    /// The error code of a failed session.
    fn error(&self) -> ErrorCode;

    /// The JID of the other side. The C++ method is not const, but the port only
    /// reads it.
    fn jid(&self) -> &str;

    fn authenticator(&self) -> &Self::Authenticator;

    /// Sets the transport used by the session. It must be called before the
    /// session becomes `Authenticated`. The session keeps only a weak pointer.
    fn set_transport(&mut self, transport: Weak<RefCell<Self::Transport>>);

    /// Closes the connection. The event handler is not called after this method
    /// returns. `error` is the error when the session is closed because of an
    /// error. `error_details` is a human-readable reason. `error_location` is
    /// where the error occurred.
    fn close(&mut self, error: ErrorCode, error_details: &str, error_location: &SourceLocation);

    /// Adds a plugin that handles attachments. For an outgoing connection it must
    /// be called immediately after the session manager connects. For an incoming
    /// one, it must be called in the incoming session handler.
    fn add_plugin(&mut self, plugin: Weak<RefCell<Self::SessionPlugin>>);
}
