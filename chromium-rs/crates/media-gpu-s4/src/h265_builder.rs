// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/h265_builder.h` and `media/gpu/h265_builder.cc`.
//!
//! The functions write the packed H.265 parameter sets and SEI messages into
//! an Annex B bitstream builder. A `CHECK` of the C++ is an `assert!`, and it
//! is noted in the function's `# Panics` section.

use media_parsers_s1::h265_nalu_parser::H265Nalu;
use media_parsers_s1::h26x_parser::{H26xSEIContentLightLevelInfo, H26xSEIMasteringDisplayInfo};
use media_parsers_s2::{H265ProfileTierLevel, H265PPS, H265SPS, H265VPS};
use remoting_base_s3::h26x_annex_b_bitstream_builder::H26xAnnexBBitstreamBuilder;

// SEI payload types (D.2.28 and D.2.35 of H.265).
const SEI_PAYLOAD_TYPE_MASTERING_DISPLAY_COLOUR_VOLUME: i32 = 137;
const SEI_PAYLOAD_TYPE_CONTENT_LIGHT_LEVEL_INFO: i32 = 144;

// SEI payload sizes in bytes.
const SEI_PAYLOAD_SIZE_MASTERING_DISPLAY_COLOUR_VOLUME: i32 = 24;
const SEI_PAYLOAD_SIZE_CONTENT_LIGHT_LEVEL_INFO: i32 = 4;

/// `general_profile_compatibility_flag[4]..[11]`: the range extension profiles.
const RANGE_EXTENSION_COMPATIBILITY_FLAGS: u32 = 0x0FF0_0000;
/// `general_profile_compatibility_flag[5]`, `[9]`, `[10]` and `[11]`: the
/// 12 and 14 bit profiles.
const K14_BIT_PROFILE_COMPATIBILITY_FLAGS: u32 = 0x0470_0000;

/// D.1.1 / 7.3.2.3.1 sei_message() header: writes the payload type and payload
/// size using the 0xFF continuation form (last byte < 0xFF).
fn build_packed_h265_sei_message_header(
    builder: &mut H26xAnnexBBitstreamBuilder,
    mut payload_type: i32,
    mut payload_size: i32,
) {
    while payload_type >= 0xFF {
        builder.append_bits(8, 0xFF);
        payload_type -= 0xFF;
    }
    builder.append_bits(8, payload_type as u64);
    while payload_size >= 0xFF {
        builder.append_bits(8, 0xFF);
        payload_size -= 0xFF;
    }
    builder.append_bits(8, payload_size as u64);
}

/// Writes `value` as an `n`-bit field, as `AppendBits` does with an `int`.
fn bits_of(value: i64) -> u64 {
    value as u64
}

/// Writes the profile, tier and level syntax (7.3.3).
///
/// # Panics
///
/// Panics if `max_num_sub_layers_minus1` is not zero (the C++ `CHECK_EQ`).
pub fn build_packed_h265_profile_tier_level(
    builder: &mut H26xAnnexBBitstreamBuilder,
    profile_tier_level: &H265ProfileTierLevel,
    profile_present_flag: bool,
    max_num_sub_layers_minus1: u8,
) {
    // 7.3.3 Profile, tier and level syntax
    if profile_present_flag {
        builder.append_bits(2, 0); // general_profile_space
        builder.append_bits(1, 0); // general_tier_flag
        builder.append_bits(
            5,
            bits_of(i64::from(profile_tier_level.general_profile_idc)),
        );
        builder.append_bits(
            32,
            u64::from(profile_tier_level.general_profile_compatibility_flags),
        );
        builder.append_bits_bool(1, profile_tier_level.general_progressive_source_flag);
        builder.append_bits_bool(1, profile_tier_level.general_interlaced_source_flag);
        builder.append_bits_bool(1, profile_tier_level.general_non_packed_constraint_flag);
        builder.append_bits_bool(1, profile_tier_level.general_frame_only_constraint_flag);

        // The 44 bits following the frame-only constraint flag carry the
        // general_constraint_indicator_flags when a range extension capable
        // profile is signalled (profile_idc >= 4, or one of the compatibility
        // flags for those profiles is set), and are reserved zeroes otherwise.
        if profile_tier_level.general_profile_idc >= 4
            || (profile_tier_level.general_profile_compatibility_flags
                & RANGE_EXTENSION_COMPATIBILITY_FLAGS)
                != 0
        {
            builder.append_bits_bool(1, profile_tier_level.general_max_12bit_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_max_10bit_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_max_8bit_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_max_422chroma_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_max_420chroma_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_max_monochrome_constraint_flag);
            builder.append_bits_bool(1, profile_tier_level.general_intra_constraint_flag);
            builder.append_bits_bool(
                1,
                profile_tier_level.general_one_picture_only_constraint_flag,
            );
            builder.append_bits_bool(1, profile_tier_level.general_lower_bit_rate_constraint_flag);

            // general_max_14bit_constraint_flag is only present for the 12/14
            // bit profiles (profile_idc 5, 9, 10, 11, H.265 7.3.3); the
            // remaining bits are reserved zeroes otherwise.
            let profile_idc = profile_tier_level.general_profile_idc;
            if profile_idc == 5
                || profile_idc == 9
                || profile_idc == 10
                || profile_idc == 11
                || (profile_tier_level.general_profile_compatibility_flags
                    & K14_BIT_PROFILE_COMPATIBILITY_FLAGS)
                    != 0
            {
                builder.append_bits_bool(1, profile_tier_level.general_max_14bit_constraint_flag);
                builder.append_bits(33, 0); // general_reserved_zero_33bits
            } else {
                builder.append_bits(34, 0); // general_reserved_zero_34bits
            }
        } else {
            // We are not using the encoder for still image encoding, so the
            // general_one_picture_only_constraint_flag should always be set to
            // 0. In that case simply appending 43 zero bits is fine.
            builder.append_bits(43, 0); // general_reserved_zero_43bits
        }
        builder.append_bits(1, 0); // general_inbld_flag
    }
    builder.append_bits(8, bits_of(i64::from(profile_tier_level.general_level_idc)));
    assert_eq!(max_num_sub_layers_minus1, 0);
}

