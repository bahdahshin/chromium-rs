// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`FtlMessagingClient`]. The C++ tests drive a `ProtobufHttpClient`
//! with a test responder. Here the transport is a fake that records the
//! requests and lets a test complete them, and the stream is driven by
//! [`deliver_stream`]. The logic of the client runs unchanged.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingMessage, ChromotingMessage_MessageOneof, ChromotingXmppMessage,
};
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    BatchAckMessagesRequest, Id, InboxMessage, InboxMessage_MessageType, InboxSendRequest,
    Platform_Type, ReceiveMessagesResponse, ReceiveMessagesResponse_BodyOneof,
    ReceiveMessagesResponse_StartOfBatch,
};
use chromium_proto::wire::Message;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_host_s11::signaling::ftl_services_context::BuildInfo;
use remoting_host_s12::message_channel_strategy::ChannelClosedCallback;
use remoting_host_s12::registration_manager::{
    DoneCallback as RegistrationDoneCallback, RegistrationManager,
};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_protocol_s6::ftl_message_channel_strategy::MessageReceivedCallback;
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::xmpp_constants::MAX_STANZA_SIZE;

use super::{
    DoneCallback, FtlMessagingClient, FtlProtobufTransport, K_BATCH_ACK_MESSAGES_PATH,
    K_RECEIVE_MESSAGES_PATH,
};

const FAKE_SENDER_ID: &str = "fake_sender@gmail.com";
const FAKE_SENDER_REG_ID: &str = "fake_sender_reg_id";
const FAKE_RECEIVER_ID: &str = "fake_receiver@gmail.com";
const MESSAGE_1_ID: &str = "msg_1";
const MESSAGE_2_ID: &str = "msg_2";
const MESSAGE_1_TEXT: &str = "Message 1";
const MESSAGE_2_TEXT: &str = "Message 2";

/// A unary request that the test has not completed yet.
struct PendingUnary {
    path: String,
    body: Vec<u8>,
    on_done: Option<DoneCallback>,
}

/// A stream that the client opened. The callbacks are taken out when the test
/// delivers to the stream.
struct PendingStream {
    on_ready: Option<Box<dyn FnOnce()>>,
    on_incoming: MessageReceivedCallback,
    on_closed: Option<ChannelClosedCallback>,
}

#[derive(Default)]
struct FakeState {
    unary: Vec<PendingUnary>,
    streams: Vec<PendingStream>,
}

/// Records the requests of the client. The body is the serialized message, so
/// the test decodes it as the server would.
struct FakeTransport {
    state: Rc<RefCell<FakeState>>,
}

impl FakeTransport {
    fn push_unary(&self, config: &ProtobufHttpRequestConfig, on_done: DoneCallback) {
        let body = config
            .request_message
            .as_ref()
            .map(|message| message.serialize_as_string())
            .unwrap_or_default();
        self.state.borrow_mut().unary.push(PendingUnary {
            path: config.path.clone(),
            body,
            on_done: Some(on_done),
        });
    }
}

impl FtlProtobufTransport for FakeTransport {
    fn send_message(&self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback) {
        self.push_unary(&config, on_done);
    }

    fn batch_ack_messages(&self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback) {
        self.push_unary(&config, on_done);
    }

    fn open_receive_messages_stream(
        &self,
        config: Box<ProtobufHttpRequestConfig>,
        on_channel_ready: Box<dyn FnOnce()>,
        on_incoming_msg: MessageReceivedCallback,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        assert_eq!(config.path, K_RECEIVE_MESSAGES_PATH);
        self.state.borrow_mut().streams.push(PendingStream {
            on_ready: Some(on_channel_ready),
            on_incoming: on_incoming_msg,
            on_closed: Some(on_channel_closed),
        });
        Box::new(ScopedProtobufHttpRequest::new(Box::new(|| {})))
    }
}

/// The registration manager of the C++ test: it gives the token and nothing
/// else. The C++ mock does not expect the other calls either.
struct FakeRegistrationManager;

