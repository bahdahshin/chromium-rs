// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for raw VP8 frames as specified in RFC 6386.
//!
//! Ported from `media/parsers/vp8_parser.{h,cc}`. See the crate documentation
//! for differences.

use crate::bool_decoder::BoolDecoder;
use crate::tables::{
    CoeffProbs, COEFF_UPDATE_PROBS, DEFAULT_COEFF_PROBS, DEFAULT_MV_PROBS, MV_UPDATE_PROBS,
    NUM_MV_CONTEXTS, NUM_MV_PROBS,
};
use crate::Error;

/// Maximum number of macroblock segments.
pub const MAX_MB_SEGMENTS: usize = 4;
/// Number of segment-id tree probabilities.
pub const NUM_MB_FEATURE_TREE_PROBS: usize = 3;
/// Number of loop filter delta values per kind (reference frame, mode).
pub const NUM_BLOCK_CONTEXTS: usize = 4;
/// Maximum number of DCT token partitions.
pub const MAX_DCT_PARTITIONS: usize = 8;

const DEFAULT_SEGMENT_PROB: u8 = 255;
const KEYFRAME_Y_MODE_PROBS: [u8; 4] = [145, 156, 163, 128];
const KEYFRAME_UV_MODE_PROBS: [u8; 3] = [142, 114, 183];
const DEFAULT_Y_MODE_PROBS: [u8; 4] = [112, 86, 140, 37];
const DEFAULT_UV_MODE_PROBS: [u8; 3] = [162, 101, 204];
const START_CODE: [u8; 3] = [0x9d, 0x01, 0x2a];
const FRAME_TAG_SIZE: usize = 3;
/// Bytes after the frame tag in a key frame: start code and dimensions.
const KEYFRAME_HEADER_SIZE: usize = 7;

/// Whether a frame is a key frame or an inter frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameType {
    /// Key frame: self-contained, resets the probability state.
    #[default]
    Keyframe,
    /// Inter frame: predicted from reference frames.
    Interframe,
}

/// How segment feature values are applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentFeatureMode {
    /// Values are deltas from the frame-level values.
    #[default]
    Delta,
    /// Values replace the frame-level values.
    Absolute,
}

/// Segmentation header. Persists across frames when the stream does not
/// update it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SegmentationHeader {
    pub segmentation_enabled: bool,
    pub update_mb_segmentation_map: bool,
    pub update_segment_feature_data: bool,
    pub segment_feature_mode: SegmentFeatureMode,
    pub quantizer_update_value: [i8; MAX_MB_SEGMENTS],
    pub lf_update_value: [i8; MAX_MB_SEGMENTS],
    pub segment_prob: [u8; NUM_MB_FEATURE_TREE_PROBS],
}

/// Loop filter type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopFilterType {
    /// Normal loop filter.
    #[default]
    Normal,
    /// Simple loop filter.
    Simple,
}

/// Loop filter header. Persists across frames when the stream does not update
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoopFilterHeader {
    /// The `type` field of the C++ struct.
    pub filter_type: LoopFilterType,
    pub level: u8,
    pub sharpness_level: u8,
    pub loop_filter_adj_enable: bool,
    pub mode_ref_lf_delta_update: bool,
    pub ref_frame_delta: [i8; NUM_BLOCK_CONTEXTS],
    pub mb_mode_delta: [i8; NUM_BLOCK_CONTEXTS],
}

/// Quantizer indices and their deltas for one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuantizationHeader {
    pub y_ac_qi: u8,
    pub y_dc_delta: i8,
    pub y2_dc_delta: i8,
    pub y2_ac_delta: i8,
    pub uv_dc_delta: i8,
    pub uv_ac_delta: i8,
}

/// Probabilities that can be updated by a frame header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntropyHeader {
    pub coeff_probs: CoeffProbs,
    pub y_mode_probs: [u8; 4],
    pub uv_mode_probs: [u8; 3],
    pub mv_probs: [[u8; NUM_MV_PROBS]; NUM_MV_CONTEXTS],
}

/// Golden frame refresh mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GoldenRefreshMode {
    #[default]
    NoGoldenRefresh,
    CopyLastToGolden,
    CopyAltToGolden,
    /// The reserved value 3. The C++ enum holds this value without a name.
    Reserved,
}

