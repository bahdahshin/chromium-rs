// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cast/message_port/cast/message_port_cast.h` and `.cc`.
//!
//! `MessagePortCast` is the platform implementation of
//! `cast_api_bindings::MessagePort` (the trait [`MessagePort`] of
//! `components_viz_s4::message_port`) on top of a Blink `WebMessagePort`.
//!
//! Differences from the C++ that the Rust needs, because the C++ globals are
//! not in any crate:
//!
//! - The message codec (`EncodeWebMessagePayload` and the mojom serialization)
//!   and the Mojo connector that binds the pipe are passed in: see
//!   [`MessageCodec`] and [`ConnectorFactory`]. The C++ uses the process-wide
//!   ones.
//! - The sequence of the receiver is the [`RemotePoster`] passed in, where C++
//!   uses `SequencedTaskRunner::GetCurrentDefault()`.
//! - The owner of the pipe calls [`MessagePortCast::deliver_incoming_message`]
//!   and [`MessagePortCast::deliver_pipe_error`] where the connector callbacks
//!   run in C++.
//! - The C++ `static_cast` of `FromMessagePort` is a lookup of the ports made
//!   on this thread, by their address. A port that was not made by this module
//!   is not found.
//! - A receiver runs with no borrow of the `WebMessagePort` held, so it may
//!   post, close or check `can_post_message` on its own port while a message
//!   or a pipe error is delivered, as in C++.
//! - Incoming messages are read with the steps of
//!   `WebMessagePort::accept_incoming`, without its `&mut` borrow, because that
//!   method calls the receiver while it holds the borrow. A pipe error is
//!   recorded here, in `errored`, for the same reason.

use chromium_base::task::RemotePoster;
use components_viz_s4::message_port::{MessagePort, MessagePortReceiver, Port};
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use third_party_blink_s1::message_port_descriptor::MessagePortDescriptor;
use third_party_blink_s4::web_message_port::{
    Connector, Message, MessageCodec, MessageReceiver, WebMessagePayload, WebMessagePort,
    WireMessage,
};

/// Makes the Mojo connector of a port from its pipe. It is the
/// `mojo::Connector` of the C++ `WebMessagePort::SetReceiver`.
pub trait ConnectorFactory {
    /// Binds `pipe` to a connector.
    fn bind(&self, pipe: ScopedMessagePipeHandle) -> Box<dyn Connector>;
}

