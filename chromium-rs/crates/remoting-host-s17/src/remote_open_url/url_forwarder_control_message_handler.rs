// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_open_url/url_forwarder_control_message_handler.{h,cc}`.
//!
//! [`UrlForwarderControlMessageHandler`] is the message handler of the
//! `url-forwarder-control` data channel. It answers the queries of the client
//! about the URL forwarder, and sets it up, through the configurator.
//!
//! The C++ configurator replies with a `base::BindOnce` or `BindRepeating` that
//! holds a `WeakPtr` to this handler. The replies here hold a `Weak` to the
//! handler too. A reply that comes after the handler is gone does nothing.
//!
//! The C++ handler is deleted when its pipe closes, so its weak pointers are
//! invalid then. This port keeps the handler alive while the caller holds it,
//! so a reply that arrives after the pipe closed checks that the pipe is still
//! connected before it sends.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::url_forwarder_control::{
    UrlForwarderControl, UrlForwarderControl_MessageOneof,
    UrlForwarderControl_QueryConfigStateResponse, UrlForwarderControl_SetUpUrlForwarderResponse,
    UrlForwarderControl_SetUpUrlForwarderResponse_State,
};
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_host_s1::remote_open_url::url_forwarder_configurator::{
    IsUrlForwarderSetUpCallback, SetUpUrlForwarderCallback, UrlForwarderConfigurator,
};
use remoting_protocol_s4::message_serialization::parse_message;

/// The pipe that the hooks use.
type Pipe = NamedMessagePipeHandler<Hooks>;

/// The hooks of the pipe: the derived part of the C++ class.
pub struct Hooks {
    configurator: RefCell<Box<dyn UrlForwarderConfigurator>>,
    /// The handler that owns the pipe, for the replies of the configurator.
    handler: Weak<UrlForwarderControlMessageHandler>,
}

impl NamedMessagePipeHooks for Hooks {
    /// `OnConnected()`. The C++ only logs here, and this port does not log, so
    /// the hook does nothing.
    fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {}

    /// `OnDisconnecting()`. The C++ only logs here, and this port does not log,
    /// so the hook does nothing.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {}

    /// `OnIncomingMessage()`.
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        let Some(url_forwarder_config) = parse_message::<UrlForwarderControl>(&message) else {
            // The C++ logs a warning for a message that does not parse.
            return;
        };
        match &url_forwarder_config.message {
            Some(UrlForwarderControl_MessageOneof::QueryConfigStateRequest(_)) => {
                let handler = self.handler.clone();
                let callback: IsUrlForwarderSetUpCallback = Box::new(move |is_set_up| {
                    if let Some(handler) = handler.upgrade() {
                        handler.on_is_url_forwarder_set_up_result(is_set_up);
                    }
                });
                self.configurator
                    .borrow_mut()
                    .is_url_forwarder_set_up(callback);
            }
            Some(UrlForwarderControl_MessageOneof::SetUpUrlForwarderRequest(_)) => {
                let handler = self.handler.clone();
                let callback: SetUpUrlForwarderCallback = Rc::new(move |state| {
                    if let Some(handler) = handler.upgrade() {
                        handler.on_set_up_url_forwarder_result(state);
                    }
                });
                self.configurator
                    .borrow_mut()
                    .set_up_url_forwarder(callback);
            }
            // The C++ logs an error for any other message, which includes a
            // response.
            _ => {}
        }
    }
}

/// `UrlForwarderControlMessageHandler`.
pub struct UrlForwarderControlMessageHandler {
    pipe: Rc<Pipe>,
}

impl UrlForwarderControlMessageHandler {
    /// `kDataChannelName`.
    pub const DATA_CHANNEL_NAME: &'static str = "url-forwarder-control";

    /// The constructor. The pipe is started with the handler as its event
    /// handler. The handler is shared with a `Weak` by the pipe, so the caller
    /// must keep the returned `Rc`.
    pub fn new(
        url_forwarder_configurator: Box<dyn UrlForwarderConfigurator>,
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) -> Rc<Self> {
        debug_assert_eq!(Self::DATA_CHANNEL_NAME, name);
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            pipe: NamedMessagePipeHandler::new(
                name,
                pipe,
                Hooks {
                    configurator: RefCell::new(url_forwarder_configurator),
                    handler: weak.clone(),
                },
            ),
        })
    }

    /// `connected()`: whether the pipe is open.
    pub fn connected(&self) -> bool {
        self.pipe.connected()
    }

    /// `OnIsUrlForwarderSetUpResult()`: sends the answer to the query.
    fn on_is_url_forwarder_set_up_result(&self, is_set_up: bool) {
        if !self.pipe.connected() {
            // The C++ handler is deleted when the pipe closes, and its weak
            // pointers are then invalid, so nothing is sent.
            return;
        }
        let message = UrlForwarderControl {
            message: Some(UrlForwarderControl_MessageOneof::QueryConfigStateResponse(
                UrlForwarderControl_QueryConfigStateResponse {
                    is_url_forwarder_set_up: Some(is_set_up),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        self.pipe.send(&message, Box::new(|| {}));
    }

    /// `OnSetUpUrlForwarderResult()`: sends the state of the setup.
    fn on_set_up_url_forwarder_result(
        &self,
        state: UrlForwarderControl_SetUpUrlForwarderResponse_State,
    ) {
        if !self.pipe.connected() {
            // See `on_is_url_forwarder_set_up_result()`.
            return;
        }
        let message = UrlForwarderControl {
            message: Some(UrlForwarderControl_MessageOneof::SetUpUrlForwarderResponse(
                UrlForwarderControl_SetUpUrlForwarderResponse {
                    state: Some(state),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        self.pipe.send(&message, Box::new(|| {}));
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use remoting_base_s4::compound_buffer::CompoundBuffer;

    use super::UrlForwarderControlMessageHandler;
    use crate::test_support::{FakeMessagePipe, FakeUrlForwarderConfigurator};

    /// `MalformedMessageIgnored`. The C++ handler is self-owned and is deleted
    /// when the pipe closes. The Rust handler is kept by the test instead.
    #[test]
    fn malformed_message_ignored() {
        let fake_pipe = FakeMessagePipe::default();
        let handler: Rc<UrlForwarderControlMessageHandler> = UrlForwarderControlMessageHandler::new(
            Box::new(FakeUrlForwarderConfigurator),
            UrlForwarderControlMessageHandler::DATA_CHANNEL_NAME,
            fake_pipe.wrap(),
        );
        fake_pipe.open_pipe();

        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(b"\xff\xff\xff\xff\xff");
        fake_pipe.receive(Box::new(buffer));

        assert!(fake_pipe.sent_messages().is_empty());

        fake_pipe.close_pipe();
        drop(handler);
    }
}
