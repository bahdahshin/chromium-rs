// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Frame-level VP9 parser. Port of `media/parsers/vp9_parser.{h,cc}`.
//!
//! The parser splits a buffer into frames (superframes and SVC layers), parses
//! each frame header, and keeps the state that carries over between frames:
//! segmentation, loop filter, and reference slots.

use std::collections::VecDeque;
use std::fmt;

use crate::frame_header::*;
use crate::tables::{AC_Q_LOOKUP, DC_Q_LOOKUP};
use crate::uncompressed_header::{self, Parsed};

/// Number of entries in the quantizer lookup tables.
const QINDEX_RANGE: usize = 256;
/// Highest loop filter level.
const MAX_LOOP_FILTER_LEVEL: i32 = 63;

/// Error returned when the stream cannot be parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid VP9 stream")
    }
}

impl std::error::Error for ParseError {}

/// A frame that was parsed successfully.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedFrame {
    pub header: FrameHeader,
    /// Size that a decoder must allocate for this frame. For SVC streams this
    /// is the largest layer size. Otherwise it is the frame size. It is empty
    /// for header-only frames. The C++ code leaves the caller's value
    /// unchanged for those frames instead.
    pub allocate_size: FrameSize,
}

/// State that persists across frames, `Vp9Parser::Context`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParserContext {
    pub(crate) segmentation: SegmentationParams,
    pub(crate) loop_filter: LoopFilterParams,
    pub(crate) ref_slots: [ReferenceSlot; NUM_REF_FRAMES],
}

impl ParserContext {
    /// Returns the segmentation parameters of the most recent frame.
    pub fn segmentation(&self) -> &SegmentationParams {
        &self.segmentation
    }

    /// Returns the loop filter parameters of the most recent frame.
    pub fn loop_filter(&self) -> &LoopFilterParams {
        &self.loop_filter
    }

    /// Returns reference slot `idx`, or `None` if `idx` is out of range.
    pub fn ref_slot(&self, idx: usize) -> Option<&ReferenceSlot> {
        self.ref_slots.get(idx)
    }

    /// Replaces reference slot `idx`. Out-of-range indices are ignored.
    pub fn update_ref_slot(&mut self, idx: usize, slot: ReferenceSlot) {
        if let Some(entry) = self.ref_slots.get_mut(idx) {
            *entry = slot;
        }
    }

    /// Clears all state, as `Vp9Parser::Context::Reset` does.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// One frame of a stream, with the buffer it covers.
#[derive(Clone, Debug)]
struct FrameInfo<'a> {
    data: &'a [u8],
    allocate_size: FrameSize,
}

impl<'a> FrameInfo<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            allocate_size: FrameSize::default(),
        }
    }
}

/// Stateful VP9 parser.
///
/// `'a` is the lifetime of the stream buffer. The buffer is borrowed, not
/// copied, and it must stay valid until the next call to one of the
/// `set_stream` functions.
#[derive(Debug, Default)]
pub struct Vp9Parser<'a> {
    stream: &'a [u8],
    frames: VecDeque<FrameInfo<'a>>,
    spatial_layer_frame_size: Vec<u32>,
    context: ParserContext,
}

impl<'a> Vp9Parser<'a> {
    /// Creates a parser with no stream and empty state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the buffer to parse. The buffer holds a single frame or a
    /// superframe. Frames not yet returned by `parse_next_frame` are dropped.
    /// The parser state is kept.
    pub fn set_stream(&mut self, stream: &'a [u8]) {
        self.set_stream_with_spatial_layers(stream, &[]);
    }

    /// Like [`Vp9Parser::set_stream`], for an SVC stream whose spatial layers
    /// have the given sizes in bytes. The layers are split by these sizes, not
    /// by a superframe index.
    pub fn set_stream_with_spatial_layers(
        &mut self,
        stream: &'a [u8],
        spatial_layer_frame_size: &[u32],
    ) {
        self.stream = stream;
        self.frames.clear();
        self.spatial_layer_frame_size = spatial_layer_frame_size.to_vec();
    }