thread_local! {
    /// The ports made on this thread, by address. A port removes its entry
    /// when it is dropped.
    static PORTS: RefCell<BTreeMap<usize, Weak<MessagePortCast>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// `cast_api_bindings::MessagePortCast`: one end of a message channel.
pub struct MessagePortCast {
    port: RefCell<WebMessagePort>,
    codec: Rc<dyn MessageCodec>,
    connector_factory: Rc<dyn ConnectorFactory>,
    task_runner: RemotePoster,
    /// `receiver_`: not owned, as in C++.
    receiver: RefCell<Option<Weak<dyn MessagePortReceiver>>>,
    /// `is_errored_`: set by [`MessagePortCast::deliver_pipe_error`], which
    /// does not go through the `WebMessagePort`, so that no borrow of it is
    /// held while the receiver runs.
    errored: Cell<bool>,
    /// The `WebMessagePort::MessageReceiver` of this port. It holds only a
    /// `Weak` reference to the port, so the port owns it without a cycle.
    receiver_target: Rc<ReceiverTarget>,
}

/// Forwards the calls of the `WebMessagePort` to the port.
struct ReceiverTarget(Weak<MessagePortCast>);

impl MessageReceiver for ReceiverTarget {
    fn on_message(&self, message: Message) -> bool {
        match self.0.upgrade() {
            Some(port) => port.on_message(message),
            None => false,
        }
    }

    fn on_pipe_error(&self) {
        if let Some(port) = self.0.upgrade() {
            port.deliver_pipe_error();
        }
    }
}

impl MessagePortCast {
    /// The port of `port`, with the codec, the connector factory and the
    /// sequence of its receiver.
    fn new(
        port: WebMessagePort,
        codec: Rc<dyn MessageCodec>,
        connector_factory: Rc<dyn ConnectorFactory>,
        task_runner: RemotePoster,
    ) -> Rc<Self> {
        let cast = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            port: RefCell::new(port),
            codec,
            connector_factory,
            task_runner,
            receiver: RefCell::new(None),
            errored: Cell::new(false),
            receiver_target: Rc::new(ReceiverTarget(weak.clone())),
        });
        PORTS.with(|ports| {
            ports
                .borrow_mut()
                .insert(Rc::as_ptr(&cast) as usize, Rc::downgrade(&cast));
        });
        cast
    }

    /// `MessagePortCast::CreatePair`: the client and the server ends of a
    /// channel.
    pub fn create_pair(
        codec: Rc<dyn MessageCodec>,
        connector_factory: Rc<dyn ConnectorFactory>,
        task_runner: RemotePoster,
    ) -> (Port, Port) {
        let (client, server) = WebMessagePort::create_pair();
        (
            Self::create(
                client,
                Rc::clone(&codec),
                Rc::clone(&connector_factory),
                task_runner.clone(),
            ),
            Self::create(server, codec, connector_factory, task_runner),
        )
    }

    /// `MessagePortCast::Create(WebMessagePort&&)`.
    pub fn create(
        port: WebMessagePort,
        codec: Rc<dyn MessageCodec>,
        connector_factory: Rc<dyn ConnectorFactory>,
        task_runner: RemotePoster,
    ) -> Port {
        Self::new(port, codec, connector_factory, task_runner)
    }

    /// `MessagePortCast::Create(MessagePortDescriptor&&)`.
    pub fn create_from_descriptor(
        port_descriptor: MessagePortDescriptor,
        codec: Rc<dyn MessageCodec>,
        connector_factory: Rc<dyn ConnectorFactory>,
        task_runner: RemotePoster,
    ) -> Port {
        Self::create(
            WebMessagePort::create(port_descriptor),
            codec,
            connector_factory,
            task_runner,
        )
    }

    /// `MessagePortCast::FromMessagePort`: the implementation of `port`, if it
    /// was made by this module on this thread.
    pub fn from_message_port(port: &Port) -> Option<Rc<Self>> {
        let key = port.identity() as usize;
        PORTS.with(|ports| ports.borrow().get(&key).and_then(Weak::upgrade))
    }

    /// `TakePort()`: takes the platform port out, and leaves this object
    /// without one. Returns a default port if the port is in use.
    pub fn take_port(&self) -> WebMessagePort {
        match self.port.try_borrow_mut() {
            Ok(mut port) => std::mem::take(&mut *port),
            Err(_) => WebMessagePort::default(),
        }
    }

    /// Delivers a message that arrived on the pipe. The owner of the connector
    /// calls it on the sequence of the receiver. Returns false if the message is
    /// malformed, if the port has no receiver, or if the port is in use.
    ///
    /// The port is borrowed only to read its receiver. The steps are those of
    /// `WebMessagePort::accept_incoming`, which is not called, because it runs
    /// the receiver while it holds `&mut` of the port.
    pub fn deliver_incoming_message(&self, message: WireMessage) -> bool {
        let Some((payload, ports)) = self.codec.deserialize(message) else {
            return false;
        };
        let data = match payload {
            WebMessagePayload::String(data) => data,
            WebMessagePayload::Other => return false,
        };
        let receiver = match self.port.try_borrow() {
            Ok(port) => port.receiver(),
            Err(_) => return false,
        };
        // The ports of a message are fresh, and each one is a `WebMessagePort`
        // of its own, as in `accept_incoming`.
        let ports = ports.into_iter().map(WebMessagePort::create).collect();
        let message = Message { data, ports };
        match receiver {
            Some(receiver) => receiver.on_message(message),
            None => false,
        }
    }

    /// Reports an error of the pipe. The owner of the connector calls it on the
    /// sequence of the receiver. The receiver is told once, and no borrow of the
    /// port is held while it runs.
    pub fn deliver_pipe_error(&self) {
        if self.errored.replace(true) {
            return;
        }
        let receiver = self.receiver.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(receiver) = receiver {
            receiver.on_pipe_error();
        }
    }

    /// `WebMessagePort::MessageReceiver::OnMessage`.
    fn on_message(&self, message: Message) -> bool {
        // `UTF16ToUTF8` fails on an unpaired surrogate, and the message is
        // dropped then.
        let Ok(text) = String::from_utf16(&message.data) else {
            return false;
        };
        let transferables: Vec<Port> = message
            .ports
            .into_iter()
            .map(|port| {
                Self::create(
                    port,
                    Rc::clone(&self.codec),
                    Rc::clone(&self.connector_factory),
                    self.task_runner.clone(),
                )
            })
            .collect();
        let receiver = self.receiver.borrow().as_ref().and_then(Weak::upgrade);
        match receiver {
            Some(receiver) => receiver.on_message(text.as_bytes(), transferables),
            // `DCHECK(receiver_)` in C++: a message needs a receiver.
            None => false,
        }
    }
}

