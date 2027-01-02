// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/boca/babelorca/cpp/tachyon_parsing_service_unittest.cc`.
//!
//! The C++ tests send binary protobuf data through the mojom `string`. The
//! fixture sends each part through the pipe, as the C++ tests do through the
//! remote, with [`TachyonParsingServiceBytes`] as the interface, so the data
//! crosses the pipe as bytes.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, Remote};
use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
    BabelOrcaMessage, ParsingState, StreamStatus, TranscriptPart,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::babel_orca_message::{
    BabelOrcaMessage as BabelOrcaMessageProto, TranscriptPart as TranscriptPartProto,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::{
    InboxMessage, ReceiveMessagesResponse, ReceiveMessagesResponse_BodyOneof,
    ReceiveMessagesResponse_Pong,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_common::Id;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_enums::IdType_Type;
use chromium_proto::wire::Message;

use crate::tachyon_parsing_service::{TachyonParsingService, TachyonParsingServiceBytes};

const SENDER_EMAIL: &str = "sender@email.com";

/// The fixture of `TachyonParsingServiceTest`: the service, and the remote of
/// its pipe, which calls the service.
struct Fixture {
    queue: TaskQueue,
    remote: Remote<dyn TachyonParsingServiceBytes>,
    /// Keeps the service alive: the pipe holds only a `Weak` reference to it.
    _service: Rc<TachyonParsingService>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let (remote, receiver) = bindings::pipe::<dyn TachyonParsingServiceBytes>(&queue);
        let service = TachyonParsingService::new(receiver);
        Self {
            queue,
            remote: remote.bind(),
            _service: service,
        }
    }

    /// One `Parse` call with `data`, sent through the pipe. Returns the state,
    /// the messages and the status of the answer.
    fn parse(&self, data: &[u8]) -> (ParsingState, Vec<BabelOrcaMessage>, Option<StreamStatus>) {
        let answer = Rc::new(RefCell::new(None));
        let answer_cb = Rc::clone(&answer);
        let data = data.to_vec();
        self.remote.call(move |service| {
            service.parse(
                data,
                Box::new(move |state, messages, status| {
                    *answer_cb.borrow_mut() = Some((state, messages, status));
                }),
            );
        });
        self.queue.run_until_idle();
        let result = answer.borrow_mut().take();
        result.expect("the service answered the call")
    }
}

/// `CreateTranscriptPart`.
fn create_transcript_part(
    id: i64,
    index: i64,
    text: &str,
    is_final: bool,
    lang: &str,
) -> TranscriptPartProto {
    TranscriptPartProto {
        transcript_id: id,
        text_index: index,
        text: text.to_string(),
        is_final,
        language: lang.to_string(),
        unknown_fields: Vec::new(),
    }
}

/// `CreateBabelOrcaMessage`.
fn create_babel_orca_message(
    session_id: &str,
    init_timestamp_ms: i64,
    order: i64,
    has_previous_transcript: bool,
) -> BabelOrcaMessageProto {
    BabelOrcaMessageProto {
        session_id: session_id.to_string(),
        init_timestamp_ms,
        order,
        current_transcript: Some(create_transcript_part(6, 10, "text", false, "en")),
        previous_transcript: if has_previous_transcript {
            Some(create_transcript_part(3, 8, "previous text", true, "en"))
        } else {
            None
        },
        unknown_fields: Vec::new(),
    }
}

/// `CreateReceivedMessage`: an inbox message from an email sender, with the
/// serialized Babel Orca message as its content.
fn create_received_message(babel_orca_message: &BabelOrcaMessageProto) -> Vec<u8> {
    ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(
            InboxMessage {
                sender_id: Some(Id {
                    r#type: IdType_Type::EMAIL,
                    id: SENDER_EMAIL.to_string(),
                    app: String::new(),
                    unknown_fields: Vec::new(),
                }),
                message: babel_orca_message.encode(),
                ..Default::default()
            },
        )),
        unknown_fields: Vec::new(),
    }
    .encode()
}

/// Appends a varint, as the protobuf wire format writes it.
fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let low = u8::try_from(value & 0x7f).unwrap_or(0);
        value >>= 7;
        if value == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

/// Appends a length-delimited field with the given number.
fn put_bytes_field(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    put_varint(out, (field << 3) | 2);
    put_varint(out, u64::try_from(data.len()).unwrap_or(u64::MAX));
    out.extend_from_slice(data);
}

