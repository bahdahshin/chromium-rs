// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_connection.h` and `.cc`.
//!
//! The connection is an interface. Its base class keeps the listener and the
//! disconnection callback, and parses the incoming messages.

use std::rc::Rc;

use super::message_wrapper::MessageWrapper;
use super::tether_host::{PresenceDevice, TetherHost};

/// `HostConnection::PayloadListener`.
pub trait PayloadListener {
    fn on_message_received(&self, message: MessageWrapper);
}

/// `HostConnection::Factory::ConnectionPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionPriority {
    Low,
    Medium,
    High,
}

/// `HostConnection::Factory`. `P` is the presence device type.
pub trait Factory<P: PresenceDevice> {
    /// Scans for the tether host with `device_id`, then creates a connection.
    fn scan_for_tether_host_and_create_connection(
        &self,
        device_id: &str,
        connection_priority: ConnectionPriority,
        payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
        on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    );

    /// Creates a connection to `tether_host`.
    fn create(
        &self,
        tether_host: &TetherHost<P>,
        connection_priority: ConnectionPriority,
        payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
        on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    );
}

/// `HostConnection`: a connection to a tether host.
pub trait HostConnection {
    /// The base class of the connection.
    fn base(&self) -> &HostConnectionBase;

    /// Sends `message`. `on_message_sent` runs when the message has been sent.
    fn send_message(&self, message: MessageWrapper, on_message_sent: Box<dyn FnOnce()>);
}

/// The state that every connection keeps.
pub struct HostConnectionBase {
    payload_listener: Rc<dyn PayloadListener>,
    on_disconnection: Option<Box<dyn FnOnce()>>,
}

impl HostConnectionBase {
    pub fn new(
        payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
    ) -> Self {
        HostConnectionBase {
            payload_listener,
            on_disconnection: Some(on_disconnection),
        }
    }

    /// Takes the disconnection callback. It is `None` after the first call.
    pub fn take_on_disconnection(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.on_disconnection.take()
    }

    /// `ParseMessageAndNotifyListener()`: a payload that is not a valid message
    /// is dropped, and the listener is not told.
    pub fn parse_message_and_notify_listener(&self, payload: &[u8]) {
        if let Some(incoming_message) = MessageWrapper::from_raw_message(payload) {
            self.payload_listener.on_message_received(incoming_message);
        }
    }
}