impl Drop for MessagePortCast {
    fn drop(&mut self) {
        let key = self as *const Self as usize;
        PORTS.with(|ports| {
            ports.borrow_mut().remove(&key);
        });
    }
}

impl MessagePort for MessagePortCast {
    fn post_message(&self, message: &[u8]) -> bool {
        self.post_message_with_transferables(message, Vec::new())
    }

    fn post_message_with_transferables(&self, message: &[u8], ports: Vec<Port>) -> bool {
        // Every port is checked before any is taken, so that a refused message
        // leaves the ports that it names in place.
        let mut casts = Vec::with_capacity(ports.len());
        for port in &ports {
            let Some(cast) = Self::from_message_port(port) else {
                return false;
            };
            casts.push(cast);
        }
        let transferables: Vec<WebMessagePort> =
            casts.iter().map(|cast| cast.take_port()).collect();
        // `UTF8ToUTF16`: invalid bytes become U+FFFD.
        let data: Vec<u16> = String::from_utf8_lossy(message).encode_utf16().collect();
        let web_message = Message::with_data_and_ports(data, transferables);
        if self.errored.get() {
            return false;
        }
        match self.port.try_borrow_mut() {
            Ok(mut port) => {
                debug_assert!(port.is_valid());
                port.post_message(web_message, &*self.codec)
            }
            Err(_) => false,
        }
    }

    fn set_receiver(&self, receiver: Weak<dyn MessagePortReceiver>) {
        debug_assert!(self.receiver.borrow().is_none());
        *self.receiver.borrow_mut() = Some(receiver);
        let target: Rc<dyn MessageReceiver> = self.receiver_target.clone();
        let factory = Rc::clone(&self.connector_factory);
        // The port is taken out of its cell while the caller's factory binds
        // the connector, so that no borrow is held during that call.
        let mut port = std::mem::take(&mut *self.port.borrow_mut());
        port.set_receiver(&target, self.task_runner.clone(), move |pipe| {
            factory.bind(pipe)
        });
        *self.port.borrow_mut() = port;
    }

    fn close(&self) {
        if let Ok(mut port) = self.port.try_borrow_mut() {
            port.close();
        }
    }

