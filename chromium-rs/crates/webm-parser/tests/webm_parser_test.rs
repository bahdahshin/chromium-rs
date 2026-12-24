// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of media/formats/webm/webm_parser_unittest.cc.
//!
//! gmock expectations with InSequence are replaced by an ordered log of the
//! calls each client receives, which is compared for exact equality.

use std::cell::RefCell;
use std::rc::Rc;

use webm_parser::constants::{
    ID_CLUSTER, ID_CUES, ID_DOC_TYPE, ID_EBML_HEADER, ID_SEGMENT, ID_SIMPLE_BLOCK, ID_TIMECODE,
    ID_TRACKS, ID_TRACK_ENTRY, ID_TRACK_NUMBER, RESERVED_ID,
};
use webm_parser::{parse_element_header, WebMListParser, WebMParserClient};

#[derive(Debug, Clone, PartialEq)]
enum Call {
    ListStart(u32),
    ListEnd(u32),
    UInt(u32, i64),
    Binary(u32),
    String(u32, Vec<u8>),
}

type Log = Rc<RefCell<Vec<(&'static str, Call)>>>;

/// A client that records every call in a shared log. Its children are
/// returned by `list_client`, which lets one test check per-list routing.
struct Node {
    who: &'static str,
    log: Log,
    children: Vec<(u32, Node)>,
    reject_list_start: bool,
}

impl Node {
    fn new(who: &'static str, log: &Log) -> Self {
        Self {
            who,
            log: Rc::clone(log),
            children: Vec::new(),
            reject_list_start: false,
        }
    }

    fn record(&self, call: Call) {
        self.log.borrow_mut().push((self.who, call));
    }
}

impl WebMParserClient for Node {
    fn on_list_start(&mut self, id: u32) -> bool {
        self.record(Call::ListStart(id));
        !self.reject_list_start
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        self.record(Call::ListEnd(id));
        true
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        self.record(Call::UInt(id, value));
        true
    }

    fn on_binary(&mut self, id: u32, _data: &[u8]) -> bool {
        self.record(Call::Binary(id));
        true
    }

    fn on_string(&mut self, id: u32, value: &[u8]) -> bool {
        self.record(Call::String(id, value.to_vec()));
        true
    }

    fn list_client(&mut self, id: u32) -> Option<&mut dyn WebMParserClient> {
        self.children
            .iter_mut()
            .find(|(child_id, _)| *child_id == id)
            .map(|(_, node)| node as &mut dyn WebMParserClient)
    }
}

const BLOCK_COUNT: usize = 5;

/// Writes `value` as an 8-byte EBML size field, as ClusterBuilder does.
fn size8(value: u64) -> [u8; 8] {
    let mut out = value.to_be_bytes();
    assert!(value < 1 << 56, "size does not fit in 56 bits");
    out[0] = 0x01;
    out
}

/// Builds a Cluster with a zero Timecode and `block_count` SimpleBlocks, with
/// the same bytes as media/formats/webm/cluster_builder.cc. The Cluster and
/// SimpleBlock sizes are 8-byte fields, and the Timecode is an 8-byte value.
/// Each block is on track 0, has relative timecode `i`, flags 0 and one zero
/// data byte.
fn build_cluster(block_count: usize) -> Vec<u8> {
    let mut body = vec![0xE7, 0x88];
    body.extend_from_slice(&0u64.to_be_bytes());
    for i in 0..block_count {
        let timecode = i16::try_from(i).expect("block count fits in i16");
        let mut block = vec![0x80];
        block.extend_from_slice(&timecode.to_be_bytes());
        block.extend_from_slice(&[0x00, 0x00]); // Flags, then one data byte.
        body.push(0xA3);
        body.extend_from_slice(&size8(block.len() as u64));
        body.extend_from_slice(&block);
    }
    let mut out = vec![0x1F, 0x43, 0xB6, 0x75];
    out.extend_from_slice(&size8(body.len() as u64));
    out.extend_from_slice(&body);
    out
}

#[test]
fn cluster_layout_matches_cluster_builder() {
    // ClusterBuilder output for one block at timecode 0 on track 0 with one
    // data byte. The cluster size is 24, which is the length of everything
    // after the 12-byte cluster header.
    let expected: [u8; 36] = [
        0x1F, 0x43, 0xB6, 0x75, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, // CLUSTER
        0xE7, 0x88, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // Timecode = 0
        0xA3, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, // SIMPLEBLOCK (size = 5)
        0x80, 0x00, 0x00, 0x00, 0x00, // track, timecode delta, flags, data
    ];
    assert_eq!(build_cluster(1), expected.to_vec());
}

#[test]
fn webvtt_codec_ids_match_cpp() {
    use webm_parser::constants::{
        CODEC_CAPTIONS, CODEC_DESCRIPTIONS, CODEC_METADATA, CODEC_SUBTITLES,
    };
    assert_eq!(CODEC_SUBTITLES, "D_WEBVTT/SUBTITLES");
    assert_eq!(CODEC_CAPTIONS, "D_WEBVTT/CAPTIONS");
    assert_eq!(CODEC_DESCRIPTIONS, "D_WEBVTT/DESCRIPTIONS");
    assert_eq!(CODEC_METADATA, "D_WEBVTT/METADATA");
}

/// Segment and Cluster of unknown size, then a Cues element of known size.
/// The Cues ID closes the Cluster. As in the C++ code, the element type is
/// not looked up again in the Segment table, so a complete Cues element in
/// the same call is rejected. When the Cues body is missing, the call stops
/// before the Cues element, and the next call parses it.
#[test]
fn known_size_element_after_unknown_size_cluster_keeps_cpp_order() {
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0xFF, // SEGMENT (size = unknown)
        0x1F, 0x43, 0xB6, 0x75, 0xFF, // CLUSTER (size = unknown)
        0xE7, 0x81, 0x00, // Timecode (size = 1, value = 0)
        0x1C, 0x53, 0xBB, 0x6B, 0x82, // Cues (size = 2)
        0xEC, 0x80, // Void (size = 0)
    ];
    let cues_offset = 13;

    let log = new_log();
    let mut client = Node::new("client", &log);
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");
    assert!(parser.parse(&buf).is_err());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_SEGMENT)),
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::UInt(ID_TIMECODE, 0)),
            ("client", Call::ListEnd(ID_CLUSTER)),
        ]
    );

    let log = new_log();
    let mut client = Node::new("client", &log);
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");
    assert_eq!(parser.parse(&buf[..cues_offset + 5]), Ok(cues_offset));
    assert_eq!(
        parser.parse(&buf[cues_offset..]),
        Ok(buf.len() - cues_offset)
    );
    assert!(!parser.is_parsing_complete());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_SEGMENT)),
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::UInt(ID_TIMECODE, 0)),
            ("client", Call::ListEnd(ID_CLUSTER)),
            ("client", Call::ListStart(ID_CUES)),
            ("client", Call::ListEnd(ID_CUES)),
        ]
    );
}

