// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/boca/babelorca/cpp/proto_http_stream_parser.{h,cc}`.
//!
//! Parses a stream of `StreamBody` messages, which arrives in chunks of any
//! size. Each `messages` field is a result, and the `status` field ends the
//! stream. Fields that are not known are skipped. Data that cannot be parsed
//! moves the parser to the error state, and no more data is accepted then.
//!
//! The C++ uses protobuf's `CodedInputStream`. Its behaviour that this port
//! relies on is in the private [`CodedInputStream`] below.
//!
//! Sequence checks are left out: the parser is used on one sequence only.

use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::ParsingState;

/// Field numbers of `ash.babelorca.StreamBody` in
/// chromeos/ash/components/boca/babelorca/proto/stream_body.proto.
const STREAM_BODY_MESSAGES_FIELD_NUMBER: u32 = 1;
const STREAM_BODY_STATUS_FIELD_NUMBER: u32 = 2;

/// The tag type is the low 3 bits of the tag.
const TAG_TYPE_BITS: u32 = 3;

/// The wire types of protobuf. SGROUP and EGROUP are not used (values 3 and 4).
const WIRE_TYPE_VARINT: u32 = 0;
const WIRE_TYPE_I64: u32 = 1;
const WIRE_TYPE_LEN: u32 = 2;
const WIRE_TYPE_I32: u32 = 5;

/// The largest varint of protobuf, in bytes.
const MAX_VARINT_BYTES: usize = 10;

/// `base::span_before_offset` of a `CodedInputStream`: reads the wire format of
/// protobuf from a byte slice, and keeps its position.
struct CodedInputStream<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> CodedInputStream<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// The number of bytes that have been read.
    fn current_position(&self) -> usize {
        self.position
    }

    /// The bytes that are left.
    fn remaining(&self) -> &'a [u8] {
        self.data.get(self.position..).unwrap_or_default()
    }

    /// Reads a varint of up to 10 bytes. Fails if the data ends first, or if
    /// the varint is longer than 10 bytes. Bits above 64 are dropped.
    fn read_varint64(&mut self) -> Option<u64> {
        let mut result: u64 = 0;
        for index in 0..MAX_VARINT_BYTES {
            let byte = *self.remaining().get(index)?;
            result |= u64::from(byte & 0x7f).wrapping_shl(7 * index as u32);
            if byte & 0x80 == 0 {
                self.position += index + 1;
                return Some(result);
            }
        }
        None
    }

    /// Reads a varint and keeps its low 32 bits, as protobuf does.
    fn read_varint32(&mut self) -> Option<u32> {
        self.read_varint64().map(|value| value as u32)
    }

    /// Reads the tag of a field. Returns 0 if the tag is not fully available.
    fn read_tag(&mut self) -> u32 {
        self.read_varint32().unwrap_or(0)
    }

    /// Reads `length` bytes. Fails without reading if fewer bytes are left, so
    /// a length from the stream never sets how much memory is used.
    fn read_string(&mut self, length: usize) -> Option<Vec<u8>> {
        let bytes = self.remaining().get(..length)?.to_vec();
        self.position += length;
        Some(bytes)
    }

    /// Skips `length` bytes. Fails if fewer bytes are left.
    fn skip(&mut self, length: usize) -> bool {
        if self.remaining().len() < length {
            return false;
        }
        self.position += length;
        true
    }

    /// Reads a fixed-width little-endian number of `N` bytes.
    fn read_little_endian<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes: [u8; N] = self.remaining().get(..N)?.try_into().ok()?;
        self.position += N;
        Some(bytes)
    }

    fn read_little_endian32(&mut self) -> Option<u32> {
        self.read_little_endian::<4>().map(u32::from_le_bytes)
    }

    fn read_little_endian64(&mut self) -> Option<u64> {
        self.read_little_endian::<8>().map(u64::from_le_bytes)
    }
}

/// `IsValidWireType`.
fn is_valid_wire_type(wire_type: u32) -> bool {
    matches!(
        wire_type,
        WIRE_TYPE_VARINT | WIRE_TYPE_I64 | WIRE_TYPE_LEN | WIRE_TYPE_I32
    )
}

/// `GetWireType`: the low bits of the tag.
fn get_wire_type(tag: u32) -> u32 {
    tag & ((1 << TAG_TYPE_BITS) - 1)
}

/// `GetFieldNumber`: the tag without its wire type.
fn get_field_number(tag: u32) -> u32 {
    tag >> TAG_TYPE_BITS
}

/// `ash::babelorca::ProtoHttpStreamParser`.
pub struct ProtoHttpStreamParser {
    max_pending_size: usize,
    /// The messages and the status that are parsed and not taken yet. They
    /// are bytes, as the messages of the stream are binary data.
    parse_result: Vec<Vec<u8>>,
    current_state: ParsingState,
    /// The data that is not parsed yet. Empty once the parser has left the
    /// `kOk` state, since nothing more is kept then.
    read_buffer: Vec<u8>,
}

