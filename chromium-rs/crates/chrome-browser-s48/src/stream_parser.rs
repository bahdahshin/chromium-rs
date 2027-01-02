// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `StreamParser`, from `chrome/browser/nearby_sharing/instantmessaging/stream_parser.{h,cc}`.
//!
//! The stream is a serialized `StreamBody`. Its `messages` field (field 1) holds
//! a serialized `ReceiveMessagesResponse`, and its `noop` field (field 15) is a
//! keep-alive that carries no response. The generated protocol buffer for
//! `StreamBody` is not in any crate, so the response type `R` and the way to
//! decode its bytes are parameters: `parse_response` is called with the bytes
//! of each `messages` field, as `ParseFromString()` is in C++.

use std::fmt;

/// `StreamBody.messages`: the field number of the serialized responses.
pub const MESSAGES_FIELD_NUMBER: u32 = 1;
/// `StreamBody.noop`: the field number of the keep-alive messages.
pub const NOOP_FIELD_NUMBER: u32 = 15;

/// `kReadBufferSpareCapacity`: not needed here, since the buffer is a `Vec`.
const MINIMUM_BYTES_TO_PARSE_NEXT_MESSAGES_FIELD: usize = 2;
/// `WireFormatLite::WIRETYPE_LENGTH_DELIMITED`.
const WIRETYPE_LENGTH_DELIMITED: u32 = 2;

/// Decodes the bytes of a `messages` field.
pub type ParseResponse<R> = Box<dyn Fn(&[u8]) -> Option<R>>;

/// `StreamParser::StreamParsingResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StreamParsingResult {
    SuccessfullyParsedResponse,
    Noop,
    NotEnoughDataYet,
    ParsingUnexpectedlyFailed,
}

/// A reader over the bytes of the stream, like `CodedInputStream`.
struct CodedReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl CodedReader<'_> {
    /// `ReadVarint32`-style read of a varint of at most `max_bytes` bytes.
    /// Returns `None` when the bytes end first or the varint is too long. The
    /// position is not moved on failure.
    fn read_varint(&mut self, max_bytes: usize) -> Option<u64> {
        let mut value: u64 = 0;
        let mut shift = 0;
        let mut index = self.position;
        for _ in 0..max_bytes {
            let byte = *self.data.get(index)?;
            index += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                self.position = index;
                return Some(value);
            }
            shift += 7;
        }
        None
    }

    /// `CodedInputStream::ReadTag()`: returns 0 when no tag can be read.
    fn read_tag(&mut self) -> u32 {
        match self.read_varint(5) {
            Some(tag) if tag <= u64::from(u32::MAX) => tag as u32,
            _ => 0,
        }
    }

    /// `WireFormatLite::ReadBytes()`: a length followed by that many bytes. On
    /// failure the position is not moved.
    fn read_bytes(&mut self) -> Option<Vec<u8>> {
        let start = self.position;
        let length = match self.read_varint(5) {
            Some(length) => length,
            None => {
                self.position = start;
                return None;
            }
        };
        let remaining = self.data.len() - self.position;
        let length = usize::try_from(length)
            .ok()
            .filter(|length| *length <= remaining);
        match length {
            Some(length) => {
                let bytes = self.data[self.position..self.position + length].to_vec();
                self.position += length;
                Some(bytes)
            }
            None => {
                self.position = start;
                None
            }
        }
    }
}

/// `StreamParser`: takes the bytes of a stream and returns the responses that
/// are complete.
pub struct StreamParser<R> {
    /// The bytes that are not consumed yet.
    unparsed_data: Vec<u8>,
    /// `ParseFromString()` of `ReceiveMessagesResponse`. Returns `None` when the
    /// bytes are not a valid response.
    parse_response: ParseResponse<R>,
}

impl<R> fmt::Debug for StreamParser<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamParser")
            .field("unparsed_data", &self.unparsed_data.len())
            .finish()
    }
}

impl<R> StreamParser<R> {
    /// `StreamParser()`.
    pub fn new(parse_response: ParseResponse<R>) -> Self {
        Self {
            unparsed_data: Vec::new(),
            parse_response,
        }
    }

