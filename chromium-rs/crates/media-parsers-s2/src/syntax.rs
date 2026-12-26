// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The syntax structures of H.265 that `H265Parser` parses inside a VPS, SPS,
//! PPS or slice header: profile, tier and level, scaling lists, short-term
//! reference picture sets, VUI and HRD parameters, reference picture list
//! modifications and prediction weight tables.
//!
//! These are the private `H265Parser` methods of `h265_parser.cc`. They are
//! free functions here, so that they can use the bit reader while the parser
//! keeps its parameter sets borrowed.

use h264_parser::H264BitReader;
use media_parsers_s1::h265_nalu_parser::H265NaluResult;
use media_parsers_s1::{
    read_bits_or_return, read_bool_or_return, read_se_or_return, skip_bits_or_return,
    true_or_return,
};

use crate::types::{
    H265PredWeightTable, H265RefPicListsModifications, H265ScalingListData, H265SliceHeader,
    H265StRefPicSet, H265VUIParameters, H265SPS, MAX_REF_IDX_ACTIVE, MAX_SHORT_TERM_REF_PIC_SETS,
    MAX_SUB_LAYERS, NUM_SCALING_LIST_MATRICES, SCALING_LIST_SIZE_ID1_TO_3_COUNT,
};

/// `kDefaultScalingListSize1To3Matrix0To2`: Table 7-6, for matrixId 0 to 2.
const DEFAULT_SCALING_LIST_SIZE_1_TO_3_MATRIX_0_TO_2: [u8; SCALING_LIST_SIZE_ID1_TO_3_COUNT] = [
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 17, 16, 17, 16, 17, 18, 17, 18, 18, 17, 18, 21, 19, 20,
    21, 20, 19, 21, 24, 22, 22, 24, 24, 22, 22, 24, 25, 25, 27, 30, 27, 25, 25, 29, 31, 35, 35, 31,
    29, 36, 41, 44, 41, 36, 47, 54, 54, 47, 65, 70, 65, 88, 88, 115,
];

/// `kDefaultScalingListSize1To3Matrix3To5`: Table 7-6, for matrixId 3 to 5.
const DEFAULT_SCALING_LIST_SIZE_1_TO_3_MATRIX_3_TO_5: [u8; SCALING_LIST_SIZE_ID1_TO_3_COUNT] = [
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 17, 17, 17, 17, 17, 18, 18, 18, 18, 18, 18, 20, 20, 20,
    20, 20, 20, 20, 24, 24, 24, 24, 24, 24, 24, 24, 25, 25, 25, 25, 25, 25, 25, 28, 28, 28, 28, 28,
    28, 33, 33, 33, 33, 33, 41, 41, 41, 41, 54, 54, 54, 71, 71, 91,
];

/// `kTableSarWidth`: Table E-1, the sample aspect ratio indicator.
const TABLE_SAR_WIDTH: [i32; 17] = [
    0, 1, 12, 10, 16, 40, 24, 20, 32, 80, 18, 15, 64, 160, 4, 3, 2,
];
/// `kTableSarHeight`: Table E-1, the sample aspect ratio indicator.
const TABLE_SAR_HEIGHT: [i32; 17] = [
    0, 1, 11, 11, 11, 33, 11, 11, 11, 33, 11, 11, 33, 99, 3, 2, 1,
];

/// `std::bit_width` of a `uint32_t`: the number of bits that `x` needs.
pub(crate) fn bit_width(x: u32) -> usize {
    (u32::BITS - x.leading_zeros()) as usize
}

/// `FillInDefaultScalingListData`.
pub(crate) fn fill_in_default_scaling_list_data(
    scaling_list_data: &mut H265ScalingListData,
    size_id: usize,
    matrix_id: usize,
) {
    if size_id == 0 {
        scaling_list_data.scaling_list_4x4[matrix_id]
            .fill(crate::types::DEFAULT_SCALING_LIST_SIZE0_VALUES);
        return;
    }

    let src = if matrix_id < 3 {
        &DEFAULT_SCALING_LIST_SIZE_1_TO_3_MATRIX_0_TO_2
    } else {
        &DEFAULT_SCALING_LIST_SIZE_1_TO_3_MATRIX_3_TO_5
    };
    match size_id {
        1 => scaling_list_data.scaling_list_8x8[matrix_id] = *src,
        2 => scaling_list_data.scaling_list_16x16[matrix_id] = *src,
        3 => scaling_list_data.scaling_list_32x32[matrix_id] = *src,
        _ => return,
    }

    // These are sixteen because the default for the minus8 values is 8.
    if size_id == 2 {
        scaling_list_data.scaling_list_dc_coef_16x16[matrix_id] = 16;
    } else if size_id == 3 {
        scaling_list_data.scaling_list_dc_coef_32x32[matrix_id] = 16;
    }
}

