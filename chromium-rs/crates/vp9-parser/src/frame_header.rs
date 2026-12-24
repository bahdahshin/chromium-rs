// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Frame header and parser state types. Port of the data types in
//! `media/parsers/vp9_parser.h`.

/// Number of reference slots, `kVp9NumRefFrames` in C++.
pub const NUM_REF_FRAMES: usize = 8;
/// Number of references an inter frame names, `kVp9NumRefsPerFrame`.
pub const NUM_REFS_PER_FRAME: usize = 3;
/// Number of saved entropy contexts, `kVp9NumFrameContexts`.
pub const NUM_FRAME_CONTEXTS: usize = 4;
/// Highest profile the parser accepts, exclusive (`kVp9MaxProfile`).
pub const MAX_PROFILE: u8 = 4;
/// The probability value that means "no update", `kVp9MaxProb`.
pub const MAX_PROB: u8 = 255;

/// Index of the intra reference type, `VP9_FRAME_INTRA`.
pub const REF_FRAME_INTRA: usize = 0;
/// Index of the LAST reference type, `VP9_FRAME_LAST`.
pub const REF_FRAME_LAST: usize = 1;
/// Index of the GOLDEN reference type, `VP9_FRAME_GOLDEN`.
pub const REF_FRAME_GOLDEN: usize = 2;
/// Index of the ALTREF reference type, `VP9_FRAME_ALTREF`.
pub const REF_FRAME_ALTREF: usize = 3;
/// Number of reference types, `VP9_FRAME_MAX`.
pub const REF_FRAME_MAX: usize = 4;

/// Number of segments, `Vp9SegmentationParams::kNumSegments`.
pub const NUM_SEGMENTS: usize = 8;
/// Number of segment tree probabilities.
pub const NUM_TREE_PROBS: usize = NUM_SEGMENTS - 1;
/// Number of segment prediction probabilities.
pub const NUM_PREDICTION_PROBS: usize = 3;
/// Segment feature: alternate quantizer, `SEG_LVL_ALT_Q`.
pub const SEG_LVL_ALT_Q: usize = 0;
/// Segment feature: alternate loop filter level, `SEG_LVL_ALT_LF`.
pub const SEG_LVL_ALT_LF: usize = 1;
/// Segment feature: reference frame, `SEG_LVL_REF_FRAME`.
pub const SEG_LVL_REF_FRAME: usize = 2;
/// Segment feature: skip, `SEG_LVL_SKIP`.
pub const SEG_LVL_SKIP: usize = 3;
/// Number of segment features, `SEG_LVL_MAX`.
pub const SEG_LVL_MAX: usize = 4;

/// Number of loop filter mode deltas, `Vp9LoopFilterParams::kNumModeDeltas`.
pub const NUM_MODE_DELTAS: usize = 2;

/// Color space as coded in the color config, `Vp9ColorSpace`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSpace {
    #[default]
    Unknown,
    Bt601,
    Bt709,
    Smpte170,
    Smpte240,
    Bt2020,
    Reserved,
    Srgb,
}

impl ColorSpace {
    /// Maps the 3-bit `color_space` syntax element to a color space. Every
    /// 3-bit value has a meaning, so this never fails.
    pub(crate) fn from_bits(value: u32) -> Self {
        match value {
            0 => Self::Unknown,
            1 => Self::Bt601,
            2 => Self::Bt709,
            3 => Self::Smpte170,
            4 => Self::Smpte240,
            5 => Self::Bt2020,
            6 => Self::Reserved,
            _ => Self::Srgb,
        }
    }
}

/// Interpolation filter, `Vp9InterpolationFilter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InterpolationFilter {
    #[default]
    EightTap,
    EightTapSmooth,
    EightTapSharp,
    Bilinear,
    Switchable,
}

/// Whether a frame is a key frame or an inter frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameType {
    #[default]
    Key,
    Inter,
}

/// Frame size in pixels. Used for the allocation size of SVC frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

impl FrameSize {
    /// Returns true if either dimension is zero, matching `gfx::Size`.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Replaces each dimension with the larger of the two sizes.
    pub(crate) fn set_to_max(&mut self, other: FrameSize) {
        self.width = self.width.max(other.width);
        self.height = self.height.max(other.height);
    }
}

/// Segmentation parameters. These persist across frames in the parser state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SegmentationParams {
    pub enabled: bool,
    pub update_map: bool,
    pub update_data: bool,
    pub temporal_update: bool,
    pub abs_or_delta_update: bool,
    pub tree_probs: [u8; NUM_TREE_PROBS],
    pub pred_probs: [u8; NUM_PREDICTION_PROBS],
    pub feature_enabled: [[bool; SEG_LVL_MAX]; NUM_SEGMENTS],
    pub feature_data: [[i16; SEG_LVL_MAX]; NUM_SEGMENTS],
    /// Dequantizer values `[dc, ac]` per segment, from section 8.6.1.
    pub y_dequant: [[i16; 2]; NUM_SEGMENTS],
    /// Dequantizer values `[dc, ac]` per segment, from section 8.6.1.
    pub uv_dequant: [[i16; 2]; NUM_SEGMENTS],
}

