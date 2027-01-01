// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`FtlSignalStrategy`], ported from
//! `remoting/signaling/ftl_signal_strategy_unittest.cc`.
//!
//! The fakes of the C++ file are here: [`FakeMessagingClient`] for the FTL
//! messaging client, [`FakeRegistrationManager`], [`FakeTokenGetter`] for the
//! OAuth token getter, [`TestFtlListener`] for the FTL listener, and
//! [`TestCodec`], which does the Jingle conversions of the real converters of
//! `components-sync-s6` and `remoting-signaling-s1`. The C++ `MOCK`
//! expectations become queues of answers that the fakes return when they are
//! called, and the tests check what the fakes recorded.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::observers::{CallbackList, Subscription};
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingEchoMessage, ChromotingMessage, ChromotingMessage_MessageOneof, ChromotingXmppMessage,
};
use chromium_proto::remoting::proto::ftl::v1::xmpp::{
    IqStanza, IqStanza_PayloadOneof, JabberId, JingleMessage as ProtoJingleMessage,
    JingleMessage_ActionOneof, JingleReply, SessionAccept as ProtoSessionAccept,
    SessionInfo as ProtoSessionInfo, SessionInitiate as ProtoSessionInitiate,
    SessionTerminate as ProtoSessionTerminate, SessionTerminate_Reason,
};
use components_sync_s6::signaling::jingle_data_structures::{
    ActionType, ErrorType, JingleAuthentication, JingleMessage, JingleMessageReply,
    JingleTransportInfo, Payload, ReplyType, SessionAccept, SessionInfo, SessionInitiate,
    SessionTerminate,
};
use components_sync_s6::signaling::jingle_message_xml_converter::{
    jingle_message_from_xml, jingle_message_reply_from_xml, jingle_message_reply_to_xml,
    jingle_message_to_xml, xml_contains_dtd, QName, WebrtcCandidateCodec, XmlElement,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use remoting_base_s1::protobuf_http_request_config::RetryPolicy;
use remoting_base_s4::content_description::ContentDescription;
use remoting_host_s12::registration_manager::{
    DoneCallback as RegistrationDone, RegistrationManager,
};
use remoting_host_s12::signal_strategy::{Error, Listener, Message, SignalStrategy, State};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::xmpp_constants::{
    StaticQName, IQ_TYPE_ERROR, MAX_STANZA_SIZE, QNAME_FROM, QNAME_ID, QNAME_TO, QNAME_TYPE,
};
use remoting_signaling_s1::jingle_message_proto_converter as proto_converter;

use super::{
    DoneCallback, DynListener, FtlListener, FtlMessageCallback, FtlMessagingClientApi,
    FtlSignalStrategy, FtlStanzaCodec,
};

const FAKE_LOCAL_USERNAME: &str = "fake_local_user@domain.com";
const FAKE_REMOTE_USERNAME: &str = "fake_remote_user@domain.com";
const FAKE_CORP_USERNAME: &str = "user@corp.google.com";
const FAKE_OAUTH_TOKEN: &str = "fake_oauth_token";
const FAKE_LOCAL_REGISTRATION_ID: &str = "fake_local_registration_id";
const FAKE_REMOTE_REGISTRATION_ID: &str = "fake_remote_registration_id";
const FAKE_LOCAL_FTL_ID: &str =
    "fake_local_user@domain.com/chromoting_ftl_fake_local_registration_id";
const FAKE_REMOTE_FTL_ID: &str =
    "fake_remote_user@domain.com/chromoting_ftl_fake_remote_registration_id";
const THIRD_PARTY_USERNAME: &str = "third_party@domain.com";
const THIRD_PARTY_REGISTRATION_ID: &str = "third_party_registration_id";
const THIRD_PARTY_FTL_ID: &str =
    "third_party@domain.com/chromoting_ftl_third_party_registration_id";

fn qname(name: StaticQName) -> QName {
    QName::new(name.namespace, name.local_name)
}

/// The text of an XML element, as the C++ `XmlElement::Str()` writes it. The
/// namespace of an element is written as its `xmlns`, and the text and the
/// attribute values are escaped.
fn serialize(element: &XmlElement) -> String {
    let mut out = String::new();
    write_element(element, &mut out);
    out
}

fn write_element(element: &XmlElement, out: &mut String) {
    out.push('<');
    out.push_str(element.name().local_part());
    if !element.name().namespace().is_empty() {
        out.push_str(" xmlns=\"");
        out.push_str(&escape(element.name().namespace()));
        out.push('"');
    }
    for attr in element.attrs() {
        out.push(' ');
        out.push_str(attr.name.local_part());
        out.push_str("=\"");
        out.push_str(&escape(&attr.value));
        out.push('"');
    }
    if element.elements().is_empty() && element.body_text().is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    out.push_str(&escape(element.body_text()));
    for child in element.elements() {
        write_element(child, out);
    }
    out.push_str("</");
    out.push_str(element.name().local_part());
    out.push('>');
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The candidates of the tests. Jingle messages of these tests carry none.
struct TestCandidates;

impl WebrtcCandidateCodec<()> for TestCandidates {
    fn create_candidate(&self, _sdp_mid: &str, _sdp_mline_index: i32, _text: &str) -> Option<()> {
        Some(())
    }

    fn candidate_to_string(&self, _name: &str, _sdp_m_line_index: i32, _candidate: &()) -> String {
        String::new()
    }
}

/// The Jingle conversions of the tests: the converters of `components-sync-s6`
/// and `remoting-signaling-s1`, and `ParseStanzaXml` with the XML parser of
/// `components-sync-s6`.
struct TestCodec;

impl FtlStanzaCodec<()> for TestCodec {
    fn jingle_message_to_xml(&self, message: &JingleMessage<()>) -> String {
        serialize(&jingle_message_to_xml(message, &TestCandidates))
    }

    fn jingle_message_reply_to_xml(&self, reply: &JingleMessageReply) -> String {
        serialize(&jingle_message_reply_to_xml(reply))
    }

    fn jingle_message_to_proto(&self, message: &JingleMessage<()>) -> IqStanza {
        proto_converter::jingle_message_to_proto(&TestCandidates, message)
    }

    fn jingle_message_reply_to_proto(&self, reply: &JingleMessageReply) -> IqStanza {
        proto_converter::jingle_message_reply_to_proto(reply)
    }

    fn jingle_message_from_proto(&self, stanza: &IqStanza) -> Result<JingleMessage<()>, String> {
        let mut message = JingleMessage::default();
        let mut error = String::new();
        if proto_converter::jingle_message_from_proto(
            &TestCandidates,
            stanza,
            &mut message,
            &mut error,
        ) {
            Ok(message)
        } else {
            Err(error)
        }
    }

    fn jingle_message_reply_from_proto(&self, stanza: &IqStanza) -> Option<JingleMessageReply> {
        let mut reply = JingleMessageReply::default();
        proto_converter::jingle_message_reply_from_proto(stanza, &mut reply).then_some(reply)
    }

    fn parse_stanza_xml(
        &self,
        stanza: &str,
    ) -> Option<Message<JingleMessage<()>, JingleMessageReply>> {
        // `SignalStrategy::ParseStanzaXml`: the size limit, the DTD check, the
        // parse, and a sender address that must not be empty.
        if stanza.len() > MAX_STANZA_SIZE || xml_contains_dtd(stanza) {
            return None;
        }
        let element = XmlElement::for_str(stanza)?;
        let from = element.attr(&qname(QNAME_FROM));
        if SignalingAddress::parse(from).is_empty() {
            return None;
        }
        let mut message = JingleMessage::default();
        let mut error = String::new();
        if jingle_message_from_xml(&element, &mut message, &TestCandidates, &mut error) {
            return Some(Message::Jingle(message));
        }
        let mut reply = JingleMessageReply::default();
        if jingle_message_reply_from_xml(&element, &mut reply) {
            // The reply takes its id and addresses from the stanza.
            reply.message_id = element.attr(&qname(QNAME_ID)).to_string();
            reply.from = SignalingAddress::parse(from);
            reply.to = SignalingAddress::parse(element.attr(&qname(QNAME_TO)));
            return Some(Message::Reply(reply));
        }
        None
    }
}

/// One call of `SendMessage`. A call without an answer does nothing more, as
/// a gmock expectation without an action does.
struct SentMessage {
    to: SignalingAddress,
    message: ChromotingMessage,
    retry_policy: Option<Rc<RetryPolicy>>,
}

/// `FakeMessagingClient`: records the calls. `send_responses` are the statuses
/// that `SendMessage` gives at once, in order.
#[derive(Default)]
struct FakeMessagingClient {
    callbacks: CallbackList<(SignalingAddress, ChromotingMessage)>,
    is_receiving: Cell<bool>,
    on_started: RefCell<Vec<Box<dyn FnOnce()>>>,
    on_closed: RefCell<Vec<DoneCallback>>,
    sends: RefCell<Vec<SentMessage>>,
    send_responses: RefCell<VecDeque<HttpStatus>>,
}

impl FakeMessagingClient {
    /// `OnMessage(sender_address, message)`.
    fn on_message(&self, sender_address: &SignalingAddress, message: &ChromotingMessage) {
        self.callbacks
            .notify(&(sender_address.clone(), message.clone()));
    }

    /// `OnMessage(ftl::Id, registration_id, message)`.
    fn on_message_from(&self, sender_id: &str, registration_id: &str, message: &ChromotingMessage) {
        let address = SignalingAddress::create_ftl_signaling_address(sender_id, registration_id);
        self.on_message(&address, message);
    }

    /// `AcceptReceivingMessages()`: runs the `on_started` callbacks.
    fn accept_receiving_messages(&self) {
        let callbacks: Vec<_> = self.on_started.borrow_mut().drain(..).collect();
        for callback in callbacks {
            callback();
        }
    }

    /// `RejectReceivingMessages(status)`.
    fn reject_receiving_messages(&self, status: &HttpStatus) {
        assert!(self.is_receiving.get(), "the stream is started");
        let callbacks: Vec<_> = self.on_closed.borrow_mut().drain(..).collect();
        for callback in callbacks {
            callback(status);
        }
        self.is_receiving.set(false);
    }

    /// The calls of `SendMessage` since the last call of this function.
    fn take_sends(&self) -> Vec<SentMessage> {
        std::mem::take(&mut *self.sends.borrow_mut())
    }
}

impl FtlMessagingClientApi for FakeMessagingClient {
    fn register_message_callback(&self, callback: FtlMessageCallback) -> Subscription {
        self.callbacks
            .add(move |pair: &(SignalingAddress, ChromotingMessage)| callback(&pair.0, &pair.1))
    }

    fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
        on_done: DoneCallback,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) {
        self.sends.borrow_mut().push(SentMessage {
            to: destination_address.clone(),
            message,
            retry_policy,
        });
        let status = self.send_responses.borrow_mut().pop_front();
        if let Some(status) = status {
            on_done(&status);
        }
    }

    fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        if self.is_receiving.get() {
            on_ready();
            return;
        }
        self.on_started.borrow_mut().push(on_ready);
        self.on_closed.borrow_mut().push(on_closed);
        self.is_receiving.set(true);
    }

    fn stop_receiving_messages(&self) {
        self.is_receiving.set(false);
    }

    fn is_receiving_messages(&self) -> bool {
        self.is_receiving.get()
    }
}