    /// Clears the stream, the pending frames, and the parser state.
    pub fn reset(&mut self) {
        self.stream = &[];
        self.frames.clear();
        self.spatial_layer_frame_size.clear();
        self.context.reset();
    }

    /// Returns the state that persists across frames.
    pub fn context(&self) -> &ParserContext {
        &self.context
    }

    /// Parses the next frame of the current stream buffer.
    ///
    /// Returns `Ok(Some(frame))` for a parsed frame, `Ok(None)` when the
    /// buffer is used up, and `Err(ParseError)` for invalid data. After an
    /// error the parser keeps its state as the C++ code does: segmentation,
    /// loop filter and reference state may already have been updated by the
    /// frame that failed.
    pub fn parse_next_frame(&mut self) -> Result<Option<ParsedFrame>, ParseError> {
        if self.frames.is_empty() {
            if self.stream.is_empty() {
                return Ok(None);
            }
            let stream = self.stream;
            // Parse each buffer only once.
            self.stream = &[];
            self.frames = if self.spatial_layer_frame_size.is_empty() {
                extract_frames(stream)?
                    .into_iter()
                    .map(FrameInfo::new)
                    .collect()
            } else {
                self.split_svc_frames(stream)?
            };
            if self.frames.is_empty() {
                return Err(ParseError);
            }
        }
        let frame = self.frames.pop_front().ok_or(ParseError)?;

        let mut header = match uncompressed_header::parse(frame.data, &mut self.context) {
            None => return Err(ParseError),
            // Header-only frames skip the update steps below.
            Some(Parsed::HeaderOnly(header)) => {
                return Ok(Some(ParsedFrame {
                    header,
                    allocate_size: FrameSize::default(),
                }));
            }
            Some(Parsed::WithCompressedHeader(header)) => header,
        };

        if !setup_segmentation_dequant(&header, &mut self.context) {
            return Err(ParseError);
        }
        setup_loop_filter(&mut self.context);
        update_slots(&header, &mut self.context);

        // In an SVC stream only the last layer is shown.
        if !self.spatial_layer_frame_size.is_empty() {
            header.show_frame = self.frames.is_empty();
        }
        let allocate_size = if frame.allocate_size.is_empty() {
            FrameSize {
                width: header.frame_width,
                height: header.frame_height,
            }
        } else {
            frame.allocate_size
        };
        Ok(Some(ParsedFrame {
            header,
            allocate_size,
        }))
    }

    /// Returns true if `stream` ends with a superframe marker. Only the
    /// marker byte is checked here. [`extract_frames`] validates the index.
    pub fn is_superframe(stream: &[u8]) -> bool {
        is_superframe(stream)
    }

    /// Splits an SVC buffer into layer frames using the spatial layer sizes.
    /// Every layer gets the largest layer size as its allocation size.
    fn split_svc_frames(
        &mut self,
        stream: &'a [u8],
    ) -> Result<VecDeque<FrameInfo<'a>>, ParseError> {
        let mut rest = stream;
        let mut frames = VecDeque::new();
        for &size in &self.spatial_layer_frame_size {
            let size = usize::try_from(size).map_err(|_| ParseError)?;
            let (frame, remaining) = rest.split_at_checked(size).ok_or(ParseError)?;
            frames.push_back(FrameInfo::new(frame));
            rest = remaining;
        }
        if frames.is_empty() {
            return Err(ParseError);
        }

        // Work on a copy of the state so that the real parse, which runs
        // later, starts from the same values.
        let mut tmp_context = self.context.clone();
        let mut max_frame_size = FrameSize::default();
        for frame in &frames {
            let header = match uncompressed_header::parse(frame.data, &mut tmp_context) {
                None => return Err(ParseError),
                Some(Parsed::HeaderOnly(header)) | Some(Parsed::WithCompressedHeader(header)) => {
                    header
                }
            };
            update_slots(&header, &mut tmp_context);
            max_frame_size.set_to_max(FrameSize {
                width: header.frame_width,
                height: header.frame_height,
            });
        }
        for frame in frames.iter_mut() {
            frame.allocate_size = max_frame_size;
        }
        Ok(frames)
    }
}

