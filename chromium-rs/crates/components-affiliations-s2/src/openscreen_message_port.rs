// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/mirroring/service/openscreen_message_port.h` and `.cc`.
//!
//! The C++ class implements `openscreen::cast::MessagePort` and the mojom
//! interface `CastMessageChannel`. Neither exists in the Rust crates, so they
//! are taken as the small traits [`MessagePort`] and [`CastMessageChannel`],
//! and `mojom::CastMessage` is the struct [`CastMessage`]. The mojo pipes are
//! not bound here: the outbound channel is a [`CastMessageChannel`] that the
//! caller supplies, and the caller hands each inbound message to this port's
//! [`CastMessageChannel::on_message`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `mojom::CastMessage`: a message with its namespace and its JSON payload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CastMessage {
    /// `message_namespace`.
    pub message_namespace: String,
    /// `json_format_data`.
    pub json_format_data: String,
}

/// `mojom::CastMessageChannel`: the calls that the channel receives.
pub trait CastMessageChannel {
    /// `OnMessage(message)`.
    fn on_message(&self, message: CastMessage);
}

/// `openscreen::cast::MessagePort::Client`.
pub trait MessagePortClient {
    /// `source_id()`: the sender id of the client.
    fn source_id(&self) -> &str;

    /// `OnMessage(source_id, message_namespace, message)`.
    fn on_message(&self, source_id: &str, message_namespace: &str, message: &str);
}

/// `openscreen::cast::MessagePort`: the calls that the port makes on its
/// openscreen side.
pub trait MessagePort {
    /// `SetClient(client)`.
    fn set_client(&self, client: &Rc<dyn MessagePortClient>);

    /// `ResetClient()`.
    fn reset_client(&self);

    /// `PostMessage(destination_sender_id, message_namespace, message)`.
    fn post_message(&self, destination_sender_id: &str, message_namespace: &str, message: &str);
}

/// `mirroring::OpenscreenMessagePort`. In Chrome the source and destination are
/// fixed for a given message port.
pub struct OpenscreenMessagePort {
    source_id: String,
    destination_id: String,
    outbound_channel: Box<dyn CastMessageChannel>,
    /// `client_`: not owned, so the port holds it weakly.
    client: RefCell<Option<Weak<dyn MessagePortClient>>>,
}

impl OpenscreenMessagePort {
    /// `OpenscreenMessagePort(source_id, destination_id, outbound_channel,
    /// inbound_channel)`. The inbound messages come through
    /// [`CastMessageChannel::on_message`] of this port.
    pub fn new(
        source_id: &str,
        destination_id: &str,
        outbound_channel: Box<dyn CastMessageChannel>,
    ) -> Self {
        Self {
            source_id: source_id.to_string(),
            destination_id: destination_id.to_string(),
            outbound_channel,
            client: RefCell::new(None),
        }
    }
}

impl MessagePort for OpenscreenMessagePort {
    /// `SetClient(client)`. The C++ `DCHECK_EQ` on the source id is a
    /// `debug_assert_eq!`.
    fn set_client(&self, client: &Rc<dyn MessagePortClient>) {
        debug_assert_eq!(self.source_id, client.source_id());
        *self.client.borrow_mut() = Some(Rc::downgrade(client));
    }

    /// `ResetClient()`.
    fn reset_client(&self) {
        *self.client.borrow_mut() = None;
    }

    /// `PostMessage(destination_sender_id, message_namespace, message)`.
    ///
    /// # Panics
    ///
    /// Panics if `destination_sender_id` is not the destination of this port,
    /// as the C++ `CHECK_EQ` does.
    fn post_message(&self, destination_sender_id: &str, message_namespace: &str, message: &str) {
        assert_eq!(self.destination_id, destination_sender_id);
        self.outbound_channel.on_message(CastMessage {
            message_namespace: message_namespace.to_string(),
            json_format_data: message.to_string(),
        });
    }
}

impl CastMessageChannel for OpenscreenMessagePort {
    /// `OnMessage(message)`: an inbound message goes to the client, if there is
    /// one.
    fn on_message(&self, message: CastMessage) {
        let client = self.client.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(client) = client {
            client.on_message(
                &self.destination_id,
                &message.message_namespace,
                &message.json_format_data,
            );
        }
    }
}