/// The serialized `babelorca::Status` of `stream_body.proto`.
fn status_message(code: i32, message: &str) -> Vec<u8> {
    let mut out = Vec::new();
    put_varint(&mut out, 1 << 3);
    put_varint(&mut out, i64::from(code) as u64);
    put_bytes_field(&mut out, 2, message.as_bytes());
    out
}

/// The serialized `babelorca::StreamBody` of `stream_body.proto`: the messages
/// in field 1 and the status in field 2.
fn stream_body(messages: &[Vec<u8>], status: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    for message in messages {
        put_bytes_field(&mut out, 1, message);
    }
    if let Some(status) = status {
        put_bytes_field(&mut out, 2, status);
    }
    out
}

/// Checks the message against the proto, as `VerifyBabelOrcaMessage` does.
fn verify_babel_orca_message(mojom: &BabelOrcaMessage, proto: &BabelOrcaMessageProto) {
    assert_eq!(mojom.session_id, proto.session_id);
    assert_eq!(mojom.init_timestamp_ms, proto.init_timestamp_ms);
    assert_eq!(mojom.order, proto.order);
}

/// Checks the transcript against the proto, as `VerifyTranscriptPart` does.
fn verify_transcript_part(mojom: &TranscriptPart, proto: &TranscriptPartProto) {
    assert_eq!(mojom.transcript_id, proto.transcript_id);
    assert_eq!(mojom.text_index, proto.text_index);
    assert_eq!(mojom.text, proto.text);
    assert_eq!(mojom.is_final, proto.is_final);
    assert_eq!(mojom.language, proto.language);
}

/// The stream of the C++ tests is binary protobuf data, which is not UTF-8. It
/// crosses the pipe as bytes and is parsed as it is.
#[test]
fn binary_stream_crosses_the_pipe() {
    let fixture = Fixture::new();
    let proto = create_babel_orca_message("session_id", 123456, 5, true);
    let stream = stream_body(&[create_received_message(&proto)], None);
    assert!(std::str::from_utf8(&stream).is_err());

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(stream_status.is_none());
    assert_eq!(messages.len(), 1);
    verify_babel_orca_message(&messages[0], &proto);
}

#[test]
fn one_message_over_one_request() {
    let fixture = Fixture::new();
    let proto = create_babel_orca_message("session_id", 123456, 5, true);
    let stream = stream_body(&[create_received_message(&proto)], None);

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(stream_status.is_none());
    assert_eq!(messages.len(), 1);
    verify_babel_orca_message(&messages[0], &proto);
    verify_transcript_part(
        &messages[0].current_transcript,
        proto
            .current_transcript
            .as_ref()
            .expect("current transcript"),
    );
    let previous = messages[0]
        .previous_transcript
        .as_ref()
        .expect("previous transcript");
    verify_transcript_part(
        previous,
        proto
            .previous_transcript
            .as_ref()
            .expect("previous transcript"),
    );
    assert_eq!(messages[0].sender_email.as_deref(), Some(SENDER_EMAIL));
}

#[test]
fn partial_message() {
    let fixture = Fixture::new();
    let proto = create_babel_orca_message("session_id", 123456, 5, true);
    let stream = stream_body(&[create_received_message(&proto)], None);

    let (state, messages, stream_status) = fixture.parse(&stream[..stream.len() / 2]);

    assert_eq!(state, ParsingState::kOk);
    assert!(messages.is_empty());
    assert!(stream_status.is_none());
}

#[test]
fn multiple_messages_over_one_request() {
    let fixture = Fixture::new();
    let proto1 = create_babel_orca_message("session_id1", 123456, 5, true);
    let proto2 = create_babel_orca_message("session_id2", 909, 19, false);
    let stream = stream_body(
        &[
            create_received_message(&proto1),
            create_received_message(&proto2),
        ],
        None,
    );

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(stream_status.is_none());
    assert_eq!(messages.len(), 2);
    verify_babel_orca_message(&messages[0], &proto1);
    verify_transcript_part(
        &messages[0].current_transcript,
        proto1
            .current_transcript
            .as_ref()
            .expect("current transcript"),
    );
    verify_transcript_part(
        messages[0]
            .previous_transcript
            .as_ref()
            .expect("previous transcript"),
        proto1
            .previous_transcript
            .as_ref()
            .expect("previous transcript"),
    );
    verify_babel_orca_message(&messages[1], &proto2);
    verify_transcript_part(
        &messages[1].current_transcript,
        proto2
            .current_transcript
            .as_ref()
            .expect("current transcript"),
    );
    assert!(messages[1].previous_transcript.is_none());
}