    fn can_post_message(&self) -> bool {
        if self.errored.get() {
            return false;
        }
        match self.port.try_borrow() {
            Ok(port) => port.can_post_message(),
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use std::collections::VecDeque;

    /// Codes a message as its UTF-16 units, in little-endian bytes, with its
    /// ports kept as they are.
    struct TestCodec;

    impl MessageCodec for TestCodec {
        fn serialize(
            &self,
            data: &[u16],
            ports: Vec<MessagePortDescriptor>,
            sender_agent_cluster_id: Option<chromium_base::token::UnguessableToken>,
        ) -> WireMessage {
            WireMessage {
                data: data.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
                sender_agent_cluster_id,
                ports,
            }
        }

        fn deserialize(
            &self,
            message: WireMessage,
        ) -> Option<(
            third_party_blink_s4::web_message_port::WebMessagePayload,
            Vec<MessagePortDescriptor>,
        )> {
            if !message.data.len().is_multiple_of(2) {
                return None;
            }
            let units: Vec<u16> = message
                .data
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            Some((
                third_party_blink_s4::web_message_port::WebMessagePayload::String(units),
                message.ports,
            ))
        }
    }

    /// The pipes of the test connectors: the wire messages that each side sent,
    /// waiting to be delivered to the other side.
    #[derive(Default)]
    struct Wire {
        /// Messages sent by side 0 and side 1, in order.
        sent: RefCell<VecDeque<(usize, WireMessage)>>,
    }

    /// A connector that puts its messages on the wire, and is valid until closed.
    struct TestConnector {
        side: usize,
        wire: Rc<Wire>,
    }

    impl Connector for TestConnector {
        fn is_valid(&self) -> bool {
            true
        }

        fn accept(&mut self, message: WireMessage) -> bool {
            self.wire.sent.borrow_mut().push_back((self.side, message));
            true
        }

        fn pass_message_pipe(&mut self) -> ScopedMessagePipeHandle {
            ScopedMessagePipeHandle::default()
        }
    }

    /// Makes the connectors of the two sides. Side 0 is the client end of the
    /// pair that `create_pair` makes, and side 1 is the server end.
    struct TestConnectorFactory {
        wire: Rc<Wire>,
        next_side: RefCell<usize>,
    }

    impl ConnectorFactory for TestConnectorFactory {
        fn bind(&self, _pipe: ScopedMessagePipeHandle) -> Box<dyn Connector> {
            let side = {
                let mut next = self.next_side.borrow_mut();
                let side = *next;
                *next += 1;
                side
            };
            Box::new(TestConnector {
                side,
                wire: Rc::clone(&self.wire),
            })
        }
    }

    /// The receiver of the tests: records the messages, with the number of ports
    /// that each one carried.
    #[derive(Default)]
    struct RecordingReceiver {
        messages: RefCell<Vec<(Vec<u8>, usize)>>,
        pipe_errors: RefCell<usize>,
    }

    impl MessagePortReceiver for RecordingReceiver {
        fn on_message(&self, message: &[u8], ports: Vec<Port>) -> bool {
            self.messages
                .borrow_mut()
                .push((message.to_vec(), ports.len()));
            true
        }

        fn on_pipe_error(&self) {
            *self.pipe_errors.borrow_mut() += 1;
        }
    }

    /// Delivers the messages on the wire to the other side, until none is left.
    fn deliver_all(wire: &Wire, ends: &[&MessagePortCast]) {
        loop {
            let next = wire.sent.borrow_mut().pop_front();
            let Some((side, message)) = next else {
                break;
            };
            let other = ends.get(1 - side).expect("two sides");
            assert!(other.deliver_incoming_message(message));
        }
    }

    /// A pair of ports with their receivers, and the wire between them.
    struct Pair {
        _queue: TaskQueue,
        wire: Rc<Wire>,
        client: Port,
        server: Port,
        client_receiver: Rc<RecordingReceiver>,
        server_receiver: Rc<RecordingReceiver>,
    }

    fn make_pair() -> Pair {
        let queue = TaskQueue::default();
        let wire = Rc::new(Wire::default());
        let factory: Rc<dyn ConnectorFactory> = Rc::new(TestConnectorFactory {
            wire: Rc::clone(&wire),
            next_side: RefCell::new(0),
        });
        let (client, server) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());
        let client_receiver = Rc::new(RecordingReceiver::default());
        let server_receiver = Rc::new(RecordingReceiver::default());
        let client_dyn: Rc<dyn MessagePortReceiver> = client_receiver.clone();
        let server_dyn: Rc<dyn MessagePortReceiver> = server_receiver.clone();
        client.set_receiver(Rc::downgrade(&client_dyn));
        server.set_receiver(Rc::downgrade(&server_dyn));
        Pair {
            _queue: queue,
            wire,
            client,
            server,
            client_receiver,
            server_receiver,
        }
    }

    /// A port that is not a cast port.
    struct OtherPort;

    impl MessagePort for OtherPort {
        fn post_message(&self, _message: &[u8]) -> bool {
            false
        }
        fn post_message_with_transferables(&self, _message: &[u8], _ports: Vec<Port>) -> bool {
            false
        }
        fn set_receiver(&self, _receiver: Weak<dyn MessagePortReceiver>) {}
        fn close(&self) {}
        fn can_post_message(&self) -> bool {
            false
        }
    }

    fn cast(port: &Port) -> Rc<MessagePortCast> {
        MessagePortCast::from_message_port(port).expect("the port is a cast port")
    }

    #[test]
    fn message_is_delivered_in_both_directions() {
        let pair = make_pair();
        let client = cast(&pair.client);
        let server = cast(&pair.server);

        assert!(pair.client.can_post_message());
        assert!(pair.client.post_message(b"hello"));
        assert!(pair.server.post_message(b"world"));
        deliver_all(&pair.wire, &[&client, &server]);

        assert_eq!(
            *pair.server_receiver.messages.borrow(),
            vec![(b"hello".to_vec(), 0)]
        );
        assert_eq!(
            *pair.client_receiver.messages.borrow(),
            vec![(b"world".to_vec(), 0)]
        );
    }

    #[test]
    fn invalid_utf8_is_sent_as_replacement_characters() {
        let pair = make_pair();
        let client = cast(&pair.client);
        let server = cast(&pair.server);

        assert!(pair.client.post_message(&[b'a', 0xFF, b'b']));
        deliver_all(&pair.wire, &[&client, &server]);

        assert_eq!(
            *pair.server_receiver.messages.borrow(),
            vec![("a\u{FFFD}b".as_bytes().to_vec(), 0)]
        );
    }

    #[test]
    fn port_without_receiver_cannot_post() {
        let queue = TaskQueue::default();
        let wire = Rc::new(Wire::default());
        let factory: Rc<dyn ConnectorFactory> = Rc::new(TestConnectorFactory {
            wire,
            next_side: RefCell::new(0),
        });
        let (client, _server) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());

        assert!(!client.can_post_message());
        assert!(!client.post_message(b"dropped"));
    }

