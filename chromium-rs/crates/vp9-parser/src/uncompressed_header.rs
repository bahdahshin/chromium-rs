// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the VP9 uncompressed header. Port of
//! `media/parsers/vp9_uncompressed_header_parser.{h,cc}`.
//!
//! The parser reads and updates the persistent [`ParserContext`]. Those
//! updates happen even when parsing fails later, as they do in the C++ code.

use crate::frame_header::*;
use crate::parser::ParserContext;
use crate::raw_bits_reader::RawBitsReader;
use crate::tables::DEFAULT_FRAME_CONTEXT;

/// Sync code that follows the frame type in key frames and intra-only frames.
const SYNC_CODE: u32 = 0x49_83_42;

/// Result of parsing an uncompressed header.
pub(crate) enum Parsed {
    /// The frame has no compressed header. This happens for show-existing
    /// frames, and the caller must not run the reference or dequantizer
    /// update steps.
    HeaderOnly(FrameHeader),
    /// The frame has a compressed header that follows the uncompressed one.
    WithCompressedHeader(FrameHeader),
}

/// Parses the uncompressed header at the start of `data`.
///
/// Returns `None` if the header is invalid. A frame whose header size is zero
/// must have only zero padding after the uncompressed header.
pub(crate) fn parse(data: &[u8], context: &mut ParserContext) -> Option<Parsed> {
    let mut parser = Parser {
        reader: RawBitsReader::new(data),
        context,
    };
    let mut fhdr = FrameHeader::default();
    parser.parse_header(&mut fhdr)?;

    if fhdr.header_size_in_bytes == 0 {
        // The padding after a header-only frame must be zero.
        let padding = data.get(fhdr.uncompressed_header_size..)?;
        if padding.iter().any(|&b| b != 0) {
            return None;
        }
        return Some(Parsed::HeaderOnly(fhdr));
    }

    let total = fhdr
        .uncompressed_header_size
        .checked_add(fhdr.header_size_in_bytes)?;
    if total > data.len() {
        return None;
    }
    Some(Parsed::WithCompressedHeader(fhdr))
}

struct Parser<'a, 'c> {
    reader: RawBitsReader<'a>,
    context: &'c mut ParserContext,
}

impl Parser<'_, '_> {
    /// Parses section 6.2 "Uncompressed header syntax".
    fn parse_header(&mut self, fhdr: &mut FrameHeader) -> Option<()> {
        // frame_marker
        if self.reader.read_literal(2) != 0x2 {
            return None;
        }
        fhdr.profile = read_profile(&mut self.reader);
        if fhdr.profile >= MAX_PROFILE {
            return None;
        }
        fhdr.show_existing_frame = self.reader.read_bool();
        if fhdr.show_existing_frame {
            fhdr.frame_to_show_map_idx = self.reader.read_literal(3) as u8;
            fhdr.show_frame = true;
            if !self.reader.consume_trailing_bits() {
                return None;
            }
            if !self.reader.is_valid() {
                return None;
            }
            fhdr.uncompressed_header_size = self.reader.bytes_read();
            fhdr.header_size_in_bytes = 0;
            return Some(());
        }

        fhdr.frame_type = if self.reader.read_bool() {
            FrameType::Inter
        } else {
            FrameType::Key
        };
        fhdr.show_frame = self.reader.read_bool();
        fhdr.error_resilient_mode = self.reader.read_bool();

        if fhdr.is_keyframe() {
            self.verify_sync_code()?;
            self.read_color_config(fhdr)?;
            read_frame_size(&mut self.reader, fhdr);
            read_render_size(&mut self.reader, fhdr);
            fhdr.refresh_frame_flags = 0xff;
        } else {
            if !fhdr.show_frame {
                fhdr.intra_only = self.reader.read_bool();
            }
            if !fhdr.error_resilient_mode {
                fhdr.reset_frame_context = self.reader.read_literal(2) as u8;
            }
            if fhdr.intra_only {
                self.verify_sync_code()?;
                if fhdr.profile > 0 {
                    self.read_color_config(fhdr)?;
                } else {
                    fhdr.bit_depth = 8;
                    fhdr.color_space = ColorSpace::Bt601;
                    fhdr.subsampling_x = 1;
                    fhdr.subsampling_y = 1;
                }
                fhdr.refresh_frame_flags = self.reader.read_literal(8) as u8;
                read_frame_size(&mut self.reader, fhdr);
                read_render_size(&mut self.reader, fhdr);
            } else {
                self.read_inter_references(fhdr)?;
                self.read_frame_size_with_refs(fhdr)?;
                fhdr.allow_high_precision_mv = self.reader.read_bool();
                fhdr.interpolation_filter = read_interpolation_filter(&mut self.reader);
            }
        }

        if fhdr.error_resilient_mode {
            fhdr.refresh_frame_context = false;
            fhdr.frame_parallel_decoding_mode = true;
        } else {
            fhdr.refresh_frame_context = self.reader.read_bool();
            fhdr.frame_parallel_decoding_mode = self.reader.read_bool();
        }
        let context_idx = self.reader.read_literal(2) as u8;
        fhdr.frame_context_idx_to_save_probs = context_idx;
        fhdr.frame_context_idx = context_idx;
        if fhdr.is_intra() || fhdr.error_resilient_mode {
            self.setup_past_independence(fhdr);
            fhdr.frame_context_idx = 0;
        }

        self.read_loop_filter_params();
        // Snapshot taken before the parser state is updated by later steps.
        fhdr.loop_filter = self.context.loop_filter.clone();

        read_quantization_params(&mut self.reader, &mut fhdr.quant_params);
        self.read_segmentation_params()?;
        fhdr.segmentation = self.context.segmentation.clone();

        read_tile_info(&mut self.reader, fhdr)?;

        fhdr.header_size_in_bytes = self.reader.read_literal(16) as usize;
        if fhdr.header_size_in_bytes == 0 {
            return None;
        }
        if !self.reader.consume_trailing_bits() {
            return None;
        }
        if !self.reader.is_valid() {
            return None;
        }
        fhdr.uncompressed_header_size = self.reader.bytes_read();
        Some(())
    }