impl RegistrationManager for FakeRegistrationManager {
    fn sign_in_gaia(&mut self, _on_done: RegistrationDoneCallback) {
        panic!("SignInGaia is not expected in this test");
    }

    fn sign_out(&mut self) {
        panic!("SignOut is not expected in this test");
    }

    fn is_signed_in(&self) -> bool {
        panic!("IsSignedIn is not expected in this test");
    }

    fn get_registration_id(&self) -> String {
        panic!("GetRegistrationId is not expected in this test");
    }

    fn get_ftl_auth_token(&self) -> String {
        "fake_auth_token".to_string()
    }
}

struct Fixture {
    state: Rc<RefCell<FakeState>>,
    client: FtlMessagingClient,
    queue: TaskQueue,
}

impl Fixture {
    /// Starts the stream, and runs the tasks that open it, as the message loop
    /// does.
    fn start_receiving(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        self.client.start_receiving_messages(on_ready, on_closed);
        self.queue.run_until_idle();
    }
}

fn build_info() -> BuildInfo {
    BuildInfo {
        version_major: 1,
        version_build: 0,
        version_patch: 0,
        platform_type: Platform_Type::default(),
    }
}

fn make_fixture() -> Fixture {
    let state = Rc::new(RefCell::new(FakeState::default()));
    let registration_manager: Rc<RefCell<dyn RegistrationManager>> =
        Rc::new(RefCell::new(FakeRegistrationManager));
    let queue = TaskQueue::default();
    let client = FtlMessagingClient::new(
        Box::new(FakeTransport {
            state: state.clone(),
        }),
        registration_manager,
        build_info(),
        None,
        queue.clone(),
    );
    Fixture {
        state,
        client,
        queue,
    }
}

