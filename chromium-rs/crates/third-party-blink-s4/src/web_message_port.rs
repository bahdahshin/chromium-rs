// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/messaging/web_message_port.h` and
//! `third_party/blink/common/messaging/web_message_port.cc`.
//!
//! The C++ class is bound to a `mojo::Connector`, which reads and writes the
//! message pipe in one thread, and it serializes messages with the mojom and
//! string codecs. Those are not in this crate. They are the traits
//! [`Connector`] and [`MessageCodec`], which the caller supplies. The incoming
//! side is a method: the owner of the pipe calls [`WebMessagePort::accept_incoming`]
//! and [`WebMessagePort::on_pipe_error`] on the sequence of the receiver, where
//! C++ runs them as connector callbacks.
//!
//! The receiver is held as a [`Weak`] reference. It is not owned by the port,
//! as the C++ receiver is a raw pointer that the caller keeps alive.

use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use chromium_base::task::RemotePoster;
use chromium_base::token::{SystemRandom, UnguessableToken};
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;
use third_party_blink_s1::message_port_descriptor::{
    MessagePortDescriptor, MessagePortDescriptorPair,
};

/// A message of the pipe, after the codec has serialized it. The ports are
/// the descriptors of the message pipes that the message carries.
#[derive(Default)]
pub struct WireMessage {
    /// The serialized payload.
    pub data: Vec<u8>,
    /// `TransferableMessage::sender_agent_cluster_id`.
    pub sender_agent_cluster_id: Option<UnguessableToken>,
    /// `TransferableMessage::ports`.
    pub ports: Vec<MessagePortDescriptor>,
}

/// The payload of a decoded message. The C++ `WebMessagePayload` is a variant
/// of a string, a blob and other kinds. Only the string is accepted by
/// [`WebMessagePort`], so the codec reports every other kind as
/// [`WebMessagePayload::Other`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebMessagePayload {
    /// `std::u16string`. It may hold any UTF-16 code units, unpaired surrogates
    /// included, so it is not a Rust `String`.
    String(Vec<u16>),
    Other,
}

/// The Mojo connector of a bound port (`mojo::Connector` in C++): the message
/// pipe, read and written in one thread.
pub trait Connector {
    /// `connector_->is_valid()`.
    fn is_valid(&self) -> bool;
    /// `connector_->Accept(&mojo_message)`: sends one message to the peer. Returns
    /// false if the message was not accepted.
    fn accept(&mut self, message: WireMessage) -> bool;
    /// `connector_->PassMessagePipe()`: takes the pipe out of the connector. The
    /// connector is not used after this.
    fn pass_message_pipe(&mut self) -> ScopedMessagePipeHandle;
}

/// The serialization of a message with its ports: `EncodeWebMessagePayload`,
/// the mojom serialization of `TransferableMessage` and its deserialization.
pub trait MessageCodec {
    /// Serializes `data` with the ports and the sender agent cluster ID.
    fn serialize(
        &self,
        data: &[u16],
        ports: Vec<MessagePortDescriptor>,
        sender_agent_cluster_id: Option<UnguessableToken>,
    ) -> WireMessage;
    /// Deserializes a message. Returns `None` if it is malformed.
    fn deserialize(
        &self,
        message: WireMessage,
    ) -> Option<(WebMessagePayload, Vec<MessagePortDescriptor>)>;
}

/// A very simple message format, as in C++: the text of the message and the
/// ports that it carries.
#[derive(Default)]
pub struct Message {
    /// A UTF-16 message.
    pub data: Vec<u16>,
    /// Other message ports that are to be transmitted as part of this message.
    pub ports: Vec<WebMessagePort>,
}

impl Message {
    /// `Message(const std::u16string& data)`.
    pub fn new(data: Vec<u16>) -> Self {
        Self {
            data,
            ports: Vec::new(),
        }
    }

    /// `Message(std::vector<WebMessagePort> ports)`.
    pub fn with_ports(ports: Vec<WebMessagePort>) -> Self {
        Self {
            data: Vec::new(),
            ports,
        }
    }

