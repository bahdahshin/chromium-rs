// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Integration tests for `Vp9Parser`. The first-frame checks port
//! `Vp9ParserTest.VerifyFirstFrame` from `vp9_parser_unittest.cc`. Its
//! streams are the first two frames of the test videos in Chromium's
//! `media/test/data`.

use vp9_parser::{
    extract_frames, ColorSpace, FrameHeader, FrameType, InterpolationFilter, ParseError,
    ParsedFrame, Vp9Parser, REF_FRAME_ALTREF, REF_FRAME_GOLDEN, REF_FRAME_LAST,
};

const PROFILE0_FILE: &[u8] = include_bytes!("data/test-25fps.vp9.first2.ivf");
const PROFILE2_FILE: &[u8] = include_bytes!("data/test-25fps.vp9_2.first2.ivf");

/// Returns the frame payloads of an IVF file. This is a small helper for the
/// tests, not a port of `IvfParser`.
fn ivf_frames(file: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut offset = 32usize;
    while let Some(header) = file.get(offset..offset + 12) {
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let start = offset + 12;
        let Some(payload) = file.get(start..start + size) else {
            break;
        };
        frames.push(payload);
        offset = start + size;
    }
    frames
}

/// Sets `frame` as the stream and returns the first frame parsed from it.
/// A superframe payload leaves its remaining frames in the parser.
fn parse_single<'a>(parser: &mut Vp9Parser<'a>, frame: &'a [u8]) -> ParsedFrame {
    parser.set_stream(frame);
    parser
        .parse_next_frame()
        .expect("frame should parse")
        .expect("frame should be present")
}

struct FirstFrameParams {
    file: &'static [u8],
    profile: u8,
    bit_depth: u8,
    width: u32,
    height: u32,
    frame_parallel_decoding_mode: bool,
    loop_filter_level: u8,
    quantization_base_index: u8,
    first_frame_header_size_bytes: usize,
    filter: InterpolationFilter,
    second_frame_header_size_bytes: usize,
    second_frame_uncompressed_header_size_bytes: usize,
}

