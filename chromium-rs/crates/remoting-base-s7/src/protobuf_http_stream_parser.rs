// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/protobuf_http_stream_parser.h` and
//! `remoting/base/protobuf_http_stream_parser.cc`.
//!
//! [`ProtobufHttpStreamParser`] reads the data of a server stream. The data is
//! a sequence of `StreamBody` fields that may be cut at any byte: a message
//! (field 1), a status that closes the stream (field 2), and noops (field 15),
//! which are skipped. The parser keeps the bytes of an incomplete field until
//! more data arrives.
//!
//! The C++ parser reads with `google::protobuf::io::CodedInputStream`. This
//! port reads the same wire format with its own cursor, since the library is
//! not in the tree. The rules that matter here are kept:
//!
//! - A varint is at most 10 bytes, and it is truncated to 32 bits where the
//!   C++ reads a `uint32_t`.
//! - A tag of 0, or one with field number 0, cannot be read.
//! - A length that does not fit in an `int` cannot be read, and neither can a
//!   length that runs past the end of the data.
//! - A group is skipped up to its end tag, with at most 100 levels of nesting.
//!
//! Differences from the C++:
//!
//! - The callbacks are called after the parser's internal borrow is released,
//!   so a callback may call [`ProtobufHttpStreamParser::append`] again. The
//!   C++ code does not allow that.
//! - The parser decodes one field at a time from the front of its buffer, and
//!   removes the bytes of each field before its callback runs. The C++ code
//!   removes the bytes once, after all the fields of the call. The fields that
//!   are decoded and the callbacks that run are the same.
//! - The stream closed callback runs at most once. A second status field is
//!   decoded, and then it is ignored.
//! - The C++ deletes the parser when a callback deletes its owner, and then
//!   returns without reading the rest of the data. Here the parser is owned by
//!   a reference count, so it reads the rest of the buffered data. Its
//!   callbacks are the owner's, which must check that they are still valid.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::remoting::base::protobuf_http_client_messages::Status as ProtobufStatus;
use chromium_proto::wire::Message;
use remoting_base_s1::http_status::{Code, HttpStatus};

/// The field of `StreamBody` that holds one message.
const MESSAGES_FIELD_NUMBER: u32 = 1;
/// The field of `StreamBody` that holds the status that closes the stream.
const STATUS_FIELD_NUMBER: u32 = 2;

/// The wire type of a length-delimited field.
const WIRETYPE_LENGTH_DELIMITED: u32 = 2;
/// The wire type of a group end, which closes a group that was started.
const WIRETYPE_END_GROUP: u32 = 4;

/// The deepest nesting of groups that is skipped, as in C++.
const MAX_RECURSION_DEPTH: u32 = 100;

/// Receives each message of the stream. `ProtobufHttpStreamParser::MessageCallback`.
pub type MessageCallback = Rc<dyn Fn(&[u8])>;

/// Receives the status that closes the stream. Called at most once.
/// `ProtobufHttpStreamParser::StreamClosedCallback`.
pub type StreamClosedCallback = Box<dyn FnOnce(&HttpStatus)>;

/// Something that a decoded field does. The callbacks are called with the
/// parser's borrow released.
enum Event {
    Message(Vec<u8>),
    Closed(HttpStatus),
}

/// A reader over the buffered data, with the rules of `CodedInputStream`.
struct Input<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Input<'a> {
    /// `ReadVarint64`. A varint is at most 10 bytes.
    fn varint64(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = *self.data.get(self.pos)?;
            self.pos += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// `ReadVarint32`: the low 32 bits of the varint.
    fn varint32(&mut self) -> Option<u32> {
        self.varint64().map(|value| value as u32)
    }

    /// `ReadTag`. Returns `None` at the end of the data, and for a tag that is
    /// zero or has field number zero, since C++ returns zero for those.
    fn tag(&mut self) -> Option<u32> {
        let tag = self.varint32()?;
        if tag == 0 || tag >> 3 == 0 {
            return None;
        }
        Some(tag)
    }

    /// The next `len` bytes. `None` if there are fewer.
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    /// A length, then that many bytes. A length above `i32::MAX` is refused, as
    /// the C++ `int` size is.
    fn length_delimited(&mut self) -> Option<&'a [u8]> {
        let len = i32::try_from(self.varint32()?).ok()?;
        self.bytes(usize::try_from(len).ok()?)
    }

    /// `ReadMessage` of a status: a length, then the message. The message must
    /// be complete and valid.
    fn status(&mut self) -> Option<ProtobufStatus> {
        let bytes = self.length_delimited()?;
        ProtobufStatus::decode_partial(bytes).ok()
    }

    /// `SkipField` with the wire type of `tag`. Returns false if the field
    /// cannot be skipped yet, or has an unknown wire type.
    fn skip_field(&mut self, tag: u32) -> bool {
        self.skip_field_at_depth(tag, 0)
    }

    fn skip_field_at_depth(&mut self, tag: u32, depth: u32) -> bool {
        match tag & 7 {
            0 => self.varint64().is_some(),
            1 => self.bytes(8).is_some(),
            2 => self.length_delimited().is_some(),
            3 => self.skip_group(tag >> 3, depth + 1),
            5 => self.bytes(4).is_some(),
            _ => false,
        }
    }

    /// Skips the fields of a group up to its end tag, which has `field_number`.
    fn skip_group(&mut self, field_number: u32, depth: u32) -> bool {
        if depth > MAX_RECURSION_DEPTH {
            return false;
        }
        loop {
            let Some(tag) = self.tag() else {
                return false;
            };
            if tag & 7 == WIRETYPE_END_GROUP {
                return tag >> 3 == field_number;
            }
            if !self.skip_field_at_depth(tag, depth) {
                return false;
            }
        }
    }
}