#[test]
fn multiple_messages_and_status_over_one_request() {
    let fixture = Fixture::new();
    let proto1 = create_babel_orca_message("session_id1", 123456, 5, true);
    let proto2 = create_babel_orca_message("session_id2", 909, 19, false);
    let messages_stream = stream_body(
        &[
            create_received_message(&proto1),
            create_received_message(&proto2),
        ],
        None,
    );
    let status = status_message(200, "close");
    let mut stream = messages_stream.clone();
    stream.extend_from_slice(&stream_body(&[], Some(&status)));

    let (state1, messages1, stream_status1) = fixture.parse(&stream);

    // New calls should not parse and should keep returning `kClosed`.
    let (state2, messages2, stream_status2) = fixture.parse(&messages_stream);

    assert_eq!(state1, ParsingState::kClosed);
    assert_eq!(messages1.len(), 2);
    let stream_status1 = stream_status1.expect("stream status");
    assert_eq!(stream_status1.code, 200);
    assert_eq!(stream_status1.message, "close");
    assert_eq!(state2, ParsingState::kClosed);
    assert!(messages2.is_empty());
    assert!(stream_status2.is_none());
}

#[test]
fn malformed_message() {
    let fixture = Fixture::new();
    let proto = create_babel_orca_message("session_id1", 123456, 5, true);
    let stream = stream_body(&[create_received_message(&proto)], None);
    // A byte with field number 0, which is an invalid field.
    let mut broken = stream.clone();
    broken.push(2);

    let (state1, messages1, stream_status1) = fixture.parse(&broken);

    // New calls should not parse and should keep returning `kError`.
    let (state2, messages2, stream_status2) = fixture.parse(&stream);

    assert_eq!(state1, ParsingState::kError);
    assert_eq!(messages1.len(), 1);
    assert!(stream_status1.is_none());
    assert_eq!(state2, ParsingState::kError);
    assert!(messages2.is_empty());
    assert!(stream_status2.is_none());
}

#[test]
fn invalid_receive_messages_response() {
    let fixture = Fixture::new();
    let invalid = stream_body(&[b"Invalid Message".to_vec()], None);
    let proto = create_babel_orca_message("session_id1", 123456, 5, true);
    let valid = stream_body(&[create_received_message(&proto)], None);

    let (state1, messages1, stream_status1) = fixture.parse(&invalid);

    // New calls should not parse and should keep returning `kError`.
    let (state2, messages2, stream_status2) = fixture.parse(&valid);

    assert_eq!(state1, ParsingState::kError);
    assert!(messages1.is_empty());
    assert!(stream_status1.is_none());
    assert_eq!(state2, ParsingState::kError);
    assert!(messages2.is_empty());
    assert!(stream_status2.is_none());
}

#[test]
fn pong_message() {
    let fixture = Fixture::new();
    let pong = ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::Pong(
            ReceiveMessagesResponse_Pong::default(),
        )),
        unknown_fields: Vec::new(),
    }
    .encode();
    let stream = stream_body(&[pong], None);

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(messages.is_empty());
    assert!(stream_status.is_none());
}

#[test]
fn non_babel_orca_message() {
    let fixture = Fixture::new();
    let not_babel_orca = ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(
            InboxMessage {
                message: b"NonBabelOrca".to_vec(),
                ..Default::default()
            },
        )),
        unknown_fields: Vec::new(),
    }
    .encode();
    let stream = stream_body(&[not_babel_orca], None);

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(messages.is_empty());
    assert!(stream_status.is_none());
}

#[test]
fn no_sender_email_id() {
    let fixture = Fixture::new();
    let proto = create_babel_orca_message("session_id", 123456, 5, true);
    let received = ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(
            InboxMessage {
                sender_id: Some(Id {
                    r#type: IdType_Type::GROUP_ID,
                    ..Default::default()
                }),
                message: proto.encode(),
                ..Default::default()
            },
        )),
        unknown_fields: Vec::new(),
    }
    .encode();
    let stream = stream_body(&[received], None);

    let (state, messages, stream_status) = fixture.parse(&stream);

    assert_eq!(state, ParsingState::kOk);
    assert!(stream_status.is_none());
    assert_eq!(messages.len(), 1);
    verify_babel_orca_message(&messages[0], &proto);
    verify_transcript_part(
        &messages[0].current_transcript,
        proto
            .current_transcript
            .as_ref()
            .expect("current transcript"),
    );
    verify_transcript_part(
        messages[0]
            .previous_transcript
            .as_ref()
            .expect("previous transcript"),
        proto
            .previous_transcript
            .as_ref()
            .expect("previous transcript"),
    );
    assert!(messages[0].sender_email.is_none());
}