/// Writes the video parameter set (7.3.2.1).
///
/// # Panics
///
/// Panics if `vps_num_layer_sets_minus1` is not zero (the C++ `CHECK_EQ`), or
/// if the profile tier level has more than zero sub-layers.
pub fn build_packed_h265_vps(builder: &mut H26xAnnexBBitstreamBuilder, vps: &H265VPS) {
    // 7.3.2.1 Video parameter set RBSP syntax
    builder.begin_nalu_h265(H265Nalu::VPS_NUT);
    builder.append_bits(4, bits_of(i64::from(vps.vps_video_parameter_set_id)));
    builder.append_bool(vps.vps_base_layer_internal_flag);
    builder.append_bool(vps.vps_base_layer_available_flag);
    builder.append_bits(6, bits_of(i64::from(vps.vps_max_layers_minus1)));
    builder.append_bits(3, bits_of(i64::from(vps.vps_max_sub_layers_minus1)));
    builder.append_bool(vps.vps_temporal_id_nesting_flag);
    builder.append_bits(16, 0xffff); // vps_reserved_0xffff_16bits
    build_packed_h265_profile_tier_level(
        builder,
        &vps.profile_tier_level,
        true,
        max_sub_layers_minus1_u8(vps.vps_max_sub_layers_minus1),
    );
    builder.append_bits(1, 0); // vps_sub_layer_ordering_info_present_flag
    {
        let i = sub_layer_index(vps.vps_max_sub_layers_minus1);
        builder.append_ue(vps.vps_max_dec_pic_buffering_minus1[i] as u32);
        builder.append_ue(vps.vps_max_num_reorder_pics[i] as u32);
        builder.append_ue(vps.vps_max_latency_increase_plus1[i] as u32);
    }
    builder.append_bits(6, bits_of(i64::from(vps.vps_max_layer_id)));
    assert_eq!(vps.vps_num_layer_sets_minus1, 0);
    builder.append_ue(vps.vps_num_layer_sets_minus1 as u32);
    builder.append_bits(1, 0); // vps_timing_info_present_flag
    builder.append_bits(1, 0); // vps_extension_flag
    builder.finish_nalu();
}

/// The `max_num_sub_layers_minus1` value as the `uint8_t` of the C++ call.
fn max_sub_layers_minus1_u8(value: i32) -> u8 {
    value as u8
}

/// The index of the highest sub-layer, `sps_max_sub_layers_minus1`.
///
/// # Panics
///
/// Panics if the value is outside the sub-layer arrays.
fn sub_layer_index(max_sub_layers_minus1: i32) -> usize {
    usize::try_from(max_sub_layers_minus1)
        .unwrap_or_else(|_| panic!("negative sub-layer index {max_sub_layers_minus1}"))
}