/// The state of a [`FakeRegistrationManager`], shared with the test.
#[derive(Default)]
struct RegistrationState {
    signed_in: Cell<bool>,
    /// What `SignInGaia` answers, in order: the status and whether it signs in.
    sign_in_responses: RefCell<VecDeque<(HttpStatus, bool)>>,
}

/// `FakeRegistrationManager`.
struct FakeRegistrationManager {
    state: Rc<RegistrationState>,
}

impl RegistrationManager for FakeRegistrationManager {
    fn sign_in_gaia(&mut self, on_done: RegistrationDone) {
        let response = self.state.sign_in_responses.borrow_mut().pop_front();
        let (status, signs_in) = response.expect("SignInGaia was expected");
        if signs_in {
            self.state.signed_in.set(true);
        }
        on_done(&status);
    }

    fn sign_out(&mut self) {
        self.state.signed_in.set(false);
    }

    fn is_signed_in(&self) -> bool {
        self.state.signed_in.get()
    }

    fn get_registration_id(&self) -> String {
        if self.state.signed_in.get() {
            FAKE_LOCAL_REGISTRATION_ID.to_string()
        } else {
            String::new()
        }
    }

    fn get_ftl_auth_token(&self) -> String {
        if self.state.signed_in.get() {
            "fake_auth_token".to_string()
        } else {
            String::new()
        }
    }
}

/// The state of a [`FakeTokenGetter`], shared with the test.
#[derive(Default)]
struct TokenState {
    /// The answers of `CallWithToken`, in order.
    responses: RefCell<VecDeque<(TokenStatus, OAuthTokenInfo)>>,
    invalidate_count: Cell<u32>,
}

/// The OAuth token getter of the tests (the `MockOAuthTokenGetter` of C++).
struct FakeTokenGetter {
    state: Rc<TokenState>,
}

impl OAuthTokenGetter for FakeTokenGetter {
    fn call_with_token(&mut self, on_access_token: TokenCallback) {
        let response = self.state.responses.borrow_mut().pop_front();
        let (status, info) = response.expect("CallWithToken was expected");
        on_access_token(status, &info);
    }

    fn invalidate_cache(&mut self) {
        self.state
            .invalidate_count
            .set(self.state.invalidate_count.get() + 1);
    }
}

/// The `SignalStrategy::Listener` of the tests. Messages are kept as XML, as
/// the C++ `received_messages_` are, and as the Jingle messages and replies
/// that the C++ mocks see.
#[derive(Default)]
struct TestListener {
    state_history: Vec<State>,
    received_messages: Vec<XmlElement>,
    /// The messages that `on_signaling_message` consumes without recording
    /// them in `received_messages`, as the expectation of the C++ test does.
    consume_messages: bool,
    consumed: Vec<(SignalingAddress, XmlElement)>,
    /// Every Jingle message that `on_signaling_message` was given.
    jingle_messages: Vec<(SignalingAddress, JingleMessage<()>)>,
    /// Every reply that `on_signaling_reply` was given.
    replies: Vec<(SignalingAddress, JingleMessageReply)>,
}

impl Listener for TestListener {
    type JingleMessage = JingleMessage<()>;
    type JingleMessageReply = JingleMessageReply;

    fn on_signaling_state_changed(&mut self, state: State) {
        self.state_history.push(state);
    }

    fn on_signaling_message(
        &mut self,
        sender_address: &SignalingAddress,
        message: &JingleMessage<()>,
    ) -> bool {
        let xml = jingle_message_to_xml(message, &TestCandidates);
        self.jingle_messages
            .push((sender_address.clone(), message.clone()));
        if self.consume_messages {
            self.consumed.push((sender_address.clone(), xml));
        } else {
            self.received_messages.push(xml);
        }
        true
    }

    fn on_signaling_reply(
        &mut self,
        sender_address: &SignalingAddress,
        reply: &JingleMessageReply,
    ) -> bool {
        self.replies.push((sender_address.clone(), reply.clone()));
        self.received_messages
            .push(jingle_message_reply_to_xml(reply));
        true
    }
}

/// `FtlSignalStrategyTest`'s `OnIncomingFtlMessage` mock. Without an answer it
/// returns false, as a gmock `bool` does.
#[derive(Default)]
struct TestFtlListener {
    /// The answers of `OnIncomingFtlMessage`, in order.
    responses: VecDeque<bool>,
    received: Vec<(SignalingAddress, ChromotingMessage)>,
}

impl FtlListener for TestFtlListener {
    fn on_incoming_ftl_message(
        &mut self,
        sender_address: &SignalingAddress,
        message: &ChromotingMessage,
    ) -> bool {
        self.received
            .push((sender_address.clone(), message.clone()));
        self.responses.pop_front().unwrap_or(false)
    }
}

