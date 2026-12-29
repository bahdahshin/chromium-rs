// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/av1_builder.h`: packs AV1 OBUs, sequence headers and frame
//! headers into bits, for the AV1 encoders.
//!
//! The C++ nested types `AV1BitstreamBuilder::SequenceHeader`,
//! `AV1BitstreamBuilder::FrameHeader` and `AV1BitstreamBuilder::TileInfoLimits`
//! are top-level types here, `AV1SequenceHeader`, `AV1FrameHeader` and
//! `AV1TileInfoLimits`, because Rust has no nested types.
//!
//! Functions that C++ checks with CHECK panic in the same cases. Functions that
//! C++ checks with DCHECK use `debug_assert!`.

use crate::cpp::clamp_cpp;
use crate::cpp::max_cpp;
use crate::cpp::min_cpp;
use crate::libgav1::*;

/// `AV1BitstreamBuilder::kMaxTemporalLayerNum`.
pub const K_MAX_TEMPORAL_LAYER_NUM: usize = 3;

const K_PRIMARY_REFERENCE_NONE: u8 = 7;
/// Spec 6.10.2 REFS_PER_FRAME, and NUM_REF_FRAMES for the DPB.
const K_REFS_PER_FRAME: usize = 7;
const K_NUM_REF_FRAMES: usize = 8;
const K_ALL_FRAMES: u8 = 0xFF;

/// `AV1BitstreamBuilder::TileInfoLimits`: `sbCols`, `sbRows` and the log2 tile
/// bounds of tile_info() (spec 5.9.15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AV1TileInfoLimits {
    pub sb_cols: i32,
    pub sb_rows: i32,
    pub min_log2_tile_cols: i32,
    pub max_log2_tile_cols: i32,
    pub max_log2_tile_rows: i32,
    pub min_log2_tiles: i32,
}

/// `AV1BitstreamBuilder::SequenceHeader`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AV1SequenceHeader {
    pub profile: u32,
    pub operating_points_cnt_minus_1: u32,
    pub level: [u32; K_MAX_TEMPORAL_LAYER_NUM],
    pub tier: [u32; K_MAX_TEMPORAL_LAYER_NUM],
    pub frame_width_bits_minus_1: u32,
    pub frame_height_bits_minus_1: u32,
    pub width: u32,
    pub height: u32,
    pub use_128x128_superblock: bool,
    pub enable_filter_intra: bool,
    pub enable_intra_edge_filter: bool,
    pub enable_interintra_compound: bool,
    pub enable_masked_compound: bool,
    pub enable_warped_motion: bool,
    pub enable_dual_filter: bool,
    pub enable_order_hint: bool,
    pub enable_jnt_comp: bool,
    pub enable_ref_frame_mvs: bool,
    pub order_hint_bits_minus_1: u32,
    pub enable_superres: bool,
    pub enable_cdef: bool,
    pub enable_restoration: bool,
    /// Bit depth of the coded stream. Must be 8 or 10, or 12 for profile 2.
    pub bit_depth: u8,
    pub color_description_present_flag: bool,
    pub color_primaries: Libgav1ColorPrimary,
    pub transfer_characteristics: Libgav1TransferCharacteristics,
    pub matrix_coefficients: Libgav1MatrixCoefficients,
    pub color_range: Libgav1ColorRange,
    pub chroma_sample_position: Libgav1ChromaSamplePosition,
    pub separate_uv_delta_q: bool,
}

impl Default for AV1SequenceHeader {
    /// The defaults of the C++ member initialisers.
    fn default() -> Self {
        Self {
            profile: 0,
            operating_points_cnt_minus_1: 0,
            level: [0; K_MAX_TEMPORAL_LAYER_NUM],
            tier: [0; K_MAX_TEMPORAL_LAYER_NUM],
            frame_width_bits_minus_1: 0,
            frame_height_bits_minus_1: 0,
            width: 0,
            height: 0,
            use_128x128_superblock: false,
            enable_filter_intra: false,
            enable_intra_edge_filter: false,
            enable_interintra_compound: false,
            enable_masked_compound: false,
            enable_warped_motion: false,
            enable_dual_filter: false,
            enable_order_hint: false,
            enable_jnt_comp: false,
            enable_ref_frame_mvs: false,
            order_hint_bits_minus_1: 0,
            enable_superres: false,
            enable_cdef: false,
            enable_restoration: false,
            bit_depth: 8,
            color_description_present_flag: false,
            color_primaries: LIBGAV1_COLOR_PRIMARY_BT709,
            transfer_characteristics: LIBGAV1_TRANSFER_CHARACTERISTICS_BT709,
            matrix_coefficients: LIBGAV1_MATRIX_COEFFICIENTS_BT709,
            color_range: LIBGAV1_COLOR_RANGE_STUDIO,
            chroma_sample_position: LIBGAV1_CHROMA_SAMPLE_POSITION_UNKNOWN,
            separate_uv_delta_q: true,
        }
    }
}