/// `ParseProfileTierLevel`.
pub(crate) fn parse_profile_tier_level(
    br: &mut H264BitReader<'_>,
    profile_present: bool,
    max_num_sub_layers_minus1: i32,
    profile_tier_level: &mut crate::types::H265ProfileTierLevel,
) -> H265NaluResult {
    // 7.4.4
    if profile_present {
        let general_profile_space: i32;
        read_bits_or_return!(br, 2, general_profile_space);
        true_or_return!(general_profile_space == 0);
        skip_bits_or_return!(br, 1); // general_tier_flag
        read_bits_or_return!(br, 5, profile_tier_level.general_profile_idc);
        in_range_or_return!(profile_tier_level.general_profile_idc, 0, 11);
        let general_profile_compatibility_flag_high16: u32;
        let general_profile_compatibility_flag_low16: u32;
        read_bits_or_return!(br, 16, general_profile_compatibility_flag_high16);
        read_bits_or_return!(br, 16, general_profile_compatibility_flag_low16);
        profile_tier_level.general_profile_compatibility_flags =
            (general_profile_compatibility_flag_high16 << 16)
                | general_profile_compatibility_flag_low16;
        read_bool_or_return!(br, profile_tier_level.general_progressive_source_flag);
        read_bool_or_return!(br, profile_tier_level.general_interlaced_source_flag);
        if !profile_tier_level.general_progressive_source_flag
            && profile_tier_level.general_interlaced_source_flag
        {
            // Interlaced streams are not supported.
            return H265NaluResult::UnsupportedStream;
        }
        read_bool_or_return!(br, profile_tier_level.general_non_packed_constraint_flag);
        read_bool_or_return!(br, profile_tier_level.general_frame_only_constraint_flag);
        // The 44 bits following the frame-only constraint flag carry the
        // general_constraint_indicator_flags when a range extension capable
        // profile is signalled (profile_idc >= 4, or one of the compatibility
        // flags for those profiles is set), and are reserved zeroes otherwise.
        // general_profile_compatibility_flag[4]..[11].
        const RANGE_EXTENSION_COMPATIBILITY_FLAGS: u32 = 0x0FF0_0000;
        if profile_tier_level.general_profile_idc >= 4
            || (profile_tier_level.general_profile_compatibility_flags
                & RANGE_EXTENSION_COMPATIBILITY_FLAGS)
                != 0
        {
            read_bool_or_return!(br, profile_tier_level.general_max_12bit_constraint_flag);
            read_bool_or_return!(br, profile_tier_level.general_max_10bit_constraint_flag);
            read_bool_or_return!(br, profile_tier_level.general_max_8bit_constraint_flag);
            read_bool_or_return!(br, profile_tier_level.general_max_422chroma_constraint_flag);
            read_bool_or_return!(br, profile_tier_level.general_max_420chroma_constraint_flag);
            read_bool_or_return!(
                br,
                profile_tier_level.general_max_monochrome_constraint_flag
            );
            read_bool_or_return!(br, profile_tier_level.general_intra_constraint_flag);
            read_bool_or_return!(
                br,
                profile_tier_level.general_one_picture_only_constraint_flag
            );
            read_bool_or_return!(
                br,
                profile_tier_level.general_lower_bit_rate_constraint_flag
            );
            // general_max_14bit_constraint_flag is only present for the 12/14-bit
            // profiles (profile_idc 5, 9, 10, 11, H.265 7.3.3); the remaining bits
            // are reserved zeroes otherwise.
            // general_profile_compatibility_flag[5],[9],[10],[11].
            const K14_BIT_PROFILE_COMPATIBILITY_FLAGS: u32 = 0x0470_0000;
            let profile_idc = profile_tier_level.general_profile_idc;
            if profile_idc == 5
                || profile_idc == 9
                || profile_idc == 10
                || profile_idc == 11
                || (profile_tier_level.general_profile_compatibility_flags
                    & K14_BIT_PROFILE_COMPATIBILITY_FLAGS)
                    != 0
            {
                read_bool_or_return!(br, profile_tier_level.general_max_14bit_constraint_flag);
                skip_bits_or_return!(br, 33); // general_reserved_zero_33bits
            } else {
                skip_bits_or_return!(br, 34); // general_reserved_zero_34bits
            }
        } else {
            skip_bits_or_return!(br, 7); // general_reserved_zero_7bits
            read_bool_or_return!(
                br,
                profile_tier_level.general_one_picture_only_constraint_flag
            );
            skip_bits_or_return!(br, 35); // general_reserved_zero_35bits
        }
        skip_bits_or_return!(br, 1); // general_inbld_flag
    }
    read_bits_or_return!(br, 8, profile_tier_level.general_level_idc);

    // The sub-layer counts are at most MAX_SUB_LAYERS - 1, as the callers check.
    let mut sub_layer_profile_present_flag = [false; MAX_SUB_LAYERS];
    let mut sub_layer_level_present_flag = [false; MAX_SUB_LAYERS];
    let max_num_sub_layers_minus1 = max_num_sub_layers_minus1.max(0) as usize;
    for i in 0..max_num_sub_layers_minus1 {
        read_bool_or_return!(br, sub_layer_profile_present_flag[i]);
        read_bool_or_return!(br, sub_layer_level_present_flag[i]);
    }
    if max_num_sub_layers_minus1 > 0 {
        for _ in max_num_sub_layers_minus1..8 {
            skip_bits_or_return!(br, 2);
        }
    }
    for i in 0..max_num_sub_layers_minus1 {
        if sub_layer_profile_present_flag[i] {
            skip_bits_or_return!(br, 2); // sub_layer_profile_space
            skip_bits_or_return!(br, 1); // sub_layer_tier_flag
            skip_bits_or_return!(br, 5); // sub_layer_profile_idc
            skip_bits_or_return!(br, 32); // sub_layer_profile_compatibility_flag
            skip_bits_or_return!(br, 2); // sub_layer_{progressive,interlaced}_source_flag
                                         // Ignore sub_layer_non_packed_constraint_flag and
                                         // sub_layer_frame_only_constraint_flag.
            skip_bits_or_return!(br, 2);
            // Skip the compatibility flags, they are always 43 bits.
            skip_bits_or_return!(br, 43);
            skip_bits_or_return!(br, 1); // sub_layer_inbld_flag
        }
        if sub_layer_level_present_flag[i] {
            skip_bits_or_return!(br, 8); // sub_layer_level_idc
        }
    }

    H265NaluResult::Ok
}