impl GoldenRefreshMode {
    fn from_bits(bits: u32) -> Self {
        match bits {
            0 => Self::NoGoldenRefresh,
            1 => Self::CopyLastToGolden,
            2 => Self::CopyAltToGolden,
            _ => Self::Reserved,
        }
    }
}

/// Altref frame refresh mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AltRefreshMode {
    #[default]
    NoAltRefresh,
    CopyLastToAlt,
    CopyGoldenToAlt,
    /// The reserved value 3. The C++ enum holds this value without a name.
    Reserved,
}

impl AltRefreshMode {
    fn from_bits(bits: u32) -> Self {
        match bits {
            0 => Self::NoAltRefresh,
            1 => Self::CopyLastToAlt,
            2 => Self::CopyGoldenToAlt,
            _ => Self::Reserved,
        }
    }
}

/// Header of one VP8 frame, as returned by [`Vp8Parser::parse_frame`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameHeader {
    pub frame_type: FrameType,
    pub version: u8,
    pub is_experimental: bool,
    pub show_frame: bool,
    /// Size of the first partition in bytes.
    pub first_part_size: usize,
    pub width: u16,
    pub horizontal_scale: u8,
    pub height: u16,
    pub vertical_scale: u8,
    pub segmentation_hdr: SegmentationHeader,
    pub loopfilter_hdr: LoopFilterHeader,
    pub quantization_hdr: QuantizationHeader,
    pub num_of_dct_partitions: usize,
    pub entropy_hdr: EntropyHeader,
    pub refresh_entropy_probs: bool,
    pub refresh_golden_frame: bool,
    pub refresh_alternate_frame: bool,
    pub copy_buffer_to_golden: GoldenRefreshMode,
    pub copy_buffer_to_alternate: AltRefreshMode,
    pub sign_bias_golden: u8,
    pub sign_bias_alternate: u8,
    pub refresh_last: bool,
    pub mb_no_skip_coeff: bool,
    pub prob_skip_false: u8,
    pub prob_intra: u8,
    pub prob_last: u8,
    pub prob_gf: u8,
    /// Length of the whole frame in bytes.
    pub frame_size: usize,
    /// Size of each DCT partition. Only the first `num_of_dct_partitions`
    /// entries are meaningful.
    pub dct_partition_sizes: [usize; MAX_DCT_PARTITIONS],
    /// Offset in bytes from the start of the frame to the first partition.
    pub first_part_offset: usize,
    /// Offset in bits from `first_part_offset` to the macroblock data.
    pub macroblock_bit_offset: usize,
    /// Bool decoder state after the header: range.
    pub bool_dec_range: u8,
    /// Bool decoder state after the header: bottom byte of the value.
    pub bool_dec_value: u8,
    /// Bool decoder state after the header: bit count within the byte.
    pub bool_dec_count: u8,
    /// Color range from the key frame header (`clamping_type`).
    pub is_full_range: bool,
}

impl FrameHeader {
    /// Returns true for key frames.
    pub fn is_keyframe(&self) -> bool {
        self.frame_type == FrameType::Keyframe
    }
}

/// Parser for raw VP8 streams. Holds the segmentation, loop filter and
/// probability state that later frames may reuse.
#[derive(Debug, Default)]
pub struct Vp8Parser {
    curr_segmentation_hdr: SegmentationHeader,
    curr_loopfilter_hdr: LoopFilterHeader,
    curr_entropy_hdr: EntropyHeader,
}

impl Vp8Parser {
    /// Creates a parser with no state from earlier frames.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses one VP8 frame. `frame` must be exactly the frame, as provided by
    /// the container.
    pub fn parse_frame(&mut self, frame: &[u8]) -> Result<FrameHeader, Error> {
        let mut fhdr = FrameHeader {
            frame_size: frame.len(),
            ..FrameHeader::default()
        };

        let stream = parse_frame_tag(frame, &mut fhdr)?;
        fhdr.first_part_offset = frame.len() - stream.len();

        self.parse_frame_header(stream, &mut fhdr)?;
        parse_partitions(stream, &mut fhdr)?;

        Ok(fhdr)
    }

