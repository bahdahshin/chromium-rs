// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness checks on attacker-controlled input.
//!
//! These use a fixed xorshift generator so every run sees the same inputs.
//! They check that nothing panics and that the basic invariants hold for
//! random, truncated and round-tripped data.

use websocket_frames::deflate_parameters::WebSocketDeflateParameters;
use websocket_frames::extension::WebSocketExtension;
use websocket_frames::extension_parser::parse_websocket_extensions;
use websocket_frames::frame::{
    frame_header_size, mask_payload, parse_close_frame, write_frame_header, MaskingKey,
    WebSocketFrameHeader, MAXIMUM_FRAME_HEADER_SIZE,
};
use websocket_frames::frame_parser::{FrameParseError, WebSocketFrameParser};

struct XorShift(u64);

impl XorShift {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform-ish value in `0..bound`. `bound` must be non-zero.
    fn below(&mut self, bound: usize) -> usize {
        (self.next_u64() % bound as u64) as usize
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_u64() as u8).collect()
    }
}

/// Bytes that are interesting to the extension grammar.
const EXTENSION_ALPHABET: &[u8] =
    b"abcXYZ019-_.!#$%&'*+^`|~ \t;,=\"\\()<>@[]?{}/:\x00\x07\x7F\x80\xFF\r\n";

#[test]
fn random_frame_streams_do_not_panic() {
    let mut rng = XorShift::new(0x9E37_79B9_7F4A_7C15);
    for _ in 0..20_000 {
        let len = if rng.below(10) == 0 {
            rng.below(400)
        } else {
            rng.below(40)
        };
        let mut data = rng.bytes(len);
        // Bias the length field towards the extended forms.
        if data.len() >= 2 && rng.below(2) == 0 {
            let forms = [126u8, 127u8];
            // Keep the MASK bit from the random byte, replace the length field.
            data[1] = forms[rng.below(forms.len())] | (data[1] & 0x80);
        }

        // Decode the same bytes in random pieces.
        let mut parser = WebSocketFrameParser::new();
        let mut remaining: &mut [u8] = &mut data[..];
        while !remaining.is_empty() {
            let piece = 1 + rng.below(remaining.len());
            let (head, tail) = remaining.split_at_mut(piece);
            let mut chunks = Vec::new();
            let result = parser.decode(head, &mut chunks);
            let total: usize = chunks.iter().map(|c| c.payload.len()).sum();
            assert!(total <= piece);
            match result {
                Ok(()) => {}
                Err(error) => {
                    assert_eq!(parser.error(), Some(error));
                    // Once failed, the parser must keep failing.
                    let mut more = [0u8; 4];
                    assert_eq!(parser.decode(&mut more, &mut Vec::new()), Err(error));
                    break;
                }
            }
            remaining = tail;
        }
    }
}

#[test]
fn written_headers_round_trip_through_the_parser() {
    let mut rng = XorShift::new(0x2545_F491_4F6C_DD1D);
    let lengths = [
        0u64,
        1,
        125,
        126,
        127,
        0xFFFF,
        0x1_0000,
        i32::MAX as u64,
        i32::MAX as u64 + 1,
        i64::MAX as u64,
    ];
    for _ in 0..5_000 {
        let mut header = WebSocketFrameHeader::new(rng.below(16) as u8);
        header.fin = rng.below(2) == 0;
        header.reserved1 = rng.below(2) == 0;
        header.reserved2 = rng.below(2) == 0;
        header.reserved3 = rng.below(2) == 0;
        header.masked = rng.below(2) == 0;
        header.payload_length = lengths[rng.below(lengths.len())];
        let key_bytes = rng.bytes(4);
        let key = MaskingKey::new([key_bytes[0], key_bytes[1], key_bytes[2], key_bytes[3]]);
        let key_arg = header.masked.then_some(&key);
        if header.masked {
            // The writer takes the key separately, and the parser fills it in.
            header.masking_key = key;
        }

        let mut buffer = [0u8; MAXIMUM_FRAME_HEADER_SIZE];
        let written = write_frame_header(&header, key_arg, &mut buffer).unwrap();
        assert_eq!(written, frame_header_size(&header));

        let mut wire = buffer[..written].to_vec();
        let mut parser = WebSocketFrameParser::new();
        let mut chunks = Vec::new();
        let result = parser.decode(&mut wire, &mut chunks);
        if header.payload_length > i32::MAX as u64 {
            assert_eq!(result, Err(FrameParseError::MessageTooBig));
            continue;
        }
        assert_eq!(result, Ok(()));
        assert_eq!(chunks.len(), 1);
        let parsed = chunks[0].header.as_ref().unwrap();
        assert_eq!(parsed, &header);
    }
}

