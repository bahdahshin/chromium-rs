// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `IvfParserTest.StreamFileParsing` and
//! `VP8ParserTest.StreamFileParsing`.

use vp8_parser::{IvfParser, Vp8Parser};

const STREAM: &[u8] = include_bytes!("data/test-25fps.vp8");
const VP80: u32 = 0x3038_5056;

#[test]
fn ivf_stream_file_parsing() {
    let mut parser = IvfParser::new(STREAM).unwrap();
    let header = *parser.file_header();
    assert_eq!(header.version, 0);
    assert_eq!(header.header_size, 32);
    assert_eq!(header.fourcc, VP80);
    assert_eq!((header.width, header.height), (320, 240));
    assert_eq!((header.timebase_denum, header.timebase_num), (50, 2));
    assert_eq!(header.num_frames, 250);

    let first = parser.next_frame().unwrap();
    assert_eq!(first.data.len(), 14788);
    assert_eq!(first.header.timestamp, 0);
    assert_eq!(first.data, &STREAM[32 + 12..][..14788]);

    let mut frames = 1;
    while parser.next_frame().is_some() {
        frames += 1;
    }
    assert_eq!(frames, header.num_frames);
}

#[test]
fn vp8_stream_file_parsing() {
    let mut ivf = IvfParser::new(STREAM).unwrap();
    let mut parser = Vp8Parser::new();
    let mut frames = 0;
    while let Some(frame) = ivf.next_frame() {
        parser.parse_frame(frame.data).unwrap();
        frames += 1;
    }
    assert_eq!(frames, ivf.file_header().num_frames);
}