/// The objects of one test. The strategy owns the fakes, and the fixture keeps
/// the shared parts of them.
struct Fixture {
    messaging_client: Rc<FakeMessagingClient>,
    registration: Rc<RegistrationState>,
    token_getter: Rc<TokenState>,
    strategy: FtlSignalStrategy<()>,
    listener: Rc<RefCell<TestListener>>,
    ftl_listener: Rc<RefCell<TestFtlListener>>,
}

impl Fixture {
    fn new() -> Self {
        let messaging_client = Rc::new(FakeMessagingClient::default());
        let registration = Rc::new(RegistrationState::default());
        let token_getter = Rc::new(TokenState::default());
        let mut strategy = FtlSignalStrategy::new(
            Box::new(FakeTokenGetter {
                state: Rc::clone(&token_getter),
            }),
            Box::new(FakeRegistrationManager {
                state: Rc::clone(&registration),
            }),
            Rc::clone(&messaging_client) as Rc<dyn FtlMessagingClientApi>,
            Rc::new(TestCodec),
        );
        let listener = Rc::new(RefCell::new(TestListener::default()));
        let listener_dyn: Rc<RefCell<DynListener<()>>> = listener.clone();
        strategy.add_listener(Rc::downgrade(&listener_dyn));
        let ftl_listener = Rc::new(RefCell::new(TestFtlListener::default()));
        let ftl_listener_dyn: Rc<RefCell<dyn FtlListener>> = ftl_listener.clone();
        strategy.add_ftl_listener(Rc::downgrade(&ftl_listener_dyn));
        Self {
            messaging_client,
            registration,
            token_getter,
            strategy,
            listener,
            ftl_listener,
        }
    }

    /// `ExpectGetOAuthTokenFails(status)`.
    fn expect_get_oauth_token_fails(&self, status: TokenStatus) {
        self.token_getter
            .responses
            .borrow_mut()
            .push_back((status, OAuthTokenInfo::new("")));
    }

    /// `ExpectGetOAuthTokenSucceedsWithFakeCreds()`.
    fn expect_get_oauth_token_succeeds_with_fake_creds(&self) {
        self.token_getter.responses.borrow_mut().push_back((
            TokenStatus::Success,
            OAuthTokenInfo::with_user_email(FAKE_OAUTH_TOKEN, FAKE_LOCAL_USERNAME),
        ));
    }

    /// `ExpectSignInGaiaSucceeds()`.
    fn expect_sign_in_gaia_succeeds(&self) {
        self.registration
            .sign_in_responses
            .borrow_mut()
            .push_back((HttpStatus::ok_instance().clone(), true));
    }

    /// `ExpectSignInGaiaFails(status)`.
    fn expect_sign_in_gaia_fails(&self, status: HttpStatus) {
        self.registration
            .sign_in_responses
            .borrow_mut()
            .push_back((status, false));
    }

    fn state_history(&self) -> Vec<State> {
        self.listener.borrow().state_history.clone()
    }

    /// Connects, and accepts the stream, so that the strategy is connected.
    fn connect_and_accept(&mut self) {
        self.strategy.connect();
        self.messaging_client.accept_receiving_messages();
    }

    /// The common start of the tests: the token and the sign-in succeed, then
    /// the strategy connects and accepts the stream.
    fn start_connected(&mut self) {
        self.expect_get_oauth_token_succeeds_with_fake_creds();
        self.expect_sign_in_gaia_succeeds();
        self.connect_and_accept();
    }

    /// Delivers `message` from the remote user, as the messaging client does.
    fn receive_from_remote(&self, message: &ChromotingMessage) {
        self.messaging_client.on_message_from(
            FAKE_REMOTE_USERNAME,
            FAKE_REMOTE_REGISTRATION_ID,
            message,
        );
    }
}

fn unavailable() -> HttpStatus {
    HttpStatus::new(Code::UNAVAILABLE, "unavailable".to_string())
}

fn unauthenticated() -> HttpStatus {
    HttpStatus::new(Code::UNAUTHENTICATED, "unauthenticated".to_string())
}

fn ok() -> HttpStatus {
    HttpStatus::ok_instance().clone()
}

/// `CreateXmlStanza(direction, id)`.
fn create_xml_stanza(outgoing: bool, id: &str) -> XmlElement {
    let template = "<iq xmlns=\"jabber:client\" type=\"set\">\
        <jingle xmlns=\"urn:xmpp:jingle:1\" action=\"session-info\" sid=\"sid123\">\
        <rem:test-info xmlns:rem=\"google:remoting\">TestMessage</rem:test-info>\
        </jingle></iq>";
    let mut stanza = XmlElement::for_str(template).expect("the template is valid");
    stanza.set_attr(qname(QNAME_ID), id);
    let (from, to) = if outgoing {
        (FAKE_LOCAL_FTL_ID, FAKE_REMOTE_FTL_ID)
    } else {
        (FAKE_REMOTE_FTL_ID, FAKE_LOCAL_FTL_ID)
    };
    stanza.set_attr(qname(QNAME_FROM), from);
    stanza.set_attr(qname(QNAME_TO), to);
    stanza
}

/// The address of the remote user, as the strategy sees it.
fn remote_address() -> SignalingAddress {
    SignalingAddress::create_ftl_signaling_address(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
    )
}

/// `SignalingMessageMatchesXmlOnly(to, from)`.
fn matches_xml_only(message: &ChromotingMessage, to: &str, from: &str) -> bool {
    if !message.has_xmpp() || !message.xmpp().has_stanza() || message.xmpp().has_iq_stanza() {
        return false;
    }
    match XmlElement::for_str(message.xmpp().stanza()) {
        Some(parsed) => xml_addresses_match(&parsed, to, from),
        None => false,
    }
}

/// The `to` and `from` attributes of a stanza.
fn xml_addresses_match(parsed: &XmlElement, to: &str, from: &str) -> bool {
    parsed.attr(&qname(QNAME_TO)) == to && parsed.attr(&qname(QNAME_FROM)) == from
}

/// The text of a JID as the C++ matcher `get_id` makes it: the local part, the
/// domain if the local part has none, and the FTL resource.
fn jid_text(jid: &JabberId) -> String {
    let mut id = jid.local_part.clone().unwrap_or_default();
    let domain = jid.domain_part.clone().unwrap_or_default();
    if !domain.is_empty() && !id.contains('@') {
        id.push('@');
        id.push_str(&domain);
    }
    let resource = jid.resource_part.clone().unwrap_or_default();
    if !resource.is_empty() {
        id.push_str("/chromoting_ftl_");
        id.push_str(&resource);
    }
    id
}

/// `SignalingMessageMatchesProtoOnly(to, from)`.
fn matches_proto_only(message: &ChromotingMessage, to: &str, from: &str) -> bool {
    if !message.has_xmpp() || message.xmpp().has_stanza() || !message.xmpp().has_iq_stanza() {
        return false;
    }
    let iq = message.xmpp().iq_stanza();
    jid_text(iq.sender()) == from && jid_text(iq.receiver()) == to
}

/// `SignalingMessageMatchesBoth(to, from)`.
fn matches_both(message: &ChromotingMessage, to: &str, from: &str) -> bool {
    if !message.has_xmpp() || !message.xmpp().has_stanza() || !message.xmpp().has_iq_stanza() {
        return false;
    }
    let xml_matches = match XmlElement::for_str(message.xmpp().stanza()) {
        Some(parsed) => xml_addresses_match(&parsed, to, from),
        None => false,
    };
    let iq = message.xmpp().iq_stanza();
    xml_matches && jid_text(iq.sender()) == from && jid_text(iq.receiver()) == to
}

/// `SignalingMessageMatches(to)`: the XMPP part has a stanza with `text`.
fn matches_stanza_containing(message: &ChromotingMessage, text: &str) -> bool {
    message.has_xmpp() && message.xmpp().stanza().contains(text)
}

/// The shape of a message that the strategy sends: the XML stanza, the Protobuf
/// IQ stanza, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    XmlOnly,
    ProtoOnly,
    Both,
}