/// `AV1BitstreamBuilder::FrameHeader`. `tx_mode` is the `uint8_t` of C++, and
/// holds one of the [`TxMode`] values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AV1FrameHeader {
    pub frame_type: FrameType,
    pub error_resilient_mode: bool,
    pub disable_cdf_update: bool,
    pub disable_frame_end_update_cdf: bool,
    pub base_qindex: u32,
    pub delta_q_y_dc: i8,
    pub delta_q_u_dc: i8,
    pub delta_q_u_ac: i8,
    pub delta_q_v_dc: i8,
    pub delta_q_v_ac: i8,
    pub using_qmatrix: bool,
    pub qm_y: u8,
    pub qm_u: u8,
    pub qm_v: u8,
    pub order_hint: u8,
    pub filter_level: [u32; 2],
    pub filter_level_u: u32,
    pub filter_level_v: u32,
    pub sharpness_level: u32,
    pub loop_filter_delta_enabled: bool,
    pub loop_filter_delta_update: bool,
    pub update_ref_delta: bool,
    pub loop_filter_ref_deltas: [i8; 8],
    pub update_mode_delta: bool,
    pub loop_filter_mode_deltas: [i8; 2],
    pub delta_lf_present: bool,
    pub delta_lf_res: u8,
    pub delta_lf_multi: bool,
    pub delta_q_present: bool,
    pub delta_q_res: u8,
    pub primary_ref_frame: u8,
    pub ref_frame_idx: [u8; K_REFS_PER_FRAME],
    pub refresh_frame_flags: u8,
    pub ref_order_hint: [u32; 8],
    pub cdef_damping_minus_3: u8,
    pub cdef_bits: u8,
    pub cdef_y_pri_strength: [u8; 8],
    pub cdef_y_sec_strength: [u8; 8],
    pub cdef_uv_pri_strength: [u8; 8],
    pub cdef_uv_sec_strength: [u8; 8],
    pub restoration_type: [LoopRestorationType; 3],
    /// `lr_unit_shift` and `lr_uv_shift` with `use_128x128_superblock`
    /// considered.
    pub lr_unit_shift: u8,
    pub lr_uv_shift: u8,
    /// One of the [`TxMode`] values.
    pub tx_mode: u8,
    pub reduced_tx_set: bool,
    pub segmentation_enabled: bool,
    pub segmentation_update_map: bool,
    pub segmentation_temporal_update: bool,
    pub segmentation_update_data: bool,
    pub segment_number: u32,
    pub feature_enabled: [[bool; SEGMENT_FEATURE_MAX]; MAX_SEGMENTS],
    pub feature_data: [[i16; SEGMENT_FEATURE_MAX]; MAX_SEGMENTS],
    pub allow_screen_content_tools: bool,
    pub allow_intrabc: bool,
    pub reference_select: bool,
    pub interpolation_filter: InterpolationFilter,
    /// The requested TileColsLog2 and TileRowsLog2 (spec 5.9.15). They are
    /// raised to the frame size's minimum, so 0 means the minimal grid. They
    /// must not exceed its maximum.
    pub tile_cols_log2: u8,
    pub tile_rows_log2: u8,
    /// Only written to the bitstream when there is more than one tile.
    pub context_update_tile_id: u32,
    pub tile_size_bytes_minus_1: u8,
}

/// The TileColsLog2 and TileRowsLog2 that are coded for a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TileGridLog2 {
    cols: i32,
    rows: i32,
}

/// Packs bits, most significant bit first. Writes are queued until
/// [`AV1BitstreamBuilder::flush`].
#[derive(Clone, Debug, Default)]
pub struct AV1BitstreamBuilder {
    /// `(value, number of bits)` for each write.
    queued_writes: Vec<(u64, usize)>,
    total_outstanding_bits: usize,
}

