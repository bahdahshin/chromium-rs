// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `H264ParserTest` cases that parse a whole stream file.

use h264_parser::types::nal_unit_type;
use h264_parser::{parse_nalus, H264Error, H264Parser};

const STREAM: &[u8] = include_bytes!("data/test-25fps.h264");
const NALU_COUNT: usize = 1009;

#[test]
fn stream_file_parsing() {
    let mut parser = H264Parser::new();
    parser.set_stream(STREAM);
    let mut parsed = 0;
    loop {
        let nalu = match parser.advance_to_next_nalu() {
            Ok(nalu) => nalu,
            Err(H264Error::EndOfStream) => break,
            Err(error) => panic!("NAL unit {parsed}: {error:?}"),
        };
        parsed += 1;
        match nalu.nal_unit_type {
            nal_unit_type::IDR_SLICE | nal_unit_type::NON_IDR_SLICE => {
                parser.parse_slice_header(&nalu).unwrap();
            }
            nal_unit_type::SPS => {
                parser.parse_sps().unwrap();
            }
            nal_unit_type::PPS => {
                parser.parse_pps().unwrap();
            }
            nal_unit_type::SEI_MESSAGE => {
                parser.parse_sei().unwrap();
            }
            _ => {}
        }
    }
    assert_eq!(parsed, NALU_COUNT);
}

#[test]
fn parse_nalus_from_stream_file() {
    assert_eq!(parse_nalus(STREAM).unwrap().len(), NALU_COUNT);
}