    /// `Append()`: adds the stream data, which is a partial or full serialized
    /// `StreamBody`, and returns the responses that can be parsed from the
    /// available data. If none can be parsed yet, the result is empty.
    pub fn append(&mut self, data: &[u8]) -> Vec<R> {
        self.unparsed_data.extend_from_slice(data);
        self.parse_stream_if_available()
    }

    /// `ParseStreamIfAvailable()`.
    fn parse_stream_if_available(&mut self) -> Vec<R> {
        let mut responses = Vec::new();
        if self.unparsed_data.len() < MINIMUM_BYTES_TO_PARSE_NEXT_MESSAGES_FIELD {
            return responses;
        }

        let mut bytes_consumed = 0;
        let mut continue_parsing = !self.unparsed_data.is_empty();
        while continue_parsing {
            let mut reader = CodedReader {
                data: &self.unparsed_data,
                position: bytes_consumed,
            };
            let (result, response) = self.parse_next_messages_field(&mut reader);
            match result {
                StreamParsingResult::SuccessfullyParsedResponse => {
                    if let Some(response) = response {
                        responses.push(response);
                    }
                    bytes_consumed = reader.position;
                    continue_parsing = bytes_consumed < self.unparsed_data.len();
                }
                StreamParsingResult::Noop => {
                    bytes_consumed = reader.position;
                    continue_parsing = bytes_consumed < self.unparsed_data.len();
                }
                StreamParsingResult::NotEnoughDataYet
                | StreamParsingResult::ParsingUnexpectedlyFailed => {
                    continue_parsing = false;
                }
            }
        }

        if bytes_consumed == 0 {
            return responses;
        }
        // Keeps the unread data at the start of the buffer.
        self.unparsed_data.drain(..bytes_consumed);
        responses
    }

