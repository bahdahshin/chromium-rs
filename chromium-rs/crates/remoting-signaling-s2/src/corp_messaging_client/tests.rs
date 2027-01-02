// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`CorpMessagingClient`], ported from
//! `remoting/signaling/corp_messaging_client_unittest.cc`.
//!
//! The C++ tests use a `ProtobufHttpTestResponder`. Here the transport is a
//! [`FakeTransport`] that keeps the requests, and a test completes them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::token::TestRandom;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_base_s4::internal_headers::get_remoting_corp_api_key;
use remoting_protocol_s3::messaging_service::{
    HostOpenChannelMessage, HostOpenChannelResponseStruct, IqStanzaStruct, PeerMessageStruct,
    PeerPayload, SystemTestStruct,
};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_protocol_s7::corp_message_channel_strategy::MessageReceivedCallback;
use remoting_signaling_4::signaling_address::SignalingAddress;

use super::{
    build_open_channel_request, build_send_message_request, get_host_open_channel_path,
    get_host_send_message_path, machine_info, notify_message_received, CorpHttpTransport,
    CorpMessagingClient, DoneCallback,
};

const FAKE_USERNAME: &str = "fake_user";
const FAKE_AUTHZ_TOKEN_BASE64: &str = "ZmFrZV9hdXRoel90b2tlbg==";
const FAKE_PUBLIC_KEY_BASE64: &str = "ZmFrZV9wdWJsaWNfa2V5";

/// A unary request that the fake has not completed yet.
struct PendingUnary {
    config: Box<ProtobufHttpRequestConfig>,
    on_done: Option<DoneCallback>,
}

/// A stream that the fake has not closed yet.
struct PendingStream {
    config: Box<ProtobufHttpRequestConfig>,
    on_ready: Option<Box<dyn FnOnce()>>,
    on_message: MessageReceivedCallback,
    on_closed: Option<DoneCallback>,
    cancelled: Rc<Cell<bool>>,
}

/// The HTTP transport of the tests. It keeps the requests, and the test runs
/// their callbacks.
#[derive(Default)]
struct FakeTransport {
    unary: Vec<PendingUnary>,
    streams: Vec<PendingStream>,
}

impl CorpHttpTransport for FakeTransport {
    fn execute_request(&mut self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback) {
        self.unary.push(PendingUnary {
            config,
            on_done: Some(on_done),
        });
    }

    fn open_stream(
        &mut self,
        config: Box<ProtobufHttpRequestConfig>,
        on_ready: Box<dyn FnOnce()>,
        on_message: MessageReceivedCallback,
        on_closed: DoneCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        let cancelled = Rc::new(Cell::new(false));
        let flag = Rc::clone(&cancelled);
        self.streams.push(PendingStream {
            config,
            on_ready: Some(on_ready),
            on_message,
            on_closed: Some(on_closed),
            cancelled,
        });
        Box::new(ScopedProtobufHttpRequest::new(Box::new(move || {
            flag.set(true);
        })))
    }
}

struct Fixture {
    transport: Rc<RefCell<FakeTransport>>,
    queue: TaskQueue,
    client: CorpMessagingClient,
}

impl Fixture {
    fn new() -> Self {
        let transport = Rc::new(RefCell::new(FakeTransport::default()));
        let shared: Rc<RefCell<dyn CorpHttpTransport>> = transport.clone();
        let on_changed: Rc<dyn Fn(&SignalingAddress)> = Rc::new(|_address: &SignalingAddress| {});
        let queue = TaskQueue::default();
        let client = CorpMessagingClient::new(
            FAKE_USERNAME,
            FAKE_PUBLIC_KEY_BASE64,
            shared,
            machine_info("1.2.3", false, "Ubuntu 24.04"),
            on_changed,
            queue.clone(),
        );
        Self {
            transport,
            queue,
            client,
        }
    }

