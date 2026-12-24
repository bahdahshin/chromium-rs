// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! WebSocket frame headers, masking and close payload parsing.
//!
//! Port of `net/websockets/websocket_frame.{h,cc}`. See the crate
//! documentation for the differences from the C++.

/// Opcode values from RFC 6455 Section 5.2. Only the low four bits are used.
pub mod opcode {
    pub const CONTINUATION: u8 = 0x0;
    pub const TEXT: u8 = 0x1;
    pub const BINARY: u8 = 0x2;
    pub const DATA_UNUSED3: u8 = 0x3;
    pub const DATA_UNUSED4: u8 = 0x4;
    pub const DATA_UNUSED5: u8 = 0x5;
    pub const DATA_UNUSED6: u8 = 0x6;
    pub const DATA_UNUSED7: u8 = 0x7;
    pub const CLOSE: u8 = 0x8;
    pub const PING: u8 = 0x9;
    pub const PONG: u8 = 0xA;
    pub const CONTROL_UNUSED_B: u8 = 0xB;
    pub const CONTROL_UNUSED_C: u8 = 0xC;
    pub const CONTROL_UNUSED_D: u8 = 0xD;
    pub const CONTROL_UNUSED_E: u8 = 0xE;
    pub const CONTROL_UNUSED_F: u8 = 0xF;

    /// Returns true for the data opcodes this implementation knows.
    #[must_use]
    pub const fn is_known_data(opcode: u8) -> bool {
        matches!(opcode, CONTINUATION | TEXT | BINARY)
    }

    /// Returns true for the control opcodes this implementation knows.
    #[must_use]
    pub const fn is_known_control(opcode: u8) -> bool {
        matches!(opcode, CLOSE | PING | PONG)
    }

    /// Returns true for the reserved data opcodes (0x3 to 0x7).
    #[must_use]
    pub const fn is_reserved_data(opcode: u8) -> bool {
        matches!(
            opcode,
            DATA_UNUSED3 | DATA_UNUSED4 | DATA_UNUSED5 | DATA_UNUSED6 | DATA_UNUSED7
        )
    }

    /// Returns true for the reserved control opcodes (0xB to 0xF).
    #[must_use]
    pub const fn is_reserved_control(opcode: u8) -> bool {
        matches!(
            opcode,
            CONTROL_UNUSED_B
                | CONTROL_UNUSED_C
                | CONTROL_UNUSED_D
                | CONTROL_UNUSED_E
                | CONTROL_UNUSED_F
        )
    }
}

/// Status codes used when closing a connection. Codes that must never be sent
/// on the wire are included because `parse_close_frame` reports them.
pub mod close_code {
    pub const NORMAL_CLOSURE: u16 = 1000;
    pub const PROTOCOL_ERROR: u16 = 1002;
    pub const NO_STATUS_RECEIVED: u16 = 1005;
    pub const ABNORMAL_CLOSURE: u16 = 1006;
    pub const MESSAGE_TOO_BIG: u16 = 1009;
    pub const TLS_HANDSHAKE: u16 = 1015;
}

/// Size of the fixed part of a frame header.
pub const BASE_HEADER_SIZE: usize = 2;
/// Largest extended payload length field, in bytes.
pub const MAXIMUM_EXTENDED_LENGTH_SIZE: usize = 8;
/// Length of the masking key, in bytes.
pub const MASKING_KEY_LENGTH: usize = 4;
/// Largest possible frame header: base, extended length and masking key.
pub const MAXIMUM_FRAME_HEADER_SIZE: usize =
    BASE_HEADER_SIZE + MAXIMUM_EXTENDED_LENGTH_SIZE + MASKING_KEY_LENGTH;

/// Operation code. Only values 0 to 15 fit on the wire.
pub type OpCode = u8;