impl Default for ProtoHttpStreamParser {
    /// The default pending size is 2 KiB, as in the C++.
    fn default() -> Self {
        Self::new(2 * 1024)
    }
}

impl ProtoHttpStreamParser {
    /// `ProtoHttpStreamParser(size_t max_pending_size)`.
    pub fn new(max_pending_size: usize) -> Self {
        Self {
            max_pending_size,
            parse_result: Vec::new(),
            current_state: ParsingState::kOk,
            read_buffer: Vec::new(),
        }
    }

    /// `Append`: appends the stream data if the state is `kOk`, and parses what
    /// can be parsed. Returns the state after the call. If the state was not
    /// `kOk` before the call, the data is dropped and the state is returned.
    pub fn append(&mut self, data: &[u8]) -> ParsingState {
        if self.current_state != ParsingState::kOk {
            return self.current_state;
        }
        self.read_buffer.extend_from_slice(data);
        self.parse();
        self.current_state
    }

    /// `TakeParseResult`: returns the parsed messages and clears them.
    pub fn take_parse_result(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.parse_result)
    }

    /// `Parse`: parses the fields that are complete in the buffer, and keeps
    /// the rest for the next call.
    fn parse(&mut self) {
        if self.read_buffer.is_empty() {
            return;
        }
        let buffer = std::mem::take(&mut self.read_buffer);
        let mut input_stream = CodedInputStream::new(&buffer);
        let mut bytes_consumed = 0;
        let mut parse_next = true;
        while parse_next && bytes_consumed < buffer.len() {
            parse_next = self.parse_one_field(&mut input_stream);
            if parse_next {
                // `parse_next` is false after a status field. No more data is
                // accepted then, so the consumed count is not updated.
                bytes_consumed = input_stream.current_position();
            }
        }
        if self.current_state != ParsingState::kOk {
            return;
        }
        let unconsumed = buffer.get(bytes_consumed..).unwrap_or_default();
        if unconsumed.len() > self.max_pending_size {
            self.current_state = ParsingState::kError;
            return;
        }
        self.read_buffer = unconsumed.to_vec();
    }

    /// `ParseOneField`: returns true if a messages field was parsed. Returns
    /// false for a status field, for a field that is not complete, and for an
    /// error.
    fn parse_one_field(&mut self, input_stream: &mut CodedInputStream<'_>) -> bool {
        let tag = input_stream.read_tag();
        if tag == 0 {
            // The tag is not fully available yet.
            return false;
        }
        let wire_type = get_wire_type(tag);
        if !is_valid_wire_type(wire_type) {
            self.current_state = ParsingState::kError;
            return false;
        }
        let field_number = get_field_number(tag);
        if field_number == 0 {
            // An invalid field number.
            self.current_state = ParsingState::kError;
            return false;
        } else if field_number != STREAM_BODY_MESSAGES_FIELD_NUMBER
            && field_number != STREAM_BODY_STATUS_FIELD_NUMBER
        {
            return skip_field(input_stream, wire_type, &mut self.current_state);
        }

        // The field is either the status or the messages.
        if wire_type != WIRE_TYPE_LEN {
            self.current_state = ParsingState::kError;
            return false;
        }
        let Some(message_length) = input_stream.read_varint32() else {
            return false;
        };
        let Some(message) = input_stream.read_string(message_length as usize) else {
            return false;
        };
        self.parse_result.push(message);
        if field_number == STREAM_BODY_STATUS_FIELD_NUMBER {
            self.current_state = ParsingState::kClosed;
            return false;
        }
        true
    }
}

