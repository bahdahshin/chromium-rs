// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`CorpSignalStrategy`], ported from
//! `remoting/signaling/corp_signal_strategy_unittest.cc`.
//!
//! The C++ tests use a fake messaging client that overrides the virtual
//! methods. Here it is [`FakeMessagingClient`], which implements
//! [`CorpMessagingClientApi`]. The Jingle conversion is [`FakeConverter`]: it
//! keeps the ids, the addresses and the session id of a message, and the tests
//! need nothing more.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::observers::{CallbackList, Subscription};
use components_sync_s6::signaling::jingle_data_structures::{
    JingleMessage, JingleMessageReply, Payload, ReplyType, SessionInfo,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s6::jingle_message_struct_converter::{
    jabber_id_struct_to_signaling_address, jingle_message_reply_to_struct,
    signaling_address_to_jabber_id_struct,
};
use remoting_host_s12::signal_strategy::{Error, Listener, SignalStrategy, State};
use remoting_protocol_s3::messaging_service::{
    IqPayload, IqStanzaStruct, JingleAction, JingleMessageStruct, PeerMessageStruct, PeerPayload,
    SessionInfoStruct, SystemTestStruct,
};
use remoting_signaling_4::signaling_address::SignalingAddress;

use super::{CorpSignalStrategy, DynListener, JingleMessageStructConverter};
use crate::corp_messaging_client::{CorpMessagingClientApi, DoneCallback, MessageCallback};

const FAKE_LOCAL_CORP_ID: &str = "fake_local_user@domain.com";
const FAKE_REMOTE_CORP_ID: &str = "fake_remote_user@domain.com";
const FAUX_MESSAGING_TOKEN: &str = "ZmF1eF9tZXNzYWdpbmdfdG9rZW4=";
const FAKE_AUTHZ_TOKEN: &str = "ZmFrZV9hdXRoel90b2tlbg==";
const FAKE_TOKEN: &str = "ZmFrZV90b2tlbg==";
const TOKEN1: &str = "dG9rZW4x";
const TOKEN2: &str = "dG9rZW4y";

/// What the fake does when the strategy starts the stream.
#[derive(Clone)]
enum StartAction {
    /// Keeps the callbacks for the test to run.
    Store,
    /// Runs `on_ready` at once.
    Ready,
    /// Runs `on_closed` with the status at once.
    Closed(HttpStatus),
}

/// The corp messaging client of the tests. It records the calls, and the test
/// gives it the incoming messages.
struct FakeMessagingClient {
    callbacks: CallbackList<(SignalingAddress, PeerMessageStruct)>,
    sent: RefCell<Vec<(SignalingAddress, PeerMessageStruct)>>,
    start_action: RefCell<StartAction>,
    stored_ready: RefCell<Option<Box<dyn FnOnce()>>>,
    stored_closed: RefCell<Option<DoneCallback>>,
    stop_count: Cell<u32>,
    receiving: Cell<bool>,
}

impl FakeMessagingClient {
    fn new() -> Self {
        Self {
            callbacks: CallbackList::default(),
            sent: RefCell::new(Vec::new()),
            start_action: RefCell::new(StartAction::Ready),
            stored_ready: RefCell::new(None),
            stored_closed: RefCell::new(None),
            stop_count: Cell::new(0),
            receiving: Cell::new(false),
        }
    }

    /// Gives `message` from `sender` to the registered callbacks, as the corp
    /// client does when the stream delivers a message.
    fn deliver(&self, sender: &str, message: PeerMessageStruct) {
        let pair = (SignalingAddress::from_id(sender), message);
        self.callbacks.notify(&pair);
    }

    /// Runs the ready callback that `start_receiving_messages` kept.
    fn run_stored_ready(&self) {
        let ready = self
            .stored_ready
            .borrow_mut()
            .take()
            .expect("a ready callback is kept");
        ready();
    }

    /// Runs the closed callback that `start_receiving_messages` kept.
    fn run_stored_closed(&self, status: &HttpStatus) {
        let closed = self
            .stored_closed
            .borrow_mut()
            .take()
            .expect("a closed callback is kept");
        closed(status);
    }
}

impl CorpMessagingClientApi for FakeMessagingClient {
    fn register_message_callback(&self, callback: MessageCallback) -> Subscription {
        self.callbacks
            .add(move |pair: &(SignalingAddress, PeerMessageStruct)| callback(&pair.0, &pair.1))
    }

    fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: PeerMessageStruct,
        on_done: DoneCallback,
    ) {
        self.sent
            .borrow_mut()
            .push((destination_address.clone(), message));
        on_done(&HttpStatus::ok_instance().clone());
    }

    fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        let action = self.start_action.borrow().clone();
        match action {
            StartAction::Store => {
                *self.stored_ready.borrow_mut() = Some(on_ready);
                *self.stored_closed.borrow_mut() = Some(on_closed);
            }
            StartAction::Ready => {
                self.receiving.set(true);
                on_ready();
            }
            StartAction::Closed(status) => on_closed(&status),
        }
    }

    fn stop_receiving_messages(&self) {
        self.stop_count.set(self.stop_count.get() + 1);
        self.receiving.set(false);
    }

    fn is_receiving_messages(&self) -> bool {
        self.receiving.get()
    }
}