/// Writes the sequence parameter set (7.3.2.2.1).
///
/// # Panics
///
/// Panics if `scaling_list_enabled_flag` is set, if
/// `num_short_term_ref_pic_sets` is not zero, or if the profile tier level has
/// more than zero sub-layers (the C++ `CHECK`s).
pub fn build_packed_h265_sps(builder: &mut H26xAnnexBBitstreamBuilder, sps: &H265SPS) {
    // 7.3.2.2.1 General sequence parameter set RBSP syntax
    builder.begin_nalu_h265(H265Nalu::SPS_NUT);
    builder.append_bits(4, bits_of(i64::from(sps.sps_video_parameter_set_id)));
    builder.append_bits(3, bits_of(i64::from(sps.sps_max_sub_layers_minus1)));
    builder.append_bool(sps.sps_temporal_id_nesting_flag);
    build_packed_h265_profile_tier_level(
        builder,
        &sps.profile_tier_level,
        true,
        max_sub_layers_minus1_u8(sps.sps_max_sub_layers_minus1),
    );
    builder.append_ue(sps.sps_seq_parameter_set_id as u32);
    builder.append_ue(sps.chroma_format_idc as u32);
    if sps.chroma_format_idc == 3 {
        builder.append_bool(sps.separate_colour_plane_flag);
    }
    builder.append_ue(sps.pic_width_in_luma_samples as u32);
    builder.append_ue(sps.pic_height_in_luma_samples as u32);
    let conformance_window_flag = sps.conf_win_left_offset > 0
        || sps.conf_win_right_offset > 0
        || sps.conf_win_top_offset > 0
        || sps.conf_win_bottom_offset > 0;
    builder.append_bool(conformance_window_flag);
    if conformance_window_flag {
        builder.append_ue(sps.conf_win_left_offset as u32);
        builder.append_ue(sps.conf_win_right_offset as u32);
        builder.append_ue(sps.conf_win_top_offset as u32);
        builder.append_ue(sps.conf_win_bottom_offset as u32);
    }
    builder.append_ue(sps.bit_depth_luma_minus8 as u32);
    builder.append_ue(sps.bit_depth_chroma_minus8 as u32);
    builder.append_ue(sps.log2_max_pic_order_cnt_lsb_minus4 as u32);
    builder.append_bits(1, 0); // sps_sub_layer_ordering_info_present_flag
    {
        let i = sub_layer_index(sps.sps_max_sub_layers_minus1);
        builder.append_ue(sps.sps_max_dec_pic_buffering_minus1[i] as u32);
        builder.append_ue(sps.sps_max_num_reorder_pics[i] as u32);
        builder.append_ue(sps.sps_max_latency_increase_plus1[i]);
    }
    builder.append_ue(sps.log2_min_luma_coding_block_size_minus3 as u32);
    builder.append_ue(sps.log2_diff_max_min_luma_coding_block_size as u32);
    builder.append_ue(sps.log2_min_luma_transform_block_size_minus2 as u32);
    builder.append_ue(sps.log2_diff_max_min_luma_transform_block_size as u32);
    builder.append_ue(sps.max_transform_hierarchy_depth_inter as u32);
    builder.append_ue(sps.max_transform_hierarchy_depth_intra as u32);
    builder.append_bool(sps.scaling_list_enabled_flag);
    assert!(!sps.scaling_list_enabled_flag);
    builder.append_bool(sps.amp_enabled_flag);
    builder.append_bool(sps.sample_adaptive_offset_enabled_flag);
    builder.append_bool(sps.pcm_enabled_flag);
    if sps.pcm_enabled_flag {
        builder.append_bits(4, bits_of(i64::from(sps.pcm_sample_bit_depth_luma_minus1)));
        builder.append_bits(
            4,
            bits_of(i64::from(sps.pcm_sample_bit_depth_chroma_minus1)),
        );
        builder.append_ue(sps.log2_min_pcm_luma_coding_block_size_minus3 as u32);
        builder.append_ue(sps.log2_diff_max_min_pcm_luma_coding_block_size as u32);
        builder.append_bool(sps.pcm_loop_filter_disabled_flag);
    }
    builder.append_ue(sps.num_short_term_ref_pic_sets as u32);
    assert_eq!(sps.num_short_term_ref_pic_sets, 0);
    builder.append_bool(sps.long_term_ref_pics_present_flag);
    if sps.long_term_ref_pics_present_flag {
        builder.append_ue(sps.num_long_term_ref_pics_sps as u32);
        for i in 0..usize::try_from(sps.num_long_term_ref_pics_sps).unwrap_or(0) {
            builder.append_bits(
                (sps.log2_max_pic_order_cnt_lsb_minus4 + 4) as usize,
                bits_of(i64::from(sps.lt_ref_pic_poc_lsb_sps[i])),
            );
            builder.append_bool(sps.used_by_curr_pic_lt_sps_flag[i]);
        }
    }
    builder.append_bool(sps.sps_temporal_mvp_enabled_flag);
    builder.append_bool(sps.strong_intra_smoothing_enabled_flag);
    builder.append_bool(sps.vui_parameters_present_flag);
    // The VEA sets vui_parameters_present_flag & colour_description_present_flag
    // to true whenever it has a specified colour space to signal (SDR Rec.601/709
    // as well as HDR BT.2020 PQ/HLG for the main10 profile).
    if sps.vui_parameters_present_flag && sps.vui_parameters.colour_description_present_flag {
        // E.2.1 VUI parameters syntax
        builder.append_bits(1, 0); // aspect_ratio_info_present_flag
        builder.append_bits(1, 0); // overscan_info_present_flag
        builder.append_bits(1, 1); // video_signal_type_present_flag
        builder.append_bits(3, 5); // video_format = Unspecified.
        builder.append_bool(sps.vui_parameters.video_full_range_flag);
        builder.append_bits(1, 1); // colour_description_present_flag
        builder.append_bits(8, bits_of(i64::from(sps.vui_parameters.colour_primaries)));
        builder.append_bits(
            8,
            bits_of(i64::from(sps.vui_parameters.transfer_characteristics)),
        );
        builder.append_bits(8, bits_of(i64::from(sps.vui_parameters.matrix_coeffs)));
        builder.append_bits(1, 0); // chroma_loc_info_present_flag
        builder.append_bits(1, 0); // neutral_chroma_indication_flag
        builder.append_bits(1, 0); // field_seq_flag
        builder.append_bits(1, 0); // frame_field_info_present_flag
        builder.append_bits(1, 0); // default_display_window_flag
        builder.append_bits(1, 0); // vui_timing_info_present_flag
        builder.append_bits(1, 0); // bitstream_restriction_flag
    }

    // sps_range_extension() lives inside sps_extension_data() (7.3.2.2.2), so a
    // range extension payload without sps_extension_present_flag would desync
    // conformant parsers. Infer the present flag from the range extension flag.
    let sps_extension_present_flag = sps.sps_extension_present_flag || sps.sps_range_extension_flag;
    builder.append_bool(sps_extension_present_flag);
    if sps_extension_present_flag {
        builder.append_bool(sps.sps_range_extension_flag);
        builder.append_bits(1, 0); // sps_multilayer_extension_flag
        builder.append_bits(1, 0); // sps_3d_extension_flag
        builder.append_bits(1, 0); // sps_scc_extension_flag
        builder.append_bits(4, 0); // sps_extension_4bits
    }
    if sps.sps_range_extension_flag {
        // 7.3.2.2.2 Sequence parameter set range extension syntax
        builder.append_bool(sps.transform_skip_rotation_enabled_flag);
        builder.append_bool(sps.transform_skip_context_enabled_flag);
        builder.append_bool(sps.implicit_rdpcm_enabled_flag);
        builder.append_bool(sps.explicit_rdpcm_enabled_flag);
        builder.append_bool(sps.extended_precision_processing_flag);
        builder.append_bool(sps.intra_smoothing_disabled_flag);
        builder.append_bool(sps.high_precision_offsets_enabled_flag);
        builder.append_bool(sps.persistent_rice_adaptation_enabled_flag);
        builder.append_bool(sps.cabac_bypass_alignment_enabled_flag);
    }
    builder.finish_nalu();
}

