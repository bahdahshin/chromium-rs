// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the H.264 parser unit tests that use inline streams, plus tests
//! of the start code and NAL unit helpers.
//!
//! The C++ builds some streams with `H26xAnnexBBitstreamBuilder`. The
//! `BitWriter` below writes the same syntax elements, so each stream has the
//! same fields as the C++ stream but may not be byte-identical.

use super::*;
use crate::types::{H264Error, H264SeiMessage, Rect, Size};

/// Writes RBSP bits, most significant bit first.
struct BitWriter {
    bytes: Vec<u8>,
    num_bits: usize,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            num_bits: 0,
        }
    }

    fn put_bit(&mut self, bit: bool) {
        if self.num_bits.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit {
            if let Some(last) = self.bytes.last_mut() {
                *last |= 0x80 >> (self.num_bits % 8);
            }
        }
        self.num_bits += 1;
    }

    fn flag(&mut self, bit: bool) {
        self.put_bit(bit);
    }

    fn bits(&mut self, value: u32, count: u32) {
        for i in (0..count).rev() {
            self.put_bit((value >> i) & 1 == 1);
        }
    }

    fn ue(&mut self, value: u32) {
        let code = value + 1;
        let len = 32 - code.leading_zeros();
        for _ in 0..len - 1 {
            self.put_bit(false);
        }
        self.bits(code, len);
    }

    fn se(&mut self, value: i32) {
        let code = if value > 0 {
            (2 * value - 1) as u32
        } else {
            (-2 * value) as u32
        };
        self.ue(code);
    }

    /// Adds the RBSP trailing bits: a stop bit and zero padding.
    fn trailing(&mut self) {
        self.put_bit(true);
        while !self.num_bits.is_multiple_of(8) {
            self.put_bit(false);
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Wraps an RBSP in an Annex-B NAL unit with a four-byte start code, adding
/// emulation-prevention bytes.
fn annexb_nalu(nal_ref_idc: u8, nal_unit_type: u8, rbsp: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 1, (nal_ref_idc << 5) | nal_unit_type];
    let mut zeros = 0;
    for &byte in rbsp {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

/// Writes a Baseline SPS like the RangeChecks and PPS tests use: 4 reference
/// frames, a 2x2 macroblock frame, and frame_mbs_only.
fn baseline_sps_nalu() -> Vec<u8> {
    let mut w = BitWriter::new();
    w.bits(66, 8); // profile_idc: Baseline.
    w.bits(0, 8); // constraint flags and reserved bits.
    w.bits(10, 8); // level_idc: 1.0.
    w.ue(0); // seq_parameter_set_id.
    w.ue(0); // log2_max_frame_num_minus4.
    w.ue(0); // pic_order_cnt_type.
    w.ue(0); // log2_max_pic_order_cnt_lsb_minus4.
    w.ue(4); // max_num_ref_frames.
    w.flag(false); // gaps_in_frame_num_value_allowed_flag.
    w.ue(1); // pic_width_in_mbs_minus1.
    w.ue(1); // pic_height_in_map_units_minus1.
    w.flag(true); // frame_mbs_only_flag.
    w.flag(true); // direct_8x8_inference_flag.
    w.flag(false); // frame_cropping_flag.
    w.flag(false); // vui_parameters_present_flag.
    w.trailing();
    annexb_nalu(3, nal_unit_type::SPS, &w.into_bytes())
}

/// Writes the Baseline PPS that matches `baseline_sps_nalu`.
fn baseline_pps_nalu() -> Vec<u8> {
    let mut w = BitWriter::new();
    w.ue(0); // pic_parameter_set_id.
    w.ue(0); // seq_parameter_set_id.
    w.flag(false); // entropy_coding_mode_flag.
    w.flag(false); // bottom_field_pic_order_in_frame_present_flag.
    w.ue(0); // num_slice_groups_minus1.
    w.ue(0); // num_ref_idx_l0_default_active_minus1.
    w.ue(0); // num_ref_idx_l1_default_active_minus1.
    w.flag(false); // weighted_pred_flag.
    w.bits(0, 2); // weighted_bipred_idc.
    w.se(0); // pic_init_qp_minus26.
    w.se(0); // pic_init_qs_minus26.
    w.se(0); // chroma_qp_index_offset.
    w.flag(false); // deblocking_filter_control_present_flag.
    w.flag(false); // constrained_intra_pred_flag.
    w.flag(false); // redundant_pic_cnt_present_flag.
    w.trailing();
    annexb_nalu(3, nal_unit_type::PPS, &w.into_bytes())
}

/// Builds a P slice with one reference list modification and one MMCO list.
/// `ref_mod_idc` 3 means no list modification. `mmco` 0 means no adaptive
/// marking. Mirrors `build_slice` in the C++ RangeChecks test.
fn build_slice_stream(
    ref_mod_idc: u32,
    ref_mod_val: u32,
    mmco: u32,
    mmco_val1: u32,
    mmco_val2: u32,
) -> Vec<u8> {
    let mut stream = baseline_sps_nalu();
    stream.extend(baseline_pps_nalu());

    let mut w = BitWriter::new();
    w.ue(0); // first_mb_in_slice.
    w.ue(0); // slice_type: P.
    w.ue(0); // pic_parameter_set_id.
    w.bits(0, 4); // frame_num.
    w.bits(0, 4); // pic_order_cnt_lsb.
    w.flag(false); // num_ref_idx_active_override_flag.
    if ref_mod_idc != 3 {
        w.flag(true); // ref_pic_list_modification_flag_l0.
        w.ue(ref_mod_idc);
        w.ue(ref_mod_val);
        w.ue(3); // End of modifications.
    } else {
        w.flag(false);
    }
    if mmco != 0 {
        w.flag(true); // adaptive_ref_pic_marking_mode_flag.
        w.ue(mmco);
        if mmco == 1 || mmco == 3 {
            w.ue(mmco_val1);
        }
        if mmco == 2 {
            w.ue(mmco_val1);
        }
        if mmco == 3 || mmco == 6 {
            w.ue(if mmco == 3 { mmco_val2 } else { mmco_val1 });
        }
        if mmco == 4 {
            w.ue(mmco_val1);
        }
        w.ue(0); // End of MMCO.
    } else {
        w.flag(false);
    }
    w.se(0); // slice_qp_delta.
    w.trailing();
    stream.extend(annexb_nalu(
        1,
        nal_unit_type::NON_IDR_SLICE,
        &w.into_bytes(),
    ));
    stream
}

/// Parses the SPS, PPS and slice from `stream` and returns the slice header.
fn parse_slice_from_stream(stream: &[u8]) -> H264Result<H264SliceHeader> {
    let mut parser = H264Parser::new();
    parser.set_stream(stream);
    let nalu = parser.advance_to_next_nalu().expect("SPS NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    parser.parse_sps().expect("valid SPS");
    let nalu = parser.advance_to_next_nalu().expect("PPS NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::PPS);
    parser.parse_pps().expect("valid PPS");
    let nalu = parser.advance_to_next_nalu().expect("slice NAL unit");
    parser.parse_slice_header(&nalu)
}

// Port of H264SPSTest.

/// An exact clone of an SPS from Big Buck Bunny 480p.
fn make_sps_bbb_480p() -> H264Sps {
    H264Sps {
        profile_idc: 100,
        level_idc: 30,
        chroma_format_idc: 1,
        log2_max_pic_order_cnt_lsb_minus4: 2,
        max_num_ref_frames: 5,
        pic_width_in_mbs_minus1: 52,
        pic_height_in_map_units_minus1: 29,
        frame_mbs_only_flag: true,
        direct_8x8_inference_flag: true,
        vui_parameters_present_flag: true,
        bitstream_restriction_flag: true,
        max_num_reorder_frames: 2,
        max_dec_frame_buffering: 5,
        // Computed field, matches |chroma_format_idc| in this case.
        chroma_array_type: 1,
        ..Default::default()
    }
}

#[test]
fn sps_get_coded_size() {
    let mut sps = make_sps_bbb_480p();
    assert_eq!(
        sps.coded_size(),
        Some(Size {
            width: 848,
            height: 480
        })
    );

    // Overflow.
    sps.pic_width_in_mbs_minus1 = i32::MAX;
    assert_eq!(sps.coded_size(), None);
}

#[test]
fn sps_get_visible_rect() {
    let mut sps = make_sps_bbb_480p();
    assert_eq!(
        sps.visible_rect(),
        Some(Rect {
            x: 0,
            y: 0,
            width: 848,
            height: 480
        })
    );

    // Add some cropping.
    sps.frame_cropping_flag = true;
    sps.frame_crop_left_offset = 1;
    sps.frame_crop_right_offset = 2;
    sps.frame_crop_top_offset = 3;
    sps.frame_crop_bottom_offset = 4;
    assert_eq!(
        sps.visible_rect(),
        Some(Rect {
            x: 2,
            y: 6,
            width: 848 - 6,
            height: 480 - 14
        })
    );

    // Not quite invalid.
    sps.frame_crop_left_offset = 422;
    sps.frame_crop_right_offset = 1;
    sps.frame_crop_top_offset = 0;
    sps.frame_crop_bottom_offset = 0;
    assert_eq!(
        sps.visible_rect(),
        Some(Rect {
            x: 844,
            y: 0,
            width: 2,
            height: 480
        })
    );

    // Invalid crop.
    sps.frame_crop_left_offset = 423;
    sps.frame_crop_right_offset = 1;
    sps.frame_crop_top_offset = 0;
    sps.frame_crop_bottom_offset = 0;
    assert_eq!(sps.visible_rect(), None);

    // Overflow.
    sps.frame_crop_left_offset = i32::MAX / 2 + 1;
    sps.frame_crop_right_offset = 0;
    sps.frame_crop_top_offset = 0;
    sps.frame_crop_bottom_offset = 0;
    assert_eq!(sps.visible_rect(), None);
}

// Port of H264ParserTest.RecoveryPointSEIParsing.
#[test]
fn recovery_point_sei_parsing() {
    static STREAM: [u8; 18] = [
        // First NALU start code.
        0x00, 0x00, 0x00, 0x01, // NALU type = 6 (kSEIMessage).
        0x06, // SEI payload type = 6 (recovery_point).
        0x06, // SEI payload size = 1.
        0x01, // SEI payload.
        0x7c, // RBSP trailing bits.
        0x80, // Second NALU start code.
        0x00, 0x00, 0x00, 0x01, // NALU type = 6 (kSEIMessage).
        0x06, // SEI payload type = 1 (pic_timing).
        0x01, // SEI payload size = 1.
        0x01, // SEI payload.
        0x04, // RBSP trailing bits.
        0x80,
    ];
    let mut parser = H264Parser::new();
    parser.set_stream(&STREAM);

    let nalu = parser.advance_to_next_nalu().expect("first NALU");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);

    // Recovery point present.
    let msgs = parser.parse_sei().expect("first SEI");
    assert_eq!(msgs.len(), 1);
    match &msgs[0] {
        H264SeiMessage::RecoveryPoint(point) => {
            assert_eq!(point.recovery_frame_cnt, 2);
            assert!(point.exact_match_flag);
            assert!(point.broken_link_flag);
            assert_eq!(point.changing_slice_group_idc, 2);
        }
        other => panic!("unexpected message {other:?}"),
    }

    let nalu = parser.advance_to_next_nalu().expect("second NALU");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);

    // Recovery point not present.
    let msgs = parser.parse_sei().expect("second SEI");
    assert_eq!(msgs.len(), 0);
}

// Port of H264ParserTest.T35SEIParsing.
#[test]
fn t35_sei_parsing() {
    static STREAM: [u8; 13] = [
        // Start code.
        0x00, 0x00, 0x00, 0x01, // NALU type = 6 (kSEIMessage).
        0x06, // SEI payload type = 4 (user_data_registered_itu_t_t35).
        0x04, // SEI payload size = 5.
        0x05, // Country code = 0xB5.
        0xB5, // Payload data (4 bytes).
        0x01, 0x02, 0x03, 0x04, // RBSP trailing bits.
        0x80,
    ];
    let mut parser = H264Parser::new();
    parser.set_stream(&STREAM);
    let nalu = parser.advance_to_next_nalu().expect("NALU");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);

    let msgs = parser.parse_sei().expect("SEI");
    assert_eq!(msgs.len(), 1);
    match &msgs[0] {
        H264SeiMessage::UserDataRegisteredT35(t35) => {
            assert_eq!(t35.country_code, 0xB5);
            assert_eq!(t35.payload, vec![0x01, 0x02, 0x03, 0x04]);
        }
        other => panic!("unexpected message {other:?}"),
    }
}

// Port of H264ParserTest.RecursiveSEIParsing: MDCV and CLLI in one NAL unit.
#[test]
fn recursive_sei_parsing() {
    static STREAM: [u8; 37] = [
        // Start code.
        0x00, 0x00, 0x01, // NALU type = 6 (kSEIMessage).
        0x06, // SEI payload type = 137 (mastering_display_colour_volume).
        0x89, // SEI payload size = 24.
        0x18, // SEI payload.
        0x33, 0xc1, 0x86, 0xc3, 0x1d, 0x4c, 0x0b, 0xb7, 0x84, 0xd0, 0x3e, 0x7f, 0x3d, 0x13, 0x40,
        0x41, 0x00, 0x98, 0x96, 0x80, 0x00, 0x00, // Skipped `0x03`.
        0x03, 0x00, 0x32,
        // SEI payload type = 144 (content_light_level_info).
        0x90, // SEI payload size = 4.
        0x04, // SEI payload.
        0x03, 0xe8, 0x00, 0xc8,
    ];
    let mut parser = H264Parser::new();
    parser.set_stream(&STREAM);
    let nalu = parser.advance_to_next_nalu().expect("NALU");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);

    let msgs = parser.parse_sei().expect("SEI");
    assert_eq!(msgs.len(), 2);
    let mut saw_clli = false;
    let mut saw_mdcv = false;
    for msg in &msgs {
        match msg {
            H264SeiMessage::ContentLightLevelInfo(info) => {
                saw_clli = true;
                assert_eq!(info.max_content_light_level, 1000);
                assert_eq!(info.max_picture_average_light_level, 200);
            }
            H264SeiMessage::MasteringDisplayInfo(info) => {
                saw_mdcv = true;
                assert_eq!(info.display_primaries[0][0], 13249);
                assert_eq!(info.display_primaries[0][1], 34499);
                assert_eq!(info.display_primaries[1][0], 7500);
                assert_eq!(info.display_primaries[1][1], 2999);
                assert_eq!(info.display_primaries[2][0], 34000);
                assert_eq!(info.display_primaries[2][1], 15999);
                assert_eq!(info.white_points[0], 15635);
                assert_eq!(info.white_points[1], 16449);
                assert_eq!(info.max_luminance, 10_000_000);
                assert_eq!(info.min_luminance, 50);
            }
            other => panic!("unexpected message {other:?}"),
        }
    }
    assert!(saw_clli && saw_mdcv);
}

// Port of H264ParserTest.RangeChecks.
#[test]
fn range_checks_pps_second_chroma_offset() {
    // PPS: pic_parameter_set_id = 0, seq_parameter_set_id = 0, and
    // second_chroma_qp_index_offset = 13, which is out of [-12, 12].
    // This is only read for High profile or above, so the SPS is High.
    static SPS: [u8; 10] = [
        0x00, 0x00, 0x01, 0x67, // Header.
        0x64, 0x00, 0x0A, // Profile/Level.
        0xF3, 0xDC, 0x40, // Payload.
    ];
    static PPS: [u8; 8] = [
        0x00, 0x00, 0x01, 0x68, // Header.
        0xCE, 0x38, 0x03, 0x50, // Payload.
    ];
    let mut parser = H264Parser::new();
    parser.set_stream(&SPS);
    let nalu = parser.advance_to_next_nalu().expect("SPS NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(parser.parse_sps(), Ok(0));

    parser.set_stream(&PPS);
    let nalu = parser.advance_to_next_nalu().expect("PPS NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::PPS);
    assert_eq!(parser.parse_pps(), Err(H264Error::InvalidStream));
}

#[test]
fn range_checks_sei_changing_slice_group_idc() {
    // SEI: recovery point with changing_slice_group_idc = 3, which is out of
    // [0, 2].
    static SEI: [u8; 8] = [
        0x00, 0x00, 0x01, 0x06, // Header.
        0x06, // Payload type 6 (recovery point).
        0x01, // Payload size 1.
        0x98, // Payload: changing_slice_group_idc = 3.
        0x80, // RBSP stop bit.
    ];
    let mut parser = H264Parser::new();
    parser.set_stream(&SEI);
    let nalu = parser.advance_to_next_nalu().expect("SEI NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);
    assert_eq!(parser.parse_sei(), Err(H264Error::InvalidStream));
}

#[test]
fn range_checks_slice_header() {
    let valid = build_slice_stream(3, 0, 0, 0, 0);
    assert!(parse_slice_from_stream(&valid).is_ok());

    // MMCO 6: long_term_frame_idx = 16 (invalid, max 15).
    let mmco6 = build_slice_stream(3, 0, 6, 16, 0);
    assert_eq!(
        parse_slice_from_stream(&mmco6),
        Err(H264Error::InvalidStream)
    );
    // MMCO 2: long_term_pic_num = 16 (invalid, max 15).
    let mmco2 = build_slice_stream(3, 0, 2, 16, 0);
    assert_eq!(
        parse_slice_from_stream(&mmco2),
        Err(H264Error::InvalidStream)
    );
    // MMCO 1: difference_of_pic_nums_minus1 = 65536 (invalid, max 65535).
    let mmco1 = build_slice_stream(3, 0, 1, 65536, 0);
    assert_eq!(
        parse_slice_from_stream(&mmco1),
        Err(H264Error::InvalidStream)
    );
    // MMCO 4: max_long_term_frame_idx_plus1 = 17 (invalid, max 16).
    let mmco4 = build_slice_stream(3, 0, 4, 17, 0);
    assert_eq!(
        parse_slice_from_stream(&mmco4),
        Err(H264Error::InvalidStream)
    );
    // RefPicListModification 2: long_term_pic_num = 16 (invalid, max 15).
    let mod2 = build_slice_stream(2, 16, 0, 0, 0);
    assert_eq!(
        parse_slice_from_stream(&mod2),
        Err(H264Error::InvalidStream)
    );
    // RefPicListModification 0: abs_diff_pic_num_minus1 = 65536 (invalid, max
    // 65535).
    let mod0 = build_slice_stream(0, 65536, 0, 0, 0);
    assert_eq!(
        parse_slice_from_stream(&mod0),
        Err(H264Error::InvalidStream)
    );
}

/// Writes an SPS with the given parameters for the overwrite test, which
/// uses High profile.
fn high_sps_nalu(pic_width_in_mbs_minus1: u32) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.bits(100, 8); // profile_idc: High.
    w.bits(0, 8);
    w.bits(13, 8); // level_idc.
    w.ue(0); // seq_parameter_set_id.
    w.ue(1); // chroma_format_idc.
    w.ue(0); // bit_depth_luma_minus8.
    w.ue(0); // bit_depth_chroma_minus8.
    w.flag(false); // qpprime_y_zero_transform_bypass_flag.
    w.flag(false); // seq_scaling_matrix_present_flag.
    w.ue(5); // log2_max_frame_num_minus4.
    w.ue(0); // pic_order_cnt_type.
    w.ue(6); // log2_max_pic_order_cnt_lsb_minus4.
    w.ue(4); // max_num_ref_frames.
    w.flag(false); // gaps_in_frame_num_value_allowed_flag.
    w.ue(pic_width_in_mbs_minus1);
    w.ue(11); // pic_height_in_map_units_minus1.
    w.flag(true); // frame_mbs_only_flag.
    w.flag(true); // direct_8x8_inference_flag.
    w.flag(false); // frame_cropping_flag.
    w.flag(false); // vui_parameters_present_flag.
    w.trailing();
    annexb_nalu(3, nal_unit_type::SPS, &w.into_bytes())
}

// Port of H264ParserTest.SpsOverwritesInvalidatesPps.
#[test]
fn sps_overwrite_invalidates_pps() {
    let sps_a = high_sps_nalu(19);
    let sps_b = high_sps_nalu(20);

    let mut pps_w = BitWriter::new();
    pps_w.ue(0); // pic_parameter_set_id.
    pps_w.ue(0); // seq_parameter_set_id.
    pps_w.flag(true); // entropy_coding_mode_flag.
    pps_w.flag(false); // bottom_field_pic_order_in_frame_present_flag.
    pps_w.ue(0); // num_slice_groups_minus1.
    pps_w.ue(0);
    pps_w.ue(0);
    pps_w.flag(false); // weighted_pred_flag.
    pps_w.bits(2, 2); // weighted_bipred_idc.
    pps_w.se(0);
    pps_w.se(0);
    pps_w.se(-2); // chroma_qp_index_offset.
    pps_w.flag(true); // deblocking_filter_control_present_flag.
    pps_w.flag(false);
    pps_w.flag(false);
    pps_w.flag(true); // transform_8x8_mode_flag.
    pps_w.flag(false); // pic_scaling_matrix_present_flag.
    pps_w.se(-2); // second_chroma_qp_index_offset.
    pps_w.trailing();
    let pps = annexb_nalu(3, nal_unit_type::PPS, &pps_w.into_bytes());

    // SPS, PPS, the same SPS again, then an SPS with a different width.
    let mut stream = sps_a.clone();
    stream.extend(&pps);
    stream.extend(&sps_a);
    stream.extend(&sps_b);

    let mut parser = H264Parser::new();
    parser.set_stream(&stream);
    let nalu = parser.advance_to_next_nalu().expect("SPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(parser.parse_sps(), Ok(0));
    let nalu = parser.advance_to_next_nalu().expect("PPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::PPS);
    assert_eq!(parser.parse_pps(), Ok(0));
    assert!(parser.pps(0).is_some());

    // Same SPS again: the PPS stays.
    let nalu = parser.advance_to_next_nalu().expect("SPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(parser.parse_sps(), Ok(0));
    assert!(parser.pps(0).is_some());

    // Different SPS: the PPS is removed.
    let nalu = parser.advance_to_next_nalu().expect("SPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(parser.parse_sps(), Ok(0));
    assert!(parser.pps(0).is_none());
}

// Port of H264ParserTest.PPSWithSliceGroupsIsUnsupported.
#[test]
fn pps_with_slice_groups_is_unsupported() {
    let mut stream = baseline_sps_nalu();

    let mut w = BitWriter::new();
    w.ue(0); // pic_parameter_set_id.
    w.ue(0); // seq_parameter_set_id.
    w.flag(false); // entropy_coding_mode_flag.
    w.flag(false); // bottom_field_pic_order_in_frame_present_flag.
    w.ue(1); // num_slice_groups_minus1 (two slice groups).
    w.ue(1); // slice_group_map_type (adds no more fields).
    w.ue(0); // num_ref_idx_l0_default_active_minus1.
    w.ue(0); // num_ref_idx_l1_default_active_minus1.
    w.flag(false); // weighted_pred_flag.
    w.bits(0, 2); // weighted_bipred_idc.
    w.se(0); // pic_init_qp_minus26.
    w.se(0); // pic_init_qs_minus26.
    w.se(0); // chroma_qp_index_offset.
    w.flag(true); // deblocking_filter_control_present_flag.
    w.flag(false); // constrained_intra_pred_flag.
    w.flag(false); // redundant_pic_cnt_present_flag.
    w.trailing();
    stream.extend(annexb_nalu(3, nal_unit_type::PPS, &w.into_bytes()));

    let mut parser = H264Parser::new();
    parser.set_stream(&stream);
    let nalu = parser.advance_to_next_nalu().expect("SPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(parser.parse_sps(), Ok(0));
    let nalu = parser.advance_to_next_nalu().expect("PPS");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::PPS);
    assert_eq!(parser.parse_pps(), Err(H264Error::UnsupportedStream));
    assert!(parser.pps(0).is_none());
}

#[test]
fn valid_baseline_sps_and_pps_round_trip() {
    let mut stream = baseline_sps_nalu();
    stream.extend(baseline_pps_nalu());
    let mut parser = H264Parser::new();
    parser.set_stream(&stream);
    parser.advance_to_next_nalu().expect("SPS");
    assert_eq!(parser.parse_sps(), Ok(0));
    parser.advance_to_next_nalu().expect("PPS");
    assert_eq!(parser.parse_pps(), Ok(0));

    let sps = parser.sps(0).expect("stored SPS");
    assert_eq!(
        sps.coded_size(),
        Some(Size {
            width: 32,
            height: 32
        })
    );
    assert_eq!(sps.max_num_ref_frames, 4);
    assert!(parser.pps(0).is_some());
}

#[test]
fn find_start_code_variants() {
    // Four-byte start code, found from its first zero.
    assert_eq!(find_start_code(&[0, 0, 0, 1, 0x65]), Some((0, 4)));
    // Three-byte start code.
    assert_eq!(find_start_code(&[0, 0, 1, 0x65]), Some((0, 3)));
    // Start code after one byte of data.
    assert_eq!(find_start_code(&[5, 0, 0, 1]), Some((1, 3)));
    // Start code after a lone zero: that zero is part of the four-byte code.
    assert_eq!(find_start_code(&[7, 0, 0, 0, 1]), Some((1, 4)));
    // No start code.
    assert_eq!(find_start_code(&[0, 0, 2, 0, 1]), None);
    assert_eq!(find_start_code(&[0, 0]), None);
    assert_eq!(find_start_code(&[]), None);
}

#[test]
fn advance_reports_end_of_stream_and_skips_empty_nalus() {
    // Two start codes with no payload between them: the first NAL unit is
    // empty, which ends parsing as in the C++.
    static EMPTY: [u8; 6] = [0, 0, 1, 0, 0, 1];
    let mut parser = H264Parser::new();
    parser.set_stream(&EMPTY);
    assert_eq!(parser.advance_to_next_nalu(), Err(H264Error::EndOfStream));

    // A forbidden zero bit is rejected, and the parser moves past the NAL
    // unit so the next one can be read.
    static BAD_THEN_GOOD: [u8; 10] = [0, 0, 1, 0x80, 0, 0, 1, 0x67, 0x64, 0x00];
    parser.set_stream(&BAD_THEN_GOOD);
    assert_eq!(parser.advance_to_next_nalu(), Err(H264Error::InvalidStream));
    let nalu = parser.advance_to_next_nalu().expect("second NAL unit");
    assert_eq!(nalu.nal_unit_type, nal_unit_type::SPS);
    assert_eq!(nalu.data, &[0x67, 0x64, 0x00]);
    assert_eq!(parser.advance_to_next_nalu(), Err(H264Error::EndOfStream));
}

#[test]
fn parse_nalus_collects_units() {
    let mut stream = baseline_sps_nalu();
    stream.extend(baseline_pps_nalu());
    let nalus = parse_nalus(&stream).expect("valid stream");
    let types: Vec<u8> = nalus.iter().map(|n| n.nal_unit_type).collect();
    assert_eq!(types, vec![nal_unit_type::SPS, nal_unit_type::PPS]);
}

/// The NAL unit type and subsamples of every NAL unit in `stream`, as pairs of
/// clear and encrypted byte counts.
fn subsamples_of(stream: &[u8], subsamples: &[(u32, u32)]) -> Vec<(u8, Vec<(u32, u32)>)> {
    let subsamples: Vec<_> = subsamples
        .iter()
        .map(|&(clear, cypher)| SubsampleEntry::new(clear, cypher))
        .collect();
    let mut parser = H264Parser::new();
    parser.set_encrypted_stream(stream, &subsamples);
    let mut result = Vec::new();
    while let Ok(nalu) = parser.advance_to_next_nalu() {
        let current = parser.current_subsamples();
        let current = current.iter().map(|s| (s.clear_bytes, s.cypher_bytes));
        result.push((nalu.nal_unit_type, current.collect()));
    }
    result
}

/// `H264ParserTest.GetCurrentSubsamplesNormal`. The encrypted part holds bytes
/// that look like a start code.
#[test]
fn get_current_subsamples_normal() {
    let stream = [
        0x00, 0x00, 0x01, 0x65, // IDR slice, clear.
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
        0x07, 0x00, 0x01, 0x02, 0x03, // Clear.
        0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, // Encrypted.
        0x00, 0x00, 0x01, 0x03, 0x04, 0x05, 0x06, 0x07, // Still encrypted.
        0x00, 0x00, 0x01, 0x06, // SEI, clear.
        0xff, 0xfe, 0xfd, 0xee, 0x12, 0x33,
    ];
    assert_eq!(
        subsamples_of(&stream, &[(4, 15), (5, 20), (10, 0)]),
        vec![(5, vec![(1, 15), (5, 20)]), (6, vec![(7, 0)])]
    );
}

/// `H264ParserTest.GetCurrentSubsamplesSubsampleNotStartingAtNaluBoundary`.
#[test]
fn get_current_subsamples_subsample_not_starting_at_nalu_boundary() {
    let stream = [
        0x00, 0x00, 0x01, 0x65, // IDR slice, clear.
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
        0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, // Encrypted.
        0xaa, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, // Clear.
        0x00, 0x00, 0x01, 0x06, // SEI, clear.
        0xff, 0xfe, 0xfd, 0xee, 0x12, 0x33,
    ];
    assert_eq!(
        subsamples_of(&stream, &[(4, 24), (18, 0)]),
        vec![(5, vec![(1, 24), (8, 0)]), (6, vec![(7, 0)])]
    );
}

/// `H264ParserTest.GetCurrentSubsamplesCypherBytesExceedStream`.
#[test]
fn get_current_subsamples_cypher_bytes_exceed_stream() {
    let stream = [
        0x00, 0x00, 0x01, 0x65, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19,
    ];
    assert_eq!(
        subsamples_of(&stream, &[(4, u32::MAX)]),
        vec![(5, vec![(1, 10)])]
    );
}

/// `H264ParserTest.GetCurrentSubsamplesClearBytesExceedStream`.
#[test]
fn get_current_subsamples_clear_bytes_exceed_stream() {
    let stream = [0x00, 0x00, 0x01, 0x65, 0x10, 0x11, 0x12, 0x13];
    assert_eq!(
        subsamples_of(&stream, &[(u32::MAX, u32::MAX)]),
        vec![(5, vec![(5, 0)])]
    );
}

/// There are no subsamples without a NAL unit, and a new stream forgets the
/// encryption of the last one.
#[test]
fn current_subsamples_without_nalu_and_after_new_stream() {
    let stream = [0x00, 0x00, 0x01, 0x65, 0x10, 0x11];
    let mut parser = H264Parser::new();
    parser.set_encrypted_stream(&stream, &[SubsampleEntry::new(4, 2)]);
    assert!(parser.current_subsamples().is_empty());
    assert!(parser.advance_to_next_nalu().is_ok());
    assert_eq!(parser.current_subsamples(), [SubsampleEntry::new(1, 2)]);
    parser.set_stream(&stream);
    assert!(parser.current_subsamples().is_empty());
    assert!(parser.advance_to_next_nalu().is_ok());
    assert_eq!(parser.current_subsamples(), [SubsampleEntry::new(3, 0)]);
}
