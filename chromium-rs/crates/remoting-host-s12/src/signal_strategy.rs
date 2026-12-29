// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/signal_strategy.{h,cc}`, except
//! `SignalStrategy::ParseStanzaXml`, which needs libjingle's XML element and
//! the Jingle message converters. Those are in no crate yet.
//!
//! `JingleMessage` and `JingleMessageReply` are not ported in any crate. The
//! traits take them as associated types, so a caller that has them supplies
//! the types.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_signaling_4::signaling_address::SignalingAddress;

/// The connection state of a signal strategy (`SignalStrategy::State`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Connection is being established.
    Connecting,
    /// Signalling is connected.
    Connected,
    /// Connection is closed due to an error or because `disconnect` was called.
    Disconnected,
}

/// The reason for a disconnection (`SignalStrategy::Error`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Ok,
    AuthenticationFailed,
    NetworkError,
    ProtocolError,
}

/// A message or a reply to one (`SignalStrategy::Message`, a `std::variant`).
#[derive(Clone, Debug, PartialEq)]
pub enum Message<Jingle, Reply> {
    /// A `JingleMessage`.
    Jingle(Jingle),
    /// A `JingleMessageReply`.
    Reply(Reply),
}

/// Callback interface for signaling events (`SignalStrategy::Listener`).
///
/// Event handlers are not allowed to destroy the signal strategy, but may add
/// or remove other listeners.
pub trait Listener {
    type JingleMessage;
    type JingleMessageReply;

    /// Called after the state of the connection has changed. If the state is
    /// `Disconnected`, `SignalStrategy::get_error` gives the reason.
    fn on_signaling_state_changed(&mut self, state: State);

    /// Returns true if the message was handled, false otherwise. The signal
    /// strategy must not be deleted from a handler of this message.
    fn on_signaling_message(
        &mut self,
        _sender_address: &SignalingAddress,
        _message: &Self::JingleMessage,
    ) -> bool {
        false
    }

    /// Returns true if the reply was handled, false otherwise.
    fn on_signaling_reply(
        &mut self,
        _sender_address: &SignalingAddress,
        _message: &Self::JingleMessageReply,
    ) -> bool {
        false
    }
}

/// The signaling connection (`SignalStrategy`).
pub trait SignalStrategy {
    type JingleMessage;
    type JingleMessageReply;
    type Listener: Listener<JingleMessage = Self::JingleMessage, JingleMessageReply = Self::JingleMessageReply>
        + ?Sized;

    /// Starts a connection attempt. If a connection is currently active, it
    /// disconnects it and opens a new connection (the implicit disconnect
    /// triggers a DISCONNECTED notification). The connection is finished
    /// asynchronously.
    fn connect(&mut self);

    /// Disconnects the current connection if connected. Triggers a DISCONNECTED
    /// notification.
    fn disconnect(&mut self);

    /// Returns the current state.
    fn get_state(&self) -> State;

    /// Returns the last error. Set when the state changes to DISCONNECTED.
    fn get_error(&self) -> Error;

    /// The local address. An empty value is returned when not connected.
    fn get_local_address(&self) -> &SignalingAddress;

    /// Adds a listener that can listen to all incoming messages. All listeners
    /// must be removed before this object is destroyed.
    fn add_listener(&mut self, listener: Weak<RefCell<Self::Listener>>);

    /// Removes a listener previously added with `add_listener`.
    fn remove_listener(&mut self, listener: &Weak<RefCell<Self::Listener>>);

    /// Sends a message. Returns false if the message could not be sent.
    fn send_message(&mut self, message: Self::JingleMessage) -> bool;

    /// Sends a reply to an incoming message. Returns false if the message could
    /// not be sent.
    fn send_reply(&mut self, message: Self::JingleMessageReply) -> bool;

    /// Returns a new ID to use for the next outgoing IQ request.
    fn get_next_id(&mut self) -> String;

    /// Returns true if the signal strategy gets into an error state when it
    /// tries to sign in. The actual error is returned by `get_error`. The
    /// default implementation always returns false.
    fn is_sign_in_error(&self) -> bool {
        false
    }
}
