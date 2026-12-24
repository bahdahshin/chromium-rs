// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random and truncated inputs
//! to every parser entry point. The test checks only that nothing panics and
//! that consumed byte counts stay within the input.

use webm_parser::constants::*;
use webm_parser::{
    parse_element_header, WebMColourParser, WebMInfoParser, WebMListParser, WebMParserClient,
    WebMProjectionParser,
};

/// xorshift64. Deterministic and dependency free.
struct XorShift(u64);

impl XorShift {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            0
        } else {
            self.next_u64() % bound
        }
    }

    fn byte(&mut self) -> u8 {
        (self.next_u64() >> 24) as u8
    }
}

/// Accepts every element, so that parsing goes as deep as the input allows.
struct AcceptAll;

impl WebMParserClient for AcceptAll {
    fn on_list_start(&mut self, _id: u32) -> bool {
        true
    }
    fn on_list_end(&mut self, _id: u32) -> bool {
        true
    }
    fn on_uint(&mut self, _id: u32, _value: i64) -> bool {
        true
    }
    fn on_float(&mut self, _id: u32, _value: f64) -> bool {
        true
    }
    fn on_binary(&mut self, _id: u32, _data: &[u8]) -> bool {
        true
    }
    fn on_string(&mut self, _id: u32, _value: &[u8]) -> bool {
        true
    }
}

const LIST_IDS: [u32; 22] = [
    ID_SEGMENT,
    ID_CLUSTER,
    ID_INFO,
    ID_TRACKS,
    ID_TRACK_ENTRY,
    ID_VIDEO,
    ID_AUDIO,
    ID_COLOUR,
    ID_COLOR_VOLUME_METADATA,
    ID_PROJECTION,
    ID_CUES,
    ID_CUE_POINT,
    ID_CUE_TRACK_POSITIONS,
    ID_EBML_HEADER,
    ID_SEEK_HEAD,
    ID_SEEK,
    ID_BLOCK_GROUP,
    ID_CONTENT_ENCODINGS,
    ID_CONTENT_ENCODING,
    ID_TAGS,
    ID_TAG,
    ID_CHAPTERS,
];

const LEAF_IDS: [u32; 20] = [
    ID_TIMECODE,
    ID_SIMPLE_BLOCK,
    ID_BLOCK,
    ID_TIMECODE_SCALE,
    ID_DURATION,
    ID_DATE_UTC,
    ID_DOC_TYPE,
    ID_PROJECTION_TYPE,
    ID_PROJECTION_PRIVATE,
    ID_PROJECTION_POSE_YAW,
    ID_PROJECTION_POSE_ROLL,
    ID_TRACK_NUMBER,
    ID_TRACK_UID,
    ID_MATRIX_COEFFICIENTS,
    ID_PRIMARY_R_CHROMATICITY_X,
    ID_LUMINANCE_MAX,
    ID_MAX_CLL,
    ID_CODEC_ID,
    ID_VOID,
    ID_CRC32,
];

/// Appends an element ID. IDs already contain their length marker bits.
fn push_id(out: &mut Vec<u8>, id: u32) {
    let bytes = id.to_be_bytes();
    let first = bytes.iter().position(|&b| b != 0).unwrap_or(3);
    out.extend_from_slice(&bytes[first..]);
}

/// Appends a size field. `None` is the unknown-size encoding.
fn push_size(out: &mut Vec<u8>, rng: &mut XorShift, size: Option<u64>) {
    let len = [1usize, 2, 3, 8][rng.below(4) as usize];
    match size {
        None => {
            // Every value bit set. The length marker is the top bit of the first byte.
            out.push(0xFF >> (len - 1));
            out.extend(std::iter::repeat_n(0xFF, len - 1));
        }
        Some(value) => {
            let max_value = (1u64 << (7 * len)) - 2;
            let value = value.min(max_value);
            // The length marker is bit (8 - len) of the first byte.
            let marker = 1u64 << (8 - len);
            let first_value_bits = value >> (8 * (len - 1));
            out.push((marker | first_value_bits) as u8);
            for shift in (0..len - 1).rev() {
                out.push((value >> (8 * shift)) as u8);
            }
        }
    }
}

/// Appends a random element, with children if it is a list. Returns its ID.
fn gen_element(rng: &mut XorShift, depth: u32, out: &mut Vec<u8>) -> u32 {
    let is_list = depth < 4 && rng.below(2) == 0;
    let id = if is_list {
        LIST_IDS[rng.below(LIST_IDS.len() as u64) as usize]
    } else {
        LEAF_IDS[rng.below(LEAF_IDS.len() as u64) as usize]
    };
    let mut body = Vec::new();
    if is_list {
        let children = rng.below(4);
        for _ in 0..children {
            gen_element(rng, depth + 1, &mut body);
        }
    } else {
        let len = rng.below(12);
        for _ in 0..len {
            body.push(rng.byte());
        }
    }
    let size = if is_list && rng.below(8) == 0 {
        None
    } else {
        Some(body.len() as u64)
    };
    push_id(out, id);
    push_size(out, rng, size);
    out.extend_from_slice(&body);
    id
}

