// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/boca/babelorca/cpp/tachyon_parsing_service.cc`.
//!
//! The service reads a Tachyon stream with [`ProtoHttpStreamParser`] and
//! converts each message to the mojom type. The C++ class binds its mojo
//! receiver to itself. Here the receiver is bound to a small target that holds
//! a `Weak` reference to the service, so the service does not own itself.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
    BabelOrcaMessage, ParsingState, StreamStatus, TranscriptPart,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::babel_orca_message::{
    BabelOrcaMessage as BabelOrcaMessageProto, TranscriptPart as TranscriptPartProto,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::ReceiveMessagesResponse;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::ReceiveMessagesResponse_BodyOneof;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_enums::IdType_Type;
use chromium_proto::wire::{self, Message};

use chromeos_ash_s46::proto_http_stream_parser::ProtoHttpStreamParser;

/// `babelorca::Status` of `stream_body.proto`. The message has two fields:
/// `int32 code = 1` and `string message = 2`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub code: i32,
    pub message: String,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for Status {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_plain::<wire::Int32>(
                &mut self.code,
                1,
                wire_type,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_plain::<wire::Str>(
                &mut self.message,
                2,
                wire_type,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_plain::<wire::Int32>(w, 1, &self.code);
        wire::put_plain::<wire::Str>(w, 2, &self.message);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<Status> = std::sync::LazyLock::new(Status::default);
        &DEFAULT
    }
}

/// Why a received message could not be converted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConversionStatus {
    /// The message is not a Babel Orca message, so it is skipped.
    NotBabelOrca,
    /// The data could not be parsed: the stream is broken.
    Error,
}

/// Parses the status that ends a closed stream. `None` if it does not parse.
fn convert_status_data_to_mojom(data: &[u8]) -> Option<StreamStatus> {
    let proto_status = Status::decode(data).ok()?;
    Some(StreamStatus {
        code: proto_status.code,
        message: proto_status.message,
    })
}

fn convert_transcript_part_to_mojom(transcript_proto: &TranscriptPartProto) -> TranscriptPart {
    TranscriptPart {
        transcript_id: transcript_proto.transcript_id,
        is_final: transcript_proto.is_final,
        language: transcript_proto.language.clone(),
        text: transcript_proto.text.clone(),
        text_index: transcript_proto.text_index,
    }
}

/// Converts one received message. Messages that are not Babel Orca messages
/// give `NotBabelOrca`, and data that does not parse gives `Error`.
fn convert_data_to_mojom(data: &[u8]) -> Result<BabelOrcaMessage, ConversionStatus> {
    let received_message =
        ReceiveMessagesResponse::decode(data).map_err(|_| ConversionStatus::Error)?;
    let inbox_message = match &received_message.body {
        Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(inbox_message)) => inbox_message,
        _ => return Err(ConversionStatus::NotBabelOrca),
    };
    let babel_orca_message_proto = BabelOrcaMessageProto::decode(&inbox_message.message)
        .map_err(|_| ConversionStatus::NotBabelOrca)?;

    let mut babel_orca_message_mojom = BabelOrcaMessage::default();
    let sender_id = inbox_message.sender_id.clone().unwrap_or_default();
    if sender_id.r#type == IdType_Type::EMAIL {
        babel_orca_message_mojom.sender_email = Some(sender_id.id);
    }
    babel_orca_message_mojom.session_id = babel_orca_message_proto.session_id;
    babel_orca_message_mojom.init_timestamp_ms = babel_orca_message_proto.init_timestamp_ms;
    babel_orca_message_mojom.order = babel_orca_message_proto.order;
    babel_orca_message_mojom.current_transcript = babel_orca_message_proto
        .current_transcript
        .as_ref()
        .map(convert_transcript_part_to_mojom)
        .unwrap_or_default();
    babel_orca_message_mojom.previous_transcript = babel_orca_message_proto
        .previous_transcript
        .as_ref()
        .map(convert_transcript_part_to_mojom);
    Ok(babel_orca_message_mojom)
}

