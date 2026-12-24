// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Data types for H.264 NAL units, parameter sets, slice headers and SEI
//! messages.
//!
//! Field names follow the H.264 syntax elements, as in the C++ structs in
//! `media/parsers/h264_parser.h`. Integer fields that the C++ stores as `int`
//! are `i32` here. Syntax elements read as `ue(v)` always fit in `i32`.

/// A NAL unit found in an Annex-B byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct H264Nalu<'a> {
    /// The NAL unit payload, starting at the NAL header and excluding the
    /// start code and any trailing zero bytes that belong to the next start
    /// code.
    pub data: &'a [u8],
    /// `nal_ref_idc` from the NAL header (0 to 3).
    pub nal_ref_idc: u8,
    /// `nal_unit_type` from the NAL header (0 to 31).
    pub nal_unit_type: u8,
}

/// Values of `nal_unit_type` (Table 7-1).
pub mod nal_unit_type {
    pub const UNSPECIFIED: u8 = 0;
    pub const NON_IDR_SLICE: u8 = 1;
    pub const SLICE_DATA_A: u8 = 2;
    pub const SLICE_DATA_B: u8 = 3;
    pub const SLICE_DATA_C: u8 = 4;
    pub const IDR_SLICE: u8 = 5;
    pub const SEI_MESSAGE: u8 = 6;
    pub const SPS: u8 = 7;
    pub const PPS: u8 = 8;
    pub const AUD: u8 = 9;
    pub const EOSEQ: u8 = 10;
    pub const EOSTREAM: u8 = 11;
    pub const FILLER: u8 = 12;
    pub const SPS_EXT: u8 = 13;
    pub const PREFIX: u8 = 14;
    pub const SUBSET_SPS: u8 = 15;
    pub const DPS: u8 = 16;
    pub const RESERVED17: u8 = 17;
    pub const RESERVED18: u8 = 18;
    pub const CODED_SLICE_AUX: u8 = 19;
    pub const CODED_SLICE_EXTENSION: u8 = 20;
}

/// Values of `profile_idc` that the parser knows about.
pub mod profile_idc {
    pub const BASELINE: i32 = 66;
    pub const CONSTRAINED_BASELINE: i32 = BASELINE;
    pub const MAIN: i32 = 77;
    pub const SCALABLE_BASELINE: i32 = 83;
    pub const SCALABLE_HIGH: i32 = 86;
    pub const HIGH: i32 = 100;
    pub const HIGH10: i32 = 110;
    pub const MULTIVIEW_HIGH: i32 = 118;
    pub const HIGH422: i32 = 122;
    pub const STEREO_HIGH: i32 = 128;
    pub const HIGH444_PREDICTIVE: i32 = 244;
}

/// Values of `level_idc` (Table A-1). Level 1b is coded as 9, or as 11 with
/// `constraint_set3_flag` for Baseline and Main.
pub mod level_idc {
    pub const LEVEL_1B: u8 = 9;
    pub const LEVEL_1_0: u8 = 10;
    pub const LEVEL_1_1: u8 = 11;
    pub const LEVEL_1_2: u8 = 12;
    pub const LEVEL_1_3: u8 = 13;
    pub const LEVEL_2_0: u8 = 20;
    pub const LEVEL_2_1: u8 = 21;
    pub const LEVEL_2_2: u8 = 22;
    pub const LEVEL_3_0: u8 = 30;
    pub const LEVEL_3_1: u8 = 31;
    pub const LEVEL_3_2: u8 = 32;
    pub const LEVEL_4_0: u8 = 40;
    pub const LEVEL_4_1: u8 = 41;
    pub const LEVEL_4_2: u8 = 42;
    pub const LEVEL_5_0: u8 = 50;
    pub const LEVEL_5_1: u8 = 51;
    pub const LEVEL_5_2: u8 = 52;
    pub const LEVEL_6_0: u8 = 60;
    pub const LEVEL_6_1: u8 = 61;
    pub const LEVEL_6_2: u8 = 62;
}

/// Length of a 4x4 scaling list.
pub const SCALING_LIST_4X4_LENGTH: usize = 16;
/// Length of an 8x8 scaling list.
pub const SCALING_LIST_8X8_LENGTH: usize = 64;