/// `ParseScalingListData`.
pub(crate) fn parse_scaling_list_data(
    br: &mut H264BitReader<'_>,
    scaling_list_data: &mut H265ScalingListData,
) -> H265NaluResult {
    for size_id in 0..4usize {
        let mut matrix_id = 0usize;
        while matrix_id < NUM_SCALING_LIST_MATRICES {
            let scaling_list_pred_mode_flag;
            read_bool_or_return!(br, scaling_list_pred_mode_flag);
            if !scaling_list_pred_mode_flag {
                let scaling_list_pred_matrix_id_delta: i32;
                read_ue_i32!(br, scaling_list_pred_matrix_id_delta);
                if size_id <= 2 {
                    in_range_or_return!(scaling_list_pred_matrix_id_delta, 0, matrix_id as i32);
                } else {
                    // size_id == 3
                    in_range_or_return!(
                        scaling_list_pred_matrix_id_delta,
                        0,
                        (matrix_id / 3) as i32
                    );
                }
                if scaling_list_pred_matrix_id_delta == 0 {
                    fill_in_default_scaling_list_data(scaling_list_data, size_id, matrix_id);
                } else {
                    let step = if size_id == 3 { 3 } else { 1 };
                    // The range check above keeps the reference in 0..matrix_id.
                    let ref_matrix_id =
                        (matrix_id as i32 - scaling_list_pred_matrix_id_delta * step) as usize;
                    match size_id {
                        0 => {
                            scaling_list_data.scaling_list_4x4[matrix_id] =
                                scaling_list_data.scaling_list_4x4[ref_matrix_id];
                        }
                        1 => {
                            scaling_list_data.scaling_list_8x8[matrix_id] =
                                scaling_list_data.scaling_list_8x8[ref_matrix_id];
                        }
                        2 => {
                            scaling_list_data.scaling_list_16x16[matrix_id] =
                                scaling_list_data.scaling_list_16x16[ref_matrix_id];
                        }
                        _ => {
                            scaling_list_data.scaling_list_32x32[matrix_id] =
                                scaling_list_data.scaling_list_32x32[ref_matrix_id];
                        }
                    }

                    if size_id == 2 {
                        scaling_list_data.scaling_list_dc_coef_16x16[matrix_id] =
                            scaling_list_data.scaling_list_dc_coef_16x16[ref_matrix_id];
                    } else if size_id == 3 {
                        scaling_list_data.scaling_list_dc_coef_32x32[matrix_id] =
                            scaling_list_data.scaling_list_dc_coef_32x32[ref_matrix_id];
                    }
                }
            } else {
                let mut next_coef: i32 = 8;
                let coef_num = std::cmp::min(64, 1usize << (4 + (size_id << 1)));
                if size_id > 1 {
                    if size_id == 2 {
                        let scaling_list_dc_coef_16x16_minus_8: i32;
                        read_se_or_return!(br, scaling_list_dc_coef_16x16_minus_8);
                        in_range_or_return!(scaling_list_dc_coef_16x16_minus_8, -7, 247);
                        // This is parsed as minus8.
                        scaling_list_data.scaling_list_dc_coef_16x16[matrix_id] =
                            (scaling_list_dc_coef_16x16_minus_8 + 8) as u8;
                        next_coef = scaling_list_data.scaling_list_dc_coef_16x16[matrix_id] as i32;
                    } else {
                        // size_id == 3
                        let scaling_list_dc_coef_32x32_minus_8: i32;
                        read_se_or_return!(br, scaling_list_dc_coef_32x32_minus_8);
                        in_range_or_return!(scaling_list_dc_coef_32x32_minus_8, -7, 247);
                        // This is parsed as minus8.
                        scaling_list_data.scaling_list_dc_coef_32x32[matrix_id] =
                            (scaling_list_dc_coef_32x32_minus_8 + 8) as u8;
                        next_coef = scaling_list_data.scaling_list_dc_coef_32x32[matrix_id] as i32;
                    }
                }
                for i in 0..coef_num {
                    let scaling_list_delta_coef: i32;
                    read_se_or_return!(br, scaling_list_delta_coef);
                    in_range_or_return!(scaling_list_delta_coef, -128, 127);
                    next_coef = (next_coef + scaling_list_delta_coef + 256) % 256;
                    let coef = next_coef as u8;
                    match size_id {
                        0 => scaling_list_data.scaling_list_4x4[matrix_id][i] = coef,
                        1 => scaling_list_data.scaling_list_8x8[matrix_id][i] = coef,
                        2 => scaling_list_data.scaling_list_16x16[matrix_id][i] = coef,
                        _ => scaling_list_data.scaling_list_32x32[matrix_id][i] = coef,
                    }
                }
            }
            matrix_id += if size_id == 3 { 3 } else { 1 };
        }
    }
    H265NaluResult::Ok
}