fn shape_matches(shape: Shape, message: &ChromotingMessage, to: &str, from: &str) -> bool {
    match shape {
        Shape::XmlOnly => matches_xml_only(message, to, from),
        Shape::ProtoOnly => matches_proto_only(message, to, from),
        Shape::Both => matches_both(message, to, from),
    }
}

/// `EXPECT_CALL(*messaging_client_, SendMessage(Property(&SignalingAddress::id,
/// to), matcher, _, _))` for the one call that was made since the last check.
fn expect_one_send(fixture: &Fixture, to: &str, shape: Shape) {
    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1, "SendMessage is called once");
    assert_eq!(sends[0].to.id(), to);
    assert!(
        shape_matches(shape, &sends[0].message, to, FAKE_LOCAL_FTL_ID),
        "the message has the expected shape"
    );
}

/// The check of [`expect_one_send`] for a message to the remote user.
fn expect_one_send_to_remote(fixture: &Fixture, shape: Shape) {
    expect_one_send(fixture, FAKE_REMOTE_FTL_ID, shape);
}

/// A message from `remote_user` in the FTL id form: the sender of the messaging
/// client callback.
fn stanza_message(stanza: &str) -> ChromotingMessage {
    xmpp_message(Some(stanza.to_string()), None)
}

/// A `ChromotingMessage` with an XMPP part that has `stanza` and `iq_stanza`.
fn xmpp_message(stanza: Option<String>, iq_stanza: Option<IqStanza>) -> ChromotingMessage {
    ChromotingMessage {
        message: Some(ChromotingMessage_MessageOneof::Xmpp(
            ChromotingXmppMessage {
                stanza,
                iq_stanza,
                ..ChromotingXmppMessage::default()
            },
        )),
        ..ChromotingMessage::default()
    }
}

/// A JID with a local part and, optionally, the registration id.
fn jabber_id(local_part: &str, resource_part: Option<&str>) -> JabberId {
    JabberId {
        local_part: Some(local_part.to_string()),
        resource_part: resource_part.map(str::to_string),
        ..JabberId::default()
    }
}

/// The JIDs of the local user and of the remote user.
fn local_jid() -> JabberId {
    jabber_id(FAKE_LOCAL_USERNAME, Some(FAKE_LOCAL_REGISTRATION_ID))
}

fn remote_jid() -> JabberId {
    jabber_id(FAKE_REMOTE_USERNAME, Some(FAKE_REMOTE_REGISTRATION_ID))
}

/// An IQ stanza with the given parts.
fn iq_stanza(
    id: &str,
    sender: JabberId,
    receiver: JabberId,
    payload: Option<IqStanza_PayloadOneof>,
) -> IqStanza {
    IqStanza {
        id: Some(id.to_string()),
        sender: Some(sender),
        receiver: Some(receiver),
        payload,
        ..IqStanza::default()
    }
}

/// An IQ stanza from the remote user to the local user, with a Jingle payload.
fn iq_from_remote(id: &str, action: JingleMessage_ActionOneof) -> IqStanza {
    iq_stanza(
        id,
        remote_jid(),
        local_jid(),
        Some(IqStanza_PayloadOneof::Jingle(ProtoJingleMessage {
            session_id: Some("sid123".to_string()),
            action: Some(action),
            ..ProtoJingleMessage::default()
        })),
    )
}

/// An IQ stanza from the remote user to the local user, with a reply payload.
fn reply_iq_from_remote(id: &str) -> IqStanza {
    iq_stanza(
        id,
        remote_jid(),
        local_jid(),
        Some(IqStanza_PayloadOneof::Reply(JingleReply::default())),
    )
}

/// `CreateIqStanzaMessage(direction, id)`: an IQ stanza with a session-info
/// payload for session `sid123`.
fn create_iq_stanza_message(incoming: bool, id: &str) -> ChromotingMessage {
    let (sender, receiver) = if incoming {
        (remote_jid(), local_jid())
    } else {
        (local_jid(), remote_jid())
    };
    xmpp_message(
        None,
        Some(iq_stanza(
            id,
            sender,
            receiver,
            Some(IqStanza_PayloadOneof::Jingle(ProtoJingleMessage {
                session_id: Some("sid123".to_string()),
                action: Some(JingleMessage_ActionOneof::SessionInfo(
                    ProtoSessionInfo::default(),
                )),
                ..ProtoJingleMessage::default()
            })),
        )),
    )
}

/// `CreateValidSessionInitiateXml(id, sid)`.
fn create_valid_session_initiate_xml(id: &str, sid: &str) -> String {
    let mut message = jingle_message(
        FAKE_LOCAL_FTL_ID,
        Payload::SessionInitiate(SessionInitiate {
            authentication: None,
            transport_info: Some(JingleTransportInfo::default()),
        }),
        sid,
        id,
    );
    message.from = SignalingAddress::from_id(FAKE_REMOTE_FTL_ID);
    message.initiator = FAKE_REMOTE_FTL_ID.to_string();
    with_description(&mut message);
    xml_of(&message)
}

/// A Jingle message to `to` with `payload`, as `JingleMessage(to, payload,
/// sid)` with the message id set.
fn jingle_message(
    to: &str,
    payload: Payload<()>,
    sid: &str,
    message_id: &str,
) -> JingleMessage<()> {
    let mut message = JingleMessage::new(SignalingAddress::from_id(to), payload, sid);
    message.message_id = message_id.to_string();
    message
}

/// `message.description = std::make_unique<ContentDescription>(JingleAuthentication())`.
fn with_description(message: &mut JingleMessage<()>) {
    message.description = Some(Box::new(ContentDescription::new(
        JingleAuthentication::default(),
    )));
}

/// `ToSerializedXml()` of a Jingle message.
fn xml_of(message: &JingleMessage<()>) -> String {
    serialize(&jingle_message_to_xml(message, &TestCandidates))
}

/// A reply to `to` with `message_id` and the result type.
fn result_reply(to: &str, message_id: &str) -> JingleMessageReply {
    JingleMessageReply {
        reply_type: ReplyType::ReplyResult,
        message_id: message_id.to_string(),
        to: SignalingAddress::from_id(to),
        ..JingleMessageReply::default()
    }
}

/// The `<iq>` that the host sends for the reply of `id`, as the XML stanza of
/// the tests.
fn xml_reply_stanza(id: &str, from: &str) -> String {
    format!(
        "<iq xmlns=\"jabber:client\" type=\"result\" id=\"{id}\" to=\"{FAKE_LOCAL_FTL_ID}\" \
         from=\"{from}\"><jingle xmlns=\"urn:xmpp:jingle:1\"/></iq>"
    )
}

/// A message from the remote user with a Jingle session-initiate in Protobuf.
fn proto_session_initiate_from_remote(id: &str) -> ChromotingMessage {
    xmpp_message(
        None,
        Some(iq_from_remote(
            id,
            JingleMessage_ActionOneof::SessionInitiate(ProtoSessionInitiate::default()),
        )),
    )
}

/// A session-initiate from the local user to the remote user.
fn initiate_to_remote(sid: &str, id: &str) -> JingleMessage<()> {
    jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionInitiate(SessionInitiate::default()),
        sid,
        id,
    )
}

/// A result reply from the local user to the remote user.
fn reply_to_remote(id: &str) -> JingleMessageReply {
    result_reply(FAKE_REMOTE_FTL_ID, id)
}

#[test]
fn oauth_token_getter_auth_error() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());

    fixture.expect_get_oauth_token_fails(TokenStatus::AuthError);
    fixture.strategy.connect();

    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::AuthenticationFailed);
    assert!(fixture.strategy.is_sign_in_error());
}

#[test]
fn sign_in_gaia_auth_error_invalidates_oauth_token() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());

    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_fails(unauthenticated());
    fixture.strategy.connect();

    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(fixture.strategy.is_sign_in_error());
    assert_eq!(fixture.token_getter.invalidate_count.get(), 1);
}

#[test]
fn start_stream_success() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());

    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.strategy.connect();
    fixture.messaging_client.accept_receiving_messages();

    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Connected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Connected);
    assert_eq!(fixture.strategy.get_error(), Error::Ok);
    assert!(!fixture.strategy.is_sign_in_error());
}

