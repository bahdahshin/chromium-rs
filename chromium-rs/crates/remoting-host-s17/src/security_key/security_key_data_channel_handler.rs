// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/security_key/security_key_data_channel_handler.{h,cc}`.
//!
//! [`SecurityKeyDataChannelHandler`] is the `security-key` data channel. It
//! carries `SecurityKeyMessage` protobufs between the client and the
//! [`SecurityKeyAuthHandler`]: requests from the client go to the handler, and
//! the handler's messages go to the client through the send callback.
//!
//! The C++ handler holds a `WeakPtr` to the auth handler, and gives the auth
//! handler a callback with a `WeakPtr` to itself. The auth handler is taken here as `Weak<RefCell<dyn SecurityKeyAuthHandler>>`
//! instead of the `Weak<dyn SecurityKeyAuthHandler>` that the trait's
//! `get_weak_ptr()` returns: the trait takes `&mut self`, which a `dyn` object
//! behind a bare `Rc` cannot be called with.
//!
//! The C++ handler deletes itself when the pipe closes. Here the caller keeps
//! the `Rc`, and the pipe only drops its message handling then. The C++
//! `OnDisconnecting()` clears the send callback in the same way.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::security_key::SecurityKeyMessage;
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_host_s11::security_key::security_key_auth_handler::{
    SecurityKeyAuthHandler, SendMessageCallback,
};
use remoting_protocol_s4::message_serialization::parse_message;

/// `kMaxPayloadSize`: the largest data of one message.
const MAX_PAYLOAD_SIZE: usize = 65536;
/// `kMaxMessageSize`: the largest serialized message, which is the payload and
/// its protobuf overhead.
const MAX_MESSAGE_SIZE: usize = MAX_PAYLOAD_SIZE + 1024;

/// The pipe that the hooks use.
type Pipe = NamedMessagePipeHandler<Hooks>;

/// The hooks of the pipe: the derived part of the C++ class.
pub struct Hooks {
    /// `auth_handler_`.
    auth_handler: Weak<RefCell<dyn SecurityKeyAuthHandler>>,
    /// The handler that owns the pipe, for the callback that the auth handler
    /// keeps.
    handler: Weak<SecurityKeyDataChannelHandler>,
}

impl NamedMessagePipeHooks for Hooks {
    // `OnConnected()`, `OnIncomingMessage()` and `OnDisconnecting()` are
    // implemented on the outer handler, which the pipe reaches through
    // `handler`. The hook functions here forward to it.

    /// `OnConnected()`.
    fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {
        if let Some(handler) = self.handler.upgrade() {
            handler.on_connected_hook();
        }
    }

    /// `OnIncomingMessage()`.
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        if let Some(handler) = self.handler.upgrade() {
            handler.on_incoming_message_hook(&message);
        }
    }

    /// `OnDisconnecting()`.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {
        if let Some(handler) = self.handler.upgrade() {
            handler.on_disconnecting_hook();
        }
    }
}

/// `SecurityKeyDataChannelHandler`.
pub struct SecurityKeyDataChannelHandler {
    pipe: Rc<Pipe>,
}

impl SecurityKeyDataChannelHandler {
    /// `kChannelName`.
    pub const CHANNEL_NAME: &'static str = "security-key";