impl AV1BitstreamBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the tile_info() bounds for a `width` x `height` frame.
    ///
    /// # Panics
    ///
    /// Panics if `width` or `height` is more than 65536 (a C++ CHECK).
    pub fn get_tile_info_limits(
        width: u32,
        height: u32,
        use_128x128_superblock: bool,
    ) -> AV1TileInfoLimits {
        // Spec section 3 constants.
        const K_MAX_TILE_WIDTH: i32 = 4096;
        const K_MAX_TILE_AREA: i32 = 4096 * 2304;
        const K_MAX_TILE_ROWS: i32 = 64;
        const K_MAX_TILE_COLS: i32 = 64;

        // MiCols/MiRows per spec 5.9.9; the rest per spec 5.9.15.
        assert!(width <= 65536);
        assert!(height <= 65536);
        let mi_cols = 2 * ((width as i32 + 7) >> 3);
        let mi_rows = 2 * ((height as i32 + 7) >> 3);
        let sb_shift = if use_128x128_superblock { 5 } else { 4 };
        let sb_size = sb_shift + 2;

        let mut limits = AV1TileInfoLimits {
            sb_cols: (mi_cols + (1 << sb_shift) - 1) >> sb_shift,
            sb_rows: (mi_rows + (1 << sb_shift) - 1) >> sb_shift,
            ..AV1TileInfoLimits::default()
        };
        let max_tile_width_sb = K_MAX_TILE_WIDTH >> sb_size;
        let max_tile_area_sb = K_MAX_TILE_AREA >> (2 * sb_size);
        limits.min_log2_tile_cols = tile_log2(max_tile_width_sb, limits.sb_cols);
        limits.max_log2_tile_cols = tile_log2(1, min_cpp(limits.sb_cols, K_MAX_TILE_COLS));
        limits.max_log2_tile_rows = tile_log2(1, min_cpp(limits.sb_rows, K_MAX_TILE_ROWS));
        limits.min_log2_tiles = max_cpp(
            limits.min_log2_tile_cols,
            tile_log2(max_tile_area_sb, limits.sb_rows * limits.sb_cols),
        );
        limits
    }

    /// Packs the sequence header OBU payload. Spec 5.5.
    ///
    /// # Panics
    ///
    /// Panics if `operating_points_cnt_minus_1` is 3 or more (a C++ CHECK).
    pub fn build_sequence_header_obu(seq_hdr: &AV1SequenceHeader) -> Self {
        let mut ret = Self::new();
        ret.write(u64::from(seq_hdr.profile), 3);
        ret.write_bool(false); // Still picture default 0.
        ret.write_bool(false); // Disable reduced still picture.
        ret.write_bool(false); // No timing info present.
        ret.write_bool(false); // No initial display delay.
        assert!(
            (seq_hdr.operating_points_cnt_minus_1 as usize) < K_MAX_TEMPORAL_LAYER_NUM,
            "operating_points_cnt_minus_1 is too large"
        );
        ret.write(u64::from(seq_hdr.operating_points_cnt_minus_1), 5);
        for i in 0..=seq_hdr.operating_points_cnt_minus_1 {
            if seq_hdr.operating_points_cnt_minus_1 == 0 {
                ret.write(0, 12); // No scalability information.
            } else {
                ret.write(1, 4); // Spatial layer 1 should be decoded.
                let shift = seq_hdr.operating_points_cnt_minus_1 + 1 - i;
                ret.write((1_u64 << shift) - 1, 8);
            }
            let level = seq_hdr.level.get(i as usize).copied().unwrap_or(0);
            ret.write(u64::from(level), 5);
            if level > 7 {
                let tier = seq_hdr.tier.get(i as usize).copied().unwrap_or(0);
                ret.write_bool(tier != 0);
            }
        }

        ret.write(u64::from(seq_hdr.frame_width_bits_minus_1), 4);
        ret.write(u64::from(seq_hdr.frame_height_bits_minus_1), 4);
        ret.write(
            u64::from(seq_hdr.width.wrapping_sub(1)),
            seq_hdr.frame_width_bits_minus_1.wrapping_add(1) as usize,
        );
        ret.write(
            u64::from(seq_hdr.height.wrapping_sub(1)),
            seq_hdr.frame_height_bits_minus_1.wrapping_add(1) as usize,
        );
        ret.write_bool(false); // No frame id numbers present.
        ret.write_bool(seq_hdr.use_128x128_superblock);
        ret.write_bool(seq_hdr.enable_filter_intra);
        ret.write_bool(seq_hdr.enable_intra_edge_filter);
        ret.write_bool(seq_hdr.enable_interintra_compound);
        ret.write_bool(seq_hdr.enable_masked_compound);
        ret.write_bool(seq_hdr.enable_warped_motion);
        ret.write_bool(seq_hdr.enable_dual_filter);
        ret.write_bool(seq_hdr.enable_order_hint);
        if seq_hdr.enable_order_hint {
            ret.write_bool(seq_hdr.enable_jnt_comp);
            ret.write_bool(seq_hdr.enable_ref_frame_mvs);
        }
        ret.write_bool(true); // Enable sequence choose screen content tools.
        ret.write_bool(false); // Disable sequence choose integer MV.
        ret.write_bool(false); // Disable sequence force integer MV.
        if seq_hdr.enable_order_hint {
            ret.write(u64::from(seq_hdr.order_hint_bits_minus_1), 3);
        }
        ret.write_bool(seq_hdr.enable_superres);
        ret.write_bool(seq_hdr.enable_cdef);
        ret.write_bool(seq_hdr.enable_restoration);

        // AV1 spec section 5.5.2, color config syntax.
        let high_bitdepth = seq_hdr.bit_depth > 8;
        ret.write_bool(high_bitdepth);
        if seq_hdr.profile == BitstreamProfile::Profile2 as u32 && high_bitdepth {
            ret.write_bool(seq_hdr.bit_depth == 12);
        }
        if seq_hdr.profile != BitstreamProfile::Profile1 as u32 {
            ret.write_bool(false); // Disable monochrome.
        }
        if seq_hdr.color_description_present_flag {
            ret.write_bool(true); // Color description present.
            ret.write(u64::from(seq_hdr.color_primaries), 8);
            ret.write(u64::from(seq_hdr.transfer_characteristics), 8);
            ret.write(u64::from(seq_hdr.matrix_coefficients), 8);
        } else {
            ret.write_bool(false); // No color description present.
        }
        // We won't skip color range syntax unless the color primariy is
        // Rec.709, transfer is sRGB and at the same time the identity matrix
        // is used.
        ret.write_bool(seq_hdr.color_range != 0);
        // Chroma subsampling is implied by the profile, except for 12 bit
        // profile 2 where it is signalled explicitly. We only ever emit 4:2:0
        // in that case.
        let mut subsampling_x = true;
        let mut subsampling_y = true;
        if seq_hdr.profile == BitstreamProfile::Profile1 as u32 {
            // 4:4:4.
            subsampling_x = false;
            subsampling_y = false;
        } else if seq_hdr.profile == BitstreamProfile::Profile2 as u32 {
            if seq_hdr.bit_depth == 12 {
                ret.write_bool(subsampling_x);
                ret.write_bool(subsampling_y);
            } else {
                // 4:2:2.
                subsampling_y = false;
            }
        }
        if subsampling_x && subsampling_y {
            ret.write(u64::from(seq_hdr.chroma_sample_position), 2);
        }
        ret.write_bool(seq_hdr.separate_uv_delta_q);
        ret.write_bool(false); // No film grain parameters present.
        ret.put_trailing_bits();
        ret
    }

    /// Packs frame_header_obu() and byte_alignment() (spec 5.9, 5.10), without
    /// tile_group_obu(). See [`AV1BitstreamBuilder::build_tile_group_preamble`].
    ///
    /// # Panics
    ///
    /// Panics where the tile grid is out of range, as the C++ CHECKs do (see
    /// [`AV1BitstreamBuilder::build_tile_group_preamble`]).
    pub fn build_frame_header_obu(seq_hdr: &AV1SequenceHeader, pic_hdr: &AV1FrameHeader) -> Self {
        let mut ret = Self::new();
        let frame_is_intra = is_intra_frame(pic_hdr.frame_type);
        // show_frame is always written as 1 below, so for key and switch frames
        // both error_resilient_mode and refresh_frame_flags are implied rather
        // than coded. See spec 5.9.2.
        let implied_by_frame_type = pic_hdr.frame_type == FrameType::FrameSwitch
            || pic_hdr.frame_type == FrameType::FrameKey;
        let error_resilient_mode = implied_by_frame_type || pic_hdr.error_resilient_mode;
        let refresh_frame_flags = if implied_by_frame_type {
            K_ALL_FRAMES
        } else {
            pic_hdr.refresh_frame_flags
        };
        // delta_q_present is only coded when base_q_idx is non-zero, so it is
        // inferred to 0 otherwise no matter what the caller asked for. Spec 5.9.17.
        let delta_q_present = pic_hdr.base_qindex > 0 && pic_hdr.delta_q_present;
        // Inferred to 1 for switch frames, coded as 0 for everything else, so
        // frame_size_with_refs() is never reached. Spec 5.9.2 and 5.9.5.
        let frame_size_override_flag = pic_hdr.frame_type == FrameType::FrameSwitch;
        let coded_lossless = is_coded_lossless(seq_hdr, pic_hdr);
        // AllLossless = CodedLossless && FrameWidth == UpscaledWidth.
        // use_superres is always written as 0, so UpscaledWidth == FrameWidth
        // and the two are the same. Spec 5.9.2.
        let all_lossless = coded_lossless;

        // For a frame OBU, the show_existing_frame flag is always set to 0.
        ret.write_bool(false);
        ret.write(pic_hdr.frame_type as u64, 2);
        // If this frame needs to be immediately output once decoded,
        // show_frame flag should be true.
        ret.write_bool(true);
        if !implied_by_frame_type {
            ret.write_bool(pic_hdr.error_resilient_mode);
        }
        ret.write_bool(pic_hdr.disable_cdf_update);
        ret.write_bool(pic_hdr.allow_screen_content_tools);
        // force_integer_mv is not coded: the sequence header writes
        // seq_choose_integer_mv = 0 and seq_force_integer_mv = 0, so it is never
        // SELECT_INTEGER_MV. Spec 5.9.2.
        if !frame_size_override_flag {
            ret.write_bool(false); // frame_size_override_flag.
        }
        if seq_hdr.enable_order_hint {
            ret.write(
                u64::from(pic_hdr.order_hint),
                order_hint_bits(seq_hdr) as usize,
            );
        }
        if !frame_is_intra && !error_resilient_mode {
            ret.write(u64::from(pic_hdr.primary_ref_frame), 3);
        }
        if !implied_by_frame_type {
            ret.write(u64::from(refresh_frame_flags), 8);
        }
        if (!frame_is_intra || refresh_frame_flags != K_ALL_FRAMES)
            && error_resilient_mode
            && seq_hdr.enable_order_hint
        {
            // Set order hint for each reference frame.
            for &order_hint in &pic_hdr.ref_order_hint {
                ret.write(u64::from(order_hint), order_hint_bits(seq_hdr) as usize);
            }
        }
        if frame_is_intra {
            // Spec 5.9.2 requires an intra only frame not to refresh every slot;
            // doing so would make the stream non-conformant.
            debug_assert!(
                pic_hdr.frame_type != FrameType::FrameIntraOnly
                    || refresh_frame_flags != K_ALL_FRAMES
            );
            write_frame_and_render_size(&mut ret, seq_hdr, frame_size_override_flag);
            // UpscaledWidth == FrameWidth because superres is never signalled,
            // so the second half of the spec condition is always true.
            if pic_hdr.allow_screen_content_tools {
                ret.write_bool(pic_hdr.allow_intrabc);
            }
        } else {
            if seq_hdr.enable_order_hint {
                ret.write_bool(false); // Disable frame reference short signaling.
            }
            for &ref_idx in &pic_hdr.ref_frame_idx {
                ret.write(u64::from(ref_idx), 3);
            }
            // frame_size_with_refs() is unreachable: it needs
            // frame_size_override_flag with error_resilient_mode clear, and the
            // only frame type that sets the former infers the latter to 1. Spec
            // 5.9.2.
            write_frame_and_render_size(&mut ret, seq_hdr, frame_size_override_flag);
            ret.write_bool(false); // No allow high precision MV.
            let is_switchable_interp =
                pic_hdr.interpolation_filter == InterpolationFilter::Switchable;
            ret.write_bool(is_switchable_interp);
            if !is_switchable_interp {
                ret.write(pic_hdr.interpolation_filter as u64, 2);
            }
            ret.write_bool(false); // Motion not switchable.
            if !error_resilient_mode && seq_hdr.enable_ref_frame_mvs {
                ret.write_bool(false); // Do not use ref frame MVs.
            }
        }

        if !pic_hdr.disable_cdf_update {
            ret.write_bool(pic_hdr.disable_frame_end_update_cdf);
        }

        // Pack tile info (spec 5.9.15); log2 values are coded as increments from
        // the minimum.
        {
            // use_superres is always 0, so FrameWidth is `seq_hdr.width`.
            let limits = AV1BitstreamBuilder::get_tile_info_limits(
                seq_hdr.width,
                seq_hdr.height,
                seq_hdr.use_128x128_superblock,
            );
            let grid = resolve_tile_grid_log2(pic_hdr, &limits);
            ret.write_bool(true); // uniform_tile_spacing_flag.
            for _ in limits.min_log2_tile_cols..grid.cols {
                ret.write_bool(true); // increment_tile_cols_log2.
            }
            if grid.cols < limits.max_log2_tile_cols {
                ret.write_bool(false); // increment_tile_cols_log2.
            }
            let min_log2_tile_rows = max_cpp(limits.min_log2_tiles - grid.cols, 0);
            for _ in min_log2_tile_rows..grid.rows {
                ret.write_bool(true); // increment_tile_rows_log2.
            }
            if grid.rows < limits.max_log2_tile_rows {
                ret.write_bool(false); // increment_tile_rows_log2.
            }
            let tile_log2_sum = grid.cols + grid.rows;
            if tile_log2_sum > 0 {
                assert!(
                    u64::from(pic_hdr.context_update_tile_id) < (1_u64 << tile_log2_sum),
                    "context_update_tile_id is out of range"
                );
                assert!(pic_hdr.tile_size_bytes_minus_1 <= 3);
                ret.write(
                    u64::from(pic_hdr.context_update_tile_id),
                    tile_log2_sum as usize,
                );
                ret.write(u64::from(pic_hdr.tile_size_bytes_minus_1), 2);
            }
        }

        // Pack quantization params. Refer to AV1 spec section 5.9.12.
        ret.write(u64::from(pic_hdr.base_qindex), 8);
        write_delta_q(&mut ret, pic_hdr.delta_q_y_dc);
        // NumPlanes is always 3: mono_chrome is never signalled. Only
        // diff_uv_delta is gated on separate_uv_delta_q - the U deltas are read
        // whenever there is chroma. Spec 5.9.12.
        let mut diff_uv_delta = false;
        if seq_hdr.separate_uv_delta_q {
            diff_uv_delta = pic_hdr.delta_q_u_dc != pic_hdr.delta_q_v_dc
                || pic_hdr.delta_q_u_ac != pic_hdr.delta_q_v_ac;
            ret.write_bool(diff_uv_delta);
        }
        write_delta_q(&mut ret, pic_hdr.delta_q_u_dc);
        write_delta_q(&mut ret, pic_hdr.delta_q_u_ac);
        if diff_uv_delta {
            write_delta_q(&mut ret, pic_hdr.delta_q_v_dc);
            write_delta_q(&mut ret, pic_hdr.delta_q_v_ac);
        }
        ret.write_bool(pic_hdr.using_qmatrix);
        if pic_hdr.using_qmatrix {
            ret.write(u64::from(pic_hdr.qm_y), 4);
            ret.write(u64::from(pic_hdr.qm_u), 4);
            if seq_hdr.separate_uv_delta_q {
                ret.write(u64::from(pic_hdr.qm_v), 4);
            }
        }

        // Pack segmentation params. Refer to AV1 spec section 5.9.14.
        ret.write_bool(pic_hdr.segmentation_enabled);
        if pic_hdr.segmentation_enabled {
            let mut segmentation_update_data = true;
            if pic_hdr.primary_ref_frame != K_PRIMARY_REFERENCE_NONE {
                let segmentation_update_map = pic_hdr.segmentation_update_map;
                ret.write_bool(segmentation_update_map);
                if segmentation_update_map {
                    ret.write_bool(pic_hdr.segmentation_temporal_update);
                }
                segmentation_update_data = pic_hdr.segmentation_update_data;
                ret.write_bool(segmentation_update_data);
            }
            if segmentation_update_data {
                const SEGMENTATION_FEATURE_BITS: [usize; SEGMENT_FEATURE_MAX] =
                    [8, 6, 6, 6, 6, 3, 0, 0];
                const SEGMENT_FEATURE_SIGNED: [bool; SEGMENT_FEATURE_MAX] =
                    [true, true, true, true, true, false, false, false];
                for i in 0..MAX_SEGMENTS {
                    for j in 0..SEGMENT_FEATURE_MAX {
                        let feature_enabled = pic_hdr
                            .feature_enabled
                            .get(i)
                            .and_then(|row| row.get(j))
                            .copied()
                            .unwrap_or(false);
                        ret.write_bool(feature_enabled);
                        if feature_enabled {
                            let bits_to_write =
                                SEGMENTATION_FEATURE_BITS.get(j).copied().unwrap_or(0);
                            let feature_data = pic_hdr
                                .feature_data
                                .get(i)
                                .and_then(|row| row.get(j))
                                .copied()
                                .unwrap_or(0);
                            if SEGMENT_FEATURE_SIGNED.get(j).copied().unwrap_or(false) {
                                ret.write_su(feature_data, bits_to_write + 1);
                            } else if bits_to_write > 0 {
                                ret.write(feature_data as u64, bits_to_write);
                            }
                        }
                    }
                }
            }
        }

        // Pack quantization index delta params. Refer to AV1 spec section 5.9.17.
        if pic_hdr.base_qindex > 0 {
            ret.write_bool(delta_q_present);
            if delta_q_present {
                ret.write(u64::from(pic_hdr.delta_q_res), 2);
            }
        }

        // Pack loop filter delta params. Refer to AV1 spec section 5.9.18.
        if delta_q_present && !pic_hdr.allow_intrabc {
            ret.write_bool(pic_hdr.delta_lf_present);
            if pic_hdr.delta_lf_present {
                ret.write(u64::from(pic_hdr.delta_lf_res), 2);
                ret.write_bool(pic_hdr.delta_lf_multi);
            }
        }

        // When the frame is coded losslessly the loop filter, CDEF and tx mode
        // syntax are all absent - the decoder infers them. Loop restoration keys
        // off AllLossless instead. Spec 5.9.11, 5.9.19, 5.9.20 and 5.9.21.
        if !coded_lossless && !pic_hdr.allow_intrabc {
            // Pack loop filter parameters. Refer to AV1 spec section 5.9.11.
            ret.write(u64::from(pic_hdr.filter_level[0]), 6);
            ret.write(u64::from(pic_hdr.filter_level[1]), 6);
            if pic_hdr.filter_level[0] != 0 || pic_hdr.filter_level[1] != 0 {
                ret.write(u64::from(pic_hdr.filter_level_u), 6);
                ret.write(u64::from(pic_hdr.filter_level_v), 6);
            }
            ret.write(u64::from(pic_hdr.sharpness_level), 3);
            ret.write_bool(pic_hdr.loop_filter_delta_enabled);
            if pic_hdr.loop_filter_delta_enabled {
                ret.write_bool(pic_hdr.loop_filter_delta_update);
                if pic_hdr.loop_filter_delta_update {
                    for &delta in &pic_hdr.loop_filter_ref_deltas {
                        write_delta_q(&mut ret, delta);
                    }
                    ret.write_bool(pic_hdr.update_mode_delta);
                    for &delta in &pic_hdr.loop_filter_mode_deltas {
                        write_delta_q(&mut ret, delta);
                    }
                }
            }

            // Pack CDEF parameters. Refer to AV1 spec section 5.9.19.
            if seq_hdr.enable_cdef {
                ret.write(u64::from(pic_hdr.cdef_damping_minus_3), 2);
                ret.write(u64::from(pic_hdr.cdef_bits), 2);
                let count = 1_usize
                    .checked_shl(u32::from(pic_hdr.cdef_bits))
                    .unwrap_or(0);
                for i in 0..count {
                    let at = |arr: &[u8; 8]| arr.get(i).copied().unwrap_or(0);
                    ret.write(u64::from(at(&pic_hdr.cdef_y_pri_strength)), 4);
                    ret.write(u64::from(at(&pic_hdr.cdef_y_sec_strength)), 2);
                    ret.write(u64::from(at(&pic_hdr.cdef_uv_pri_strength)), 4);
                    ret.write(u64::from(at(&pic_hdr.cdef_uv_sec_strength)), 2);
                }
            }
        }

        // Pack loop restoration filter parameters. Refer to AV1 spec section 5.9.20.
        if !all_lossless && !pic_hdr.allow_intrabc && seq_hdr.enable_restoration {
            const K_NUM_PLANES: usize = 3;
            let mut use_lr = false;
            let mut use_chroma_lr = false;
            for i in 0..K_NUM_PLANES {
                let restoration_type = pic_hdr.restoration_type.get(i).copied().unwrap_or_default();
                ret.write(restoration_type as u64, 2);
                if restoration_type != LoopRestorationType::None {
                    use_lr = true;
                    if i > 0 {
                        use_chroma_lr = true;
                    }
                }
            }
            if use_lr {
                let lr_unit_shift = pic_hdr.lr_unit_shift;
                if seq_hdr.use_128x128_superblock {
                    ret.write_bool(lr_unit_shift > 0);
                } else {
                    ret.write_bool(lr_unit_shift > 0);
                    if lr_unit_shift != 0 {
                        ret.write_bool(lr_unit_shift > 1);
                    }
                }
                if use_chroma_lr {
                    ret.write_bool(pic_hdr.lr_uv_shift != 0);
                }
            }
        }

        // TX mode syntax. Refer to AV1 spec section 5.9.21. TxMode is inferred to
        // be ONLY_4X4 when the frame is coded losslessly, so no bit is written.
        if !coded_lossless {
            ret.write_bool(pic_hdr.tx_mode == TxMode::Select as u8);
        }

        // Frame reference mode. Refer to AV1 spec section 5.9.23.
        if !frame_is_intra {
            ret.write_bool(pic_hdr.reference_select);
        }

        // Skip mode parameters. Refer to AV1 spec section 5.9.22. The encoder
        // never turns skip mode on, but whether the bit exists at all is decided
        // by the reference structure, so it has to be written whenever
        // skipModeAllowed.
        if is_skip_mode_allowed(seq_hdr, pic_hdr) {
            ret.write_bool(false); // skip_mode_present.
        }

        // Refer to AV1 spec section 5.9.2. The encoder does not use warped
        // motion, but the bit is present whenever the sequence enables it on an
        // inter frame.
        if !frame_is_intra && !error_resilient_mode && seq_hdr.enable_warped_motion {
            ret.write_bool(false); // allow_warped_motion.
        }

        ret.write_bool(pic_hdr.reduced_tx_set);

        // Global motion parameters. Refer to AV1 spec section 5.9.24.
        if !frame_is_intra {
            // LAST_FRAME to ALTREF_FRAME.
            for _ in 1..=7 {
                ret.write_bool(false); // Set is_global to all zeros.
            }
        }

        ret.put_align_bits();
        ret
    }

    /// Packs `tile_start_and_end_present_flag` and byte_alignment() for a single
    /// tile group (spec 5.11.1). The result is empty for a single tile.
    ///
    /// # Panics
    ///
    /// Panics if the tile grid of `pic_hdr` is out of range (a C++ CHECK).
    pub fn build_tile_group_preamble(
        seq_hdr: &AV1SequenceHeader,
        pic_hdr: &AV1FrameHeader,
    ) -> Self {
        let mut ret = Self::new();
        let grid = resolve_tile_grid_log2(
            pic_hdr,
            &AV1BitstreamBuilder::get_tile_info_limits(
                seq_hdr.width,
                seq_hdr.height,
                seq_hdr.use_128x128_superblock,
            ),
        );
        // NumTiles > 1 iff either log2 is non-zero.
        if grid.cols + grid.rows > 0 {
            ret.write_bool(false); // tile_start_and_end_present_flag: one tile group.
            ret.put_align_bits();
        }
        ret
    }

    /// Packs the HDR content light level metadata OBU. Spec 5.8.1 and 5.8.3.
    pub fn build_hdr_cll_metadata_obu(hdr_cll: &Libgav1ObuMetadataHdrCll) -> Self {
        let mut ret = Self::new();
        ret.write_value_in_leb128(METADATA_TYPE_HDR_CONTENT_LIGHT_LEVEL, None);
        ret.write(u64::from(hdr_cll.max_cll), 16);
        ret.write(u64::from(hdr_cll.max_fall), 16);
        // A metadata OBU is neither a tile group, tile list nor frame OBU, so it
        // carries trailing bits. Refer to AV1 spec section 5.3.1.
        ret.put_trailing_bits();
        ret
    }

    /// Packs the HDR mastering display colour volume metadata OBU. Spec 5.8.1
    /// and 5.8.4.
    pub fn build_hdr_mdcv_metadata_obu(hdr_mdcv: &Libgav1ObuMetadataHdrMdcv) -> Self {
        let mut ret = Self::new();
        ret.write_value_in_leb128(METADATA_TYPE_HDR_MASTERING_DISPLAY_COLOR_VOLUME, None);
        for (&x, &y) in hdr_mdcv
            .primary_chromaticity_x
            .iter()
            .zip(hdr_mdcv.primary_chromaticity_y.iter())
        {
            ret.write(u64::from(x), 16);
            ret.write(u64::from(y), 16);
        }
        ret.write(u64::from(hdr_mdcv.white_point_chromaticity_x), 16);
        ret.write(u64::from(hdr_mdcv.white_point_chromaticity_y), 16);
        ret.write(u64::from(hdr_mdcv.luminance_max), 32);
        ret.write(u64::from(hdr_mdcv.luminance_min), 32);
        ret.put_trailing_bits();
        ret
    }

    /// Queues `num_bits` bits of `val`. The value is not masked, as in C++, so
    /// the caller must pass a value that fits.
    pub fn write(&mut self, val: u64, num_bits: usize) {
        self.queued_writes.push((val, num_bits));
        self.total_outstanding_bits += num_bits;
    }

    pub fn write_bool(&mut self, val: bool) {
        self.write(u64::from(val), 1);
    }

    /// Writes the OBU header. Spec 5.3.2.
    ///
    /// # Panics
    ///
    /// Panics if `extension_flag` is set without a `temporal_id` (a C++ CHECK).
    pub fn write_obu_header(
        &mut self,
        ty: ObuType,
        has_size: bool,
        extension_flag: bool,
        temporal_id: Option<u8>,
    ) {
        let ty = ty as u8;
        debug_assert!((1..=8).contains(&ty));
        self.write_bool(false); // forbidden bit must be set to 0.
        self.write(u64::from(ty), 4);
        self.write_bool(extension_flag);
        self.write_bool(has_size);
        self.write_bool(false); // reserved bit must be set to 0.
        if extension_flag {
            assert!(temporal_id.is_some(), "temporal_id is required");
            self.write(u64::from(temporal_id.unwrap_or(0)), 3);
            self.write(0, 2); // spatial layer must be zero.
            self.write(0, 3); // reserved bits must be set to 0.
        }
    }

    /// Writes a value in LEB128, with up to 5 bytes, or with `fixed_size`
    /// bytes, padded with zero bits. Spec 4.10.5.
    ///
    /// The value must fit in the bytes. This is a DCHECK in C++.
    pub fn write_value_in_leb128(&mut self, value: u32, fixed_size: Option<usize>) {
        let num_bytes = fixed_size.unwrap_or(5);
        debug_assert!(num_bytes > 0);
        // Spec 4.10.5 reads at most 8 bytes, and requires the eighth to
        // terminate, so anything longer cannot be parsed back.
        debug_assert!(num_bytes <= 8);
        let mut value = value;
        for i in 0..num_bytes {
            let mut curr_byte = (value & 0x7F) as u8;
            value >>= 7;
            // The parse loop in spec 4.10.5 stops at the first byte whose most
            // significant bit is clear, so only the bytes before the last one may
            // set it. Padding a short value out to a fixed size is explicitly
            // allowed by that section, but the padding still has to terminate.
            let more_bytes = if fixed_size.is_some() {
                i + 1 < num_bytes
            } else {
                value != 0
            };
            if more_bytes {
                curr_byte |= 0x80;
            }
            self.write(u64::from(curr_byte), 8);
            if !more_bytes {
                break;
            }
        }
        debug_assert_eq!(value, 0, "value does not fit in {num_bytes} bytes");
    }

    /// Writes a signed integer in SU(num_bits) format. Spec 4.10.6.
    pub fn write_su(&mut self, value: i16, num_bits: usize) {
        let mask = 1_i64
            .checked_shl(num_bits as u32)
            .unwrap_or(0)
            .wrapping_sub(1);
        let bits = (i64::from(value) & mask) as u64;
        self.write(bits, num_bits);
    }

    /// The number of bits queued so far.
    pub fn outstanding_bits(&self) -> usize {
        self.total_outstanding_bits
    }

    /// Packs the queued bits into bytes. The last byte is padded with zero
    /// bits. Consumes the builder.
    pub fn flush(self) -> Vec<u8> {
        let mut ret = Vec::new();
        let mut curr_byte: u8 = 0;
        let mut rem_bits_in_byte: usize = 8;
        for (val, mut outstanding_bits) in self.queued_writes {
            while outstanding_bits > 0 {
                if rem_bits_in_byte >= outstanding_bits {
                    let shift = rem_bits_in_byte - outstanding_bits;
                    curr_byte |= (val << shift) as u8;
                    rem_bits_in_byte -= outstanding_bits;
                    outstanding_bits = 0;
                } else {
                    let shift = outstanding_bits - rem_bits_in_byte;
                    let mask = (1_u64 << rem_bits_in_byte) - 1;
                    let bits = val.checked_shr(shift as u32).unwrap_or(0) & mask;
                    curr_byte |= bits as u8;
                    outstanding_bits -= rem_bits_in_byte;
                    rem_bits_in_byte = 0;
                }
                if rem_bits_in_byte == 0 {
                    ret.push(curr_byte);
                    curr_byte = 0;
                    rem_bits_in_byte = 8;
                }
            }
        }
        if rem_bits_in_byte != 8 {
            ret.push(curr_byte);
        }
        ret
    }

    /// Writes zero bits up to the next byte boundary. Spec 5.3.5.
    pub fn put_align_bits(&mut self) {
        let misalignment = self.total_outstanding_bits % 8;
        if misalignment != 0 {
            let num_zero_bits = 8 - misalignment;
            self.write(0, num_zero_bits);
        }
    }

    /// Writes trailing bits: a one bit, then zero bits to the byte boundary.
    /// Spec 5.3.4.
    pub fn put_trailing_bits(&mut self) {
        self.write_bool(true); // trailing one bit.
        self.put_align_bits();
    }

    /// Appends the queued writes of `buffer`.
    pub fn append_bitstream_buffer(&mut self, buffer: AV1BitstreamBuilder) {
        self.queued_writes.extend(buffer.queued_writes);
        self.total_outstanding_bits += buffer.total_outstanding_bits;
    }
}