fn verify_first_frame(params: &FirstFrameParams) {
    let frames = ivf_frames(params.file);
    assert_eq!(frames.len(), 2);
    let mut parser = Vp9Parser::new();

    let first = parse_single(&mut parser, frames[0]);
    let fhdr = &first.header;
    assert_eq!(fhdr.profile, params.profile);
    assert!(!fhdr.show_existing_frame);
    assert_eq!(fhdr.frame_type, FrameType::Key);
    assert!(fhdr.show_frame);
    assert!(!fhdr.error_resilient_mode);
    assert_eq!(fhdr.bit_depth, params.bit_depth);
    assert_eq!(fhdr.color_space, ColorSpace::Unknown);
    assert!(!fhdr.color_range);
    assert_eq!(fhdr.subsampling_x, 1);
    assert_eq!(fhdr.subsampling_y, 1);
    assert_eq!(fhdr.frame_width, params.width);
    assert_eq!(fhdr.frame_height, params.height);
    assert_eq!(fhdr.render_width, params.width);
    assert_eq!(fhdr.render_height, params.height);
    assert!(fhdr.refresh_frame_context);
    assert_eq!(
        fhdr.frame_parallel_decoding_mode,
        params.frame_parallel_decoding_mode
    );
    assert_eq!(fhdr.frame_context_idx_to_save_probs, 0);

    let lf = parser.context().loop_filter();
    assert_eq!(lf.level, params.loop_filter_level);
    assert_eq!(lf.sharpness, 0);
    assert!(lf.delta_enabled);
    assert!(lf.delta_update);
    assert!(lf.update_ref_deltas[0]);
    assert_eq!(lf.ref_deltas[0], 1);
    assert_eq!(lf.ref_deltas[2], -1);
    assert_eq!(lf.ref_deltas[3], -1);

    let qp = fhdr.quant_params;
    assert_eq!(qp.base_q_idx, params.quantization_base_index);
    assert_eq!(qp.delta_q_y_dc, 0);
    assert_eq!(qp.delta_q_uv_dc, 0);
    assert_eq!(qp.delta_q_uv_ac, 0);
    assert!(!qp.is_lossless());

    assert!(!parser.context().segmentation().enabled);
    assert_eq!(fhdr.tile_cols_log2, 0);
    assert_eq!(fhdr.tile_rows_log2, 0);
    assert_eq!(
        fhdr.header_size_in_bytes,
        params.first_frame_header_size_bytes
    );
    assert_eq!(fhdr.uncompressed_header_size, 18);

    // The second frame is an inter frame.
    let second = parse_single(&mut parser, frames[1]);
    let fhdr = &second.header;
    assert_eq!(fhdr.bit_depth, params.bit_depth);
    assert_eq!(fhdr.color_space, ColorSpace::Unknown);
    assert_eq!(fhdr.frame_type, FrameType::Inter);
    assert!(!fhdr.show_frame);
    assert!(!fhdr.intra_only);
    assert_eq!(fhdr.reset_frame_context, 0);
    assert!(fhdr.refresh_flag(2));
    assert_eq!(fhdr.ref_frame_idx, [0, 1, 2]);
    assert!(fhdr.allow_high_precision_mv);
    assert_eq!(fhdr.interpolation_filter, params.filter);
    assert_eq!(
        fhdr.header_size_in_bytes,
        params.second_frame_header_size_bytes
    );
    assert_eq!(
        fhdr.uncompressed_header_size,
        params.second_frame_uncompressed_header_size_bytes
    );
    // Sign bias is only set for references that are used.
    assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_LAST]);
    assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_GOLDEN]);
    assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_ALTREF]);

    // The second IVF payload is a superframe: a hidden inter frame, then a
    // shown inter frame.
    let shown = parser
        .parse_next_frame()
        .expect("second superframe frame should parse")
        .expect("second superframe frame should be present");
    assert_eq!(shown.header.frame_type, FrameType::Inter);
    assert!(shown.header.show_frame);
    assert_eq!(parser.parse_next_frame(), Ok(None));
}

#[test]
fn verify_first_frame_profile0() {
    verify_first_frame(&FirstFrameParams {
        file: PROFILE0_FILE,
        profile: 0,
        bit_depth: 8,
        width: 320,
        height: 240,
        frame_parallel_decoding_mode: true,
        loop_filter_level: 9,
        quantization_base_index: 65,
        first_frame_header_size_bytes: 120,
        filter: InterpolationFilter::EightTap,
        second_frame_header_size_bytes: 48,
        second_frame_uncompressed_header_size_bytes: 11,
    });
}

#[test]
fn verify_first_frame_profile2() {
    verify_first_frame(&FirstFrameParams {
        file: PROFILE2_FILE,
        profile: 2,
        bit_depth: 10,
        width: 320,
        height: 240,
        frame_parallel_decoding_mode: true,
        loop_filter_level: 8,
        quantization_base_index: 79,
        first_frame_header_size_bytes: 115,
        filter: InterpolationFilter::Switchable,
        second_frame_header_size_bytes: 46,
        second_frame_uncompressed_header_size_bytes: 10,
    });
}

/// A show-existing frame is one byte: frame marker 0b10, profile 0, the
/// show-existing bit, and a 3-bit index.
const SHOW_EXISTING_0: u8 = 0x88;
const SHOW_EXISTING_1: u8 = 0x89;

#[test]
fn show_existing_frame_is_header_only() {
    let mut parser = Vp9Parser::new();
    let parsed = parse_single(&mut parser, &[SHOW_EXISTING_1]);
    assert!(parsed.header.show_existing_frame);
    assert_eq!(parsed.header.frame_to_show_map_idx, 1);
    assert!(parsed.header.show_frame);
    assert_eq!(parsed.header.uncompressed_header_size, 1);
    assert_eq!(parsed.header.header_size_in_bytes, 0);
    assert!(parsed.allocate_size.is_empty());
}