/// The state of one stream: the parser, and the state that the parser left.
struct StreamState {
    /// `None` once the stream has left the `kOk` state, as in the C++.
    stream_parser: Option<ProtoHttpStreamParser>,
    parsing_state: ParsingState,
}

/// The callback of `Parse`: the state, the messages and the status of a closed stream.
pub type ParseCallback = Box<dyn FnOnce(ParsingState, Vec<BabelOrcaMessage>, Option<StreamStatus>)>;

/// `mojom::TachyonParsingService`, with `Parse(string stream_data)`. The stream is
/// `&[u8]`: the C++ mojom `string` carries the binary protobuf data of the stream,
/// which the generated trait, with a Rust `String`, cannot hold.
pub trait TachyonParsingServiceBytes {
    /// `Parse`: parses the next part of the stream, and calls `callback` with the
    /// state, the messages and the status of a closed stream.
    fn parse(&self, stream_data: Vec<u8>, callback: ParseCallback);
}

/// The parsing service. See the module documentation for the receiver.
pub struct TachyonParsingService {
    /// The binding of the receiver. It is kept here so that the pipe stays bound while
    /// the service lives; the calls reach the service through its target.
    _receiver: Receiver<dyn TachyonParsingServiceBytes>,
    state: RefCell<StreamState>,
}

impl TachyonParsingService {
    /// Binds `receiver` to a new service. The returned service must be kept
    /// alive by its owner, as the C++ object is.
    pub fn new(receiver: PendingReceiver<dyn TachyonParsingServiceBytes>) -> Rc<Self> {
        Rc::new_cyclic(|service: &Weak<TachyonParsingService>| {
            let target: Rc<dyn TachyonParsingServiceBytes> = Rc::new(ServiceTarget {
                service: service.clone(),
            });
            Self {
                _receiver: receiver.bind(target),
                state: RefCell::new(StreamState {
                    stream_parser: Some(ProtoHttpStreamParser::default()),
                    parsing_state: ParsingState::kOk,
                }),
            }
        })
    }

    /// Parses the next part of the stream. Returns the state, the messages and
    /// the status of a closed stream.
    pub(crate) fn parse_stream(
        &self,
        stream_data: &[u8],
    ) -> (ParsingState, Vec<BabelOrcaMessage>, Option<StreamStatus>) {
        let mut state = self.state.borrow_mut();
        if state.parsing_state != ParsingState::kOk {
            return (state.parsing_state, Vec::new(), None);
        }
        let Some(stream_parser) = state.stream_parser.as_mut() else {
            // The parser is released only when the state is not `kOk`.
            state.parsing_state = ParsingState::kError;
            return (ParsingState::kError, Vec::new(), None);
        };
        let append_state = stream_parser.append(stream_data);
        let parsed_data = stream_parser.take_parse_result();
        state.parsing_state = append_state;

        let mut messages = Vec::new();
        let mut stream_status = None;
        let last_index = parsed_data.len().wrapping_sub(1);
        for (i, data) in parsed_data.iter().enumerate() {
            if state.parsing_state == ParsingState::kClosed && i == last_index {
                stream_status = convert_status_data_to_mojom(data);
                if stream_status.is_none() {
                    state.parsing_state = ParsingState::kError;
                }
                break;
            }
            match convert_data_to_mojom(data) {
                Ok(message) => messages.push(message),
                Err(ConversionStatus::NotBabelOrca) => {}
                Err(ConversionStatus::Error) => {
                    state.parsing_state = ParsingState::kError;
                    break;
                }
            }
        }
        if state.parsing_state != ParsingState::kOk {
            state.stream_parser = None;
        }
        (state.parsing_state, messages, stream_status)
    }
}

/// The receiver target. It forwards the calls to the service while that lives.
struct ServiceTarget {
    service: Weak<TachyonParsingService>,
}

impl TachyonParsingServiceBytes for ServiceTarget {
    fn parse(&self, stream_data: Vec<u8>, callback: ParseCallback) {
        let Some(service) = self.service.upgrade() else {
            return;
        };
        let (state, messages, stream_status) = service.parse_stream(&stream_data);
        callback(state, messages, stream_status);
    }
}