/// H.264 profile, the subset of `VideoCodecProfile` that `profile_idc` maps
/// to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum H264Profile {
    Baseline,
    Main,
    Extended,
    High,
    High10,
    High422,
    High444Predictive,
    ScalableBaseline,
    ScalableHigh,
    StereoHigh,
    MultiviewHigh,
}

impl H264Profile {
    /// Maps `profile_idc` to a profile. Returns `None` for values the parser
    /// does not know.
    pub fn from_profile_idc(profile_idc: i32) -> Option<Self> {
        Some(match profile_idc {
            profile_idc::BASELINE => Self::Baseline,
            profile_idc::MAIN => Self::Main,
            profile_idc::HIGH => Self::High,
            profile_idc::HIGH10 => Self::High10,
            profile_idc::HIGH422 => Self::High422,
            profile_idc::HIGH444_PREDICTIVE => Self::High444Predictive,
            profile_idc::SCALABLE_BASELINE => Self::ScalableBaseline,
            profile_idc::SCALABLE_HIGH => Self::ScalableHigh,
            profile_idc::STEREO_HIGH => Self::StereoHigh,
            profile_idc::MULTIVIEW_HIGH => Self::MultiviewHigh,
            _ => return None,
        })
    }
}

/// Chroma subsampling, from `chroma_format_idc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromaSampling {
    Yuv400,
    Yuv420,
    Yuv422,
    Yuv444,
    Unknown,
}

/// A size in pixels, as `gfx::Size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

/// A rectangle in pixels, as `gfx::Rect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Sequence parameter set (7.3.2.1.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct H264Sps {
    pub profile_idc: u8,
    pub constraint_set0_flag: bool,
    pub constraint_set1_flag: bool,
    pub constraint_set2_flag: bool,
    pub constraint_set3_flag: bool,
    pub constraint_set4_flag: bool,
    pub constraint_set5_flag: bool,
    pub level_idc: u8,
    pub seq_parameter_set_id: i32,
    pub chroma_format_idc: i32,
    pub separate_colour_plane_flag: bool,
    pub bit_depth_luma_minus8: i32,
    pub bit_depth_chroma_minus8: i32,
    pub qpprime_y_zero_transform_bypass_flag: bool,
    pub seq_scaling_matrix_present_flag: bool,
    pub scaling_list4x4: [[u8; SCALING_LIST_4X4_LENGTH]; 6],
    pub scaling_list8x8: [[u8; SCALING_LIST_8X8_LENGTH]; 6],
    pub log2_max_frame_num_minus4: i32,
    pub pic_order_cnt_type: i32,
    pub log2_max_pic_order_cnt_lsb_minus4: i32,
    pub delta_pic_order_always_zero_flag: bool,
    pub offset_for_non_ref_pic: i32,
    pub offset_for_top_to_bottom_field: i32,
    pub num_ref_frames_in_pic_order_cnt_cycle: i32,
    /// Computed from `offset_for_ref_frame`, as in the C++.
    pub expected_delta_per_pic_order_cnt_cycle: i32,
    pub offset_for_ref_frame: [i32; 255],
    pub max_num_ref_frames: i32,
    pub gaps_in_frame_num_value_allowed_flag: bool,
    pub pic_width_in_mbs_minus1: i32,
    pub pic_height_in_map_units_minus1: i32,
    pub frame_mbs_only_flag: bool,
    pub mb_adaptive_frame_field_flag: bool,
    pub direct_8x8_inference_flag: bool,
    pub frame_cropping_flag: bool,
    pub frame_crop_left_offset: i32,
    pub frame_crop_right_offset: i32,
    pub frame_crop_top_offset: i32,
    pub frame_crop_bottom_offset: i32,
    pub vui_parameters_present_flag: bool,
    /// Sample aspect ratio from the VUI. Zero when not signalled.
    pub sar_width: i32,
    /// Sample aspect ratio from the VUI. Zero when not signalled.
    pub sar_height: i32,
    pub bitstream_restriction_flag: bool,
    pub max_num_reorder_frames: i32,
    pub max_dec_frame_buffering: i32,
    pub video_signal_type_present_flag: bool,
    pub video_format: i32,
    pub video_full_range_flag: bool,
    pub colour_description_present_flag: bool,
    pub colour_primaries: i32,
    pub transfer_characteristics: i32,
    pub matrix_coefficients: i32,
    /// Equal to `chroma_format_idc`, or 0 when `separate_colour_plane_flag`
    /// is set.
    pub chroma_array_type: i32,
}

