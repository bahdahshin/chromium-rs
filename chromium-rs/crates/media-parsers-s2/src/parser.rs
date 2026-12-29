// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `H265Parser` in `media/parsers/h265_parser.{h,cc}`: the parser for
//! the VPS, SPS, PPS, slice header and SEI NAL units of an Annex-B H.265
//! stream.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use chromium_base::feature::FeatureList;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluParser, H265NaluResult};
use media_parsers_s1::{
    byte_alignment, eq_or_return, le_or_return, read_bits_or_return, read_bool_or_return,
    read_se_or_return, read_ue_or_return, skip_bits_or_return, true_or_return,
};

use crate::sei::parse_sei as parse_sei_impl;
use crate::syntax::{
    bit_width, fill_in_default_scaling_list_data, parse_pred_weight_table,
    parse_profile_tier_level, parse_ref_pic_lists_modifications, parse_scaling_list_data,
    parse_st_ref_pic_set, parse_vui_parameters,
};
use crate::types::{
    H265ProfileTierLevel, H265SliceHeader, H265StRefPicSet, H265VUIParameters, H265PPS, H265SEI,
    H265SPS, H265VPS, MAX_DPB_SIZE, MAX_LONG_TERM_REF_PIC_SETS, MAX_REF_IDX_ACTIVE,
    MAX_SHORT_TERM_REF_PIC_SETS, MAX_SUB_LAYERS,
};

/// `H265Parser`: parses an Annex-B H.265 stream, keeping the VPSs, SPSs and
/// PPSs that it parses. The NAL unit parsing is in the [`H265NaluParser`] that
/// it derefs to, as the C++ class inherits from `H265NaluParser`.
#[derive(Debug)]
pub struct H265Parser<'a> {
    nalu: H265NaluParser<'a>,
    /// Cached value of `kExtendedVideoBitstreamValidation`.
    validate_extended_bitstream: bool,
    // VPSes, PPSes and SPSes stored for future reference, by id.
    active_vps: BTreeMap<i32, H265VPS>,
    active_sps: BTreeMap<i32, H265SPS>,
    active_pps: BTreeMap<i32, H265PPS>,
}

impl<'a> Deref for H265Parser<'a> {
    type Target = H265NaluParser<'a>;

    fn deref(&self) -> &H265NaluParser<'a> {
        &self.nalu
    }
}

impl DerefMut for H265Parser<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.nalu
    }
}

impl<'a> H265Parser<'a> {
    /// Makes a parser. `features` gives the value of the feature
    /// `kExtendedVideoBitstreamValidation`, which C++ reads from the global
    /// feature list.
    pub fn new(features: &FeatureList) -> Self {
        let nalu = H265NaluParser::new(features);
        let validate_extended_bitstream = nalu.validate_extended_bitstream();
        Self {
            nalu,
            validate_extended_bitstream,
            active_vps: BTreeMap::new(),
            active_sps: BTreeMap::new(),
            active_pps: BTreeMap::new(),
        }
    }

    /// `GetVPS`: the VPS with the given id, or `None` if it is not present.
    pub fn get_vps(&self, vps_id: i32) -> Option<&H265VPS> {
        self.active_vps.get(&vps_id)
    }

    /// `GetSPS`: the SPS with the given id, or `None` if it is not present.
    pub fn get_sps(&self, sps_id: i32) -> Option<&H265SPS> {
        self.active_sps.get(&sps_id)
    }

    /// `GetPPS`: the PPS with the given id, or `None` if it is not present.
    pub fn get_pps(&self, pps_id: i32) -> Option<&H265PPS> {
        self.active_pps.get(&pps_id)
    }