const FINAL_BIT: u8 = 0x80;
const RESERVED1_BIT: u8 = 0x40;
const RESERVED2_BIT: u8 = 0x20;
const RESERVED3_BIT: u8 = 0x10;
const OPCODE_MASK: u8 = 0xF;
const MASK_BIT: u8 = 0x80;
const MAX_PAYLOAD_LENGTH_WITHOUT_EXTENDED_LENGTH_FIELD: u64 = 125;
const PAYLOAD_LENGTH_WITH_TWO_BYTE_EXTENDED_LENGTH_FIELD: u8 = 126;
const PAYLOAD_LENGTH_WITH_EIGHT_BYTE_EXTENDED_LENGTH_FIELD: u8 = 127;

/// The four-byte masking key that XORs a frame's payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaskingKey {
    pub key: [u8; MASKING_KEY_LENGTH],
}

impl MaskingKey {
    #[must_use]
    pub const fn new(key: [u8; MASKING_KEY_LENGTH]) -> Self {
        Self { key }
    }
}

/// A WebSocket frame header, with one field per element of RFC 6455 Section
/// 5.2. Named `fin` because `final` is a reserved word in Rust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSocketFrameHeader {
    pub fin: bool,
    pub reserved1: bool,
    pub reserved2: bool,
    pub reserved3: bool,
    pub opcode: OpCode,
    pub masked: bool,
    /// Zero when `masked` is false.
    pub masking_key: MaskingKey,
    pub payload_length: u64,
}

impl WebSocketFrameHeader {
    /// Creates a header with every flag clear and an empty payload.
    #[must_use]
    pub fn new(opcode: OpCode) -> Self {
        Self {
            fin: false,
            reserved1: false,
            reserved2: false,
            reserved3: false,
            opcode,
            masked: false,
            masking_key: MaskingKey::default(),
            payload_length: 0,
        }
    }
}

/// A complete frame. The payload is always unmasked, even if the frame was
/// masked on the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSocketFrame<'a> {
    pub header: WebSocketFrameHeader,
    pub payload: &'a [u8],
}

impl<'a> WebSocketFrame<'a> {
    #[must_use]
    pub fn new(opcode: OpCode) -> Self {
        Self {
            header: WebSocketFrameHeader::new(opcode),
            payload: &[],
        }
    }
}

/// One piece of a frame as produced by `WebSocketFrameParser::decode`.
///
/// The payload borrows from the buffer passed to `decode` and is not unmasked
/// by the parser. The header is present only on the first chunk of a frame.
#[derive(Debug)]
pub struct WebSocketFrameChunk<'a> {
    pub header: Option<WebSocketFrameHeader>,
    /// True if this chunk ends the frame.
    pub final_chunk: bool,
    /// May be empty, particularly on the first chunk.
    pub payload: &'a mut [u8],
}

/// Returns the number of bytes in the frame header for `header`, from 2 to 14.
#[must_use]
pub fn frame_header_size(header: &WebSocketFrameHeader) -> usize {
    let extended_length_size =
        if header.payload_length > MAX_PAYLOAD_LENGTH_WITHOUT_EXTENDED_LENGTH_FIELD {
            if header.payload_length <= u64::from(u16::MAX) {
                2
            } else {
                8
            }
        } else {
            0
        };
    let masking_key_size = if header.masked { MASKING_KEY_LENGTH } else { 0 };
    BASE_HEADER_SIZE + extended_length_size + masking_key_size
}

/// Errors from `write_frame_header`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteHeaderError {
    /// The output buffer is smaller than `frame_header_size`.
    BufferTooSmall,
    /// `masking_key` is present but `header.masked` is false, or the reverse.
    MaskingKeyMismatch,
}