#[test]
fn truncated_frames_decode_in_any_split() {
    let mut rng = XorShift::new(0xDEAD_BEEF_CAFE_F00D);
    for payload_len in [0usize, 1, 125, 126, 300] {
        let mut frame = vec![0x81];
        if payload_len <= 125 {
            frame.push(payload_len as u8);
        } else {
            frame.push(126);
            frame.extend_from_slice(&(payload_len as u16).to_be_bytes());
        }
        frame.extend(rng.bytes(payload_len));
        for cut in 0..=frame.len() {
            let mut data = frame[..cut].to_vec();
            let mut parser = WebSocketFrameParser::new();
            let mut chunks = Vec::new();
            assert_eq!(parser.decode(&mut data, &mut chunks), Ok(()));
            let delivered: usize = chunks.iter().map(|c| c.payload.len()).sum();
            assert!(delivered <= payload_len);
        }
    }
}

#[test]
fn mask_payload_is_an_involution_and_splits_cleanly() {
    let mut rng = XorShift::new(0x1234_5678_9ABC_DEF1);
    for _ in 0..5_000 {
        let key_bytes = rng.bytes(4);
        let key = MaskingKey::new([key_bytes[0], key_bytes[1], key_bytes[2], key_bytes[3]]);
        let offset = rng.next_u64();
        let len = rng.below(200);
        let original = rng.bytes(len);

        let mut whole = original.clone();
        mask_payload(&key, offset, &mut whole);
        let mut twice = whole.clone();
        mask_payload(&key, offset, &mut twice);
        assert_eq!(twice, original);

        let split = rng.below(len + 1);
        let mut pieces = original.clone();
        let (head, tail) = pieces.split_at_mut(split);
        mask_payload(&key, offset, head);
        mask_payload(&key, offset.wrapping_add(split as u64), tail);
        assert_eq!(pieces, whole);
    }
}

#[test]
fn random_extension_headers_do_not_panic() {
    let mut rng = XorShift::new(0x0BAD_F00D_1357_9BDF);
    for _ in 0..20_000 {
        let len = rng.below(48);
        let data: Vec<u8> = (0..len)
            .map(|_| EXTENSION_ALPHABET[rng.below(EXTENSION_ALPHABET.len())])
            .collect();
        let extensions = parse_websocket_extensions(&data);
        // Anything accepted must print and parse back to the same extensions.
        if !extensions.is_empty() {
            let printed: Vec<String> = extensions.iter().map(ToString::to_string).collect();
            let reparsed = parse_websocket_extensions(printed.join(", ").as_bytes());
            assert_eq!(reparsed.len(), extensions.len(), "{printed:?}");
            for (a, b) in extensions.iter().zip(&reparsed) {
                assert!(a.equivalent(b), "{printed:?}");
            }
        }
        for extension in &extensions {
            if extension.name() == "permessage-deflate" {
                let _ = WebSocketDeflateParameters::from_extension(extension);
            }
        }
    }
}

#[test]
fn deflate_parameters_from_random_extensions_are_consistent() {
    let mut rng = XorShift::new(0x7777_1111_2222_3333);
    let fragments = [
        "permessage-deflate",
        "; server_no_context_takeover",
        "; client_no_context_takeover",
        "; server_max_window_bits=",
        "; client_max_window_bits",
        "; client_max_window_bits=",
        "8",
        "09",
        "12",
        "15",
        "16",
        "0",
        "x",
    ];
    for _ in 0..20_000 {
        let mut input = String::new();
        for _ in 0..(1 + rng.below(6)) {
            input.push_str(fragments[rng.below(fragments.len())]);
        }
        let extensions: Vec<WebSocketExtension> = parse_websocket_extensions(input.as_bytes());
        for extension in &extensions {
            if let Ok(parameters) = WebSocketDeflateParameters::from_extension(extension) {
                assert!(parameters.is_valid_as_request());
                assert!(
                    extension.equivalent(&parameters.as_extension()),
                    "{input:?}"
                );
                let _ = parameters.is_valid_as_response();
            }
        }
    }
}

#[test]
fn close_frame_parsing_is_total() {
    let mut rng = XorShift::new(0x0F0F_0F0F_F0F0_F0F0);
    for _ in 0..20_000 {
        let len = rng.below(12);
        let payload = rng.bytes(len);
        let result = parse_close_frame(&payload);
        match payload.as_slice() {
            [] => {
                assert_eq!(result.code, 1005);
                assert_eq!(result.reason, "");
                assert_eq!(result.error, None);
            }
            [_] => {
                assert_eq!(result.code, 1002);
                assert!(result.error.is_some());
            }
            [high, low, reason @ ..] => {
                if result.error.is_some() {
                    assert_eq!(result.code, 1002);
                } else {
                    assert_eq!(result.code, u16::from_be_bytes([*high, *low]));
                    assert_eq!(result.reason.as_bytes(), reason);
                }
            }
        }
    }
}