/// `IsIntraFrame`. Spec 5.9.2, `FrameIsIntra` in the uncompressed header.
fn is_intra_frame(frame_type: FrameType) -> bool {
    frame_type == FrameType::FrameKey || frame_type == FrameType::FrameIntraOnly
}

/// `OrderHintBits`. Spec 5.5.1. `order_hint_bits_minus_1` is coded as f(3), so
/// the mask keeps only the low three bits the decoder can see.
fn order_hint_bits(seq_hdr: &AV1SequenceHeader) -> i32 {
    ((seq_hdr.order_hint_bits_minus_1 & 0x7) + 1) as i32
}

/// `get_relative_dist()`. Spec 5.9.3.
fn get_relative_dist(a: u32, b: u32, seq_hdr: &AV1SequenceHeader) -> i32 {
    if !seq_hdr.enable_order_hint {
        return 0;
    }
    let order_hint_bits = order_hint_bits(seq_hdr);
    let mut diff = (a as i32).wrapping_sub(b as i32);
    let m = 1_i32 << (order_hint_bits - 1);
    diff = (diff & (m - 1)) - (diff & m);
    diff
}

/// `RefOrderHint`. Spec 5.9.22. `ref_frame_idx` is coded as f(3), so the mask
/// only keeps the caller's value in range.
fn ref_order_hint(pic_hdr: &AV1FrameHeader, i: usize) -> u32 {
    let idx = pic_hdr.ref_frame_idx.get(i).copied().unwrap_or(0) as usize & (K_NUM_REF_FRAMES - 1);
    pic_hdr.ref_order_hint.get(idx).copied().unwrap_or(0)
}