#[test]
fn start_stream_failure() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.strategy.connect();
    assert!(fixture.registration.signed_in.get());

    fixture
        .messaging_client
        .reject_receiving_messages(&unavailable());

    // Remain signed-in for a non-auth related error.
    assert!(fixture.registration.signed_in.get());
    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(!fixture.strategy.is_sign_in_error());
}

#[test]
fn stream_remotely_closed() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.strategy.connect();
    fixture.messaging_client.accept_receiving_messages();
    fixture
        .messaging_client
        .reject_receiving_messages(&unavailable());

    // Remain signed-in for a non-auth related error.
    assert!(fixture.registration.signed_in.get());
    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Connected, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(!fixture.strategy.is_sign_in_error());
}

#[test]
fn send_message_xml_element_success() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    let stanza = create_xml_stanza(true, &fixture.strategy.get_next_id());
    let mut jingle_message = JingleMessage::default();
    let mut error = String::new();
    assert!(jingle_message_from_xml(
        &stanza,
        &mut jingle_message,
        &TestCandidates,
        &mut error
    ));

    assert!(fixture.strategy.send_message(jingle_message));

    let sends = fixture.messaging_client.sends.borrow();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].to.id(), FAKE_REMOTE_FTL_ID);
    assert!(matches_xml_only(
        &sends[0].message,
        FAKE_REMOTE_FTL_ID,
        FAKE_LOCAL_FTL_ID
    ));
}

#[test]
fn send_message_xml_element_auth_error() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    let stanza = create_xml_stanza(true, &fixture.strategy.get_next_id());
    let mut jingle_message = JingleMessage::default();
    let mut error = String::new();
    assert!(jingle_message_from_xml(
        &stanza,
        &mut jingle_message,
        &TestCandidates,
        &mut error
    ));

    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(unauthenticated());
    fixture.strategy.send_message(jingle_message);

    assert_eq!(fixture.token_getter.invalidate_count.get(), 1);
    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Connected, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(!fixture.strategy.is_sign_in_error());
}

#[test]
fn send_message_xml_element_network_error() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    let stanza_id = fixture.strategy.get_next_id();
    let stanza = create_xml_stanza(true, &stanza_id);
    let mut jingle_message = JingleMessage::default();
    let mut error = String::new();
    assert!(jingle_message_from_xml(
        &stanza,
        &mut jingle_message,
        &TestCandidates,
        &mut error
    ));

    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(unavailable());
    fixture.strategy.send_message(jingle_message);

    let listener = fixture.listener.borrow();
    assert_eq!(listener.received_messages.len(), 1);
    let error_message = &listener.received_messages[0];
    assert_eq!(error_message.attr(&qname(QNAME_TYPE)), IQ_TYPE_ERROR);
    assert_eq!(error_message.attr(&qname(QNAME_ID)), stanza_id);
    assert_eq!(error_message.attr(&qname(QNAME_FROM)), FAKE_REMOTE_FTL_ID);
    assert_eq!(error_message.attr(&qname(QNAME_TO)), FAKE_LOCAL_FTL_ID);
}

#[test]
fn receive_stanza_success() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    let stanza = create_xml_stanza(false, &fixture.strategy.get_next_id());
    let message = stanza_message(&serialize(&stanza));
    fixture.messaging_client.on_message_from(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
        &message,
    );

    let listener = fixture.listener.borrow();
    assert_eq!(listener.received_messages.len(), 1);
    assert_eq!(
        listener.received_messages[0].attr(&qname(QNAME_TO)),
        FAKE_LOCAL_FTL_ID
    );
    assert_eq!(
        listener.received_messages[0].attr(&qname(QNAME_FROM)),
        FAKE_REMOTE_FTL_ID
    );
}

#[test]
fn receive_message_deliver_message_and_drop_stanza() {
    let mut fixture = Fixture::new();
    fixture.listener.borrow_mut().consume_messages = true;
    let stanza = create_xml_stanza(false, &fixture.strategy.get_next_id());
    let message = stanza_message(&serialize(&stanza));

    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();
    fixture.messaging_client.on_message_from(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
        &message,
    );

    // The message has already been consumed by `on_signaling_message`.
    let listener = fixture.listener.borrow();
    assert_eq!(listener.consumed.len(), 1);
    let (sender_address, xml) = &listener.consumed[0];
    assert_eq!(
        sender_address.id(),
        SignalingAddress::create_ftl_signaling_address(
            FAKE_REMOTE_USERNAME,
            FAKE_REMOTE_REGISTRATION_ID
        )
        .id()
    );
    assert_eq!(xml.attr(&qname(QNAME_TO)), FAKE_LOCAL_FTL_ID);
    assert_eq!(xml.attr(&qname(QNAME_FROM)), FAKE_REMOTE_FTL_ID);
    assert!(listener.received_messages.is_empty());
}

#[test]
fn receive_stanza_drop_message_with_malformed_xmpp() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    fixture.messaging_client.on_message_from(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
        &stanza_message("Malformed!!!"),
    );

    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn receive_stanza_reject_stanza_with_dtd() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    fixture.messaging_client.on_message_from(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
        &stanza_message("<!DOCTYPE iq [ <!ENTITY xxe \"evil\"> ]></iq>"),
    );

    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn receive_stanza_reject_utf16_stanza_with_dtd() {
    // The C++ test sends the UTF-16LE bytes of "<!DOCTYPE iq>" with a byte
    // order mark. `ChromotingXmppMessage::stanza` is a `String` in
    // `chromium-proto`, so the bytes cannot be carried: the same DTD is sent
    // as UTF-8 text, and it must be rejected in the same way.
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    fixture.messaging_client.on_message_from(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
        &stanza_message("<!DOCTYPE iq>"),
    );

    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn send_message_success() {
    let mut fixture = Fixture::new();
    fixture.expect_get_oauth_token_succeeds_with_fake_creds();
    fixture.expect_sign_in_gaia_succeeds();
    fixture.connect_and_accept();

    let payload = "Woah dude!  It's a Chromoting message!!";
    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(ok());
    let destination = SignalingAddress::create_ftl_signaling_address(
        FAKE_REMOTE_USERNAME,
        FAKE_REMOTE_REGISTRATION_ID,
    );
    assert!(fixture
        .strategy
        .send_ftl_message(&destination, stanza_message(payload)));

    let sends = fixture.messaging_client.sends.borrow();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].to.id(), destination.id());
    assert!(matches_stanza_containing(&sends[0].message, payload));
}

#[test]
fn send_message_iq_stanza_success() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let iq = iq_stanza(
        "test_id",
        jabber_id(FAKE_LOCAL_USERNAME, None),
        jabber_id(FAKE_REMOTE_USERNAME, None),
        Some(IqStanza_PayloadOneof::Jingle(ProtoJingleMessage {
            session_id: Some("sid123".to_string()),
            action: Some(JingleMessage_ActionOneof::SessionInitiate(
                ProtoSessionInitiate::default(),
            )),
            ..ProtoJingleMessage::default()
        })),
    );
    assert!(fixture
        .strategy
        .send_ftl_message(&remote_address(), xmpp_message(None, Some(iq))));

    // The C++ test also checks the text of the `Sending outgoing message` log.
    // This crate writes no log lines (see lib.rs), so only the send is checked.
    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].to.id(), FAKE_REMOTE_FTL_ID);
}

#[test]
fn send_message_iq_stanza_invalid_payload_fallback_logging() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // No Jingle, reply or error payload is set.
    let iq = iq_stanza(
        "test_id",
        jabber_id(FAKE_LOCAL_USERNAME, None),
        jabber_id(FAKE_REMOTE_USERNAME, None),
        None,
    );
    assert!(fixture
        .strategy
        .send_ftl_message(&remote_address(), xmpp_message(None, Some(iq))));

    // The C++ test also checks the text of the log that names the raw fields.
    // This crate writes no log lines (see lib.rs), so only the send is checked.
    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].to.id(), FAKE_REMOTE_FTL_ID);
}