/// `ValidateWireType`: the error that closes the stream if `wire_type` is not
/// length-delimited, or `None` if it is.
fn invalid_wire_type_status(field_number: u32, wire_type: u32) -> Option<HttpStatus> {
    if wire_type == WIRETYPE_LENGTH_DELIMITED {
        return None;
    }
    Some(HttpStatus::new(
        Code::UNKNOWN,
        format!("Invalid wire type {wire_type} for field number {field_number}"),
    ))
}

/// `ParseOneField`. Decodes the field at the start of `data`.
///
/// Returns `None` if the field cannot be decoded yet. Otherwise returns the
/// number of bytes the field used, and the event it causes, if any. An invalid
/// wire type closes the stream, and then the field counts as used, with only
/// its tag: the payload is decoded again as the next field, as in C++.
fn parse_one_field(data: &[u8]) -> Option<(usize, Option<Event>)> {
    let mut input = Input { data, pos: 0 };
    let tag = input.tag()?;
    let wire_type = tag & 7;
    let field_number = tag >> 3;
    match field_number {
        MESSAGES_FIELD_NUMBER => {
            if let Some(status) = invalid_wire_type_status(field_number, wire_type) {
                return Some((input.pos, Some(Event::Closed(status))));
            }
            let message = input.length_delimited()?;
            Some((input.pos, Some(Event::Message(message.to_vec()))))
        }
        STATUS_FIELD_NUMBER => {
            if let Some(status) = invalid_wire_type_status(field_number, wire_type) {
                return Some((input.pos, Some(Event::Closed(status))));
            }
            let status = input.status()?;
            let status = HttpStatus::from_protobuf_status(&status);
            Some((input.pos, Some(Event::Closed(status))))
        }
        _ => {
            // Noops (field 15) are skipped silently. The other unknown fields are
            // skipped too; C++ logs them with a warning, which this port does not write.
            if !input.skip_field(tag) {
                return None;
            }
            Some((input.pos, None))
        }
    }
}

/// Reads the stream of a server-streaming request. `remoting::ProtobufHttpStreamParser`.
pub struct ProtobufHttpStreamParser {
    state: RefCell<State>,
}

struct State {
    message_callback: MessageCallback,
    stream_closed_callback: Option<StreamClosedCallback>,
    // The data that is not decoded yet. It starts at the next field.
    read_buffer: Vec<u8>,
}

impl ProtobufHttpStreamParser {
    /// Creates a parser. Both callbacks must be set, as in C++.
    pub fn new(
        message_callback: MessageCallback,
        stream_closed_callback: StreamClosedCallback,
    ) -> Self {
        Self {
            state: RefCell::new(State {
                message_callback,
                stream_closed_callback: Some(stream_closed_callback),
                read_buffer: Vec::new(),
            }),
        }
    }

    /// Appends the stream data, which may be a partial or a full serialized
    /// `StreamBody`, and runs the callbacks for each field that can be decoded.
    pub fn append(&self, data: &[u8]) {
        self.state.borrow_mut().read_buffer.extend_from_slice(data);
        self.parse_stream_if_available();
    }

    /// Whether the parser has data that needs more input to make a field.
    pub fn has_pending_data(&self) -> bool {
        !self.state.borrow().read_buffer.is_empty()
    }