/// Returns true if `stream` ends with a superframe marker byte.
fn is_superframe(stream: &[u8]) -> bool {
    // The marker is the last byte of a superframe. The top three bits are
    // 0b110.
    stream.last().is_some_and(|&marker| marker & 0xe0 == 0xc0)
}

/// Splits a buffer into frames. A buffer without a superframe marker is one
/// frame. A superframe is split by the sizes in its index (Annex B).
///
/// Returns an error for an empty buffer and for a superframe whose index is
/// malformed. Bytes after the last indexed frame are ignored.
pub fn extract_frames(stream: &[u8]) -> Result<Vec<&[u8]>, ParseError> {
    let &marker = stream.last().ok_or(ParseError)?;
    if !is_superframe(stream) {
        return Ok(vec![stream]);
    }

    // Marker layout: 0b110 | size bytes minus one (2 bits) | frames minus one (3 bits).
    let num_frames = usize::from(marker & 0x7) + 1;
    let mag = usize::from((marker >> 3) & 0x3) + 1;
    let index_size = 2 + mag * num_frames;
    let split = stream.len().checked_sub(index_size).ok_or(ParseError)?;
    let (frame_buffer, index) = stream.split_at_checked(split).ok_or(ParseError)?;
    if index.first() != Some(&marker) {
        return Err(ParseError);
    }

    let mut frames = Vec::with_capacity(num_frames);
    let mut offset = 0usize;
    for i in 0..num_frames {
        let start = 1 + i * mag;
        let size_bytes = index.get(start..start + mag).ok_or(ParseError)?;
        let size = size_bytes
            .iter()
            .enumerate()
            .fold(0u64, |acc, (j, &b)| acc | (u64::from(b) << (8 * j)));
        let size = usize::try_from(size).map_err(|_| ParseError)?;
        let remaining = frame_buffer.len() - offset;
        if size > remaining {
            return Err(ParseError);
        }
        let frame = frame_buffer.get(offset..offset + size).ok_or(ParseError)?;
        frames.push(frame);
        offset += size;
    }
    Ok(frames)
}

/// Returns the quantizer index of a segment, section 8.6.1.
fn get_q_index(quant: &QuantizationParams, seg: &SegmentationParams, segid: usize) -> i64 {
    if seg.feature_enabled(segid, SEG_LVL_ALT_Q) {
        let feature_data = i64::from(seg.feature_data(segid, SEG_LVL_ALT_Q));
        let q_index = if seg.abs_or_delta_update {
            feature_data
        } else {
            i64::from(quant.base_q_idx) + feature_data
        };
        return clamp_q(q_index) as i64;
    }
    i64::from(quant.base_q_idx)
}

/// Clamps a quantizer index to the table range.
fn clamp_q(q: i64) -> usize {
    q.clamp(0, (QINDEX_RANGE - 1) as i64) as usize
}

/// Clamps a loop filter level to 0..=63.
fn clamp_lf(level: i32) -> i32 {
    level.clamp(0, MAX_LOOP_FILTER_LEVEL)
}

/// Looks up a dequantizer value. `bit_depth_index` is 0 for 8 bits and 1 for
/// 10 bits.
fn lookup(table: &[[i16; QINDEX_RANGE]; 2], bit_depth_index: usize, q: usize) -> i16 {
    table
        .get(bit_depth_index)
        .and_then(|row| row.get(q))
        .copied()
        .unwrap_or(0)
}

/// Returns the `[dc, ac]` pairs for luma and chroma at quantizer index `q`.
fn dequant_pair(
    bit_depth_index: usize,
    quant: &QuantizationParams,
    q: i64,
) -> ([i16; 2], [i16; 2]) {
    let y = [
        lookup(
            &DC_Q_LOOKUP,
            bit_depth_index,
            clamp_q(q + i64::from(quant.delta_q_y_dc)),
        ),
        lookup(&AC_Q_LOOKUP, bit_depth_index, clamp_q(q)),
    ];
    let uv = [
        lookup(
            &DC_Q_LOOKUP,
            bit_depth_index,
            clamp_q(q + i64::from(quant.delta_q_uv_dc)),
        ),
        lookup(
            &AC_Q_LOOKUP,
            bit_depth_index,
            clamp_q(q + i64::from(quant.delta_q_uv_ac)),
        ),
    ];
    (y, uv)
}

