// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The H.265 syntax structures of `media/parsers/h265_parser.h`, with the
//! helper functions of `h265_parser.cc` that do not parse a bitstream.

use std::ops::{Deref, Index, IndexMut};

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_parsers_s1::h26x_parser::{
    H26xSEIContentLightLevelInfo, H26xSEIMasteringDisplayInfo, H26xSEIUserDataRegisteredT35,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::color_space::RangeID;

/// `kMaxLongTermRefPicSets`.
pub const MAX_LONG_TERM_REF_PIC_SETS: usize = 32;
/// `kMaxShortTermRefPicSets`.
pub const MAX_SHORT_TERM_REF_PIC_SETS: usize = 64;
/// `kMaxSubLayers`: `[v|s]ps_max_sub_layers_minus1 + 1`.
pub const MAX_SUB_LAYERS: usize = 7;
/// `kMaxDpbSize`.
pub const MAX_DPB_SIZE: usize = 16;
/// `kMaxRefIdxActive`: `num_ref_idx_l{0,1}_active_minus1 + 1`.
pub const MAX_REF_IDX_ACTIVE: usize = 15;

/// `H265ProfileTierLevel`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265ProfileTierLevel {
    // Syntax elements.
    pub general_profile_idc: i32,
    /// 30x the actual level.
    pub general_level_idc: i32,
    pub general_profile_compatibility_flags: u32,
    pub general_progressive_source_flag: bool,
    pub general_interlaced_source_flag: bool,
    pub general_non_packed_constraint_flag: bool,
    pub general_frame_only_constraint_flag: bool,
    pub general_max_12bit_constraint_flag: bool,
    pub general_max_10bit_constraint_flag: bool,
    pub general_max_8bit_constraint_flag: bool,
    pub general_max_422chroma_constraint_flag: bool,
    pub general_max_420chroma_constraint_flag: bool,
    pub general_max_monochrome_constraint_flag: bool,
    pub general_intra_constraint_flag: bool,
    pub general_one_picture_only_constraint_flag: bool,
    pub general_lower_bit_rate_constraint_flag: bool,
    pub general_max_14bit_constraint_flag: bool,
}

impl H265ProfileTierLevel {
    pub const PROFILE_IDC_MAIN: i32 = 1;
    pub const PROFILE_IDC_MAIN10: i32 = 2;
    pub const PROFILE_IDC_MAIN_STILL: i32 = 3;
    pub const PROFILE_IDC_RANGE_EXTENSIONS: i32 = 4;
    pub const PROFILE_IDC_HIGH_THROUGHPUT: i32 = 5;
    pub const PROFILE_IDC_MULTIVIEW_MAIN: i32 = 6;
    pub const PROFILE_IDC_SCALABLE_MAIN: i32 = 7;
    pub const PROFILE_IDC_3D_MAIN: i32 = 8;
    pub const PROFILE_IDC_SCREEN_CONTENT_CODING: i32 = 9;
    pub const PROFILE_IDC_SCALABLE_RANGE_EXTENSIONS: i32 = 10;
    pub const PROFILE_IDC_HIGH_THROUGHPUT_SCREEN_CONTENT_CODING: i32 = 11;

    /// `GetMaxLumaPs`: from Table A.8, general tier and level limits.
    /// `general_level_idc` is 30x the actual level.
    pub fn get_max_luma_ps(&self) -> i32 {
        let level = self.general_level_idc;
        if level <= 30 {
            // level 1
            36864
        } else if level <= 60 {
            // level 2
            122880
        } else if level <= 63 {
            // level 2.1
            245760
        } else if level <= 90 {
            // level 3
            552960
        } else if level <= 93 {
            // level 3.1
            983040
        } else if level <= 123 {
            // level 4, 4.1
            2228224
        } else if level <= 156 {
            // level 5, 5.1, 5.2
            8912896
        } else if level <= 186 {
            // level 6, 6.1, 6.2
            35651584
        } else if level <= 189 {
            // level 6.3
            80216064
        } else {
            // level 7, 7.1, 7.2. Table A.8 does not specify limits for level
            // 8.5, so the highest tabulated value is used for it as well.
            142606336
        }
    }

    /// `GetDpbMaxPicBuf`: from A.4.2, the profile-specific level limits.
    pub fn get_dpb_max_pic_buf(&self) -> usize {
        // If sps_curr_pic_ref_enabled_flag is required to be zero, this is 6,
        // otherwise it is 7.
        if self.general_profile_idc >= Self::PROFILE_IDC_MAIN
            && self.general_profile_idc <= Self::PROFILE_IDC_HIGH_THROUGHPUT
        {
            6
        } else {
            7
        }
    }
}