/// Expected calls for a parsed cluster. `complete` adds the ListEnd.
fn cluster_calls(
    block_count: usize,
    complete: bool,
    who: &'static str,
) -> Vec<(&'static str, Call)> {
    let mut calls = vec![
        (who, Call::ListStart(ID_CLUSTER)),
        (who, Call::UInt(ID_TIMECODE, 0)),
    ];
    for _ in 0..block_count {
        calls.push((who, Call::Binary(ID_SIMPLE_BLOCK)));
    }
    if complete {
        calls.push((who, Call::ListEnd(ID_CLUSTER)));
    }
    calls
}

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

#[test]
fn empty_cluster() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [0x1F, 0x43, 0xB6, 0x75, 0x80]; // CLUSTER (size = 0)
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    assert_eq!(parser.parse(&buf), Ok(buf.len()));
    assert!(parser.is_parsing_complete());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_CLUSTER)),
        ]
    );
}

#[test]
fn empty_cluster_in_segment() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x85, // SEGMENT (size = 5)
        0x1F, 0x43, 0xB6, 0x75, 0x80, // CLUSTER (size = 0)
    ];
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");

    assert_eq!(parser.parse(&buf), Ok(buf.len()));
    assert!(parser.is_parsing_complete());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_SEGMENT)),
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_SEGMENT)),
        ]
    );
}

#[test]
fn child_non_list_larger_than_parent() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x1F, 0x43, 0xB6, 0x75, 0x81, // CLUSTER (size = 1)
        0xE7, 0x81, 0x01, // Timecode (size=1, value=1)
    ];
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert_eq!(*log.borrow(), vec![("client", Call::ListStart(ID_CLUSTER))]);
}

#[test]
fn child_list_larger_than_parent() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x85, // SEGMENT (size = 5)
        0x1F, 0x43, 0xB6, 0x75, 0x81, 0x11, // CLUSTER (size = 1)
    ];
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert_eq!(*log.borrow(), vec![("client", Call::ListStart(ID_SEGMENT))]);
}

#[test]
fn list_id_does_not_match() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [0x18, 0x53, 0x80, 0x67, 0x80]; // SEGMENT (size = 0)
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert!(log.borrow().is_empty());
}

#[test]
fn invalid_element_in_list() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x82, // SEGMENT (size = 2)
        0xAE, 0x80, // TrackEntry (size = 0)
    ];
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert_eq!(*log.borrow(), vec![("client", Call::ListStart(ID_SEGMENT))]);
}