/// `SkipField`: returns true if the field was skipped. A wire type that is not
/// known is an error.
fn skip_field(
    input_stream: &mut CodedInputStream<'_>,
    wire_type: u32,
    current_state: &mut ParsingState,
) -> bool {
    match wire_type {
        WIRE_TYPE_VARINT => input_stream.read_varint64().is_some(),
        WIRE_TYPE_I64 => input_stream.read_little_endian64().is_some(),
        WIRE_TYPE_LEN => match input_stream.read_varint32() {
            Some(length) => input_stream.skip(length as usize),
            None => false,
        },
        WIRE_TYPE_I32 => input_stream.read_little_endian32().is_some(),
        _ => {
            *current_state = ParsingState::kError;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE1: &[u8] = b"message1";
    const MESSAGE2: &[u8] = b"message2";
    const MESSAGE3: &[u8] = b"message3";

    /// A protobuf varint.
    fn varint(mut value: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            let low = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                bytes.push(low);
                return bytes;
            }
            bytes.push(low | 0x80);
        }
    }

    /// A tag: the field number and the wire type.
    fn tag(field_number: u32, wire_type: u32) -> Vec<u8> {
        varint(u64::from(field_number << TAG_TYPE_BITS | wire_type))
    }

    /// A field with a length prefix.
    fn len_field(field_number: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = tag(field_number, WIRE_TYPE_LEN);
        bytes.extend(varint(payload.len() as u64));
        bytes.extend_from_slice(payload);
        bytes
    }

    /// `StreamBody` with one `messages` field per message.
    fn messages_body(messages: &[&[u8]]) -> Vec<u8> {
        messages
            .iter()
            .flat_map(|message| len_field(STREAM_BODY_MESSAGES_FIELD_NUMBER, message))
            .collect()
    }

    /// `Status` with a code and a message, as its serialized bytes.
    fn status_message(code: u64, message: &[u8]) -> Vec<u8> {
        let mut bytes = tag(1, WIRE_TYPE_VARINT);
        bytes.extend(varint(code));
        bytes.extend(len_field(2, message));
        bytes
    }

    /// `StreamBody` with a status field.
    fn status_body(code: u64, message: &[u8]) -> Vec<u8> {
        len_field(
            STREAM_BODY_STATUS_FIELD_NUMBER,
            &status_message(code, message),
        )
    }

    /// `StreamBody` with one `noop` field (field 15).
    fn noop_body(payload: &[u8]) -> Vec<u8> {
        len_field(15, payload)
    }

    /// `TestingMessage` with a fixed32 field (401), a fixed64 field (402) and an
    /// int64 field (403), each holding 11. The fields are in the order of their
    /// numbers, as protobuf serializes them.
    fn unknown_fields_message() -> Vec<u8> {
        let mut bytes = tag(401, WIRE_TYPE_I32);
        bytes.extend(11u32.to_le_bytes());
        bytes.extend(tag(402, WIRE_TYPE_I64));
        bytes.extend(11u64.to_le_bytes());
        bytes.extend(tag(403, WIRE_TYPE_VARINT));
        bytes.extend(varint(11));
        bytes
    }

    /// Appends `data`, and checks the state and that nothing is left after
    /// the results are taken.
    fn append_and_check_state(
        stream_parser: &mut ProtoHttpStreamParser,
        data: &[u8],
        expected_state: ParsingState,
    ) -> Vec<Vec<u8>> {
        let state = stream_parser.append(data);
        let results = stream_parser.take_parse_result();
        assert_eq!(state, expected_state);
        assert!(stream_parser.take_parse_result().is_empty());
        results
    }

    #[test]
    fn one_message_over_one_chunk() {
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results = append_and_check_state(
            &mut stream_parser,
            &messages_body(&[MESSAGE1]),
            ParsingState::kOk,
        );
        assert_eq!(results, vec![MESSAGE1.to_vec()]);
    }

    #[test]
    fn one_message_over_three_chunks() {
        let stream_string = messages_body(&[MESSAGE1]);
        let half = stream_string.len() / 2;
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results1 =
            append_and_check_state(&mut stream_parser, &stream_string[..1], ParsingState::kOk);
        let results2 = append_and_check_state(
            &mut stream_parser,
            &stream_string[1..1 + half],
            ParsingState::kOk,
        );
        let results3 = append_and_check_state(
            &mut stream_parser,
            &stream_string[1 + half..],
            ParsingState::kOk,
        );
        assert!(results1.is_empty());
        assert!(results2.is_empty());
        assert_eq!(results3, vec![MESSAGE1.to_vec()]);
    }

    #[test]
    fn multiple_messages_over_one_chunk() {
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results = append_and_check_state(
            &mut stream_parser,
            &messages_body(&[MESSAGE1, MESSAGE2, MESSAGE3]),
            ParsingState::kOk,
        );
        assert_eq!(
            results,
            vec![MESSAGE1.to_vec(), MESSAGE2.to_vec(), MESSAGE3.to_vec()]
        );
    }

    #[test]
    fn one_byte_per_chunk() {
        // Two streamed messages, separated by a noop.
        let stream_string = [
            messages_body(&[MESSAGE1]),
            noop_body(b"123456789"),
            messages_body(&[MESSAGE2]),
        ]
        .concat();
        let mut stream_parser = ProtoHttpStreamParser::default();
        for byte in &stream_string {
            stream_parser.append(&[*byte]);
        }
        let results = stream_parser.take_parse_result();
        assert_eq!(results, vec![MESSAGE1.to_vec(), MESSAGE2.to_vec()]);
    }

    #[test]
    fn status_streamed() {
        let stream_string = status_body(1, b"closed");
        let half = stream_string.len() / 2;
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results1 = append_and_check_state(
            &mut stream_parser,
            &stream_string[..half],
            ParsingState::kOk,
        );
        let results2 = append_and_check_state(
            &mut stream_parser,
            &stream_string[half..],
            ParsingState::kClosed,
        );
        // New data is not accepted after the stream is closed.
        let results3 = append_and_check_state(
            &mut stream_parser,
            &messages_body(&[MESSAGE1]),
            ParsingState::kClosed,
        );
        assert!(results1.is_empty());
        // The status is the serialized bytes of the Status message.
        assert_eq!(results2, vec![status_message(1, b"closed")]);
        assert!(results3.is_empty());
    }

    #[test]
    fn stop_accepting_data_on_error() {
        let mut stream_parser = ProtoHttpStreamParser::default();
        // Field number 0 and wire type 1 is not a valid field.
        let results1 = append_and_check_state(&mut stream_parser, &[1], ParsingState::kError);
        let results2 = append_and_check_state(
            &mut stream_parser,
            &messages_body(&[MESSAGE1]),
            ParsingState::kError,
        );
        assert!(results1.is_empty());
        assert!(results2.is_empty());
    }

    #[test]
    fn skip_unknown_fields() {
        let stream_string = [unknown_fields_message(), messages_body(&[MESSAGE1])].concat();
        let mut stream_parser = ProtoHttpStreamParser::default();
        for byte in &stream_string {
            assert_eq!(stream_parser.append(&[*byte]), ParsingState::kOk);
        }
        let results = stream_parser.take_parse_result();
        assert_eq!(results, vec![MESSAGE1.to_vec()]);
    }

    #[test]
    fn fails_if_pending_data_exceeded_max_pending_size() {
        let stream_string = messages_body(&[MESSAGE1, MESSAGE2]);
        let mut stream_parser = ProtoHttpStreamParser::new(5);
        // All the data except the last byte, so the second message is pending.
        let results = append_and_check_state(
            &mut stream_parser,
            &stream_string[..stream_string.len() - 1],
            ParsingState::kError,
        );
        assert_eq!(results, vec![MESSAGE1.to_vec()]);
    }

    #[test]
    fn parse_failure_invalid_wire_type() {
        // The wire type 6 is not valid.
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results =
            append_and_check_state(&mut stream_parser, &[(1 << 3) | 6], ParsingState::kError);
        assert!(results.is_empty());
    }

    #[test]
    fn parse_failure_sgroup_type_not_supported() {
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results =
            append_and_check_state(&mut stream_parser, &[(1 << 3) | 3], ParsingState::kError);
        assert!(results.is_empty());
    }

    #[test]
    fn parse_failure_egroup_type_not_supported() {
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results =
            append_and_check_state(&mut stream_parser, &[(1 << 3) | 4], ParsingState::kError);
        assert!(results.is_empty());
    }

    #[test]
    fn parse_failure_invalid_field_number() {
        // Field number 0 with wire type 2.
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results = append_and_check_state(&mut stream_parser, &[2], ParsingState::kError);
        assert!(results.is_empty());
    }

    #[test]
    fn parse_failure_unexpected_wire_type() {
        // The messages field with the varint wire type.
        let mut stream_parser = ProtoHttpStreamParser::default();
        let results = append_and_check_state(&mut stream_parser, &[1 << 3], ParsingState::kError);
        assert!(results.is_empty());
    }

    #[test]
    fn huge_length_waits_for_data_without_error() {
        // A length of 4 GiB, with no data after it. The parser waits, as it
        // does for any field that is not complete yet.
        let mut stream_parser = ProtoHttpStreamParser::default();
        let mut data = tag(STREAM_BODY_MESSAGES_FIELD_NUMBER, WIRE_TYPE_LEN);
        data.extend(varint(u64::from(u32::MAX)));
        let results = append_and_check_state(&mut stream_parser, &data, ParsingState::kOk);
        assert!(results.is_empty());
    }

    #[test]
    fn overlong_varint_in_a_skipped_field_is_left_pending() {
        // A field to skip whose varint has 11 bytes with the continuation bit.
        let mut data = tag(9, WIRE_TYPE_VARINT);
        data.extend(std::iter::repeat_n(0x80, 11));
        let mut stream_parser = ProtoHttpStreamParser::default();
        // The varint is never read, so the parser keeps the bytes as pending,
        // which is within the pending size.
        let results = append_and_check_state(&mut stream_parser, &data, ParsingState::kOk);
        assert!(results.is_empty());
    }

    #[test]
    fn coded_input_stream_reads_little_endian_and_strings() {
        let data = [0x01, 0x00, 0x00, 0x00, b'a', b'b'];
        let mut input = CodedInputStream::new(&data);
        assert_eq!(input.read_little_endian32(), Some(1));
        assert_eq!(input.current_position(), 4);
        assert_eq!(input.read_string(3), None);
        assert_eq!(input.read_string(2), Some(b"ab".to_vec()));
        assert_eq!(input.current_position(), 6);
    }
}