/// `H265ScalingListData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct H265ScalingListData {
    // Syntax elements.
    pub scaling_list_dc_coef_16x16: [u8; NUM_SCALING_LIST_MATRICES],
    pub scaling_list_dc_coef_32x32: [u8; NUM_SCALING_LIST_MATRICES],
    pub scaling_list_4x4: [[u8; SCALING_LIST_SIZE_ID0_COUNT]; NUM_SCALING_LIST_MATRICES],
    pub scaling_list_8x8: [[u8; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
    pub scaling_list_16x16: [[u8; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
    pub scaling_list_32x32: [[u8; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
}

/// `kDefaultScalingListSize0Values`: all values of the default 4x4 list.
pub const DEFAULT_SCALING_LIST_SIZE0_VALUES: u8 = 16;
/// `kScalingListSizeId0Count`.
pub const SCALING_LIST_SIZE_ID0_COUNT: usize = 16;
/// `kScalingListSizeId1To3Count`.
pub const SCALING_LIST_SIZE_ID1_TO_3_COUNT: usize = 64;
/// `kNumScalingListMatrices`.
pub const NUM_SCALING_LIST_MATRICES: usize = 6;

impl Default for H265ScalingListData {
    fn default() -> Self {
        Self {
            scaling_list_dc_coef_16x16: [0; NUM_SCALING_LIST_MATRICES],
            scaling_list_dc_coef_32x32: [0; NUM_SCALING_LIST_MATRICES],
            scaling_list_4x4: [[0; SCALING_LIST_SIZE_ID0_COUNT]; NUM_SCALING_LIST_MATRICES],
            scaling_list_8x8: [[0; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
            scaling_list_16x16: [[0; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
            scaling_list_32x32: [[0; SCALING_LIST_SIZE_ID1_TO_3_COUNT]; NUM_SCALING_LIST_MATRICES],
        }
    }
}

impl H265ScalingListData {
    // The raster order views are the matrices of the corresponding
    // `scaling_list_NxN[matrix_id]` arrays in up-right diagonal scan order.
    // An index outside the arrays gives 0.

    /// `GetScalingList4x4EntryInRasterOrder`.
    pub fn get_scaling_list_4x4_entry_in_raster_order(
        &self,
        matrix_id: usize,
        raster_idx: usize,
    ) -> u8 {
        // Per equation 7-44, ScalingList[0][matrixId][..] is associated with
        // ScanOrder[2][0][..], an up-right diagonal scan of a 4x4 matrix.
        let up_right_diag_idx = K4X4_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX
            .get(raster_idx)
            .copied()
            .unwrap_or(0);
        self.scaling_list_4x4
            .get(matrix_id)
            .and_then(|list| list.get(up_right_diag_idx))
            .copied()
            .unwrap_or(0)
    }

    /// `GetScalingList8x8EntryInRasterOrder`.
    pub fn get_scaling_list_8x8_entry_in_raster_order(
        &self,
        matrix_id: usize,
        raster_idx: usize,
    ) -> u8 {
        // Per equation 7-45, ScalingList[1][matrixId][..] is associated with
        // ScanOrder[3][0][..], an up-right diagonal scan of an 8x8 matrix.
        let up_right_diag_idx = K8X8_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX
            .get(raster_idx)
            .copied()
            .unwrap_or(0);
        self.scaling_list_8x8
            .get(matrix_id)
            .and_then(|list| list.get(up_right_diag_idx))
            .copied()
            .unwrap_or(0)
    }

    /// `GetScalingList16x16EntryInRasterOrder`.
    pub fn get_scaling_list_16x16_entry_in_raster_order(
        &self,
        matrix_id: usize,
        raster_idx: usize,
    ) -> u8 {
        // Per equation 7-46, ScalingList[2][matrixId][..] is associated with
        // ScanOrder[3][0][..], an up-right diagonal scan of an 8x8 matrix.
        let up_right_diag_idx = K8X8_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX
            .get(raster_idx)
            .copied()
            .unwrap_or(0);
        self.scaling_list_16x16
            .get(matrix_id)
            .and_then(|list| list.get(up_right_diag_idx))
            .copied()
            .unwrap_or(0)
    }

    /// `GetScalingList32x32EntryInRasterOrder`.
    pub fn get_scaling_list_32x32_entry_in_raster_order(
        &self,
        matrix_id: usize,
        raster_idx: usize,
    ) -> u8 {
        // Per equation 7-48, ScalingList[3][matrixId][..] is associated with
        // ScanOrder[3][0][..], an up-right diagonal scan of an 8x8 matrix.
        let up_right_diag_idx = K8X8_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX
            .get(raster_idx)
            .copied()
            .unwrap_or(0);
        self.scaling_list_32x32
            .get(matrix_id)
            .and_then(|list| list.get(up_right_diag_idx))
            .copied()
            .unwrap_or(0)
    }
}

// Based on section 7.4.5 (equation 7-44), the elements of
// ScalingList[0][matrixId][i] are expected to define a 4x4 matrix in up-right
// diagonal scan order. The k4x4 array maps a raster scan index j to the
// diagonal scan index i, as the C++ `k4x4RasterScanOrderIdxToUpRightDiagScanOrderIdx`.
const K4X4_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX: [usize; 16] =
    [0, 2, 5, 9, 1, 4, 8, 12, 3, 7, 11, 14, 6, 10, 13, 15];

// The same for 8x8 matrices, derived from 6.5.3 with log2BlockSize 3.
const K8X8_RASTER_SCAN_ORDER_IDX_TO_UP_RIGHT_DIAG_SCAN_ORDER_IDX: [usize; 64] = [
    0, 2, 5, 9, 14, 20, 27, 35, 1, 4, 8, 13, 19, 26, 34, 42, 3, 7, 12, 18, 25, 33, 41, 48, 6, 11,
    17, 24, 32, 40, 47, 53, 10, 16, 23, 31, 39, 46, 52, 57, 15, 22, 30, 38, 45, 51, 56, 60, 21, 29,
    37, 44, 50, 55, 59, 62, 28, 36, 43, 49, 54, 58, 61, 63,
];

/// `H265StRefPicSet`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct H265StRefPicSet {
    // Syntax elements.
    pub num_negative_pics: i32,
    pub num_positive_pics: i32,
    pub delta_poc_s0: [i32; MAX_SHORT_TERM_REF_PIC_SETS],
    /// The C++ stores these as `int` 0 or 1.
    pub used_by_curr_pic_s0: [bool; MAX_SHORT_TERM_REF_PIC_SETS],
    pub delta_poc_s1: [i32; MAX_SHORT_TERM_REF_PIC_SETS],
    pub used_by_curr_pic_s1: [bool; MAX_SHORT_TERM_REF_PIC_SETS],

    // Calculated fields.
    pub num_delta_pocs: i32,
    pub rps_idx_num_delta_pocs: i32,
}

impl Default for H265StRefPicSet {
    fn default() -> Self {
        Self {
            num_negative_pics: 0,
            num_positive_pics: 0,
            delta_poc_s0: [0; MAX_SHORT_TERM_REF_PIC_SETS],
            used_by_curr_pic_s0: [false; MAX_SHORT_TERM_REF_PIC_SETS],
            delta_poc_s1: [0; MAX_SHORT_TERM_REF_PIC_SETS],
            used_by_curr_pic_s1: [false; MAX_SHORT_TERM_REF_PIC_SETS],
            num_delta_pocs: 0,
            rps_idx_num_delta_pocs: 0,
        }
    }
}

/// The 64 short-term reference picture sets of an SPS. Arrays of this length
/// have no `Default`, so this wrapper provides it, and indexes like the
/// C++ `std::array`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct H265StRefPicSets(pub [H265StRefPicSet; MAX_SHORT_TERM_REF_PIC_SETS]);

impl Default for H265StRefPicSets {
    fn default() -> Self {
        Self(std::array::from_fn(|_| H265StRefPicSet::default()))
    }
}

impl Index<usize> for H265StRefPicSets {
    type Output = H265StRefPicSet;

    fn index(&self, index: usize) -> &H265StRefPicSet {
        &self.0[index]
    }
}

impl IndexMut<usize> for H265StRefPicSets {
    fn index_mut(&mut self, index: usize) -> &mut H265StRefPicSet {
        &mut self.0[index]
    }
}

impl Deref for H265StRefPicSets {
    type Target = [H265StRefPicSet];

    fn deref(&self) -> &[H265StRefPicSet] {
        &self.0
    }
}

/// `H265VUIParameters`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265VUIParameters {
    // Syntax elements.
    pub sar_width: i32,
    pub sar_height: i32,
    pub video_full_range_flag: bool,
    pub colour_description_present_flag: bool,
    pub colour_primaries: i32,
    pub transfer_characteristics: i32,
    pub matrix_coeffs: i32,
    pub def_disp_win_left_offset: i32,
    pub def_disp_win_right_offset: i32,
    pub def_disp_win_top_offset: i32,
    pub def_disp_win_bottom_offset: i32,
    pub bitstream_restriction_flag: bool,
    pub min_spatial_segmentation_idc: i32,
    pub max_bytes_per_pic_denom: i32,
    pub max_bits_per_min_cu_denom: i32,
    pub log2_max_mv_length_horizontal: i32,
    pub log2_max_mv_length_vertical: i32,
}

/// `H265VPS`. The parts after the VPS extension flag are skipped, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265VPS {
    pub vps_video_parameter_set_id: i32,
    pub vps_base_layer_internal_flag: bool,
    pub vps_base_layer_available_flag: bool,
    pub vps_max_layers_minus1: i32,
    pub vps_max_sub_layers_minus1: i32,
    pub vps_temporal_id_nesting_flag: bool,
    pub profile_tier_level: H265ProfileTierLevel,
    pub vps_max_dec_pic_buffering_minus1: [i32; MAX_SUB_LAYERS],
    pub vps_max_num_reorder_pics: [i32; MAX_SUB_LAYERS],
    pub vps_max_latency_increase_plus1: [i32; MAX_SUB_LAYERS],
    pub vps_max_layer_id: i32,
    pub vps_num_layer_sets_minus1: i32,

    // Computed from ScalabilityId.
    pub aux_alpha_layer_id: i32,
}

/// `H265SPS`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265SPS {
    // Syntax elements.
    pub sps_video_parameter_set_id: i32,
    pub sps_max_sub_layers_minus1: i32,
    pub sps_temporal_id_nesting_flag: bool,
    pub profile_tier_level: H265ProfileTierLevel,
    pub sps_seq_parameter_set_id: i32,
    pub chroma_format_idc: i32,
    pub separate_colour_plane_flag: bool,
    pub pic_width_in_luma_samples: i32,
    pub pic_height_in_luma_samples: i32,
    pub conf_win_left_offset: i32,
    pub conf_win_right_offset: i32,
    pub conf_win_top_offset: i32,
    pub conf_win_bottom_offset: i32,
    pub bit_depth_luma_minus8: i32,
    pub bit_depth_chroma_minus8: i32,
    pub log2_max_pic_order_cnt_lsb_minus4: i32,
    pub sps_max_dec_pic_buffering_minus1: [i32; MAX_SUB_LAYERS],
    pub sps_max_num_reorder_pics: [i32; MAX_SUB_LAYERS],
    pub sps_max_latency_increase_plus1: [u32; MAX_SUB_LAYERS],
    pub log2_min_luma_coding_block_size_minus3: i32,
    pub log2_diff_max_min_luma_coding_block_size: i32,
    pub log2_min_luma_transform_block_size_minus2: i32,
    pub log2_diff_max_min_luma_transform_block_size: i32,
    pub max_transform_hierarchy_depth_inter: i32,
    pub max_transform_hierarchy_depth_intra: i32,
    pub scaling_list_enabled_flag: bool,
    pub sps_scaling_list_data_present_flag: bool,
    pub scaling_list_data: H265ScalingListData,
    pub amp_enabled_flag: bool,
    pub sample_adaptive_offset_enabled_flag: bool,
    pub pcm_enabled_flag: bool,
    pub pcm_sample_bit_depth_luma_minus1: i32,
    pub pcm_sample_bit_depth_chroma_minus1: i32,
    pub log2_min_pcm_luma_coding_block_size_minus3: i32,
    pub log2_diff_max_min_pcm_luma_coding_block_size: i32,
    pub pcm_loop_filter_disabled_flag: bool,
    pub num_short_term_ref_pic_sets: i32,
    pub st_ref_pic_set: H265StRefPicSets,
    pub long_term_ref_pics_present_flag: bool,
    pub num_long_term_ref_pics_sps: i32,
    pub lt_ref_pic_poc_lsb_sps: [i32; MAX_LONG_TERM_REF_PIC_SETS],
    pub used_by_curr_pic_lt_sps_flag: [bool; MAX_LONG_TERM_REF_PIC_SETS],
    pub sps_temporal_mvp_enabled_flag: bool,
    pub strong_intra_smoothing_enabled_flag: bool,
    pub vui_parameters_present_flag: bool,
    pub vui_parameters: H265VUIParameters,

    // Extension extra elements.
    pub sps_extension_present_flag: bool,
    pub sps_range_extension_flag: bool,
    pub sps_multilayer_extension_flag: bool,
    pub sps_3d_extension_flag: bool,
    pub sps_scc_extension_flag: bool,
    pub transform_skip_rotation_enabled_flag: bool,
    pub transform_skip_context_enabled_flag: bool,
    pub implicit_rdpcm_enabled_flag: bool,
    pub explicit_rdpcm_enabled_flag: bool,
    pub extended_precision_processing_flag: bool,
    pub intra_smoothing_disabled_flag: bool,
    pub high_precision_offsets_enabled_flag: bool,
    pub persistent_rice_adaptation_enabled_flag: bool,
    pub cabac_bypass_alignment_enabled_flag: bool,

    // Calculated fields.
    pub chroma_array_type: i32,
    pub sub_width_c: i32,
    pub sub_height_c: i32,
    pub max_dpb_size: usize,
    pub bit_depth_y: i32,
    pub bit_depth_c: i32,
    pub max_pic_order_cnt_lsb: i32,
    pub ctb_log2_size_y: i32,
    pub pic_width_in_ctbs_y: i32,
    pub pic_height_in_ctbs_y: i32,
    pub pic_size_in_ctbs_y: i32,
    pub wp_offset_half_range_y: i32,
    pub wp_offset_half_range_c: i32,
    pub sps_max_latency_pictures: [u32; MAX_SUB_LAYERS],
}

impl H265SPS {
    /// `GetCodedSize`.
    pub fn get_coded_size(&self) -> Size {
        Size::new(
            self.pic_width_in_luma_samples,
            self.pic_height_in_luma_samples,
        )
    }

    /// `GetVisibleRect`. The parser checks that the offsets do not overflow,
    /// so the arithmetic wraps only for SPS values that were not parsed.
    pub fn get_visible_rect(&self) -> Rect {
        // 7.4.3.2.1
        let left = self
            .conf_win_left_offset
            .wrapping_add(self.vui_parameters.def_disp_win_left_offset)
            .wrapping_mul(self.sub_width_c);
        let top = self
            .conf_win_top_offset
            .wrapping_add(self.vui_parameters.def_disp_win_top_offset)
            .wrapping_mul(self.sub_height_c);
        let right = self
            .conf_win_right_offset
            .wrapping_add(self.vui_parameters.def_disp_win_right_offset)
            .wrapping_mul(self.sub_width_c);
        let bottom = self
            .conf_win_bottom_offset
            .wrapping_add(self.vui_parameters.def_disp_win_bottom_offset)
            .wrapping_mul(self.sub_height_c);
        Rect::from_xywh(
            left,
            top,
            self.pic_width_in_luma_samples
                .wrapping_sub(left)
                .wrapping_sub(right),
            self.pic_height_in_luma_samples
                .wrapping_sub(top)
                .wrapping_sub(bottom),
        )
    }

    /// `GetColorSpace`, from E.3.1 VUI parameters semantics.
    pub fn get_color_space(&self) -> VideoColorSpace {
        if !self.vui_parameters.colour_description_present_flag {
            return VideoColorSpace::default();
        }

        let range = if self.vui_parameters.video_full_range_flag {
            RangeID::Full
        } else {
            RangeID::Limited
        };
        VideoColorSpace::from_ints(
            self.vui_parameters.colour_primaries,
            self.vui_parameters.transfer_characteristics,
            self.vui_parameters.matrix_coeffs,
            range,
        )
    }

    /// `GetChromaSampling`. The C++ `NOTREACHED`s for values other than 0 to 3,
    /// which the parser does not accept. Here they give `Unknown`.
    pub fn get_chroma_sampling(&self) -> VideoChromaSampling {
        match self.chroma_format_idc {
            0 => VideoChromaSampling::K400,
            1 => VideoChromaSampling::K420,
            2 => VideoChromaSampling::K422,
            3 => VideoChromaSampling::K444,
            _ => VideoChromaSampling::Unknown,
        }
    }
}

/// `H265PPS`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265PPS {
    pub pps_pic_parameter_set_id: i32,
    pub pps_seq_parameter_set_id: i32,
    pub dependent_slice_segments_enabled_flag: bool,
    pub output_flag_present_flag: bool,
    pub num_extra_slice_header_bits: i32,
    pub sign_data_hiding_enabled_flag: bool,
    pub cabac_init_present_flag: bool,
    pub num_ref_idx_l0_default_active_minus1: i32,
    pub num_ref_idx_l1_default_active_minus1: i32,
    pub init_qp_minus26: i32,
    pub constrained_intra_pred_flag: bool,
    pub transform_skip_enabled_flag: bool,
    pub cu_qp_delta_enabled_flag: bool,
    pub diff_cu_qp_delta_depth: i32,
    pub pps_cb_qp_offset: i32,
    pub pps_cr_qp_offset: i32,
    pub pps_slice_chroma_qp_offsets_present_flag: bool,
    pub weighted_pred_flag: bool,
    pub weighted_bipred_flag: bool,
    pub transquant_bypass_enabled_flag: bool,
    pub tiles_enabled_flag: bool,
    pub entropy_coding_sync_enabled_flag: bool,
    pub num_tile_columns_minus1: i32,
    pub num_tile_rows_minus1: i32,
    pub uniform_spacing_flag: bool,
    pub column_width_minus1: [i32; H265PPS::MAX_NUM_TILE_COLUMN_WIDTH],
    pub row_height_minus1: [i32; H265PPS::MAX_NUM_TILE_ROW_HEIGHT],
    pub loop_filter_across_tiles_enabled_flag: bool,
    pub pps_loop_filter_across_slices_enabled_flag: bool,
    pub deblocking_filter_control_present_flag: bool,
    pub deblocking_filter_override_enabled_flag: bool,
    pub pps_deblocking_filter_disabled_flag: bool,
    pub pps_beta_offset_div2: i32,
    pub pps_tc_offset_div2: i32,
    pub pps_scaling_list_data_present_flag: bool,
    pub scaling_list_data: H265ScalingListData,
    pub lists_modification_present_flag: bool,
    pub log2_parallel_merge_level_minus2: i32,
    pub slice_segment_header_extension_present_flag: bool,

    // Extension extra elements.
    pub pps_extension_present_flag: bool,
    pub pps_range_extension_flag: bool,
    pub pps_multilayer_extension_flag: bool,
    pub pps_3d_extension_flag: bool,
    pub pps_scc_extension_flag: bool,
    pub log2_max_transform_skip_block_size_minus2: i32,
    pub cross_component_prediction_enabled_flag: bool,
    pub chroma_qp_offset_list_enabled_flag: bool,
    pub diff_cu_chroma_qp_offset_depth: i32,
    pub chroma_qp_offset_list_len_minus1: i32,
    pub cb_qp_offset_list: [i32; 6],
    pub cr_qp_offset_list: [i32; 6],
    pub log2_sao_offset_scale_luma: i32,
    pub log2_sao_offset_scale_chroma: i32,

    // Calculated fields.
    pub qp_bd_offset_y: i32,
}

impl H265PPS {
    /// `kMaxNumTileColumnWidth`: from VAAPI.
    pub const MAX_NUM_TILE_COLUMN_WIDTH: usize = 19;
    /// `kMaxNumTileRowHeight`: from VAAPI.
    pub const MAX_NUM_TILE_ROW_HEIGHT: usize = 21;
}

/// `H265RefPicListsModifications`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265RefPicListsModifications {
    // Syntax elements.
    pub ref_pic_list_modification_flag_l0: bool,
    pub list_entry_l0: [i32; MAX_REF_IDX_ACTIVE],
    pub ref_pic_list_modification_flag_l1: bool,
    pub list_entry_l1: [i32; MAX_REF_IDX_ACTIVE],
}

/// `H265PredWeightTable`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265PredWeightTable {
    // Syntax elements.
    pub luma_log2_weight_denom: i32,
    pub delta_chroma_log2_weight_denom: i32,
    pub chroma_log2_weight_denom: i32,
    pub delta_luma_weight_l0: [i32; MAX_REF_IDX_ACTIVE],
    pub luma_offset_l0: [i32; MAX_REF_IDX_ACTIVE],
    pub delta_chroma_weight_l0: [[i32; 2]; MAX_REF_IDX_ACTIVE],
    pub delta_chroma_offset_l0: [[i32; 2]; MAX_REF_IDX_ACTIVE],
    pub delta_luma_weight_l1: [i32; MAX_REF_IDX_ACTIVE],
    pub luma_offset_l1: [i32; MAX_REF_IDX_ACTIVE],
    pub delta_chroma_weight_l1: [[i32; 2]; MAX_REF_IDX_ACTIVE],
    pub delta_chroma_offset_l1: [[i32; 2]; MAX_REF_IDX_ACTIVE],
}

/// `H265SliceHeader`. `nalu_data` borrows the NAL unit it was parsed from.
#[derive(Clone, Debug, Default)]
pub struct H265SliceHeader<'a> {
    pub nal_unit_type: i32,
    /// The NAL unit after its start code, from the NAL header.
    pub nalu_data: &'a [u8],
    /// The size of the NAL unit, from the NAL header.
    pub nalu_size: usize,
    /// Calculated from the NAL header.
    pub temporal_id: i32,
    /// Calculated, not including emulation prevention bytes.
    pub header_size: usize,
    pub header_emulation_prevention_bytes: usize,

    // Calculated, but needs to be preserved when slice dependent data is
    // copied, so it is kept at the front.
    pub irap_pic: bool,

    // Syntax elements.
    pub first_slice_segment_in_pic_flag: bool,
    pub no_output_of_prior_pics_flag: bool,
    pub slice_pic_parameter_set_id: i32,
    pub dependent_slice_segment_flag: bool,
    pub slice_segment_address: i32,
    pub nuh_layer_id: i32,
    // Do not move any of the above fields below or vice-versa. Everything from
    // `slice_type` on is copied from the prior slice segment of a dependent
    // slice segment, see `copy_dependent_slice_data_from`.
    pub slice_type: i32,
    pub pic_output_flag: bool,
    pub colour_plane_id: i32,
    pub slice_pic_order_cnt_lsb: i32,
    pub short_term_ref_pic_set_sps_flag: bool,
    pub st_ref_pic_set: H265StRefPicSet,
    // The fields from `short_term_ref_pic_set_idx` to `slice_sao_luma_flag`
    // are compared between the slice segments of a picture.
    pub short_term_ref_pic_set_idx: i32,
    pub num_long_term_sps: i32,
    pub num_long_term_pics: i32,
    pub poc_lsb_lt: [i32; MAX_LONG_TERM_REF_PIC_SETS],
    pub used_by_curr_pic_lt: [bool; MAX_LONG_TERM_REF_PIC_SETS],
    pub delta_poc_msb_present_flag: [bool; MAX_LONG_TERM_REF_PIC_SETS],
    pub delta_poc_msb_cycle_lt: [i32; MAX_LONG_TERM_REF_PIC_SETS],
    pub slice_temporal_mvp_enabled_flag: bool,
    pub slice_sao_luma_flag: bool,
    pub slice_sao_chroma_flag: bool,
    pub num_ref_idx_active_override_flag: bool,
    pub num_ref_idx_l0_active_minus1: i32,
    pub num_ref_idx_l1_active_minus1: i32,
    pub ref_pic_lists_modification: H265RefPicListsModifications,
    pub mvd_l1_zero_flag: bool,
    pub cabac_init_flag: bool,
    pub collocated_from_l0_flag: bool,
    pub collocated_ref_idx: i32,
    pub pred_weight_table: H265PredWeightTable,
    pub five_minus_max_num_merge_cand: i32,
    pub slice_qp_delta: i32,
    pub slice_cb_qp_offset: i32,
    pub slice_cr_qp_offset: i32,
    pub slice_deblocking_filter_disabled_flag: bool,
    pub slice_beta_offset_div2: i32,
    pub slice_tc_offset_div2: i32,
    pub slice_loop_filter_across_slices_enabled_flag: bool,

    // Calculated.
    pub curr_rps_idx: i32,
    pub num_pic_total_curr: i32,
    /// Number of bits `st_ref_pic_set` takes, without emulation prevention
    /// bytes.
    pub st_rps_bits: i32,
    /// Number of bits `lt_ref_pic_set` takes, without emulation prevention
    /// bytes.
    pub lt_rps_bits: i32,
}

impl H265SliceHeader<'_> {
    /// The C++ `kSliceTypeB`, `kSliceTypeP` and `kSliceTypeI`.
    pub const SLICE_TYPE_B: i32 = 0;
    pub const SLICE_TYPE_P: i32 = 1;
    pub const SLICE_TYPE_I: i32 = 2;

    /// `IsISlice`.
    pub fn is_i_slice(&self) -> bool {
        self.slice_type == Self::SLICE_TYPE_I
    }

    /// `IsPSlice`.
    pub fn is_p_slice(&self) -> bool {
        self.slice_type == Self::SLICE_TYPE_P
    }

    /// `IsBSlice`.
    pub fn is_b_slice(&self) -> bool {
        self.slice_type == Self::SLICE_TYPE_B
    }
}

