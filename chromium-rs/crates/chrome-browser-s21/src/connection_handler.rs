// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/engine/connection_handler.{h,cc}`.
//!
//! `ConnectionHandler` is an interface. The C++ constructor and destructor have
//! no body, so they have no counterpart here.

use std::rc::Rc;

use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use google_apis_youtube_music_s1::mcs_proto::{LoginRequest, MessageLite};

/// `ConnectionHandler::ProtoReceivedCallback`: gets each received message.
pub type ProtoReceivedCallback = Rc<dyn Fn(Box<dyn MessageLite>)>;
/// `ConnectionHandler::ProtoSentCallback`: called when a message was written to
/// the wire. It does not say that the other end received it.
pub type ProtoSentCallback = Rc<dyn Fn()>;
/// `ConnectionHandler::ConnectionChangedCallback`.
pub type ConnectionChangedCallback = Rc<dyn Fn(i32)>;

/// `ConnectionHandler`: the MCS connection over a pair of data pipes.
pub trait ConnectionHandler {
    /// Starts a new MCS connection handshake with `login_request` and, on
    /// success, starts to listen for messages. It is correct to call `init` more
    /// than once, since connections fail and are made again.
    fn init(
        &self,
        login_request: &LoginRequest,
        receive_stream: DataPipeConsumer,
        send_stream: DataPipeProducer,
    );

    /// Resets the handler and its internal state. Call it whenever the
    /// connection is reset outside the handler.
    fn reset(&self);

    /// Whether the handshake is done and no message is in flight.
    fn can_send_message(&self) -> bool;

    /// Sends an MCS message. `can_send_message` must be `true`.
    fn send_message(&self, message: &dyn MessageLite);
}