#[test]
fn send_message_auth_error() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(unauthenticated());
    fixture
        .strategy
        .send_ftl_message(&remote_address(), ChromotingMessage::default());

    assert_eq!(fixture.token_getter.invalidate_count.get(), 1);
    assert_eq!(
        fixture.state_history(),
        vec![State::Connecting, State::Connected, State::Disconnected]
    );
    assert_eq!(fixture.strategy.get_state(), State::Disconnected);
    assert_eq!(fixture.strategy.get_error(), Error::NetworkError);
    assert!(!fixture.strategy.is_sign_in_error());

    // Sign-out due to auth related error.
    assert!(!fixture.registration.signed_in.get());
}

#[test]
fn send_message_network_error() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(unavailable());
    fixture
        .strategy
        .send_ftl_message(&remote_address(), ChromotingMessage::default());

    assert!(fixture.listener.borrow().received_messages.is_empty());
    // Remain signed-in for non-auth related error.
    assert!(fixture.registration.signed_in.get());
}

#[test]
fn receive_message_from_non_ftl_sender_is_ignored() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let stanza = create_xml_stanza(false, &fixture.strategy.get_next_id());
    let message = stanza_message(&serialize(&stanza));

    // This represents an XMPP address.
    fixture
        .messaging_client
        .on_message(&SignalingAddress::from_id(FAKE_REMOTE_USERNAME), &message);
    assert!(fixture.listener.borrow().received_messages.is_empty());

    // This represents a 'Corp' signaling user with an FTL-like resource. The
    // SignalingAddress class detects this and marks it as a Corp address.
    fixture.messaging_client.on_message(
        &SignalingAddress::create_ftl_signaling_address(
            FAKE_CORP_USERNAME,
            FAKE_REMOTE_REGISTRATION_ID,
        ),
        &message,
    );
    assert!(fixture.listener.borrow().received_messages.is_empty());
}

#[test]
fn receive_incoming_ftl_message() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let message = ChromotingMessage {
        message: Some(ChromotingMessage_MessageOneof::Echo(
            ChromotingEchoMessage {
                message: Some("echo".to_string()),
                ..ChromotingEchoMessage::default()
            },
        )),
        ..ChromotingMessage::default()
    };
    fixture.ftl_listener.borrow_mut().responses.push_back(true);

    fixture.receive_from_remote(&message);

    // The FTL listener handles the message, so no signaling listener sees it.
    assert_eq!(fixture.ftl_listener.borrow().received.len(), 1);
    let listener = fixture.listener.borrow();
    assert!(listener.jingle_messages.is_empty());
    assert!(listener.received_messages.is_empty());
}

#[test]
fn receive_iq_stanza_only_success() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let stanza_id = fixture.strategy.get_next_id();
    let message = create_iq_stanza_message(true, &stanza_id);
    fixture.receive_from_remote(&message);

    let listener = fixture.listener.borrow();
    assert_eq!(listener.jingle_messages.len(), 1);
    let (sender_address, received) = &listener.jingle_messages[0];
    assert_eq!(received.message_id, stanza_id);
    assert_eq!(sender_address.id(), FAKE_REMOTE_FTL_ID);
}

#[test]
fn receive_iq_stanza_and_stanza_prefer_iq_stanza() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let proto_stanza_id = "proto_id";
    let mut message = create_iq_stanza_message(true, proto_stanza_id);
    let xml_stanza_id = "xml_id";
    let xml_stanza = create_xml_stanza(false, xml_stanza_id);
    if let Some(ChromotingMessage_MessageOneof::Xmpp(xmpp)) = message.message.as_mut() {
        xmpp.stanza = Some(serialize(&xml_stanza));
    }

    fixture.receive_from_remote(&message);

    // The Protobuf stanza is used, and the XML one is not parsed.
    let listener = fixture.listener.borrow();
    assert_eq!(listener.jingle_messages.len(), 1);
    let (sender_address, received) = &listener.jingle_messages[0];
    assert_eq!(received.message_id, proto_stanza_id);
    assert_eq!(sender_address.id(), FAKE_REMOTE_FTL_ID);
    // The XML stanza is not parsed, so the listener sees the one message only.
    assert_eq!(listener.received_messages.len(), 1);
}

#[test]
fn receive_iq_stanza_no_payload() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let stanza_id = fixture.strategy.get_next_id();
    // No payload is set in the IQ stanza.
    let message = xmpp_message(
        None,
        Some(iq_stanza(&stanza_id, remote_jid(), local_jid(), None)),
    );
    fixture.receive_from_remote(&message);

    let listener = fixture.listener.borrow();
    assert!(listener.jingle_messages.is_empty());
    assert!(listener.replies.is_empty());
    assert!(listener.received_messages.is_empty());
}

#[test]
fn send_reply_defaults_to_xml() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let stanza_id = fixture.strategy.get_next_id();
    assert!(fixture.strategy.send_reply(reply_to_remote(&stanza_id)));

    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn send_message_session_accept_requests_not_found_retry() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let message = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid",
        "id",
    );
    assert!(fixture.strategy.send_message(message));

    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1);
    let policy = sends[0].retry_policy.as_ref().expect("a retry policy");
    assert!(policy.retriable_error_codes.contains(&Code::NOT_FOUND));
}

#[test]
fn send_reply_requests_not_found_retry() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    assert!(fixture.strategy.send_reply(reply_to_remote("id")));

    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1);
    let policy = sends[0].retry_policy.as_ref().expect("a retry policy");
    assert!(policy.retriable_error_codes.contains(&Code::NOT_FOUND));
}

#[test]
fn send_message_other_messages_do_not_request_not_found_retry() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    let message = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionInfo(SessionInfo::default()),
        "sid",
        "id",
    );
    assert!(fixture.strategy.send_message(message));

    let sends = fixture.messaging_client.take_sends();
    assert_eq!(sends.len(), 1);
    assert!(sends[0].retry_policy.is_none());
}

// Tests that the client can transition to Proto signaling if the host responds
// with Proto, even though the client currently only initiates with XML.
#[test]
fn negotiation_client_side_proto_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Client sends session-initiate. Currently restricted to XML-only.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 2. Client receives Proto reply.
    let reply_msg = xmpp_message(None, Some(reply_iq_from_remote("req_initiate")));
    fixture.receive_from_remote(&reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    // 3. Client sends next message. Verify it is PROTO-ONLY.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

/// Sends a session-info to the remote user, as the client.
fn send_info_from_client(fixture: &mut Fixture, id: &str) {
    let info = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionInfo(SessionInfo::default()),
        "sid123",
        id,
    );
    assert!(fixture.strategy.send_message(info));
}