    /// `Message(WebMessagePort&& port)`.
    pub fn with_port(port: WebMessagePort) -> Self {
        Self {
            data: Vec::new(),
            ports: vec![port],
        }
    }

    /// `Message(const std::u16string& data, std::vector<WebMessagePort> ports)`.
    pub fn with_data_and_ports(data: Vec<u16>, ports: Vec<WebMessagePort>) -> Self {
        Self { data, ports }
    }

    /// `Message(const std::u16string& data, WebMessagePort port)`.
    pub fn with_data_and_port(data: Vec<u16>, port: WebMessagePort) -> Self {
        Self {
            data,
            ports: vec![port],
        }
    }
}

/// `WebMessagePort::MessageReceiver`: the interface implemented by receivers.
/// Its methods take `&self`, since the receiver is shared.
pub trait MessageReceiver {
    /// Called for each incoming message. Returns false if the message could not
    /// be handled, in which case the pipe should be torn down and
    /// `on_pipe_error` invoked.
    fn on_message(&self, _message: Message) -> bool {
        false
    }

    /// Invoked when the underlying pipe has experienced an error.
    fn on_pipe_error(&self) {}
}

/// `WebMessagePort::GetEmbedderAgentClusterID()`: one token for the whole
/// process, which identifies the embedder as the sender of its messages.
pub fn embedder_agent_cluster_id() -> UnguessableToken {
    static AGENT_CLUSTER_ID: OnceLock<UnguessableToken> = OnceLock::new();
    *AGENT_CLUSTER_ID.get_or_init(|| UnguessableToken::create(&SystemRandom))
}

/// A lightweight wrapper of a Mojo message pipe, which sends and receives
/// messages with text and a list of ports.
///
/// The port is not thread safe. A port that has a receiver can no longer be
/// transferred (`is_transferable` is false).
pub struct WebMessagePort {
    port: MessagePortDescriptor,
    connector: Option<Box<dyn Connector>>,
    is_closed: bool,
    is_errored: bool,
    is_transferable: bool,
    receiver: Option<Weak<dyn MessageReceiver>>,
    /// The sequence of the receiver, from `SetReceiver`.
    runner: Option<RemotePoster>,
}

impl Default for WebMessagePort {
    /// `WebMessagePort()`: a port that is closed, not valid and not transferable.
    fn default() -> Self {
        Self {
            port: MessagePortDescriptor::default(),
            connector: None,
            is_closed: true,
            is_errored: false,
            is_transferable: false,
            receiver: None,
            runner: None,
        }
    }
}

impl Drop for WebMessagePort {
    /// `~WebMessagePort()`: `CloseIfNecessary()`. Assigning to a port drops the
    /// old value first, which closes it as the C++ move assignment does.
    fn drop(&mut self) {
        self.close_if_necessary();
    }
}

impl WebMessagePort {
    /// `WebMessagePort::CreatePair()`: two ends of a message channel, which are
    /// conjugates of each other.
    pub fn create_pair() -> (WebMessagePort, WebMessagePort) {
        let mut pair = MessagePortDescriptorPair::new_channel();
        (
            Self::new_transferable(pair.take_port0()),
            Self::new_transferable(pair.take_port1()),
        )
    }

    /// `WebMessagePort::Create(MessagePortDescriptor port)`: wraps one end of a
    /// message channel. The pipe must be valid and not entangled.
    pub fn create(port: MessagePortDescriptor) -> WebMessagePort {
        debug_assert!(port.is_valid());
        debug_assert!(!port.is_entangled());
        Self::new_transferable(port)
    }

    /// `WebMessagePort(MessagePortDescriptor&& port)`: the private constructor
    /// that wraps a port that a message carried.
    fn new_transferable(port: MessagePortDescriptor) -> WebMessagePort {
        debug_assert!(port.is_valid());
        WebMessagePort {
            port,
            connector: None,
            is_closed: false,
            is_errored: false,
            is_transferable: true,
            receiver: None,
            runner: None,
        }
    }