    /// Starts receiving, and runs the queue, which opens the stream.
    fn start_receiving(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        self.client.start_receiving_messages(on_ready, on_closed);
        self.queue.run_until_idle();
    }

    /// Completes the most recent unary request with `status`. The callback runs
    /// after the fake's borrow ends.
    fn complete_most_recent_unary(&self, status: &HttpStatus) {
        let on_done = self
            .transport
            .borrow_mut()
            .unary
            .last_mut()
            .and_then(|pending| pending.on_done.take())
            .expect("a unary request is pending");
        on_done(status);
    }

    /// Closes the most recent stream with `status`, as the server would.
    fn close_most_recent_stream(&self, status: &HttpStatus) {
        let on_closed = self
            .transport
            .borrow_mut()
            .streams
            .last_mut()
            .and_then(|pending| pending.on_closed.take())
            .expect("a stream is pending");
        on_closed(status);
    }

    /// Starts the most recent stream: its ready callback runs.
    fn make_most_recent_stream_ready(&self) {
        let on_ready = self
            .transport
            .borrow_mut()
            .streams
            .last_mut()
            .and_then(|pending| pending.on_ready.take())
            .expect("a stream is pending");
        on_ready();
    }

    /// Gives `response` to the most recent stream, as the server would.
    fn deliver_to_most_recent_stream(&self, response: HostOpenChannelResponseStruct) {
        let on_message = self
            .transport
            .borrow()
            .streams
            .last()
            .map(|pending| Rc::clone(&pending.on_message))
            .expect("a stream is pending");
        on_message(Box::new(response));
    }
}

fn ok_status() -> HttpStatus {
    HttpStatus::ok_instance().clone()
}

/// Records the status that a callback gets.
fn status_recorder() -> (Rc<RefCell<Option<HttpStatus>>>, DoneCallback) {
    let recorded: Rc<RefCell<Option<HttpStatus>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&recorded);
    let callback: DoneCallback = Box::new(move |status: &HttpStatus| {
        *sink.borrow_mut() = Some(status.clone());
    });
    (recorded, callback)
}

fn peer_message_with_iq(token: &str) -> PeerMessageStruct {
    PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(IqStanzaStruct {
            messaging_authz_token: token.to_string(),
            ..IqStanzaStruct::default()
        })),
    }
}

#[test]
fn test_send_message_unauthenticated() {
    let fixture = Fixture::new();
    let (status, on_done) = status_recorder();
    fixture.client.send_message(
        &SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64),
        PeerMessageStruct::default(),
        on_done,
    );
    fixture.complete_most_recent_unary(&HttpStatus::new(
        Code::UNAUTHENTICATED,
        "Unauthenticated".to_string(),
    ));
    let status = status.borrow();
    let status = status.as_ref().expect("the callback ran");
    assert_eq!(status.error_code(), Code::UNAUTHENTICATED);
}

#[test]
fn test_send_message_send_one_peer_message() {
    let fixture = Fixture::new();
    let (status, on_done) = status_recorder();
    fixture.client.send_message(
        &SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64),
        PeerMessageStruct::default(),
        on_done,
    );
    {
        let transport = fixture.transport.borrow();
        assert_eq!(transport.unary.len(), 1);
        let config = &transport.unary[0].config;
        assert_eq!(config.path, get_host_send_message_path());
        assert!(!config.authenticated);
        assert!(config.provide_certificate);
        assert_eq!(config.api_key, get_remoting_corp_api_key());
        assert!(config.retry_policy.is_none());
        assert!(config.request_message.is_some());
    }
    fixture.complete_most_recent_unary(&ok_status());
    assert_eq!(
        status
            .borrow()
            .as_ref()
            .expect("the callback ran")
            .error_code(),
        Code::OK
    );
}