/// The conversion of the tests. It keeps the id, the addresses and the session
/// id of a message in the IQ stanza, as a Jingle message has them.
struct FakeConverter;

impl JingleMessageStructConverter<()> for FakeConverter {
    fn jingle_message_to_struct(&self, message: &JingleMessage<()>) -> IqStanzaStruct {
        IqStanzaStruct {
            id: message.message_id.clone(),
            sender: signaling_address_to_jabber_id_struct(&message.from),
            receiver: signaling_address_to_jabber_id_struct(&message.to),
            payload: IqPayload::JingleMessage(Box::new(JingleMessageStruct {
                session_id: message.sid.clone(),
                action: JingleAction::SessionInfo(SessionInfoStruct::default()),
                attachments: Vec::new(),
            })),
            ..IqStanzaStruct::default()
        }
    }

    fn jingle_message_from_struct(&self, stanza: &IqStanzaStruct) -> Option<JingleMessage<()>> {
        let IqPayload::JingleMessage(jingle) = &stanza.payload else {
            return None;
        };
        let mut message = JingleMessage::new(
            jabber_id_struct_to_signaling_address(&stanza.receiver),
            Payload::SessionInfo(SessionInfo::default()),
            &jingle.session_id,
        );
        message.message_id = stanza.id.clone();
        message.from = jabber_id_struct_to_signaling_address(&stanza.sender);
        Some(message)
    }
}

/// A listener of the tests. It records the calls. `handles_messages` is what
/// its `on_signaling_message` returns.
#[derive(Default)]
struct TestListener {
    handles_messages: bool,
    state_history: Vec<State>,
    received_messages: Vec<JingleMessage<()>>,
    received_replies: Vec<JingleMessageReply>,
}

impl TestListener {
    fn handling() -> Self {
        Self {
            handles_messages: true,
            ..Self::default()
        }
    }
}

impl Listener for TestListener {
    type JingleMessage = JingleMessage<()>;
    type JingleMessageReply = JingleMessageReply;

    fn on_signaling_state_changed(&mut self, state: State) {
        self.state_history.push(state);
    }

    fn on_signaling_message(
        &mut self,
        _sender_address: &SignalingAddress,
        message: &JingleMessage<()>,
    ) -> bool {
        self.received_messages.push(message.clone());
        self.handles_messages
    }

    fn on_signaling_reply(
        &mut self,
        _sender_address: &SignalingAddress,
        reply: &JingleMessageReply,
    ) -> bool {
        self.received_replies.push(reply.clone());
        true
    }
}

struct Fixture {
    client: Rc<FakeMessagingClient>,
    strategy: CorpSignalStrategy<()>,
    listener: Rc<RefCell<TestListener>>,
}