// Tests that the client stays on XML signaling if the host responds with XML.
#[test]
fn negotiation_client_side_xml_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Client sends session-initiate. Currently restricted to XML-only.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 2. Client receives XML reply.
    let reply_msg = stanza_message(&xml_reply_stanza("req_initiate", FAKE_REMOTE_FTL_ID));
    fixture.receive_from_remote(&reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    // 3. Client sends next message. Verify it is XML-ONLY.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_client_side_send_protobuf_in_initiate_proto_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends session-initiate. Should be BOTH.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Client receives Proto reply.
    let reply_msg = xmpp_message(None, Some(reply_iq_from_remote("req_initiate")));
    fixture.receive_from_remote(&reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    // 3. Client sends next message. Verify it is PROTO-ONLY.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

#[test]
fn negotiation_client_side_send_protobuf_in_initiate_xml_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends session-initiate. Should be BOTH.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Client receives XML reply.
    let reply_msg = stanza_message(&xml_reply_stanza("req_initiate", FAKE_REMOTE_FTL_ID));
    fixture.receive_from_remote(&reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    // 3. Client sends next message. Verify it is XML-ONLY.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_host_side_receive_both() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Host receives session-initiate with BOTH.
    let init_msg = xmpp_message(
        Some(create_valid_session_initiate_xml("req_initiate", "sid123")),
        Some(iq_from_remote(
            "req_initiate",
            JingleMessage_ActionOneof::SessionInitiate(ProtoSessionInitiate::default()),
        )),
    );
    fixture.receive_from_remote(&init_msg);
    assert_eq!(fixture.listener.borrow().jingle_messages.len(), 1);

    // 2. Host sends reply. Verify it is PROTO-ONLY (locks into Proto).
    assert!(fixture.strategy.send_reply(reply_to_remote("req_initiate")));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);

    // 3. Host sends session-accept. Verify it is PROTO-ONLY.
    let accept = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid123",
        "req_accept",
    );
    assert!(fixture.strategy.send_message(accept));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

#[test]
fn negotiation_host_side_receive_both_proto_fails_falls_back_to_xml() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Host receives session-initiate with BOTH, but the proto has no
    // session id, so JingleMessageFromProto fails.
    let mut proto_initiate = iq_from_remote(
        "req_initiate",
        JingleMessage_ActionOneof::SessionInitiate(ProtoSessionInitiate::default()),
    );
    proto_initiate.payload = Some(IqStanza_PayloadOneof::Jingle(ProtoJingleMessage {
        session_id: None,
        action: Some(JingleMessage_ActionOneof::SessionInitiate(
            ProtoSessionInitiate::default(),
        )),
        ..ProtoJingleMessage::default()
    }));
    let init_msg = xmpp_message(
        Some(create_valid_session_initiate_xml("req_initiate", "sid123")),
        Some(proto_initiate),
    );
    fixture.receive_from_remote(&init_msg);
    assert_eq!(fixture.listener.borrow().jingle_messages.len(), 1);

    // 2. Host sends reply. Verify it falls back to XML-ONLY.
    assert!(fixture.strategy.send_reply(reply_to_remote("req_initiate")));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 3. Host sends session-accept. Verify it falls back to XML-ONLY.
    let accept = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid123",
        "req_accept",
    );
    assert!(fixture.strategy.send_message(accept));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_host_side_receive_xml_only() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Host receives session-initiate with XML only.
    let init_msg = stanza_message(&create_valid_session_initiate_xml("req_initiate", "sid123"));
    fixture.receive_from_remote(&init_msg);
    assert_eq!(fixture.listener.borrow().jingle_messages.len(), 1);

    // 2. Host sends reply. Verify it is XML-ONLY.
    assert!(fixture.strategy.send_reply(reply_to_remote("req_initiate")));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 3. Host sends session-accept. Verify it is XML-ONLY.
    let accept = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid123",
        "req_accept",
    );
    assert!(fixture.strategy.send_message(accept));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_host_side_receive_proto_only() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // 1. Host receives session-initiate with Proto only.
    let init_msg = proto_session_initiate_from_remote("req_initiate");
    fixture.receive_from_remote(&init_msg);
    assert_eq!(fixture.listener.borrow().jingle_messages.len(), 1);

    // 2. Host sends reply. Verify it is PROTO-ONLY.
    assert!(fixture.strategy.send_reply(reply_to_remote("req_initiate")));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);

    // 3. Host sends session-accept. Verify it is PROTO-ONLY.
    let accept = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid123",
        "req_accept",
    );
    assert!(fixture.strategy.send_message(accept));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

#[test]
fn negotiation_third_party_sender_cannot_alter_or_erase_session_format() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client initiates session "sid123" to FAKE_REMOTE_FTL_ID with id
    //    "req_initiate".
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Third-party FTL sender injects colliding XML reply ("req_initiate"),
    //    colliding XML session-accept ("sid123"), and colliding XML
    //    session-terminate ("sid123") while the real session is still pending.
    let spoofed_reply = stanza_message(&xml_reply_stanza("req_initiate", THIRD_PARTY_FTL_ID));
    fixture.messaging_client.on_message_from(
        THIRD_PARTY_USERNAME,
        THIRD_PARTY_REGISTRATION_ID,
        &spoofed_reply,
    );
    {
        let mut spoofed_accept = jingle_message(
            FAKE_LOCAL_FTL_ID,
            Payload::SessionAccept(SessionAccept::default()),
            "sid123",
            "spoofed_accept",
        );
        spoofed_accept.from = SignalingAddress::from_id(THIRD_PARTY_FTL_ID);
        with_description(&mut spoofed_accept);
        let msg = stanza_message(&xml_of(&spoofed_accept));
        fixture.messaging_client.on_message_from(
            THIRD_PARTY_USERNAME,
            THIRD_PARTY_REGISTRATION_ID,
            &msg,
        );
    }
    {
        let mut spoofed_term = jingle_message(
            FAKE_LOCAL_FTL_ID,
            Payload::SessionTerminate(SessionTerminate::default()),
            "sid123",
            "spoofed_term",
        );
        spoofed_term.from = SignalingAddress::from_id(THIRD_PARTY_FTL_ID);
        let msg = stanza_message(&xml_of(&spoofed_term));
        fixture.messaging_client.on_message_from(
            THIRD_PARTY_USERNAME,
            THIRD_PARTY_REGISTRATION_ID,
            &msg,
        );
    }

    // 3. Real host responds with a PROTOBUF reply to "req_initiate"; the pending
    //    entry must still exist and lock (FAKE_REMOTE_FTL_ID, "sid123") to
    //    PROTOBUF.
    let real_reply = xmpp_message(None, Some(reply_iq_from_remote("req_initiate")));
    fixture.receive_from_remote(&real_reply);

    // 4. Real host sends a PROTOBUF session-info with message_id "shared_msg_id".
    //    Third-party sender then sends an XML session-initiate and XML
    //    session-terminate using the SAME "sid123" and "shared_msg_id".
    let host_info_msg = create_iq_stanza_message(true, "shared_msg_id");
    fixture.receive_from_remote(&host_info_msg);

    {
        let mut colliding_init = jingle_message(
            FAKE_LOCAL_FTL_ID,
            Payload::SessionInitiate(SessionInitiate::default()),
            "sid123",
            "shared_msg_id",
        );
        colliding_init.from = SignalingAddress::from_id(THIRD_PARTY_FTL_ID);
        colliding_init.initiator = THIRD_PARTY_FTL_ID.to_string();
        with_description(&mut colliding_init);
        let msg = stanza_message(&xml_of(&colliding_init));
        fixture.messaging_client.on_message_from(
            THIRD_PARTY_USERNAME,
            THIRD_PARTY_REGISTRATION_ID,
            &msg,
        );
    }
    {
        let mut colliding_term = jingle_message(
            FAKE_LOCAL_FTL_ID,
            Payload::SessionTerminate(SessionTerminate::default()),
            "sid123",
            "colliding_term_active",
        );
        colliding_term.from = SignalingAddress::from_id(THIRD_PARTY_FTL_ID);
        let msg = stanza_message(&xml_of(&colliding_term));
        fixture.messaging_client.on_message_from(
            THIRD_PARTY_USERNAME,
            THIRD_PARTY_REGISTRATION_ID,
            &msg,
        );
    }

    // Replying to the third-party request uses XML without evicting the real
    // host's PROTOBUF reply format for "shared_msg_id".
    let third_party_reply = result_reply(THIRD_PARTY_FTL_ID, "shared_msg_id");
    assert!(fixture.strategy.send_reply(third_party_reply));
    expect_one_send(&fixture, THIRD_PARTY_FTL_ID, Shape::XmlOnly);

    let host_reply = result_reply(FAKE_REMOTE_FTL_ID, "shared_msg_id");
    assert!(fixture.strategy.send_reply(host_reply));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);

    // Active session to FAKE_REMOTE_FTL_ID remains PROTOBUF-only.
    send_info_from_client(&mut fixture, "req_info_after_collision");
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

#[test]
fn negotiation_client_side_session_accept_before_reply_proto_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends BOTH session-initiate.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Host's PROTOBUF session-accept arrives BEFORE JingleReply ACK.
    let accept_iq = iq_from_remote(
        "req_accept",
        JingleMessage_ActionOneof::SessionAccept(ProtoSessionAccept::default()),
    );
    fixture.receive_from_remote(&xmpp_message(None, Some(accept_iq)));

    // 3. Client replies to session-accept and sends session-info; both must use
    //    PROTOBUF-only even though JingleReply for session-initiate has not
    //    arrived yet.
    assert!(fixture.strategy.send_reply(reply_to_remote("req_accept")));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);

    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}