    /// `SetReceiver(receiver, runner)`. `bind` takes the pipe handle of the port
    /// and makes the connector of the port from it, as `mojo::Connector` does.
    /// Once a receiver is set, the port is no longer transferable.
    ///
    /// # Panics
    ///
    /// Panics if the port is not valid, has a receiver already, or is closed,
    /// errored or not transferable, as the C++ checks do.
    pub fn set_receiver(
        &mut self,
        receiver: &Rc<dyn MessageReceiver>,
        runner: RemotePoster,
        bind: impl FnOnce(ScopedMessagePipeHandle) -> Box<dyn Connector>,
    ) {
        assert!(self.port.is_valid());
        assert!(self.connector.is_none());
        assert!(!self.is_closed);
        assert!(!self.is_errored);
        assert!(self.is_transferable);
        self.is_transferable = false;
        self.receiver = Some(Rc::downgrade(receiver));
        self.runner = Some(runner);
        self.connector = Some(bind(self.port.take_handle_to_entangle_with_embedder()));
    }

    /// `ClearReceiver()`: the pipe goes back to the port, and incoming messages
    /// are queued until a receiver is set again.
    pub fn clear_receiver(&mut self) {
        let Some(mut connector) = self.connector.take() else {
            return;
        };
        self.port
            .give_disentangled_handle(connector.pass_message_pipe());
        drop(connector);
        self.receiver = None;
    }

    /// `HasReceiver()`.
    pub fn has_receiver(&self) -> bool {
        self.receiver.is_some()
    }

    /// `receiver()`: the receiver, or `None` if there is none or it was dropped.
    pub fn receiver(&self) -> Option<Rc<dyn MessageReceiver>> {
        self.receiver.as_ref().and_then(Weak::upgrade)
    }

    /// `GetTaskRunner()`: the sequence of the receiver, or `None` if the port has
    /// no connector.
    pub fn get_task_runner(&self) -> Option<&RemotePoster> {
        self.connector.as_ref()?;
        self.runner.as_ref()
    }

    /// `CanPostMessage()`: true if a receiver is set and the pipe is open and not
    /// in an error state.
    pub fn can_post_message(&self) -> bool {
        self.connector
            .as_ref()
            .is_some_and(|connector| connector.is_valid())
            && !self.is_closed
            && !self.is_errored
            && self.receiver.is_some()
    }

    /// `PostMessage(Message&& message)`. Returns false, and drops the message,
    /// if the port cannot post. `codec` serializes the message.
    ///
    /// # Panics
    ///
    /// Panics if the connector does not accept the message, as the C++ `CHECK`
    /// does.
    pub fn post_message(&mut self, message: Message, codec: &dyn MessageCodec) -> bool {
        if !self.can_post_message() {
            return false;
        }
        let Message { data, mut ports } = message;
        let ports: Vec<MessagePortDescriptor> =
            ports.iter_mut().map(WebMessagePort::pass_port).collect();
        let wire = codec.serialize(&data, ports, Some(embedder_agent_cluster_id()));
        let accepted = match self.connector.as_mut() {
            Some(connector) => connector.accept(wire),
            None => false,
        };
        assert!(accepted, "the connector must accept a serialized message");
        true
    }

    /// `IsValid()`: true if the port is bound to a valid pipe.
    pub fn is_valid(&self) -> bool {
        match &self.connector {
            Some(connector) => connector.is_valid(),
            None => self.port.is_valid(),
        }
    }

    /// `is_closed()`.
    pub fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// `is_errored()`.
    pub fn is_errored(&self) -> bool {
        self.is_errored
    }

    /// `is_transferable()`: true for a new port, false once `set_receiver` was
    /// called.
    pub fn is_transferable(&self) -> bool {
        self.is_transferable
    }

    /// `Close()`: closes the port and clears its receiver. The error state is kept.
    pub fn close(&mut self) {
        self.close_if_necessary();
    }

    /// `Reset()`: like `close`, and the closed, errored and transferable states
    /// go back to their defaults.
    pub fn reset(&mut self) {
        self.close_if_necessary();
        self.is_closed = true;
        self.is_errored = false;
        self.is_transferable = false;
    }

