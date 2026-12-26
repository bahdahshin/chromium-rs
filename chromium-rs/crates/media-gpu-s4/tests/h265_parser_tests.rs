// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `media/parsers/h265_parser_unittest.cc` that build their
//! streams with the writers of `media/gpu/h265_builder.cc`. The parser is in
//! `media-parsers-s2`, which this crate depends on, so the tests are here.

use chromium_base::feature::FeatureList;
use media_gpu_s4::h265_builder::{
    build_packed_h265_pps, build_packed_h265_profile_tier_level, build_packed_h265_sps,
};
use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluResult};
use media_parsers_s2::{H265Parser, H265ProfileTierLevel, H265SliceHeader, H265PPS, H265SPS};
use remoting_base_s3::h26x_annex_b_bitstream_builder::H26xAnnexBBitstreamBuilder;

/// `H265SPS sps = {}` with the fields that all the tests set.
fn base_sps(general_level_idc: i32, width: i32, height: i32) -> H265SPS {
    let mut sps = H265SPS::default();
    sps.profile_tier_level.general_profile_idc = 1;
    sps.profile_tier_level.general_level_idc = general_level_idc;
    sps.pic_width_in_luma_samples = width;
    sps.pic_height_in_luma_samples = height;
    sps.log2_max_pic_order_cnt_lsb_minus4 = 4;
    sps.log2_diff_max_min_luma_coding_block_size = 3;
    sps.log2_diff_max_min_luma_transform_block_size = 3;
    sps
}

fn new_builder() -> H26xAnnexBBitstreamBuilder {
    H26xAnnexBBitstreamBuilder::new(false)
}

/// Finds the next NAL unit, and checks its type.
fn advance<'a>(parser: &mut H265Parser<'a>, nal_unit_type: i32) -> H265Nalu<'a> {
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    assert_eq!(nalu.nal_unit_type, nal_unit_type);
    nalu
}

fn parse_sps(parser: &mut H265Parser<'_>) -> i32 {
    advance(parser, H265Nalu::SPS_NUT);
    let mut sps_id = -1;
    assert_eq!(parser.parse_sps(&mut sps_id), H265NaluResult::Ok);
    sps_id
}

fn parse_pps(parser: &mut H265Parser<'_>) -> i32 {
    let nalu = advance(parser, H265Nalu::PPS_NUT);
    let mut pps_id = -1;
    assert_eq!(parser.parse_pps(&nalu, &mut pps_id), H265NaluResult::Ok);
    pps_id
}

#[test]
fn sps_overwrites_invalidates_pps() {
    // The C++ leaves the level at 0.
    let mut sps = base_sps(0, 1280, 720);
    let pps = H265PPS::default();
    let mut builder = new_builder();
    build_packed_h265_sps(&mut builder, &sps);
    build_packed_h265_pps(&mut builder, &pps);
    // The same SPS again.
    build_packed_h265_sps(&mut builder, &sps);
    // An SPS with other parameters.
    sps.pic_width_in_luma_samples = 1920;
    build_packed_h265_sps(&mut builder, &sps);
    builder.flush();

    let mut parser = H265Parser::new(&FeatureList::default());
    parser.set_stream(builder.data());
    let sps_id = parse_sps(&mut parser);
    let pps_id = parse_pps(&mut parser);
    assert!(parser.get_pps(pps_id).is_some());

    // The PPS stays, because the SPS has not changed.
    assert_eq!(parse_sps(&mut parser), sps_id);
    assert!(parser.get_pps(pps_id).is_some());

    // The PPS is invalidated, because the SPS has changed.
    assert_eq!(parse_sps(&mut parser), sps_id);
    assert!(parser.get_pps(pps_id).is_none());
}

#[test]
fn accepts_frame_dimensions_above_level62_cap() {
    // 16888 is the level 6.2 per-dimension cap; 7.2 allows up to 33776.
    let mut sps = base_sps(216, 20000, 64);
    sps.sps_max_dec_pic_buffering_minus1[0] = 0;
    let mut builder = new_builder();
    build_packed_h265_sps(&mut builder, &sps);
    builder.flush();

    let mut parser = H265Parser::new(&FeatureList::default());
    parser.set_stream(builder.data());
    let sps_id = parse_sps(&mut parser);
    let parsed = parser.get_sps(sps_id).expect("the SPS is stored");
    assert_eq!(parsed.pic_width_in_luma_samples, 20000);
}