impl Default for H264Sps {
    fn default() -> Self {
        Self {
            profile_idc: 0,
            constraint_set0_flag: false,
            constraint_set1_flag: false,
            constraint_set2_flag: false,
            constraint_set3_flag: false,
            constraint_set4_flag: false,
            constraint_set5_flag: false,
            level_idc: 0,
            seq_parameter_set_id: 0,
            chroma_format_idc: 0,
            separate_colour_plane_flag: false,
            bit_depth_luma_minus8: 0,
            bit_depth_chroma_minus8: 0,
            qpprime_y_zero_transform_bypass_flag: false,
            seq_scaling_matrix_present_flag: false,
            scaling_list4x4: [[0; SCALING_LIST_4X4_LENGTH]; 6],
            scaling_list8x8: [[0; SCALING_LIST_8X8_LENGTH]; 6],
            log2_max_frame_num_minus4: 0,
            pic_order_cnt_type: 0,
            log2_max_pic_order_cnt_lsb_minus4: 0,
            delta_pic_order_always_zero_flag: false,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            num_ref_frames_in_pic_order_cnt_cycle: 0,
            expected_delta_per_pic_order_cnt_cycle: 0,
            offset_for_ref_frame: [0; 255],
            max_num_ref_frames: 0,
            gaps_in_frame_num_value_allowed_flag: false,
            pic_width_in_mbs_minus1: 0,
            pic_height_in_map_units_minus1: 0,
            frame_mbs_only_flag: false,
            mb_adaptive_frame_field_flag: false,
            direct_8x8_inference_flag: false,
            frame_cropping_flag: false,
            frame_crop_left_offset: 0,
            frame_crop_right_offset: 0,
            frame_crop_top_offset: 0,
            frame_crop_bottom_offset: 0,
            vui_parameters_present_flag: false,
            sar_width: 0,
            sar_height: 0,
            bitstream_restriction_flag: false,
            max_num_reorder_frames: 0,
            max_dec_frame_buffering: 0,
            video_signal_type_present_flag: false,
            video_format: 0,
            video_full_range_flag: false,
            colour_description_present_flag: false,
            colour_primaries: 0,
            transfer_characteristics: 0,
            matrix_coefficients: 0,
            chroma_array_type: 0,
        }
    }
}

impl H264Sps {
    /// Returns the coded frame size in pixels, or `None` if it overflows.
    pub fn coded_size(&self) -> Option<Size> {
        // Interlaced frames are twice the height of each field.
        let mb_unit: i32 = 16;
        let map_unit: i32 = if self.frame_mbs_only_flag { 16 } else { 32 };
        // Check the limits before multiplying, as the C++ does.
        let max_mb_minus1 = i32::MAX / mb_unit - 1;
        let max_map_units_minus1 = i32::MAX / map_unit - 1;
        if self.pic_width_in_mbs_minus1 > max_mb_minus1
            || self.pic_height_in_map_units_minus1 > max_map_units_minus1
        {
            return None;
        }
        Some(Size {
            width: mb_unit.checked_mul(self.pic_width_in_mbs_minus1.checked_add(1)?)?,
            height: map_unit.checked_mul(self.pic_height_in_map_units_minus1.checked_add(1)?)?,
        })
    }