    /// `ParseStreamIfAvailable`.
    fn parse_stream_if_available(&self) {
        loop {
            let event = {
                let mut state = self.state.borrow_mut();
                let Some((consumed, event)) = parse_one_field(&state.read_buffer) else {
                    // The stream data can't be fully decoded yet.
                    return;
                };
                if consumed == 0 {
                    return;
                }
                state.read_buffer.drain(..consumed);
                event
            };
            match event {
                None => {}
                Some(Event::Message(message)) => {
                    let callback = self.state.borrow().message_callback.clone();
                    callback(&message);
                }
                Some(Event::Closed(status)) => {
                    // Taken out first, so that it runs once and without the borrow.
                    let callback = self.state.borrow_mut().stream_closed_callback.take();
                    if let Some(callback) = callback {
                        callback(&status);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::remoting::base::protobuf_http_client_messages::{
        Status as ProtobufStatus, StreamBody,
    };

    use super::*;

    const FIRST_TEST_MESSAGE: &[u8] = b"This is the first message.";
    const SECOND_TEST_MESSAGE: &[u8] = b"This is the second message.";
    const THIRD_TEST_MESSAGE: &[u8] = b"This is the third message.";

    /// The C++ `InvalidStreamBody` of `protobuf_http_client_test_messages.proto`:
    /// `int32 messages = 1` and `int64 status = 2`. Only the wire format of
    /// those fields is needed, so the bytes are written out.
    /// `messages = 1` is the tag of field 1 with wire type 0, then the value 1.
    const INVALID_MESSAGES_BYTES: &[u8] = &[0x08, 0x01];
    /// `status = 2`: the tag of field 2 with wire type 0, then the value 2.
    const INVALID_STATUS_BYTES: &[u8] = &[0x10, 0x02];

    /// Calls made by the parser, in order: messages and closing statuses.
    #[derive(Default)]
    struct Calls {
        messages: Vec<Vec<u8>>,
        closed: Vec<(i32, String)>,
    }

    fn new_parser() -> (ProtobufHttpStreamParser, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let message_calls = calls.clone();
        let message_callback: MessageCallback = Rc::new(move |message: &[u8]| {
            message_calls.borrow_mut().messages.push(message.to_vec());
        });
        let closed_calls = calls.clone();
        let closed_callback: StreamClosedCallback = Box::new(move |status: &HttpStatus| {
            closed_calls
                .borrow_mut()
                .closed
                .push((status.error_code().0, status.error_message().to_string()));
        });
        (
            ProtobufHttpStreamParser::new(message_callback, closed_callback),
            calls,
        )
    }

    fn default_stream() -> StreamBody {
        StreamBody {
            messages: vec![
                FIRST_TEST_MESSAGE.to_vec(),
                SECOND_TEST_MESSAGE.to_vec(),
                THIRD_TEST_MESSAGE.to_vec(),
            ],
            ..StreamBody::default()
        }
    }

    fn default_stream_data() -> Vec<u8> {
        default_stream().encode()
    }

    /// `SplitStringInMiddle`: the first half, and the rest.
    fn split_in_middle(input: &[u8]) -> (&[u8], &[u8]) {
        input.split_at(input.len() / 2)
    }

    fn expect_default_messages(calls: &Calls) {
        assert_eq!(
            calls.messages,
            vec![
                FIRST_TEST_MESSAGE.to_vec(),
                SECOND_TEST_MESSAGE.to_vec(),
                THIRD_TEST_MESSAGE.to_vec(),
            ]
        );
    }

    #[test]
    fn parse_stream_body_in_one_shot() {
        let (parser, calls) = new_parser();
        assert!(!parser.has_pending_data());
        parser.append(&default_stream_data());
        assert!(!parser.has_pending_data());
        expect_default_messages(&calls.borrow());
    }

    #[test]
    fn parse_split_stream_body() {
        let (parser, calls) = new_parser();
        let stream_data = default_stream_data();
        let (data_1, data_2) = split_in_middle(&stream_data);
        parser.append(data_1);
        assert!(parser.has_pending_data());
        parser.append(data_2);
        assert!(!parser.has_pending_data());
        expect_default_messages(&calls.borrow());
    }

    #[test]
    fn close_stream_with_cancelled() {
        let (parser, calls) = new_parser();
        let stream_body = StreamBody {
            status: Some(ProtobufStatus {
                code: Code::CANCELLED.0,
                message: "Cancelled".to_string(),
                unknown_fields: Vec::new(),
            }),
            ..StreamBody::default()
        };
        parser.append(&stream_body.encode());
        let calls = calls.borrow();
        assert_eq!(calls.closed.len(), 1);
        assert_eq!(calls.closed[0].0, Code::CANCELLED.0);
        assert_eq!(calls.closed[0].1, "Cancelled");
        assert!(calls.messages.is_empty());
    }

    #[test]
    fn parse_stream_body_with_noops_noops_ignored() {
        let (parser, calls) = new_parser();
        let mut stream_body = default_stream();
        for _ in 0..3 {
            stream_body.noop.push(b"111111111111111".to_vec());
        }
        parser.append(&stream_body.encode());
        assert!(!parser.has_pending_data());
        expect_default_messages(&calls.borrow());
    }

    #[test]
    fn parse_split_stream_body_with_only_noops_noops_ignored() {
        let (parser, calls) = new_parser();
        let stream_body = StreamBody {
            noop: vec![b"111111111111111".to_vec(); 3],
            ..StreamBody::default()
        };
        let stream_data = stream_body.encode();
        let (data_1, data_2) = split_in_middle(&stream_data);
        parser.append(data_1);
        assert!(parser.has_pending_data());
        parser.append(data_2);
        assert!(!parser.has_pending_data());
        let calls = calls.borrow();
        assert!(calls.messages.is_empty());
        assert!(calls.closed.is_empty());
    }

    #[test]
    fn parse_stream_body_with_invalid_messages_stream_is_closed() {
        let (parser, calls) = new_parser();
        parser.append(INVALID_MESSAGES_BYTES);
        let calls = calls.borrow();
        assert_eq!(calls.closed.len(), 1);
        assert_eq!(calls.closed[0].0, Code::UNKNOWN.0);
        assert!(calls.messages.is_empty());
    }

    #[test]
    fn parse_stream_body_with_invalid_status_stream_is_closed() {
        let (parser, calls) = new_parser();
        parser.append(INVALID_STATUS_BYTES);
        let calls = calls.borrow();
        assert_eq!(calls.closed.len(), 1);
        assert_eq!(calls.closed[0].0, Code::UNKNOWN.0);
        assert!(calls.messages.is_empty());
    }

    #[test]
    fn stream_closed_runs_only_once() {
        let (parser, calls) = new_parser();
        let mut data = StreamBody {
            status: Some(ProtobufStatus {
                code: Code::CANCELLED.0,
                message: "Cancelled".to_string(),
                unknown_fields: Vec::new(),
            }),
            ..StreamBody::default()
        }
        .encode();
        data.extend_from_slice(
            &StreamBody {
                status: Some(ProtobufStatus {
                    code: Code::UNKNOWN.0,
                    message: "Second".to_string(),
                    unknown_fields: Vec::new(),
                }),
                ..StreamBody::default()
            }
            .encode(),
        );
        parser.append(&data);
        assert_eq!(calls.borrow().closed.len(), 1);
    }

    #[test]
    fn partial_status_waits_for_more_data() {
        let (parser, calls) = new_parser();
        let data = StreamBody {
            status: Some(ProtobufStatus {
                code: Code::CANCELLED.0,
                message: "Cancelled".to_string(),
                unknown_fields: Vec::new(),
            }),
            ..StreamBody::default()
        }
        .encode();
        parser.append(&data[..data.len() - 1]);
        assert!(parser.has_pending_data());
        assert!(calls.borrow().closed.is_empty());
        parser.append(&data[data.len() - 1..]);
        assert!(!parser.has_pending_data());
        assert_eq!(calls.borrow().closed.len(), 1);
    }

    #[test]
    fn message_length_above_int_max_is_not_read() {
        // Tag of field 1 with wire type 2, then a length of 2^31: it is never
        // complete, so the parser keeps the bytes and calls nothing.
        let (parser, calls) = new_parser();
        parser.append(&[0x0a, 0x80, 0x80, 0x80, 0x80, 0x08]);
        assert!(parser.has_pending_data());
        let calls = calls.borrow();
        assert!(calls.messages.is_empty());
        assert!(calls.closed.is_empty());
    }

    #[test]
    fn unknown_field_is_skipped() {
        // Field 3 with wire type 2 and the bytes "abc", then a message.
        let mut data = vec![0x1a, 0x03, b'a', b'b', b'c'];
        data.extend_from_slice(
            &StreamBody {
                messages: vec![b"m".to_vec()],
                ..StreamBody::default()
            }
            .encode(),
        );
        let (parser, calls) = new_parser();
        parser.append(&data);
        assert_eq!(calls.borrow().messages, vec![b"m".to_vec()]);
    }
}