/// Writes the picture parameter set (7.3.2.3.1).
///
/// # Panics
///
/// Panics if `pps_scaling_list_data_present_flag` is set (the C++ `CHECK`).
pub fn build_packed_h265_pps(builder: &mut H26xAnnexBBitstreamBuilder, pps: &H265PPS) {
    // 7.3.2.3.1 General picture parameter set RBSP syntax
    builder.begin_nalu_h265(H265Nalu::PPS_NUT);
    builder.append_ue(pps.pps_pic_parameter_set_id as u32);
    builder.append_ue(pps.pps_seq_parameter_set_id as u32);
    builder.append_bool(pps.dependent_slice_segments_enabled_flag);
    builder.append_bool(pps.output_flag_present_flag);
    builder.append_bits(3, bits_of(i64::from(pps.num_extra_slice_header_bits)));
    builder.append_bool(pps.sign_data_hiding_enabled_flag);
    builder.append_bool(pps.cabac_init_present_flag);
    builder.append_ue(pps.num_ref_idx_l0_default_active_minus1 as u32);
    builder.append_ue(pps.num_ref_idx_l1_default_active_minus1 as u32);
    builder.append_se(pps.init_qp_minus26);
    builder.append_bool(pps.constrained_intra_pred_flag);
    builder.append_bool(pps.transform_skip_enabled_flag);
    builder.append_bool(pps.cu_qp_delta_enabled_flag);
    if pps.cu_qp_delta_enabled_flag {
        builder.append_ue(pps.diff_cu_qp_delta_depth as u32);
    }
    builder.append_se(pps.pps_cb_qp_offset);
    builder.append_se(pps.pps_cr_qp_offset);
    builder.append_bool(pps.pps_slice_chroma_qp_offsets_present_flag);
    builder.append_bool(pps.weighted_pred_flag);
    builder.append_bool(pps.weighted_bipred_flag);
    builder.append_bool(pps.transquant_bypass_enabled_flag);
    builder.append_bool(pps.tiles_enabled_flag);
    builder.append_bool(pps.entropy_coding_sync_enabled_flag);
    if pps.tiles_enabled_flag {
        builder.append_ue(pps.num_tile_columns_minus1 as u32);
        builder.append_ue(pps.num_tile_rows_minus1 as u32);
        builder.append_bool(pps.uniform_spacing_flag);
        if !pps.uniform_spacing_flag {
            for i in 0..usize::try_from(pps.num_tile_columns_minus1).unwrap_or(0) {
                builder.append_ue(pps.column_width_minus1[i] as u32);
            }
            for i in 0..usize::try_from(pps.num_tile_rows_minus1).unwrap_or(0) {
                builder.append_ue(pps.row_height_minus1[i] as u32);
            }
        }
        builder.append_bool(pps.loop_filter_across_tiles_enabled_flag);
    }
    builder.append_bool(pps.pps_loop_filter_across_slices_enabled_flag);
    builder.append_bool(pps.deblocking_filter_control_present_flag);
    if pps.deblocking_filter_control_present_flag {
        builder.append_bool(pps.deblocking_filter_override_enabled_flag);
        builder.append_bool(pps.pps_deblocking_filter_disabled_flag);
        if !pps.pps_deblocking_filter_disabled_flag {
            builder.append_se(pps.pps_beta_offset_div2);
            builder.append_se(pps.pps_tc_offset_div2);
        }
    }
    builder.append_bool(pps.pps_scaling_list_data_present_flag);
    assert!(!pps.pps_scaling_list_data_present_flag);
    builder.append_bool(pps.lists_modification_present_flag);
    builder.append_ue(pps.log2_parallel_merge_level_minus2 as u32);
    builder.append_bool(pps.slice_segment_header_extension_present_flag);

    // pps_range_extension() lives inside pps_extension_data() (7.3.2.3.1), so
    // a range extension payload without pps_extension_present_flag would
    // desync conformant parsers. Infer the present flag from the range
    // extension flag.
    let pps_extension_present_flag = pps.pps_extension_present_flag || pps.pps_range_extension_flag;
    builder.append_bool(pps_extension_present_flag);
    if pps_extension_present_flag {
        builder.append_bool(pps.pps_range_extension_flag);
        builder.append_bits(1, 0); // pps_multilayer_extension_flag
        builder.append_bits(1, 0); // pps_3d_extension_flag
        builder.append_bits(1, 0); // pps_scc_extension_flag
        builder.append_bits(4, 0); // pps_extension_4bits
    }
    if pps.pps_range_extension_flag {
        // 7.3.2.3.1 Picture parameter set range extension syntax
        if pps.transform_skip_enabled_flag {
            builder.append_ue(pps.log2_max_transform_skip_block_size_minus2 as u32);
        }
        builder.append_bool(pps.cross_component_prediction_enabled_flag);
        builder.append_bool(pps.chroma_qp_offset_list_enabled_flag);
        if pps.chroma_qp_offset_list_enabled_flag {
            builder.append_ue(pps.diff_cu_chroma_qp_offset_depth as u32);
            builder.append_ue(pps.chroma_qp_offset_list_len_minus1 as u32);
            for i in 0..=usize::try_from(pps.chroma_qp_offset_list_len_minus1).unwrap_or(0) {
                builder.append_se(pps.cb_qp_offset_list[i]);
                builder.append_se(pps.cr_qp_offset_list[i]);
            }
        }
        builder.append_ue(pps.log2_sao_offset_scale_luma as u32);
        builder.append_ue(pps.log2_sao_offset_scale_chroma as u32);
    }
    builder.finish_nalu();
}