    /// Reads and checks the references of an inter frame (section 6.2).
    fn read_inter_references(&mut self, fhdr: &mut FrameHeader) -> Option<()> {
        fhdr.refresh_frame_flags = self.reader.read_literal(8) as u8;
        for (i, ref_frame_idx) in fhdr.ref_frame_idx.iter_mut().enumerate() {
            *ref_frame_idx = self.reader.read_literal(3) as u8;
            fhdr.ref_frame_sign_bias[REF_FRAME_LAST + i] = self.reader.read_bool();

            // Section 8.2: the reference must have been decoded already.
            let slot = *self.context.ref_slot(usize::from(*ref_frame_idx))?;
            if !slot.initialized {
                return None;
            }
            if slot.profile != fhdr.profile {
                return None;
            }
            if i == 0 {
                // These fields are not coded for inter frames. Copy them from
                // the first reference instead.
                fhdr.bit_depth = slot.bit_depth;
                fhdr.color_space = slot.color_space;
                fhdr.subsampling_x = slot.subsampling_x;
                fhdr.subsampling_y = slot.subsampling_y;
            } else {
                if fhdr.bit_depth != slot.bit_depth {
                    return None;
                }
                // Streams may carry UNKNOWN as the color space, so an UNKNOWN
                // value on either side is accepted.
                if fhdr.color_space != slot.color_space
                    && fhdr.color_space != ColorSpace::Unknown
                    && slot.color_space != ColorSpace::Unknown
                {
                    return None;
                }
                if fhdr.subsampling_x != slot.subsampling_x
                    || fhdr.subsampling_y != slot.subsampling_y
                {
                    return None;
                }
            }
        }
        Some(())
    }

    /// Checks the frame sync code (section 6.2.1).
    fn verify_sync_code(&mut self) -> Option<()> {
        if self.reader.read_literal(24) != SYNC_CODE {
            return None;
        }
        Some(())
    }