/// Writes everything except the payload of a frame into `buffer`, and returns
/// the number of bytes written.
///
/// If `header.masked` is true, `masking_key` must be `Some`; otherwise it must
/// be `None`. Nothing is written on error.
pub fn write_frame_header(
    header: &WebSocketFrameHeader,
    masking_key: Option<&MaskingKey>,
    buffer: &mut [u8],
) -> Result<usize, WriteHeaderError> {
    let size = frame_header_size(header);
    if size > buffer.len() {
        return Err(WriteHeaderError::BufferTooSmall);
    }
    if header.masked != masking_key.is_some() {
        return Err(WriteHeaderError::MaskingKeyMismatch);
    }

    let mut first_byte = 0u8;
    if header.fin {
        first_byte |= FINAL_BIT;
    }
    if header.reserved1 {
        first_byte |= RESERVED1_BIT;
    }
    if header.reserved2 {
        first_byte |= RESERVED2_BIT;
    }
    if header.reserved3 {
        first_byte |= RESERVED3_BIT;
    }
    first_byte |= header.opcode & OPCODE_MASK;

    let length = header.payload_length;
    let (length_field, extended_length_size): (u8, usize) =
        if length <= MAX_PAYLOAD_LENGTH_WITHOUT_EXTENDED_LENGTH_FIELD {
            // Fits in 7 bits by the check above.
            (length as u8, 0)
        } else if length <= u64::from(u16::MAX) {
            (PAYLOAD_LENGTH_WITH_TWO_BYTE_EXTENDED_LENGTH_FIELD, 2)
        } else {
            (PAYLOAD_LENGTH_WITH_EIGHT_BYTE_EXTENDED_LENGTH_FIELD, 8)
        };
    let mut second_byte = length_field;
    if header.masked {
        second_byte |= MASK_BIT;
    }

    let mut out = [0u8; MAXIMUM_FRAME_HEADER_SIZE];
    out[0] = first_byte;
    out[1] = second_byte;
    let mut written = BASE_HEADER_SIZE;
    match extended_length_size {
        2 => {
            // Truncation is intended: the value is at most u16::MAX here.
            out[written..written + 2].copy_from_slice(&(length as u16).to_be_bytes());
            written += 2;
        }
        8 => {
            out[written..written + 8].copy_from_slice(&length.to_be_bytes());
            written += 8;
        }
        _ => {}
    }
    if let Some(key) = masking_key {
        out[written..written + MASKING_KEY_LENGTH].copy_from_slice(&key.key);
        written += MASKING_KEY_LENGTH;
    }
    debug_assert_eq!(written, size);

    let destination = buffer
        .get_mut(..written)
        .ok_or(WriteHeaderError::BufferTooSmall)?;
    destination.copy_from_slice(&out[..written]);
    Ok(written)
}

/// Masks or unmasks `data` in place with `masking_key`.
///
/// `data` starts `frame_offset` bytes into the frame payload, so split
/// payloads can be processed piece by piece. Byte `i` of `data` is XORed with
/// key byte `(frame_offset + i) % 4`. Because XOR is its own inverse, the same
/// call unmasks a payload.
pub fn mask_payload(masking_key: &MaskingKey, frame_offset: u64, data: &mut [u8]) {
    // Only the position within the key matters, so reduce the offset first.
    let key_start = (frame_offset % MASKING_KEY_LENGTH as u64) as usize;
    for (byte, key_byte) in data
        .iter_mut()
        .zip(masking_key.key.iter().cycle().skip(key_start))
    {
        *byte ^= key_byte;
    }
}

/// Result of `parse_close_frame`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseCloseFrameResult<'a> {
    /// Status code. `close_code::NO_STATUS_RECEIVED` if the frame had no code.
    pub code: u16,
    /// Reason text. Empty if the frame had none.
    pub reason: &'a str,
    /// Set when the frame was a protocol error. Points to static text.
    pub error: Option<&'static str>,
}

impl<'a> ParseCloseFrameResult<'a> {
    fn ok(code: u16, reason: &'a str) -> Self {
        Self {
            code,
            reason,
            error: None,
        }
    }

    fn protocol_error(error: &'static str) -> Self {
        Self {
            code: close_code::PROTOCOL_ERROR,
            reason: "",
            error: Some(error),
        }
    }
}