    #[test]
    fn take_port_leaves_the_object_without_a_port() {
        let pair = make_pair();
        let client = cast(&pair.client);

        let taken = client.take_port();

        assert!(taken.is_valid());
        assert!(!pair.client.can_post_message());
    }

    #[test]
    fn from_message_port_rejects_other_ports() {
        let other: Port = Rc::new(OtherPort);

        assert!(MessagePortCast::from_message_port(&other).is_none());
    }

    #[test]
    fn refused_message_keeps_the_transferred_ports_in_place() {
        let pair = make_pair();
        let queue = TaskQueue::default();
        let factory: Rc<dyn ConnectorFactory> = Rc::new(TestConnectorFactory {
            wire: Rc::clone(&pair.wire),
            next_side: RefCell::new(0),
        });
        let (carried, _other_end) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());
        let other: Port = Rc::new(OtherPort);

        // The second port is not a cast port, so the message is refused, and the
        // first port is not taken.
        assert!(!pair
            .client
            .post_message_with_transferables(b"refused", vec![carried.clone(), other]));
        let carried_cast = cast(&carried);
        assert!(carried_cast.port.borrow().is_valid());
    }

    #[test]
    fn transferred_port_is_received_as_a_cast_port() {
        let pair = make_pair();
        let client = cast(&pair.client);
        let server = cast(&pair.server);
        let queue = TaskQueue::default();
        let wire = Rc::clone(&pair.wire);
        let factory: Rc<dyn ConnectorFactory> = Rc::new(TestConnectorFactory {
            wire,
            next_side: RefCell::new(0),
        });
        let (carried, _other_end) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());

        // The carried port is sent with the message, and it is not usable on
        // this side afterwards.
        assert!(pair
            .client
            .post_message_with_transferables(b"with port", vec![carried.clone()]));
        assert!(MessagePortCast::from_message_port(&carried)
            .is_some_and(|port| !port.can_post_message()));
        deliver_all(&pair.wire, &[&client, &server]);

        assert_eq!(
            *pair.server_receiver.messages.borrow(),
            vec![(b"with port".to_vec(), 1)]
        );
    }

    /// A receiver that answers each message on the port it is receiving on,
    /// and records what its port reported during the call.
    struct ReplyingReceiver {
        port: Port,
        seen: RefCell<Vec<Vec<u8>>>,
        can_post_in_callback: Cell<bool>,
        reply_accepted: Cell<bool>,
    }

    impl MessagePortReceiver for ReplyingReceiver {
        fn on_message(&self, message: &[u8], _ports: Vec<Port>) -> bool {
            self.seen.borrow_mut().push(message.to_vec());
            self.can_post_in_callback.set(self.port.can_post_message());
            self.reply_accepted.set(self.port.post_message(b"pong"));
            true
        }

        fn on_pipe_error(&self) {}
    }

    /// A receiver that records each pipe error, what its port reports during
    /// the call, and closes the port during the call.
    struct ErrorReceiver {
        port: Port,
        errors: Cell<usize>,
        can_post_in_error: Cell<bool>,
    }

    impl MessagePortReceiver for ErrorReceiver {
        fn on_message(&self, _message: &[u8], _ports: Vec<Port>) -> bool {
            true
        }

        fn on_pipe_error(&self) {
            self.errors.set(self.errors.get() + 1);
            self.can_post_in_error.set(self.port.can_post_message());
            self.port.close();
        }
    }

    /// A channel whose server end gets the receiver that `make` builds from the
    /// server port. The client end records the messages it gets.
    fn channel_with_server_receiver<R: MessagePortReceiver + 'static>(
        make: impl FnOnce(Port) -> Rc<R>,
    ) -> (Rc<Wire>, Port, Port, Rc<R>, Rc<RecordingReceiver>) {
        let queue = TaskQueue::default();
        let wire = Rc::new(Wire::default());
        let factory: Rc<dyn ConnectorFactory> = Rc::new(TestConnectorFactory {
            wire: Rc::clone(&wire),
            next_side: RefCell::new(0),
        });
        let (client, server) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());
        let client_receiver = Rc::new(RecordingReceiver::default());
        let client_dyn: Rc<dyn MessagePortReceiver> = client_receiver.clone();
        client.set_receiver(Rc::downgrade(&client_dyn));
        let server_receiver = make(server.clone());
        let server_dyn: Rc<dyn MessagePortReceiver> = server_receiver.clone();
        server.set_receiver(Rc::downgrade(&server_dyn));
        (wire, client, server, server_receiver, client_receiver)
    }

    #[test]
    fn receiver_can_reply_on_the_port_it_receives_on() {
        let (wire, client, server, server_receiver, client_receiver) =
            channel_with_server_receiver(|port| {
                Rc::new(ReplyingReceiver {
                    port,
                    seen: RefCell::new(Vec::new()),
                    can_post_in_callback: Cell::new(false),
                    reply_accepted: Cell::new(false),
                })
            });
        let client_cast = cast(&client);
        let server_cast = cast(&server);

        assert!(client.post_message(b"ping"));
        deliver_all(&wire, &[&client_cast, &server_cast]);

        assert_eq!(*server_receiver.seen.borrow(), vec![b"ping".to_vec()]);
        assert!(server_receiver.can_post_in_callback.get());
        assert!(server_receiver.reply_accepted.get());
        assert_eq!(
            *client_receiver.messages.borrow(),
            vec![(b"pong".to_vec(), 0)]
        );
    }

    #[test]
    fn pipe_error_reaches_the_receiver_once_and_the_receiver_may_close() {
        let (_wire, _client, server, server_receiver, _client_receiver) =
            channel_with_server_receiver(|port| {
                Rc::new(ErrorReceiver {
                    port,
                    errors: Cell::new(0),
                    can_post_in_error: Cell::new(true),
                })
            });
        let server_cast = cast(&server);

        server_cast.deliver_pipe_error();
        server_cast.deliver_pipe_error();

        assert_eq!(server_receiver.errors.get(), 1);
        assert!(!server_receiver.can_post_in_error.get());
        assert!(!server.can_post_message());
        assert!(!server.post_message(b"after error"));
    }

    /// A factory that looks at the port while it binds the connector, as a
    /// caller-supplied factory may do.
    struct ProbeFactory {
        wire: Rc<Wire>,
        target: RefCell<Weak<MessagePortCast>>,
        port_was_free: Cell<Option<bool>>,
    }

    impl ConnectorFactory for ProbeFactory {
        fn bind(&self, _pipe: ScopedMessagePipeHandle) -> Box<dyn Connector> {
            if let Some(cast) = self.target.borrow().upgrade() {
                self.port_was_free
                    .set(Some(cast.port.try_borrow_mut().is_ok()));
            }
            Box::new(TestConnector {
                side: 0,
                wire: Rc::clone(&self.wire),
            })
        }
    }

    #[test]
    fn set_receiver_holds_no_borrow_of_the_port_while_the_connector_is_bound() {
        let queue = TaskQueue::default();
        let probe = Rc::new(ProbeFactory {
            wire: Rc::new(Wire::default()),
            target: RefCell::new(Weak::new()),
            port_was_free: Cell::new(None),
        });
        let factory: Rc<dyn ConnectorFactory> = probe.clone();
        let (client, _server) =
            MessagePortCast::create_pair(Rc::new(TestCodec), factory, queue.remote_poster());
        let client_cast = cast(&client);
        *probe.target.borrow_mut() = Rc::downgrade(&client_cast);

        let receiver: Rc<dyn MessagePortReceiver> = Rc::new(RecordingReceiver::default());
        client.set_receiver(Rc::downgrade(&receiver));

        assert_eq!(probe.port_was_free.get(), Some(true));
        assert!(client.can_post_message());
    }
}