/// Builds a prefix SEI NALU carrying the HDR static metadata messages, i.e. the
/// mastering display colour volume (payload type 137) and content light level
/// information (payload type 144). Only the messages that are present are
/// emitted; if both are absent, nothing is appended.
pub fn build_packed_h265_sei(
    builder: &mut H26xAnnexBBitstreamBuilder,
    mastering_display: Option<&H26xSEIMasteringDisplayInfo>,
    content_light_level: Option<&H26xSEIContentLightLevelInfo>,
) {
    if mastering_display.is_none() && content_light_level.is_none() {
        return;
    }

    builder.begin_nalu_h265(H265Nalu::PREFIX_SEI_NUT);

    if let Some(mastering_display) = mastering_display {
        // D.2.28 Mastering display colour volume SEI message syntax.
        build_packed_h265_sei_message_header(
            builder,
            SEI_PAYLOAD_TYPE_MASTERING_DISPLAY_COLOUR_VOLUME,
            SEI_PAYLOAD_SIZE_MASTERING_DISPLAY_COLOUR_VOLUME,
        );
        for primary in &mastering_display.display_primaries {
            builder.append_bits(16, u64::from(primary[0])); // display_primaries_x[c]
            builder.append_bits(16, u64::from(primary[1])); // display_primaries_y[c]
        }
        builder.append_bits(16, u64::from(mastering_display.white_points[0]));
        builder.append_bits(16, u64::from(mastering_display.white_points[1]));
        builder.append_bits(32, u64::from(mastering_display.max_luminance));
        builder.append_bits(32, u64::from(mastering_display.min_luminance));
    }

    if let Some(content_light_level) = content_light_level {
        // D.2.35 Content light level information SEI message syntax.
        build_packed_h265_sei_message_header(
            builder,
            SEI_PAYLOAD_TYPE_CONTENT_LIGHT_LEVEL_INFO,
            SEI_PAYLOAD_SIZE_CONTENT_LIGHT_LEVEL_INFO,
        );
        builder.append_bits(16, u64::from(content_light_level.max_content_light_level));
        builder.append_bits(
            16,
            u64::from(content_light_level.max_picture_average_light_level),
        );
    }

    builder.finish_nalu();
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluResult};
    use media_parsers_s1::h26x_parser::H26xSEIMasteringDisplayInfo;
    use media_parsers_s2::{H265Parser, H265SEIMessage, H265PPS, H265SEI, H265SPS};

    use super::*;

    /// The SPS fields that all the VUI and PTL tests share.
    fn make_base_sps() -> H265SPS {
        let mut sps = H265SPS {
            sps_video_parameter_set_id: 0,
            sps_max_sub_layers_minus1: 0,
            sps_temporal_id_nesting_flag: true,
            sps_seq_parameter_set_id: 0,
            chroma_format_idc: 1,
            log2_max_pic_order_cnt_lsb_minus4: 4,
            log2_min_luma_coding_block_size_minus3: 0,
            log2_diff_max_min_luma_coding_block_size: 3,
            log2_min_luma_transform_block_size_minus2: 0,
            log2_diff_max_min_luma_transform_block_size: 3,
            amp_enabled_flag: true,
            sample_adaptive_offset_enabled_flag: true,
            sps_temporal_mvp_enabled_flag: true,
            strong_intra_smoothing_enabled_flag: true,
            ..H265SPS::default()
        };
        sps.sps_max_dec_pic_buffering_minus1[0] = 1;
        sps
    }

    fn set_common_ptl(sps: &mut H265SPS, profile_idc: i32, compat: u32, level_idc: i32) {
        let ptl = &mut sps.profile_tier_level;
        ptl.general_profile_idc = profile_idc;
        ptl.general_profile_compatibility_flags = compat;
        ptl.general_progressive_source_flag = true;
        ptl.general_non_packed_constraint_flag = true;
        ptl.general_frame_only_constraint_flag = true;
        ptl.general_level_idc = level_idc;
    }

    /// Parses the first NAL unit of `stream`, which must be an SPS, and
    /// returns the SPS.
    fn parse_sps_from(stream: &[u8], features: &FeatureList) -> H265SPS {
        let mut parser = H265Parser::new(features);
        parser.set_stream(stream);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::SPS_NUT);
        let mut sps_id = 0;
        assert_eq!(parser.parse_sps(&mut sps_id), H265NaluResult::Ok);
        parser.get_sps(sps_id).cloned().unwrap()
    }

    #[test]
    fn build_vui_parameters_in_sps() {
        let mut sps = make_base_sps();
        set_common_ptl(&mut sps, 1, 0x4000_0000, 120);
        sps.profile_tier_level.general_interlaced_source_flag = false;
        sps.pic_width_in_luma_samples = 1920;
        sps.pic_height_in_luma_samples = 1080;
        sps.bit_depth_luma_minus8 = 0;
        sps.bit_depth_chroma_minus8 = 0;
        sps.sps_max_num_reorder_pics[0] = 0;
        sps.sps_max_latency_increase_plus1[0] = 0;
        sps.max_transform_hierarchy_depth_inter = 0;
        sps.max_transform_hierarchy_depth_intra = 0;
        sps.scaling_list_enabled_flag = false;
        sps.pcm_enabled_flag = false;
        sps.num_short_term_ref_pic_sets = 0;
        sps.long_term_ref_pics_present_flag = false;
        // Set VUI parameters.
        sps.vui_parameters_present_flag = true;
        sps.vui_parameters.colour_description_present_flag = true;
        sps.vui_parameters.video_full_range_flag = false;
        sps.vui_parameters.colour_primaries = 1; // Rec.709
        sps.vui_parameters.transfer_characteristics = 1; // Rec.709
        sps.vui_parameters.matrix_coeffs = 1; // Rec.709

        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, &sps);
        builder.flush();

        let features = FeatureList::default();
        let parsed = parse_sps_from(builder.data(), &features);
        assert!(parsed.vui_parameters_present_flag);
        assert!(parsed.vui_parameters.colour_description_present_flag);
        assert_eq!(
            sps.vui_parameters.video_full_range_flag,
            parsed.vui_parameters.video_full_range_flag
        );
        assert_eq!(
            sps.vui_parameters.colour_primaries,
            parsed.vui_parameters.colour_primaries
        );
        assert_eq!(
            sps.vui_parameters.transfer_characteristics,
            parsed.vui_parameters.transfer_characteristics
        );
        assert_eq!(
            sps.vui_parameters.matrix_coeffs,
            parsed.vui_parameters.matrix_coeffs
        );
        assert_eq!(
            sps.pic_width_in_luma_samples,
            parsed.pic_width_in_luma_samples
        );
        assert_eq!(
            sps.pic_height_in_luma_samples,
            parsed.pic_height_in_luma_samples
        );
        assert_eq!(sps.chroma_format_idc, parsed.chroma_format_idc);
    }

    #[test]
    fn build_sps_without_vui_parameters() {
        let mut sps = make_base_sps();
        set_common_ptl(&mut sps, 1, 0x4000_0000, 120);
        sps.profile_tier_level.general_interlaced_source_flag = false;
        sps.pic_width_in_luma_samples = 1280;
        sps.pic_height_in_luma_samples = 720;
        sps.sps_max_num_reorder_pics[0] = 0;
        sps.sps_max_latency_increase_plus1[0] = 0;
        sps.pcm_enabled_flag = false;
        sps.vui_parameters_present_flag = false;

        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, &sps);
        builder.flush();

        let features = FeatureList::default();
        let parsed = parse_sps_from(builder.data(), &features);
        assert!(!parsed.vui_parameters_present_flag);
        assert_eq!(
            sps.pic_width_in_luma_samples,
            parsed.pic_width_in_luma_samples
        );
        assert_eq!(
            sps.pic_height_in_luma_samples,
            parsed.pic_height_in_luma_samples
        );
        assert_eq!(sps.chroma_format_idc, parsed.chroma_format_idc);
    }

    #[test]
    fn build_hdr_static_metadata_sei() {
        let mdcv = H26xSEIMasteringDisplayInfo {
            display_primaries: [[13250, 34500], [7500, 3000], [34000, 16000]],
            white_points: [15635, 16450],
            max_luminance: 10_000_000,
            // Contains a 0x000001 sequence, exercising emulation prevention.
            min_luminance: 500,
        };
        let clli = H26xSEIContentLightLevelInfo {
            max_content_light_level: 1000,
            max_picture_average_light_level: 400,
        };

        let mut builder = H26xAnnexBBitstreamBuilder::new(true);
        build_packed_h265_sei(&mut builder, Some(&mdcv), Some(&clli));
        builder.flush();

        let features = FeatureList::default();
        let mut parser = H265Parser::new(&features);
        parser.set_stream(builder.data());
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::PREFIX_SEI_NUT);

        let mut sei = H265SEI::default();
        assert_eq!(parser.parse_sei(&mut sei), H265NaluResult::Ok);
        let mut found_mdcv = false;
        let mut found_clli = false;
        for msg in &sei.msgs {
            match msg {
                H265SEIMessage::MasteringDisplayInfo(info) => {
                    found_mdcv = true;
                    assert_eq!(info.display_primaries, mdcv.display_primaries);
                    assert_eq!(info.white_points, mdcv.white_points);
                    assert_eq!(info.max_luminance, mdcv.max_luminance);
                    assert_eq!(info.min_luminance, mdcv.min_luminance);
                }
                H265SEIMessage::ContentLightLevelInfo(info) => {
                    found_clli = true;
                    assert_eq!(info.max_content_light_level, clli.max_content_light_level);
                    assert_eq!(
                        info.max_picture_average_light_level,
                        clli.max_picture_average_light_level
                    );
                }
                _ => {}
            }
        }
        assert!(found_mdcv);
        assert!(found_clli);
    }

    #[test]
    fn build_range_extension_profile_tier_level() {
        // Main 4:4:4 10 profile: profile_idc 4 with the compatibility flag for
        // the range extensions profile set, and the constraint indicator flags
        // from H.265 Table A.4 signalling 10 bit 4:4:4 support.
        let mut sps = H265SPS {
            sps_video_parameter_set_id: 0,
            sps_max_sub_layers_minus1: 0,
            sps_temporal_id_nesting_flag: true,
            sps_seq_parameter_set_id: 0,
            chroma_format_idc: 3,
            pic_width_in_luma_samples: 1920,
            pic_height_in_luma_samples: 1080,
            bit_depth_luma_minus8: 2,
            bit_depth_chroma_minus8: 2,
            log2_max_pic_order_cnt_lsb_minus4: 4,
            log2_diff_max_min_luma_coding_block_size: 3,
            log2_diff_max_min_luma_transform_block_size: 3,
            ..H265SPS::default()
        };
        sps.sps_max_dec_pic_buffering_minus1[0] = 1;
        set_common_ptl(&mut sps, 4, 0x0800_0000, 120);
        sps.profile_tier_level.general_interlaced_source_flag = false;
        sps.profile_tier_level.general_max_12bit_constraint_flag = false;
        sps.profile_tier_level.general_max_10bit_constraint_flag = true;
        sps.profile_tier_level.general_max_8bit_constraint_flag = false;
        sps.profile_tier_level.general_max_422chroma_constraint_flag = false;
        sps.profile_tier_level.general_max_420chroma_constraint_flag = false;
        sps.profile_tier_level
            .general_max_monochrome_constraint_flag = false;
        sps.profile_tier_level.general_intra_constraint_flag = false;
        sps.profile_tier_level
            .general_one_picture_only_constraint_flag = false;
        sps.profile_tier_level
            .general_lower_bit_rate_constraint_flag = true;
        sps.profile_tier_level.general_max_14bit_constraint_flag = false;

        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, &sps);
        builder.flush();

        let features = FeatureList::default();
        let parsed = parse_sps_from(builder.data(), &features);
        assert_eq!(sps.chroma_format_idc, parsed.chroma_format_idc);
        let parsed_ptl = &parsed.profile_tier_level;
        let ptl = &sps.profile_tier_level;
        assert_eq!(ptl.general_profile_idc, parsed_ptl.general_profile_idc);
        assert_eq!(
            ptl.general_profile_compatibility_flags,
            parsed_ptl.general_profile_compatibility_flags
        );
        assert_eq!(
            ptl.general_max_12bit_constraint_flag,
            parsed_ptl.general_max_12bit_constraint_flag
        );
        assert_eq!(
            ptl.general_max_10bit_constraint_flag,
            parsed_ptl.general_max_10bit_constraint_flag
        );
        assert_eq!(
            ptl.general_max_8bit_constraint_flag,
            parsed_ptl.general_max_8bit_constraint_flag
        );
        assert_eq!(
            ptl.general_max_422chroma_constraint_flag,
            parsed_ptl.general_max_422chroma_constraint_flag
        );
        assert_eq!(
            ptl.general_max_420chroma_constraint_flag,
            parsed_ptl.general_max_420chroma_constraint_flag
        );
        assert_eq!(
            ptl.general_max_monochrome_constraint_flag,
            parsed_ptl.general_max_monochrome_constraint_flag
        );
        assert_eq!(
            ptl.general_intra_constraint_flag,
            parsed_ptl.general_intra_constraint_flag
        );
        assert_eq!(
            ptl.general_one_picture_only_constraint_flag,
            parsed_ptl.general_one_picture_only_constraint_flag
        );
        assert_eq!(
            ptl.general_lower_bit_rate_constraint_flag,
            parsed_ptl.general_lower_bit_rate_constraint_flag
        );
        assert_eq!(
            ptl.general_max_14bit_constraint_flag,
            parsed_ptl.general_max_14bit_constraint_flag
        );
    }

    /// The 4:4:4 10 bit SPS with the `sps_range_extension()` flags of the
    /// C++ range tests.
    fn make_range_extension_sps(sps_extension_present_flag: bool) -> H265SPS {
        let mut sps = H265SPS {
            sps_video_parameter_set_id: 0,
            sps_max_sub_layers_minus1: 0,
            sps_temporal_id_nesting_flag: true,
            sps_seq_parameter_set_id: 0,
            chroma_format_idc: 3,
            pic_width_in_luma_samples: 1920,
            pic_height_in_luma_samples: 1080,
            bit_depth_luma_minus8: 2,
            bit_depth_chroma_minus8: 2,
            log2_max_pic_order_cnt_lsb_minus4: 4,
            log2_diff_max_min_luma_coding_block_size: 3,
            log2_diff_max_min_luma_transform_block_size: 3,
            sps_extension_present_flag,
            sps_range_extension_flag: true,
            transform_skip_rotation_enabled_flag: true,
            transform_skip_context_enabled_flag: false,
            implicit_rdpcm_enabled_flag: true,
            explicit_rdpcm_enabled_flag: false,
            extended_precision_processing_flag: false,
            intra_smoothing_disabled_flag: true,
            high_precision_offsets_enabled_flag: false,
            persistent_rice_adaptation_enabled_flag: true,
            cabac_bypass_alignment_enabled_flag: false,
            ..H265SPS::default()
        };
        set_common_ptl(&mut sps, 4, 0x0800_0000, 120);
        sps.profile_tier_level.general_max_10bit_constraint_flag = true;
        sps.profile_tier_level
            .general_lower_bit_rate_constraint_flag = true;
        sps.sps_max_dec_pic_buffering_minus1[0] = 1;
        sps
    }

    fn assert_sps_range_extension_round_trip(sps: &H265SPS, parsed: &H265SPS) {
        assert!(parsed.sps_range_extension_flag);
        assert_eq!(
            sps.transform_skip_rotation_enabled_flag,
            parsed.transform_skip_rotation_enabled_flag
        );
        assert_eq!(
            sps.transform_skip_context_enabled_flag,
            parsed.transform_skip_context_enabled_flag
        );
        assert_eq!(
            sps.implicit_rdpcm_enabled_flag,
            parsed.implicit_rdpcm_enabled_flag
        );
        assert_eq!(
            sps.explicit_rdpcm_enabled_flag,
            parsed.explicit_rdpcm_enabled_flag
        );
        assert_eq!(
            sps.extended_precision_processing_flag,
            parsed.extended_precision_processing_flag
        );
        assert_eq!(
            sps.intra_smoothing_disabled_flag,
            parsed.intra_smoothing_disabled_flag
        );
        assert_eq!(
            sps.high_precision_offsets_enabled_flag,
            parsed.high_precision_offsets_enabled_flag
        );
        assert_eq!(
            sps.persistent_rice_adaptation_enabled_flag,
            parsed.persistent_rice_adaptation_enabled_flag
        );
        assert_eq!(
            sps.cabac_bypass_alignment_enabled_flag,
            parsed.cabac_bypass_alignment_enabled_flag
        );
    }

    #[test]
    fn build_sps_range_extension() {
        let mut sps = make_range_extension_sps(false);
        sps.sps_extension_present_flag = true;

        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, &sps);
        builder.flush();

        let features = FeatureList::default();
        let parsed = parse_sps_from(builder.data(), &features);
        assert_sps_range_extension_round_trip(&sps, &parsed);
    }

    #[test]
    fn build_sps_range_extension_infers_extension_present_flag() {
        // When sps_range_extension_flag is set, the builder infers the
        // sps_extension_present_flag to true internally.
        let sps = make_range_extension_sps(false);

        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, &sps);
        builder.flush();

        let features = FeatureList::default();
        let parsed = parse_sps_from(builder.data(), &features);
        // The range extension payload must be preceded by a set
        // sps_extension_present_flag, so the whole extension round-trips.
        assert!(parsed.sps_extension_present_flag);
        assert_sps_range_extension_round_trip(&sps, &parsed);
    }

    /// The 12 bit 4:4:4 SPS of the PPS range extension tests.
    fn make_pps_range_extension_sps() -> H265SPS {
        let mut sps = H265SPS {
            sps_temporal_id_nesting_flag: true,
            chroma_format_idc: 3,
            pic_width_in_luma_samples: 1920,
            pic_height_in_luma_samples: 1080,
            bit_depth_luma_minus8: 4,
            bit_depth_chroma_minus8: 4,
            log2_max_pic_order_cnt_lsb_minus4: 4,
            log2_diff_max_min_luma_coding_block_size: 3,
            log2_diff_max_min_luma_transform_block_size: 3,
            ..H265SPS::default()
        };
        set_common_ptl(&mut sps, 4, 0x0800_0000, 120);
        sps.profile_tier_level.general_max_12bit_constraint_flag = true;
        sps.profile_tier_level
            .general_lower_bit_rate_constraint_flag = true;
        sps.sps_max_dec_pic_buffering_minus1[0] = 1;
        sps
    }

    fn make_pps_range_extension(pps_extension_present_flag: bool) -> H265PPS {
        let mut pps = H265PPS {
            pps_pic_parameter_set_id: 0,
            pps_seq_parameter_set_id: 0,
            transform_skip_enabled_flag: true,
            pps_extension_present_flag,
            pps_range_extension_flag: true,
            log2_max_transform_skip_block_size_minus2: 2,
            chroma_qp_offset_list_enabled_flag: true,
            diff_cu_chroma_qp_offset_depth: 1,
            chroma_qp_offset_list_len_minus1: 1,
            log2_sao_offset_scale_luma: 1,
            log2_sao_offset_scale_chroma: 2,
            ..H265PPS::default()
        };
        pps.cb_qp_offset_list[0] = -5;
        pps.cr_qp_offset_list[0] = 7;
        pps.cb_qp_offset_list[1] = 12;
        pps.cr_qp_offset_list[1] = -12;
        pps
    }

    fn assert_pps_range_extension_round_trip(pps: &H265PPS, parsed: &H265PPS) {
        assert!(parsed.pps_range_extension_flag);
        assert_eq!(
            pps.log2_max_transform_skip_block_size_minus2,
            parsed.log2_max_transform_skip_block_size_minus2
        );
        assert!(parsed.chroma_qp_offset_list_enabled_flag);
        assert_eq!(
            pps.diff_cu_chroma_qp_offset_depth,
            parsed.diff_cu_chroma_qp_offset_depth
        );
        assert_eq!(
            pps.chroma_qp_offset_list_len_minus1,
            parsed.chroma_qp_offset_list_len_minus1
        );
        assert_eq!(pps.cb_qp_offset_list[0], parsed.cb_qp_offset_list[0]);
        assert_eq!(pps.cr_qp_offset_list[0], parsed.cr_qp_offset_list[0]);
        assert_eq!(pps.cb_qp_offset_list[1], parsed.cb_qp_offset_list[1]);
        assert_eq!(pps.cr_qp_offset_list[1], parsed.cr_qp_offset_list[1]);
        assert_eq!(
            pps.log2_sao_offset_scale_luma,
            parsed.log2_sao_offset_scale_luma
        );
        assert_eq!(
            pps.log2_sao_offset_scale_chroma,
            parsed.log2_sao_offset_scale_chroma
        );
    }

    /// Builds the SPS and the PPS, and parses both back.
    fn round_trip_sps_and_pps(sps: &H265SPS, pps: &H265PPS) -> (H265SPS, H265PPS) {
        let mut builder = H26xAnnexBBitstreamBuilder::new(false);
        build_packed_h265_sps(&mut builder, sps);
        build_packed_h265_pps(&mut builder, pps);
        builder.flush();

        let features = FeatureList::default();
        let mut parser = H265Parser::new(&features);
        parser.set_stream(builder.data());
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::SPS_NUT);
        let mut sps_id = 0;
        assert_eq!(parser.parse_sps(&mut sps_id), H265NaluResult::Ok);
        let parsed_sps = parser.get_sps(sps_id).cloned().unwrap();

        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::PPS_NUT);
        let mut pps_id = 0;
        assert_eq!(parser.parse_pps(&nalu, &mut pps_id), H265NaluResult::Ok);
        let parsed_pps = parser.get_pps(pps_id).cloned().unwrap();
        (parsed_sps, parsed_pps)
    }

    #[test]
    fn build_pps_range_extension() {
        let sps = make_pps_range_extension_sps();
        let pps = make_pps_range_extension(true);
        let (_, parsed) = round_trip_sps_and_pps(&sps, &pps);
        assert_pps_range_extension_round_trip(&pps, &parsed);
    }

    #[test]
    fn build_pps_range_extension_infers_extension_present_flag() {
        // When pps_range_extension_flag is set, the builder infers the
        // pps_extension_present_flag to true internally.
        let sps = make_pps_range_extension_sps();
        let pps = make_pps_range_extension(false);
        let (_, parsed) = round_trip_sps_and_pps(&sps, &pps);
        // The range extension payload must be preceded by a set
        // pps_extension_present_flag, so the whole extension round-trips.
        assert!(parsed.pps_extension_present_flag);
        assert_pps_range_extension_round_trip(&pps, &parsed);
    }
}