impl<'a> H265SliceHeader<'a> {
    /// `GetStRefPicSet`: the short-term reference picture set of this slice.
    /// It is the one in the SPS when `curr_rps_idx` names one, and the one in
    /// the slice header otherwise. An index outside the SPS gives the slice
    /// header's set.
    pub fn get_st_ref_pic_set<'s>(&'s self, sps: &'s H265SPS) -> &'s H265StRefPicSet {
        if self.curr_rps_idx == sps.num_short_term_ref_pic_sets {
            return &self.st_ref_pic_set;
        }

        usize::try_from(self.curr_rps_idx)
            .ok()
            .and_then(|idx| sps.st_ref_pic_set.get(idx))
            .unwrap_or(&self.st_ref_pic_set)
    }

    /// Copies the fields of a dependent slice segment that it does not parse,
    /// from `slice_type` on, from the prior slice segment. This is the C++
    /// `memcpy` from `offsetof(H265SliceHeader, slice_type)`.
    pub fn copy_dependent_slice_data_from(&mut self, prior: &H265SliceHeader<'a>) {
        self.slice_type = prior.slice_type;
        self.pic_output_flag = prior.pic_output_flag;
        self.colour_plane_id = prior.colour_plane_id;
        self.slice_pic_order_cnt_lsb = prior.slice_pic_order_cnt_lsb;
        self.short_term_ref_pic_set_sps_flag = prior.short_term_ref_pic_set_sps_flag;
        self.st_ref_pic_set = prior.st_ref_pic_set;
        self.short_term_ref_pic_set_idx = prior.short_term_ref_pic_set_idx;
        self.num_long_term_sps = prior.num_long_term_sps;
        self.num_long_term_pics = prior.num_long_term_pics;
        self.poc_lsb_lt = prior.poc_lsb_lt;
        self.used_by_curr_pic_lt = prior.used_by_curr_pic_lt;
        self.delta_poc_msb_present_flag = prior.delta_poc_msb_present_flag;
        self.delta_poc_msb_cycle_lt = prior.delta_poc_msb_cycle_lt;
        self.slice_temporal_mvp_enabled_flag = prior.slice_temporal_mvp_enabled_flag;
        self.slice_sao_luma_flag = prior.slice_sao_luma_flag;
        self.slice_sao_chroma_flag = prior.slice_sao_chroma_flag;
        self.num_ref_idx_active_override_flag = prior.num_ref_idx_active_override_flag;
        self.num_ref_idx_l0_active_minus1 = prior.num_ref_idx_l0_active_minus1;
        self.num_ref_idx_l1_active_minus1 = prior.num_ref_idx_l1_active_minus1;
        self.ref_pic_lists_modification = prior.ref_pic_lists_modification.clone();
        self.mvd_l1_zero_flag = prior.mvd_l1_zero_flag;
        self.cabac_init_flag = prior.cabac_init_flag;
        self.collocated_from_l0_flag = prior.collocated_from_l0_flag;
        self.collocated_ref_idx = prior.collocated_ref_idx;
        self.pred_weight_table = prior.pred_weight_table.clone();
        self.five_minus_max_num_merge_cand = prior.five_minus_max_num_merge_cand;
        self.slice_qp_delta = prior.slice_qp_delta;
        self.slice_cb_qp_offset = prior.slice_cb_qp_offset;
        self.slice_cr_qp_offset = prior.slice_cr_qp_offset;
        self.slice_deblocking_filter_disabled_flag = prior.slice_deblocking_filter_disabled_flag;
        self.slice_beta_offset_div2 = prior.slice_beta_offset_div2;
        self.slice_tc_offset_div2 = prior.slice_tc_offset_div2;
        self.slice_loop_filter_across_slices_enabled_flag =
            prior.slice_loop_filter_across_slices_enabled_flag;
        self.curr_rps_idx = prior.curr_rps_idx;
        self.num_pic_total_curr = prior.num_pic_total_curr;
        self.st_rps_bits = prior.st_rps_bits;
        self.lt_rps_bits = prior.lt_rps_bits;
    }
}