#[test]
fn level63_allows_larger_dpb_for8k() {
    // With MaxLumaPs of level 6.3, max_dpb_size is 12. With that of 6.2 it
    // would be 6, and parse_sps would reject the SPS.
    let mut sps = base_sps(189, 7680, 4320);
    sps.sps_max_dec_pic_buffering_minus1[0] = 11;
    let mut builder = new_builder();
    build_packed_h265_sps(&mut builder, &sps);
    builder.flush();

    let mut parser = H265Parser::new(&FeatureList::default());
    parser.set_stream(builder.data());
    let sps_id = parse_sps(&mut parser);
    let parsed = parser.get_sps(sps_id).expect("the SPS is stored");
    assert_eq!(parsed.max_dpb_size, 12);
}

const SLICE_TYPE_I: u32 = H265SliceHeader::SLICE_TYPE_I as u32;

/// `H265CrossSliceTest::BuildSpsAndPps`.
fn build_sps_and_pps(builder: &mut H26xAnnexBBitstreamBuilder) {
    let mut sps = base_sps(120, 32, 16);
    sps.log2_diff_max_min_luma_coding_block_size = 1;
    sps.log2_diff_max_min_luma_transform_block_size = 0;
    sps.sps_max_dec_pic_buffering_minus1[0] = 1;
    build_packed_h265_sps(builder, &sps);
    build_packed_h265_pps(builder, &H265PPS::default());
}

/// `H265CrossSliceTest::AppendFirstSlice`: an I slice that is the first slice
/// segment of a picture.
fn append_first_slice(builder: &mut H26xAnnexBBitstreamBuilder, nal_unit_type: i32) {
    builder.begin_nalu_h265(nal_unit_type);
    builder.append_bool(true); // first_slice_segment_in_pic_flag
    builder.append_bool(false); // no_output_of_prior_pics_flag
    builder.append_ue(0); // slice_pic_parameter_set_id
    builder.append_ue(SLICE_TYPE_I);
    builder.append_se(0); // slice_qp_delta
    builder.finish_nalu();
}

/// `H265CrossSliceTest::AppendSecondSlice`: an I slice that is a later slice
/// segment of the same picture.
fn append_second_slice(builder: &mut H26xAnnexBBitstreamBuilder, nal_unit_type: i32) {
    let is_irap = (H265Nalu::BLA_W_LP..=H265Nalu::RSV_IRAP_VCL23).contains(&nal_unit_type);
    let is_idr = nal_unit_type == H265Nalu::IDR_W_RADL || nal_unit_type == H265Nalu::IDR_N_LP;
    builder.begin_nalu_h265(nal_unit_type);
    builder.append_bool(false); // first_slice_segment_in_pic_flag
    if is_irap {
        builder.append_bool(false); // no_output_of_prior_pics_flag
    }
    builder.append_ue(0); // slice_pic_parameter_set_id
    builder.append_bits(1, 1); // slice_segment_address (Log2Ceiling(2) == 1)
    builder.append_ue(SLICE_TYPE_I);
    if !is_idr {
        builder.append_bits(8, 0); // slice_pic_order_cnt_lsb
        builder.append_bool(false); // short_term_ref_pic_set_sps_flag
        builder.append_ue(0); // num_negative_pics
        builder.append_ue(0); // num_positive_pics
    }
    builder.append_se(0); // slice_qp_delta
    builder.finish_nalu();
}

/// `H265CrossSliceTest::AppendTrailISliceWithRps`: a TRAIL_R I slice with an
/// explicit short-term RPS of `num_negative_pics` entries.
fn append_trail_i_slice_with_rps(
    builder: &mut H26xAnnexBBitstreamBuilder,
    first_slice: bool,
    num_negative_pics: u32,
) {
    builder.begin_nalu_h265(H265Nalu::TRAIL_R);
    builder.append_bool(first_slice); // first_slice_segment_in_pic_flag
    builder.append_ue(0); // slice_pic_parameter_set_id
    if !first_slice {
        builder.append_bits(1, 1); // slice_segment_address
    }
    builder.append_ue(SLICE_TYPE_I);
    builder.append_bits(8, 0); // slice_pic_order_cnt_lsb
    builder.append_bool(false); // short_term_ref_pic_set_sps_flag

    // The SPS has no RPS, so inter_ref_pic_set_prediction_flag is not present.
    builder.append_ue(num_negative_pics);
    builder.append_ue(0); // num_positive_pics
    for _ in 0..num_negative_pics {
        builder.append_ue(0); // delta_poc_s0_minus1 (delta = -1)
        builder.append_bool(true); // used_by_curr_pic_s0
    }
    builder.append_se(0); // slice_qp_delta
    builder.finish_nalu();
}