    /// Reads the color config (section 6.2.2).
    fn read_color_config(&mut self, fhdr: &mut FrameHeader) -> Option<()> {
        if fhdr.profile == 2 || fhdr.profile == 3 {
            fhdr.bit_depth = if self.reader.read_bool() { 12 } else { 10 };
        } else {
            fhdr.bit_depth = 8;
        }
        fhdr.color_space = ColorSpace::from_bits(self.reader.read_literal(3));
        if fhdr.color_space != ColorSpace::Srgb {
            fhdr.color_range = self.reader.read_bool();
            if fhdr.profile == 1 || fhdr.profile == 3 {
                fhdr.subsampling_x = u8::from(self.reader.read_bool());
                fhdr.subsampling_y = u8::from(self.reader.read_bool());
                if fhdr.subsampling_x == 1 && fhdr.subsampling_y == 1 {
                    // 4:2:0 is not allowed in profiles 1 and 3.
                    return None;
                }
                if self.reader.read_bool() {
                    // reserved_zero
                    return None;
                }
            } else {
                fhdr.subsampling_x = 1;
                fhdr.subsampling_y = 1;
            }
        } else {
            fhdr.color_range = true;
            if fhdr.profile == 1 || fhdr.profile == 3 {
                fhdr.subsampling_x = 0;
                fhdr.subsampling_y = 0;
                if self.reader.read_bool() {
                    // reserved_zero
                    return None;
                }
            } else {
                // 4:4:4 is not allowed in profiles 0 and 2.
                return None;
            }
        }
        Some(())
    }

    /// Reads the frame size with refs (section 6.2.5). Also applies the
    /// size constraints of section 7.2.5.
    fn read_frame_size_with_refs(&mut self, fhdr: &mut FrameHeader) -> Option<()> {
        let mut found_ref = false;
        for &idx in &fhdr.ref_frame_idx {
            found_ref = self.reader.read_bool();
            if found_ref {
                let slot = *self.context.ref_slot(usize::from(idx))?;
                fhdr.frame_width = slot.frame_width;
                fhdr.frame_height = slot.frame_height;
                break;
            }
        }
        if !found_ref {
            read_frame_size(&mut self.reader, fhdr);
        }

        // At least one reference must be within the allowed scaling range.
        let width = u64::from(fhdr.frame_width);
        let height = u64::from(fhdr.frame_height);
        let mut has_valid_ref_frame = false;
        for &idx in &fhdr.ref_frame_idx {
            let slot = *self.context.ref_slot(usize::from(idx))?;
            let ref_width = u64::from(slot.frame_width);
            let ref_height = u64::from(slot.frame_height);
            if 2 * width >= ref_width
                && 2 * height >= ref_height
                && width <= 16 * ref_width
                && height <= 16 * ref_height
            {
                has_valid_ref_frame = true;
                break;
            }
        }
        if !has_valid_ref_frame {
            return None;
        }
        read_render_size(&mut self.reader, fhdr);
        Some(())
    }

    /// Resets the parts of the state that a key or intra frame does not
    /// inherit (section 8.4.1, "setup_past_independence").
    fn setup_past_independence(&mut self, fhdr: &mut FrameHeader) {
        self.context.segmentation = SegmentationParams::default();
        fhdr.ref_frame_sign_bias = [false; REF_FRAME_MAX];
        self.reset_loop_filter();
        fhdr.frame_context = DEFAULT_FRAME_CONTEXT;
    }

    /// Sets the loop filter deltas to their default values.
    fn reset_loop_filter(&mut self) {
        let lf = &mut self.context.loop_filter;
        lf.delta_enabled = true;
        lf.delta_update = true;
        lf.ref_deltas[REF_FRAME_INTRA] = 1;
        lf.ref_deltas[REF_FRAME_LAST] = 0;
        lf.ref_deltas[REF_FRAME_GOLDEN] = -1;
        lf.ref_deltas[REF_FRAME_ALTREF] = -1;
        lf.mode_deltas = [0; NUM_MODE_DELTAS];
    }

    /// Reads the loop filter params (section 6.2.8). Updates the persistent
    /// state.
    fn read_loop_filter_params(&mut self) {
        let reader = &mut self.reader;
        let lf = &mut self.context.loop_filter;
        lf.level = reader.read_literal(6) as u8;
        lf.sharpness = reader.read_literal(3) as u8;
        lf.delta_update = false;
        lf.delta_enabled = reader.read_bool();
        if !lf.delta_enabled {
            return;
        }
        lf.delta_update = reader.read_bool();
        if !lf.delta_update {
            return;
        }
        for (update, delta) in lf
            .update_ref_deltas
            .iter_mut()
            .zip(lf.ref_deltas.iter_mut())
        {
            *update = reader.read_bool();
            if *update {
                *delta = reader.read_signed_literal(6) as i8;
            }
        }
        for (update, delta) in lf
            .update_mode_deltas
            .iter_mut()
            .zip(lf.mode_deltas.iter_mut())
        {
            *update = reader.read_bool();
            if *update {
                *delta = reader.read_signed_literal(6) as i8;
            }
        }
    }