/// `ParseStRefPicSet`. `st_rps_idx` is the index of the set in the SPS, or the
/// number of SPS sets for a set in a slice header.
pub(crate) fn parse_st_ref_pic_set(
    br: &mut H264BitReader<'_>,
    st_rps_idx: i32,
    sps: &H265SPS,
    st_ref_pic_set: &mut H265StRefPicSet,
    is_slice_hdr: bool,
) -> H265NaluResult {
    // 7.4.8
    let mut inter_ref_pic_set_prediction_flag = false;
    if st_rps_idx != 0 {
        read_bool_or_return!(br, inter_ref_pic_set_prediction_flag);
    }
    if inter_ref_pic_set_prediction_flag {
        let mut delta_idx_minus1: i32 = 0;
        if st_rps_idx == sps.num_short_term_ref_pic_sets {
            read_ue_i32!(br, delta_idx_minus1);
            in_range_or_return!(delta_idx_minus1, 0, st_rps_idx - 1);
        }
        let ref_rps_idx = st_rps_idx - (delta_idx_minus1 + 1);
        let delta_rps_sign;
        let abs_delta_rps_minus1: i32;
        read_bool_or_return!(br, delta_rps_sign);
        read_ue_i32!(br, abs_delta_rps_minus1);
        in_range_or_return!(abs_delta_rps_minus1, 0, 0x7FFF);
        let sign = if delta_rps_sign { 1 } else { 0 };
        let delta_rps = (1 - 2 * sign) * (abs_delta_rps_minus1 + 1);
        let Some(ref_set) = usize::try_from(ref_rps_idx)
            .ok()
            .and_then(|idx| sps.st_ref_pic_set.get(idx))
            .copied()
        else {
            return H265NaluResult::InvalidStream;
        };
        if is_slice_hdr {
            st_ref_pic_set.rps_idx_num_delta_pocs = ref_set.num_delta_pocs;
        }
        // The number of entries is at most the 16 pictures of the DPB plus one,
        // which `num_delta_pocs` cannot exceed for a set that the SPS validated.
        true_or_return!(ref_set.num_delta_pocs >= 0);
        let num_delta_pocs = ref_set.num_delta_pocs as usize;
        let num_negative = ref_set.num_negative_pics.max(0) as usize;
        let num_positive = ref_set.num_positive_pics.max(0) as usize;
        true_or_return!(num_delta_pocs < MAX_SHORT_TERM_REF_PIC_SETS);

        let mut used_by_curr_pic_flag = [false; MAX_SHORT_TERM_REF_PIC_SETS];
        // 7.4.8: use_delta_flag is 1 when it is not present.
        let mut use_delta_flag = [true; MAX_SHORT_TERM_REF_PIC_SETS];
        for j in 0..=num_delta_pocs {
            read_bool_or_return!(br, used_by_curr_pic_flag[j]);
            if !used_by_curr_pic_flag[j] {
                read_bool_or_return!(br, use_delta_flag[j]);
            }
        }

        // Calculate delta_poc_s{0,1}, used_by_curr_pic_s{0,1}, num_negative_pics
        // and num_positive_pics. Equation 7-61.
        let mut i = 0usize;
        for j in (0..num_positive).rev() {
            let d_poc = ref_set.delta_poc_s1[j].wrapping_add(delta_rps);
            if d_poc < 0 && use_delta_flag[num_negative + j] {
                st_ref_pic_set.delta_poc_s0[i] = d_poc;
                st_ref_pic_set.used_by_curr_pic_s0[i] = used_by_curr_pic_flag[num_negative + j];
                i += 1;
            }
        }
        if delta_rps < 0 && use_delta_flag[num_delta_pocs] {
            st_ref_pic_set.delta_poc_s0[i] = delta_rps;
            st_ref_pic_set.used_by_curr_pic_s0[i] = used_by_curr_pic_flag[num_delta_pocs];
            i += 1;
        }
        for j in 0..num_negative {
            let d_poc = ref_set.delta_poc_s0[j].wrapping_add(delta_rps);
            if d_poc < 0 && use_delta_flag[j] {
                st_ref_pic_set.delta_poc_s0[i] = d_poc;
                st_ref_pic_set.used_by_curr_pic_s0[i] = used_by_curr_pic_flag[j];
                i += 1;
            }
        }
        st_ref_pic_set.num_negative_pics = i as i32;

        // Equation 7-62.
        let mut i = 0usize;
        for j in (0..num_negative).rev() {
            let d_poc = ref_set.delta_poc_s0[j].wrapping_add(delta_rps);
            if d_poc > 0 && use_delta_flag[j] {
                st_ref_pic_set.delta_poc_s1[i] = d_poc;
                st_ref_pic_set.used_by_curr_pic_s1[i] = used_by_curr_pic_flag[j];
                i += 1;
            }
        }
        if delta_rps > 0 && use_delta_flag[num_delta_pocs] {
            st_ref_pic_set.delta_poc_s1[i] = delta_rps;
            st_ref_pic_set.used_by_curr_pic_s1[i] = used_by_curr_pic_flag[num_delta_pocs];
            i += 1;
        }
        for j in 0..num_positive {
            let d_poc = ref_set.delta_poc_s1[j].wrapping_add(delta_rps);
            if d_poc > 0 && use_delta_flag[num_negative + j] {
                st_ref_pic_set.delta_poc_s1[i] = d_poc;
                st_ref_pic_set.used_by_curr_pic_s1[i] = used_by_curr_pic_flag[num_negative + j];
                i += 1;
            }
        }
        st_ref_pic_set.num_positive_pics = i as i32;

        let max_dec_pic_buffering_minus1 =
            sps.sps_max_dec_pic_buffering_minus1[sps.sps_max_sub_layers_minus1.max(0) as usize];
        in_range_or_return!(
            st_ref_pic_set.num_negative_pics,
            0,
            max_dec_pic_buffering_minus1
        );
        in_range_or_return!(
            st_ref_pic_set.num_positive_pics,
            0,
            max_dec_pic_buffering_minus1 - st_ref_pic_set.num_negative_pics
        );
    } else {
        read_ue_i32!(br, st_ref_pic_set.num_negative_pics);
        read_ue_i32!(br, st_ref_pic_set.num_positive_pics);
        let max_dec_pic_buffering_minus1 =
            sps.sps_max_dec_pic_buffering_minus1[sps.sps_max_sub_layers_minus1.max(0) as usize];
        in_range_or_return!(
            st_ref_pic_set.num_negative_pics,
            0,
            max_dec_pic_buffering_minus1
        );
        in_range_or_return!(
            st_ref_pic_set.num_positive_pics,
            0,
            max_dec_pic_buffering_minus1 - st_ref_pic_set.num_negative_pics
        );
        for i in 0..st_ref_pic_set.num_negative_pics as usize {
            let delta_poc_s0_minus1: i32;
            read_ue_i32!(br, delta_poc_s0_minus1);
            in_range_or_return!(delta_poc_s0_minus1, 0, 0x7FFF);
            if i == 0 {
                st_ref_pic_set.delta_poc_s0[i] = -(delta_poc_s0_minus1 + 1);
            } else {
                st_ref_pic_set.delta_poc_s0[i] =
                    st_ref_pic_set.delta_poc_s0[i - 1] - (delta_poc_s0_minus1 + 1);
            }
            read_bool_or_return!(br, st_ref_pic_set.used_by_curr_pic_s0[i]);
        }
        for i in 0..st_ref_pic_set.num_positive_pics as usize {
            let delta_poc_s1_minus1: i32;
            read_ue_i32!(br, delta_poc_s1_minus1);
            in_range_or_return!(delta_poc_s1_minus1, 0, 0x7FFF);
            if i == 0 {
                st_ref_pic_set.delta_poc_s1[i] = delta_poc_s1_minus1 + 1;
            } else {
                st_ref_pic_set.delta_poc_s1[i] =
                    st_ref_pic_set.delta_poc_s1[i - 1] + delta_poc_s1_minus1 + 1;
            }
            read_bool_or_return!(br, st_ref_pic_set.used_by_curr_pic_s1[i]);
        }
    }
    // Calculate num_delta_pocs.
    st_ref_pic_set.num_delta_pocs =
        st_ref_pic_set.num_negative_pics + st_ref_pic_set.num_positive_pics;
    H265NaluResult::Ok
}