#[test]
fn negotiation_client_side_session_accept_before_reply_xml_chosen() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends BOTH session-initiate.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Host's XML session-accept arrives BEFORE JingleReply ACK.
    let mut host_accept = jingle_message(
        FAKE_LOCAL_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid123",
        "req_accept_xml",
    );
    host_accept.from = SignalingAddress::from_id(FAKE_REMOTE_FTL_ID);
    with_description(&mut host_accept);
    let accept_msg = stanza_message(&xml_of(&host_accept));
    fixture.receive_from_remote(&accept_msg);

    // 3. Subsequent client session-info uses XML-only.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 4. A delayed PROTOBUF JingleReply for "req_initiate" must NOT overwrite the
    //    locked XML session format because ErasePendingInitiates() cleared
    //    outbound_request_to_sid_.
    let late_reply_msg = xmpp_message(None, Some(reply_iq_from_remote("req_initiate")));
    fixture.receive_from_remote(&late_reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    send_info_from_client(&mut fixture, "req_info_after_late_ack");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_client_side_both_reply_falls_back_to_xml() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends BOTH session-initiate.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Client receives a dual-payload (BOTH) JingleReply. Per compatibility
    //    spec section 3.3 Rule 2, a dual-payload response must fall back to XML.
    let reply_msg = xmpp_message(
        Some(xml_reply_stanza("req_initiate", FAKE_REMOTE_FTL_ID)),
        Some(reply_iq_from_remote("req_initiate")),
    );
    fixture.receive_from_remote(&reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    // 3. Next client message must be XML-only.
    send_info_from_client(&mut fixture, "req_info");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_client_side_early_terminate_while_pending_sends_xml_only() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends BOTH session-initiate.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid123", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Before any reply or session-accept arrives, client cancels and sends
    //    session-terminate. It must be XML-only so XML-only hosts understand it.
    let term_message = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionTerminate(SessionTerminate::default()),
        "sid123",
        "req_terminate",
    );
    assert!(fixture.strategy.send_message(term_message));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 3. A delayed PROTOBUF JingleReply for "req_initiate" arriving after
    //    session-terminate must NOT resurrect session_formats_ as PROTOBUF
    //    because EraseSessionState() cleared outbound_request_to_sid_.
    let late_reply_msg = xmpp_message(None, Some(reply_iq_from_remote("req_initiate")));
    fixture.receive_from_remote(&late_reply_msg);
    assert_eq!(fixture.listener.borrow().replies.len(), 1);

    send_info_from_client(&mut fixture, "req_info_after_terminate");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_client_side_send_initiate_failure_synthesizes_error_and_falls_back_to_xml() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Failing SendMessage(session-initiate) with UNAVAILABLE triggers
    //    OnSendMessageResponse(), which synthesizes a local BOTH error reply and
    //    must lock session_formats_ to XML rather than PROTOBUF.
    fixture
        .messaging_client
        .send_responses
        .borrow_mut()
        .push_back(unavailable());
    let init_message = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionInitiate(SessionInitiate::default()),
        "sid_send_fail",
        "req_initiate_fail",
    );
    assert!(fixture.strategy.send_message(init_message));
    expect_one_send_to_remote(&fixture, Shape::Both);

    {
        let listener = fixture.listener.borrow();
        assert_eq!(listener.replies.len(), 1);
        let (_, error_reply) = &listener.replies[0];
        assert_eq!(error_reply.message_id, "req_initiate_fail");
        assert_eq!(error_reply.reply_type, ReplyType::ReplyError);
        assert_eq!(error_reply.error_type, Some(ErrorType::Unspecified));
    }

    // 2. Follow-up session-terminate must be sent as XML-only, not PROTOBUF-only.
    let term_message = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionTerminate(SessionTerminate::default()),
        "sid_send_fail",
        "req_terminate_after_fail",
    );
    assert!(fixture.strategy.send_message(term_message));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

#[test]
fn negotiation_non_initiate_dual_payload_falls_back_to_xml() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    fixture.strategy.set_send_protobuf_in_initiate(true);

    // 1. Client sends BOTH session-initiate.
    fixture
        .strategy
        .send_message(initiate_to_remote("sid_both_non_init", "req_initiate"));
    expect_one_send_to_remote(&fixture, Shape::Both);

    // 2. Receive a dual-payload (BOTH) session-accept while pending: must lock
    //    client session to XML-only and record XML-only for SendReply().
    let mut host_accept = jingle_message(
        FAKE_LOCAL_FTL_ID,
        Payload::SessionAccept(SessionAccept::default()),
        "sid_both_non_init",
        "req_accept_both",
    );
    host_accept.from = SignalingAddress::from_id(FAKE_REMOTE_FTL_ID);
    with_description(&mut host_accept);
    let accept_both_msg = xmpp_message(
        Some(xml_of(&host_accept)),
        Some(proto_of_message(&host_accept)),
    );
    fixture.receive_from_remote(&accept_both_msg);

    assert!(fixture
        .strategy
        .send_reply(reply_to_remote("req_accept_both")));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    send_info_from_client_with_sid(&mut fixture, "req_outbound_info", "sid_both_non_init");
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);

    // 3. Receive a dual-payload (BOTH) non-initiate request (session-info):
    //    incoming_request_formats_ must record XML-only for SendReply().
    let mut peer_info = jingle_message(
        FAKE_LOCAL_FTL_ID,
        Payload::SessionInfo(SessionInfo::default()),
        "sid_both_non_init",
        "req_info_both",
    );
    peer_info.from = SignalingAddress::from_id(FAKE_REMOTE_FTL_ID);
    let info_both_msg = xmpp_message(Some(xml_of(&peer_info)), Some(proto_of_message(&peer_info)));
    fixture.receive_from_remote(&info_both_msg);

    assert!(fixture
        .strategy
        .send_reply(reply_to_remote("req_info_both")));
    expect_one_send_to_remote(&fixture, Shape::XmlOnly);
}

/// Sends a session-info to the remote user with `sid`, as the client.
fn send_info_from_client_with_sid(fixture: &mut Fixture, id: &str, sid: &str) {
    let info = jingle_message(
        FAKE_REMOTE_FTL_ID,
        Payload::SessionInfo(SessionInfo::default()),
        sid,
        id,
    );
    assert!(fixture.strategy.send_message(info));
}

/// `ToFtlIqStanza()` of a Jingle message.
fn proto_of_message(message: &JingleMessage<()>) -> IqStanza {
    proto_converter::jingle_message_to_proto(&TestCandidates, message)
}

#[test]
fn negotiation_host_side_accepts_proto_only_pre_ack_terminate() {
    let mut fixture = Fixture::new();
    fixture.start_connected();

    // Shipped M156-M159 RemotingClient binaries sent PROTOBUF-only
    // session-terminate stanzas while session-initiate was still pending. Verify
    // the host parses and replies to a PROTOBUF-only session-terminate even
    // before session_formats_ is populated.
    let term_iq = iq_stanza(
        "req_early_terminate",
        remote_jid(),
        local_jid(),
        Some(IqStanza_PayloadOneof::Jingle(ProtoJingleMessage {
            session_id: Some("sid123".to_string()),
            action: Some(JingleMessage_ActionOneof::SessionTerminate(
                ProtoSessionTerminate {
                    reason: Some(SessionTerminate_Reason::SUCCESS),
                    ..ProtoSessionTerminate::default()
                },
            )),
            ..ProtoJingleMessage::default()
        })),
    );
    fixture.receive_from_remote(&xmpp_message(None, Some(term_iq)));

    {
        let listener = fixture.listener.borrow();
        assert_eq!(listener.jingle_messages.len(), 1);
        let (_, received) = &listener.jingle_messages[0];
        assert_eq!(received.action(), ActionType::SessionTerminate);
        assert_eq!(received.sid, "sid123");
    }

    assert!(fixture
        .strategy
        .send_reply(reply_to_remote("req_early_terminate")));
    expect_one_send_to_remote(&fixture, Shape::ProtoOnly);
}