    fn parse_frame_header(&mut self, stream: &[u8], fhdr: &mut FrameHeader) -> Result<(), Error> {
        let mut bd = BoolDecoder::new(stream)?;

        let keyframe = fhdr.is_keyframe();
        if keyframe {
            // The color space bit is read but not used.
            bd.read_literal(1)?;
            fhdr.is_full_range = bd.read_literal(1)? == 1;
        } else {
            fhdr.is_full_range = false;
        }

        self.parse_segmentation_header(&mut bd, keyframe)?;
        fhdr.segmentation_hdr = self.curr_segmentation_hdr.clone();

        self.parse_loop_filter_header(&mut bd, keyframe)?;
        fhdr.loopfilter_hdr = self.curr_loopfilter_hdr.clone();

        let log2_nbr_of_dct_partitions = bd.read_literal(2)?;
        fhdr.num_of_dct_partitions = 1usize << log2_nbr_of_dct_partitions;

        fhdr.quantization_hdr = parse_quantization_header(&mut bd)?;

        if keyframe {
            fhdr.refresh_entropy_probs = bd.read_flag()?;
        } else {
            fhdr.refresh_golden_frame = bd.read_flag()?;
            fhdr.refresh_alternate_frame = bd.read_flag()?;

            if !fhdr.refresh_golden_frame {
                fhdr.copy_buffer_to_golden = GoldenRefreshMode::from_bits(bd.read_literal(2)?);
            }
            if !fhdr.refresh_alternate_frame {
                fhdr.copy_buffer_to_alternate = AltRefreshMode::from_bits(bd.read_literal(2)?);
            }

            fhdr.sign_bias_golden = bd.read_literal(1)? as u8;
            fhdr.sign_bias_alternate = bd.read_literal(1)? as u8;
            fhdr.refresh_entropy_probs = bd.read_flag()?;
            fhdr.refresh_last = bd.read_flag()?;
        }

        if keyframe {
            self.reset_probs();
        }

        fhdr.entropy_hdr = self.curr_entropy_hdr.clone();
        self.parse_token_probs(&mut bd, &mut fhdr.entropy_hdr, fhdr.refresh_entropy_probs)?;

        fhdr.mb_no_skip_coeff = bd.read_flag()?;
        if fhdr.mb_no_skip_coeff {
            fhdr.prob_skip_false = read_u8(&mut bd, 8)?;
        }

        if !keyframe {
            fhdr.prob_intra = read_u8(&mut bd, 8)?;
            fhdr.prob_last = read_u8(&mut bd, 8)?;
            fhdr.prob_gf = read_u8(&mut bd, 8)?;
        }

        self.parse_intra_probs(
            &mut bd,
            &mut fhdr.entropy_hdr,
            fhdr.refresh_entropy_probs,
            keyframe,
        )?;

        if !keyframe {
            self.parse_mv_probs(&mut bd, &mut fhdr.entropy_hdr, fhdr.refresh_entropy_probs)?;
        }

        // The first partition must be able to hold the header that was just
        // read. Otherwise the partition sizes cannot be computed.
        if fhdr.first_part_size < bd.bit_offset().div_ceil(8) {
            return Err(Error::InvalidFirstPartitionSize);
        }

        fhdr.macroblock_bit_offset = bd.bit_offset();
        fhdr.bool_dec_range = bd.range();
        // `bottom` may fill the decoder, so `bit_offset` is read after it.
        fhdr.bool_dec_value = bd.bottom();
        fhdr.bool_dec_count = 7 - ((bd.bit_offset() + 7) % 8) as u8;

        Ok(())
    }