impl Fixture {
    fn new() -> Self {
        let client = Rc::new(FakeMessagingClient::new());
        let mut strategy = CorpSignalStrategy::with_messaging_client(
            Rc::clone(&client) as Rc<dyn CorpMessagingClientApi>,
            SignalingAddress::from_id(FAKE_LOCAL_CORP_ID),
            Rc::new(FakeConverter),
        );
        let listener = Rc::new(RefCell::new(TestListener::handling()));
        let listener_dyn: Rc<RefCell<DynListener<()>>> = listener.clone();
        strategy.add_listener(Rc::downgrade(&listener_dyn));
        Self {
            client,
            strategy,
            listener,
        }
    }

    /// Connects with the stream starting as `action` says.
    fn connect_with(&mut self, action: StartAction) {
        *self.client.start_action.borrow_mut() = action;
        self.strategy.connect();
    }

    /// Connects, and the stream is ready at once.
    fn connect_ready(&mut self) {
        self.connect_with(StartAction::Ready);
    }
}

fn jingle_message(message_id: &str, from: &str, to: &str, sid: &str) -> JingleMessage<()> {
    let mut message = JingleMessage::new(
        SignalingAddress::from_id(to),
        Payload::SessionInfo(SessionInfo::default()),
        sid,
    );
    message.message_id = message_id.to_string();
    message.from = SignalingAddress::from_id(from);
    message
}

/// A peer message that carries the Jingle message `message`, with the authz
/// token `token`.
fn peer_message_of(message: &JingleMessage<()>, token: &str) -> PeerMessageStruct {
    let mut iq_stanza = FakeConverter.jingle_message_to_struct(message);
    iq_stanza.messaging_authz_token = token.to_string();
    PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(iq_stanza)),
    }
}

/// The IQ stanza of a message that carries no Jingle message: an empty stanza
/// with only the `xml` text.
fn xml_only_peer_message() -> PeerMessageStruct {
    PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(IqStanzaStruct {
            xml: "<iq>...</iq>".to_string(),
            ..IqStanzaStruct::default()
        })),
    }
}

#[test]
fn connect_and_disconnect() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());
    assert!(fixture.listener.borrow().state_history.is_empty());

    fixture.connect_ready();

    assert_eq!(
        fixture.listener.borrow().state_history,
        vec![State::Connecting, State::Connected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Connected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());

    fixture.strategy.disconnect();

    assert_eq!(fixture.client.stop_count.get(), 1);
    let history = fixture.listener.borrow().state_history.clone();
    assert_eq!(history.len(), 3);
    assert_eq!(history[2], State::Disconnected);
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
}

#[test]
fn start_stream_unauthenticated() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());

    fixture.connect_with(StartAction::Closed(HttpStatus::new(
        Code::UNAUTHENTICATED,
        "unauthenticated".to_string(),
    )));

    assert_eq!(
        fixture.listener.borrow().state_history,
        vec![State::Connecting, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::AuthenticationFailed);
    assert!(fixture.strategy.is_sign_in_error());
}