    /// `PassPort()`: passes out the port descriptor. The port is reset afterwards.
    ///
    /// # Panics
    ///
    /// Panics if the port is not transferable, as the C++ `DCHECK` does in debug
    /// builds.
    pub fn pass_port(&mut self) -> MessagePortDescriptor {
        debug_assert!(self.is_transferable);
        self.clear_receiver();
        let port = std::mem::take(&mut self.port);
        self.reset();
        port
    }

    /// `AcceptIncoming` of `WebMessagePort::Accept`, called by the owner of the
    /// pipe with each message on the sequence of the receiver. Returns false if
    /// the message is malformed or not a string, in which case the pipe should be
    /// torn down.
    pub fn accept_incoming(&mut self, message: WireMessage, codec: &dyn MessageCodec) -> bool {
        debug_assert!(self.receiver.is_some());
        debug_assert!(!self.is_transferable);
        let Some((payload, ports)) = codec.deserialize(message) else {
            return false;
        };
        let data = match payload {
            WebMessagePayload::String(data) => data,
            WebMessagePayload::Other => return false,
        };
        let ports = ports
            .into_iter()
            .map(WebMessagePort::new_transferable)
            .collect();
        let message = Message { data, ports };
        match self.receiver() {
            Some(receiver) => receiver.on_message(message),
            None => false,
        }
    }

    /// `OnPipeError()`, called by the owner of the pipe when its peer closed or
    /// failed. The receiver is told only once.
    pub fn on_pipe_error(&mut self) {
        debug_assert!(!self.is_transferable);
        if self.is_errored {
            return;
        }
        self.is_errored = true;
        if let Some(receiver) = self.receiver() {
            receiver.on_pipe_error();
        }
    }