#[test]
fn test_send_message_send_one_jingle_message() {
    let fixture = Fixture::new();
    let (status, on_done) = status_recorder();
    let iq_stanza = IqStanzaStruct {
        xml: "<iq>test</iq>".to_string(),
        ..IqStanzaStruct::default()
    };
    let peer_message = PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(iq_stanza.clone())),
    };
    fixture.client.send_message(
        &SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64),
        peer_message.clone(),
        on_done,
    );
    assert_eq!(fixture.transport.borrow().unary.len(), 1);
    // The Jingle message is kept in the peer message that is sent.
    let random = TestRandom(Cell::new(1));
    let request = build_send_message_request(
        &SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64),
        peer_message,
        &random,
    );
    assert_eq!(
        request.peer_message.payload,
        PeerPayload::Iq(Box::new(iq_stanza))
    );
    fixture.complete_most_recent_unary(&ok_status());
    assert_eq!(
        status
            .borrow()
            .as_ref()
            .expect("the callback ran")
            .error_code(),
        Code::OK
    );
}

#[test]
fn test_is_receiving_messages() {
    let fixture = Fixture::new();
    assert!(!fixture.client.is_receiving_messages());
    let ready = Rc::new(Cell::new(false));
    let ready_flag = Rc::clone(&ready);
    fixture.start_receiving(
        Box::new(move || ready_flag.set(true)),
        Box::new(|_status: &HttpStatus| {}),
    );
    assert_eq!(fixture.transport.borrow().streams.len(), 1);
    fixture.make_most_recent_stream_ready();
    assert!(ready.get());
    assert!(fixture.client.is_receiving_messages());
}

#[test]
fn test_stop_receiving_messages() {
    let fixture = Fixture::new();
    let ready = Rc::new(Cell::new(false));
    let ready_flag = Rc::clone(&ready);
    fixture.start_receiving(
        Box::new(move || ready_flag.set(true)),
        Box::new(|_status: &HttpStatus| {}),
    );
    fixture.make_most_recent_stream_ready();
    assert!(ready.get());
    assert!(fixture.client.is_receiving_messages());
    fixture.client.stop_receiving_messages();
    assert!(!fixture.client.is_receiving_messages());
    // Stopping drops the scoped request, which cancels the stream.
    assert!(fixture.transport.borrow().streams[0].cancelled.get());
}

#[test]
fn test_send_message_overwrites_message_id() {
    let existing = PeerMessageStruct {
        message_id: "existing_message_id".to_string(),
        payload: PeerPayload::default(),
    };
    let random = TestRandom(Cell::new(7));
    let request = build_send_message_request(
        &SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64),
        existing,
        &random,
    );
    let message_id = &request.peer_message.message_id;
    assert_ne!(message_id, "existing_message_id");
    assert!(!message_id.is_empty());
    // The id is a lowercase UUID version 4: 8-4-4-4-12 hex digits.
    let parts: Vec<&str> = message_id.split('-').collect();
    assert_eq!(
        parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12]
    );
    assert!(message_id
        .chars()
        .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert!(parts[2].starts_with('4'));
    assert!(matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
    assert_eq!(request.messaging_authz_token, FAKE_AUTHZ_TOKEN_BASE64);
}

#[test]
fn test_register_message_callback() {
    let fixture = Fixture::new();
    let received: Rc<RefCell<Vec<(SignalingAddress, PeerMessageStruct)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&received);
    let _subscription = fixture.client.register_message_callback(Rc::new(
        move |sender: &SignalingAddress, message: &PeerMessageStruct| {
            sink.borrow_mut().push((sender.clone(), message.clone()));
        },
    ));
    let peer_message = peer_message_with_iq(FAKE_AUTHZ_TOKEN_BASE64);
    notify_message_received(&fixture.client.message_callback_list, &peer_message);
    let received = received.borrow();
    assert_eq!(received.len(), 1);
    assert_eq!(
        received[0].0,
        SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64)
    );
    assert_eq!(received[0].1, peer_message);
}

