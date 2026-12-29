// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `av1_builder` that do not need the libgav1 OBU parser. The tests
//! that parse the packed bits with libgav1 are not ported (see lib.rs).

use crate::av1_builder::AV1BitstreamBuilder;
use crate::av1_builder::AV1SequenceHeader;
use crate::libgav1::ObuType;

fn make_sequence_header() -> AV1SequenceHeader {
    let mut seq_hdr = AV1SequenceHeader {
        profile: 0,
        operating_points_cnt_minus_1: 0,
        frame_width_bits_minus_1: 15,
        frame_height_bits_minus_1: 15,
        width: 1280,
        height: 720,
        use_128x128_superblock: true,
        enable_filter_intra: true,
        enable_intra_edge_filter: true,
        enable_interintra_compound: true,
        enable_masked_compound: true,
        enable_warped_motion: true,
        enable_dual_filter: true,
        enable_order_hint: true,
        enable_jnt_comp: true,
        enable_ref_frame_mvs: true,
        order_hint_bits_minus_1: 7,
        enable_superres: true,
        enable_cdef: true,
        enable_restoration: true,
        ..AV1SequenceHeader::default()
    };
    seq_hdr.level[0] = 12;
    seq_hdr.tier[0] = 0;
    seq_hdr
}

#[test]
fn av1_bitstream_builder_outstanding_bits() {
    let mut packed_data = AV1BitstreamBuilder::new();
    packed_data.write(0, 3);
    packed_data.write_bool(false);
    packed_data.put_align_bits();
    assert_eq!(packed_data.outstanding_bits(), 8);
}

#[test]
fn av1_bitstream_builder_write_obu_header() {
    let expected_packed_data = vec![0b0001_0010, 0b0000_0011, 0b1010_0000];
    let mut packed_obu_header = AV1BitstreamBuilder::new();
    packed_obu_header.write_obu_header(ObuType::TemporalDelimiter, true, false, None);
    packed_obu_header.write_value_in_leb128(3, None);
    packed_obu_header.write_bool(true);
    packed_obu_header.write(1, 2);
    assert_eq!(packed_obu_header.flush(), expected_packed_data);
}

#[test]
fn av1_bitstream_builder_write_temporal_obu_header() {
    let expected_packed_data = vec![0b0001_0110, 0b0100_0000, 0b0000_0011, 0b1010_0000];
    let mut packed_obu_header = AV1BitstreamBuilder::new();
    packed_obu_header.write_obu_header(ObuType::TemporalDelimiter, true, true, Some(2));
    packed_obu_header.write_value_in_leb128(3, None);
    packed_obu_header.write_bool(true);
    packed_obu_header.write(1, 2);
    assert_eq!(packed_obu_header.flush(), expected_packed_data);
}

#[test]
fn av1_bitstream_builder_append_bitstream_buffer() {
    let expected_packed_data = vec![0b1101_0100, 0b1100_0000];
    let mut append_data = AV1BitstreamBuilder::new();
    append_data.write(9, 5);
    append_data.put_trailing_bits();
    let mut packed_data = AV1BitstreamBuilder::new();
    packed_data.write(6, 3);
    packed_data.write_bool(true);
    packed_data.append_bitstream_buffer(append_data);
    packed_data.put_align_bits();
    assert_eq!(packed_data.flush(), expected_packed_data);
}

#[test]
fn build_sequence_header_obu() {
    let expected_packed_data = vec![
        0b0000_0000,
        0b0000_0000,
        0b0000_0000,
        0b0110_0011,
        0b1111_1100,
        0b0001_0011,
        0b1111_1100,
        0b0000_1011,
        0b0011_1101,
        0b1111_1111,
        0b1100_1111,
        0b1100_0000,
        0b1010_0000,
    ];
    let seq_header_obu = AV1BitstreamBuilder::build_sequence_header_obu(&make_sequence_header());
    assert_eq!(seq_header_obu.outstanding_bits() % 8, 0);
    assert_eq!(seq_header_obu.flush(), expected_packed_data);
}