#[test]
fn invalid_ebml_header_in_cluster() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x1F, 0x43, 0xB6, 0x75, 0x85, // CLUSTER (size = 5)
        0x1A, 0x45, 0xDF, 0xA3, 0x80, // EBMLHEADER (size = 0)
    ];
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert_eq!(*log.borrow(), vec![("client", Call::ListStart(ID_CLUSTER))]);
}

#[test]
fn unknown_size_cluster_followed_by_ebml_header() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x1F, 0x43, 0xB6, 0x75, 0xFF, // CLUSTER (size = unknown; really 0 due to:)
        0x1A, 0x45, 0xDF, 0xA3, 0x80, // EBMLHEADER (size = 0)
    ];
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    // The list parse consumes the CLUSTER header but not the EBMLHEADER.
    assert_eq!(parser.parse(&buf), Ok(5));
    assert!(parser.is_parsing_complete());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_CLUSTER)),
        ]
    );
}

#[test]
fn void_and_crc32_in_list() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x99, // SEGMENT (size = 25)
        0xEC, 0x83, 0x00, 0x00, 0x00, // Void (size = 3)
        0xBF, 0x83, 0x00, 0x00, 0x00, // CRC32 (size = 3)
        0x1F, 0x43, 0xB6, 0x75, 0x8A, // CLUSTER (size = 10)
        0xEC, 0x83, 0x00, 0x00, 0x00, // Void (size = 3)
        0xBF, 0x83, 0x00, 0x00, 0x00, // CRC32 (size = 3)
    ];
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");

    assert_eq!(parser.parse(&buf), Ok(buf.len()));
    assert!(parser.is_parsing_complete());
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_SEGMENT)),
            ("client", Call::ListStart(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_CLUSTER)),
            ("client", Call::ListEnd(ID_SEGMENT)),
        ]
    );
}

#[test]
fn parse_list_element_with_single_call() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let cluster = build_cluster(BLOCK_COUNT);
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    assert_eq!(parser.parse(&cluster), Ok(cluster.len()));
    assert!(parser.is_parsing_complete());
    assert_eq!(*log.borrow(), cluster_calls(BLOCK_COUNT, true, "client"));
}

#[test]
fn parse_list_element_with_multiple_calls() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let cluster = build_cluster(BLOCK_COUNT);
    let mut data: &[u8] = &cluster;
    let default_parse_size = 3;
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    let mut parse_size = default_parse_size;
    while !data.is_empty() {
        let chunk = parse_size.min(data.len());
        let result = parser.parse(&data[..chunk]).expect("valid cluster");
        assert!(result <= chunk);
        if result == 0 {
            // The parser needs more data, so the chunk size grows a little.
            assert!(!parser.is_parsing_complete());
            parse_size += default_parse_size;
            continue;
        }
        parse_size = default_parse_size;
        data = &data[result..];
        assert_eq!(data.is_empty(), parser.is_parsing_complete());
    }
    assert!(parser.is_parsing_complete());
    assert_eq!(*log.borrow(), cluster_calls(BLOCK_COUNT, true, "client"));
}

#[test]
fn reset() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let cluster = build_cluster(BLOCK_COUNT);
    let mut parser = WebMListParser::new(ID_CLUSTER, &mut client).expect("known list");

    // Send slightly less than the whole cluster, so all but the last block is parsed.
    let result = parser
        .parse(&cluster[..cluster.len() - 1])
        .expect("valid prefix");
    assert!(result > 0);
    assert!(result < cluster.len());
    assert!(!parser.is_parsing_complete());

    parser.reset();

    // Parsing a whole cluster after reset must produce all the blocks again.
    assert_eq!(parser.parse(&cluster), Ok(cluster.len()));
    assert!(parser.is_parsing_complete());

    let mut expected = cluster_calls(BLOCK_COUNT - 1, false, "client");
    expected.extend(cluster_calls(BLOCK_COUNT, true, "client"));
    assert_eq!(*log.borrow(), expected);
}