/// `ParseVuiParameters`.
pub(crate) fn parse_vui_parameters(
    br: &mut H264BitReader<'_>,
    validate_extended_bitstream: bool,
    sps: &H265SPS,
    vui: &mut H265VUIParameters,
) -> H265NaluResult {
    let aspect_ratio_info_present_flag;
    read_bool_or_return!(br, aspect_ratio_info_present_flag);
    if aspect_ratio_info_present_flag {
        let aspect_ratio_idc: i32;
        read_bits_or_return!(br, 8, aspect_ratio_idc);
        const EXTENDED_SAR: i32 = 255;
        if aspect_ratio_idc == EXTENDED_SAR {
            read_bits_or_return!(br, 16, vui.sar_width);
            read_bits_or_return!(br, 16, vui.sar_height);
        } else {
            let max_aspect_ratio_idc = TABLE_SAR_WIDTH.len() as i32 - 1;
            in_range_or_return!(aspect_ratio_idc, 0, max_aspect_ratio_idc);
            vui.sar_width = TABLE_SAR_WIDTH[aspect_ratio_idc as usize];
            vui.sar_height = TABLE_SAR_HEIGHT[aspect_ratio_idc as usize];
        }
    }

    // Read and ignore overscan info.
    let overscan_info_present_flag;
    read_bool_or_return!(br, overscan_info_present_flag);
    if overscan_info_present_flag {
        skip_bits_or_return!(br, 1); // overscan_appropriate_flag
    }

    let video_signal_type_present_flag;
    read_bool_or_return!(br, video_signal_type_present_flag);
    if video_signal_type_present_flag {
        skip_bits_or_return!(br, 3); // video_format
        read_bool_or_return!(br, vui.video_full_range_flag);
        read_bool_or_return!(br, vui.colour_description_present_flag);
        if vui.colour_description_present_flag {
            // Color description syntax elements.
            read_bits_or_return!(br, 8, vui.colour_primaries);
            read_bits_or_return!(br, 8, vui.transfer_characteristics);
            read_bits_or_return!(br, 8, vui.matrix_coeffs);
        }
    }

    let chroma_loc_info_present_flag;
    read_bool_or_return!(br, chroma_loc_info_present_flag);
    if chroma_loc_info_present_flag {
        let mut data: i32;
        read_ue_i32!(br, data); // chroma_sample_loc_type_top_field
        in_range_if_or_return!(data, 0, 5, validate_extended_bitstream);
        read_ue_i32!(br, data); // chroma_sample_loc_type_bottom_field
        in_range_if_or_return!(data, 0, 5, validate_extended_bitstream);
    }

    // Ignore neutral_chroma_indication_flag, field_seq_flag and
    // frame_field_info_present_flag.
    skip_bits_or_return!(br, 3);

    let default_display_window_flag;
    read_bool_or_return!(br, default_display_window_flag);
    if default_display_window_flag {
        read_ue_i32!(br, vui.def_disp_win_left_offset);
        read_ue_i32!(br, vui.def_disp_win_right_offset);
        read_ue_i32!(br, vui.def_disp_win_top_offset);
        read_ue_i32!(br, vui.def_disp_win_bottom_offset);
    }

    // Read and ignore timing info.
    let timing_info_present_flag;
    read_bool_or_return!(br, timing_info_present_flag);
    if timing_info_present_flag {
        skip_bits_or_return!(br, 32); // vui_num_units_in_tick
        skip_bits_or_return!(br, 32); // vui_time_scale
        let vui_poc_proportional_to_timing_flag;
        read_bool_or_return!(br, vui_poc_proportional_to_timing_flag);
        if vui_poc_proportional_to_timing_flag {
            let mut _vui_num_ticks_poc_diff_one_minus1: i32 = 0;
            read_ue_i32!(br, _vui_num_ticks_poc_diff_one_minus1);
        }
        let res = parse_and_ignore_hrd_parameters(br, true, sps.sps_max_sub_layers_minus1);
        if res != H265NaluResult::Ok {
            return res;
        }
    }

    read_bool_or_return!(br, vui.bitstream_restriction_flag);
    if vui.bitstream_restriction_flag {
        // Skip tiles_fixed_structure_flag, motion_vectors_over_pic_boundaries_flag
        // and restricted_ref_pic_lists_flag.
        skip_bits_or_return!(br, 3);
        read_ue_i32!(br, vui.min_spatial_segmentation_idc);
        in_range_if_or_return!(
            vui.min_spatial_segmentation_idc,
            0,
            4095,
            validate_extended_bitstream
        );
        read_ue_i32!(br, vui.max_bytes_per_pic_denom);
        // max_bytes_per_pic_denom is not validated, since many valid video
        // streams have this value out of range.
        read_ue_i32!(br, vui.max_bits_per_min_cu_denom);
        in_range_if_or_return!(
            vui.max_bits_per_min_cu_denom,
            0,
            16,
            validate_extended_bitstream
        );
        read_ue_i32!(br, vui.log2_max_mv_length_horizontal);
        in_range_if_or_return!(
            vui.log2_max_mv_length_horizontal,
            0,
            16,
            validate_extended_bitstream
        );
        read_ue_i32!(br, vui.log2_max_mv_length_vertical);
        in_range_if_or_return!(
            vui.log2_max_mv_length_vertical,
            0,
            16,
            validate_extended_bitstream
        );
    }

    H265NaluResult::Ok
}

