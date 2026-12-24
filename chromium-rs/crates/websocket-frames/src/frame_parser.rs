// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Incremental WebSocket frame parser.
//!
//! Port of `net/websockets/websocket_frame_parser.{h,cc}`. The parser reads
//! frame headers from a byte stream that may be split anywhere and returns
//! payload chunks that borrow from the input. It does not unmask payloads.

use std::fmt;

use crate::frame::{
    close_code, MaskingKey, WebSocketFrameChunk, WebSocketFrameHeader, MASKING_KEY_LENGTH,
    MAXIMUM_FRAME_HEADER_SIZE,
};

const MAX_PAYLOAD_LENGTH_WITHOUT_EXTENDED_LENGTH_FIELD: u64 = 125;
const PAYLOAD_LENGTH_WITH_TWO_BYTE_EXTENDED_LENGTH_FIELD: u8 = 126;
const PAYLOAD_LENGTH_WITH_EIGHT_BYTE_EXTENDED_LENGTH_FIELD: u8 = 127;

const FINAL_BIT: u8 = 0x80;
const RESERVED1_BIT: u8 = 0x40;
const RESERVED2_BIT: u8 = 0x20;
const RESERVED3_BIT: u8 = 0x10;
const OPCODE_MASK: u8 = 0xF;
const MASK_BIT: u8 = 0x80;
const PAYLOAD_LENGTH_MASK: u8 = 0x7F;

/// Errors that make a parser permanently fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameParseError {
    /// A length field was not encoded in its shortest form, or was out of
    /// range for the 64-bit form.
    ProtocolError,
    /// A 64-bit length was larger than `i32::MAX`.
    MessageTooBig,
}

impl FrameParseError {
    /// The close status code that corresponds to this error.
    #[must_use]
    pub fn close_code(self) -> u16 {
        match self {
            Self::ProtocolError => close_code::PROTOCOL_ERROR,
            Self::MessageTooBig => close_code::MESSAGE_TOO_BIG,
        }
    }
}

impl fmt::Display for FrameParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProtocolError => f.write_str("protocol error"),
            Self::MessageTooBig => f.write_str("message too big"),
        }
    }
}

impl std::error::Error for FrameParseError {}

/// Decodes a frame header from the start of `data`.
///
/// Returns `Ok(None)` if `data` is too short to contain the whole header. Such
/// input is always shorter than `MAXIMUM_FRAME_HEADER_SIZE`, so callers can
/// buffer it safely. On success, returns the header and the number of bytes it
/// used.
fn parse_frame_header(
    data: &[u8],
) -> Result<Option<(WebSocketFrameHeader, usize)>, FrameParseError> {
    let (&first_byte, rest) = match data.split_first() {
        Some(parts) => parts,
        None => return Ok(None),
    };
    let (&second_byte, _) = match rest.split_first() {
        Some(parts) => parts,
        None => return Ok(None),
    };
    let mut position = 2usize;

    let mut payload_length = u64::from(second_byte & PAYLOAD_LENGTH_MASK);
    if payload_length == u64::from(PAYLOAD_LENGTH_WITH_TWO_BYTE_EXTENDED_LENGTH_FIELD) {
        let Some(bytes) = data
            .get(position..)
            .and_then(<[u8]>::first_chunk::<2>)
            .copied()
        else {
            return Ok(None);
        };
        position += 2;
        payload_length = u64::from(u16::from_be_bytes(bytes));
        if payload_length <= MAX_PAYLOAD_LENGTH_WITHOUT_EXTENDED_LENGTH_FIELD {
            return Err(FrameParseError::ProtocolError);
        }
    } else if payload_length == u64::from(PAYLOAD_LENGTH_WITH_EIGHT_BYTE_EXTENDED_LENGTH_FIELD) {
        let Some(bytes) = data
            .get(position..)
            .and_then(<[u8]>::first_chunk::<8>)
            .copied()
        else {
            return Ok(None);
        };
        position += 8;
        payload_length = u64::from_be_bytes(bytes);
        if payload_length <= u64::from(u16::MAX) || payload_length > i64::MAX as u64 {
            return Err(FrameParseError::ProtocolError);
        }
        if payload_length > i32::MAX as u64 {
            return Err(FrameParseError::MessageTooBig);
        }
    }

    let masked = second_byte & MASK_BIT != 0;
    let mut masking_key = [0u8; MASKING_KEY_LENGTH];
    if masked {
        let Some(key) = data
            .get(position..)
            .and_then(<[u8]>::first_chunk::<MASKING_KEY_LENGTH>)
            .copied()
        else {
            return Ok(None);
        };
        masking_key = key;
        position += MASKING_KEY_LENGTH;
    }

    let header = WebSocketFrameHeader {
        fin: first_byte & FINAL_BIT != 0,
        reserved1: first_byte & RESERVED1_BIT != 0,
        reserved2: first_byte & RESERVED2_BIT != 0,
        reserved3: first_byte & RESERVED3_BIT != 0,
        opcode: first_byte & OPCODE_MASK,
        masked,
        masking_key: MaskingKey::new(masking_key),
        payload_length,
    };
    Ok(Some((header, position)))
}