    /// Returns the visible rectangle after frame cropping, or `None` if the
    /// cropping is invalid.
    ///
    /// Negative crop offsets are rejected. They cannot come from a parsed
    /// SPS, which only stores `ue(v)` values.
    pub fn visible_rect(&self) -> Option<Rect> {
        let coded = self.coded_size()?;
        if !self.frame_cropping_flag {
            return Some(Rect {
                x: 0,
                y: 0,
                width: coded.width,
                height: coded.height,
            });
        }
        let (crop_unit_x, crop_unit_y) = if self.chroma_array_type == 0 {
            (1, if self.frame_mbs_only_flag { 1 } else { 2 })
        } else {
            // Section 6.2: chroma_format_idc 1 is 4:2:0, 2 is 4:2:2, 3 is
            // 4:4:4. Everything else has chroma_array_type 0.
            let sub_width_c = if self.chroma_format_idc > 2 { 1 } else { 2 };
            let sub_height_c = if self.chroma_format_idc > 1 { 1 } else { 2 };
            let frame_factor = if self.frame_mbs_only_flag { 1 } else { 2 };
            (sub_width_c, sub_height_c * frame_factor)
        };
        let offsets = [
            self.frame_crop_left_offset,
            self.frame_crop_right_offset,
            self.frame_crop_top_offset,
            self.frame_crop_bottom_offset,
        ];
        if offsets.iter().any(|&offset| offset < 0) {
            return None;
        }
        // Check the offsets against the coded size before multiplying.
        if coded.width / crop_unit_x < self.frame_crop_left_offset
            || coded.width / crop_unit_x < self.frame_crop_right_offset
            || coded.height / crop_unit_y < self.frame_crop_top_offset
            || coded.height / crop_unit_y < self.frame_crop_bottom_offset
        {
            return None;
        }
        let crop_left = crop_unit_x * self.frame_crop_left_offset;
        let crop_right = crop_unit_x * self.frame_crop_right_offset;
        let crop_top = crop_unit_y * self.frame_crop_top_offset;
        let crop_bottom = crop_unit_y * self.frame_crop_bottom_offset;
        // Reject crops that remove the whole frame.
        let width = coded.width.checked_sub(crop_left)?;
        let height = coded.height.checked_sub(crop_top)?;
        if width <= crop_right || height <= crop_bottom {
            return None;
        }
        Some(Rect {
            x: crop_left,
            y: crop_top,
            width: width - crop_right,
            height: height - crop_bottom,
        })
    }

    /// Returns the chroma subsampling from `chroma_format_idc`.
    pub fn chroma_sampling(&self) -> ChromaSampling {
        match self.chroma_format_idc {
            0 => ChromaSampling::Yuv400,
            1 => ChromaSampling::Yuv420,
            2 => ChromaSampling::Yuv422,
            3 => ChromaSampling::Yuv444,
            _ => ChromaSampling::Unknown,
        }
    }

    /// Returns the indicated level, with Level 1b reported as 9 (Tables A-1
    /// and A-2).
    pub fn indicated_level(&self) -> u8 {
        // Baseline, Constrained Baseline and Main at level_idc 11 with
        // constraint_set3_flag set is Level 1b.
        let is_baseline_or_main = matches!(
            i32::from(self.profile_idc),
            profile_idc::BASELINE | profile_idc::MAIN
        );
        if is_baseline_or_main
            && self.level_idc == level_idc::LEVEL_1_1
            && self.constraint_set3_flag
        {
            return level_idc::LEVEL_1B;
        }
        self.level_idc
    }

    /// Returns true if the indicated level is at or below `target_level`.
    /// Level 1.0 < 1b < 1.1 < 1.2 and so on.
    pub fn indicated_level_within_target(&self, target_level: u8) -> bool {
        let level = self.indicated_level();
        match target_level {
            level_idc::LEVEL_1_0 => level == level_idc::LEVEL_1_0,
            level_idc::LEVEL_1B => level == level_idc::LEVEL_1_0 || level == level_idc::LEVEL_1B,
            _ => level <= target_level,
        }
    }

    /// Returns `level_idc` and `constraint_set3_flag` for the given profile
    /// and level (Section A.3.1). Level 1b is coded as 11 with
    /// `constraint_set3_flag` for Baseline and Main.
    pub fn level_config_from_profile_level(profile: H264Profile, level: u8) -> (u8, bool) {
        if matches!(profile, H264Profile::Baseline | H264Profile::Main)
            && level == level_idc::LEVEL_1B
        {
            (level_idc::LEVEL_1_1, true)
        } else {
            (level, false)
        }
    }
}

/// Picture parameter set (7.3.2.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct H264Pps {
    pub pic_parameter_set_id: i32,
    pub seq_parameter_set_id: i32,
    pub entropy_coding_mode_flag: bool,
    pub bottom_field_pic_order_in_frame_present_flag: bool,
    /// Slice groups are not supported. Parsing a PPS with more than one slice
    /// group fails.
    pub num_slice_groups_minus1: i32,
    pub num_ref_idx_l0_default_active_minus1: i32,
    pub num_ref_idx_l1_default_active_minus1: i32,
    pub weighted_pred_flag: bool,
    pub weighted_bipred_idc: i32,
    pub pic_init_qp_minus26: i32,
    pub pic_init_qs_minus26: i32,
    pub chroma_qp_index_offset: i32,
    pub deblocking_filter_control_present_flag: bool,
    pub constrained_intra_pred_flag: bool,
    pub redundant_pic_cnt_present_flag: bool,
    pub transform_8x8_mode_flag: bool,
    pub pic_scaling_matrix_present_flag: bool,
    pub scaling_list4x4: [[u8; SCALING_LIST_4X4_LENGTH]; 6],
    pub scaling_list8x8: [[u8; SCALING_LIST_8X8_LENGTH]; 6],
    pub second_chroma_qp_index_offset: i32,
}