#[test]
fn multiple_clients() {
    let log = new_log();
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x94, // SEGMENT (size = 20)
        0x16, 0x54, 0xAE, 0x6B, 0x85, // TRACKS (size = 5)
        0xAE, 0x83, // TRACKENTRY (size = 3)
        0xD7, 0x81, 0x01, // TRACKNUMBER (size = 1)
        0x1F, 0x43, 0xB6, 0x75, 0x85, // CLUSTER (size = 5)
        0xEC, 0x83, 0x00, 0x00, 0x00, // Void (size = 3)
    ];

    // The root client hands Segment to c1. c1 hands Tracks to c2 and c2 hands
    // TrackEntry to c3. The C++ test hands Cluster to the same c2 object. Here
    // Cluster gets a second node that also logs as "c2". The Cluster has no
    // children that reach it, so the log is the same.
    let c3 = Node::new("c3", &log);
    let mut c2 = Node::new("c2", &log);
    c2.children.push((ID_TRACK_ENTRY, c3));
    let mut c1 = Node::new("c1", &log);
    c1.children.push((ID_TRACKS, c2));
    let c2_for_cluster = Node::new("c2", &log);
    c1.children.push((ID_CLUSTER, c2_for_cluster));
    let mut client = Node::new("client", &log);
    client.children.push((ID_SEGMENT, c1));

    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");
    assert_eq!(parser.parse(&buf), Ok(buf.len()));
    assert!(parser.is_parsing_complete());

    let expected = vec![
        ("client", Call::ListStart(ID_SEGMENT)),
        ("c1", Call::ListStart(ID_TRACKS)),
        ("c2", Call::ListStart(ID_TRACK_ENTRY)),
        ("c3", Call::UInt(ID_TRACK_NUMBER, 1)),
        ("c2", Call::ListEnd(ID_TRACK_ENTRY)),
        ("c1", Call::ListEnd(ID_TRACKS)),
        ("c1", Call::ListStart(ID_CLUSTER)),
        ("c1", Call::ListEnd(ID_CLUSTER)),
        ("client", Call::ListEnd(ID_SEGMENT)),
    ];
    assert_eq!(*log.borrow(), expected);
}

#[test]
fn invalid_client() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    client.reject_list_start = true;
    let buf = [
        0x18, 0x53, 0x80, 0x67, 0x85, // SEGMENT (size = 20)
        0x16, 0x54, 0xAE, 0x6B, 0x80, // TRACKS (size = 5)
    ];
    let mut parser = WebMListParser::new(ID_SEGMENT, &mut client).expect("known list");

    assert!(parser.parse(&buf).is_err());
    assert!(!parser.is_parsing_complete());
    assert_eq!(*log.borrow(), vec![("client", Call::ListStart(ID_SEGMENT))]);
}

#[test]
fn reserved_ids() {
    let buffers: [&[u8]; 4] = [
        &[0xFF, 0x81],
        &[0x7F, 0xFF, 0x81],
        &[0x3F, 0xFF, 0xFF, 0x81],
        &[0x1F, 0xFF, 0xFF, 0xFF, 0x81],
    ];
    for (i, buffer) in buffers.iter().enumerate() {
        let buffer_size = 2 + i;
        let header = parse_element_header(&buffer[..buffer_size])
            .expect("valid header")
            .expect("complete header");
        assert_eq!(header.header_size, buffer_size);
        assert_eq!(header.id, RESERVED_ID);
        assert_eq!(header.size, Some(1));
    }
}

#[test]
fn reserved_sizes() {
    let buffers: [&[u8]; 8] = [
        &[0xA3, 0xFF],
        &[0xA3, 0x7F, 0xFF],
        &[0xA3, 0x3F, 0xFF, 0xFF],
        &[0xA3, 0x1F, 0xFF, 0xFF, 0xFF],
        &[0xA3, 0x0F, 0xFF, 0xFF, 0xFF, 0xFF],
        &[0xA3, 0x07, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        &[0xA3, 0x03, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        &[0xA3, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
    ];
    for (i, buffer) in buffers.iter().enumerate() {
        let buffer_size = 2 + i;
        let header = parse_element_header(&buffer[..buffer_size])
            .expect("valid header")
            .expect("complete header");
        assert_eq!(header.header_size, buffer_size);
        assert_eq!(header.id, 0xA3);
        // The C++ test compares against kWebMUnknownSize. Here it is `None`.
        assert_eq!(header.size, None);
    }
}

#[test]
fn zero_padded_strings() {
    let log = new_log();
    let mut client = Node::new("client", &log);
    let buf = [
        0x1A, 0x45, 0xDF, 0xA3, 0x91, // EBMLHEADER (size = 17)
        0x42, 0x82, 0x80, // DocType (size = 0)
        0x42, 0x82, 0x81, 0x00, // DocType (size = 1) ""
        0x42, 0x82, 0x81, b'a', // DocType (size = 1) "a"
        0x42, 0x82, 0x83, b'a', 0x00, 0x00, // DocType (size = 3) "a"
    ];
    let mut parser = WebMListParser::new(ID_EBML_HEADER, &mut client).expect("known list");

    assert_eq!(parser.parse(&buf), Ok(buf.len()));
    assert!(parser.is_parsing_complete());
    let doc_type = |value: &[u8]| ("client", Call::String(ID_DOC_TYPE, value.to_vec()));
    assert_eq!(
        *log.borrow(),
        vec![
            ("client", Call::ListStart(ID_EBML_HEADER)),
            doc_type(b""),
            doc_type(b""),
            doc_type(b"a"),
            doc_type(b"a"),
            ("client", Call::ListEnd(ID_EBML_HEADER)),
        ]
    );
}