#[test]
fn start_stream_network_error() {
    let mut fixture = Fixture::new();
    fixture.connect_with(StartAction::Closed(HttpStatus::new(
        Code::UNAVAILABLE,
        "unavailable".to_string(),
    )));

    assert_eq!(
        fixture.listener.borrow().state_history,
        vec![State::Connecting, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(!fixture.strategy.is_sign_in_error());
}

#[test]
fn send_message_populates_structured_fields() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    // An incoming message sets the token.
    let token_message = jingle_message("id1", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture.client.deliver(
        FAKE_REMOTE_CORP_ID,
        peer_message_of(&token_message, FAUX_MESSAGING_TOKEN),
    );

    let outgoing = jingle_message("msg_id", FAKE_LOCAL_CORP_ID, FAKE_REMOTE_CORP_ID, "");
    assert!(fixture.strategy.send_message(outgoing));

    let sent = fixture.client.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, SignalingAddress::from_id(FAUX_MESSAGING_TOKEN));
    let PeerPayload::Iq(iq_stanza) = &sent[0].1.payload else {
        panic!("the message is an IQ stanza");
    };
    assert_eq!(iq_stanza.id, "msg_id");
    assert_eq!(iq_stanza.sender.local_part, "fake_local_user");
    assert_eq!(iq_stanza.receiver.local_part, "fake_remote_user");
}

#[test]
fn send_message_not_connected() {
    let mut fixture = Fixture::new();
    let outgoing = jingle_message("", FAKE_LOCAL_CORP_ID, FAKE_REMOTE_CORP_ID, "");
    assert!(!fixture.strategy.send_message(outgoing));
    assert!(fixture.client.sent.borrow().is_empty());
}

#[test]
fn receive_stanza_success() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    let mut incoming = jingle_message("", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    incoming.message_id = fixture.strategy.get_next_id();
    fixture.client.deliver(
        FAKE_REMOTE_CORP_ID,
        peer_message_of(&incoming, FAKE_AUTHZ_TOKEN),
    );

    let listener = fixture.listener.borrow();
    assert_eq!(listener.received_messages.len(), 1);
    let received = &listener.received_messages[0];
    assert_eq!(received.to.id(), FAKE_LOCAL_CORP_ID);
    assert_eq!(received.from.id(), FAKE_REMOTE_CORP_ID);
    assert_eq!(received.message_id, incoming.message_id);
    assert_eq!(received.sid, "sid123");
}

#[test]
fn receive_stanza_xml_only_dropped() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, xml_only_peer_message());
    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn local_address_preserved_after_disconnect() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();
    assert_eq!(
        fixture.strategy.get_local_address().id(),
        FAKE_LOCAL_CORP_ID
    );

    fixture.strategy.disconnect();

    assert_eq!(
        fixture.strategy.get_local_address().id(),
        FAKE_LOCAL_CORP_ID
    );
}

#[test]
fn local_address_preserved_after_channel_error() {
    let mut fixture = Fixture::new();
    fixture.connect_with(StartAction::Store);
    fixture.client.run_stored_ready();
    assert_eq!(fixture.strategy.get_state(), State::Connected);
    assert_eq!(
        fixture.strategy.get_local_address().id(),
        FAKE_LOCAL_CORP_ID
    );

    fixture
        .client
        .run_stored_closed(&HttpStatus::new(Code::UNAVAILABLE, "error".to_string()));

    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(
        fixture.strategy.get_local_address().id(),
        FAKE_LOCAL_CORP_ID
    );
}

#[test]
fn receive_stanza_non_iq_stanza() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();
    let message = PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::SystemTest(SystemTestStruct::default()),
    };
    fixture.client.deliver(FAKE_REMOTE_CORP_ID, message);
    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn receive_stanza_missing_authz_token() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();
    let incoming = jingle_message("", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&incoming, ""));
    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn receive_stanza_authz_token_changed() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    // The first message sets the token.
    let first = jingle_message("id1", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&first, TOKEN1));
    // The second message changes it.
    let second = jingle_message("id2", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&second, TOKEN2));

    // Sending a message shows the token: it goes to the new one.
    let outbound = jingle_message("", FAKE_LOCAL_CORP_ID, FAKE_REMOTE_CORP_ID, "sid123");
    assert!(fixture.strategy.send_message(outbound));
    let sent = fixture.client.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, SignalingAddress::from_id(TOKEN2));
}

#[test]
fn receive_stanza_jingle_message_reply() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    let reply = JingleMessageReply {
        to: SignalingAddress::from_id(FAKE_LOCAL_CORP_ID),
        from: SignalingAddress::from_id(FAKE_REMOTE_CORP_ID),
        message_id: "reply_id".to_string(),
        reply_type: ReplyType::ReplyResult,
        ..JingleMessageReply::default()
    };
    let mut iq_stanza = jingle_message_reply_to_struct(&reply);
    iq_stanza.messaging_authz_token = FAKE_AUTHZ_TOKEN.to_string();
    let message = PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(iq_stanza)),
    };
    fixture.client.deliver(FAKE_REMOTE_CORP_ID, message);

    let listener = fixture.listener.borrow();
    assert_eq!(listener.received_replies.len(), 1);
    assert_eq!(listener.received_replies[0].message_id, "reply_id");
}