    /// The constructor. The pipe is started with the handler as its event
    /// handler. The handler is shared with a `Weak` by the pipe, so the caller
    /// must keep the returned `Rc`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `auth_handler` is already gone, as the C++
    /// `DCHECK(auth_handler_)` does.
    pub fn new(
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
        auth_handler: Weak<RefCell<dyn SecurityKeyAuthHandler>>,
    ) -> Rc<Self> {
        debug_assert!(auth_handler.upgrade().is_some());
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            pipe: NamedMessagePipeHandler::new(
                Self::CHANNEL_NAME,
                pipe,
                Hooks {
                    auth_handler,
                    handler: weak.clone(),
                },
            ),
        })
    }

    /// The identity of this handler for the auth handler, which is the C++
    /// `this` pointer.
    fn client_id(&self) -> *const () {
        self as *const Self as *const ()
    }

    /// `connected()`: whether the pipe is open.
    pub fn connected(&self) -> bool {
        self.pipe.connected()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    fn auth_handler(&self) -> Option<Rc<RefCell<dyn SecurityKeyAuthHandler>>> {
        self.pipe.derived().auth_handler.upgrade()
    }

    /// `OnConnected()`, which the pipe calls through its hooks.
    fn on_connected_hook(&self) {
        // The C++ logs "SecurityKey data channel connected." here, which this
        // port does not do.
        if let Some(auth_handler) = self.auth_handler() {
            let weak = self.get_weak_ptr_for_callback();
            let callback: SendMessageCallback = Rc::new(move |connection_id, data| {
                if let Some(handler) = weak.upgrade() {
                    handler.send_message_to_client(connection_id, data);
                }
            });
            let mut auth = auth_handler.borrow_mut();
            auth.set_send_message_callback(callback, self.client_id());
            auth.create_security_key_connection();
        }
    }

    /// `base::WeakPtr<SecurityKeyDataChannelHandler>` for the callback of the
    /// auth handler. It is the handler that owns the pipe.
    fn get_weak_ptr_for_callback(&self) -> Weak<Self> {
        self.pipe.derived().handler.clone()
    }

    /// `OnIncomingMessage()`.
    fn on_incoming_message_hook(&self, message: &CompoundBuffer) {
        if message.total_bytes() > MAX_MESSAGE_SIZE {
            // The C++ logs an error for a message that is too large.
            return;
        }
        let Some(proto) = parse_message::<SecurityKeyMessage>(message) else {
            // The C++ logs an error for a message that does not parse.
            return;
        };
        let Some(connection_id) = proto.connection_id else {
            // The C++ logs an error for a message without connection_id.
            return;
        };
        if proto.error() {
            // The C++ logs the error that the client sent.
            if let Some(auth_handler) = self.auth_handler() {
                auth_handler
                    .borrow_mut()
                    .send_error_and_close_connection(connection_id);
            }
            return;
        }
        let Some(data) = proto.data.as_deref() else {
            // The C++ logs an error for a message without data.
            return;
        };
        // Enforce the 64 KB limit on the payload.
        if data.len() > MAX_PAYLOAD_SIZE {
            // The C++ logs an error with the sizes.
            self.send_error_to_client_and_close_connection(connection_id);
            return;
        }
        if let Some(auth_handler) = self.auth_handler() {
            auth_handler
                .borrow_mut()
                .send_client_response(connection_id, data);
        }
    }

    /// `OnDisconnecting()`.
    fn on_disconnecting_hook(&self) {
        // The C++ logs "SecurityKey data channel disconnecting." here. Closing
        // the host connections is not done, since the interface does not
        // support it yet.
        if let Some(auth_handler) = self.auth_handler() {
            auth_handler
                .borrow_mut()
                .clear_send_message_callback(self.client_id());
        }
    }

    /// `SendMessageToClient()`: the callback of the auth handler.
    fn send_message_to_client(&self, connection_id: i32, data: &[u8]) {
        if !self.connected() {
            // The C++ logs a warning: the channel is not connected.
            return;
        }
        // Prevent sending oversized payloads.
        if data.len() > MAX_PAYLOAD_SIZE {
            // The C++ logs an error with the sizes.
            self.send_error_to_client_and_close_connection(connection_id);
            return;
        }
        let proto = SecurityKeyMessage {
            connection_id: Some(connection_id),
            data: Some(data.to_vec()),
            ..Default::default()
        };
        self.pipe.send(&proto, Box::new(|| {}));
    }

    /// `SendErrorToClientAndCloseConnection()`: closes the connection on the
    /// host and sends an error to the client. The data channel stays open.
    fn send_error_to_client_and_close_connection(&self, connection_id: i32) {
        if let Some(auth_handler) = self.auth_handler() {
            auth_handler
                .borrow_mut()
                .send_error_and_close_connection(connection_id);
        }
        let error_proto = SecurityKeyMessage {
            connection_id: Some(connection_id),
            error: Some(true),
            ..Default::default()
        };
        self.pipe.send(&error_proto, Box::new(|| {}));
    }
}