    /// `ParseNextMessagesFieldFromStream()`. Reads one field of `StreamBody`
    /// from `reader`. The response is set only for the `messages` field.
    fn parse_next_messages_field(
        &self,
        reader: &mut CodedReader<'_>,
    ) -> (StreamParsingResult, Option<R>) {
        // A tag of zero means that no tag can be read yet.
        let tag = reader.read_tag();
        if tag == 0 {
            return (StreamParsingResult::NotEnoughDataYet, None);
        }
        let field_number = tag >> 3;
        if field_number != MESSAGES_FIELD_NUMBER && field_number != NOOP_FIELD_NUMBER {
            return (StreamParsingResult::ParsingUnexpectedlyFailed, None);
        }
        if tag & 7 != WIRETYPE_LENGTH_DELIMITED {
            return (StreamParsingResult::ParsingUnexpectedlyFailed, None);
        }
        let field_bytes = match reader.read_bytes() {
            Some(bytes) => bytes,
            None => return (StreamParsingResult::NotEnoughDataYet, None),
        };
        if field_number == NOOP_FIELD_NUMBER {
            return (StreamParsingResult::Noop, None);
        }
        match (self.parse_response)(&field_bytes) {
            Some(response) => (
                StreamParsingResult::SuccessfullyParsedResponse,
                Some(response),
            ),
            None => (StreamParsingResult::ParsingUnexpectedlyFailed, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A length-delimited field `number` with `payload`, as protobuf writes it.
    fn field(number: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        push_varint(
            &mut out,
            u64::from(number) << 3 | u64::from(WIRETYPE_LENGTH_DELIMITED),
        );
        push_varint(&mut out, payload.len() as u64);
        out.extend_from_slice(payload);
        out
    }

    fn push_varint(out: &mut Vec<u8>, mut value: u64) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }

    /// The response type of the tests is the bytes of the `messages` field.
    fn parser() -> StreamParser<Vec<u8>> {
        StreamParser::new(Box::new(|bytes: &[u8]| Some(bytes.to_vec())))
    }

    /// A parser whose responses are never valid.
    fn rejecting_parser() -> StreamParser<Vec<u8>> {
        StreamParser::new(Box::new(|_: &[u8]| None))
    }

    #[test]
    fn single_entire_message_at_once() {
        let mut parser = parser();
        let responses = parser.append(&field(MESSAGES_FIELD_NUMBER, b"hello"));
        assert_eq!(responses, vec![b"hello".to_vec()]);
    }

    #[test]
    fn multiple_entire_messages_at_once() {
        let mut parser = parser();
        let mut stream = field(MESSAGES_FIELD_NUMBER, b"first");
        stream.extend(field(MESSAGES_FIELD_NUMBER, b"second"));
        let responses = parser.append(&stream);
        assert_eq!(responses, vec![b"first".to_vec(), b"second".to_vec()]);
    }

    #[test]
    fn long_message_at_once() {
        let mut parser = parser();
        let payload = vec![0x5a; 300];
        let responses = parser.append(&field(MESSAGES_FIELD_NUMBER, &payload));
        assert_eq!(responses, vec![payload]);
    }

    #[test]
    fn single_message_split_at_every_position() {
        let message = field(MESSAGES_FIELD_NUMBER, b"split message");
        for pos in 1..message.len() {
            let mut parser = parser();
            assert!(parser.append(&message[..pos]).is_empty(), "split at {pos}");
            let responses = parser.append(&message[pos..]);
            assert_eq!(responses, vec![b"split message".to_vec()], "split at {pos}");
        }
    }

    #[test]
    fn multiple_messages_split() {
        let first = field(MESSAGES_FIELD_NUMBER, b"one");
        let second = field(MESSAGES_FIELD_NUMBER, b"two");
        let mut parser = parser();
        let mut chunk = first.clone();
        chunk.extend_from_slice(&second[..3]);
        assert_eq!(parser.append(&chunk), vec![b"one".to_vec()]);
        assert_eq!(parser.append(&second[3..]), vec![b"two".to_vec()]);
    }

    #[test]
    fn noop_is_consumed_without_a_response() {
        let mut parser = parser();
        let mut stream = field(NOOP_FIELD_NUMBER, b"");
        stream.extend(field(MESSAGES_FIELD_NUMBER, b"after noop"));
        assert_eq!(parser.append(&stream), vec![b"after noop".to_vec()]);
    }

    #[test]
    fn short_input_waits_for_two_bytes() {
        let mut parser = parser();
        assert!(parser.append(&[0x0a]).is_empty());
        let responses = parser.append(&[0x03, b'a', b'b', b'c']);
        assert_eq!(responses, vec![b"abc".to_vec()]);
    }

    #[test]
    fn unknown_field_stops_parsing() {
        let mut parser = parser();
        let mut stream = field(2, b"unknown");
        stream.extend(field(MESSAGES_FIELD_NUMBER, b"never"));
        assert!(parser.append(&stream).is_empty());
        // The unknown field stays at the start of the buffer.
        assert!(parser
            .append(&field(MESSAGES_FIELD_NUMBER, b"still stuck"))
            .is_empty());
    }

    #[test]
    fn wrong_wire_type_stops_parsing() {
        let mut parser = parser();
        // Field 1 with wire type varint (0) instead of length-delimited.
        let stream = [0x08, 0x05, 0x0a, 0x01, b'x'];
        assert!(parser.append(&stream).is_empty());
    }

    #[test]
    fn length_beyond_data_waits_for_more_bytes() {
        let mut parser = parser();
        let message = field(MESSAGES_FIELD_NUMBER, b"0123456789");
        assert!(parser.append(&message[..message.len() - 1]).is_empty());
        assert_eq!(
            parser.append(&message[message.len() - 1..]),
            vec![b"0123456789".to_vec()]
        );
    }

    #[test]
    fn invalid_response_stops_parsing() {
        let mut parser = rejecting_parser();
        assert!(parser
            .append(&field(MESSAGES_FIELD_NUMBER, b"bad"))
            .is_empty());
        assert!(parser
            .append(&field(MESSAGES_FIELD_NUMBER, b"also bad"))
            .is_empty());
    }

    #[test]
    fn varint_that_is_too_long_is_not_a_tag() {
        let mut reader = CodedReader {
            data: &[0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
            position: 0,
        };
        assert_eq!(reader.read_tag(), 0);
        assert_eq!(reader.position, 0);
    }
}