    fn parse_segmentation_header(
        &mut self,
        bd: &mut BoolDecoder<'_>,
        keyframe: bool,
    ) -> Result<(), Error> {
        let shdr = &mut self.curr_segmentation_hdr;

        if keyframe {
            *shdr = SegmentationHeader::default();
        }

        shdr.segmentation_enabled = bd.read_flag()?;
        if !shdr.segmentation_enabled {
            return Ok(());
        }

        shdr.update_mb_segmentation_map = bd.read_flag()?;
        shdr.update_segment_feature_data = bd.read_flag()?;

        if shdr.update_segment_feature_data {
            shdr.segment_feature_mode = if bd.read_literal(1)? == 1 {
                SegmentFeatureMode::Absolute
            } else {
                SegmentFeatureMode::Delta
            };

            for value in shdr.quantizer_update_value.iter_mut() {
                *value = if bd.read_flag()? { read_i8(bd, 7)? } else { 0 };
            }

            for value in shdr.lf_update_value.iter_mut() {
                *value = if bd.read_flag()? { read_i8(bd, 6)? } else { 0 };
            }
        }

        if shdr.update_mb_segmentation_map {
            for prob in shdr.segment_prob.iter_mut() {
                *prob = if bd.read_flag()? {
                    read_u8(bd, 8)?
                } else {
                    DEFAULT_SEGMENT_PROB
                };
            }
        }

        Ok(())
    }

    fn parse_loop_filter_header(
        &mut self,
        bd: &mut BoolDecoder<'_>,
        keyframe: bool,
    ) -> Result<(), Error> {
        let lfhdr = &mut self.curr_loopfilter_hdr;

        if keyframe {
            *lfhdr = LoopFilterHeader::default();
        }

        lfhdr.filter_type = if bd.read_literal(1)? == 1 {
            LoopFilterType::Simple
        } else {
            LoopFilterType::Normal
        };
        lfhdr.level = read_u8(bd, 6)?;
        lfhdr.sharpness_level = read_u8(bd, 3)?;
        lfhdr.loop_filter_adj_enable = bd.read_flag()?;

        if lfhdr.loop_filter_adj_enable {
            lfhdr.mode_ref_lf_delta_update = bd.read_flag()?;
            if lfhdr.mode_ref_lf_delta_update {
                for delta in lfhdr.ref_frame_delta.iter_mut() {
                    if bd.read_flag()? {
                        *delta = read_i8(bd, 6)?;
                    }
                }
                for delta in lfhdr.mb_mode_delta.iter_mut() {
                    if bd.read_flag()? {
                        *delta = read_i8(bd, 6)?;
                    }
                }
            }
        }

        Ok(())
    }

    fn parse_token_probs(
        &mut self,
        bd: &mut BoolDecoder<'_>,
        ehdr: &mut EntropyHeader,
        update_curr_probs: bool,
    ) -> Result<(), Error> {
        for (update_block, block) in COEFF_UPDATE_PROBS.iter().zip(ehdr.coeff_probs.iter_mut()) {
            for (update_band, band) in update_block.iter().zip(block.iter_mut()) {
                for (update_ctx, ctx) in update_band.iter().zip(band.iter_mut()) {
                    for (update_prob, node) in update_ctx.iter().zip(ctx.iter_mut()) {
                        if bd.read_bool(*update_prob)? {
                            *node = read_u8(bd, 8)?;
                        }
                    }
                }
            }
        }

        if update_curr_probs {
            self.curr_entropy_hdr.coeff_probs = ehdr.coeff_probs;
        }

        Ok(())
    }

    fn parse_intra_probs(
        &mut self,
        bd: &mut BoolDecoder<'_>,
        ehdr: &mut EntropyHeader,
        update_curr_probs: bool,
        keyframe: bool,
    ) -> Result<(), Error> {
        if keyframe {
            ehdr.y_mode_probs = KEYFRAME_Y_MODE_PROBS;
            ehdr.uv_mode_probs = KEYFRAME_UV_MODE_PROBS;
            return Ok(());
        }

        if bd.read_flag()? {
            for prob in ehdr.y_mode_probs.iter_mut() {
                *prob = read_u8(bd, 8)?;
            }
            if update_curr_probs {
                self.curr_entropy_hdr.y_mode_probs = ehdr.y_mode_probs;
            }
        }

        if bd.read_flag()? {
            for prob in ehdr.uv_mode_probs.iter_mut() {
                *prob = read_u8(bd, 8)?;
            }
            if update_curr_probs {
                self.curr_entropy_hdr.uv_mode_probs = ehdr.uv_mode_probs;
            }
        }

        Ok(())
    }