#[test]
fn receive_stanza_multiple_listeners() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    // The first listener returns false, so the second one gets the message.
    fixture.listener.borrow_mut().handles_messages = false;
    let secondary = Rc::new(RefCell::new(TestListener::handling()));
    let secondary_dyn: Rc<RefCell<DynListener<()>>> = secondary.clone();
    let secondary_weak = Rc::downgrade(&secondary_dyn);
    fixture.strategy.add_listener(secondary_weak.clone());

    let incoming = jingle_message("id1", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&incoming, FAKE_TOKEN));

    assert_eq!(fixture.listener.borrow().received_messages.len(), 1);
    assert_eq!(secondary.borrow().received_messages.len(), 1);

    fixture.strategy.remove_listener(&secondary_weak);
    let later = jingle_message("id2", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&later, FAKE_TOKEN));
    assert_eq!(secondary.borrow().received_messages.len(), 1);
}

#[test]
fn send_message_missing_authz_token() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();
    // No message was received, so there is no authz token.
    let outgoing = jingle_message("", FAKE_LOCAL_CORP_ID, FAKE_REMOTE_CORP_ID, "");
    assert!(!fixture.strategy.send_message(outgoing));
    assert!(fixture.client.sent.borrow().is_empty());
}

#[test]
fn send_reply_success() {
    let mut fixture = Fixture::new();
    fixture.connect_ready();

    let incoming = jingle_message("id1", FAKE_REMOTE_CORP_ID, FAKE_LOCAL_CORP_ID, "sid123");
    fixture
        .client
        .deliver(FAKE_REMOTE_CORP_ID, peer_message_of(&incoming, FAKE_TOKEN));

    let reply = JingleMessageReply {
        to: SignalingAddress::from_id(FAKE_REMOTE_CORP_ID),
        from: SignalingAddress::from_id(FAKE_LOCAL_CORP_ID),
        message_id: "reply_id".to_string(),
        ..JingleMessageReply::default()
    };
    assert!(fixture.strategy.send_reply(reply));
    let sent = fixture.client.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, SignalingAddress::from_id(FAKE_TOKEN));
}

/// A listener that disconnects from inside its state callback, as a C++
/// listener can. The nested change is not delivered back to it.
struct DisconnectingListener {
    core: std::rc::Weak<super::Core<()>>,
    state_history: Vec<State>,
}

impl Listener for DisconnectingListener {
    type JingleMessage = JingleMessage<()>;
    type JingleMessageReply = JingleMessageReply;

    fn on_signaling_state_changed(&mut self, state: State) {
        self.state_history.push(state);
        if state == State::Connected {
            if let Some(core) = self.core.upgrade() {
                super::disconnect(&core);
            }
        }
    }

    fn on_signaling_message(&mut self, _: &SignalingAddress, _: &JingleMessage<()>) -> bool {
        false
    }

    fn on_signaling_reply(&mut self, _: &SignalingAddress, _: &JingleMessageReply) -> bool {
        false
    }
}

#[test]
fn listener_disconnects_from_state_callback_without_panic() {
    let mut fixture = Fixture::new();
    let listener = Rc::new(RefCell::new(DisconnectingListener {
        core: Rc::downgrade(&fixture.strategy.core),
        state_history: Vec::new(),
    }));
    let listener_dyn: Rc<RefCell<DynListener<()>>> = listener.clone();
    fixture.strategy.add_listener(Rc::downgrade(&listener_dyn));

    fixture.connect_ready();

    assert_eq!(
        listener.borrow().state_history,
        vec![State::Connecting, State::Connected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
}

#[test]
fn get_next_id_counts_from_zero() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_next_id(), "0");
    assert_eq!(fixture.strategy.get_next_id(), "1");
}