/// Removes the first `n` bytes of `data` and returns them. Returns `None` and
/// leaves `data` unchanged if there are fewer than `n` bytes.
fn take_front<'a>(data: &mut &'a mut [u8], n: usize) -> Option<&'a mut [u8]> {
    if n > data.len() {
        return None;
    }
    let slice = std::mem::take(data);
    let (head, tail) = slice.split_at_mut_checked(n)?;
    *data = tail;
    Some(head)
}

/// Parses WebSocket frames from a byte stream.
///
/// Feed bytes with `decode` as they arrive. Frame headers and payloads may be
/// split across calls. After a protocol error, every later `decode` call fails
/// with the same error.
#[derive(Debug, Default)]
pub struct WebSocketFrameParser {
    /// Bytes of a header that has not been completed yet. Never holds more
    /// than `MAXIMUM_FRAME_HEADER_SIZE` bytes.
    incomplete_header_buffer: Vec<u8>,
    /// Header of the frame in progress, if any.
    current_frame_header: Option<WebSocketFrameHeader>,
    /// Payload bytes already returned for the frame in progress.
    frame_offset: u64,
    error: Option<FrameParseError>,
}

impl WebSocketFrameParser {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes `data` and appends the resulting chunks to `chunks`.
    ///
    /// Each chunk's payload borrows from `data`. Callers may modify it in
    /// place, for example to unmask it. If an error occurs part way through,
    /// the chunks produced before the error stay in `chunks`, as in the C++
    /// version.
    ///
    /// Returns an error if the stream is malformed. From then on, every call
    /// returns the same error.
    pub fn decode<'a>(
        &mut self,
        data: &'a mut [u8],
        chunks: &mut Vec<WebSocketFrameChunk<'a>>,
    ) -> Result<(), FrameParseError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if data.is_empty() {
            return Ok(());
        }

        let mut data: &'a mut [u8] = data;
        let mut first_chunk = false;

        // Finish a header that was split across earlier calls.
        if !self.incomplete_header_buffer.is_empty() {
            let original_size = self.incomplete_header_buffer.len();
            let take = data
                .len()
                .min(MAXIMUM_FRAME_HEADER_SIZE.saturating_sub(original_size));
            let mut buffer = std::mem::take(&mut self.incomplete_header_buffer);
            if let Some(head) = data.get(..take) {
                buffer.extend_from_slice(head);
            }
            match parse_frame_header(&buffer) {
                Err(error) => {
                    self.error = Some(error);
                    return Err(error);
                }
                Ok(None) => {
                    self.incomplete_header_buffer = buffer;
                    return Ok(());
                }
                Ok(Some((header, consumed))) => {
                    // The header used `original_size` bytes from the buffer and
                    // the rest from the start of `data`.
                    let from_data = consumed.saturating_sub(original_size);
                    self.current_frame_header = Some(header);
                    let _ = take_front(&mut data, from_data);
                    first_chunk = true;
                }
            }
        }

        while !data.is_empty() || first_chunk {
            if self.current_frame_header.is_none() {
                match parse_frame_header(data) {
                    Err(error) => {
                        self.error = Some(error);
                        return Err(error);
                    }
                    Ok(None) => {
                        // Fewer than MAXIMUM_FRAME_HEADER_SIZE bytes remain
                        // here, so the buffer stays small.
                        self.incomplete_header_buffer.extend_from_slice(data);
                        return Ok(());
                    }
                    Ok(Some((header, consumed))) => {
                        self.current_frame_header = Some(header);
                        let _ = take_front(&mut data, consumed);
                        first_chunk = true;
                    }
                }
            }

            // The header was installed above or the function returned.
            let Some(header) = self.current_frame_header.take() else {
                break;
            };
            let payload_length = header.payload_length;
            let remaining = payload_length.saturating_sub(self.frame_offset);
            let available = u64::try_from(data.len()).unwrap_or(u64::MAX);
            let chunk_size = available.min(remaining);

            let mut chunk = WebSocketFrameChunk {
                header: first_chunk.then(|| header.clone()),
                final_chunk: false,
                payload: &mut [],
            };
            if chunk_size > 0 {
                if let Ok(size) = usize::try_from(chunk_size) {
                    if let Some(payload) = take_front(&mut data, size) {
                        chunk.payload = payload;
                        self.frame_offset = self.frame_offset.saturating_add(chunk_size);
                    }
                }
            }

            if self.frame_offset >= payload_length {
                chunk.final_chunk = true;
                self.frame_offset = 0;
            } else {
                self.current_frame_header = Some(header);
            }
            first_chunk = false;
            chunks.push(chunk);
        }
        Ok(())
    }

    /// Returns the error that stopped the parser, or `None` if it is healthy.
    #[must_use]
    pub fn error(&self) -> Option<FrameParseError> {
        self.error
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{mask_payload, opcode, OpCode};

    const HELLO: &[u8] = b"Hello, world!";
    const HELLO_FRAME: &[u8] = b"\x81\x0DHello, world!";
    const MASKED_HELLO_FRAME: &[u8] =
        b"\x81\x8D\xDE\xAD\xBE\xEF\x96\xC8\xD2\x83\xB1\x81\x9E\x98\xB1\xDF\xD2\x8B\xFF";

    // (frame header bytes, payload length, expected error)
    const FRAME_HEADER_TESTS: &[(&[u8], u64, Option<FrameParseError>)] = &[
        (b"\x81\x00", 0, None),
        (b"\x81\x7D", 125, None),
        (b"\x81\x7E\x00\x7E", 126, None),
        (b"\x81\x7E\xFF\xFF", 0xFFFF, None),
        (b"\x81\x7F\x00\x00\x00\x00\x00\x01\x00\x00", 0x10000, None),
        (
            b"\x81\x7F\x00\x00\x00\x00\x7F\xFF\xFF\xFF",
            0x7FFF_FFFF,
            None,
        ),
        (
            b"\x81\x7F\x00\x00\x00\x00\x80\x00\x00\x00",
            0x8000_0000,
            Some(FrameParseError::MessageTooBig),
        ),
        (
            b"\x81\x7F\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
            0x7FFF_FFFF_FFFF_FFFF,
            Some(FrameParseError::MessageTooBig),
        ),
    ];

    /// Decodes `data` with a fresh parser and returns the chunks' headers,
    /// payloads and final flags, plus the parser's error state.
    #[allow(clippy::type_complexity)]
    fn decode_once(
        data: &mut [u8],
    ) -> (
        Result<(), FrameParseError>,
        Vec<(Option<WebSocketFrameHeader>, Vec<u8>, bool)>,
    ) {
        let mut parser = WebSocketFrameParser::new();
        let mut chunks = Vec::new();
        let result = parser.decode(data, &mut chunks);
        let summary = chunks
            .into_iter()
            .map(|c| (c.header, c.payload.to_vec(), c.final_chunk))
            .collect();
        (result, summary)
    }

    #[test]
    fn decode_normal_frame() {
        let mut parser = WebSocketFrameParser::new();
        let mut data = HELLO_FRAME.to_vec();
        let mut frames = Vec::new();
        assert_eq!(parser.decode(&mut data, &mut frames), Ok(()));
        assert_eq!(parser.error(), None);
        assert_eq!(frames.len(), 1);
        let frame = &frames[0];
        let header = frame.header.as_ref().unwrap();
        assert!(header.fin);
        assert!(!header.reserved1);
        assert!(!header.reserved2);
        assert!(!header.reserved3);
        assert_eq!(header.opcode, opcode::TEXT);
        assert!(!header.masked);
        assert_eq!(header.payload_length, HELLO.len() as u64);
        assert!(frame.final_chunk);
        assert_eq!(&*frame.payload, HELLO);
    }

    #[test]
    fn decode_masked_frame() {
        let mut parser = WebSocketFrameParser::new();
        let mut data = MASKED_HELLO_FRAME.to_vec();
        let mut frames = Vec::new();
        assert_eq!(parser.decode(&mut data, &mut frames), Ok(()));
        assert_eq!(parser.error(), None);
        assert_eq!(frames.len(), 1);
        let frame = &mut frames[0];
        let header = frame.header.clone().unwrap();
        assert!(header.fin);
        assert!(!header.reserved1);
        assert!(!header.reserved2);
        assert!(!header.reserved3);
        assert_eq!(header.opcode, opcode::TEXT);
        assert!(header.masked);
        assert_eq!(header.payload_length, HELLO.len() as u64);
        assert!(frame.final_chunk);
        assert_eq!(frame.payload.len(), HELLO.len());
        mask_payload(&header.masking_key, 0, frame.payload);
        assert_eq!(&*frame.payload, HELLO);
    }

    #[test]
    fn decode_many_frames() {
        // (frame bytes, expected payload)
        let inputs: &[(&[u8], &[u8])] = &[
            (b"\x81\x05First", b"First"),
            (b"\x81\x06Second", b"Second"),
            (b"\x81\x05Third", b"Third"),
            (b"\x81\x06Fourth", b"Fourth"),
            (b"\x81\x05Fifth", b"Fifth"),
            (b"\x81\x05Sixth", b"Sixth"),
            (b"\x81\x07Seventh", b"Seventh"),
            (b"\x81\x06Eighth", b"Eighth"),
            (b"\x81\x05Ninth", b"Ninth"),
            (b"\x81\x05Tenth", b"Tenth"),
        ];
        let mut input = Vec::new();
        for (frame, _) in inputs {
            input.extend_from_slice(frame);
        }

        let mut parser = WebSocketFrameParser::new();
        let mut frames = Vec::new();
        assert_eq!(parser.decode(&mut input, &mut frames), Ok(()));
        assert_eq!(parser.error(), None);
        assert_eq!(frames.len(), inputs.len());

        for (frame, (_, expected_payload)) in frames.iter().zip(inputs) {
            assert!(frame.final_chunk);
            assert_eq!(&*frame.payload, *expected_payload);
            let header = frame.header.as_ref().unwrap();
            assert!(header.fin);
            assert!(!header.reserved1);
            assert!(!header.reserved2);
            assert!(!header.reserved3);
            assert_eq!(header.opcode, opcode::TEXT);
            assert!(!header.masked);
            assert_eq!(header.payload_length, expected_payload.len() as u64);
        }
    }

    #[test]
    fn decode_partial_frame() {
        let frame_header_size = 2;
        for cutting_pos in 0..HELLO.len() {
            let mut data = HELLO_FRAME.to_vec();
            let (input1, input2) = data.split_at_mut(frame_header_size + cutting_pos);
            let (expected1, expected2) = HELLO.split_at(cutting_pos);

            let mut parser = WebSocketFrameParser::new();
            let mut frames1 = Vec::new();
            assert_eq!(parser.decode(input1, &mut frames1), Ok(()));
            assert_eq!(parser.error(), None);
            assert_eq!(frames1.len(), 1);
            let frame1 = &frames1[0];
            assert!(!frame1.final_chunk);
            assert_eq!(&*frame1.payload, expected1);
            let header1 = frame1.header.as_ref().unwrap();
            assert!(header1.fin);
            assert!(!header1.masked);
            assert_eq!(header1.payload_length, HELLO.len() as u64);

            let mut frames2 = Vec::new();
            assert_eq!(parser.decode(input2, &mut frames2), Ok(()));
            assert_eq!(parser.error(), None);
            assert_eq!(frames2.len(), 1);
            let frame2 = &frames2[0];
            assert!(frame2.final_chunk);
            assert_eq!(&*frame2.payload, expected2);
            assert!(frame2.header.is_none());
        }
    }

    #[test]
    fn decode_partial_masked_frame() {
        let frame_header_size = 6;
        for cutting_pos in 0..HELLO.len() {
            let mut data = MASKED_HELLO_FRAME.to_vec();
            let (input1, input2) = data.split_at_mut(frame_header_size + cutting_pos);
            let (expected1, expected2) = HELLO.split_at(cutting_pos);

            let mut parser = WebSocketFrameParser::new();
            let mut frames1 = Vec::new();
            assert_eq!(parser.decode(input1, &mut frames1), Ok(()));
            assert_eq!(parser.error(), None);
            assert_eq!(frames1.len(), 1);
            let frame1 = &mut frames1[0];
            assert!(!frame1.final_chunk);
            let header1 = frame1.header.clone().unwrap();
            assert_eq!(frame1.payload.len(), expected1.len());
            mask_payload(&header1.masking_key, 0, frame1.payload);
            assert_eq!(&*frame1.payload, expected1);
            assert!(header1.fin);
            assert!(header1.masked);
            assert_eq!(header1.payload_length, HELLO.len() as u64);

            let mut frames2 = Vec::new();
            assert_eq!(parser.decode(input2, &mut frames2), Ok(()));
            assert_eq!(parser.error(), None);
            assert_eq!(frames2.len(), 1);
            let frame2 = &mut frames2[0];
            assert!(frame2.final_chunk);
            assert_eq!(frame2.payload.len(), expected2.len());
            mask_payload(&header1.masking_key, cutting_pos as u64, frame2.payload);
            assert_eq!(&*frame2.payload, expected2);
            assert!(frame2.header.is_none());
        }
    }

    #[test]
    fn decode_frames_of_various_lengths() {
        const MAX_PAYLOAD_SIZE: u64 = 200;
        for (header_bytes, frame_length, expected_error) in FRAME_HEADER_TESTS {
            let mut input = header_bytes.to_vec();
            let input_payload_size = (*frame_length).min(MAX_PAYLOAD_SIZE);
            input.extend(std::iter::repeat_n(b'a', input_payload_size as usize));

            let mut parser = WebSocketFrameParser::new();
            let mut frames = Vec::new();
            let result = parser.decode(&mut input, &mut frames);
            assert_eq!(result.err(), *expected_error);
            assert_eq!(parser.error(), *expected_error);
            if expected_error.is_some() {
                assert!(frames.is_empty());
                continue;
            }
            assert_eq!(frames.len(), 1);
            let frame = &frames[0];
            assert_eq!(frame.final_chunk, *frame_length == input_payload_size);
            assert_eq!(frame.payload.len(), input_payload_size as usize);
            assert!(frame.payload.iter().all(|&b| b == b'a'));
            let header = frame.header.as_ref().unwrap();
            assert!(header.fin);
            assert!(!header.masked);
            assert_eq!(header.opcode, opcode::TEXT);
            assert_eq!(header.payload_length, *frame_length);
        }
    }

    #[test]
    fn decode_partial_header() {
        for (header_bytes, frame_length, expected_error) in FRAME_HEADER_TESTS {
            let mut parser = WebSocketFrameParser::new();
            let last = header_bytes.len() - 1;
            let mut header_summary = None;
            let mut chunk_count = 0;
            for j in 0..header_bytes.len() {
                let mut buffer = header_bytes.to_vec();
                let mut frames = Vec::new();
                let byte = &mut buffer[j..j + 1];
                let result = parser.decode(byte, &mut frames);
                let failed = expected_error.is_some() && j == last;
                assert_eq!(result.is_ok(), !failed, "j={j}");
                if failed {
                    assert_eq!(parser.error(), *expected_error);
                } else {
                    assert_eq!(parser.error(), None);
                }
                if expected_error.is_none() && j == last {
                    assert_eq!(frames.len(), 1, "j={j}");
                } else {
                    assert_eq!(frames.len(), 0, "j={j}");
                }
                if let Some(frame) = frames.first() {
                    chunk_count += 1;
                    header_summary = frame.header.clone();
                    assert_eq!(frame.final_chunk, *frame_length == 0);
                    assert!(frame.payload.is_empty());
                }
            }
            if expected_error.is_none() {
                assert_eq!(chunk_count, 1);
                let header = header_summary.unwrap();
                assert!(header.fin);
                assert!(!header.masked);
                assert_eq!(header.opcode, opcode::TEXT);
                assert_eq!(header.payload_length, *frame_length);
            }
        }
    }

    #[test]
    fn invalid_length_encoding() {
        let cases: &[&[u8]] = &[
            // Two-byte length must be 126 or more.
            b"\x81\x7E\x00\x00",
            b"\x81\x7E\x00\x7D",
            // Eight-byte length must be 0x10000 or more.
            b"\x81\x7F\x00\x00\x00\x00\x00\x00\x00\x00",
            b"\x81\x7E\x00\x00\x00\x00\x00\x00\xFF\xFF",
        ];
        for case in cases {
            let mut parser = WebSocketFrameParser::new();
            let mut data = case.to_vec();
            let mut frames = Vec::new();
            assert_eq!(
                parser.decode(&mut data, &mut frames),
                Err(FrameParseError::ProtocolError)
            );
            assert_eq!(parser.error(), Some(FrameParseError::ProtocolError));
            assert!(frames.is_empty());

            // Errors are sticky.
            let mut empty: [u8; 0] = [];
            assert_eq!(
                parser.decode(&mut empty, &mut frames),
                Err(FrameParseError::ProtocolError)
            );
            let mut more = [0x81u8, 0x00];
            assert_eq!(
                parser.decode(&mut more, &mut frames),
                Err(FrameParseError::ProtocolError)
            );
            assert!(frames.is_empty());
        }
    }

    #[test]
    fn frame_types() {
        let cases: &[(&[u8], OpCode)] = &[
            (b"\x80\x00", opcode::CONTINUATION),
            (b"\x81\x00", opcode::TEXT),
            (b"\x82\x00", opcode::BINARY),
            (b"\x83\x00", opcode::DATA_UNUSED3),
            (b"\x84\x00", opcode::DATA_UNUSED4),
            (b"\x85\x00", opcode::DATA_UNUSED5),
            (b"\x86\x00", opcode::DATA_UNUSED6),
            (b"\x87\x00", opcode::DATA_UNUSED7),
            (b"\x88\x00", opcode::CLOSE),
            (b"\x89\x00", opcode::PING),
            (b"\x8A\x00", opcode::PONG),
            (b"\x8B\x00", opcode::CONTROL_UNUSED_B),
            (b"\x8C\x00", opcode::CONTROL_UNUSED_C),
            (b"\x8D\x00", opcode::CONTROL_UNUSED_D),
            (b"\x8E\x00", opcode::CONTROL_UNUSED_E),
            (b"\x8F\x00", opcode::CONTROL_UNUSED_F),
        ];
        for (bytes, expected_opcode) in cases {
            let (result, frames) = decode_once(&mut bytes.to_vec());
            assert_eq!(result, Ok(()));
            assert_eq!(frames.len(), 1);
            let (header, payload, final_chunk) = &frames[0];
            assert!(*final_chunk);
            assert!(payload.is_empty());
            let header = header.as_ref().unwrap();
            assert!(header.fin);
            assert!(!header.reserved1);
            assert!(!header.reserved2);
            assert!(!header.reserved3);
            assert_eq!(header.opcode, *expected_opcode);
            assert!(!header.masked);
            assert_eq!(header.payload_length, 0);
        }
    }

    #[test]
    fn final_bit_and_reserved_bits() {
        // (bytes, fin, reserved1, reserved2, reserved3)
        let cases: &[(&[u8], bool, bool, bool, bool)] = &[
            (b"\x81\x00", true, false, false, false),
            (b"\x01\x00", false, false, false, false),
            (b"\xC1\x00", true, true, false, false),
            (b"\xA1\x00", true, false, true, false),
            (b"\x91\x00", true, false, false, true),
            (b"\x71\x00", false, true, true, true),
            (b"\xF1\x00", true, true, true, true),
        ];
        for (bytes, fin, r1, r2, r3) in cases {
            let (result, frames) = decode_once(&mut bytes.to_vec());
            assert_eq!(result, Ok(()));
            assert_eq!(frames.len(), 1);
            let (header, payload, final_chunk) = &frames[0];
            assert!(*final_chunk);
            assert!(payload.is_empty());
            let header = header.as_ref().unwrap();
            assert_eq!(header.fin, *fin);
            assert_eq!(header.reserved1, *r1);
            assert_eq!(header.reserved2, *r2);
            assert_eq!(header.reserved3, *r3);
            assert_eq!(header.opcode, opcode::TEXT);
            assert!(!header.masked);
            assert_eq!(header.payload_length, 0);
        }
    }

    #[test]
    fn empty_input_is_ok() {
        let mut parser = WebSocketFrameParser::new();
        let mut frames = Vec::new();
        let mut empty: [u8; 0] = [];
        assert_eq!(parser.decode(&mut empty, &mut frames), Ok(()));
        assert!(frames.is_empty());
    }

    #[test]
    fn masking_key_is_kept_for_split_payload() {
        let key = MaskingKey::new([0xDE, 0xAD, 0xBE, 0xEF]);
        let mut data = vec![0x82, 0x84];
        data.extend_from_slice(&key.key);
        data.extend_from_slice(&[0, 0, 0, 0]);
        let mut parser = WebSocketFrameParser::new();
        let mut frames = Vec::new();
        let (first, rest) = data.split_at_mut(8);
        let (second, third) = rest.split_at_mut(1);
        assert_eq!(parser.decode(first, &mut frames), Ok(()));
        assert_eq!(parser.decode(second, &mut frames), Ok(()));
        assert_eq!(parser.decode(third, &mut frames), Ok(()));
        assert_eq!(frames.len(), 3);
        assert!(frames[2].final_chunk);
        assert_eq!(frames[0].header.as_ref().unwrap().masking_key, key);
        assert!(frames[1].header.is_none());
    }
}