    fn parse_mv_probs(
        &mut self,
        bd: &mut BoolDecoder<'_>,
        ehdr: &mut EntropyHeader,
        update_curr_probs: bool,
    ) -> Result<(), Error> {
        for (update_ctx, ctx_probs) in MV_UPDATE_PROBS.iter().zip(ehdr.mv_probs.iter_mut()) {
            for (update_prob, prob) in update_ctx.iter().zip(ctx_probs.iter_mut()) {
                if bd.read_bool(*update_prob)? {
                    let value = read_u8(bd, 7)?;
                    // A stored value of zero means probability 1. Other values
                    // are doubled.
                    *prob = if value != 0 { value << 1 } else { 1 };
                }
            }
        }

        if update_curr_probs {
            self.curr_entropy_hdr.mv_probs = ehdr.mv_probs;
        }

        Ok(())
    }

    fn reset_probs(&mut self) {
        self.curr_entropy_hdr.coeff_probs = DEFAULT_COEFF_PROBS;
        self.curr_entropy_hdr.mv_probs = DEFAULT_MV_PROBS;
        self.curr_entropy_hdr.y_mode_probs = DEFAULT_Y_MODE_PROBS;
        self.curr_entropy_hdr.uv_mode_probs = DEFAULT_UV_MODE_PROBS;
    }
}

/// Reads the uncompressed data chunk at the start of a frame. Returns the
/// bytes that follow it. Fills the key frame dimensions when present.
fn parse_frame_tag<'a>(frame: &'a [u8], fhdr: &mut FrameHeader) -> Result<&'a [u8], Error> {
    let (tag, rest) = frame
        .split_first_chunk::<FRAME_TAG_SIZE>()
        .ok_or(Error::EndOfData)?;

    // The tag is a 24-bit little-endian value.
    let [t0, t1, t2] = *tag;
    let frame_tag = u32::from_le_bytes([t0, t1, t2, 0]);
    fhdr.frame_type = if frame_tag & 0x1 == 0 {
        FrameType::Keyframe
    } else {
        FrameType::Interframe
    };
    fhdr.version = ((frame_tag >> 1) & 0x3) as u8;
    fhdr.is_experimental = (frame_tag >> 3) & 0x1 == 1;
    fhdr.show_frame = (frame_tag >> 4) & 0x1 == 1;
    fhdr.first_part_size = ((frame_tag >> 5) & 0x7_ffff) as usize;

    if !fhdr.is_keyframe() {
        return Ok(rest);
    }

    let (keyframe_header, rest) = rest
        .split_first_chunk::<KEYFRAME_HEADER_SIZE>()
        .ok_or(Error::EndOfData)?;
    let [s0, s1, s2, w0, w1, h0, h1] = *keyframe_header;
    if [s0, s1, s2] != START_CODE {
        return Err(Error::InvalidStartCode);
    }

    // Width and height are little-endian. The top two bits hold the scale.
    let width_field = u16::from_le_bytes([w0, w1]);
    fhdr.width = width_field & 0x3fff;
    fhdr.horizontal_scale = (width_field >> 14) as u8;

    let height_field = u16::from_le_bytes([h0, h1]);
    fhdr.height = height_field & 0x3fff;
    fhdr.vertical_scale = (height_field >> 14) as u8;

    Ok(rest)
}

/// Computes the offsets of the DCT partitions and their sizes.
fn parse_partitions(stream: &[u8], fhdr: &mut FrameHeader) -> Result<(), Error> {
    let num_partitions = fhdr.num_of_dct_partitions;
    if !(1..=MAX_DCT_PARTITIONS).contains(&num_partitions) {
        return Err(Error::InvalidPartitionSizes);
    }
    let size_entries = num_partitions - 1;

    // The DCT partition sizes are stored after the first partition: 3 bytes
    // for each partition except the last. The last partition takes the rest.
    let first_dct_pos = fhdr
        .first_part_offset
        .checked_add(fhdr.first_part_size)
        .and_then(|pos| pos.checked_add(size_entries * 3))
        .ok_or(Error::InvalidPartitionSizes)?;

    if fhdr.frame_size < first_dct_pos {
        return Err(Error::InvalidPartitionSizes);
    }

    let mut bytes_left = fhdr.frame_size - first_dct_pos;

    // `stream` starts at `first_part_offset`, so the size table starts at
    // `first_part_size` within it.
    let mut size_table = stream
        .get(fhdr.first_part_size..)
        .ok_or(Error::InvalidPartitionSizes)?;

    for slot in fhdr.dct_partition_sizes.iter_mut().take(size_entries) {
        let (entry, rest) = size_table
            .split_first_chunk::<3>()
            .ok_or(Error::InvalidPartitionSizes)?;
        size_table = rest;

        let [b0, b1, b2] = *entry;
        let size = (usize::from(b2) << 16) | (usize::from(b1) << 8) | usize::from(b0);
        if bytes_left < size {
            return Err(Error::InvalidPartitionSizes);
        }
        *slot = size;
        bytes_left -= size;
    }

    if let Some(last) = fhdr.dct_partition_sizes.get_mut(size_entries) {
        *last = bytes_left;
    }

    Ok(())
}