/// `ParseAndIgnoreHrdParameters`: reads the HRD parameters, which are not
/// stored.
pub(crate) fn parse_and_ignore_hrd_parameters(
    br: &mut H264BitReader<'_>,
    common_inf_present_flag: bool,
    max_num_sub_layers_minus1: i32,
) -> H265NaluResult {
    let present_flag;
    read_bool_or_return!(br, present_flag);
    if !present_flag {
        return H265NaluResult::Ok;
    }

    let mut nal_hrd_parameters_present_flag = false;
    let mut vcl_hrd_parameters_present_flag = false;
    let mut sub_pic_hrd_params_present_flag = false;
    if common_inf_present_flag {
        read_bool_or_return!(br, nal_hrd_parameters_present_flag);
        read_bool_or_return!(br, vcl_hrd_parameters_present_flag);
        if nal_hrd_parameters_present_flag || vcl_hrd_parameters_present_flag {
            read_bool_or_return!(br, sub_pic_hrd_params_present_flag);
            if sub_pic_hrd_params_present_flag {
                skip_bits_or_return!(br, 8); // tick_divisor_minus2
                skip_bits_or_return!(br, 5); // du_cpb_removal_delay_increment_length_minus1
                skip_bits_or_return!(br, 1); // sub_pic_cpb_params_in_pic_timing_sei_flag
                skip_bits_or_return!(br, 5); // dpb_output_delay_du_length_minus1
            }
            skip_bits_or_return!(br, 4); // bit_rate_scale
            skip_bits_or_return!(br, 4); // cpb_size_scale
            if sub_pic_hrd_params_present_flag {
                skip_bits_or_return!(br, 4); // cpb_size_du_scale
            }
            skip_bits_or_return!(br, 5); // initial_cpb_removal_delay_length_minus1
            skip_bits_or_return!(br, 5); // au_cpb_removal_delay_length_minus1
            skip_bits_or_return!(br, 5); // dpb_output_delay_length_minus1
        }
    }
    for _ in 0..=max_num_sub_layers_minus1 {
        let mut fixed_pic_rate_flag;
        read_bool_or_return!(br, fixed_pic_rate_flag); // general
        if !fixed_pic_rate_flag {
            read_bool_or_return!(br, fixed_pic_rate_flag); // within_cvs
        }
        let mut low_delay_hrd_flag = false;
        if fixed_pic_rate_flag {
            let mut _elemental_duration_in_tc_minus1: i32 = 0;
            read_ue_i32!(br, _elemental_duration_in_tc_minus1);
        } else {
            read_bool_or_return!(br, low_delay_hrd_flag);
        }
        let mut cpb_cnt: i32 = 1;
        if !low_delay_hrd_flag {
            read_ue_i32!(br, cpb_cnt);
            in_range_or_return!(cpb_cnt, 0, 31);
            cpb_cnt += 1; // parsed as minus1
        }
        if nal_hrd_parameters_present_flag {
            let res = parse_and_ignore_sub_layer_hrd_parameters(
                br,
                cpb_cnt,
                sub_pic_hrd_params_present_flag,
            );
            if res != H265NaluResult::Ok {
                return res;
            }
        }
        if vcl_hrd_parameters_present_flag {
            let res = parse_and_ignore_sub_layer_hrd_parameters(
                br,
                cpb_cnt,
                sub_pic_hrd_params_present_flag,
            );
            if res != H265NaluResult::Ok {
                return res;
            }
        }
    }
    H265NaluResult::Ok
}