/// `skipModeAllowed`. Spec 5.9.22. The encoder never turns skip mode on, but
/// whether the *bit* is present is decided by the reference structure, so this
/// has to be evaluated, or every syntax element after it shifts by one.
fn is_skip_mode_allowed(seq_hdr: &AV1SequenceHeader, pic_hdr: &AV1FrameHeader) -> bool {
    if is_intra_frame(pic_hdr.frame_type) || !pic_hdr.reference_select || !seq_hdr.enable_order_hint
    {
        return false;
    }

    let mut forward_idx: i32 = -1;
    let mut backward_idx: i32 = -1;
    let mut forward_hint: u32 = 0;
    let mut backward_hint: u32 = 0;
    for i in 0..K_REFS_PER_FRAME {
        let ref_hint = ref_order_hint(pic_hdr, i);
        if get_relative_dist(ref_hint, pic_hdr.order_hint.into(), seq_hdr) < 0 {
            if forward_idx < 0 || get_relative_dist(ref_hint, forward_hint, seq_hdr) > 0 {
                forward_idx = i as i32;
                forward_hint = ref_hint;
            }
        } else if get_relative_dist(ref_hint, pic_hdr.order_hint.into(), seq_hdr) > 0
            && (backward_idx < 0 || get_relative_dist(ref_hint, backward_hint, seq_hdr) < 0)
        {
            backward_idx = i as i32;
            backward_hint = ref_hint;
        }
    }

    if forward_idx < 0 {
        return false;
    }
    if backward_idx >= 0 {
        return true;
    }

    // No backward reference, so look for a second, further out forward one.
    let mut second_forward_idx: i32 = -1;
    let mut second_forward_hint: u32 = 0;
    for i in 0..K_REFS_PER_FRAME {
        let ref_hint = ref_order_hint(pic_hdr, i);
        if get_relative_dist(ref_hint, forward_hint, seq_hdr) < 0
            && (second_forward_idx < 0
                || get_relative_dist(ref_hint, second_forward_hint, seq_hdr) > 0)
        {
            second_forward_idx = i as i32;
            second_forward_hint = ref_hint;
        }
    }
    second_forward_idx >= 0
}