    /// Reads the segmentation params (section 6.2.11). Updates the persistent
    /// state. Fields that are not coded in this frame keep their previous
    /// values.
    fn read_segmentation_params(&mut self) -> Option<()> {
        let reader = &mut self.reader;
        let seg = &mut self.context.segmentation;
        seg.update_map = false;
        seg.update_data = false;
        seg.enabled = reader.read_bool();
        if !seg.enabled {
            return Some(());
        }

        seg.update_map = reader.read_bool();
        if seg.update_map {
            for prob in seg.tree_probs.iter_mut() {
                *prob = read_prob(reader);
            }
            seg.temporal_update = reader.read_bool();
            let temporal_update = seg.temporal_update;
            for prob in seg.pred_probs.iter_mut() {
                *prob = if temporal_update {
                    read_prob(reader)
                } else {
                    MAX_PROB
                };
            }
        }

        seg.update_data = reader.read_bool();
        if seg.update_data {
            seg.abs_or_delta_update = reader.read_bool();
            let abs_or_delta_update = seg.abs_or_delta_update;
            const FEATURE_DATA_BITS: [u32; SEG_LVL_MAX] = [8, 6, 2, 0];
            const FEATURE_DATA_SIGNED: [bool; SEG_LVL_MAX] = [true, true, false, false];
            for (enabled_row, data_row) in seg
                .feature_enabled
                .iter_mut()
                .zip(seg.feature_data.iter_mut())
            {
                for (j, (enabled, data)) in
                    enabled_row.iter_mut().zip(data_row.iter_mut()).enumerate()
                {
                    let mut value: i16 = 0;
                    *enabled = reader.read_bool();
                    if *enabled {
                        value = reader.read_literal(FEATURE_DATA_BITS[j]) as i16;
                        if FEATURE_DATA_SIGNED[j] && reader.read_bool() {
                            // Section 7.2.9: a negative value needs delta mode.
                            if abs_or_delta_update {
                                return None;
                            }
                            value = -value;
                        }
                    }
                    *data = value;
                }
            }
        }
        Some(())
    }
}

/// Reads the profile (section 6.2). The value is coded LSB first, and the
/// reserved bit is read only for profile 3.
fn read_profile(reader: &mut RawBitsReader<'_>) -> u8 {
    let mut profile = 0u8;
    if reader.read_bool() {
        profile |= 1;
    }
    if reader.read_bool() {
        profile |= 2;
    }
    if profile > 2 && reader.read_bool() {
        profile += 1;
    }
    profile
}

/// Reads the frame size (section 6.2.3).
fn read_frame_size(reader: &mut RawBitsReader<'_>, fhdr: &mut FrameHeader) {
    fhdr.frame_width = reader.read_literal(16) + 1;
    fhdr.frame_height = reader.read_literal(16) + 1;
}

/// Reads the render size (section 6.2.4).
fn read_render_size(reader: &mut RawBitsReader<'_>, fhdr: &mut FrameHeader) {
    if reader.read_bool() {
        fhdr.render_width = reader.read_literal(16) + 1;
        fhdr.render_height = reader.read_literal(16) + 1;
    } else {
        fhdr.render_width = fhdr.frame_width;
        fhdr.render_height = fhdr.frame_height;
    }
}

/// Reads the interpolation filter (section 6.2.7).
fn read_interpolation_filter(reader: &mut RawBitsReader<'_>) -> InterpolationFilter {
    if reader.read_bool() {
        return InterpolationFilter::Switchable;
    }
    match reader.read_literal(2) {
        0 => InterpolationFilter::EightTapSmooth,
        1 => InterpolationFilter::EightTap,
        2 => InterpolationFilter::EightTapSharp,
        _ => InterpolationFilter::Bilinear,
    }
}