impl SegmentationParams {
    /// Returns whether `feature` is enabled for `seg_id`. Out-of-range
    /// arguments return false.
    pub fn feature_enabled(&self, seg_id: usize, feature: usize) -> bool {
        self.feature_enabled
            .get(seg_id)
            .and_then(|row| row.get(feature))
            .copied()
            .unwrap_or(false)
    }

    /// Returns the data of `feature` for `seg_id`. Out-of-range arguments
    /// return 0.
    pub fn feature_data(&self, seg_id: usize, feature: usize) -> i16 {
        self.feature_data
            .get(seg_id)
            .and_then(|row| row.get(feature))
            .copied()
            .unwrap_or(0)
    }
}

/// Loop filter parameters. These persist across frames in the parser state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoopFilterParams {
    pub level: u8,
    pub sharpness: u8,
    pub delta_enabled: bool,
    pub delta_update: bool,
    pub update_ref_deltas: [bool; REF_FRAME_MAX],
    pub ref_deltas: [i8; REF_FRAME_MAX],
    pub update_mode_deltas: [bool; NUM_MODE_DELTAS],
    pub mode_deltas: [i8; NUM_MODE_DELTAS],
    /// Filter levels per segment, reference type and mode, computed from the
    /// fields above (section 8.8.1). The values are kept as they were before
    /// the most recent frame when that frame had a loop filter level of 0.
    pub lvl: [[[u8; NUM_MODE_DELTAS]; REF_FRAME_MAX]; NUM_SEGMENTS],
}

/// Quantizer parameters of one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuantizationParams {
    pub base_q_idx: u8,
    pub delta_q_y_dc: i8,
    pub delta_q_uv_dc: i8,
    pub delta_q_uv_ac: i8,
}

impl QuantizationParams {
    /// Returns true if the frame is coded losslessly.
    pub fn is_lossless(&self) -> bool {
        self.base_q_idx == 0
            && self.delta_q_y_dc == 0
            && self.delta_q_uv_dc == 0
            && self.delta_q_uv_ac == 0
    }
}

/// Coefficient probabilities for one `[tx size][plane][ref]`, indexed as
/// `[band][context][token]`.
pub type CoefBands = [[[u8; 3]; 6]; 6];

/// Entropy context used while decoding a frame, `Vp9FrameContext`.
///
/// The dimensions match the C++ struct. Probability arrays are indexed in
/// the same order as the C++ declarations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameContext {
    pub tx_probs_8x8: [[u8; 1]; 2],
    pub tx_probs_16x16: [[u8; 2]; 2],
    pub tx_probs_32x32: [[u8; 3]; 2],
    /// Indexed as `[tx size][plane][ref][band][context][token]`.
    pub coef_probs: [[[CoefBands; 2]; 2]; 4],
    pub skip_prob: [u8; 3],
    pub inter_mode_probs: [[u8; 3]; 7],
    pub interp_filter_probs: [[u8; 2]; 4],
    pub is_inter_prob: [u8; 4],
    pub comp_mode_prob: [u8; 5],
    pub single_ref_prob: [[u8; 2]; 5],
    pub comp_ref_prob: [u8; 5],
    pub y_mode_probs: [[u8; 9]; 4],
    pub uv_mode_probs: [[u8; 9]; 10],
    pub partition_probs: [[u8; 3]; 16],
    pub mv_joint_probs: [u8; 3],
    pub mv_sign_prob: [u8; 2],
    pub mv_class_probs: [[u8; 10]; 2],
    pub mv_class0_bit_prob: [u8; 2],
    pub mv_bits_prob: [[u8; 10]; 2],
    pub mv_class0_fr_probs: [[[u8; 3]; 2]; 2],
    pub mv_fr_probs: [[u8; 3]; 2],
    pub mv_class0_hp_prob: [u8; 2],
    pub mv_hp_prob: [u8; 2],
}