/// `CodedLossless`. Spec 5.9.2, using get_qindex() with ignoreDeltaQ = 1 from
/// spec 7.12.2.
///
/// Limitation: when `segmentation_update_data` is 0 the decoder inherits the
/// feature data from the primary reference frame rather than reading it here,
/// and the builder has no view of that. Callers that enable segmentation
/// without updating the data must keep `feature_*` in sync with what the
/// reference carries.
fn is_coded_lossless(seq_hdr: &AV1SequenceHeader, pic_hdr: &AV1FrameHeader) -> bool {
    // The V component's delta Q values are read from the driver after encoding.
    // When separate_uv_delta_q is 0, the U component's values are used instead,
    // to protect against drivers that return a random delta Q for V.
    let delta_q_v_dc = if seq_hdr.separate_uv_delta_q {
        pic_hdr.delta_q_v_dc
    } else {
        pic_hdr.delta_q_u_dc
    };
    let delta_q_v_ac = if seq_hdr.separate_uv_delta_q {
        pic_hdr.delta_q_v_ac
    } else {
        pic_hdr.delta_q_u_ac
    };
    if pic_hdr.delta_q_y_dc != 0
        || pic_hdr.delta_q_u_dc != 0
        || pic_hdr.delta_q_u_ac != 0
        || delta_q_v_dc != 0
        || delta_q_v_ac != 0
    {
        return false;
    }

    // base_qindex is written as f(8); compare what the decoder will see.
    let base_qindex = (pic_hdr.base_qindex & 0xFF) as i32;
    for (enabled, data) in pic_hdr
        .feature_enabled
        .iter()
        .zip(pic_hdr.feature_data.iter())
    {
        let mut qindex = base_qindex;
        if pic_hdr.segmentation_enabled && enabled[SEGMENT_FEATURE_QUANTIZER] {
            qindex = clamp_cpp(qindex + i32::from(data[SEGMENT_FEATURE_QUANTIZER]), 0, 255);
        }
        if qindex != 0 {
            return false;
        }
    }
    true
}