    /// `ParseVPS`: parses a VPS NAL unit that the NAL unit parser has found,
    /// and stores it. `vps_id` is set to the id of the VPS, or to -1 on error.
    pub fn parse_vps(&mut self, vps_id: &mut i32) -> H265NaluResult {
        *vps_id = -1;
        let validate = self.validate_extended_bitstream;
        let mut vps = H265VPS::default();
        let br = self.nalu.bit_reader();

        read_bits_or_return!(br, 4, vps.vps_video_parameter_set_id);
        in_range_or_return!(vps.vps_video_parameter_set_id, 0, 16);
        read_bool_or_return!(br, vps.vps_base_layer_internal_flag);
        read_bool_or_return!(br, vps.vps_base_layer_available_flag);
        read_bits_or_return!(br, 6, vps.vps_max_layers_minus1);
        in_range_or_return!(vps.vps_max_layers_minus1, 0, 62);
        read_bits_or_return!(br, 3, vps.vps_max_sub_layers_minus1);
        in_range_or_return!(vps.vps_max_sub_layers_minus1, 0, MAX_SUB_LAYERS as i32 - 1);
        read_bool_or_return!(br, vps.vps_temporal_id_nesting_flag);
        skip_bits_or_return!(br, 16); // vps_reserved_0xffff_16bits
        let res = parse_profile_tier_level(
            br,
            true,
            vps.vps_max_sub_layers_minus1,
            &mut vps.profile_tier_level,
        );
        if res != H265NaluResult::Ok {
            return res;
        }

        let vps_sub_layer_ordering_info_present_flag;
        read_bool_or_return!(br, vps_sub_layer_ordering_info_present_flag);

        let max_sub = vps.vps_max_sub_layers_minus1;
        let first = if vps_sub_layer_ordering_info_present_flag {
            0
        } else {
            max_sub
        };
        for i in first..=max_sub {
            let i = i as usize;
            read_ue_i32!(br, vps.vps_max_dec_pic_buffering_minus1[i]);
            in_range_or_return!(vps.vps_max_dec_pic_buffering_minus1[i], 0, 15);
            read_ue_i32!(br, vps.vps_max_num_reorder_pics[i]);
            in_range_or_return!(
                vps.vps_max_num_reorder_pics[i],
                0,
                vps.vps_max_dec_pic_buffering_minus1[i]
            );
            if i > 0 {
                true_or_return!(
                    vps.vps_max_dec_pic_buffering_minus1[i]
                        >= vps.vps_max_dec_pic_buffering_minus1[i - 1]
                );
                true_or_return!(
                    vps.vps_max_num_reorder_pics[i] >= vps.vps_max_num_reorder_pics[i - 1]
                );
            }
            read_ue_i32!(br, vps.vps_max_latency_increase_plus1[i]);
        }
        if !vps_sub_layer_ordering_info_present_flag {
            let last = max_sub as usize;
            for i in 0..last {
                vps.vps_max_dec_pic_buffering_minus1[i] =
                    vps.vps_max_dec_pic_buffering_minus1[last];
                vps.vps_max_num_reorder_pics[i] = vps.vps_max_num_reorder_pics[last];
                vps.vps_max_latency_increase_plus1[i] = vps.vps_max_latency_increase_plus1[last];
            }
        }

        read_bits_or_return!(br, 6, vps.vps_max_layer_id);
        in_range_or_return!(vps.vps_max_layer_id, 0, 62);
        read_ue_i32!(br, vps.vps_num_layer_sets_minus1);
        in_range_or_return!(vps.vps_num_layer_sets_minus1, 0, 1023);
        let mut included_layer_ids_mask: u64 = 0;
        for _ in 1..=vps.vps_num_layer_sets_minus1 {
            for j in 0..=vps.vps_max_layer_id {
                let layer_id_included_flag;
                read_bool_or_return!(br, layer_id_included_flag);
                if layer_id_included_flag {
                    included_layer_ids_mask |= 1u64 << j;
                }
            }
        }

        let vps_timing_info_present_flag;
        read_bool_or_return!(br, vps_timing_info_present_flag);
        if vps_timing_info_present_flag {
            skip_bits_or_return!(br, 32); // vps_num_units_in_tick (!= 0)
            skip_bits_or_return!(br, 32); // vps_time_scale (!= 0)
            let vps_poc_proportional_to_timing_flag;
            read_bool_or_return!(br, vps_poc_proportional_to_timing_flag);
            if vps_poc_proportional_to_timing_flag {
                let mut _vps_num_ticks_poc_diff_one_minus1: i32 = 0;
                // Valid range is 0 to 2^32 - 2, which does not fit in an int.
                read_ue_i32!(br, _vps_num_ticks_poc_diff_one_minus1);
            }
            let vps_num_hrd_parameters: i32;
            read_ue_i32!(br, vps_num_hrd_parameters);
            in_range_or_return!(vps_num_hrd_parameters, 0, vps.vps_num_layer_sets_minus1 + 1);
            // 7.4.3.1: when cprms_present_flag[i] is 0, the parameters that are
            // common for all sub-layers are not present and are the same as
            // the ones of the (i - 1)-th hrd_parameters(), so they persist
            // across iterations.
            let mut nal_hrd_parameters_present_flag = false;
            let mut vcl_hrd_parameters_present_flag = false;
            let mut sub_pic_hrd_params_present_flag = false;
            for i in 0..vps_num_hrd_parameters {
                let hrd_layer_set_idx_i: i32;
                read_ue_i32!(br, hrd_layer_set_idx_i);
                in_range_or_return!(
                    hrd_layer_set_idx_i,
                    if vps.vps_base_layer_internal_flag {
                        0
                    } else {
                        1
                    },
                    vps.vps_num_layer_sets_minus1
                );
                let mut cprms_present_flag = true;
                if i > 0 {
                    read_bool_or_return!(br, cprms_present_flag);
                }

                // E.2.2 hrd_parameters().
                if cprms_present_flag {
                    read_bool_or_return!(br, nal_hrd_parameters_present_flag);
                    read_bool_or_return!(br, vcl_hrd_parameters_present_flag);
                    sub_pic_hrd_params_present_flag = false;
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
                for _ in 0..=vps.vps_max_sub_layers_minus1 {
                    let fixed_pic_rate_general_flag_j;
                    read_bool_or_return!(br, fixed_pic_rate_general_flag_j);
                    let mut fixed_pic_rate_within_cvs_flag_j = true;
                    if !fixed_pic_rate_general_flag_j {
                        read_bool_or_return!(br, fixed_pic_rate_within_cvs_flag_j);
                    }
                    let mut low_delay_hrd_flag_j = false;
                    if fixed_pic_rate_within_cvs_flag_j {
                        let mut _elemental_duration_in_tc_minus1: i32 = 0;
                        read_ue_i32!(br, _elemental_duration_in_tc_minus1);
                    } else {
                        read_bool_or_return!(br, low_delay_hrd_flag_j);
                    }
                    let mut cpb_cnt_minus1_j: i32 = 0;
                    if !low_delay_hrd_flag_j {
                        read_ue_i32!(br, cpb_cnt_minus1_j);
                        in_range_or_return!(cpb_cnt_minus1_j, 0, 31);
                    }
                    if nal_hrd_parameters_present_flag {
                        // E.2.3 sub_layer_hrd_parameters().
                        for _ in 0..cpb_cnt_minus1_j + 1 {
                            let mut _bit_rate_value_minus1_k: i32 = 0;
                            read_ue_i32!(br, _bit_rate_value_minus1_k);
                            let mut _cpb_size_value_minus1_k: i32 = 0;
                            read_ue_i32!(br, _cpb_size_value_minus1_k);
                            if sub_pic_hrd_params_present_flag {
                                let mut _cpb_size_du_value_minus1_k: i32 = 0;
                                read_ue_i32!(br, _cpb_size_du_value_minus1_k);
                                let mut _bit_rate_du_value_minus1_k: i32 = 0;
                                read_ue_i32!(br, _bit_rate_du_value_minus1_k);
                            }
                            skip_bits_or_return!(br, 1); // cbr_flag
                        }
                    }
                    if vcl_hrd_parameters_present_flag {
                        // E.2.3 sub_layer_hrd_parameters().
                        for _ in 0..cpb_cnt_minus1_j + 1 {
                            let mut _bit_rate_value_minus1_k: i32 = 0;
                            read_ue_i32!(br, _bit_rate_value_minus1_k);
                            let mut _cpb_size_value_minus1_k: i32 = 0;
                            read_ue_i32!(br, _cpb_size_value_minus1_k);
                            if sub_pic_hrd_params_present_flag {
                                let mut _cpb_size_du_value_minus1_k: i32 = 0;
                                read_ue_i32!(br, _cpb_size_du_value_minus1_k);
                                let mut _bit_rate_du_value_minus1_k: i32 = 0;
                                read_ue_i32!(br, _bit_rate_du_value_minus1_k);
                            }
                            skip_bits_or_return!(br, 1); // cbr_flag
                        }
                    }
                }
            }
        }

        // F.7.3.2.1 multi-layer video_parameter_set_rbsp().
        let vps_extension_flag;
        read_bool_or_return!(br, vps_extension_flag);
        if vps_extension_flag {
            byte_alignment!(br);
            // F.7.3.2.1.1 vps_extension().
            if vps.vps_max_layers_minus1 > 0 && vps.vps_base_layer_internal_flag {
                let mut profile_tier_level = H265ProfileTierLevel::default();
                let res = parse_profile_tier_level(
                    br,
                    false,
                    vps.vps_max_sub_layers_minus1,
                    &mut profile_tier_level,
                );
                if res != H265NaluResult::Ok {
                    return res;
                }
            }
            let splitting_flag;
            read_bool_or_return!(br, splitting_flag);
            let mut scalability_mask_flag = [false; 16];
            let mut num_scalability_types: i32 = 0;
            for flag in scalability_mask_flag.iter_mut() {
                read_bool_or_return!(br, *flag);
                num_scalability_types += *flag as i32;
            }
            let mut dimension_id_len_minus1 = [0i32; 16];
            let num_dimension_lengths = num_scalability_types - splitting_flag as i32;
            for slot in dimension_id_len_minus1
                .iter_mut()
                .take(num_dimension_lengths.max(0) as usize)
            {
                read_bits_or_return!(br, 3, *slot);
            }

            let mut dim_bit_offset = [0i32; 17];
            if splitting_flag {
                // Equation F-2.
                for j in 1..num_scalability_types.max(0) as usize {
                    dim_bit_offset[j] = dim_bit_offset[j - 1] + dimension_id_len_minus1[j - 1] + 1;
                }
                // F.7.4.3.1.1 dimension_id_len_minus1. The value is inferred
                // regardless of NumScalabilityTypes, but the index would be
                // negative if it were zero.
                if num_scalability_types != 0 {
                    let last = num_scalability_types as usize - 1;
                    dimension_id_len_minus1[last] = 5 - dim_bit_offset[last];
                }
                dim_bit_offset[num_scalability_types as usize] = 6;
                if num_scalability_types != 0 {
                    let last = num_scalability_types as usize - 1;
                    le_or_return!(dim_bit_offset[last], 5);
                }
            }

            let vps_nuh_layer_id_present_flag;
            read_bool_or_return!(br, vps_nuh_layer_id_present_flag);
            let max_layers_minus1 = std::cmp::min(62, vps.vps_max_layers_minus1);
            // F.7.4.3.1.1: layer_id_in_nuh[0] is inferred to be 0.
            let mut prev_layer_id: i32 = 0;
            let mut declared_layer_ids_mask: u64 = 1u64;
            let mut view_order_idx = [0i32; 63];
            let mut num_views: i32 = 1;
            for i in 1..=max_layers_minus1 {
                let iu = i as usize;
                let mut layer_id_in_nuh_i: i32 = i;
                if vps_nuh_layer_id_present_flag {
                    read_bits_or_return!(br, 6, layer_id_in_nuh_i);
                }
                if validate {
                    // F.7.4.3.1.1: layer_id_in_nuh[i] is strictly greater than
                    // layer_id_in_nuh[i - 1] and in the range 0 to 62. Some
                    // existing HEVC-with-alpha streams set vps_max_layer_id = 0
                    // with layer_id_in_nuh[1] = 1, so the bound is 62 here.
                    in_range_or_return!(layer_id_in_nuh_i, prev_layer_id + 1, 62);
                    prev_layer_id = layer_id_in_nuh_i;
                    declared_layer_ids_mask |= 1u64 << layer_id_in_nuh_i;
                }
                let mut dimension_id_i = [0i32; 16];
                if !splitting_flag {
                    for j in 0..num_scalability_types.max(0) as usize {
                        let bits = (dimension_id_len_minus1[j] + 1).max(0) as usize;
                        read_bits_or_return!(br, bits, dimension_id_i[j]);
                    }
                } else {
                    // F.7.4.3.1.1 dimension_id.
                    for j in 0..num_scalability_types.max(0) as usize {
                        dimension_id_i[j] = (layer_id_in_nuh_i
                            & ((1i32 << dim_bit_offset[j + 1]) - 1))
                            >> dim_bit_offset[j];
                    }
                }

                // F.7.4.3.1.1 dimension_id. The base layer is skipped, since
                // every dimension_id[0][j] is zero.
                let mut scalability_id_i = [0i32; 16];
                let mut dim_index = 0usize;
                for (sm_idx, flag) in scalability_mask_flag.iter().enumerate() {
                    if *flag {
                        scalability_id_i[sm_idx] = dimension_id_i[dim_index];
                        dim_index += 1;
                    }
                }

                if validate {
                    // F.7.4.3.1.1: ViewOrderIdx is ScalabilityId[i][1]. The
                    // distinct views give NumViews.
                    view_order_idx[iu] = scalability_id_i[1];
                    let mut is_new_view = true;
                    for j in 0..iu {
                        if view_order_idx[iu] == view_order_idx[j] {
                            is_new_view = false;
                            break;
                        }
                    }
                    if is_new_view {
                        num_views += 1;
                    }
                }

                if scalability_id_i[3] == 1 {
                    vps.aux_alpha_layer_id = layer_id_in_nuh_i;
                }
            }

            if validate {
                // The per-layer tables of vps_extension() are only defined for
                // layers declared in layer_id_in_nuh. A base layer set that
                // refers to an undeclared layer is rejected.
                true_or_return!((included_layer_ids_mask & !declared_layer_ids_mask) == 0);

                let view_id_len: i32;
                read_bits_or_return!(br, 4, view_id_len);
                if view_id_len > 0 {
                    for _ in 0..num_views {
                        skip_bits_or_return!(br, view_id_len); // view_id_val[i]
                    }
                }

                // F.7.4.3.1.1: direct_dependency_flag[i][j] and the transitive
                // DependencyFlag.
                let mut dependency_mask = [0u64; 63];
                let mut num_direct_ref_layers = [0i32; 63];
                for i in 1..=max_layers_minus1 as usize {
                    for j in 0..i {
                        let direct_dependency_flag;
                        read_bool_or_return!(br, direct_dependency_flag);
                        if direct_dependency_flag {
                            num_direct_ref_layers[i] += 1;
                            let inherited = (1u64 << j) | dependency_mask[j];
                            dependency_mask[i] |= inherited;
                        }
                    }
                }

                // F.7.4.3.1.1: NumIndependentLayers and NumLayersInTreePartition.
                let mut num_layers_in_tree_partition = [0i32; 63];
                let mut num_independent_layers: usize = 0;
                let mut assigned_layers_mask: u64 = 0;
                for (i, &direct_refs) in num_direct_ref_layers
                    .iter()
                    .enumerate()
                    .take(max_layers_minus1 as usize + 1)
                {
                    if direct_refs == 0 {
                        let mut tree_size: i32 = 1;
                        for (j, &mask) in dependency_mask
                            .iter()
                            .enumerate()
                            .take(max_layers_minus1 as usize + 1)
                            .skip(i + 1)
                        {
                            if (mask & (1u64 << i)) != 0
                                && (assigned_layers_mask & (1u64 << j)) == 0
                            {
                                assigned_layers_mask |= 1u64 << j;
                                tree_size += 1;
                            }
                        }
                        num_layers_in_tree_partition[num_independent_layers] = tree_size;
                        num_independent_layers += 1;
                    }
                }

                let mut num_add_layer_sets: i32 = 0;
                if num_independent_layers > 1 {
                    read_ue_i32!(br, num_add_layer_sets);
                    in_range_or_return!(num_add_layer_sets, 0, 1023);
                }
                for _ in 0..num_add_layer_sets {
                    let mut num_layers_in_add_layer_set: i32 = 0;
                    for &tree_partition in num_layers_in_tree_partition
                        .iter()
                        .take(num_independent_layers)
                        .skip(1)
                    {
                        // F.7.3.2.1.1: u(v) where v is the bit width of
                        // NumLayersInTreePartition[j].
                        let bits = bit_width(tree_partition as u32);
                        let highest_layer_idx_plus1: i32;
                        read_bits_or_return!(br, bits, highest_layer_idx_plus1);
                        in_range_or_return!(highest_layer_idx_plus1, 0, tree_partition);
                        num_layers_in_add_layer_set += highest_layer_idx_plus1;
                    }
                    // Each layer set row in LayerSetLayerIdList has
                    // vps_max_layer_id + 1 entries. Additional layer sets that
                    // exceed that width are rejected.
                    le_or_return!(num_layers_in_add_layer_set, vps.vps_max_layer_id + 1);
                }
            }
        }

        // If a VPS with the same id already exists, it is replaced.
        *vps_id = vps.vps_video_parameter_set_id;
        self.active_vps.insert(*vps_id, vps);

        H265NaluResult::Ok
    }

    /// `ParseSPS`: parses an SPS NAL unit that the NAL unit parser has found,
    /// and stores it. `sps_id` is set to the id of the SPS, or to -1 on error.
    pub fn parse_sps(&mut self, sps_id: &mut i32) -> H265NaluResult {
        // 7.4.3.2
        *sps_id = -1;
        let validate = self.validate_extended_bitstream;
        let mut sps = H265SPS::default();
        let br = self.nalu.bit_reader();

        read_bits_or_return!(br, 4, sps.sps_video_parameter_set_id);
        in_range_or_return!(sps.sps_video_parameter_set_id, 0, 15);
        read_bits_or_return!(br, 3, sps.sps_max_sub_layers_minus1);
        in_range_or_return!(sps.sps_max_sub_layers_minus1, 0, 6);
        read_bool_or_return!(br, sps.sps_temporal_id_nesting_flag);

        let res = parse_profile_tier_level(
            br,
            true,
            sps.sps_max_sub_layers_minus1,
            &mut sps.profile_tier_level,
        );
        if res != H265NaluResult::Ok {
            return res;
        }

        read_ue_i32!(br, sps.sps_seq_parameter_set_id);
        in_range_or_return!(sps.sps_seq_parameter_set_id, 0, 15);
        read_ue_i32!(br, sps.chroma_format_idc);
        in_range_or_return!(sps.chroma_format_idc, 0, 3);
        if sps.chroma_format_idc == 3 {
            read_bool_or_return!(br, sps.separate_colour_plane_flag);
        }
        sps.chroma_array_type = if sps.separate_colour_plane_flag {
            0
        } else {
            sps.chroma_format_idc
        };
        // Table 6-1.
        if sps.chroma_format_idc == 1 {
            sps.sub_width_c = 2;
            sps.sub_height_c = 2;
        } else if sps.chroma_format_idc == 2 {
            sps.sub_width_c = 2;
            sps.sub_height_c = 1;
        } else {
            sps.sub_width_c = 1;
            sps.sub_height_c = 1;
        }
        read_ue_i32!(br, sps.pic_width_in_luma_samples);
        read_ue_i32!(br, sps.pic_height_in_luma_samples);
        // A.4.1 restricts each frame dimension to Sqrt(MaxLumaPs * 8). Only
        // dimensions that no level allows are rejected, since streams in the
        // wild are known to understate the level.
        const MAX_LUMA_SAMPLES_PER_DIMENSION: i32 = 33776; // Level 7.2.
        in_range_or_return!(
            sps.pic_width_in_luma_samples,
            1,
            MAX_LUMA_SAMPLES_PER_DIMENSION
        );
        in_range_or_return!(
            sps.pic_height_in_luma_samples,
            1,
            MAX_LUMA_SAMPLES_PER_DIMENSION
        );

        // Equation A-2: max_dpb_size.
        let max_luma_ps = sps.profile_tier_level.get_max_luma_ps();
        let Some(pic_size_in_samples_y) = sps
            .pic_height_in_luma_samples
            .checked_mul(sps.pic_width_in_luma_samples)
        else {
            return H265NaluResult::InvalidStream;
        };
        let max_dpb_pic_buf = sps.profile_tier_level.get_dpb_max_pic_buf();
        if pic_size_in_samples_y <= (max_luma_ps >> 2) {
            sps.max_dpb_size = std::cmp::min(4 * max_dpb_pic_buf, MAX_DPB_SIZE);
        } else if pic_size_in_samples_y <= (max_luma_ps >> 1) {
            sps.max_dpb_size = std::cmp::min(2 * max_dpb_pic_buf, MAX_DPB_SIZE);
        } else if pic_size_in_samples_y <= ((3 * max_luma_ps) >> 2) {
            sps.max_dpb_size = std::cmp::min((4 * max_dpb_pic_buf) / 3, MAX_DPB_SIZE);
        } else {
            sps.max_dpb_size = max_dpb_pic_buf;
        }

        let conformance_window_flag;
        read_bool_or_return!(br, conformance_window_flag);
        if conformance_window_flag {
            read_ue_i32!(br, sps.conf_win_left_offset);
            read_ue_i32!(br, sps.conf_win_right_offset);
            read_ue_i32!(br, sps.conf_win_top_offset);
            read_ue_i32!(br, sps.conf_win_bottom_offset);
            let Some(width_crop) = sps
                .conf_win_left_offset
                .checked_add(sps.conf_win_right_offset)
                .and_then(|v| v.checked_mul(sps.sub_width_c))
            else {
                return H265NaluResult::InvalidStream;
            };
            true_or_return!(width_crop < sps.pic_width_in_luma_samples);
            let Some(height_crop) = sps
                .conf_win_top_offset
                .checked_add(sps.conf_win_bottom_offset)
                .and_then(|v| v.checked_mul(sps.sub_height_c))
            else {
                return H265NaluResult::InvalidStream;
            };
            true_or_return!(height_crop < sps.pic_height_in_luma_samples);
        }
        read_ue_i32!(br, sps.bit_depth_luma_minus8);
        in_range_or_return!(sps.bit_depth_luma_minus8, 0, 8);
        sps.bit_depth_y = sps.bit_depth_luma_minus8 + 8;
        read_ue_i32!(br, sps.bit_depth_chroma_minus8);
        in_range_or_return!(sps.bit_depth_chroma_minus8, 0, 8);
        sps.bit_depth_c = sps.bit_depth_chroma_minus8 + 8;
        read_ue_i32!(br, sps.log2_max_pic_order_cnt_lsb_minus4);
        in_range_or_return!(sps.log2_max_pic_order_cnt_lsb_minus4, 0, 12);
        sps.max_pic_order_cnt_lsb = 1 << (sps.log2_max_pic_order_cnt_lsb_minus4 + 4);

        let sps_sub_layer_ordering_info_present_flag;
        read_bool_or_return!(br, sps_sub_layer_ordering_info_present_flag);
        let max_sub = sps.sps_max_sub_layers_minus1;
        let first = if sps_sub_layer_ordering_info_present_flag {
            0
        } else {
            max_sub
        };
        for i in first..=max_sub {
            let i = i as usize;
            read_ue_i32!(br, sps.sps_max_dec_pic_buffering_minus1[i]);
            in_range_or_return!(
                sps.sps_max_dec_pic_buffering_minus1[i],
                0,
                sps.max_dpb_size as i32 - 1
            );
            read_ue_i32!(br, sps.sps_max_num_reorder_pics[i]);
            in_range_or_return!(
                sps.sps_max_num_reorder_pics[i],
                0,
                sps.sps_max_dec_pic_buffering_minus1[i]
            );
            if i > 0 {
                true_or_return!(
                    sps.sps_max_dec_pic_buffering_minus1[i]
                        >= sps.sps_max_dec_pic_buffering_minus1[i - 1]
                );
                true_or_return!(
                    sps.sps_max_num_reorder_pics[i] >= sps.sps_max_num_reorder_pics[i - 1]
                );
            }
            read_ue_or_return!(br, sps.sps_max_latency_increase_plus1[i]);
            in_range_or_return!(sps.sps_max_latency_increase_plus1[i], 0, 0xFFFF_FFFE);
        }
        if !sps_sub_layer_ordering_info_present_flag {
            // Fill in the default values for the other sub-layers.
            let last = max_sub as usize;
            for i in 0..last {
                sps.sps_max_dec_pic_buffering_minus1[i] =
                    sps.sps_max_dec_pic_buffering_minus1[last];
                sps.sps_max_num_reorder_pics[i] = sps.sps_max_num_reorder_pics[last];
                sps.sps_max_latency_increase_plus1[i] = sps.sps_max_latency_increase_plus1[last];
            }
        }

        // Equation 7-9: SpsMaxLatencyPictures.
        for i in 0..=max_sub as usize {
            if sps.sps_max_latency_increase_plus1[i] != 0 {
                sps.sps_max_latency_pictures[i] = (sps.sps_max_num_reorder_pics[i] as u32)
                    .wrapping_add(sps.sps_max_latency_increase_plus1[i])
                    .wrapping_sub(1);
            } else {
                sps.sps_max_latency_pictures[i] = 0;
            }
        }

        read_ue_i32!(br, sps.log2_min_luma_coding_block_size_minus3);
        in_range_if_or_return!(sps.log2_min_luma_coding_block_size_minus3, 0, 3, validate);
        read_ue_i32!(br, sps.log2_diff_max_min_luma_coding_block_size);

        let min_cb_log2_size_y = sps.log2_min_luma_coding_block_size_minus3.wrapping_add(3);
        let Some(ctb_log2_size_y) =
            min_cb_log2_size_y.checked_add(sps.log2_diff_max_min_luma_coding_block_size)
        else {
            return H265NaluResult::InvalidStream;
        };
        sps.ctb_log2_size_y = ctb_log2_size_y;
        in_range_if_or_return!(sps.ctb_log2_size_y, 4, 6, validate);
        let Some(min_cb_size_y) = checked_pow2(min_cb_log2_size_y) else {
            return H265NaluResult::InvalidStream;
        };
        let Some(ctb_size_y) = checked_pow2(sps.ctb_log2_size_y) else {
            return H265NaluResult::InvalidStream;
        };
        // ClampCeil of the float division.
        sps.pic_width_in_ctbs_y =
            ((sps.pic_width_in_luma_samples as f32) / (ctb_size_y as f32)).ceil() as i32;
        sps.pic_height_in_ctbs_y =
            ((sps.pic_height_in_luma_samples as f32) / (ctb_size_y as f32)).ceil() as i32;
        let Some(pic_size_in_ctbs_y) = sps
            .pic_width_in_ctbs_y
            .checked_mul(sps.pic_height_in_ctbs_y)
        else {
            return H265NaluResult::InvalidStream;
        };
        sps.pic_size_in_ctbs_y = pic_size_in_ctbs_y;
        true_or_return!(sps.pic_size_in_ctbs_y > 0);

        true_or_return!(sps.pic_width_in_luma_samples % min_cb_size_y == 0);
        true_or_return!(sps.pic_height_in_luma_samples % min_cb_size_y == 0);
        read_ue_i32!(br, sps.log2_min_luma_transform_block_size_minus2);
        true_or_return!(
            sps.log2_min_luma_transform_block_size_minus2 < min_cb_log2_size_y.wrapping_sub(2)
        );
        let min_tb_log2_size_y = sps
            .log2_min_luma_transform_block_size_minus2
            .wrapping_add(2);
        read_ue_i32!(br, sps.log2_diff_max_min_luma_transform_block_size);
        true_or_return!(
            sps.log2_diff_max_min_luma_transform_block_size
                <= std::cmp::min(sps.ctb_log2_size_y, 5).wrapping_sub(min_tb_log2_size_y)
        );
        read_ue_i32!(br, sps.max_transform_hierarchy_depth_inter);
        in_range_or_return!(
            sps.max_transform_hierarchy_depth_inter,
            0,
            sps.ctb_log2_size_y.wrapping_sub(min_tb_log2_size_y)
        );
        read_ue_i32!(br, sps.max_transform_hierarchy_depth_intra);
        in_range_or_return!(
            sps.max_transform_hierarchy_depth_intra,
            0,
            sps.ctb_log2_size_y.wrapping_sub(min_tb_log2_size_y)
        );
        read_bool_or_return!(br, sps.scaling_list_enabled_flag);
        if sps.scaling_list_enabled_flag {
            read_bool_or_return!(br, sps.sps_scaling_list_data_present_flag);
        }
        if sps.sps_scaling_list_data_present_flag {
            let res = parse_scaling_list_data(br, &mut sps.scaling_list_data);
            if res != H265NaluResult::Ok {
                return res;
            }
        } else {
            // Fill it in with the default values.
            for size_id in 0..4usize {
                let step = if size_id == 3 { 3 } else { 1 };
                for matrix_id in (0..6usize).step_by(step) {
                    fill_in_default_scaling_list_data(
                        &mut sps.scaling_list_data,
                        size_id,
                        matrix_id,
                    );
                }
            }
        }
        read_bool_or_return!(br, sps.amp_enabled_flag);
        read_bool_or_return!(br, sps.sample_adaptive_offset_enabled_flag);
        read_bool_or_return!(br, sps.pcm_enabled_flag);
        if sps.pcm_enabled_flag {
            read_bits_or_return!(br, 4, sps.pcm_sample_bit_depth_luma_minus1);
            true_or_return!(sps.pcm_sample_bit_depth_luma_minus1 < sps.bit_depth_y);
            read_bits_or_return!(br, 4, sps.pcm_sample_bit_depth_chroma_minus1);
            true_or_return!(sps.pcm_sample_bit_depth_chroma_minus1 < sps.bit_depth_c);
            read_ue_i32!(br, sps.log2_min_pcm_luma_coding_block_size_minus3);
            in_range_or_return!(sps.log2_min_pcm_luma_coding_block_size_minus3, 0, 2);
            let log2_min_ipcm_cb_size_y = sps.log2_min_pcm_luma_coding_block_size_minus3 + 3;
            in_range_or_return!(
                log2_min_ipcm_cb_size_y,
                std::cmp::min(min_cb_log2_size_y, 5),
                std::cmp::min(sps.ctb_log2_size_y, 5)
            );
            read_ue_i32!(br, sps.log2_diff_max_min_pcm_luma_coding_block_size);
            true_or_return!(
                sps.log2_diff_max_min_pcm_luma_coding_block_size
                    <= std::cmp::min(sps.ctb_log2_size_y, 5).wrapping_sub(log2_min_ipcm_cb_size_y)
            );
            read_bool_or_return!(br, sps.pcm_loop_filter_disabled_flag);
        }
        read_ue_i32!(br, sps.num_short_term_ref_pic_sets);
        in_range_or_return!(
            sps.num_short_term_ref_pic_sets,
            0,
            MAX_SHORT_TERM_REF_PIC_SETS as i32
        );
        for i in 0..sps.num_short_term_ref_pic_sets as usize {
            let mut st_ref_pic_set = H265StRefPicSet::default();
            let res = parse_st_ref_pic_set(br, i as i32, &sps, &mut st_ref_pic_set, false);
            if res != H265NaluResult::Ok {
                return res;
            }
            sps.st_ref_pic_set[i] = st_ref_pic_set;
        }
        read_bool_or_return!(br, sps.long_term_ref_pics_present_flag);
        if sps.long_term_ref_pics_present_flag {
            read_ue_i32!(br, sps.num_long_term_ref_pics_sps);
            in_range_or_return!(
                sps.num_long_term_ref_pics_sps,
                0,
                MAX_LONG_TERM_REF_PIC_SETS as i32
            );
            for i in 0..sps.num_long_term_ref_pics_sps as usize {
                read_bits_or_return!(
                    br,
                    sps.log2_max_pic_order_cnt_lsb_minus4 + 4,
                    sps.lt_ref_pic_poc_lsb_sps[i]
                );
                read_bool_or_return!(br, sps.used_by_curr_pic_lt_sps_flag[i]);
            }
        }
        read_bool_or_return!(br, sps.sps_temporal_mvp_enabled_flag);
        read_bool_or_return!(br, sps.strong_intra_smoothing_enabled_flag);
        read_bool_or_return!(br, sps.vui_parameters_present_flag);
        if sps.vui_parameters_present_flag {
            let mut vui = H265VUIParameters::default();
            let res = parse_vui_parameters(br, validate, &sps, &mut vui);
            if res != H265NaluResult::Ok {
                return res;
            }
            sps.vui_parameters = vui;
            // Verify the cropping parameters. The conformance window ranges
            // were verified above.
            let Some(width_crop) = sps
                .conf_win_left_offset
                .checked_add(sps.conf_win_right_offset)
                .and_then(|v| v.checked_add(sps.vui_parameters.def_disp_win_left_offset))
                .and_then(|v| v.checked_add(sps.vui_parameters.def_disp_win_right_offset))
                .and_then(|v| v.checked_mul(sps.sub_width_c))
            else {
                return H265NaluResult::InvalidStream;
            };
            true_or_return!(width_crop < sps.pic_width_in_luma_samples);
            let Some(height_crop) = sps
                .conf_win_top_offset
                .checked_add(sps.conf_win_bottom_offset)
                .and_then(|v| v.checked_add(sps.vui_parameters.def_disp_win_top_offset))
                .and_then(|v| v.checked_add(sps.vui_parameters.def_disp_win_bottom_offset))
                .and_then(|v| v.checked_mul(sps.sub_height_c))
            else {
                return H265NaluResult::InvalidStream;
            };
            true_or_return!(height_crop < sps.pic_height_in_luma_samples);
        }

        read_bool_or_return!(br, sps.sps_extension_present_flag);
        if sps.sps_extension_present_flag {
            read_bool_or_return!(br, sps.sps_range_extension_flag);
            read_bool_or_return!(br, sps.sps_multilayer_extension_flag);
            read_bool_or_return!(br, sps.sps_3d_extension_flag);
            read_bool_or_return!(br, sps.sps_scc_extension_flag);
            skip_bits_or_return!(br, 4); // sps_extension_4bits
        }
        if sps.sps_range_extension_flag {
            read_bool_or_return!(br, sps.transform_skip_rotation_enabled_flag);
            read_bool_or_return!(br, sps.transform_skip_context_enabled_flag);
            read_bool_or_return!(br, sps.implicit_rdpcm_enabled_flag);
            read_bool_or_return!(br, sps.explicit_rdpcm_enabled_flag);
            read_bool_or_return!(br, sps.extended_precision_processing_flag);
            read_bool_or_return!(br, sps.intra_smoothing_disabled_flag);
            read_bool_or_return!(br, sps.high_precision_offsets_enabled_flag);
            read_bool_or_return!(br, sps.persistent_rice_adaptation_enabled_flag);
            read_bool_or_return!(br, sps.cabac_bypass_alignment_enabled_flag);
        }
        if sps.sps_3d_extension_flag {
            // HEVC 3D extension is not supported.
            return H265NaluResult::InvalidStream;
        }
        if sps.sps_scc_extension_flag {
            // HEVC SCC extension is not supported.
            return H265NaluResult::InvalidStream;
        }

        sps.wp_offset_half_range_y = 1
            << (if sps.high_precision_offsets_enabled_flag {
                sps.bit_depth_luma_minus8 + 7
            } else {
                7
            });
        sps.wp_offset_half_range_c = 1
            << (if sps.high_precision_offsets_enabled_flag {
                sps.bit_depth_chroma_minus8 + 7
            } else {
                7
            });

        // If an SPS with the same id already exists, it is replaced.
        *sps_id = sps.sps_seq_parameter_set_id;

        if validate {
            let changed = match self.active_sps.get(sps_id) {
                Some(existing) => *existing != sps,
                None => true,
            };
            if changed {
                // The dependent PPSes were validated against the old SPS, which
                // is no longer guaranteed to hold under the new one.
                let id = *sps_id;
                self.active_pps
                    .retain(|_, pps| pps.pps_seq_parameter_set_id != id);
            }
        }

        self.active_sps.insert(*sps_id, sps);

        H265NaluResult::Ok
    }

    /// `ParsePPS`: parses a PPS NAL unit that the NAL unit parser has found,
    /// and stores it. `pps_id` is set to the id of the PPS, or to -1 on error.
    pub fn parse_pps(&mut self, _nalu: &H265Nalu<'a>, pps_id: &mut i32) -> H265NaluResult {
        // 7.4.3.3
        *pps_id = -1;
        // Set these defaults if they are not present here.
        let mut pps = H265PPS {
            uniform_spacing_flag: true,
            loop_filter_across_tiles_enabled_flag: true,
            ..Default::default()
        };

        let br = self.nalu.bit_reader();

        // 7.4.3.3.1
        read_ue_i32!(br, pps.pps_pic_parameter_set_id);
        in_range_or_return!(pps.pps_pic_parameter_set_id, 0, 63);
        read_ue_i32!(br, pps.pps_seq_parameter_set_id);
        in_range_or_return!(pps.pps_seq_parameter_set_id, 0, 15);
        let Some(sps) = self.active_sps.get(&pps.pps_seq_parameter_set_id) else {
            return H265NaluResult::MissingParameterSet;
        };
        read_bool_or_return!(br, pps.dependent_slice_segments_enabled_flag);
        read_bool_or_return!(br, pps.output_flag_present_flag);
        read_bits_or_return!(br, 3, pps.num_extra_slice_header_bits);
        read_bool_or_return!(br, pps.sign_data_hiding_enabled_flag);
        read_bool_or_return!(br, pps.cabac_init_present_flag);
        read_ue_i32!(br, pps.num_ref_idx_l0_default_active_minus1);
        in_range_or_return!(
            pps.num_ref_idx_l0_default_active_minus1,
            0,
            MAX_REF_IDX_ACTIVE as i32 - 1
        );
        read_ue_i32!(br, pps.num_ref_idx_l1_default_active_minus1);
        in_range_or_return!(
            pps.num_ref_idx_l1_default_active_minus1,
            0,
            MAX_REF_IDX_ACTIVE as i32 - 1
        );
        read_se_or_return!(br, pps.init_qp_minus26);
        pps.qp_bd_offset_y = 6 * sps.bit_depth_luma_minus8;
        in_range_or_return!(pps.init_qp_minus26, -(26 + pps.qp_bd_offset_y), 25);
        read_bool_or_return!(br, pps.constrained_intra_pred_flag);
        read_bool_or_return!(br, pps.transform_skip_enabled_flag);
        read_bool_or_return!(br, pps.cu_qp_delta_enabled_flag);
        if pps.cu_qp_delta_enabled_flag {
            read_ue_i32!(br, pps.diff_cu_qp_delta_depth);
            in_range_or_return!(
                pps.diff_cu_qp_delta_depth,
                0,
                sps.log2_diff_max_min_luma_coding_block_size
            );
        }
        read_se_or_return!(br, pps.pps_cb_qp_offset);
        in_range_or_return!(pps.pps_cb_qp_offset, -12, 12);
        read_se_or_return!(br, pps.pps_cr_qp_offset);
        in_range_or_return!(pps.pps_cr_qp_offset, -12, 12);
        read_bool_or_return!(br, pps.pps_slice_chroma_qp_offsets_present_flag);
        read_bool_or_return!(br, pps.weighted_pred_flag);
        read_bool_or_return!(br, pps.weighted_bipred_flag);
        read_bool_or_return!(br, pps.transquant_bypass_enabled_flag);
        read_bool_or_return!(br, pps.tiles_enabled_flag);
        read_bool_or_return!(br, pps.entropy_coding_sync_enabled_flag);
        if pps.tiles_enabled_flag {
            read_ue_i32!(br, pps.num_tile_columns_minus1);
            in_range_or_return!(pps.num_tile_columns_minus1, 0, sps.pic_width_in_ctbs_y - 1);
            true_or_return!(
                pps.num_tile_columns_minus1 < H265PPS::MAX_NUM_TILE_COLUMN_WIDTH as i32
            );
            read_ue_i32!(br, pps.num_tile_rows_minus1);
            in_range_or_return!(pps.num_tile_rows_minus1, 0, sps.pic_height_in_ctbs_y - 1);
            true_or_return!(pps.num_tile_columns_minus1 != 0 || pps.num_tile_rows_minus1 != 0);
            true_or_return!(pps.num_tile_rows_minus1 < H265PPS::MAX_NUM_TILE_ROW_HEIGHT as i32);
            read_bool_or_return!(br, pps.uniform_spacing_flag);
            if !pps.uniform_spacing_flag {
                let cols = pps.num_tile_columns_minus1 as usize;
                pps.column_width_minus1[cols] = sps.pic_width_in_ctbs_y - 1;
                for i in 0..cols {
                    read_ue_i32!(br, pps.column_width_minus1[i]);
                    in_range_or_return!(
                        pps.column_width_minus1[i],
                        0,
                        pps.column_width_minus1[cols] - 1
                    );
                    pps.column_width_minus1[cols] -= pps.column_width_minus1[i] + 1;
                }
                let rows = pps.num_tile_rows_minus1 as usize;
                pps.row_height_minus1[rows] = sps.pic_height_in_ctbs_y - 1;
                for i in 0..rows {
                    read_ue_i32!(br, pps.row_height_minus1[i]);
                    in_range_or_return!(
                        pps.row_height_minus1[i],
                        0,
                        pps.row_height_minus1[rows] - 1
                    );
                    pps.row_height_minus1[rows] -= pps.row_height_minus1[i] + 1;
                }
            }
            read_bool_or_return!(br, pps.loop_filter_across_tiles_enabled_flag);
        }
        read_bool_or_return!(br, pps.pps_loop_filter_across_slices_enabled_flag);
        read_bool_or_return!(br, pps.deblocking_filter_control_present_flag);
        if pps.deblocking_filter_control_present_flag {
            read_bool_or_return!(br, pps.deblocking_filter_override_enabled_flag);
            read_bool_or_return!(br, pps.pps_deblocking_filter_disabled_flag);
            if !pps.pps_deblocking_filter_disabled_flag {
                read_se_or_return!(br, pps.pps_beta_offset_div2);
                in_range_or_return!(pps.pps_beta_offset_div2, -6, 6);
                read_se_or_return!(br, pps.pps_tc_offset_div2);
                in_range_or_return!(pps.pps_tc_offset_div2, -6, 6);
            }
        }
        read_bool_or_return!(br, pps.pps_scaling_list_data_present_flag);
        if pps.pps_scaling_list_data_present_flag {
            let res = parse_scaling_list_data(br, &mut pps.scaling_list_data);
            if res != H265NaluResult::Ok {
                return res;
            }
        }
        read_bool_or_return!(br, pps.lists_modification_present_flag);
        read_ue_i32!(br, pps.log2_parallel_merge_level_minus2);
        in_range_or_return!(
            pps.log2_parallel_merge_level_minus2,
            0,
            sps.ctb_log2_size_y.wrapping_sub(2)
        );
        read_bool_or_return!(br, pps.slice_segment_header_extension_present_flag);
        read_bool_or_return!(br, pps.pps_extension_present_flag);
        if pps.pps_extension_present_flag {
            read_bool_or_return!(br, pps.pps_range_extension_flag);
            read_bool_or_return!(br, pps.pps_multilayer_extension_flag);
            read_bool_or_return!(br, pps.pps_3d_extension_flag);
            read_bool_or_return!(br, pps.pps_scc_extension_flag);
            skip_bits_or_return!(br, 4); // pps_extension_4bits
        }

        if pps.pps_range_extension_flag {
            if pps.transform_skip_enabled_flag {
                read_ue_i32!(br, pps.log2_max_transform_skip_block_size_minus2);
                in_range_or_return!(pps.log2_max_transform_skip_block_size_minus2, 0, 3);
            }
            read_bool_or_return!(br, pps.cross_component_prediction_enabled_flag);
            read_bool_or_return!(br, pps.chroma_qp_offset_list_enabled_flag);
            if pps.chroma_qp_offset_list_enabled_flag {
                read_ue_i32!(br, pps.diff_cu_chroma_qp_offset_depth);
                in_range_or_return!(
                    pps.diff_cu_chroma_qp_offset_depth,
                    0,
                    sps.log2_diff_max_min_luma_coding_block_size
                );
                read_ue_i32!(br, pps.chroma_qp_offset_list_len_minus1);
                in_range_or_return!(pps.chroma_qp_offset_list_len_minus1, 0, 5);
                for i in 0..=pps.chroma_qp_offset_list_len_minus1 as usize {
                    read_se_or_return!(br, pps.cb_qp_offset_list[i]);
                    in_range_or_return!(pps.cb_qp_offset_list[i], -12, 12);
                    read_se_or_return!(br, pps.cr_qp_offset_list[i]);
                    in_range_or_return!(pps.cr_qp_offset_list[i], -12, 12);
                }
            }
            read_ue_i32!(br, pps.log2_sao_offset_scale_luma);
            in_range_or_return!(
                pps.log2_sao_offset_scale_luma,
                0,
                std::cmp::max(sps.bit_depth_luma_minus8 - 2, 0)
            );
            read_ue_i32!(br, pps.log2_sao_offset_scale_chroma);
            in_range_or_return!(
                pps.log2_sao_offset_scale_chroma,
                0,
                std::cmp::max(sps.bit_depth_chroma_minus8 - 2, 0)
            );
        }
        if pps.pps_3d_extension_flag {
            // HEVC 3D extension is not supported.
            return H265NaluResult::InvalidStream;
        }
        if pps.pps_scc_extension_flag {
            // HEVC SCC extension is not supported.
            return H265NaluResult::InvalidStream;
        }

        // If a PPS with the same id already exists, it is replaced.
        *pps_id = pps.pps_pic_parameter_set_id;
        self.active_pps.insert(*pps_id, pps);

        H265NaluResult::Ok
    }

    /// `ParseSliceHeaderForPictureParameterSets`: parses the start of a slice
    /// header, to find the PPS id that it uses.
    pub fn parse_slice_header_for_picture_parameter_sets(
        &mut self,
        nalu: &H265Nalu<'a>,
        pps_id: Option<&mut i32>,
    ) -> H265NaluResult {
        // 7.4.7 Slice segment header.
        let mut shdr = H265SliceHeader::default();
        let br = self.nalu.bit_reader();
        read_bool_or_return!(br, shdr.first_slice_segment_in_pic_flag);
        shdr.irap_pic = nalu.nal_unit_type >= H265Nalu::BLA_W_LP
            && nalu.nal_unit_type <= H265Nalu::RSV_IRAP_VCL23;
        if shdr.irap_pic {
            read_bool_or_return!(br, shdr.no_output_of_prior_pics_flag);
        }
        read_ue_i32!(br, shdr.slice_pic_parameter_set_id);
        in_range_or_return!(shdr.slice_pic_parameter_set_id, 0, 63);
        if let Some(pps_id) = pps_id {
            *pps_id = shdr.slice_pic_parameter_set_id;
        }

        H265NaluResult::Ok
    }

    /// `ParseSliceHeader`: parses a slice header of the NAL unit that the NAL
    /// unit parser has found. `prior_shdr` is the last slice header parsed, in
    /// decoding order, for a dependent slice segment. It is an error for a
    /// dependent slice segment to have none.
    pub fn parse_slice_header(
        &mut self,
        nalu: &H265Nalu<'a>,
        shdr: &mut H265SliceHeader<'a>,
        prior_shdr: Option<&H265SliceHeader<'a>>,
    ) -> H265NaluResult {
        // 7.4.7 Slice segment header.
        let validate = self.validate_extended_bitstream;
        shdr.nal_unit_type = nalu.nal_unit_type;
        shdr.nalu_data = nalu.data;
        shdr.nalu_size = nalu.data.len();
        shdr.temporal_id = nalu.nuh_temporal_id_plus1 - 1;
        shdr.nuh_layer_id = nalu.nuh_layer_id;

        let br = self.nalu.bit_reader();
        read_bool_or_return!(br, shdr.first_slice_segment_in_pic_flag);
        shdr.irap_pic = shdr.nal_unit_type >= H265Nalu::BLA_W_LP
            && shdr.nal_unit_type <= H265Nalu::RSV_IRAP_VCL23;
        if shdr.irap_pic {
            read_bool_or_return!(br, shdr.no_output_of_prior_pics_flag);
        }
        read_ue_i32!(br, shdr.slice_pic_parameter_set_id);
        in_range_or_return!(shdr.slice_pic_parameter_set_id, 0, 63);
        let Some(pps) = self.active_pps.get(&shdr.slice_pic_parameter_set_id) else {
            return H265NaluResult::MissingParameterSet;
        };
        let Some(sps) = self.active_sps.get(&pps.pps_seq_parameter_set_id) else {
            // The PPS was validated against its SPS when it was parsed.
            return H265NaluResult::MissingParameterSet;
        };

        // Workaround for crbug.com/369963046: Apple encoders produce L1T2
        // streams with sps_max_sub_layers_minus1 = 0.
        let clamped_temporal_id = std::cmp::min(shdr.temporal_id, sps.sps_max_sub_layers_minus1);
        let Some(max_dec_pic_buffering_minus1) = usize::try_from(clamped_temporal_id)
            .ok()
            .and_then(|idx| sps.sps_max_dec_pic_buffering_minus1.get(idx))
            .copied()
        else {
            // A temporal ID of -1 comes from a nuh_temporal_id_plus1 of 0,
            // which the spec does not allow.
            return H265NaluResult::InvalidStream;
        };

        if !shdr.first_slice_segment_in_pic_flag {
            if validate && prior_shdr.is_none() {
                // The first slice segment in a picture must have
                // first_slice_segment_in_pic_flag equal to 1.
                return H265NaluResult::InvalidStream;
            }
            if pps.dependent_slice_segments_enabled_flag {
                read_bool_or_return!(br, shdr.dependent_slice_segment_flag);
            }
            // CHECK_GT in C++. Here it is an error.
            if sps.pic_size_in_ctbs_y <= 0 {
                return H265NaluResult::InvalidStream;
            }
            read_bits_or_return!(
                br,
                bit_width((sps.pic_size_in_ctbs_y - 1) as u32),
                shdr.slice_segment_address
            );
            in_range_or_return!(shdr.slice_segment_address, 0, sps.pic_size_in_ctbs_y - 1);
        }
        if shdr.dependent_slice_segment_flag {
            let Some(prior) = prior_shdr else {
                // A dependent slice needs the prior slice data.
                return H265NaluResult::InvalidStream;
            };

            // 7.4.7.1.
            if shdr.nuh_layer_id != prior.nuh_layer_id {
                // A dependent slice segment must have the same nuh_layer_id as
                // the prior slice.
                return H265NaluResult::InvalidStream;
            }

            // Copy everything from slice_type on. This is the dependent slice
            // data that is not parsed below.
            shdr.copy_dependent_slice_data_from(prior);

            // Validate the fields whose conditions depend on what is parsed
            // in this slice.
            if (shdr.irap_pic || max_dec_pic_buffering_minus1 == 0) && nalu.nuh_layer_id == 0 {
                true_or_return!(shdr.slice_type == H265SliceHeader::SLICE_TYPE_I);
            }
        } else {
            // Set these defaults if they are not present here.
            shdr.pic_output_flag = true;
            shdr.num_ref_idx_l0_active_minus1 = pps.num_ref_idx_l0_default_active_minus1;
            shdr.num_ref_idx_l1_active_minus1 = pps.num_ref_idx_l1_default_active_minus1;
            shdr.collocated_from_l0_flag = true;
            shdr.slice_deblocking_filter_disabled_flag = pps.pps_deblocking_filter_disabled_flag;
            shdr.slice_beta_offset_div2 = pps.pps_beta_offset_div2;
            shdr.slice_tc_offset_div2 = pps.pps_tc_offset_div2;
            shdr.slice_loop_filter_across_slices_enabled_flag =
                pps.pps_loop_filter_across_slices_enabled_flag;
            shdr.curr_rps_idx = sps.num_short_term_ref_pic_sets;

            // slice_reserved_flag.
            skip_bits_or_return!(br, pps.num_extra_slice_header_bits);
            read_ue_i32!(br, shdr.slice_type);
            in_range_or_return!(shdr.slice_type, 0, 2);
            if (shdr.irap_pic || max_dec_pic_buffering_minus1 == 0) && nalu.nuh_layer_id == 0 {
                true_or_return!(shdr.slice_type == H265SliceHeader::SLICE_TYPE_I);
            }
            if pps.output_flag_present_flag {
                read_bool_or_return!(br, shdr.pic_output_flag);
            }
            if sps.separate_colour_plane_flag {
                read_bits_or_return!(br, 2, shdr.colour_plane_id);
                in_range_or_return!(shdr.colour_plane_id, 0, 2);
            }
            if shdr.nal_unit_type != H265Nalu::IDR_W_RADL
                && shdr.nal_unit_type != H265Nalu::IDR_N_LP
            {
                read_bits_or_return!(
                    br,
                    sps.log2_max_pic_order_cnt_lsb_minus4 + 4,
                    shdr.slice_pic_order_cnt_lsb
                );
                in_range_or_return!(
                    shdr.slice_pic_order_cnt_lsb,
                    0,
                    sps.max_pic_order_cnt_lsb - 1
                );
                read_bool_or_return!(br, shdr.short_term_ref_pic_set_sps_flag);
                if !shdr.short_term_ref_pic_set_sps_flag {
                    let bits_left_prior = br.num_bits_left() as i64;
                    let num_epb_prior = br.num_emulation_prevention_bytes_read() as i64;
                    let res = parse_st_ref_pic_set(
                        br,
                        sps.num_short_term_ref_pic_sets,
                        sps,
                        &mut shdr.st_ref_pic_set,
                        true,
                    );
                    if res != H265NaluResult::Ok {
                        return res;
                    }
                    shdr.st_rps_bits = ((bits_left_prior - br.num_bits_left() as i64)
                        - 8 * (br.num_emulation_prevention_bytes_read() as i64 - num_epb_prior))
                        as i32;
                } else if sps.num_short_term_ref_pic_sets > 1 {
                    read_bits_or_return!(
                        br,
                        bit_width((sps.num_short_term_ref_pic_sets - 1) as u32),
                        shdr.short_term_ref_pic_set_idx
                    );
                    in_range_or_return!(
                        shdr.short_term_ref_pic_set_idx,
                        0,
                        sps.num_short_term_ref_pic_sets - 1
                    );
                }

                if shdr.short_term_ref_pic_set_sps_flag {
                    shdr.curr_rps_idx = shdr.short_term_ref_pic_set_idx;
                }

                if sps.long_term_ref_pics_present_flag {
                    let bits_left_prior = br.num_bits_left() as i64;
                    let num_epb_prior = br.num_emulation_prevention_bytes_read() as i64;
                    if sps.num_long_term_ref_pics_sps > 0 {
                        read_ue_i32!(br, shdr.num_long_term_sps);
                        in_range_or_return!(
                            shdr.num_long_term_sps,
                            0,
                            sps.num_long_term_ref_pics_sps
                        );
                    }
                    read_ue_i32!(br, shdr.num_long_term_pics);
                    if nalu.nuh_layer_id == 0 {
                        let st_ref_pic = shdr.get_st_ref_pic_set(sps);
                        true_or_return!(
                            shdr.num_long_term_pics
                                <= max_dec_pic_buffering_minus1
                                    - st_ref_pic.num_negative_pics
                                    - st_ref_pic.num_positive_pics
                                    - shdr.num_long_term_sps
                        );
                    }
                    in_range_or_return!(
                        shdr.num_long_term_pics,
                        0,
                        MAX_LONG_TERM_REF_PIC_SETS as i32 - shdr.num_long_term_sps
                    );
                    let num_lt = (shdr.num_long_term_sps + shdr.num_long_term_pics) as usize;
                    for i in 0..num_lt {
                        if (i as i32) < shdr.num_long_term_sps {
                            let mut lt_idx_sps: i32 = 0;
                            if sps.num_long_term_ref_pics_sps > 1 {
                                read_bits_or_return!(
                                    br,
                                    bit_width((sps.num_long_term_ref_pics_sps - 1) as u32),
                                    lt_idx_sps
                                );
                                in_range_or_return!(
                                    lt_idx_sps,
                                    0,
                                    sps.num_long_term_ref_pics_sps - 1
                                );
                            }
                            shdr.poc_lsb_lt[i] = sps.lt_ref_pic_poc_lsb_sps[lt_idx_sps as usize];
                            shdr.used_by_curr_pic_lt[i] =
                                sps.used_by_curr_pic_lt_sps_flag[lt_idx_sps as usize];
                        } else {
                            read_bits_or_return!(
                                br,
                                sps.log2_max_pic_order_cnt_lsb_minus4 + 4,
                                shdr.poc_lsb_lt[i]
                            );
                            read_bool_or_return!(br, shdr.used_by_curr_pic_lt[i]);
                        }
                        read_bool_or_return!(br, shdr.delta_poc_msb_present_flag[i]);
                        if shdr.delta_poc_msb_present_flag[i] {
                            read_ue_i32!(br, shdr.delta_poc_msb_cycle_lt[i]);
                            // 2^(32 - log2_max_pic_order_cnt_lsb_minus4 - 4).
                            let limit: i64 =
                                1i64 << (32 - sps.log2_max_pic_order_cnt_lsb_minus4 - 4);
                            in_range_or_return!(shdr.delta_poc_msb_cycle_lt[i] as i64, 0, limit);
                            // Equation 7-52.
                            if i != 0 && i as i32 != shdr.num_long_term_sps {
                                let Some(sum) = shdr.delta_poc_msb_cycle_lt[i]
                                    .checked_add(shdr.delta_poc_msb_cycle_lt[i - 1])
                                else {
                                    return H265NaluResult::InvalidStream;
                                };
                                shdr.delta_poc_msb_cycle_lt[i] = sum;
                            }
                        }
                    }
                    shdr.lt_rps_bits = ((bits_left_prior - br.num_bits_left() as i64)
                        - 8 * (br.num_emulation_prevention_bytes_read() as i64 - num_epb_prior))
                        as i32;
                }
                if sps.sps_temporal_mvp_enabled_flag {
                    read_bool_or_return!(br, shdr.slice_temporal_mvp_enabled_flag);
                }
            }
            if sps.sample_adaptive_offset_enabled_flag {
                read_bool_or_return!(br, shdr.slice_sao_luma_flag);
                if sps.chroma_array_type != 0 {
                    read_bool_or_return!(br, shdr.slice_sao_chroma_flag);
                }
            }
            if shdr.is_p_slice() || shdr.is_b_slice() {
                read_bool_or_return!(br, shdr.num_ref_idx_active_override_flag);
                if shdr.num_ref_idx_active_override_flag {
                    read_ue_i32!(br, shdr.num_ref_idx_l0_active_minus1);
                    in_range_or_return!(
                        shdr.num_ref_idx_l0_active_minus1,
                        0,
                        MAX_REF_IDX_ACTIVE as i32 - 1
                    );
                    if shdr.is_b_slice() {
                        read_ue_i32!(br, shdr.num_ref_idx_l1_active_minus1);
                        in_range_or_return!(
                            shdr.num_ref_idx_l1_active_minus1,
                            0,
                            MAX_REF_IDX_ACTIVE as i32 - 1
                        );
                    }
                }

                let mut num_pic_total_curr: i32 = 0;
                {
                    let st_ref_pic = shdr.get_st_ref_pic_set(sps);
                    for i in 0..st_ref_pic.num_negative_pics.max(0) as usize {
                        if st_ref_pic.used_by_curr_pic_s0[i] {
                            num_pic_total_curr += 1;
                        }
                    }
                    for i in 0..st_ref_pic.num_positive_pics.max(0) as usize {
                        if st_ref_pic.used_by_curr_pic_s1[i] {
                            num_pic_total_curr += 1;
                        }
                    }
                    let num_lt = (shdr.num_long_term_sps + shdr.num_long_term_pics).max(0) as usize;
                    for i in 0..num_lt {
                        if shdr.used_by_curr_pic_lt[i] {
                            num_pic_total_curr += 1;
                        }
                    }
                }
                shdr.num_pic_total_curr = num_pic_total_curr;

                true_or_return!(shdr.num_pic_total_curr != 0);
                if pps.lists_modification_present_flag && shdr.num_pic_total_curr > 1 {
                    let mut rpl_mod = std::mem::take(&mut shdr.ref_pic_lists_modification);
                    let res = parse_ref_pic_lists_modifications(br, shdr, &mut rpl_mod);
                    shdr.ref_pic_lists_modification = rpl_mod;
                    if res != H265NaluResult::Ok {
                        return res;
                    }
                }
                if shdr.is_b_slice() {
                    read_bool_or_return!(br, shdr.mvd_l1_zero_flag);
                }
                if pps.cabac_init_present_flag {
                    read_bool_or_return!(br, shdr.cabac_init_flag);
                }
                if shdr.slice_temporal_mvp_enabled_flag {
                    if shdr.is_b_slice() {
                        read_bool_or_return!(br, shdr.collocated_from_l0_flag);
                    }
                    if (shdr.collocated_from_l0_flag && shdr.num_ref_idx_l0_active_minus1 > 0)
                        || (!shdr.collocated_from_l0_flag && shdr.num_ref_idx_l1_active_minus1 > 0)
                    {
                        read_ue_i32!(br, shdr.collocated_ref_idx);
                        if (shdr.is_p_slice() || shdr.is_b_slice()) && shdr.collocated_from_l0_flag
                        {
                            in_range_or_return!(
                                shdr.collocated_ref_idx,
                                0,
                                shdr.num_ref_idx_l0_active_minus1
                            );
                        }
                        if shdr.is_b_slice() && !shdr.collocated_from_l0_flag {
                            in_range_or_return!(
                                shdr.collocated_ref_idx,
                                0,
                                shdr.num_ref_idx_l1_active_minus1
                            );
                        }
                    }
                }

                if (pps.weighted_pred_flag && shdr.is_p_slice())
                    || (pps.weighted_bipred_flag && shdr.is_b_slice())
                {
                    let mut pred_weight_table = std::mem::take(&mut shdr.pred_weight_table);
                    let res = parse_pred_weight_table(br, sps, shdr, &mut pred_weight_table);
                    shdr.pred_weight_table = pred_weight_table;
                    if res != H265NaluResult::Ok {
                        return res;
                    }
                }
                read_ue_i32!(br, shdr.five_minus_max_num_merge_cand);
                in_range_or_return!(5i32.wrapping_sub(shdr.five_minus_max_num_merge_cand), 1, 5);
            }
            read_se_or_return!(br, shdr.slice_qp_delta);
            let base_qp = 26 + pps.init_qp_minus26;
            in_range_or_return!(
                shdr.slice_qp_delta,
                -pps.qp_bd_offset_y - base_qp,
                51 - base_qp
            );

            if pps.pps_slice_chroma_qp_offsets_present_flag {
                read_se_or_return!(br, shdr.slice_cb_qp_offset);
                in_range_or_return!(shdr.slice_cb_qp_offset, -12, 12);
                in_range_or_return!(pps.pps_cb_qp_offset + shdr.slice_cb_qp_offset, -12, 12);
                read_se_or_return!(br, shdr.slice_cr_qp_offset);
                in_range_or_return!(shdr.slice_cr_qp_offset, -12, 12);
                in_range_or_return!(pps.pps_cr_qp_offset + shdr.slice_cr_qp_offset, -12, 12);
            }

            // pps_slice_act_qp_offsets_present_flag is zero, since the SCC
            // extension is not supported.

            if pps.chroma_qp_offset_list_enabled_flag {
                skip_bits_or_return!(br, 1); // cu_chroma_qp_offset_enabled_flag
            }
            let mut deblocking_filter_override_flag = false;
            if pps.deblocking_filter_override_enabled_flag {
                read_bool_or_return!(br, deblocking_filter_override_flag);
            }
            if deblocking_filter_override_flag {
                read_bool_or_return!(br, shdr.slice_deblocking_filter_disabled_flag);
                if !shdr.slice_deblocking_filter_disabled_flag {
                    read_se_or_return!(br, shdr.slice_beta_offset_div2);
                    in_range_or_return!(shdr.slice_beta_offset_div2, -6, 6);
                    read_se_or_return!(br, shdr.slice_tc_offset_div2);
                    in_range_or_return!(shdr.slice_tc_offset_div2, -6, 6);
                }
            }
            if pps.pps_loop_filter_across_slices_enabled_flag
                && (shdr.slice_sao_luma_flag
                    || shdr.slice_sao_chroma_flag
                    || !shdr.slice_deblocking_filter_disabled_flag)
            {
                read_bool_or_return!(br, shdr.slice_loop_filter_across_slices_enabled_flag);
            }
        }

        if pps.tiles_enabled_flag || pps.entropy_coding_sync_enabled_flag {
            let num_entry_point_offsets: i32;
            read_ue_i32!(br, num_entry_point_offsets);
            if !pps.tiles_enabled_flag {
                in_range_or_return!(num_entry_point_offsets, 0, sps.pic_height_in_ctbs_y - 1);
            } else if !pps.entropy_coding_sync_enabled_flag {
                in_range_or_return!(
                    num_entry_point_offsets,
                    0,
                    (pps.num_tile_columns_minus1 + 1) * (pps.num_tile_rows_minus1 + 1) - 1
                );
            } else {
                // Both are true.
                let Some(limit) = (pps.num_tile_columns_minus1 + 1)
                    .checked_mul(sps.pic_height_in_ctbs_y)
                    .and_then(|v| v.checked_sub(1))
                else {
                    return H265NaluResult::InvalidStream;
                };
                in_range_or_return!(num_entry_point_offsets, 0, limit);
            }
            if num_entry_point_offsets > 0 {
                let offset_len_minus1: i32;
                read_ue_i32!(br, offset_len_minus1);
                in_range_or_return!(offset_len_minus1, 0, 31);
                let Some(bits_to_skip) =
                    (offset_len_minus1 + 1).checked_mul(num_entry_point_offsets)
                else {
                    return H265NaluResult::InvalidStream;
                };
                skip_bits_or_return!(br, bits_to_skip);
            }
        }

        if pps.slice_segment_header_extension_present_flag {
            let slice_segment_header_extension_length: i32;
            read_ue_i32!(br, slice_segment_header_extension_length);
            in_range_or_return!(slice_segment_header_extension_length, 0, 256);
            skip_bits_or_return!(br, slice_segment_header_extension_length * 8);
        }

        if let Some(prior) = prior_shdr {
            if !shdr.first_slice_segment_in_pic_flag {
                // Validate the fields that must match between the slice
                // headers of the same picture.
                // 7.4.2.2: All coded slice segment NAL units of an access unit
                // have the same nal_unit_type.
                eq_or_return!(shdr, prior, nal_unit_type);
                eq_or_return!(shdr, prior, slice_pic_parameter_set_id);
                eq_or_return!(shdr, prior, pic_output_flag);
                eq_or_return!(shdr, prior, no_output_of_prior_pics_flag);
                eq_or_return!(shdr, prior, slice_pic_order_cnt_lsb);
                eq_or_return!(shdr, prior, short_term_ref_pic_set_sps_flag);
                // 7.4.7.1: all syntax elements for the short-term reference
                // picture set derivation have the same values for all coded
                // slice segment NAL units of a picture.
                eq_or_return!(shdr, prior, st_ref_pic_set);
                eq_or_return!(shdr, prior, st_rps_bits);
                eq_or_return!(shdr, prior, lt_rps_bits);

                // The other fields that are compared are contiguous in C++,
                // from short_term_ref_pic_set_idx to slice_sao_luma_flag.
                true_or_return!(
                    shdr.short_term_ref_pic_set_idx == prior.short_term_ref_pic_set_idx
                        && shdr.num_long_term_sps == prior.num_long_term_sps
                        && shdr.num_long_term_pics == prior.num_long_term_pics
                        && shdr.poc_lsb_lt == prior.poc_lsb_lt
                        && shdr.used_by_curr_pic_lt == prior.used_by_curr_pic_lt
                        && shdr.delta_poc_msb_present_flag == prior.delta_poc_msb_present_flag
                        && shdr.delta_poc_msb_cycle_lt == prior.delta_poc_msb_cycle_lt
                        && shdr.slice_temporal_mvp_enabled_flag
                            == prior.slice_temporal_mvp_enabled_flag
                );
            }
        }

        // byte_alignment().
        skip_bits_or_return!(br, 1); // alignment bit
        byte_alignment!(br);

        shdr.header_emulation_prevention_bytes = br.num_emulation_prevention_bytes_read();
        shdr.header_size = shdr
            .nalu_size
            .wrapping_sub(shdr.header_emulation_prevention_bytes)
            .wrapping_sub(br.num_bits_left() / 8);
        H265NaluResult::Ok
    }

    /// `ParseSEI`: parses the SEI messages of the NAL unit that the NAL unit
    /// parser has found, appending the kept ones to `sei`.
    pub fn parse_sei(&mut self, sei: &mut H265SEI) -> H265NaluResult {
        let validate = self.validate_extended_bitstream;
        parse_sei_impl(self.nalu.bit_reader(), validate, sei)
    }

    /// `ProfileIDCToVideoCodecProfile`.
    pub fn profile_idc_to_video_codec_profile(profile_idc: i32) -> VideoCodecProfile {
        crate::types::profile_idc_to_video_codec_profile(profile_idc)
    }
}

/// `1 << shift` for an `i32` shift, or `None` when the shift is out of range:
/// a negative shift or one of 32 bits or more.
fn checked_pow2(shift: i32) -> Option<i32> {
    u32::try_from(shift).ok().and_then(|s| 1i32.checked_shl(s))
}