#[test]
fn show_existing_frame_rejects_nonzero_padding() {
    let mut parser = Vp9Parser::new();
    parser.set_stream(&[SHOW_EXISTING_0, 0x01]);
    assert_eq!(parser.parse_next_frame(), Err(ParseError));
}

#[test]
fn superframe_of_show_existing_frames() {
    // Two one-byte frames, then an index with one byte per size:
    // marker 0b110 | (mag-1 = 0) << 3 | (frames-1 = 1) = 0xc1.
    let stream = [SHOW_EXISTING_0, SHOW_EXISTING_1, 0xc1, 0x01, 0x01, 0xc1];
    assert!(Vp9Parser::is_superframe(&stream));
    let frames = extract_frames(&stream).expect("valid superframe");
    assert_eq!(frames, vec![&stream[0..1], &stream[1..2]]);

    let mut parser = Vp9Parser::new();
    parser.set_stream(&stream);
    let first = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(first.header.frame_to_show_map_idx, 0);
    let second = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(second.header.frame_to_show_map_idx, 1);
    assert_eq!(parser.parse_next_frame(), Ok(None));
}

#[test]
fn superframe_with_two_byte_sizes_of_real_frames() {
    // Both frames of the excerpt, then an index with two bytes per size:
    // marker 0b110 | (mag-1 = 1) << 3 | (frames-1 = 1) = 0xc9.
    // Sizes are 10674 (0x29b2) and 2504 (0x09c8), little endian.
    let frames = ivf_frames(PROFILE0_FILE);
    let mut stream = Vec::new();
    stream.extend_from_slice(frames[0]);
    stream.extend_from_slice(frames[1]);
    stream.extend_from_slice(&[0xc9, 0xb2, 0x29, 0xc8, 0x09, 0xc9]);
    assert_eq!(frames[0].len(), 10674);
    assert_eq!(frames[1].len(), 2504);

    let split = extract_frames(&stream).expect("valid superframe");
    assert_eq!(split, vec![frames[0], frames[1]]);

    let mut parser = Vp9Parser::new();
    parser.set_stream(&stream);
    let key = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(key.header.frame_type, FrameType::Key);
    assert!(key.header.show_frame);
    assert_eq!(key.header.frame_width, 320);
    let inter = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(inter.header.frame_type, FrameType::Inter);
    assert!(!inter.header.show_frame);
    assert_eq!(parser.parse_next_frame(), Ok(None));
}

#[test]
fn superframe_index_errors() {
    // Marker in the index does not match the last byte.
    let bad_first = [SHOW_EXISTING_0, 0xc1, 0x01, 0x01, 0xc0];
    assert!(extract_frames(&bad_first).is_err());

    // Valid index whose first size (9) runs past the one byte of frame data.
    let too_big = [SHOW_EXISTING_0, 0xc1, 0x09, 0x01, 0xc1];
    assert!(extract_frames(&too_big).is_err());

    // Index that is longer than the stream.
    let too_short = [0xc1u8];
    assert!(extract_frames(&too_short).is_err());

    // Empty stream.
    assert!(extract_frames(&[]).is_err());
}

#[test]
fn superframe_ignores_bytes_after_the_last_indexed_frame() {
    // The index sizes cover one byte, but a second byte sits before the index.
    let stream = [SHOW_EXISTING_0, 0xff, 0xc0, 0x01, 0xc0];
    let frames = extract_frames(&stream).expect("valid superframe");
    assert_eq!(frames, vec![&stream[0..1]]);
}