#[test]
fn build_temporal_sequence_header_obu() {
    let expected_packed_data = vec![
        0b0000_0000,
        0b0010_0001,
        0b0000_0111,
        0b0110_0000,
        0b0100_0000,
        0b1101_1000,
        0b0001_0000,
        0b0001_0110,
        0b0011_1111,
        0b1100_0001,
        0b0011_1111,
        0b1100_0000,
        0b1011_0011,
        0b1101_1111,
        0b1111_1100,
        0b1111_1100,
        0b0000_1010,
    ];
    let mut seq_hdr = make_sequence_header();
    seq_hdr.operating_points_cnt_minus_1 = 2; // Set scalability mode to L1T3.
    for i in 0..=seq_hdr.operating_points_cnt_minus_1 as usize {
        seq_hdr.level[i] = 12;
        seq_hdr.tier[i] = 0;
    }
    let seq_header_obu = AV1BitstreamBuilder::build_sequence_header_obu(&seq_hdr);
    assert_eq!(seq_header_obu.outstanding_bits() % 8, 0);
    assert_eq!(seq_header_obu.flush(), expected_packed_data);
}

#[test]
fn get_tile_info_limits() {
    // 1280x720 fits a single tile.
    let mut limits = AV1BitstreamBuilder::get_tile_info_limits(1280, 720, false);
    assert_eq!(limits.sb_cols, 20);
    assert_eq!(limits.sb_rows, 12);
    assert_eq!(limits.min_log2_tile_cols, 0);
    assert_eq!(limits.max_log2_tile_cols, 5);
    assert_eq!(limits.max_log2_tile_rows, 4);
    assert_eq!(limits.min_log2_tiles, 0);

    // 8192x8192 needs 2 tile columns and 8 tiles.
    limits = AV1BitstreamBuilder::get_tile_info_limits(8192, 8192, false);
    assert_eq!(limits.sb_cols, 128);
    assert_eq!(limits.sb_rows, 128);
    assert_eq!(limits.min_log2_tile_cols, 1);
    assert_eq!(limits.max_log2_tile_cols, 6);
    assert_eq!(limits.max_log2_tile_rows, 6);
    assert_eq!(limits.min_log2_tiles, 3);

    // Same minimum grid with 128x128 superblocks.
    limits = AV1BitstreamBuilder::get_tile_info_limits(8192, 8192, true);
    assert_eq!(limits.sb_cols, 64);
    assert_eq!(limits.sb_rows, 64);
    assert_eq!(limits.min_log2_tile_cols, 1);
    assert_eq!(limits.max_log2_tile_cols, 6);
    assert_eq!(limits.min_log2_tiles, 3);
}

#[test]
fn build_tile_group_preamble_is_empty_for_single_tile() {
    let seq_hdr = AV1SequenceHeader {
        width: 1280,
        height: 720,
        frame_width_bits_minus_1: 15,
        frame_height_bits_minus_1: 15,
        ..AV1SequenceHeader::default()
    };
    let pic_hdr = crate::av1_builder::AV1FrameHeader::default();
    assert_eq!(
        AV1BitstreamBuilder::build_tile_group_preamble(&seq_hdr, &pic_hdr).outstanding_bits(),
        0
    );
}

#[test]
fn write_value_in_leb128_fixed_size_terminates() {
    let mut builder = AV1BitstreamBuilder::new();
    builder.write_value_in_leb128(3, Some(4));
    let packed = builder.flush();
    assert_eq!(packed.len(), 4);
    assert_eq!(packed.first().copied(), Some(0x83));
    assert_eq!(packed.get(1).copied(), Some(0x80));
    assert_eq!(packed.get(2).copied(), Some(0x80));
    assert_eq!(packed.get(3).copied(), Some(0x00));

    // And the value survives the round trip described by that section.
    let mut value: u32 = 0;
    let mut i = 0_usize;
    while let Some(&byte) = packed.get(i) {
        value |= u32::from(byte & 0x7F) << (i * 7);
        if byte & 0x80 == 0 {
            break;
        }
        i += 1;
    }
    assert_eq!(value, 3);
    // The parser must stop on the last padded byte.
    assert_eq!(i, 3);
}