impl Default for H264Pps {
    fn default() -> Self {
        Self {
            pic_parameter_set_id: 0,
            seq_parameter_set_id: 0,
            entropy_coding_mode_flag: false,
            bottom_field_pic_order_in_frame_present_flag: false,
            num_slice_groups_minus1: 0,
            num_ref_idx_l0_default_active_minus1: 0,
            num_ref_idx_l1_default_active_minus1: 0,
            weighted_pred_flag: false,
            weighted_bipred_idc: 0,
            pic_init_qp_minus26: 0,
            pic_init_qs_minus26: 0,
            chroma_qp_index_offset: 0,
            deblocking_filter_control_present_flag: false,
            constrained_intra_pred_flag: false,
            redundant_pic_cnt_present_flag: false,
            transform_8x8_mode_flag: false,
            pic_scaling_matrix_present_flag: false,
            scaling_list4x4: [[0; SCALING_LIST_4X4_LENGTH]; 6],
            scaling_list8x8: [[0; SCALING_LIST_8X8_LENGTH]; 6],
            second_chroma_qp_index_offset: 0,
        }
    }
}

/// One entry of `ref_pic_list_modification()` (7.3.3.1).
///
/// The C++ stores `abs_diff_pic_num_minus1` and `long_term_pic_num` in a
/// union. Here the single `value` field is read through accessors that
/// return it only for the matching `modification_of_pic_nums_idc`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct H264ModificationOfPicNum {
    pub modification_of_pic_nums_idc: i32,
    value: i32,
}

impl H264ModificationOfPicNum {
    /// Returns `abs_diff_pic_num_minus1` when `modification_of_pic_nums_idc`
    /// is 0 or 1.
    pub fn abs_diff_pic_num_minus1(&self) -> Option<i32> {
        matches!(self.modification_of_pic_nums_idc, 0 | 1).then_some(self.value)
    }

    /// Returns `long_term_pic_num` when `modification_of_pic_nums_idc` is 2.
    pub fn long_term_pic_num(&self) -> Option<i32> {
        (self.modification_of_pic_nums_idc == 2).then_some(self.value)
    }

    pub(crate) fn set_value(&mut self, value: i32) {
        self.value = value;
    }
}

/// Explicit weighted prediction factors for one reference list (7.3.3.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct H264WeightingFactors {
    pub luma_weight_flag: bool,
    pub chroma_weight_flag: bool,
    pub luma_weight: [i32; 32],
    pub luma_offset: [i32; 32],
    pub chroma_weight: [[i32; 2]; 32],
    pub chroma_offset: [[i32; 2]; 32],
}

/// One `memory_management_control_operation` entry (7.3.3.3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct H264DecRefPicMarking {
    pub memory_mgmnt_control_operation: i32,
    pub difference_of_pic_nums_minus1: i32,
    pub long_term_pic_num: i32,
    pub long_term_frame_idx: i32,
    pub max_long_term_frame_idx_plus1: i32,
}

/// Slice types, before taking `slice_type % 5`.
pub mod slice_type {
    pub const P: i32 = 0;
    pub const B: i32 = 1;
    pub const I: i32 = 2;
    pub const SP: i32 = 3;
    pub const SI: i32 = 4;
}