    /// `CloseIfNecessary()`.
    fn close_if_necessary(&mut self) {
        if self.is_closed {
            return;
        }
        self.is_closed = true;
        self.clear_receiver();
        self.port.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use third_party_blink_s1::message_port_descriptor::MessagePipeEnd;

    /// A pipe handle that is not connected to anything.
    fn fresh_handle() -> ScopedMessagePipeHandle {
        let queue = TaskQueue::default();
        let (remote, _receiver) = bindings::pipe::<dyn MessagePipeEnd>(&queue);
        ScopedMessagePipeHandle::from_remote(remote)
    }

    /// One end of a fake message pipe: what the peer has sent, and whether the
    /// peer is gone.
    #[derive(Default)]
    struct Side {
        inbox: VecDeque<WireMessage>,
        /// Our connector was dropped.
        closed: bool,
        /// The connector of the peer was dropped.
        peer_closed: bool,
    }

    /// The connector of a fake pipe end. Messages go to the inbox of the peer.
    struct FakeConnector {
        mine: Rc<RefCell<Side>>,
        peer: Rc<RefCell<Side>>,
    }

    impl Connector for FakeConnector {
        fn is_valid(&self) -> bool {
            !self.mine.borrow().closed
        }

        fn accept(&mut self, message: WireMessage) -> bool {
            if !self.is_valid() {
                return false;
            }
            self.peer.borrow_mut().inbox.push_back(message);
            true
        }

        fn pass_message_pipe(&mut self) -> ScopedMessagePipeHandle {
            fresh_handle()
        }
    }

    impl Drop for FakeConnector {
        fn drop(&mut self) {
            self.mine.borrow_mut().closed = true;
            self.peer.borrow_mut().peer_closed = true;
        }
    }

    /// Creates the two ends of a fake pipe.
    fn fake_pipe() -> (Rc<RefCell<Side>>, Rc<RefCell<Side>>) {
        (
            Rc::new(RefCell::new(Side::default())),
            Rc::new(RefCell::new(Side::default())),
        )
    }

    /// Binds `port` to a fake connector on `mine`, with `peer` as the other end.
    fn bind(
        port: &mut WebMessagePort,
        receiver: &Rc<dyn MessageReceiver>,
        mine: &Rc<RefCell<Side>>,
        peer: &Rc<RefCell<Side>>,
    ) {
        let connector = FakeConnector {
            mine: mine.clone(),
            peer: peer.clone(),
        };
        port.set_receiver(receiver, TaskQueue::default().remote_poster(), |_handle| {
            Box::new(connector)
        });
    }

    /// Delivers what the peer sent to `port`, then the pipe error if the peer is
    /// gone. This replaces the run loop of the C++ test.
    fn pump(port: &mut WebMessagePort, side: &Rc<RefCell<Side>>, codec: &dyn MessageCodec) {
        loop {
            let next = side.borrow_mut().inbox.pop_front();
            let Some(message) = next else {
                break;
            };
            assert!(port.accept_incoming(message, codec));
        }
        if side.borrow().peer_closed {
            port.on_pipe_error();
        }
    }

    /// A codec for text only. The first byte tells a string (0) from another
    /// kind of payload (1), and the string follows as UTF-16 code units.
    struct StringCodec;

    impl MessageCodec for StringCodec {
        fn serialize(
            &self,
            data: &[u16],
            ports: Vec<MessagePortDescriptor>,
            sender_agent_cluster_id: Option<UnguessableToken>,
        ) -> WireMessage {
            let mut bytes = vec![0u8];
            for unit in data {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            WireMessage {
                data: bytes,
                sender_agent_cluster_id,
                ports,
            }
        }

        fn deserialize(
            &self,
            message: WireMessage,
        ) -> Option<(WebMessagePayload, Vec<MessagePortDescriptor>)> {
            let (tag, rest) = message.data.split_first()?;
            let payload = match *tag {
                0 => {
                    if rest.len() % 2 != 0 {
                        return None;
                    }
                    WebMessagePayload::String(
                        rest.chunks_exact(2)
                            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                            .collect(),
                    )
                }
                1 => WebMessagePayload::Other,
                _ => return None,
            };
            Some((payload, message.ports))
        }
    }

    /// A receiver that records each message and each pipe error.
    #[derive(Default)]
    struct MockReceiver {
        /// The text and the number of ports of each message.
        messages: RefCell<Vec<(Vec<u16>, usize)>>,
        pipe_errors: Cell<usize>,
    }

    impl MessageReceiver for MockReceiver {
        fn on_message(&self, message: Message) -> bool {
            self.messages
                .borrow_mut()
                .push((message.data, message.ports.len()));
            true
        }

        fn on_pipe_error(&self) {
            self.pipe_errors.set(self.pipe_errors.get() + 1);
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `WebMessagePortTest.EndToEnd`.
    #[test]
    fn end_to_end() {
        let codec = StringCodec;
        // Create a dummy pipe and ensure it behaves as expected.
        let mut port0 = WebMessagePort::default();
        assert!(!port0.is_valid());
        assert!(!port0.is_errored());
        assert!(port0.is_closed());
        assert!(!port0.is_transferable());
        assert!(!port0.has_receiver());
        assert!(!port0.can_post_message());

        // Create a pipe.
        let (first, second) = WebMessagePort::create_pair();
        port0 = first;
        let mut port1 = second;

        assert!(port0.is_valid());
        assert!(!port0.is_errored());
        assert!(!port0.is_closed());
        assert!(port0.is_transferable());
        assert!(!port0.has_receiver());
        assert!(!port0.can_post_message());
        assert!(port1.is_valid());
        assert!(!port1.is_errored());
        assert!(!port1.is_closed());
        assert!(port1.is_transferable());
        assert!(!port1.has_receiver());
        assert!(!port1.can_post_message());

        // And bind both endpoints to distinct receivers. The ports should remain
        // valid but no longer be transferable.
        let receiver0_mock = Rc::new(MockReceiver::default());
        let receiver1_mock = Rc::new(MockReceiver::default());
        let receiver0: Rc<dyn MessageReceiver> = receiver0_mock.clone();
        let receiver1: Rc<dyn MessageReceiver> = receiver1_mock.clone();
        let (side0, side1) = fake_pipe();
        bind(&mut port0, &receiver0, &side0, &side1);
        bind(&mut port1, &receiver1, &side1, &side0);

        assert!(port0.is_valid());
        assert!(!port0.is_errored());
        assert!(!port0.is_closed());
        assert!(!port0.is_transferable());
        assert!(port0.has_receiver());
        assert!(port0.can_post_message());
        assert!(port1.is_valid());
        assert!(!port1.is_errored());
        assert!(!port1.is_closed());
        assert!(!port1.is_transferable());
        assert!(port1.has_receiver());
        assert!(port1.can_post_message());

        // Send a simple string-only message one way from port 0 to port 1.
        let message = utf16("foo");
        assert!(port0.post_message(Message::new(message.clone()), &codec));
        pump(&mut port1, &side1, &codec);
        assert_eq!(
            *receiver1_mock.messages.borrow(),
            vec![(message.clone(), 0)]
        );
        assert!(receiver0_mock.messages.borrow().is_empty());

        // Send a message the other way (from 1 to 0) with a port.
        let (pipe2_first, _pipe2_second) = WebMessagePort::create_pair();
        assert!(port1.post_message(
            Message::with_data_and_port(message.clone(), pipe2_first),
            &codec
        ));
        pump(&mut port0, &side0, &codec);
        assert_eq!(*receiver0_mock.messages.borrow(), vec![(message, 1)]);

        // Close one end of the pipe and expect the other end to get an error.
        port0.close();
        assert!(!port0.is_valid());
        assert!(!port0.is_errored());
        assert!(port0.is_closed());
        assert!(!port0.is_transferable());
        assert!(!port0.has_receiver());
        assert!(!port0.can_post_message());
        pump(&mut port1, &side1, &codec);
        assert!(port1.is_valid());
        assert!(port1.is_errored());
        assert!(!port1.is_closed());
        assert!(!port1.is_transferable());
        assert!(port1.has_receiver());
        assert!(!port1.can_post_message());
        assert_eq!(receiver1_mock.pipe_errors.get(), 1);

        // Reset the pipe and expect it to go back to a fully default state.
        port1.reset();
        assert!(!port1.is_valid());
        assert!(!port1.is_errored());
        assert!(port1.is_closed());
        assert!(!port1.is_transferable());
        assert!(!port1.has_receiver());
        assert!(!port1.can_post_message());
    }

    /// `WebMessagePortTest.MoveAssignToConnectedPort`.
    #[test]
    fn move_assign_to_connected_port() {
        // Create a pipe.
        let (first, second) = WebMessagePort::create_pair();
        let mut port0 = first;
        let mut port1 = second;

        // And bind both endpoints to distinct receivers.
        let receiver0_mock = Rc::new(MockReceiver::default());
        let receiver1_mock = Rc::new(MockReceiver::default());
        let receiver0: Rc<dyn MessageReceiver> = receiver0_mock.clone();
        let receiver1: Rc<dyn MessageReceiver> = receiver1_mock.clone();
        let (side0, side1) = fake_pipe();
        bind(&mut port0, &receiver0, &side0, &side1);
        bind(&mut port1, &receiver1, &side1, &side0);

        // Move assign a new port into the open one. This closes the open port,
        // which the remote half sees as a connection error.
        port0 = WebMessagePort::default();
        pump(&mut port1, &side1, &StringCodec);
        assert_eq!(receiver1_mock.pipe_errors.get(), 1);
        assert!(receiver0_mock.messages.borrow().is_empty());
        assert!(!port0.is_valid());
    }

    /// A message whose payload is not a string is refused, as in the C++ code.
    #[test]
    fn accept_refuses_non_string_payload() {
        let (_first, second) = WebMessagePort::create_pair();
        let mut port = second;
        let receiver_mock = Rc::new(MockReceiver::default());
        let receiver: Rc<dyn MessageReceiver> = receiver_mock.clone();
        let (side0, side1) = fake_pipe();
        bind(&mut port, &receiver, &side1, &side0);
        let other = WireMessage {
            data: vec![1],
            ..Default::default()
        };
        assert!(!port.accept_incoming(other, &StringCodec));
        assert!(receiver_mock.messages.borrow().is_empty());
    }
}