/// `H265SEIAlphaChannelInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct H265SEIAlphaChannelInfo {
    pub alpha_channel_cancel_flag: bool,
    pub alpha_channel_use_idc: i32,
    pub alpha_channel_bit_depth_minus8: i32,
    pub alpha_transparent_value: i32,
    pub alpha_opaque_value: i32,
    pub alpha_channel_incr_flag: bool,
    pub alpha_channel_clip_flag: bool,
    pub alpha_channel_clip_type_flag: bool,
}

/// `H265SEIMessage`: the C++ `std::variant`. `None` is `std::monostate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum H265SEIMessage {
    #[default]
    None,
    AlphaChannelInfo(H265SEIAlphaChannelInfo),
    ContentLightLevelInfo(H26xSEIContentLightLevelInfo),
    MasteringDisplayInfo(H26xSEIMasteringDisplayInfo),
    UserDataRegisteredT35(H26xSEIUserDataRegisteredT35),
}

/// `H265SEI`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H265SEI {
    pub msgs: Vec<H265SEIMessage>,
}

/// Maps the C++ `H265Parser::ProfileIDCToVideoCodecProfile` profile values.
pub fn profile_idc_to_video_codec_profile(profile_idc: i32) -> VideoCodecProfile {
    match profile_idc {
        H265ProfileTierLevel::PROFILE_IDC_MAIN => VideoCodecProfile::HevcMain,
        H265ProfileTierLevel::PROFILE_IDC_MAIN10 => VideoCodecProfile::HevcMain10,
        H265ProfileTierLevel::PROFILE_IDC_MAIN_STILL => VideoCodecProfile::HevcMainStillPicture,
        H265ProfileTierLevel::PROFILE_IDC_RANGE_EXTENSIONS => VideoCodecProfile::HevcRext,
        H265ProfileTierLevel::PROFILE_IDC_HIGH_THROUGHPUT => VideoCodecProfile::HevcHighThroughput,
        H265ProfileTierLevel::PROFILE_IDC_MULTIVIEW_MAIN => VideoCodecProfile::HevcMultiviewMain,
        H265ProfileTierLevel::PROFILE_IDC_SCALABLE_MAIN => VideoCodecProfile::HevcScalableMain,
        H265ProfileTierLevel::PROFILE_IDC_3D_MAIN => VideoCodecProfile::Hevc3dMain,
        H265ProfileTierLevel::PROFILE_IDC_SCREEN_CONTENT_CODING => {
            VideoCodecProfile::HevcScreenExtended
        }
        H265ProfileTierLevel::PROFILE_IDC_SCALABLE_RANGE_EXTENSIONS => {
            VideoCodecProfile::HevcScalableRext
        }
        H265ProfileTierLevel::PROFILE_IDC_HIGH_THROUGHPUT_SCREEN_CONTENT_CODING => {
            VideoCodecProfile::HevcHighThroughputScreenExtended
        }
        _ => VideoCodecProfile::Unknown,
    }
}