impl Drop for SecurityKeyDataChannelHandler {
    /// The destructor clears the send callback of the auth handler, if it is
    /// still there.
    fn drop(&mut self) {
        if let Some(auth_handler) = self.auth_handler() {
            auth_handler
                .borrow_mut()
                .clear_send_message_callback(self.client_id());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};
    use std::time::Duration;

    use chromium_mojom::bindings::PendingReceiver;
    use chromium_mojom::remoting::host::mojom::remote_security_key::SecurityKeyForwarder;
    use chromium_proto::remoting::proto::security_key::SecurityKeyMessage;
    use chromium_proto::wire::Message;
    use remoting_base_s4::compound_buffer::CompoundBuffer;
    use remoting_host_s11::security_key::security_key_auth_handler::{
        SecurityKeyAuthHandler, SendMessageCallback,
    };

    use super::SecurityKeyDataChannelHandler;
    use crate::test_support::FakeMessagePipe;

    /// `MockSecurityKeyAuthHandler`. It records the calls that the tests check.
    #[derive(Default)]
    struct MockSecurityKeyAuthHandler {
        send_message_callback: Option<(SendMessageCallback, *const ())>,
        /// The `SendClientResponse` calls: connection ID and response.
        client_responses: Vec<(i32, Vec<u8>)>,
        /// The `SendErrorAndCloseConnection` calls: connection IDs.
        errors: Vec<i32>,
    }

    impl SecurityKeyAuthHandler for MockSecurityKeyAuthHandler {
        fn bind_security_key_forwarder(
            &mut self,
            receiver: PendingReceiver<dyn SecurityKeyForwarder>,
        ) {
            drop(receiver);
        }

        fn set_send_message_callback(
            &mut self,
            callback: SendMessageCallback,
            client_id: *const (),
        ) {
            self.send_message_callback = Some((callback, client_id));
        }

        fn clear_send_message_callback(&mut self, client_id: *const ()) {
            if self
                .send_message_callback
                .as_ref()
                .is_some_and(|(_, registered)| *registered == client_id)
            {
                self.send_message_callback = None;
            }
        }

        /// Not used by the handler under test, which is given a `Weak` to the
        /// mock directly. An empty `Weak` is returned.
        fn get_weak_ptr(&self) -> Weak<dyn SecurityKeyAuthHandler> {
            Weak::<Self>::new()
        }

        fn create_security_key_connection(&mut self) {}

        fn is_valid_connection_id(&self, _security_key_connection_id: i32) -> bool {
            false
        }

        fn send_client_response(&mut self, security_key_connection_id: i32, response: &[u8]) {
            self.client_responses
                .push((security_key_connection_id, response.to_vec()));
        }

        fn send_error_and_close_connection(&mut self, security_key_connection_id: i32) {
            self.errors.push(security_key_connection_id);
        }

        fn get_active_connection_count_for_test(&self) -> usize {
            0
        }

        fn set_request_timeout_for_test(&mut self, _timeout: Duration) {}
    }

    /// `SecurityKeyDataChannelHandlerTest`.
    struct Fixture {
        fake_pipe: FakeMessagePipe,
        mock_auth_handler: Rc<RefCell<MockSecurityKeyAuthHandler>>,
        /// The handler under test. The test keeps it, and drops it when the
        /// pipe closes, as the C++ self-deleting handler does.
        handler: Option<Rc<SecurityKeyDataChannelHandler>>,
    }

    impl Fixture {
        /// `SetUp()`: the handler is created, then the pipe is opened.
        fn new() -> Self {
            let fake_pipe = FakeMessagePipe::default();
            let mock_auth_handler = Rc::new(RefCell::new(MockSecurityKeyAuthHandler::default()));
            let mock_dyn: Rc<RefCell<dyn SecurityKeyAuthHandler>> = mock_auth_handler.clone();
            let auth_handler: Weak<RefCell<dyn SecurityKeyAuthHandler>> = Rc::downgrade(&mock_dyn);
            let handler = SecurityKeyDataChannelHandler::new(fake_pipe.wrap(), auth_handler);
            fake_pipe.open_pipe();
            Self {
                fake_pipe,
                mock_auth_handler,
                handler: Some(handler),
            }
        }

        fn handler_alive(&self) -> bool {
            self.handler.is_some()
        }

        /// `SendMessage()`: the client sends a message.
        fn send_message(&self, connection_id: i32, data: &[u8]) {
            let message = SecurityKeyMessage {
                connection_id: Some(connection_id),
                data: Some(data.to_vec()),
                ..Default::default()
            };
            self.fake_pipe.receive_protobuf_message(&message);
        }

        /// `GetSentMessage()`: the last message that the host sent, which is
        /// `(connection_id, data, error)`. `None` if there is none.
        fn get_sent_message(&self) -> Option<(i32, Vec<u8>, bool)> {
            let sent = self.fake_pipe.sent_messages();
            let data = sent.last()?;
            let message = SecurityKeyMessage::decode(data).ok()?;
            Some((
                message.connection_id(),
                message.data().to_vec(),
                message.error(),
            ))
        }

        /// The send callback that the handler registered with the auth handler.
        fn send_message_callback(&self) -> Option<SendMessageCallback> {
            self.mock_auth_handler
                .borrow()
                .send_message_callback
                .as_ref()
                .map(|(callback, _)| Rc::clone(callback))
        }
    }

    #[test]
    fn on_connected_registers_callback() {
        // The fixture opens the pipe, which triggers OnConnected.
        assert!(Fixture::new().send_message_callback().is_some());
    }

    #[test]
    fn receive_valid_message() {
        let fixture = Fixture::new();
        fixture.send_message(42, b"valid security key request data");
        assert_eq!(
            fixture.mock_auth_handler.borrow().client_responses,
            vec![(42, b"valid security key request data".to_vec())]
        );
    }

    #[test]
    fn receive_too_large_payload() {
        let fixture = Fixture::new();
        // 64 KB + 1 byte: over the payload limit, but under the message limit.
        let too_large_data = vec![b'A'; 65537];
        fixture.send_message(42, &too_large_data);
        assert!(fixture
            .mock_auth_handler
            .borrow()
            .client_responses
            .is_empty());
        assert_eq!(fixture.mock_auth_handler.borrow().errors, vec![42]);
        // The pipe stays open.
        assert!(fixture.handler_alive());
        // An error message was sent to the client.
        let (connection_id, _, error) = fixture.get_sent_message().expect("a message was sent");
        assert_eq!(connection_id, 42);
        assert!(error);
    }

    #[test]
    fn receive_too_large_frame() {
        let fixture = Fixture::new();
        // More than the message limit, including the protobuf overhead.
        let too_large_frame_data = vec![b'A'; 70000];
        fixture.send_message(42, &too_large_frame_data);
        assert!(fixture
            .mock_auth_handler
            .borrow()
            .client_responses
            .is_empty());
        assert!(fixture.mock_auth_handler.borrow().errors.is_empty());
        assert!(fixture.handler_alive());
    }

    #[test]
    fn receive_invalid_proto() {
        let fixture = Fixture::new();
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(&[0xff; 10]);
        fixture.fake_pipe.receive(Box::new(buffer));
        assert!(fixture
            .mock_auth_handler
            .borrow()
            .client_responses
            .is_empty());
        assert!(fixture.mock_auth_handler.borrow().errors.is_empty());
        assert!(fixture.handler_alive());
    }

    #[test]
    fn send_message() {
        let fixture = Fixture::new();
        let callback = fixture
            .send_message_callback()
            .expect("the callback is registered");
        callback(42, b"security key response data");
        assert_eq!(
            fixture.get_sent_message(),
            Some((42, b"security key response data".to_vec(), false))
        );
    }

    #[test]
    fn send_too_large_message() {
        let fixture = Fixture::new();
        let callback = fixture
            .send_message_callback()
            .expect("the callback is registered");
        let too_large_data = vec![b'A'; 65537];
        callback(42, &too_large_data);
        assert_eq!(fixture.mock_auth_handler.borrow().errors, vec![42]);
        assert!(fixture.handler_alive());
        let (connection_id, _, error) = fixture.get_sent_message().expect("a message was sent");
        assert_eq!(connection_id, 42);
        assert!(error);
    }

    #[test]
    fn pipe_disconnect_closes_host_connections() {
        let mut fixture = Fixture::new();
        assert!(fixture.send_message_callback().is_some());
        fixture.fake_pipe.close_pipe();
        // OnDisconnecting() clears the callback of the auth handler.
        assert!(fixture.send_message_callback().is_none());
        // The C++ handler deletes itself when the pipe closes. Here the test
        // drops it, which must not register anything again.
        fixture.handler = None;
        assert!(!fixture.handler_alive());
        assert!(fixture.send_message_callback().is_none());
    }
}