/// Parses the payload of a Close frame into a status code and reason.
///
/// Mirrors the C++ checks in order: an empty payload has no status, a
/// one-byte payload is an error, reserved codes (1005, 1006, 1015) are an
/// error, a two-byte payload has no reason, and an invalid UTF-8 reason is an
/// error. The reason is checked as UTF-8 with noncharacters allowed.
#[must_use]
pub fn parse_close_frame(payload: &[u8]) -> ParseCloseFrameResult<'_> {
    match payload {
        [] => ParseCloseFrameResult::ok(close_code::NO_STATUS_RECEIVED, ""),
        [_] => ParseCloseFrameResult::protocol_error(
            "Received a broken close frame with an invalid size of 1 byte.",
        ),
        [high, low, reason_bytes @ ..] => {
            let code = u16::from_be_bytes([*high, *low]);
            if matches!(
                code,
                close_code::NO_STATUS_RECEIVED
                    | close_code::ABNORMAL_CLOSURE
                    | close_code::TLS_HANDSHAKE
            ) {
                return ParseCloseFrameResult::protocol_error(
                    "Received a broken close frame containing a reserved status code.",
                );
            }
            if reason_bytes.is_empty() {
                return ParseCloseFrameResult::ok(code, "");
            }
            match std::str::from_utf8(reason_bytes) {
                Ok(reason) => ParseCloseFrameResult::ok(code, reason),
                Err(_) => ParseCloseFrameResult {
                    code: close_code::PROTOCOL_ERROR,
                    reason: "Invalid UTF-8 in Close frame",
                    error: Some("Received a broken close frame containing invalid UTF-8."),
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_header(header: &WebSocketFrameHeader, key: Option<&MaskingKey>) -> Vec<u8> {
        let mut output = vec![0u8; MAXIMUM_FRAME_HEADER_SIZE];
        let written = write_frame_header(header, key, &mut output).unwrap();
        output.truncate(written);
        output
    }

    #[test]
    fn frame_lengths() {
        let cases: &[(&[u8], u64)] = &[
            (b"\x81\x00", 0),
            (b"\x81\x7D", 125),
            (b"\x81\x7E\x00\x7E", 126),
            (b"\x81\x7E\xFF\xFF", 0xFFFF),
            (b"\x81\x7F\x00\x00\x00\x00\x00\x01\x00\x00", 0x10000),
            (
                b"\x81\x7F\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
                0x7FFF_FFFF_FFFF_FFFF,
            ),
        ];
        for (expected, length) in cases {
            let mut header = WebSocketFrameHeader::new(opcode::TEXT);
            header.fin = true;
            header.payload_length = *length;
            assert_eq!(write_header(&header, None), *expected);
        }
    }

    #[test]
    fn frame_lengths_with_masking() {
        let key = MaskingKey::new([0xDE, 0xAD, 0xBE, 0xEF]);
        let cases: &[(&[u8], u64)] = &[
            (b"\x81\x80\xDE\xAD\xBE\xEF", 0),
            (b"\x81\xFD\xDE\xAD\xBE\xEF", 125),
            (b"\x81\xFE\x00\x7E\xDE\xAD\xBE\xEF", 126),
            (b"\x81\xFE\xFF\xFF\xDE\xAD\xBE\xEF", 0xFFFF),
            (
                b"\x81\xFF\x00\x00\x00\x00\x00\x01\x00\x00\xDE\xAD\xBE\xEF",
                0x10000,
            ),
            (
                b"\x81\xFF\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xDE\xAD\xBE\xEF",
                0x7FFF_FFFF_FFFF_FFFF,
            ),
        ];
        for (expected, length) in cases {
            let mut header = WebSocketFrameHeader::new(opcode::TEXT);
            header.fin = true;
            header.masked = true;
            header.payload_length = *length;
            assert_eq!(write_header(&header, Some(&key)), *expected);
        }
    }

    #[test]
    fn frame_opcodes() {
        let cases: &[(&[u8], OpCode)] = &[
            (b"\x80\x00", opcode::CONTINUATION),
            (b"\x81\x00", opcode::TEXT),
            (b"\x82\x00", opcode::BINARY),
            (b"\x88\x00", opcode::CLOSE),
            (b"\x89\x00", opcode::PING),
            (b"\x8A\x00", opcode::PONG),
            // Undefined opcodes are accepted by the writer.
            (b"\x83\x00", 0x3),
            (b"\x84\x00", 0x4),
            (b"\x85\x00", 0x5),
            (b"\x86\x00", 0x6),
            (b"\x87\x00", 0x7),
            (b"\x8B\x00", 0xB),
            (b"\x8C\x00", 0xC),
            (b"\x8D\x00", 0xD),
            (b"\x8E\x00", 0xE),
            (b"\x8F\x00", 0xF),
        ];
        for (expected, op) in cases {
            let mut header = WebSocketFrameHeader::new(*op);
            header.fin = true;
            header.payload_length = 0;
            assert_eq!(write_header(&header, None), *expected);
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
        for (expected, fin, r1, r2, r3) in cases {
            let mut header = WebSocketFrameHeader::new(opcode::TEXT);
            header.fin = *fin;
            header.reserved1 = *r1;
            header.reserved2 = *r2;
            header.reserved3 = *r3;
            assert_eq!(write_header(&header, None), *expected);
        }
    }

    #[test]
    fn insufficient_buffer_size() {
        // (payload_length, masked, expected_header_size)
        let cases: &[(u64, bool, usize)] = &[
            (0, false, 2),
            (125, false, 2),
            (126, false, 4),
            (0xFFFF, false, 4),
            (0x10000, false, 10),
            (0x7FFF_FFFF_FFFF_FFFF, false, 10),
            (0, true, 6),
            (125, true, 6),
            (126, true, 8),
            (0xFFFF, true, 8),
            (0x10000, true, 14),
            (0x7FFF_FFFF_FFFF_FFFF, true, 14),
        ];
        let key = MaskingKey::new([1, 2, 3, 4]);
        for (length, masked, expected_size) in cases {
            let mut header = WebSocketFrameHeader::new(opcode::TEXT);
            header.fin = true;
            header.masked = *masked;
            header.payload_length = *length;
            let key_arg = if *masked { Some(&key) } else { None };
            let mut buffer = [0u8; MAXIMUM_FRAME_HEADER_SIZE];
            let short = &mut buffer[..expected_size - 1];
            assert_eq!(
                write_frame_header(&header, key_arg, short),
                Err(WriteHeaderError::BufferTooSmall)
            );
            assert_eq!(frame_header_size(&header), *expected_size);
        }
    }

    #[test]
    fn masking_key_mismatch_is_rejected() {
        let key = MaskingKey::new([1, 2, 3, 4]);
        let mut buffer = [0u8; MAXIMUM_FRAME_HEADER_SIZE];

        let unmasked = WebSocketFrameHeader::new(opcode::TEXT);
        assert_eq!(
            write_frame_header(&unmasked, Some(&key), &mut buffer),
            Err(WriteHeaderError::MaskingKeyMismatch)
        );

        let mut masked = WebSocketFrameHeader::new(opcode::TEXT);
        masked.masked = true;
        assert_eq!(
            write_frame_header(&masked, None, &mut buffer),
            Err(WriteHeaderError::MaskingKeyMismatch)
        );
    }

    #[test]
    fn mask_payload_vectors() {
        // (key, frame_offset, input, expected output)
        type MaskCase<'a> = ([u8; 4], u64, &'a [u8], &'a [u8]);
        let cases: &[MaskCase] = &[
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                0,
                b"FooBar",
                b"\x98\xC2\xD1\xAD\xBF\xDF",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                1,
                b"FooBar",
                b"\xEB\xD1\x80\x9C\xCC\xCC",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                2,
                b"FooBar",
                b"\xF8\x80\xB1\xEF\xDF\x9D",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                3,
                b"FooBar",
                b"\xA9\xB1\xC2\xFC\x8E\xAC",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                4,
                b"FooBar",
                b"\x98\xC2\xD1\xAD\xBF\xDF",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                42,
                b"FooBar",
                b"\xF8\x80\xB1\xEF\xDF\x9D",
            ),
            ([0xDE, 0xAD, 0xBE, 0xEF], 0, b"", b""),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                0,
                b"\xDE\xAD\xBE\xEF",
                b"\x00\x00\x00\x00",
            ),
            (
                [0xDE, 0xAD, 0xBE, 0xEF],
                0,
                b"\x00\x00\x00\x00",
                b"\xDE\xAD\xBE\xEF",
            ),
            ([0, 0, 0, 0], 0, b"FooBar", b"FooBar"),
            (
                [0xFF, 0xFF, 0xFF, 0xFF],
                0,
                b"FooBar",
                b"\xB9\x90\x90\xBD\x9E\x8D",
            ),
        ];
        for (key, offset, input, expected) in cases {
            let mut data = input.to_vec();
            mask_payload(&MaskingKey::new(*key), *offset, &mut data);
            assert_eq!(data.as_slice(), *expected);
        }
    }

    // Checks that every combination of frame offset, buffer alignment and
    // chunk size gives the same result as one pass over the whole payload.
    #[test]
    fn mask_payload_alignment() {
        const MAX_VECTOR_SIZE: usize = 256 / 8;
        const MAX_VECTOR_ALIGNMENT: usize = MAX_VECTOR_SIZE;
        const SCRATCH_BUFFER_SIZE: usize = MAX_VECTOR_ALIGNMENT + MAX_VECTOR_SIZE * 2;
        const TEST_MASK: [u8; MASKING_KEY_LENGTH] = [0xd2, 0xba, 0x5a, 0xbe];
        const TEST_INPUT: [u8; 96] = [
            0x3d, 0x77, 0x1d, 0x1b, 0x19, 0x8c, 0x48, 0xa3, 0x19, 0x6d, 0xf7, 0xcc, 0x39, 0xe7,
            0x57, 0x0b, 0x69, 0x8c, 0xda, 0x4b, 0xfc, 0xac, 0x2c, 0xd3, 0x49, 0x96, 0x6e, 0x8a,
            0x7b, 0x5a, 0x32, 0x76, 0xd0, 0x11, 0x43, 0xa0, 0x89, 0xfc, 0x76, 0x2b, 0x10, 0x2f,
            0x4c, 0x7b, 0x4f, 0xa6, 0xdd, 0xe4, 0xfc, 0x8e, 0xd8, 0x72, 0xcf, 0x7e, 0x37, 0xcd,
            0x31, 0xcd, 0xc1, 0xc0, 0x89, 0x0c, 0xa7, 0x4c, 0xda, 0xa8, 0x4b, 0x75, 0xa1, 0xcb,
            0xa9, 0x77, 0x19, 0x4d, 0x6e, 0xdf, 0xc8, 0x08, 0x1c, 0xb6, 0x6d, 0xfb, 0x38, 0x04,
            0x44, 0xd5, 0xba, 0x57, 0x9f, 0x76, 0xb0, 0x2e, 0x07, 0x91, 0xe6, 0xa8,
        ];
        const TEST_OUTPUT: [u8; 96] = [
            0xef, 0xcd, 0x47, 0xa5, 0xcb, 0x36, 0x12, 0x1d, 0xcb, 0xd7, 0xad, 0x72, 0xeb, 0x5d,
            0x0d, 0xb5, 0xbb, 0x36, 0x80, 0xf5, 0x2e, 0x16, 0x76, 0x6d, 0x9b, 0x2c, 0x34, 0x34,
            0xa9, 0xe0, 0x68, 0xc8, 0x02, 0xab, 0x19, 0x1e, 0x5b, 0x46, 0x2c, 0x95, 0xc2, 0x95,
            0x16, 0xc5, 0x9d, 0x1c, 0x87, 0x5a, 0x2e, 0x34, 0x82, 0xcc, 0x1d, 0xc4, 0x6d, 0x73,
            0xe3, 0x77, 0x9b, 0x7e, 0x5b, 0xb6, 0xfd, 0xf2, 0x08, 0x12, 0x11, 0xcb, 0x73, 0x71,
            0xf3, 0xc9, 0xcb, 0xf7, 0x34, 0x61, 0x1a, 0xb2, 0x46, 0x08, 0xbf, 0x41, 0x62, 0xba,
            0x96, 0x6f, 0xe0, 0xe9, 0x4d, 0xcc, 0xea, 0x90, 0xd5, 0x2b, 0xbc, 0x16,
        ];

        let key = MaskingKey::new(TEST_MASK);
        let mut scratch = [0u8; SCRATCH_BUFFER_SIZE];
        for frame_offset in 0..MASKING_KEY_LENGTH {
            for alignment in 0..MAX_VECTOR_ALIGNMENT {
                let length = (SCRATCH_BUFFER_SIZE - alignment).min(TEST_INPUT.len() - frame_offset);
                for chunk_size in 1..MAX_VECTOR_SIZE {
                    let region = &mut scratch[alignment..alignment + length];
                    region.copy_from_slice(&TEST_INPUT[frame_offset..frame_offset + length]);
                    let mut chunk_start = 0;
                    while chunk_start < length {
                        let this_chunk = chunk_size.min(length - chunk_start);
                        mask_payload(
                            &key,
                            (frame_offset + chunk_start) as u64,
                            &mut region[chunk_start..chunk_start + this_chunk],
                        );
                        chunk_start += chunk_size;
                    }
                    assert_eq!(
                        region,
                        &TEST_OUTPUT[frame_offset..frame_offset + length],
                        "frame_offset={frame_offset} alignment={alignment} chunk_size={chunk_size}"
                    );
                }
            }
        }
    }

    #[test]
    fn known_data_opcodes() {
        assert!(opcode::is_known_data(opcode::CONTINUATION));
        assert!(opcode::is_known_data(opcode::TEXT));
        assert!(opcode::is_known_data(opcode::BINARY));

        assert!(!opcode::is_known_data(opcode::CLOSE));
        assert!(!opcode::is_known_data(opcode::PING));
        assert!(!opcode::is_known_data(opcode::PONG));

        for op in [
            opcode::DATA_UNUSED3,
            opcode::DATA_UNUSED4,
            opcode::DATA_UNUSED5,
            opcode::DATA_UNUSED6,
            opcode::DATA_UNUSED7,
            opcode::CONTROL_UNUSED_B,
            opcode::CONTROL_UNUSED_C,
            opcode::CONTROL_UNUSED_D,
            opcode::CONTROL_UNUSED_E,
            opcode::CONTROL_UNUSED_F,
            0xFF,
        ] {
            assert!(!opcode::is_known_data(op));
        }
    }

    #[test]
    fn known_control_opcodes() {
        assert!(!opcode::is_known_control(opcode::CONTINUATION));
        assert!(!opcode::is_known_control(opcode::TEXT));
        assert!(!opcode::is_known_control(opcode::BINARY));

        assert!(opcode::is_known_control(opcode::CLOSE));
        assert!(opcode::is_known_control(opcode::PING));
        assert!(opcode::is_known_control(opcode::PONG));

        for op in [
            opcode::DATA_UNUSED3,
            opcode::DATA_UNUSED4,
            opcode::DATA_UNUSED5,
            opcode::DATA_UNUSED6,
            opcode::DATA_UNUSED7,
            opcode::CONTROL_UNUSED_B,
            opcode::CONTROL_UNUSED_C,
            opcode::CONTROL_UNUSED_D,
            opcode::CONTROL_UNUSED_E,
            opcode::CONTROL_UNUSED_F,
            0xFF,
        ] {
            assert!(!opcode::is_known_control(op));
        }
    }

    #[test]
    fn reserved_data_opcodes() {
        assert!(!opcode::is_reserved_data(opcode::CONTINUATION));
        assert!(!opcode::is_reserved_data(opcode::TEXT));
        assert!(!opcode::is_reserved_data(opcode::BINARY));

        assert!(opcode::is_reserved_data(opcode::DATA_UNUSED3));
        assert!(opcode::is_reserved_data(opcode::DATA_UNUSED4));
        assert!(opcode::is_reserved_data(opcode::DATA_UNUSED5));
        assert!(opcode::is_reserved_data(opcode::DATA_UNUSED6));
        assert!(opcode::is_reserved_data(opcode::DATA_UNUSED7));

        assert!(!opcode::is_reserved_data(opcode::CLOSE));
        assert!(!opcode::is_reserved_data(opcode::PING));
        assert!(!opcode::is_reserved_data(opcode::PONG));
        assert!(!opcode::is_reserved_data(0xFF));
    }

    #[test]
    fn reserved_control_opcodes() {
        assert!(!opcode::is_reserved_control(opcode::CONTINUATION));
        assert!(!opcode::is_reserved_control(opcode::TEXT));
        assert!(!opcode::is_reserved_control(opcode::BINARY));

        assert!(!opcode::is_reserved_control(opcode::CLOSE));
        assert!(!opcode::is_reserved_control(opcode::PING));
        assert!(!opcode::is_reserved_control(opcode::PONG));

        assert!(opcode::is_reserved_control(opcode::CONTROL_UNUSED_B));
        assert!(opcode::is_reserved_control(opcode::CONTROL_UNUSED_C));
        assert!(opcode::is_reserved_control(opcode::CONTROL_UNUSED_D));
        assert!(opcode::is_reserved_control(opcode::CONTROL_UNUSED_E));
        assert!(opcode::is_reserved_control(opcode::CONTROL_UNUSED_F));

        assert!(!opcode::is_reserved_control(0xFF));
    }

    #[test]
    fn parse_close_frame_cases() {
        let empty = parse_close_frame(b"");
        assert_eq!(empty.code, close_code::NO_STATUS_RECEIVED);
        assert_eq!(empty.reason, "");
        assert_eq!(empty.error, None);

        let one = parse_close_frame(b"\x03");
        assert_eq!(one.code, close_code::PROTOCOL_ERROR);
        assert_eq!(
            one.error,
            Some("Received a broken close frame with an invalid size of 1 byte.")
        );

        let unreserved = parse_close_frame(b"\x03\xE9");
        assert_eq!(unreserved.code, 1001);
        assert_eq!(unreserved.error, None);
        for code in [1005u16, 1006, 1015] {
            let bytes = code.to_be_bytes();
            let result = parse_close_frame(&bytes);
            assert_eq!(result.code, close_code::PROTOCOL_ERROR);
            assert_eq!(
                result.error,
                Some("Received a broken close frame containing a reserved status code.")
            );
        }

        let code_only = parse_close_frame(b"\x03\xE8");
        assert_eq!(code_only.code, close_code::NORMAL_CLOSURE);
        assert_eq!(code_only.reason, "");
        assert_eq!(code_only.error, None);

        let with_reason = parse_close_frame(b"\x03\xE8bye");
        assert_eq!(with_reason.code, close_code::NORMAL_CLOSURE);
        assert_eq!(with_reason.reason, "bye");
        assert_eq!(with_reason.error, None);

        // Noncharacters are valid UTF-8 for this check.
        let noncharacter = parse_close_frame(b"\x03\xE8\xEF\xBF\xBF");
        assert_eq!(noncharacter.code, close_code::NORMAL_CLOSURE);
        assert_eq!(noncharacter.error, None);

        let bad_utf8 = parse_close_frame(b"\x03\xE8\xFF");
        assert_eq!(bad_utf8.code, close_code::PROTOCOL_ERROR);
        assert_eq!(bad_utf8.reason, "Invalid UTF-8 in Close frame");
        assert_eq!(
            bad_utf8.error,
            Some("Received a broken close frame containing invalid UTF-8.")
        );
    }
}