fn create_xmpp_message(message_text: &str) -> ChromotingMessage {
    ChromotingMessage {
        message: Some(ChromotingMessage_MessageOneof::Xmpp(
            ChromotingXmppMessage {
                stanza: Some(message_text.to_string()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

fn create_inbox_message(message_id: &str, message_text: &str) -> InboxMessage {
    InboxMessage {
        sender_id: Some(Id {
            id: FAKE_SENDER_ID.to_string(),
            ..Default::default()
        }),
        receiver_id: Some(Id {
            id: FAKE_RECEIVER_ID.to_string(),
            ..Default::default()
        }),
        sender_registration_id: FAKE_SENDER_REG_ID.as_bytes().to_vec(),
        message_type: InboxMessage_MessageType::CHROMOTING_MESSAGE,
        message_id: message_id.to_string(),
        message: create_xmpp_message(message_text).encode(),
        ..Default::default()
    }
}

/// `GetChromotingMessageText`.
fn get_chromoting_message_text(message: &InboxMessage) -> String {
    assert_eq!(
        message.message_type,
        InboxMessage_MessageType::CHROMOTING_MESSAGE
    );
    let chromoting_message = ChromotingMessage::decode_partial(&message.message).unwrap();
    chromoting_message.xmpp().stanza().to_string()
}

fn start_of_batch() -> ReceiveMessagesResponse {
    ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::StartOfBatch(
            ReceiveMessagesResponse_StartOfBatch::default(),
        )),
        ..Default::default()
    }
}

fn inbox_response(message: InboxMessage) -> ReceiveMessagesResponse {
    ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(message)),
        ..Default::default()
    }
}

/// The server's side of the stream: the stream starts, then it delivers
/// `responses`, then it closes with `status`.
fn deliver_stream(
    state: &Rc<RefCell<FakeState>>,
    responses: Vec<ReceiveMessagesResponse>,
    status: HttpStatus,
) {
    let (on_ready, on_incoming, on_closed) = {
        let mut state = state.borrow_mut();
        let stream = state.streams.last_mut().expect("a stream was opened");
        (
            stream.on_ready.take(),
            stream.on_incoming.clone(),
            stream.on_closed.take(),
        )
    };
    if let Some(on_ready) = on_ready {
        on_ready();
    }
    for response in responses {
        on_incoming(Box::new(response));
    }
    if let Some(on_closed) = on_closed {
        on_closed(&status);
    }
}

/// The server's answer to the most recent unary request.
fn complete_most_recent_unary(state: &Rc<RefCell<FakeState>>, status: HttpStatus) {
    let on_done = {
        let mut state = state.borrow_mut();
        let request = state.unary.last_mut().expect("a request was sent");
        request
            .on_done
            .take()
            .expect("the request is not completed")
    };
    on_done(&status);
}

/// The body of the most recent unary request, as the server reads it.
fn most_recent_unary<M: Message>(state: &Rc<RefCell<FakeState>>) -> M {
    let body = state
        .borrow()
        .unary
        .last()
        .expect("a request was sent")
        .body
        .clone();
    M::decode(&body).unwrap()
}

/// The message IDs of every batch acknowledgement, in the order they were sent.
fn acked_message_ids(state: &Rc<RefCell<FakeState>>) -> Vec<Vec<String>> {
    let bodies: Vec<Vec<u8>> = state
        .borrow()
        .unary
        .iter()
        .filter(|request| request.path == K_BATCH_ACK_MESSAGES_PATH)
        .map(|request| request.body.clone())
        .collect();
    bodies
        .iter()
        .map(|body| BatchAckMessagesRequest::decode(body).unwrap().message_ids)
        .collect()
}

/// A done callback that records the error code of its status.
fn recording_done() -> (DoneCallback, Rc<RefCell<Option<Code>>>) {
    let result = Rc::new(RefCell::new(None));
    let recorded = result.clone();
    let on_done: DoneCallback = Box::new(move |status: &HttpStatus| {
        *recorded.borrow_mut() = Some(status.error_code());
    });
    (on_done, result)
}

#[test]
fn test_send_message_unauthenticated() {
    let fixture = make_fixture();
    let (on_done, result) = recording_done();
    fixture.client.send_message(
        &SignalingAddress::create_ftl_signaling_address(FAKE_RECEIVER_ID, ""),
        create_xmpp_message(MESSAGE_1_TEXT),
        on_done,
    );
    complete_most_recent_unary(
        &fixture.state,
        HttpStatus::new(Code::UNAUTHENTICATED, "Unauthenticated".to_string()),
    );
    assert_eq!(*result.borrow(), Some(Code::UNAUTHENTICATED));
}

#[test]
fn test_send_message_send_one_message_without_reg_id() {
    let fixture = make_fixture();
    let (on_done, result) = recording_done();
    fixture.client.send_message(
        &SignalingAddress::create_ftl_signaling_address(FAKE_RECEIVER_ID, ""),
        create_xmpp_message(MESSAGE_1_TEXT),
        on_done,
    );

    let request: InboxSendRequest = most_recent_unary(&fixture.state);
    assert_eq!(request.dest_registration_ids.len(), 0);
    assert!(request.time_to_live >= 0);
    assert_eq!(request.dest_id().id, FAKE_RECEIVER_ID);
    assert!(!request.message().message_id.is_empty());
    assert_eq!(
        get_chromoting_message_text(request.message()),
        MESSAGE_1_TEXT
    );

    complete_most_recent_unary(&fixture.state, HttpStatus::ok_instance().clone());
    assert_eq!(*result.borrow(), Some(Code::OK));
}

#[test]
fn test_send_message_send_one_message_with_reg_id() {
    let fixture = make_fixture();
    let (on_done, result) = recording_done();
    fixture.client.send_message(
        &SignalingAddress::create_ftl_signaling_address(FAKE_RECEIVER_ID, FAKE_SENDER_REG_ID),
        create_xmpp_message(MESSAGE_1_TEXT),
        on_done,
    );

    let request: InboxSendRequest = most_recent_unary(&fixture.state);
    assert_eq!(request.dest_registration_ids.len(), 1);
    assert_eq!(
        request.dest_registration_ids[0],
        FAKE_SENDER_REG_ID.as_bytes()
    );
    assert!(request.time_to_live >= 0);
    assert_eq!(request.dest_id().id, FAKE_RECEIVER_ID);
    assert!(!request.message().message_id.is_empty());
    assert_eq!(
        get_chromoting_message_text(request.message()),
        MESSAGE_1_TEXT
    );

    complete_most_recent_unary(&fixture.state, HttpStatus::ok_instance().clone());
    assert_eq!(*result.borrow(), Some(Code::OK));
}

#[test]
fn test_start_receiving_messages_callbacks_forwarded() {
    let fixture = make_fixture();
    let ready_count = Rc::new(Cell::new(0));
    let ready_count_for_callback = ready_count.clone();
    let (on_closed, closed_result) = recording_done();

    fixture.start_receiving(
        Box::new(move || ready_count_for_callback.set(ready_count_for_callback.get() + 1)),
        on_closed,
    );

    // Using `UNKNOWN` because it is a non-retriable error.
    deliver_stream(
        &fixture.state,
        vec![start_of_batch()],
        HttpStatus::new(Code::UNKNOWN, String::new()),
    );

    assert_eq!(ready_count.get(), 1);
    assert_eq!(*closed_result.borrow(), Some(Code::UNKNOWN));
}

#[test]
fn test_stream_opener_streams_two_messages_then_closed_by_server() {
    let fixture = make_fixture();
    let received: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let received_for_callback = received.clone();
    let _subscription = fixture
        .client
        .register_message_callback(move |_address, message| {
            received_for_callback
                .borrow_mut()
                .push(message.xmpp().stanza().to_string());
        });
    fixture.start_receiving(Box::new(|| {}), Box::new(|_: &HttpStatus| {}));

    deliver_stream(
        &fixture.state,
        vec![
            start_of_batch(),
            inbox_response(create_inbox_message(MESSAGE_1_ID, MESSAGE_1_TEXT)),
            inbox_response(create_inbox_message(MESSAGE_2_ID, MESSAGE_2_TEXT)),
        ],
        HttpStatus::new(Code::OK, String::new()),
    );

    assert_eq!(
        *received.borrow(),
        vec![MESSAGE_1_TEXT.to_string(), MESSAGE_2_TEXT.to_string()]
    );
}

#[test]
fn test_on_message_received_message_passed_to_subscriber_and_acked() {
    let fixture = make_fixture();
    let received: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let received_for_callback = received.clone();
    let _subscription = fixture
        .client
        .register_message_callback(move |address, message| {
            received_for_callback.borrow_mut().push((
                address.id().to_string(),
                message.xmpp().stanza().to_string(),
            ));
        });
    fixture.start_receiving(Box::new(|| {}), Box::new(|_: &HttpStatus| {}));

    deliver_stream(
        &fixture.state,
        vec![
            start_of_batch(),
            inbox_response(create_inbox_message(MESSAGE_1_ID, MESSAGE_1_TEXT)),
        ],
        HttpStatus::new(Code::OK, String::new()),
    );

    assert_eq!(
        *received.borrow(),
        vec![(
            "fake_sender@gmail.com/chromoting_ftl_fake_sender_reg_id".to_string(),
            MESSAGE_1_TEXT.to_string()
        )]
    );
    assert_eq!(
        acked_message_ids(&fixture.state),
        vec![vec![MESSAGE_1_ID.to_string()]]
    );
}

#[test]
fn test_received_duplicated_message_ack_and_drop() {
    let fixture = make_fixture();
    let received: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let received_for_callback = received.clone();
    let _subscription = fixture
        .client
        .register_message_callback(move |address, message| {
            assert_eq!(
                address.id(),
                "fake_sender@gmail.com/chromoting_ftl_fake_sender_reg_id"
            );
            received_for_callback
                .borrow_mut()
                .push(message.xmpp().stanza().to_string());
        });
    fixture.start_receiving(Box::new(|| {}), Box::new(|_: &HttpStatus| {}));

    deliver_stream(
        &fixture.state,
        vec![
            start_of_batch(),
            inbox_response(create_inbox_message(MESSAGE_1_ID, MESSAGE_1_TEXT)),
            inbox_response(create_inbox_message(MESSAGE_1_ID, MESSAGE_1_TEXT)),
            inbox_response(create_inbox_message(MESSAGE_2_ID, MESSAGE_2_TEXT)),
        ],
        HttpStatus::new(Code::OK, String::new()),
    );

    // The duplicate is acknowledged again, but it is not passed on.
    assert_eq!(
        *received.borrow(),
        vec![MESSAGE_1_TEXT.to_string(), MESSAGE_2_TEXT.to_string()]
    );
    assert_eq!(
        acked_message_ids(&fixture.state),
        vec![
            vec![MESSAGE_1_ID.to_string()],
            vec![MESSAGE_1_ID.to_string()],
            vec![MESSAGE_2_ID.to_string()],
        ]
    );
}

#[test]
fn test_reject_large_message() {
    let fixture = make_fixture();
    let called = Rc::new(Cell::new(false));
    let called_for_callback = called.clone();
    let _subscription = fixture
        .client
        .register_message_callback(move |_address, _message| called_for_callback.set(true));

    let inbox_message = InboxMessage {
        sender_id: Some(Id {
            id: FAKE_SENDER_ID.to_string(),
            ..Default::default()
        }),
        sender_registration_id: FAKE_SENDER_REG_ID.as_bytes().to_vec(),
        message_type: InboxMessage_MessageType::CHROMOTING_MESSAGE,
        message: vec![b' '; MAX_STANZA_SIZE + 1],
        ..Default::default()
    };
    fixture.client.inner.run_message_callbacks(&inbox_message);

    assert!(!called.get());
}

#[test]
fn test_reject_dtd_message() {
    let fixture = make_fixture();
    let called = Rc::new(Cell::new(false));
    let called_for_callback = called.clone();
    let _subscription = fixture
        .client
        .register_message_callback(move |_address, _message| called_for_callback.set(true));

    let inbox_message = create_inbox_message(MESSAGE_1_ID, "<!DOCTYPE iq><iq/>");
    fixture.client.inner.run_message_callbacks(&inbox_message);

    assert!(!called.get());
}

/// A transport that completes each send from inside the call that starts it.
/// The client must not hold a borrow of the transport across that call, so a
/// reply may send again.
struct SyncSendTransport {
    sends: Rc<Cell<u32>>,
}

impl FtlProtobufTransport for SyncSendTransport {
    fn send_message(&self, _config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback) {
        self.sends.set(self.sends.get() + 1);
        on_done(HttpStatus::ok_instance());
    }

    fn batch_ack_messages(&self, _config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback) {
        on_done(HttpStatus::ok_instance());
    }

    fn open_receive_messages_stream(
        &self,
        _config: Box<ProtobufHttpRequestConfig>,
        _on_channel_ready: Box<dyn FnOnce()>,
        _on_incoming_msg: MessageReceivedCallback,
        _on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        Box::new(ScopedProtobufHttpRequest::new(Box::new(|| {})))
    }
}

#[test]
fn test_done_callback_may_send_again_from_inside_the_send_call() {
    let sends = Rc::new(Cell::new(0));
    let client = Rc::new(FtlMessagingClient::new(
        Box::new(SyncSendTransport {
            sends: sends.clone(),
        }),
        Rc::new(RefCell::new(FakeRegistrationManager)),
        build_info(),
        None,
        TaskQueue::default(),
    ));
    let inner_client = Rc::clone(&client);
    client.send_message(
        &SignalingAddress::create_ftl_signaling_address(FAKE_RECEIVER_ID, ""),
        create_xmpp_message(MESSAGE_1_TEXT),
        Box::new(move |_: &HttpStatus| {
            inner_client.send_message(
                &SignalingAddress::create_ftl_signaling_address(FAKE_RECEIVER_ID, ""),
                create_xmpp_message(MESSAGE_2_TEXT),
                Box::new(|_: &HttpStatus| {}),
            );
        }),
    );
    assert_eq!(sends.get(), 2);
}