/// `ParseAndIgnoreSubLayerHrdParameters`.
pub(crate) fn parse_and_ignore_sub_layer_hrd_parameters(
    br: &mut H264BitReader<'_>,
    cpb_cnt: i32,
    sub_pic_hrd_params_present_flag: bool,
) -> H265NaluResult {
    let mut _data: i32;
    for _ in 0..cpb_cnt {
        read_ue_i32!(br, _data); // bit_rate_value_minus1[i]
        read_ue_i32!(br, _data); // cpb_size_value_minus1[i]
        if sub_pic_hrd_params_present_flag {
            read_ue_i32!(br, _data); // cpb_size_du_value_minus1[i]
            read_ue_i32!(br, _data); // bit_rate_du_value_minus1[i]
        }
        skip_bits_or_return!(br, 1); // cbr_flag[i]
    }
    H265NaluResult::Ok
}

/// `ParseRefPicListsModifications`.
pub(crate) fn parse_ref_pic_lists_modifications(
    br: &mut H264BitReader<'_>,
    shdr: &H265SliceHeader<'_>,
    rpl_mod: &mut H265RefPicListsModifications,
) -> H265NaluResult {
    // The caller parses this only when there are several pictures, as C++
    // checks with CHECK_GT.
    true_or_return!(shdr.num_pic_total_curr > 1);
    let num_bits = bit_width((shdr.num_pic_total_curr - 1) as u32);
    read_bool_or_return!(br, rpl_mod.ref_pic_list_modification_flag_l0);
    if rpl_mod.ref_pic_list_modification_flag_l0 {
        for i in 0..=shdr.num_ref_idx_l0_active_minus1.max(-1) {
            let i = i as usize;
            read_bits_or_return!(br, num_bits, rpl_mod.list_entry_l0[i]);
            in_range_or_return!(rpl_mod.list_entry_l0[i], 0, shdr.num_pic_total_curr - 1);
        }
    }
    if shdr.is_b_slice() {
        read_bool_or_return!(br, rpl_mod.ref_pic_list_modification_flag_l1);
        if rpl_mod.ref_pic_list_modification_flag_l1 {
            for i in 0..=shdr.num_ref_idx_l1_active_minus1.max(-1) {
                let i = i as usize;
                read_bits_or_return!(br, num_bits, rpl_mod.list_entry_l1[i]);
                in_range_or_return!(rpl_mod.list_entry_l1[i], 0, shdr.num_pic_total_curr - 1);
            }
        }
    }
    H265NaluResult::Ok
}