/// Checks the invariants that must hold for any result of `parse`.
fn check_consumed(result: Result<usize, webm_parser::ParseError>, input_len: usize) {
    if let Ok(consumed) = result {
        assert!(consumed <= input_len, "consumed {consumed} of {input_len}");
    }
}

/// Feeds `buf` to every parser, and to a few of its truncations. Returns the
/// number of list parses that consumed at least one byte, so that the callers
/// can check that the inputs reach the parsers' success paths.
fn exercise(rng: &mut XorShift, buf: &[u8], first_id: Option<u32>) -> usize {
    let mut cuts = vec![buf.len()];
    for _ in 0..4 {
        cuts.push(rng.below(buf.len() as u64 + 1) as usize);
    }

    let roots = [
        ID_SEGMENT,
        ID_CLUSTER,
        ID_TRACKS,
        ID_EBML_HEADER,
        ID_PROJECTION,
        ID_COLOUR,
    ];
    let mut consumed_lists = 0;
    for &cut in &cuts {
        let input = &buf[..cut];

        if let Ok(Some(header)) = parse_element_header(input) {
            assert!(header.header_size <= input.len());
        }

        // The whole input is parsed with the ID of its first element, so that
        // structured inputs can succeed. Truncations use a random list.
        let root = match first_id {
            Some(id) if cut == buf.len() => id,
            _ => roots[rng.below(roots.len() as u64) as usize],
        };
        let mut accept = AcceptAll;
        if let Some(mut list) = WebMListParser::new(root, &mut accept) {
            let result = list.parse(input);
            check_consumed(result, input.len());
            if matches!(result, Ok(consumed) if consumed > 0) {
                consumed_lists += 1;
            }
            // Feeding the same input again after the list has finished or failed
            // must not panic.
            let _ = list.parse(input);
        }

        let mut info = WebMInfoParser::default();
        check_consumed(info.parse(input), input.len());

        let mut projection = WebMProjectionParser::new();
        if let Some(mut list) = WebMListParser::new(ID_PROJECTION, &mut projection) {
            check_consumed(list.parse(input), input.len());
        }

        let mut colour = WebMColourParser::new();
        if let Some(mut list) = WebMListParser::new(ID_COLOUR, &mut colour) {
            check_consumed(list.parse(input), input.len());
        }
    }
    consumed_lists
}

#[test]
fn structured_random_inputs_do_not_panic() {
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    let mut consumed_lists = 0;
    for _ in 0..3000 {
        let mut buf = Vec::new();
        let first = gen_element(&mut rng, 0, &mut buf);
        for _ in 0..rng.below(3) {
            gen_element(&mut rng, 0, &mut buf);
        }
        consumed_lists += exercise(&mut rng, &buf, Some(first));
    }
    // The generated inputs are valid often enough to reach the success paths.
    assert!(
        consumed_lists > 300,
        "only {consumed_lists} successful parses"
    );
}

#[test]
fn raw_random_inputs_do_not_panic() {
    let mut rng = XorShift(0x2545_F491_4F6C_DD1D);
    for _ in 0..3000 {
        let len = rng.below(48) as usize;
        let buf: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        exercise(&mut rng, &buf, None);
    }
}

#[test]
fn info_parse_of_every_prefix_is_consistent() {
    // An Info element with a TimecodeScale of 1000000. Its body is 7 bytes.
    let buf = [
        0x15, 0x49, 0xA9, 0x66, 0x87, // INFO (size = 7)
        0x2A, 0xD7, 0xB1, 0x83, 0x0F, 0x42, 0x40, // TimecodeScale = 1000000
    ];
    for cut in 0..buf.len() {
        let mut info = WebMInfoParser::default();
        let result = info.parse(&buf[..cut]);
        check_consumed(result, cut);
        // The Info element is incomplete, so nothing is consumed and nothing is set.
        assert_eq!(result, Ok(0), "cut {cut}");
        assert_eq!(info.timecode_scale_ns(), None, "cut {cut}");
    }

    let mut info = WebMInfoParser::default();
    assert_eq!(info.parse(&buf), Ok(buf.len()));
    assert_eq!(info.timecode_scale_ns(), Some(1_000_000));
}