impl FrameContext {
    /// Returns true if every probability that the spec requires to be
    /// non-zero is non-zero. This is `Vp9FrameContext::IsValid()`.
    pub fn is_valid(&self) -> bool {
        fn no_zero(probs: &[u8]) -> bool {
            !probs.contains(&0)
        }
        fn no_zero_2d<const N: usize>(rows: &[[u8; N]]) -> bool {
            rows.iter().all(|row| no_zero(row))
        }

        if !no_zero(self.tx_probs_8x8.as_flattened())
            || !no_zero(self.tx_probs_16x16.as_flattened())
            || !no_zero(self.tx_probs_32x32.as_flattened())
        {
            return false;
        }
        // Band 0 only has three contexts in use, so only those are checked.
        // Every other band is checked in full.
        for tx in &self.coef_probs {
            for plane in tx {
                for reference in plane {
                    let band0_ok = reference[0]
                        .iter()
                        .take(3)
                        .all(|ctx| no_zero(ctx.as_slice()));
                    let rest_ok = reference[1..]
                        .iter()
                        .all(|band| band.iter().all(|ctx| no_zero(ctx.as_slice())));
                    if !band0_ok || !rest_ok {
                        return false;
                    }
                }
            }
        }
        no_zero(&self.skip_prob)
            && no_zero_2d(&self.inter_mode_probs)
            && no_zero_2d(&self.interp_filter_probs)
            && no_zero(&self.is_inter_prob)
            && no_zero(&self.comp_mode_prob)
            && no_zero_2d(&self.single_ref_prob)
            && no_zero(&self.comp_ref_prob)
            && no_zero_2d(&self.y_mode_probs)
            && no_zero_2d(&self.uv_mode_probs)
            && no_zero_2d(&self.partition_probs)
            && no_zero(&self.mv_joint_probs)
            && no_zero(&self.mv_sign_prob)
            && no_zero_2d(&self.mv_class_probs)
            && no_zero(&self.mv_class0_bit_prob)
            && no_zero_2d(&self.mv_bits_prob)
            && self
                .mv_class0_fr_probs
                .as_flattened()
                .iter()
                .all(|row| no_zero(row.as_slice()))
            && no_zero_2d(&self.mv_fr_probs)
            && no_zero(&self.mv_class0_hp_prob)
            && no_zero(&self.mv_hp_prob)
    }
}

/// Parsed VP9 frame header, `Vp9FrameHeader`.
///
/// The fields `segmentation`, `loop_filter` and `frame_context` are copies
/// taken during uncompressed header parsing. They are not updated later when
/// the parser state changes, which matches the C++ behaviour.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameHeader {
    pub profile: u8,
    pub show_existing_frame: bool,
    pub frame_to_show_map_idx: u8,
    pub frame_type: FrameType,
    pub show_frame: bool,
    pub error_resilient_mode: bool,
    pub bit_depth: u8,
    pub color_space: ColorSpace,
    pub color_range: bool,
    pub subsampling_x: u8,
    pub subsampling_y: u8,
    /// Range 1..=65536.
    pub frame_width: u32,
    /// Range 1..=65536.
    pub frame_height: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub intra_only: bool,
    pub reset_frame_context: u8,
    pub refresh_frame_flags: u8,
    pub ref_frame_idx: [u8; NUM_REFS_PER_FRAME],
    pub ref_frame_sign_bias: [bool; REF_FRAME_MAX],
    pub allow_high_precision_mv: bool,
    pub interpolation_filter: InterpolationFilter,
    pub refresh_frame_context: bool,
    pub frame_parallel_decoding_mode: bool,
    pub frame_context_idx: u8,
    /// Used only when saving probabilities. `frame_context_idx` is used
    /// otherwise.
    pub frame_context_idx_to_save_probs: u8,
    pub quant_params: QuantizationParams,
    pub tile_cols_log2: u8,
    pub tile_rows_log2: u8,
    /// Size of the compressed header in bytes.
    pub header_size_in_bytes: usize,
    /// Size of the uncompressed header in bytes.
    pub uncompressed_header_size: usize,
    /// Entropy context after header parsing.
    pub frame_context: FrameContext,
    pub segmentation: SegmentationParams,
    pub loop_filter: LoopFilterParams,
}

impl FrameHeader {
    /// Returns true for a key frame. A frame that shows an existing frame is
    /// never a key frame.
    pub fn is_keyframe(&self) -> bool {
        !self.show_existing_frame && self.frame_type == FrameType::Key
    }

    /// Returns true for an intra frame: a key frame or an intra-only frame.
    pub fn is_intra(&self) -> bool {
        !self.show_existing_frame && (self.frame_type == FrameType::Key || self.intra_only)
    }

    /// Returns whether reference slot `i` is refreshed by this frame.
    pub fn refresh_flag(&self, i: usize) -> bool {
        i < NUM_REF_FRAMES && (self.refresh_frame_flags >> i) & 1 == 1
    }
}

/// State kept for one reference slot, `Vp9Parser::ReferenceSlot`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReferenceSlot {
    pub initialized: bool,
    pub frame_width: u32,
    pub frame_height: u32,
    pub subsampling_x: u8,
    pub subsampling_y: u8,
    pub bit_depth: u8,
    pub profile: u8,
    pub color_space: ColorSpace,
}