/// `ParsePredWeightTable`.
pub(crate) fn parse_pred_weight_table(
    br: &mut H264BitReader<'_>,
    sps: &H265SPS,
    shdr: &H265SliceHeader<'_>,
    pred_weight_table: &mut H265PredWeightTable,
) -> H265NaluResult {
    // 7.4.6.3 Weighted prediction parameters semantics.
    read_ue_i32!(br, pred_weight_table.luma_log2_weight_denom);
    in_range_or_return!(pred_weight_table.luma_log2_weight_denom, 0, 7);
    if sps.chroma_array_type != 0 {
        read_se_or_return!(br, pred_weight_table.delta_chroma_log2_weight_denom);
        in_range_or_return!(pred_weight_table.delta_chroma_log2_weight_denom, -7, 7);
        pred_weight_table.chroma_log2_weight_denom = pred_weight_table
            .delta_chroma_log2_weight_denom
            .wrapping_add(pred_weight_table.luma_log2_weight_denom);
        in_range_or_return!(pred_weight_table.chroma_log2_weight_denom, 0, 7);
    }
    // 7.4.7.3: when a weight flag is not present, it is inferred to be 0. The
    // chroma flags are only present when ChromaArrayType is not 0.
    let mut luma_weight_flag = [false; MAX_REF_IDX_ACTIVE];
    let mut chroma_weight_flag = [false; MAX_REF_IDX_ACTIVE];
    let l0_count = shdr.num_ref_idx_l0_active_minus1.max(-1) + 1;
    for flag in luma_weight_flag.iter_mut().take(l0_count as usize) {
        read_bool_or_return!(br, *flag);
    }
    if sps.chroma_array_type != 0 {
        for flag in chroma_weight_flag.iter_mut().take(l0_count as usize) {
            read_bool_or_return!(br, *flag);
        }
    }
    let mut sum_weight_l0_flags: i32 = 0;
    for i in 0..l0_count as usize {
        if luma_weight_flag[i] {
            sum_weight_l0_flags += 1;
            read_se_or_return!(br, pred_weight_table.delta_luma_weight_l0[i]);
            in_range_or_return!(pred_weight_table.delta_luma_weight_l0[i], -128, 127);
            read_se_or_return!(br, pred_weight_table.luma_offset_l0[i]);
            in_range_or_return!(
                pred_weight_table.luma_offset_l0[i],
                -sps.wp_offset_half_range_y,
                sps.wp_offset_half_range_y - 1
            );
        }
        if chroma_weight_flag[i] {
            sum_weight_l0_flags += 2;
            for j in 0..2 {
                read_se_or_return!(br, pred_weight_table.delta_chroma_weight_l0[i][j]);
                in_range_or_return!(pred_weight_table.delta_chroma_weight_l0[i][j], -128, 127);
                read_se_or_return!(br, pred_weight_table.delta_chroma_offset_l0[i][j]);
                in_range_or_return!(
                    pred_weight_table.delta_chroma_offset_l0[i][j],
                    -4 * sps.wp_offset_half_range_c,
                    4 * sps.wp_offset_half_range_c - 1
                );
            }
        }
    }
    if shdr.is_p_slice() {
        true_or_return!(sum_weight_l0_flags <= 24);
    }
    if shdr.is_b_slice() {
        chroma_weight_flag = [false; MAX_REF_IDX_ACTIVE];
        let mut sum_weight_l1_flags: i32 = 0;
        let l1_count = shdr.num_ref_idx_l1_active_minus1.max(-1) + 1;
        for flag in luma_weight_flag.iter_mut().take(l1_count as usize) {
            read_bool_or_return!(br, *flag);
        }
        if sps.chroma_array_type != 0 {
            for flag in chroma_weight_flag.iter_mut().take(l1_count as usize) {
                read_bool_or_return!(br, *flag);
            }
        }
        for i in 0..l1_count as usize {
            if luma_weight_flag[i] {
                sum_weight_l1_flags += 1;
                read_se_or_return!(br, pred_weight_table.delta_luma_weight_l1[i]);
                in_range_or_return!(pred_weight_table.delta_luma_weight_l1[i], -128, 127);
                read_se_or_return!(br, pred_weight_table.luma_offset_l1[i]);
                in_range_or_return!(
                    pred_weight_table.luma_offset_l1[i],
                    -sps.wp_offset_half_range_y,
                    sps.wp_offset_half_range_y - 1
                );
            }
            if chroma_weight_flag[i] {
                sum_weight_l1_flags += 2;
                for j in 0..2 {
                    read_se_or_return!(br, pred_weight_table.delta_chroma_weight_l1[i][j]);
                    in_range_or_return!(pred_weight_table.delta_chroma_weight_l1[i][j], -128, 127);
                    read_se_or_return!(br, pred_weight_table.delta_chroma_offset_l1[i][j]);
                    in_range_or_return!(
                        pred_weight_table.delta_chroma_offset_l1[i][j],
                        -4 * sps.wp_offset_half_range_c,
                        4 * sps.wp_offset_half_range_c - 1
                    );
                }
            }
        }
        true_or_return!(sum_weight_l0_flags + sum_weight_l1_flags <= 24);
    }

    H265NaluResult::Ok
}