/// `H265CrossSliceTest::BuildSpsWithTwoShortTermRefPicSets`: RPS 0 has a POC
/// difference of -1, and RPS 1 of -201.
fn build_sps_with_two_short_term_ref_pic_sets(builder: &mut H26xAnnexBBitstreamBuilder) {
    builder.begin_nalu_h265(H265Nalu::SPS_NUT);
    builder.append_bits(4, 0); // sps_video_parameter_set_id
    builder.append_bits(3, 0); // sps_max_sub_layers_minus1
    builder.append_bits(1, 1); // sps_temporal_id_nesting_flag

    let ptl = H265ProfileTierLevel {
        general_profile_idc: 1,
        general_level_idc: 120,
        ..Default::default()
    };
    build_packed_h265_profile_tier_level(builder, &ptl, true, 0);

    builder.append_ue(0); // sps_seq_parameter_set_id
    builder.append_ue(1); // chroma_format_idc = 1 (4:2:0)
    builder.append_ue(32); // pic_width_in_luma_samples
    builder.append_ue(16); // pic_height_in_luma_samples
    builder.append_bits(1, 0); // conformance_window_flag
    builder.append_ue(0); // bit_depth_luma_minus8
    builder.append_ue(0); // bit_depth_chroma_minus8
    builder.append_ue(4); // log2_max_pic_order_cnt_lsb_minus4
    builder.append_bits(1, 0); // sps_sub_layer_ordering_info_present_flag
    builder.append_ue(1); // sps_max_dec_pic_buffering_minus1
    builder.append_ue(0); // sps_max_num_reorder_pics
    builder.append_ue(0); // sps_max_latency_increase_plus1
    builder.append_ue(0); // log2_min_luma_coding_block_size_minus3
    builder.append_ue(1); // log2_diff_max_min_luma_coding_block_size
    builder.append_ue(0); // log2_min_transform_block_size_minus2
    builder.append_ue(0); // log2_diff_max_min_transform_block_size
    builder.append_ue(0); // max_transform_hierarchy_depth_inter
    builder.append_ue(0); // max_transform_hierarchy_depth_intra
    builder.append_bits(1, 0); // scaling_list_enabled_flag
    builder.append_bits(1, 0); // amp_enabled_flag
    builder.append_bits(1, 0); // sample_adaptive_offset_enabled_flag
    builder.append_bits(1, 0); // pcm_enabled_flag

    builder.append_ue(2); // num_short_term_ref_pic_sets

    // RPS 0.
    builder.append_ue(1); // num_negative_pics
    builder.append_ue(0); // num_positive_pics
    builder.append_ue(0); // delta_poc_s0_minus1
    builder.append_bool(true); // used_by_curr_pic_s0

    // RPS 1.
    builder.append_bool(false); // inter_ref_pic_set_prediction_flag
    builder.append_ue(1); // num_negative_pics
    builder.append_ue(0); // num_positive_pics
    builder.append_ue(200); // delta_poc_s0_minus1
    builder.append_bool(true); // used_by_curr_pic_s0

    builder.append_bits(1, 0); // long_term_ref_pics_present_flag
    builder.append_bits(1, 0); // sps_temporal_mvp_enabled_flag
    builder.append_bits(1, 0); // strong_intra_smoothing_enabled_flag
    builder.append_bits(1, 0); // vui_parameters_present_flag
    builder.append_bits(1, 0); // sps_extension_present_flag
    builder.finish_nalu();
}

/// `H265CrossSliceTest::ParseUpToSecondSlice`: parses the SPS, the PPS and the
/// first slice.
fn parse_up_to_second_slice<'a>(parser: &mut H265Parser<'a>) -> H265SliceHeader<'a> {
    parse_sps(parser);
    parse_pps(parser);
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    let mut first_shdr = H265SliceHeader::default();
    assert_eq!(
        parser.parse_slice_header(&nalu, &mut first_shdr, None),
        H265NaluResult::Ok
    );
    first_shdr
}

/// Parses `builder` up to its second slice, whose type is `second_type`, and
/// returns the first slice header's RPS bits and the result for the second.
fn parse_second_slice(
    builder: &mut H26xAnnexBBitstreamBuilder,
    second_type: i32,
) -> (i32, H265NaluResult) {
    builder.flush();
    let mut parser = H265Parser::new(&FeatureList::default());
    parser.set_stream(builder.data());
    let first_shdr = parse_up_to_second_slice(&mut parser);
    let nalu = advance(&mut parser, second_type);
    let mut second_shdr = H265SliceHeader::default();
    let result = parser.parse_slice_header(&nalu, &mut second_shdr, Some(&first_shdr));
    (first_shdr.st_rps_bits, result)
}