#[test]
fn empty_superframe_entry_is_an_error_and_later_frames_still_parse() {
    // Index: marker 0b110 | (mag-1 = 0) << 3 | (frames-1 = 1) = 0xc1, sizes 0 and 1.
    // The first entry is empty, which the C++ code reports as an invalid
    // stream. The parser then moves on to the next entry.
    let stream = [SHOW_EXISTING_0, 0xc1, 0x00, 0x01, 0xc1];
    let frames = extract_frames(&stream).expect("valid superframe index");
    assert_eq!(frames.len(), 2);
    assert!(frames[0].is_empty());

    let mut parser = Vp9Parser::new();
    parser.set_stream(&stream);
    assert_eq!(parser.parse_next_frame(), Err(ParseError));
    let next = parser
        .parse_next_frame()
        .expect("second entry should parse")
        .expect("second entry should be present");
    assert_eq!(next.header.frame_to_show_map_idx, 0);
    assert_eq!(parser.parse_next_frame(), Ok(None));
}

#[test]
fn svc_layers_are_split_by_size_and_last_layer_is_shown() {
    // Two layers of the excerpt. The second layer's payload is a superframe.
    // Its first frame is a hidden inter frame, and the SVC rule sets
    // show_frame on the last layer.
    let frames = ivf_frames(PROFILE0_FILE);
    let mut stream = Vec::new();
    stream.extend_from_slice(frames[0]);
    stream.extend_from_slice(frames[1]);
    let sizes = [frames[0].len() as u32, frames[1].len() as u32];

    let mut parser = Vp9Parser::new();
    parser.set_stream_with_spatial_layers(&stream, &sizes);

    let base = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(base.header.frame_type, FrameType::Key);
    assert!(!base.header.show_frame);
    assert_eq!(base.allocate_size.width, 320);
    assert_eq!(base.allocate_size.height, 240);

    let top = parser.parse_next_frame().unwrap().unwrap();
    assert_eq!(top.header.frame_type, FrameType::Inter);
    assert!(top.header.show_frame);
    assert_eq!(top.allocate_size.width, 320);
    assert_eq!(top.allocate_size.height, 240);
    assert_eq!(parser.parse_next_frame(), Ok(None));
}

#[test]
fn svc_sizes_larger_than_stream_are_rejected() {
    let mut parser = Vp9Parser::new();
    parser.set_stream_with_spatial_layers(&[SHOW_EXISTING_0], &[2]);
    assert_eq!(parser.parse_next_frame(), Err(ParseError));
}

#[test]
fn state_persists_across_frames_and_reset_clears_it() {
    let frames = ivf_frames(PROFILE0_FILE);
    let mut parser = Vp9Parser::new();
    parse_single(&mut parser, frames[0]);
    assert_eq!(parser.context().loop_filter().level, 9);

    // A key frame sets every reference slot, so the inter frame's
    // references are all initialized.
    let inter = parse_single(&mut parser, frames[1]);
    assert_eq!(inter.header.frame_width, 320);

    parser.reset();
    assert_eq!(parser.context().loop_filter().level, 0);
    assert!(parser.context().ref_slot(0).is_some_and(|s| !s.initialized));
}

#[test]
fn inter_frame_without_references_is_rejected() {
    // The inter frame needs reference slots, which a fresh parser lacks.
    let frames = ivf_frames(PROFILE0_FILE);
    let mut parser = Vp9Parser::new();
    parser.set_stream(frames[1]);
    assert_eq!(parser.parse_next_frame(), Err(ParseError));
}

#[test]
fn frame_header_default_is_key_frame() {
    let header = FrameHeader::default();
    assert_eq!(header.frame_type, FrameType::Key);
    assert!(header.is_keyframe());
    assert!(header.is_intra());
}

/// Port of `Vp9ParserTest.StreamFileParsingWithoutCompressedHeader`.
#[test]
fn stream_file_parsing_without_compressed_header() {
    let file = include_bytes!("data/test-25fps.vp9");
    let mut parser = Vp9Parser::new();
    let mut parsed = 0;
    for frame in ivf_frames(file) {
        parser.set_stream(frame);
        while parser.parse_next_frame().unwrap().is_some() {
            parsed += 1;
        }
    }
    assert_eq!(parsed, 269);
}