fn parse_quantization_header(bd: &mut BoolDecoder<'_>) -> Result<QuantizationHeader, Error> {
    // Deltas that are not present are zero.
    let mut qhdr = QuantizationHeader {
        y_ac_qi: read_u8(bd, 7)?,
        ..QuantizationHeader::default()
    };

    if bd.read_flag()? {
        qhdr.y_dc_delta = read_i8(bd, 4)?;
    }
    if bd.read_flag()? {
        qhdr.y2_dc_delta = read_i8(bd, 4)?;
    }
    if bd.read_flag()? {
        qhdr.y2_ac_delta = read_i8(bd, 4)?;
    }
    if bd.read_flag()? {
        qhdr.uv_dc_delta = read_i8(bd, 4)?;
    }
    if bd.read_flag()? {
        qhdr.uv_ac_delta = read_i8(bd, 4)?;
    }

    Ok(qhdr)
}

/// Reads an unsigned literal that must fit in `u8`.
fn read_u8(bd: &mut BoolDecoder<'_>, num_bits: u32) -> Result<u8, Error> {
    u8::try_from(bd.read_literal(num_bits)?).map_err(|_| Error::ValueOutOfRange)
}

/// Reads a sign-magnitude literal that must fit in `i8`.
fn read_i8(bd: &mut BoolDecoder<'_>, num_bits: u32) -> Result<i8, Error> {
    i8::try_from(bd.read_literal_with_sign(num_bits)?).map_err(|_| Error::ValueOutOfRange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::NUM_ENTROPY_NODES;

    #[test]
    fn empty_frame_is_rejected() {
        let mut parser = Vp8Parser::new();
        assert_eq!(parser.parse_frame(&[]).unwrap_err(), Error::EndOfData);
    }

    #[test]
    fn keyframe_with_bad_start_code_is_rejected() {
        // Frame tag for a key frame, then seven bytes with the wrong start code.
        let frame = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut parser = Vp8Parser::new();
        assert_eq!(
            parser.parse_frame(&frame).unwrap_err(),
            Error::InvalidStartCode
        );
    }

    #[test]
    fn keyframe_tag_with_no_payload_is_rejected() {
        // A key frame tag with a valid start code and dimensions but no first
        // partition. The bool decoder has no data to start from.
        let frame = [0x00, 0x00, 0x00, 0x9d, 0x01, 0x2a, 0x40, 0x01, 0xf0, 0x00];
        let mut parser = Vp8Parser::new();
        assert_eq!(parser.parse_frame(&frame).unwrap_err(), Error::EndOfData);
    }

    #[test]
    fn interframe_without_payload_is_rejected() {
        // Interframe tag, no bytes after it.
        let frame = [0x01, 0x00, 0x00];
        let mut parser = Vp8Parser::new();
        assert_eq!(parser.parse_frame(&frame).unwrap_err(), Error::EndOfData);
    }

    #[test]
    fn probability_tables_match_cpp_corner_values() {
        // Spot checks of entries from the first and last rows of each table.
        assert_eq!(COEFF_UPDATE_PROBS[0][0][0], [255; NUM_ENTROPY_NODES]);
        assert_eq!(COEFF_UPDATE_PROBS[3][7][2], [255; NUM_ENTROPY_NODES]);
        assert_eq!(DEFAULT_COEFF_PROBS[0][1][0][..2], [253, 136]);
        assert_eq!(DEFAULT_MV_PROBS[1][18], 254);
        assert_eq!(MV_UPDATE_PROBS[0][0], 237);
    }
}