/// Slice header (7.3.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct H264SliceHeader {
    /// From the NAL header.
    pub idr_pic_flag: bool,
    /// From the NAL header.
    pub nal_ref_idc: u8,
    /// Size of the NAL unit payload, in bytes.
    pub nalu_size: usize,
    /// Calculated: bits of the slice header, excluding emulation-prevention
    /// bytes.
    pub header_bit_size: usize,
    pub first_mb_in_slice: i32,
    pub slice_type: i32,
    pub pic_parameter_set_id: i32,
    pub colour_plane_id: i32,
    pub frame_num: i32,
    pub field_pic_flag: bool,
    pub bottom_field_flag: bool,
    pub idr_pic_id: i32,
    pub pic_order_cnt_lsb: i32,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt0: i32,
    pub delta_pic_order_cnt1: i32,
    pub redundant_pic_cnt: i32,
    pub direct_spatial_mv_pred_flag: bool,
    pub num_ref_idx_active_override_flag: bool,
    pub num_ref_idx_l0_active_minus1: i32,
    pub num_ref_idx_l1_active_minus1: i32,
    pub ref_pic_list_modification_flag_l0: bool,
    pub ref_pic_list_modification_flag_l1: bool,
    pub ref_list_l0_modifications: [H264ModificationOfPicNum; 32],
    pub ref_list_l1_modifications: [H264ModificationOfPicNum; 32],
    pub luma_log2_weight_denom: i32,
    pub chroma_log2_weight_denom: i32,
    pub luma_weight_l0_flag: bool,
    pub chroma_weight_l0_flag: bool,
    pub pred_weight_table_l0: H264WeightingFactors,
    pub luma_weight_l1_flag: bool,
    pub chroma_weight_l1_flag: bool,
    pub pred_weight_table_l1: H264WeightingFactors,
    pub no_output_of_prior_pics_flag: bool,
    pub long_term_reference_flag: bool,
    pub adaptive_ref_pic_marking_mode_flag: bool,
    pub ref_pic_marking: [H264DecRefPicMarking; 32],
    pub cabac_init_idc: i32,
    pub slice_qp_delta: i32,
    pub sp_for_switch_flag: bool,
    pub slice_qs_delta: i32,
    pub disable_deblocking_filter_idc: i32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
    /// Calculated: bits of `dec_ref_pic_marking()`, excluding
    /// emulation-prevention bytes.
    pub dec_ref_pic_marking_bit_size: usize,
    /// Calculated: bits of the picture order count syntax, excluding
    /// emulation-prevention bytes.
    pub pic_order_cnt_bit_size: usize,
}

impl H264SliceHeader {
    pub fn is_p_slice(&self) -> bool {
        self.slice_type % 5 == slice_type::P
    }

    pub fn is_b_slice(&self) -> bool {
        self.slice_type % 5 == slice_type::B
    }

    pub fn is_i_slice(&self) -> bool {
        self.slice_type % 5 == slice_type::I
    }

    pub fn is_sp_slice(&self) -> bool {
        self.slice_type % 5 == slice_type::SP
    }

    pub fn is_si_slice(&self) -> bool {
        self.slice_type % 5 == slice_type::SI
    }
}

/// Recovery point SEI message (D.1.8).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct H264SeiRecoveryPoint {
    pub recovery_frame_cnt: i32,
    pub exact_match_flag: bool,
    pub broken_link_flag: bool,
    pub changing_slice_group_idc: i32,
}

/// Content light level SEI message (D.2.35).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeiContentLightLevelInfo {
    pub max_content_light_level: u16,
    pub max_picture_average_light_level: u16,
}

/// Mastering display colour volume SEI message (D.2.28).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeiMasteringDisplayInfo {
    /// `[primary][x or y]` for the three primaries.
    pub display_primaries: [[u16; 2]; 3],
    pub white_points: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}

/// User data registered by ITU-T T.35 SEI message (D.2.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeiUserDataRegisteredT35 {
    pub country_code: u8,
    /// Present only when `country_code` is 0xff.
    pub country_code_extension_byte: u8,
    pub payload: Vec<u8>,
}

/// A parsed SEI message. Payload types the parser does not handle are
/// skipped and do not appear in the output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum H264SeiMessage {
    RecoveryPoint(H264SeiRecoveryPoint),
    ContentLightLevelInfo(SeiContentLightLevelInfo),
    MasteringDisplayInfo(SeiMasteringDisplayInfo),
    UserDataRegisteredT35(SeiUserDataRegisteredT35),
}

/// Errors returned by the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum H264Error {
    /// The stream is malformed, or a value is out of the range the spec
    /// allows.
    InvalidStream,
    /// The stream uses a feature the parser does not support, such as slice
    /// groups or interlaced fields.
    UnsupportedStream,
    /// No further NAL unit is available.
    EndOfStream,
}

impl std::fmt::Display for H264Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::InvalidStream => "invalid H.264 stream",
            Self::UnsupportedStream => "unsupported H.264 stream",
            Self::EndOfStream => "end of H.264 stream",
        };
        f.write_str(text)
    }
}

impl std::error::Error for H264Error {}

/// Result type used by the parser.
pub type H264Result<T> = Result<T, H264Error>;