/// `read_delta_q()` in reverse. Spec 5.9.13. Loop filter deltas use the same
/// presence-bit and SU(7) form.
fn write_delta_q(builder: &mut AV1BitstreamBuilder, delta_q: i8) {
    if delta_q != 0 {
        builder.write_bool(true);
        builder.write_su(i16::from(delta_q), 7);
    } else {
        builder.write_bool(false);
    }
}

/// `frame_size()` followed by `render_size()`. Spec 5.9.5, 5.9.6 and 5.9.8.
fn write_frame_and_render_size(
    builder: &mut AV1BitstreamBuilder,
    seq_hdr: &AV1SequenceHeader,
    frame_size_override_flag: bool,
) {
    if frame_size_override_flag {
        builder.write(
            u64::from(seq_hdr.width.wrapping_sub(1)),
            seq_hdr.frame_width_bits_minus_1.wrapping_add(1) as usize,
        );
        builder.write(
            u64::from(seq_hdr.height.wrapping_sub(1)),
            seq_hdr.frame_height_bits_minus_1.wrapping_add(1) as usize,
        );
    }
    if seq_hdr.enable_superres {
        builder.write_bool(false); // use_superres.
    }
    builder.write_bool(false); // render_and_frame_size_different.
}

/// The smallest `k` such that `blk_size << k >= target`. Spec 5.9.16
/// tile_log2().
fn tile_log2(blk_size: i32, target: i32) -> i32 {
    let mut k = 0_i32;
    while k < 31 && (blk_size << k) < target {
        k += 1;
    }
    k
}

/// Raises the tile grid requested in `pic_hdr` to the minimum in `limits`.
/// The request must not exceed the maximum.
///
/// # Panics
///
/// Panics if the grid is above its maximum (a C++ CHECK).
fn resolve_tile_grid_log2(pic_hdr: &AV1FrameHeader, limits: &AV1TileInfoLimits) -> TileGridLog2 {
    let cols = max_cpp(i32::from(pic_hdr.tile_cols_log2), limits.min_log2_tile_cols);
    assert!(
        cols <= limits.max_log2_tile_cols,
        "tile_cols_log2 is above the maximum"
    );
    let min_log2_tile_rows = max_cpp(limits.min_log2_tiles - cols, 0);
    let rows = max_cpp(i32::from(pic_hdr.tile_rows_log2), min_log2_tile_rows);
    // If the minimum is at or above the maximum, the minimum is used.
    assert!(
        rows <= max_cpp(min_log2_tile_rows, limits.max_log2_tile_rows),
        "tile_rows_log2 is above the maximum"
    );
    TileGridLog2 { cols, rows }
}