/// Computes the dequantizer values of each segment, section 8.6.1. Returns
/// false if the bit depth is not supported.
fn setup_segmentation_dequant(header: &FrameHeader, context: &mut ParserContext) -> bool {
    if header.bit_depth > 10 {
        return false;
    }
    let bit_depth_index = if header.bit_depth == 8 { 0 } else { 1 };
    let quant = header.quant_params;
    let seg = &mut context.segmentation;

    if seg.enabled {
        let q_indices: [i64; NUM_SEGMENTS] = std::array::from_fn(|i| get_q_index(&quant, seg, i));
        for ((y, uv), q) in seg
            .y_dequant
            .iter_mut()
            .zip(seg.uv_dequant.iter_mut())
            .zip(q_indices)
        {
            let (y_pair, uv_pair) = dequant_pair(bit_depth_index, &quant, q);
            *y = y_pair;
            *uv = uv_pair;
        }
    } else {
        // Only segment 0 is written when segmentation is off. The other
        // entries keep their previous values, as in the C++ code.
        let (y_pair, uv_pair) = dequant_pair(bit_depth_index, &quant, i64::from(quant.base_q_idx));
        seg.y_dequant[0] = y_pair;
        seg.uv_dequant[0] = uv_pair;
    }
    true
}

/// Computes the loop filter levels for each segment, reference type and mode,
/// section 8.8.1. Does nothing if the frame's loop filter level is 0, which
/// keeps the previous `lvl` values.
fn setup_loop_filter(context: &mut ParserContext) {
    if context.loop_filter.level == 0 {
        return;
    }
    let base_level = i32::from(context.loop_filter.level);
    let scale = if base_level < 32 { 1 } else { 2 };

    let mut levels = [0i32; NUM_SEGMENTS];
    let seg = &context.segmentation;
    for (segid, level_out) in levels.iter_mut().enumerate() {
        let mut level = base_level;
        if seg.feature_enabled(segid, SEG_LVL_ALT_LF) {
            let feature_data = i32::from(seg.feature_data(segid, SEG_LVL_ALT_LF));
            level = clamp_lf(if seg.abs_or_delta_update {
                feature_data
            } else {
                level + feature_data
            });
        }
        *level_out = level;
    }

    let lf = &mut context.loop_filter;
    if lf.delta_enabled {
        for (lvl, &level) in lf.lvl.iter_mut().zip(levels.iter()) {
            let intra_delta = i32::from(lf.ref_deltas[REF_FRAME_INTRA]);
            lvl[REF_FRAME_INTRA][0] = clamp_lf(level + intra_delta * scale) as u8;
            lvl[REF_FRAME_INTRA][1] = 0;
            for (lvl_type, &delta) in lvl.iter_mut().skip(1).zip(lf.ref_deltas.iter().skip(1)) {
                let delta = i32::from(delta);
                for (out, &mode_delta) in lvl_type.iter_mut().zip(lf.mode_deltas.iter()) {
                    let mode_delta = i32::from(mode_delta);
                    *out = clamp_lf(level + (delta + mode_delta) * scale) as u8;
                }
            }
        }
    } else {
        for (lvl, &level) in lf.lvl.iter_mut().zip(levels.iter()) {
            // level is at most 63, so the conversion is exact.
            let value = level as u8;
            for row in lvl.iter_mut() {
                row.fill(value);
            }
        }
    }
}

/// Stores the reference slots that this frame refreshes, section 8.10.
fn update_slots(header: &FrameHeader, context: &mut ParserContext) {
    for (i, slot) in context.ref_slots.iter_mut().enumerate() {
        if header.refresh_flag(i) {
            *slot = ReferenceSlot {
                initialized: true,
                frame_width: header.frame_width,
                frame_height: header.frame_height,
                subsampling_x: header.subsampling_x,
                subsampling_y: header.subsampling_y,
                bit_depth: header.bit_depth,
                profile: header.profile,
                color_space: header.color_space,
            };
        }
    }
}