#[test]
fn test_on_message_received_non_iq_stanza() {
    let fixture = Fixture::new();
    let senders: Rc<RefCell<Vec<SignalingAddress>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&senders);
    let _subscription = fixture.client.register_message_callback(Rc::new(
        move |sender: &SignalingAddress, _message: &PeerMessageStruct| {
            sink.borrow_mut().push(sender.clone());
        },
    ));
    let peer_message = PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::SystemTest(SystemTestStruct::default()),
    };
    // If it's not an IqStanza, SignalingAddress should be empty.
    notify_message_received(&fixture.client.message_callback_list, &peer_message);
    assert_eq!(senders.borrow().as_slice(), &[SignalingAddress::default()]);
}

#[test]
fn test_stream_message_reaches_registered_callbacks() {
    let fixture = Fixture::new();
    let received: Rc<RefCell<Vec<SignalingAddress>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&received);
    let _subscription = fixture.client.register_message_callback(Rc::new(
        move |sender: &SignalingAddress, _message: &PeerMessageStruct| {
            sink.borrow_mut().push(sender.clone());
        },
    ));
    fixture.start_receiving(Box::new(|| {}), Box::new(|_status: &HttpStatus| {}));
    fixture.make_most_recent_stream_ready();
    let response = HostOpenChannelResponseStruct {
        message: HostOpenChannelMessage::PeerMessage(Box::new(peer_message_with_iq(
            FAKE_AUTHZ_TOKEN_BASE64,
        ))),
    };
    fixture.deliver_to_most_recent_stream(response);
    assert_eq!(
        received.borrow().as_slice(),
        &[SignalingAddress::from_id(FAKE_AUTHZ_TOKEN_BASE64)]
    );
}

#[test]
fn test_start_receiving_messages_uses_open_channel_path() {
    let fixture = Fixture::new();
    fixture.start_receiving(Box::new(|| {}), Box::new(|_status: &HttpStatus| {}));
    let transport = fixture.transport.borrow();
    let config = &transport.streams[0].config;
    assert_eq!(config.path, get_host_open_channel_path());
    assert!(!config.authenticated);
    assert!(config.provide_certificate);
    assert_eq!(config.api_key, get_remoting_corp_api_key());
}

#[test]
fn test_build_open_channel_request_copies_the_machine_details() {
    let details = machine_info("1.2.3", true, "ignored on ChromeOS");
    let request = build_open_channel_request(FAKE_USERNAME, FAKE_PUBLIC_KEY_BASE64, &details);
    assert_eq!(request.username, FAKE_USERNAME);
    assert_eq!(request.host_public_key, FAKE_PUBLIC_KEY_BASE64);
    assert_eq!(request.machine_info.version, "1.2.3");
    assert_eq!(request.machine_info.operating_system_info.name, "ChromeOS");
    assert_eq!(
        request.machine_info.operating_system_info.version,
        "ignored on ChromeOS"
    );
}

#[test]
fn test_machine_info_on_linux_names_linux() {
    let details = machine_info("9.9.9", false, "Debian 12");
    assert_eq!(details.version, "9.9.9");
    assert_eq!(details.operating_system_info.name, "Linux");
    assert_eq!(details.operating_system_info.version, "Debian 12");
}

#[test]
fn test_stream_closed_reports_status_to_the_caller() {
    let fixture = Fixture::new();
    let (closed, on_closed) = status_recorder();
    fixture.start_receiving(Box::new(|| {}), on_closed);
    fixture.make_most_recent_stream_ready();
    // UNAVAILABLE and the other soft errors are retried by the channel, so
    // only a hard error runs the callback.
    fixture.close_most_recent_stream(&HttpStatus::new(
        Code::PERMISSION_DENIED,
        "stream closed".to_string(),
    ));
    let closed = closed.borrow();
    let closed = closed.as_ref().expect("the callback ran");
    assert_eq!(closed.error_code(), Code::PERMISSION_DENIED);
    assert_eq!(closed.error_message(), "stream closed");
}
