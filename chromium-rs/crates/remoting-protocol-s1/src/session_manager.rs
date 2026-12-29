// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_manager.h`.
//!
//! The C++ class is an interface. Its types are associated types: the session,
//! the authenticator, the authenticator factory and the signaling address.

use std::rc::Rc;

use remoting_base_s2::source_location::SourceLocation;

use crate::session_observer::{SessionObserver, Subscription};

/// The answer to an incoming session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IncomingSessionResponse {
    /// Accept the session.
    Accept,
    /// Reject the session because the host is currently disabled due to previous
    /// login attempts.
    Overload,
    /// Reject the session because the client is not allowed to connect to the
    /// host.
    #[default]
    Decline,
}

/// An incoming session, with the answer that the callback gives. The C++
/// callback takes the session pointer and takes ownership when it accepts it.
/// Here the callback takes the session out of `session`.
pub struct IncomingSession<S> {
    /// The session. The callback takes it when it accepts the session.
    pub session: Option<Box<S>>,
    /// Set this to [`IncomingSessionResponse::Accept`] to accept the session.
    /// Otherwise set it to `Decline` or `Overload`.
    pub response: IncomingSessionResponse,
    /// The reason of a rejection.
    pub rejection_reason: String,
    /// The location of a rejection.
    pub rejection_location: SourceLocation,
}

/// Called for each incoming session.
pub type IncomingSessionCallback<S> = Rc<dyn Fn(&mut IncomingSession<S>)>;

/// Creates and accepts sessions.
pub trait SessionManager {
    /// The session type.
    type Session;
    /// The authenticator type.
    type Authenticator;
    /// The factory that makes the authenticators of incoming sessions.
    type AuthenticatorFactory;
    /// The address of the peer, `SignalingAddress`.
    type SignalingAddress;

    /// Starts accepting incoming connections.
    fn accept_incoming(
        &mut self,
        incoming_session_callback: IncomingSessionCallback<Self::Session>,
    );

    /// Creates a new outgoing session to `peer_address`, which uses
    /// `authenticator`.
    fn connect(
        &mut self,
        peer_address: &Self::SignalingAddress,
        authenticator: Box<Self::Authenticator>,
    ) -> Box<Self::Session>;

    /// Sets the authenticator factory for incoming connections. No connections
    /// are accepted until it is set. It must not be set more than once.
    fn set_authenticator_factory(&mut self, authenticator_factory: Box<Self::AuthenticatorFactory>);

    /// Adds a session observer. Dropping the returned subscription removes the
    /// observer.
    fn add_session_observer(
        &mut self,
        observer: Rc<dyn SessionObserver<Self::Session>>,
    ) -> Subscription;
}