#[test]
fn rejects_mismatched_nal_unit_type() {
    let mut builder = new_builder();
    build_sps_and_pps(&mut builder);
    append_first_slice(&mut builder, H265Nalu::IDR_W_RADL);
    append_second_slice(&mut builder, H265Nalu::TRAIL_R);
    let (_, result) = parse_second_slice(&mut builder, H265Nalu::TRAIL_R);
    assert_eq!(result, H265NaluResult::InvalidStream);
}

#[test]
fn accepts_consistent_slices() {
    let mut builder = new_builder();
    build_sps_and_pps(&mut builder);
    append_first_slice(&mut builder, H265Nalu::IDR_W_RADL);
    append_second_slice(&mut builder, H265Nalu::IDR_W_RADL);
    let (_, result) = parse_second_slice(&mut builder, H265Nalu::IDR_W_RADL);
    assert_eq!(result, H265NaluResult::Ok);
}

#[test]
fn rejects_mismatched_short_term_ref_pic_set() {
    let mut builder = new_builder();
    build_sps_and_pps(&mut builder);
    append_trail_i_slice_with_rps(&mut builder, true, 0);
    append_trail_i_slice_with_rps(&mut builder, false, 1);
    let (_, result) = parse_second_slice(&mut builder, H265Nalu::TRAIL_R);
    assert_eq!(result, H265NaluResult::InvalidStream);
}

#[test]
fn accepts_matching_short_term_ref_pic_set() {
    let mut builder = new_builder();
    build_sps_and_pps(&mut builder);
    append_trail_i_slice_with_rps(&mut builder, true, 1);
    append_trail_i_slice_with_rps(&mut builder, false, 1);
    let (_, result) = parse_second_slice(&mut builder, H265Nalu::TRAIL_R);
    assert_eq!(result, H265NaluResult::Ok);
}

/// The start of a TRAIL_R I slice with a predicted RPS, and its end. The RPS is
/// predicted from the one `delta_idx_minus1 + 1` before it, with a POC
/// difference of `-(abs_delta_rps_minus1 + 1)`.
fn append_slice_with_predicted_rps(
    builder: &mut H26xAnnexBBitstreamBuilder,
    first_slice: bool,
    delta_idx_minus1: u32,
    abs_delta_rps_minus1: u32,
) {
    builder.begin_nalu_h265(H265Nalu::TRAIL_R);
    builder.append_bool(first_slice); // first_slice_segment_in_pic_flag
    builder.append_ue(0); // slice_pic_parameter_set_id
    if !first_slice {
        builder.append_bits(1, 1); // slice_segment_address
    }
    builder.append_ue(SLICE_TYPE_I);
    builder.append_bits(8, 0); // slice_pic_order_cnt_lsb
    builder.append_bool(false); // short_term_ref_pic_set_sps_flag
    builder.append_bool(true); // inter_ref_pic_set_prediction_flag
    builder.append_ue(delta_idx_minus1);
    builder.append_bool(true); // delta_rps_sign = 1 (negative)
    builder.append_ue(abs_delta_rps_minus1);
    builder.append_bool(true); // used_by_curr_pic_flag[0]
    builder.append_bool(false); // used_by_curr_pic_flag[1]
    builder.append_bool(false); // use_delta_flag[1]
    builder.append_se(0); // slice_qp_delta
    builder.finish_nalu();
}

#[test]
fn rejects_mismatched_short_term_ref_pic_set_bit_length() {
    let mut builder = new_builder();
    build_sps_with_two_short_term_ref_pic_sets(&mut builder);
    build_packed_h265_pps(&mut builder, &H265PPS::default());
    // Both slices derive a POC difference of -211: -1 - 210 in 23 bits, and
    // -201 - 10 in 13 bits.
    append_slice_with_predicted_rps(&mut builder, true, 1, 209);
    append_slice_with_predicted_rps(&mut builder, false, 0, 9);
    let (st_rps_bits, result) = parse_second_slice(&mut builder, H265Nalu::TRAIL_R);
    assert_eq!(st_rps_bits, 23);
    assert_eq!(result, H265NaluResult::InvalidStream);
}

#[test]
fn rejects_non_first_slice_segment_without_prior_slice_header() {
    let mut builder = new_builder();
    build_sps_and_pps(&mut builder);
    append_second_slice(&mut builder, H265Nalu::IDR_W_RADL);
    builder.flush();
    let mut parser = H265Parser::new(&FeatureList::default());
    parser.set_stream(builder.data());
    parse_sps(&mut parser);
    parse_pps(&mut parser);
    let nalu = advance(&mut parser, H265Nalu::IDR_W_RADL);
    let mut shdr = H265SliceHeader::default();
    assert_eq!(
        parser.parse_slice_header(&nalu, &mut shdr, None),
        H265NaluResult::InvalidStream
    );
}