/// Reads the quantization params (section 6.2.9).
fn read_quantization_params(reader: &mut RawBitsReader<'_>, quants: &mut QuantizationParams) {
    quants.base_q_idx = reader.read_literal(8) as u8;
    quants.delta_q_y_dc = read_delta_q(reader);
    quants.delta_q_uv_dc = read_delta_q(reader);
    quants.delta_q_uv_ac = read_delta_q(reader);
}

/// Reads one delta quantizer (section 6.2.10).
fn read_delta_q(reader: &mut RawBitsReader<'_>) -> i8 {
    if reader.read_bool() {
        reader.read_signed_literal(4) as i8
    } else {
        0
    }
}

/// Reads a segmentation probability (section 6.2.12).
fn read_prob(reader: &mut RawBitsReader<'_>) -> u8 {
    if reader.read_bool() {
        reader.read_literal(8) as u8
    } else {
        MAX_PROB
    }
}

/// Reads the tile info (section 6.2.13). The tile column count is clamped by
/// the frame width.
fn read_tile_info(reader: &mut RawBitsReader<'_>, fhdr: &mut FrameHeader) -> Option<()> {
    let sb64_cols = fhdr.frame_width.div_ceil(64);
    let min_log2_tile_cols = min_log2_tile_cols(sb64_cols);
    let max_log2_tile_cols = max_log2_tile_cols(sb64_cols);
    let mut max_ones = max_log2_tile_cols.saturating_sub(min_log2_tile_cols);
    fhdr.tile_cols_log2 = min_log2_tile_cols as u8;
    while max_ones > 0 {
        max_ones -= 1;
        if !reader.read_bool() {
            break;
        }
        fhdr.tile_cols_log2 += 1;
    }

    fhdr.tile_rows_log2 = u8::from(reader.read_bool());
    if fhdr.tile_rows_log2 > 0 && reader.read_bool() {
        fhdr.tile_rows_log2 += 1;
    }

    // Section 7.2.11.
    if fhdr.tile_cols_log2 > 6 {
        return None;
    }
    Some(())
}

/// `calc_min_log2_tile_cols` from section 6.2.14.
fn min_log2_tile_cols(sb64_cols: u32) -> u32 {
    const MAX_TILE_WIDTH_B64: u64 = 64;
    let mut min_log2 = 0u32;
    while min_log2 < 32 && (MAX_TILE_WIDTH_B64 << min_log2) < u64::from(sb64_cols) {
        min_log2 += 1;
    }
    min_log2
}

/// `calc_max_log2_tile_cols` from section 6.2.14.
fn max_log2_tile_cols(sb64_cols: u32) -> u32 {
    const MIN_TILE_WIDTH_B64: u32 = 4;
    let mut max_log2 = 1u32;
    while sb64_cols
        .checked_shr(max_log2)
        .is_some_and(|v| v >= MIN_TILE_WIDTH_B64)
    {
        max_log2 += 1;
    }
    max_log2 - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ports `Vp9UncompressedHeaderParserTest.SetupPastIndependence`.
    #[test]
    fn setup_past_independence() {
        let mut context = ParserContext::default();
        let mut fhdr = FrameHeader {
            ref_frame_sign_bias: [true; REF_FRAME_MAX],
            ..Default::default()
        };
        {
            let mut parser = Parser {
                reader: RawBitsReader::new(&[]),
                context: &mut context,
            };
            parser.setup_past_independence(&mut fhdr);
        }

        assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_INTRA]);
        assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_LAST]);
        assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_GOLDEN]);
        assert!(!fhdr.ref_frame_sign_bias[REF_FRAME_ALTREF]);

        let lf = context.loop_filter();
        assert!(lf.delta_enabled);
        assert!(lf.delta_update);
        assert_eq!(lf.ref_deltas[REF_FRAME_INTRA], 1);
        assert_eq!(lf.ref_deltas[REF_FRAME_LAST], 0);
        assert_eq!(lf.ref_deltas[REF_FRAME_GOLDEN], -1);
        assert_eq!(lf.ref_deltas[REF_FRAME_ALTREF], -1);
        assert_eq!(lf.mode_deltas[0], 0);
        assert_eq!(lf.mode_deltas[1], 0);

        assert!(fhdr.frame_context.is_valid());
        assert_eq!(fhdr.frame_context, DEFAULT_FRAME_CONTEXT);
    }
}
