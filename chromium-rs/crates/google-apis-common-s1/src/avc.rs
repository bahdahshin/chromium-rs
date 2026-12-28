// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! H.264 (AVC) conversion from MP4 length-prefixed NAL units to Annex B.
//! Port of `media/formats/mp4/avc.{h,cc}`. The shared helpers (bit reader, subsample
//! entry, video codec, media log and the bitstream converter base) are from
//! `media-formats-mp4-1`, and are used as they are.
//!
//! The NAL unit parsing uses the `h264-parser` crate, which reads encrypted
//! streams with `set_encrypted_stream`, as the C++ `SetEncryptedStream` does.
//! The subsamples of the frame are passed to it, so start codes inside
//! encrypted ranges are ignored.

use chromium_base::feature::{Feature, FeatureList};
use h264_parser::types::{nal_unit_type, H264Error, H264SeiMessage};
use h264_parser::H264Parser;
use media_base_s3::subsample_entry::SubsampleEntry as ParserSubsampleEntry;

use media_formats_mp4_1::bitstream_converter::{AnalysisResult, BitstreamConverter};
use media_formats_mp4_1::subsample_entry::SubsampleEntry;
use media_formats_mp4_1::video_codec::VideoCodec;

/// The start code that replaces each NAL unit length prefix (Annex B).
const ANNEXB_START_CODE: [u8; 4] = [0, 0, 0, 1];

/// Feature: a bare IDR NAL unit is a key frame only with SPS and PPS in the
/// same frame. Disabled by default.
pub const H264_IDR_KEYFRAME_REQUIRES_PARAMETER_SETS: Feature = Feature {
    name: "H264IDRKeyframeRequiresParameterSets",
    enabled_by_default: false,
};

/// Feature: skip NAL units of unspecified type 31. Disabled by default.
/// The C++ enables it on Android only, and this port uses the desktop
/// default.
pub const H264_SKIP_UNSPECIFIED_NALUS: Feature = Feature {
    name: "H264SkipUnspecifiedNalus",
    enabled_by_default: false,
};

/// Feature: parse SEI recovery points. Enabled by default.
pub const PARSE_SEI_RECOVERY_POINTS: Feature = Feature {
    name: "ParseSEIRecoveryPoints",
    enabled_by_default: true,
};

/// Feature: inject parameter sets for SEI recovery point frames in clear
/// content. Enabled by default.
pub const MEDIA_SOURCE_SEI_RECOVERY_POINT_KEYFRAME: Feature = Feature {
    name: "MediaSourceSeiRecoveryPointKeyframe",
    enabled_by_default: true,
};

/// The parts of `AVCDecoderConfigurationRecord` that the conversion uses.
/// The C++ struct is in `box_definitions.h`, which is not part of this slice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvcDecoderConfigurationRecord {
    /// The size of the NAL unit length prefix: 1, 2 or 4 bytes.
    pub length_size: usize,
    /// The sequence parameter sets, without start codes.
    pub sps_list: Vec<Vec<u8>>,
    /// The picture parameter sets, without start codes.
    pub pps_list: Vec<Vec<u8>>,
}

/// Errors from the functions that need the NAL unit parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvcError {
    /// The buffer is not a valid Annex B stream: a NAL unit header is
    /// invalid, or no NAL unit was found where one was needed.
    InvalidStream,
}

/// Returns the index of the subsample that contains `byte_offset`, the
/// 0-based offset from the start of the frame.
///
/// The index is the first entry whose cumulative size, `clear_bytes +
/// cypher_bytes` summed over the entries so far, is larger than
/// `byte_offset`. Returns `Some(0)` when `subsamples` is empty. Returns `None`
/// when `byte_offset` is past the end of the subsamples; the C++ calls
/// `NOTREACHED()` there.
///
/// This is the C++ `FindSubsampleIndexForTesting`, which is the same
/// function under a test-only name.
pub fn find_subsample_index(subsamples: &[SubsampleEntry], byte_offset: usize) -> Option<usize> {
    if subsamples.is_empty() {
        return Some(0);
    }

    let mut total_bytes: usize = 0;
    for (index, subsample) in subsamples.iter().enumerate() {
        total_bytes = total_bytes
            .saturating_add(subsample.clear_bytes as usize)
            .saturating_add(subsample.cypher_bytes as usize);
        if total_bytes > byte_offset {
            return Some(index);
        }
    }
    None
}

/// The subsamples in the form that `H264Parser::set_encrypted_stream` takes.
///
/// A list with no encrypted bytes is clear content. It gives an empty list, so
/// the parser takes the clear path, as the C++ gives the same result for it.
fn parser_subsamples(subsamples: &[SubsampleEntry]) -> Vec<ParserSubsampleEntry> {
    if subsamples.iter().all(|s| s.cypher_bytes == 0) {
        return Vec::new();
    }
    subsamples
        .iter()
        .map(|s| ParserSubsampleEntry {
            clear_bytes: s.clear_bytes,
            cypher_bytes: s.cypher_bytes,
        })
        .collect()
}

/// Whether the NAL unit is a dummy: empty, or for HEVC shorter than two
/// bytes, or for H.264 a single byte with NAL unit type 0.
fn should_skip_dummy_nalu(codec: VideoCodec, nalu: &[u8]) -> bool {
    let Some(&first) = nalu.first() else {
        return true;
    };
    match codec {
        VideoCodec::Hevc => nalu.len() < 2,
        VideoCodec::H264 => nalu.len() == 1 && (first & 0x1f) == 0,
    }
}

/// Whether the NAL unit is H.264 type 31 and the feature asks for it to be
/// skipped. Type 31 is unspecified, and H.264 section 7.4.1 says it does not
/// affect decoding. Some platform decoders fail on it, so it can be removed.
fn should_skip_unspecified_nalu(codec: VideoCodec, nalu: &[u8], features: &FeatureList) -> bool {
    const NAL_UNIT_TYPE_UNSPECIFIED_31: u8 = 31;
    codec == VideoCodec::H264
        && nalu
            .first()
            .is_some_and(|&first| (first & 0x1f) == NAL_UNIT_TYPE_UNSPECIFIED_31)
        && features.is_enabled(&H264_SKIP_UNSPECIFIED_NALUS)
}

/// Whether the NAL unit can be dropped from the converted frame.
fn should_skip_nalu(codec: VideoCodec, nalu: &[u8], features: &FeatureList) -> bool {
    should_skip_dummy_nalu(codec, nalu) || should_skip_unspecified_nalu(codec, nalu, features)
}

/// Whether `size` bytes at `offset` are all clear, so they can be removed.
/// An empty or missing `subsamples` means the whole frame is clear.
fn is_range_clear(subsamples: &[SubsampleEntry], offset: usize, size: usize) -> bool {
    if subsamples.is_empty() {
        return true;
    }
    let end = offset.saturating_add(size);
    let mut cur: usize = 0;
    for s in subsamples {
        let clear_end = cur.saturating_add(s.clear_bytes as usize);
        let cypher_end = clear_end.saturating_add(s.cypher_bytes as usize);
        if s.cypher_bytes > 0 {
            let overlap_start = offset.max(clear_end);
            let overlap_end = end.min(cypher_end);
            if overlap_start < overlap_end {
                return false;
            }
        }
        cur = cypher_end;
    }
    end <= cur
}

/// Removes `size` bytes at `offset` from the clear bytes of `subsamples`.
fn remove_clear_range(subsamples: &mut [SubsampleEntry], offset: usize, size: usize) {
    if subsamples.is_empty() {
        return;
    }
    let end = offset.saturating_add(size);
    let mut cur: usize = 0;
    for s in subsamples.iter_mut() {
        let clear_start = cur;
        let clear_end = cur.saturating_add(s.clear_bytes as usize);
        let next_cur = clear_end.saturating_add(s.cypher_bytes as usize);

        let overlap_start = offset.max(clear_start);
        let overlap_end = end.min(clear_end);
        if overlap_start < overlap_end {
            // The overlap is inside the clear range, so it is never larger
            // than `clear_bytes`.
            let removed = (overlap_end - overlap_start) as u32;
            s.clear_bytes = s.clear_bytes.saturating_sub(removed);
        }
        cur = next_cur;
    }
}

/// Reads a big-endian 4-byte length at `pos`, if the bytes are there.
fn read_length4(buf: &[u8], pos: usize) -> Option<u32> {
    let bytes: [u8; 4] = buf.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

/// Whether the frame has a NAL unit that `should_skip_nalu` drops from a
/// clear range. Only 4-byte length prefixes are checked.
fn contains_skippable_nalu(
    codec: VideoCodec,
    buf: &[u8],
    subsamples: &[SubsampleEntry],
    features: &FeatureList,
) -> bool {
    const LENGTH_SIZE: usize = 4;
    let mut pos: usize = 0;
    while buf.len() > LENGTH_SIZE && buf.len() - LENGTH_SIZE > pos {
        let Some(nal_length) = read_length4(buf, pos) else {
            return false;
        };
        let nal_length = nal_length as usize;

        if nal_length == 0 || buf.len() < nal_length || buf.len() - nal_length < pos + LENGTH_SIZE {
            return false;
        }

        let Some(nalu) = buf.get(pos + LENGTH_SIZE..pos + LENGTH_SIZE + nal_length) else {
            return false;
        };
        if should_skip_nalu(codec, nalu, features)
            && is_range_clear(subsamples, pos, LENGTH_SIZE + nal_length)
        {
            return true;
        }
        pos += LENGTH_SIZE + nal_length;
    }
    false
}

/// Converts a `buf` of 4-byte length prefixes to 4-byte start codes, in place.
///
/// Returns `false` for a zero length, or when the lengths do not add up to
/// the buffer size. The buffer is then partly changed, as in the C++.
pub fn convert_avc_to_annexb_in_place_for_length_size4(buf: &mut [u8]) -> bool {
    const LENGTH_SIZE: usize = 4;
    let size = buf.len();
    let mut pos: usize = 0;
    while size > LENGTH_SIZE && size - LENGTH_SIZE > pos {
        let Some(nal_length) = read_length4(buf, pos) else {
            return false;
        };
        if nal_length == 0 {
            return false;
        }

        // The length is read before the start code is written over it.
        let Some(dst) = buf.get_mut(pos..pos + LENGTH_SIZE) else {
            return false;
        };
        dst.copy_from_slice(&ANNEXB_START_CODE);
        pos += LENGTH_SIZE + nal_length as usize;
    }
    pos == size
}

/// Converts a frame from NAL unit length prefixes of `length_size` bytes
/// (1, 2 or 4) to Annex B start codes, in `buffer`.
///
/// `codec` decides which NAL units are dropped: dummy NAL units, and H.264
/// type 31 NAL units when the feature is on. `subsamples` describes the clear
/// and encrypted bytes of the frame. It is updated so that it still matches
/// the converted frame. An empty `subsamples` means the frame is not
/// encrypted.
///
/// Returns `false` for an invalid frame, or one that cannot be converted. The
/// C++ `FindSubsampleIndex` failure is also reported here.
pub fn convert_frame_to_annexb(
    length_size: usize,
    codec: VideoCodec,
    buffer: &mut Vec<u8>,
    subsamples: &mut [SubsampleEntry],
    features: &FeatureList,
) -> bool {
    if !(length_size == 1 || length_size == 2 || length_size == 4) {
        return false;
    }

    if length_size == 4 && !contains_skippable_nalu(codec, buffer, subsamples, features) {
        return convert_avc_to_annexb_in_place_for_length_size4(buffer.as_mut_slice());
    }

    let temp = std::mem::take(buffer);
    buffer.reserve(temp.len() + 32);

    let mut pos: usize = 0;
    while temp.len() > length_size && temp.len() - length_size > pos {
        let mut nal_length: usize = 0;
        for i in 0..length_size {
            let Some(&byte) = temp.get(pos + i) else {
                return false;
            };
            nal_length = (nal_length << 8) + usize::from(byte);
        }
        pos += length_size;

        if nal_length == 0 {
            return false;
        }

        if !(temp.len() >= nal_length && temp.len() - nal_length >= pos) {
            return false;
        }

        let Some(nalu) = temp.get(pos..pos + nal_length) else {
            return false;
        };
        let bytes_to_remove = length_size + nal_length;
        let output_offset = buffer.len();
        if should_skip_nalu(codec, nalu, features)
            && is_range_clear(subsamples, output_offset, bytes_to_remove)
        {
            remove_clear_range(subsamples, output_offset, bytes_to_remove);
            pos += nal_length;
            continue;
        }

        buffer.extend_from_slice(&ANNEXB_START_CODE);
        if !subsamples.is_empty() {
            let Some(subsample_index) = find_subsample_index(subsamples, output_offset) else {
                return false;
            };
            // The NAL unit length has been replaced by a start code. The
            // start code is 4 bytes, so the clear size changes by the
            // difference. `length_size` is at most 4.
            let size_adjustment = (ANNEXB_START_CODE.len() - length_size) as u32;
            if let Some(s) = subsamples.get_mut(subsample_index) {
                s.clear_bytes = s.clear_bytes.wrapping_add(size_adjustment);
            }
        }
        buffer.extend_from_slice(nalu);
        pos += nal_length;
    }
    pos == temp.len() && (temp.is_empty() || !buffer.is_empty())
}

/// Inserts `param_sets` into `buffer` at `byte_offset`. Updates `subsamples`,
/// if it is not empty, so the inserted bytes count as clear.
///
/// Returns `false`, and changes nothing, when `byte_offset` is past the end
/// of `buffer`. The C++ has a `DCHECK` for that case.
pub fn insert_param_sets_into_buffer(
    buffer: &mut Vec<u8>,
    subsamples: &mut Vec<SubsampleEntry>,
    param_sets: &[u8],
    byte_offset: usize,
) -> bool {
    if byte_offset > buffer.len() {
        return false;
    }
    // Adding a length to a `uint32_t` wraps, as in the C++.
    let added = param_sets.len() as u32;
    if !subsamples.is_empty() {
        if byte_offset < buffer.len() {
            let Some(subsample_index) = find_subsample_index(subsamples, byte_offset) else {
                return false;
            };
            // Grow the subsample where the param sets are inserted.
            if let Some(s) = subsamples.get_mut(subsample_index) {
                s.clear_bytes = s.clear_bytes.wrapping_add(added);
            }
        } else {
            // Insert after the last byte. Extend the last clear range if the
            // last subsample is clear, or add a new clear subsample.
            let last_cypher_bytes = subsamples.last().map(|s| s.cypher_bytes);
            if last_cypher_bytes == Some(0) {
                if let Some(s) = subsamples.last_mut() {
                    s.clear_bytes = s.clear_bytes.wrapping_add(added);
                }
            } else if last_cypher_bytes.is_some() {
                subsamples.push(SubsampleEntry::new(added, 0));
            }
        }
    }

    buffer.splice(byte_offset..byte_offset, param_sets.iter().copied());
    true
}

/// Writes the SPS and PPS of `config` as Annex B NAL units into `buffer`,
/// replacing its contents. Always returns `true`, as the C++ does.
pub fn convert_config_to_annexb(
    config: &AvcDecoderConfigurationRecord,
    buffer: &mut Vec<u8>,
) -> bool {
    buffer.clear();
    for sps in &config.sps_list {
        buffer.extend_from_slice(&ANNEXB_START_CODE);
        buffer.extend_from_slice(sps);
    }
    for pps in &config.pps_list {
        buffer.extend_from_slice(&ANNEXB_START_CODE);
        buffer.extend_from_slice(pps);
    }
    true
}

/// The byte offset of `part` inside `buffer`. Returns `None` when `part` does
/// not lie inside `buffer`.
fn offset_within(buffer: &[u8], part: &[u8]) -> Option<usize> {
    let start = (part.as_ptr() as usize).checked_sub(buffer.as_ptr() as usize)?;
    (start <= buffer.len()).then_some(start)
}

/// Inserts the SPS and PPS of `config` into an Annex B `buffer` before its
/// first NAL unit. When that unit is an access unit delimiter, the parameter
/// sets go after it.
///
/// Encrypted bytes are given by `subsamples`: start codes inside them are
/// ignored, and the inserted bytes count as clear. Returns
/// [`AvcError::InvalidStream`] when no NAL unit can be read.
pub fn insert_param_sets_annexb(
    config: &AvcDecoderConfigurationRecord,
    buffer: &mut Vec<u8>,
    subsamples: &mut Vec<SubsampleEntry>,
) -> Result<(), AvcError> {
    let config_insert_offset = {
        let mut parser = H264Parser::new();
        parser.set_encrypted_stream(buffer.as_slice(), &parser_subsamples(subsamples));
        let nalu = parser
            .advance_to_next_nalu()
            .map_err(|_| AvcError::InvalidStream)?;
        if nalu.nal_unit_type == nal_unit_type::AUD {
            // Insert just after the AUD.
            let start = offset_within(buffer, nalu.data).ok_or(AvcError::InvalidStream)?;
            start + nalu.data.len()
        } else {
            0
        }
    };

    let mut param_sets = Vec::new();
    convert_config_to_annexb(config, &mut param_sets);

    if insert_param_sets_into_buffer(buffer, subsamples, &param_sets, config_insert_offset) {
        Ok(())
    } else {
        Err(AvcError::InvalidStream)
    }
}

/// Analyzes an Annex B frame to find out whether it is a key frame.
///
/// The parsing is lax to accept real streams. Out-of-order NAL units do not
/// stop the key frame check, but they make `is_conformant` false. The encrypted
/// ranges of `buffer` are given by `subsamples`. Start codes inside them are
/// ignored. Subsamples without encrypted bytes give the clear analysis.
///
/// `allow_bare_idr` says whether an IDR NAL unit alone makes a key frame. If
/// it is false, SPS and PPS must also be in the frame.
pub fn analyze_annexb(
    buffer: &[u8],
    subsamples: &[SubsampleEntry],
    allow_bare_idr: bool,
    features: &FeatureList,
) -> Result<AnalysisResult, AvcError> {
    let mut result = AnalysisResult {
        // Will change if needed before return.
        is_conformant: Some(false),
        ..AnalysisResult::default()
    };

    if buffer.is_empty() {
        result.is_conformant = Some(true);
        return Ok(result);
    }

    // Track whether SPS and PPS exist.
    let mut has_sps = false;
    let mut has_pps = false;

    let mut parser = H264Parser::new();
    parser.set_encrypted_stream(buffer, &parser_subsamples(subsamples));

    // The order of NAL units that the stream may use, from first to last.
    // The derived ordering follows the declaration order.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum NaluOrderState {
        AudAllowed,
        // VCL means NAL unit types 1 to 5.
        BeforeFirstVcl,
        AfterFirstVcl,
        EoStreamAllowed,
        NoMoreDataAllowed,
    }

    let mut order_state = NaluOrderState::AudAllowed;
    let mut last_nalu_type = nal_unit_type::UNSPECIFIED;
    let mut done = false;
    let mut had_unexpected_nalu = false;
    while !done {
        match parser.advance_to_next_nalu() {
            Ok(nalu) => {
                match nalu.nal_unit_type {
                    nal_unit_type::AUD => {
                        if order_state > NaluOrderState::AudAllowed {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::BeforeFirstVcl {
                            order_state = NaluOrderState::BeforeFirstVcl;
                        }
                    }

                    nal_unit_type::SEI_MESSAGE => {
                        if order_state > NaluOrderState::BeforeFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::BeforeFirstVcl {
                            order_state = NaluOrderState::BeforeFirstVcl;
                        }

                        if features.is_enabled(&PARSE_SEI_RECOVERY_POINTS) {
                            // A parse failure is not fatal, as in the C++.
                            if let Ok(messages) = parser.parse_sei() {
                                // SEI recovery points with a zero
                                // recovery_frame_cnt work as key frames.
                                // They do not set `is_keyframe`, since that
                                // flag decides whether parameter sets are
                                // inserted, which can break decoding of
                                // non-IDR frames.
                                let is_sei_recovery_point = messages.iter().any(|message| {
                                    matches!(
                                        message,
                                        H264SeiMessage::RecoveryPoint(recovery)
                                            if recovery.recovery_frame_cnt == 0
                                    )
                                });
                                if is_sei_recovery_point {
                                    result.is_sei_recovery_point = Some(true);
                                }
                            }
                        }
                    }

                    nal_unit_type::PREFIX
                    | nal_unit_type::SUBSET_SPS
                    | nal_unit_type::DPS
                    | nal_unit_type::RESERVED17
                    | nal_unit_type::RESERVED18 => {
                        if order_state > NaluOrderState::BeforeFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::BeforeFirstVcl {
                            order_state = NaluOrderState::BeforeFirstVcl;
                        }
                    }

                    nal_unit_type::PPS => {
                        if order_state > NaluOrderState::BeforeFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::BeforeFirstVcl {
                            order_state = NaluOrderState::BeforeFirstVcl;
                        }
                        has_pps = true;
                    }

                    nal_unit_type::SPS => {
                        if order_state > NaluOrderState::BeforeFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::BeforeFirstVcl {
                            order_state = NaluOrderState::BeforeFirstVcl;
                        }
                        has_sps = true;
                    }

                    nal_unit_type::SPS_EXT => {
                        if last_nalu_type != nal_unit_type::SPS {
                            had_unexpected_nalu = true;
                        }
                    }

                    nal_unit_type::NON_IDR_SLICE
                    | nal_unit_type::SLICE_DATA_A
                    | nal_unit_type::SLICE_DATA_B
                    | nal_unit_type::SLICE_DATA_C
                    | nal_unit_type::IDR_SLICE => {
                        if order_state > NaluOrderState::AfterFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if result.is_keyframe.is_none() {
                            result.is_keyframe = Some(
                                nalu.nal_unit_type == nal_unit_type::IDR_SLICE
                                    && (allow_bare_idr || (has_sps && has_pps)),
                            );
                        }
                        if order_state < NaluOrderState::AfterFirstVcl {
                            order_state = NaluOrderState::AfterFirstVcl;
                        }
                    }

                    nal_unit_type::CODED_SLICE_AUX => {
                        if order_state != NaluOrderState::AfterFirstVcl {
                            had_unexpected_nalu = true;
                        }
                    }

                    nal_unit_type::EOSEQ => {
                        if order_state != NaluOrderState::AfterFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::EoStreamAllowed {
                            order_state = NaluOrderState::EoStreamAllowed;
                        }
                    }

                    nal_unit_type::EOSTREAM => {
                        if order_state < NaluOrderState::AfterFirstVcl {
                            had_unexpected_nalu = true;
                        }
                        if order_state < NaluOrderState::NoMoreDataAllowed {
                            order_state = NaluOrderState::NoMoreDataAllowed;
                        }
                    }

                    // These are ignored, according to H.264 Annex B 7.4.2.7.
                    nal_unit_type::FILLER | nal_unit_type::UNSPECIFIED => {}

                    // The remaining types are 20 to 31.
                    _ => {
                        if (20..=31).contains(&nalu.nal_unit_type)
                            && order_state != NaluOrderState::AfterFirstVcl
                        {
                            had_unexpected_nalu = true;
                        }
                    }
                }
                last_nalu_type = nalu.nal_unit_type;
            }
            Err(H264Error::InvalidStream) => return Ok(result),
            // The C++ treats an unsupported stream as the end of the data.
            // Its `NOTREACHED()` falls through to the end-of-stream case.
            Err(H264Error::UnsupportedStream) | Err(H264Error::EndOfStream) => done = true,
        }
    }

    if result.is_keyframe.is_none() {
        return Ok(result);
    }

    result.is_conformant = Some(!had_unexpected_nalu);
    Ok(result)
}

/// Converts AVC NAL units for one stream, and adds the parameter sets to key
/// frames.
#[derive(Clone, Debug)]
pub struct AvcBitstreamConverter {
    avc_config: AvcDecoderConfigurationRecord,
    features: FeatureList,
}

impl AvcBitstreamConverter {
    /// Creates a converter for `avc_config`. The features are read once here.
    /// The C++ reads the global feature list at each call.
    pub fn new(avc_config: AvcDecoderConfigurationRecord, features: FeatureList) -> Self {
        Self {
            avc_config,
            features,
        }
    }

    /// Analyzes an Annex B frame. `subsamples` gives its encrypted ranges, as
    /// in [`analyze_annexb`].
    pub fn analyze(
        &self,
        frame_buf: &[u8],
        subsamples: &[SubsampleEntry],
    ) -> Result<AnalysisResult, AvcError> {
        // A bare IDR is enough unless the feature requires parameter sets in
        // the same frame.
        let allow_bare_idr = !self
            .features
            .is_enabled(&H264_IDR_KEYFRAME_REQUIRES_PARAMETER_SETS)
            || (!self.avc_config.sps_list.is_empty() && !self.avc_config.pps_list.is_empty());

        analyze_annexb(frame_buf, subsamples, allow_bare_idr, &self.features)
    }
}

impl BitstreamConverter for AvcBitstreamConverter {
    fn convert_and_analyze_frame(
        &self,
        frame_buf: &mut Vec<u8>,
        is_keyframe: bool,
        subsamples: &mut Vec<SubsampleEntry>,
        analysis_result: &mut AnalysisResult,
    ) -> bool {
        // Convert the AVC NAL unit length fields to Annex B headers, as the
        // decoding libraries expect. The conversion can grow the buffer, so
        // the clear byte counts are adjusted for the encrypted subsamples.
        if !convert_frame_to_annexb(
            self.avc_config.length_size,
            VideoCodec::H264,
            frame_buf,
            subsamples,
            &self.features,
        ) {
            return false;
        }

        // `is_keyframe` may be wrong, so analyze the frame. `is_keyframe` is
        // used only when the analysis is inconclusive.
        let Ok(analysis) = self.analyze(frame_buf, subsamples) else {
            return false;
        };
        *analysis_result = analysis;

        // See https://crbug.com/451536366.
        let encrypted = !subsamples.is_empty();
        let inject_for_sei_recovery_point = analysis_result.is_sei_recovery_point.unwrap_or(false)
            && !encrypted
            && self
                .features
                .is_enabled(&MEDIA_SOURCE_SEI_RECOVERY_POINT_KEYFRAME);
        if analysis_result.is_keyframe.unwrap_or(is_keyframe) || inject_for_sei_recovery_point {
            // Insert the SPS and PPS for key frames and SEI recovery point
            // frames. A recovery point needs them so a hardware decoder can
            // start after a seek, although it is not an IDR frame.
            if insert_param_sets_annexb(&self.avc_config, frame_buf, subsamples).is_err() {
                return false;
            }
        }

        true
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use media_formats_mp4_1::bitstream_converter::BitstreamConverter;

    const NALU1: [u8; 3] = [0x01, 0x02, 0x03];
    const NALU2: [u8; 4] = [0x04, 0x05, 0x06, 0x07];
    const EXPECTED: [u8; 15] = [0, 0, 0, 1, 1, 2, 3, 0, 0, 0, 1, 4, 5, 6, 7];
    // A 6-byte NAL unit with the unspecified nal_unit_type 31 (0x1F).
    const NALU_TYPE31: [u8; 6] = [0x1F, 0x01, 0xC6, 0x82, 0x89, 0xFA];
    const EXPECTED_PARAM_SETS: [u8; 19] = [
        0, 0, 0, 1, 0x67, 0x12, 0, 0, 0, 1, 0x67, 0x34, 0, 0, 0, 1, 0x68, 0x56, 0x78,
    ];

    /// The NAL unit name for each type, as the C++ `NALUTypeToString` gives.
    fn nalu_name(nal_unit_type: u8) -> &'static str {
        match nal_unit_type {
            1 => "P",
            2 => "SDA",
            3 => "SDB",
            4 => "SDC",
            5 => "I",
            6 => "SEI",
            7 => "SPS",
            13 => "SPSExt",
            8 => "PPS",
            9 => "AUD",
            10 => "EOSeq",
            11 => "EOStr",
            12 => "FILL",
            14 => "Prefix",
            15 => "SubsetSPS",
            16 => "DPS",
            _ => "UnsupportedType",
        }
    }

    /// The NAL unit type for a name, as the C++ test helper gives.
    fn nalu_type_for_name(name: &str) -> u8 {
        match name {
            "P" => 1,
            "I" => 5,
            "SDA" => 2,
            "SDB" => 3,
            "SDC" => 4,
            "SEI" => 6,
            "SPS" => 7,
            "SPSExt" => 13,
            "PPS" => 8,
            "AUD" => 9,
            "EOSeq" => 10,
            "EOStr" => 11,
            "FILL" => 12,
            "Prefix" => 14,
            "SubsetSPS" => 15,
            "DPS" => 16,
            other => panic!("unexpected NAL unit name {other}"),
        }
    }

    /// Builds an Annex B stream from NAL unit names, as the C++ helper does
    /// without subsamples. Names are split on spaces and commas.
    fn avc_string_to_annexb(names: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        for name in names.split([' ', ',']).filter(|name| !name.is_empty()) {
            buf.extend_from_slice(&[0, 0, 0, 1]);
            buf.push(nalu_type_for_name(name));
            // Junk payload, as in the C++ helper.
            buf.extend_from_slice(&[0x32, 0x12, 0x67]);
        }
        buf
    }

    /// Builds an Annex B stream from NAL unit names, as the C++ `AvcStringToAnnexB`
    /// does with subsamples. Each space-separated spec is one subsample: its
    /// comma-separated NAL units are clear, and an encrypted "SPS" NAL unit
    /// follows them. Returns the buffer and its subsamples.
    fn avc_string_to_annexb_with_subsamples(names: &str) -> (Vec<u8>, Vec<SubsampleEntry>) {
        let mut buf = Vec::new();
        let mut subsamples = Vec::new();
        for spec in names.split(' ').filter(|spec| !spec.is_empty()) {
            let start = buf.len();
            for name in spec.split(',').filter(|name| !name.is_empty()) {
                buf.extend_from_slice(&[0, 0, 0, 1]);
                buf.push(nalu_type_for_name(name));
                // Junk payload, as in the C++ helper.
                buf.extend_from_slice(&[0x32, 0x12, 0x67]);
            }
            let clear_bytes = buf.len() - start;
            // An encrypted SPS: a start code and the SPS type, which is
            // skipped as encrypted.
            buf.extend_from_slice(&[0, 0, 0, 1, nalu_type_for_name("SPS")]);
            let cypher_bytes = buf.len() - start - clear_bytes;
            subsamples.push(SubsampleEntry::new(clear_bytes as u32, cypher_bytes as u32));
        }
        (buf, subsamples)
    }

    /// The NAL unit names of an Annex B stream, as the C++ `AnnexBToString`
    /// gives them: names in one subsample are joined with commas, and names in
    /// different subsamples with spaces.
    fn annexb_to_string_with_subsamples(buf: &[u8], subsamples: &[SubsampleEntry]) -> String {
        let mut parser = H264Parser::new();
        parser.set_encrypted_stream(buf, &parser_subsamples(subsamples));
        let mut out = String::new();
        let mut current_subsample_index = 0;
        let mut first = true;
        while let Ok(nalu) = parser.advance_to_next_nalu() {
            let offset = offset_within(buf, nalu.data).expect("NAL unit inside the buffer");
            let subsample_index = find_subsample_index(subsamples, offset).expect("in range");
            if first {
                assert_eq!(subsample_index, current_subsample_index);
                first = false;
            } else {
                out.push(if subsample_index == current_subsample_index {
                    ','
                } else {
                    ' '
                });
            }
            out.push_str(nalu_name(nalu.nal_unit_type));
            current_subsample_index = subsample_index;
        }
        out
    }

    /// The NAL unit names of a clear Annex B stream, joined with commas.
    fn annexb_to_string(buf: &[u8]) -> String {
        annexb_to_string_with_subsamples(buf, &[])
    }

    fn write_length(length_size: usize, length: usize, buf: &mut Vec<u8>) {
        for _ in 1..length_size {
            buf.push(0);
        }
        buf.push(length as u8);
    }

    fn make_input_for_length(length_size: usize) -> Vec<u8> {
        let mut buf = Vec::new();
        write_length(length_size, NALU1.len(), &mut buf);
        buf.extend_from_slice(&NALU1);
        write_length(length_size, NALU2.len(), &mut buf);
        buf.extend_from_slice(&NALU2);
        buf
    }

    /// Like `make_input_for_length`, with a type-31 NAL unit in front.
    fn make_input_with_nalu_type31(length_size: usize) -> Vec<u8> {
        let rest = make_input_for_length(length_size);
        let mut buf = Vec::new();
        write_length(length_size, NALU_TYPE31.len(), &mut buf);
        buf.extend_from_slice(&NALU_TYPE31);
        buf.extend_from_slice(&rest);
        buf
    }

    fn features_with(feature: &Feature, enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(feature, enabled);
        features
    }

    fn subsample_total(subsamples: &[SubsampleEntry]) -> usize {
        subsamples
            .iter()
            .map(|s| s.clear_bytes as usize + s.cypher_bytes as usize)
            .sum()
    }

    /// The C++ `VerifySubsamplesMatchSize`.
    fn verify_subsamples_match_size(subsamples: &[SubsampleEntry], size: usize) -> bool {
        subsample_total(subsamples) == size
    }

    fn analyze(buf: &[u8], subsamples: &[SubsampleEntry]) -> AnalysisResult {
        analyze_annexb(buf, subsamples, true, &FeatureList::default()).expect("analysis")
    }

    fn assert_analysis(
        actual: &AnalysisResult,
        is_conformant: Option<bool>,
        is_keyframe: Option<bool>,
    ) {
        assert_eq!(actual.is_conformant, is_conformant);
        assert_eq!(actual.is_keyframe, is_keyframe);
    }

    fn avc_config_with_sps_pps() -> AvcDecoderConfigurationRecord {
        AvcDecoderConfigurationRecord {
            length_size: 4,
            sps_list: vec![vec![0x67, 0x12]],
            pps_list: vec![vec![0x68, 0x56, 0x78]],
        }
    }

    /// The conformance and keyframe values of the parse, as the parse
    /// tests check them, with the frame converted at `length_size`.
    fn parse_correctly(length_size: usize) {
        let mut buf = make_input_for_length(length_size);
        let mut subsamples = Vec::new();
        assert!(convert_frame_to_annexb(
            length_size,
            VideoCodec::H264,
            &mut buf,
            &mut subsamples,
            &FeatureList::default(),
        ));

        let result = analyze(&buf, &subsamples);
        assert_analysis(&result, Some(true), Some(false));

        assert_eq!(buf.len(), EXPECTED.len());
        assert_eq!(buf, EXPECTED);
        assert_eq!(annexb_to_string(&buf), "P,SDC");
    }

    #[test]
    fn parse_correctly_all_length_sizes() {
        for length_size in [1, 2, 4] {
            parse_correctly(length_size);
        }
    }

    #[test]
    fn nalu_size_too_large() {
        for length_size in [1, 2, 4] {
            // Intentionally write a NAL unit size larger than the buffer.
            let mut buf = Vec::new();
            write_length(length_size, 10 * NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            assert!(!convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &FeatureList::default(),
            ));
        }
    }

    #[test]
    fn nalu_size_is_zero() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            write_length(length_size, 0, &mut buf);
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            write_length(length_size, 0, &mut buf);
            write_length(length_size, NALU2.len(), &mut buf);
            buf.extend_from_slice(&NALU2);
            assert!(!convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &FeatureList::default(),
            ));
        }
    }

    #[test]
    fn subsample_sizes_updated_after_annexb_conversion() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            let mut subsamples = Vec::new();

            // The first subsample has one NAL unit.
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            subsamples.push(SubsampleEntry::new((length_size + NALU1.len()) as u32, 0));

            // The second subsample has two NAL units.
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            write_length(length_size, NALU2.len(), &mut buf);
            buf.extend_from_slice(&NALU2);
            subsamples.push(SubsampleEntry::new(
                (2 * length_size + NALU1.len() + NALU2.len()) as u32,
                0,
            ));

            // The third subsample has one 1-byte NAL unit.
            write_length(length_size, 1, &mut buf);
            buf.push(12); // Filler data.
            subsamples.push(SubsampleEntry::new((length_size + 1) as u32, 0));

            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut subsamples,
                &FeatureList::default(),
            ));
            assert_eq!(subsamples.len(), 3);
            assert_eq!(
                subsamples[0],
                SubsampleEntry::new((4 + NALU1.len()) as u32, 0)
            );
            assert_eq!(
                subsamples[1],
                SubsampleEntry::new((8 + NALU1.len() + NALU2.len()) as u32, 0)
            );
            assert_eq!(subsamples[2], SubsampleEntry::new(4 + 1, 0));
            assert!(verify_subsamples_match_size(&subsamples, buf.len()));
        }
    }

    #[test]
    fn convert_frame_to_annexb_clear_dummy_nalu_with_subsamples() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            let mut subsamples = Vec::new();

            // Subsample 0: NALU1 (clear).
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            subsamples.push(SubsampleEntry::new((length_size + NALU1.len()) as u32, 0));

            // Subsample 1: a clear dummy NAL unit (0x00), then NALU2 (clear).
            write_length(length_size, 1, &mut buf);
            buf.push(0x00);
            write_length(length_size, NALU2.len(), &mut buf);
            buf.extend_from_slice(&NALU2);
            subsamples.push(SubsampleEntry::new(
                (2 * length_size + 1 + NALU2.len()) as u32,
                0,
            ));

            // Subsample 2: only a clear dummy NAL unit (0x00).
            write_length(length_size, 1, &mut buf);
            buf.push(0x00);
            subsamples.push(SubsampleEntry::new((length_size + 1) as u32, 0));

            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut subsamples,
                &FeatureList::default(),
            ));

            // The dummy NAL units are gone from the output.
            assert_eq!(buf, EXPECTED);

            // The clear byte counts drop for the removed dummy NAL units.
            assert_eq!(subsamples.len(), 3);
            assert_eq!(
                subsamples[0],
                SubsampleEntry::new((4 + NALU1.len()) as u32, 0)
            );
            assert_eq!(
                subsamples[1],
                SubsampleEntry::new((4 + NALU2.len()) as u32, 0)
            );
            assert_eq!(subsamples[2], SubsampleEntry::new(0, 0));
            assert!(verify_subsamples_match_size(&subsamples, buf.len()));
        }
    }

    #[test]
    fn convert_frame_to_annexb_cypher_overlapping_dummy_nalu_preserved() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            let mut subsamples = Vec::new();

            // Subsample 0: NALU1 (clear).
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            subsamples.push(SubsampleEntry::new((length_size + NALU1.len()) as u32, 0));

            // Subsample 1: a 1-byte NAL unit with 0x00, where the length
            // prefix is clear and the payload byte is encrypted.
            write_length(length_size, 1, &mut buf);
            buf.push(0x00);
            subsamples.push(SubsampleEntry::new(length_size as u32, 1));

            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut subsamples,
                &FeatureList::default(),
            ));

            // The dummy NAL unit over the encrypted byte is kept.
            assert_eq!(buf.len(), (4 + NALU1.len()) + (4 + 1));
            assert_eq!(buf.last(), Some(&0x00));
            assert_eq!(subsamples.len(), 2);
            assert_eq!(
                subsamples[0],
                SubsampleEntry::new((4 + NALU1.len()) as u32, 0)
            );
            assert_eq!(subsamples[1], SubsampleEntry::new(4, 1));
            assert!(verify_subsamples_match_size(&subsamples, buf.len()));
        }
    }

    #[test]
    fn all_dummy_nalus_rejected() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            write_length(length_size, 1, &mut buf);
            buf.push(0x00);
            assert!(!convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &FeatureList::default(),
            ));
        }
    }

    #[test]
    fn convert_frame_to_annexb_skips_unspecified_nalu_type31() {
        let features = features_with(&H264_SKIP_UNSPECIFIED_NALUS, true);
        for length_size in [1, 2, 4] {
            let mut buf = make_input_with_nalu_type31(length_size);
            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &features,
            ));
            assert_eq!(buf, EXPECTED);
        }
    }

    #[test]
    fn convert_frame_to_annexb_keeps_nalu_type31_if_disabled() {
        let features = features_with(&H264_SKIP_UNSPECIFIED_NALUS, false);
        for length_size in [1, 2, 4] {
            let mut buf = make_input_with_nalu_type31(length_size);
            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &features,
            ));
            let mut expected = vec![0, 0, 0, 1];
            expected.extend_from_slice(&NALU_TYPE31);
            expected.extend_from_slice(&EXPECTED);
            assert_eq!(buf, expected);
        }
    }

    #[test]
    fn convert_frame_to_annexb_clear_nalu_type31_with_subsamples() {
        let features = features_with(&H264_SKIP_UNSPECIFIED_NALUS, true);
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            let mut subsamples = Vec::new();

            // Subsample 0: a type-31 NAL unit, then NALU1, all clear.
            write_length(length_size, NALU_TYPE31.len(), &mut buf);
            buf.extend_from_slice(&NALU_TYPE31);
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            subsamples.push(SubsampleEntry::new(
                (2 * length_size + NALU_TYPE31.len() + NALU1.len()) as u32,
                0,
            ));

            // Subsample 1: NALU2 with a clear length prefix and an encrypted
            // payload.
            write_length(length_size, NALU2.len(), &mut buf);
            buf.extend_from_slice(&NALU2);
            subsamples.push(SubsampleEntry::new(length_size as u32, NALU2.len() as u32));

            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut subsamples,
                &features,
            ));

            // The type-31 NAL unit is removed. The encrypted payload is
            // untouched.
            assert_eq!(buf, EXPECTED);
            assert_eq!(subsamples.len(), 2);
            assert_eq!(
                subsamples[0],
                SubsampleEntry::new((4 + NALU1.len()) as u32, 0)
            );
            assert_eq!(subsamples[1], SubsampleEntry::new(4, NALU2.len() as u32));
            assert!(verify_subsamples_match_size(&subsamples, buf.len()));
        }
    }

    #[test]
    fn convert_frame_to_annexb_cypher_overlapping_nalu_type31_preserved() {
        let features = features_with(&H264_SKIP_UNSPECIFIED_NALUS, true);
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            let mut subsamples = Vec::new();

            // Subsample 0: NALU1 (clear).
            write_length(length_size, NALU1.len(), &mut buf);
            buf.extend_from_slice(&NALU1);
            subsamples.push(SubsampleEntry::new((length_size + NALU1.len()) as u32, 0));

            // Subsample 1: a type-31 NAL unit, where the length prefix and the
            // header byte are clear and the other payload bytes are encrypted.
            write_length(length_size, NALU_TYPE31.len(), &mut buf);
            buf.extend_from_slice(&NALU_TYPE31);
            subsamples.push(SubsampleEntry::new(
                (length_size + 1) as u32,
                (NALU_TYPE31.len() - 1) as u32,
            ));

            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut subsamples,
                &features,
            ));

            assert_eq!(buf.len(), (4 + NALU1.len()) + (4 + NALU_TYPE31.len()));
            assert_eq!(subsamples.len(), 2);
            assert_eq!(
                subsamples[0],
                SubsampleEntry::new((4 + NALU1.len()) as u32, 0)
            );
            assert_eq!(
                subsamples[1],
                SubsampleEntry::new(4 + 1, (NALU_TYPE31.len() - 1) as u32)
            );
            assert!(verify_subsamples_match_size(&subsamples, buf.len()));
        }
    }

    #[test]
    fn all_nalu_type31_rejected() {
        let features = features_with(&H264_SKIP_UNSPECIFIED_NALUS, true);
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            write_length(length_size, NALU_TYPE31.len(), &mut buf);
            buf.extend_from_slice(&NALU_TYPE31);
            assert!(!convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &features,
            ));
        }
    }

    #[test]
    fn parse_partial() {
        for length_size in [1, 2, 4] {
            let mut buf = make_input_for_length(length_size);
            buf.pop();
            assert!(!convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &FeatureList::default(),
            ));
            // A buffer that ends in the middle of a NAL length cannot happen
            // for a length size of one, so that case is skipped.
            if length_size != 1 {
                let mut buf = make_input_for_length(length_size);
                let new_len = buf.len() - (NALU2.len() + 1);
                buf.truncate(new_len);
                assert!(!convert_frame_to_annexb(
                    length_size,
                    VideoCodec::H264,
                    &mut buf,
                    &mut Vec::new(),
                    &FeatureList::default(),
                ));
            }
        }
    }

    #[test]
    fn parse_empty() {
        for length_size in [1, 2, 4] {
            let mut buf = Vec::new();
            assert!(convert_frame_to_annexb(
                length_size,
                VideoCodec::H264,
                &mut buf,
                &mut Vec::new(),
                &FeatureList::default(),
            ));
            assert!(buf.is_empty());
        }
    }

    #[test]
    fn analyze_sei() {
        let stream: [u8; 18] = [
            // First NAL unit start code.
            0x00, 0x00, 0x00, 0x01, // NAL unit type = 6 (SEI).
            0x06, // SEI payload type = 6 (recovery_point).
            0x06, // SEI payload size = 1.
            0x01, // SEI payload.
            0x84, // RBSP trailing bits.
            0x80, // Second NAL unit start code.
            0x00, 0x00, 0x00, 0x01, // NAL unit type = 6 (SEI).
            0x06, // SEI payload type = 1 (pic_timing).
            0x01, // SEI payload size = 1.
            0x01, // SEI payload.
            0x04, // RBSP trailing bits.
            0x80,
        ];
        let result = analyze(&stream, &[]);
        // The C++ checks `is_conformant` with `EXPECT_TRUE`, which only
        // checks that a value is present. The value is pinned here as well.
        assert!(result.is_conformant.is_some());
        assert_eq!(result.is_conformant, Some(false));
        assert_eq!(result.is_keyframe, None);
        assert_eq!(result.is_sei_recovery_point, Some(true));
    }

    #[test]
    fn analyze_sei_corruption_non_fatal() {
        let stream: [u8; 9] = [
            // First NAL unit start code.
            0x00, 0x00, 0x00, 0x01, // NAL unit type = 6 (SEI).
            0x06, // SEI payload type = 6 (recovery_point).
            0x06, // SEI payload size = 255, to trigger an error.
            0xFF, // SEI payload.
            0x84, // RBSP trailing bits.
            0x80,
        ];
        let result = analyze(&stream, &[]);
        assert!(result.is_conformant.is_some());
        assert_eq!(result.is_conformant, Some(false));
        assert_eq!(result.is_keyframe, None);
        assert_eq!(result.is_sei_recovery_point, None);
    }

    #[test]
    fn convert_config_to_annexb_test() {
        let config = AvcDecoderConfigurationRecord {
            length_size: 4,
            sps_list: vec![vec![0x67, 0x12], vec![0x67, 0x34]],
            pps_list: vec![vec![0x68, 0x56, 0x78]],
        };
        let mut buf = Vec::new();
        assert!(convert_config_to_annexb(&config, &mut buf));
        assert_eq!(buf, EXPECTED_PARAM_SETS);
        assert_eq!(annexb_to_string(&buf), "SPS,SPS,PPS");
    }

    #[test]
    fn string_conversion_functions() {
        let names = "AUD SPS SPSExt SPS PPS SEI SEI Prefix I P FILL EOSeq EOStr";
        let (buf, subsamples) = avc_string_to_annexb_with_subsamples(names);
        assert_analysis(&analyze(&buf, &subsamples), Some(true), Some(true));
        assert_eq!(annexb_to_string_with_subsamples(&buf, &subsamples), names);
    }

    #[test]
    fn reserved_nal_units_ignored() {
        let (mut buf, subsamples) = avc_string_to_annexb_with_subsamples("FILL I EOStr");
        // Change the FILL NAL unit type to a reserved type.
        buf[4] = 25;
        assert_analysis(&analyze(&buf, &subsamples), Some(false), Some(true));
    }

    #[test]
    fn valid_annexb_constructs() {
        // (names, is_keyframe, allow_bare_idr)
        let test_cases: [(&str, bool, bool); 24] = [
            ("I", true, true),
            ("I I I I", true, true),
            ("AUD I", true, true),
            ("AUD SPS PPS I", true, true),
            ("I EOSeq", true, true),
            ("I EOSeq EOStr", true, true),
            ("I EOStr", true, true),
            ("P", false, true),
            ("P P P P", false, true),
            ("AUD SPS PPS P", false, true),
            ("SEI SEI I", true, true),
            ("SEI SEI Prefix I", true, true),
            ("SPS SPSExt SPS PPS I P", true, true),
            ("Prefix SEI I", true, true),
            ("AUD,I", true, true),
            ("AUD,SEI I", true, true),
            ("AUD,SEI,SPS,PPS,I", true, true),
            // A non-IDR slice before the IDR slice means no keyframe.
            ("SDA SDB SDC", false, true),
            ("P I", false, true),
            ("SDA I", false, true),
            ("SDB I", false, true),
            ("SDC I", false, true),
            // Parameter sets that are not in the config must appear in-band.
            ("I", false, false),
            ("SPS PPS I", true, false),
        ];

        for (names, is_keyframe, allow_bare_idr) in test_cases {
            let buf = avc_string_to_annexb(names);
            let result = analyze_annexb(&buf, &[], allow_bare_idr, &FeatureList::default())
                .expect("analysis");
            assert_eq!(result.is_conformant, Some(true), "'{names}'");
            assert_eq!(result.is_keyframe, Some(is_keyframe), "'{names}'");
        }
    }

    #[test]
    fn empty_buffer() {
        let result = analyze(&[], &[]);
        assert_eq!(result.is_conformant, Some(true));
        assert_eq!(result.is_keyframe, None);
    }

    #[test]
    fn invalid_annexb_constructs() {
        // (names, is_keyframe). For these cases, the C++ expects
        // is_conformant to be false.
        let test_cases: [(&str, Option<bool>); 13] = [
            // Conformance is found to fail before any IDR or non-IDR slice, so
            // the keyframe result is not determined.
            ("AUD", None),
            ("AUD,SEI", None),
            ("SPS PPS", None),
            // Parameter sets must come after the AUD.
            ("SPS PPS AUD I", Some(true)),
            // SPS must come before SPSExt.
            ("SPSExt SPS P", Some(false)),
            // SPSExt must follow an SPS.
            ("SPS PPS SPSExt P", Some(false)),
            // EOSeq and EOStr must come after a VCL.
            ("EOSeq", None),
            ("EOStr", None),
            // EOSeq must come before EOStr.
            ("I EOStr EOSeq", Some(true)),
            // Reserved 14 to 18 must come before the first VCL.
            ("I Prefix", Some(true)),
            // SEI must come before the first VCL.
            ("I SEI", Some(true)),
            // AUD must be the first NAL unit.
            ("SEI AUD I", Some(true)),
            // SPS after the first VCL starts a new access unit.
            ("P SPS P", Some(false)),
        ];

        for (names, is_keyframe) in test_cases {
            let buf = avc_string_to_annexb(names);
            let result = analyze(&buf, &[]);
            assert_eq!(result.is_conformant, Some(false), "'{names}'");
            assert_eq!(result.is_keyframe, is_keyframe, "'{names}'");
        }
    }

    #[test]
    fn insert_param_sets_annexb_names() {
        // The C++ test also checks the subsample-separated output. Here the
        // NAL unit order is checked, with commas, since the buffer has no
        // subsamples.
        let config = AvcDecoderConfigurationRecord {
            length_size: 4,
            sps_list: vec![vec![0x67, 0x12], vec![0x67, 0x34]],
            pps_list: vec![vec![0x68, 0x56, 0x78]],
        };
        let test_cases = [
            ("I", "SPS,SPS,PPS,I"),
            ("AUD I", "AUD SPS,SPS,PPS,I"),
            // Cases where param sets in `config` are placed before the
            // existing ones.
            ("SPS,PPS,I", "SPS,SPS,PPS,SPS,PPS,I"),
            ("AUD,SPS,PPS,I", "AUD,SPS,SPS,PPS,SPS,PPS,I"),
            // One or more NAL units might follow the AUD in the first
            // subsample. The param sets go right after the AUD.
            ("AUD,SEI I", "AUD,SPS,SPS,PPS,SEI I"),
        ];
        for (input, expected) in test_cases {
            let (mut buf, mut subsamples) = avc_string_to_annexb_with_subsamples(input);
            assert_eq!(
                insert_param_sets_annexb(&config, &mut buf, &mut subsamples),
                Ok(()),
                "'{input}'"
            );
            assert_analysis(&analyze(&buf, &subsamples), Some(true), Some(true));
            assert_eq!(
                annexb_to_string_with_subsamples(&buf, &subsamples),
                expected,
                "'{input}'"
            );
        }
    }

    #[test]
    fn insert_param_sets_for_recovery_point_frame() {
        let config = avc_config_with_sps_pps();
        // An SEI recovery point, then a non-IDR slice.
        let mut buf = vec![
            0x00, 0x00, 0x00, 0x01, 0x06, 0x06, 0x01, 0x84, 0x80, 0x00, 0x00, 0x00, 0x01, 0x01,
            0x32, 0x12,
        ];
        let mut subsamples = Vec::new();

        let analysis = analyze(&buf, &subsamples);
        assert!(analysis.is_sei_recovery_point.unwrap_or(false));
        assert!(!analysis.is_keyframe.unwrap_or(true));

        assert_eq!(
            insert_param_sets_annexb(&config, &mut buf, &mut subsamples),
            Ok(())
        );
        let names = annexb_to_string(&buf);
        assert!(names.contains("SPS"), "{names}");
        assert!(names.contains("PPS"), "{names}");
    }

    #[test]
    fn regular_non_idr_not_recovery_point() {
        let stream = [0x00, 0x00, 0x00, 0x01, 0x01, 0x32, 0x12];
        let result = analyze(&stream, &[]);
        assert_eq!(result.is_conformant, Some(true));
        assert_eq!(result.is_keyframe, Some(false));
        assert_eq!(result.is_sei_recovery_point, None);
    }

    #[test]
    fn insert_param_sets_annexb_subsample_without_cypher_bytes_is_clear() {
        // A subsample list with no encrypted bytes takes the clear path, as
        // the C++ does: the param sets go before the IDR NAL unit and count
        // as clear bytes of the first subsample.
        let config = AvcDecoderConfigurationRecord {
            length_size: 4,
            sps_list: vec![vec![0x67, 0x12], vec![0x67, 0x34]],
            pps_list: vec![vec![0x68, 0x56, 0x78]],
        };
        let mut buf = avc_string_to_annexb("I");
        let mut subsamples = vec![SubsampleEntry::new(4, 0)];
        assert_eq!(
            insert_param_sets_annexb(&config, &mut buf, &mut subsamples),
            Ok(())
        );
        assert_eq!(subsamples, [SubsampleEntry::new(4 + 19, 0)]);
        assert_eq!(buf.len(), 19 + 8);
        assert_eq!(&buf[..19], &EXPECTED_PARAM_SETS[..]);
        assert_eq!(
            analyze_annexb(&buf, &subsamples, true, &FeatureList::default())
                .expect("analysis")
                .is_keyframe,
            Some(true)
        );
    }

    #[test]
    fn insert_param_sets_annexb_encrypted_subsample_names() {
        // Encrypted content: the trailing encrypted SPS of each subsample
        // is skipped, so only the clear NAL units are read.
        let config = avc_config_with_sps_pps();
        let (mut buf, mut subsamples) = avc_string_to_annexb_with_subsamples("AUD I");
        assert_eq!(
            insert_param_sets_annexb(&config, &mut buf, &mut subsamples),
            Ok(())
        );
        assert_eq!(
            annexb_to_string_with_subsamples(&buf, &subsamples),
            "AUD SPS,PPS,I"
        );
    }

    /// Length-prefixed frame (length size 4) with an SEI recovery point, then
    /// a non-IDR slice.
    fn length_prefixed_sei_recovery_frame() -> Vec<u8> {
        vec![
            0x00, 0x00, 0x00, 0x05, 0x06, 0x06, 0x01, 0x84, 0x80, 0x00, 0x00, 0x00, 0x03, 0x01,
            0x32, 0x12,
        ]
    }

    /// Length-prefixed non-IDR frame without a recovery point.
    fn length_prefixed_non_idr_frame() -> Vec<u8> {
        vec![0x00, 0x00, 0x00, 0x03, 0x01, 0x32, 0x12]
    }

    fn converter(features: FeatureList) -> AvcBitstreamConverter {
        AvcBitstreamConverter::new(avc_config_with_sps_pps(), features)
    }

    #[test]
    fn convert_and_analyze_frame_injects_param_sets_for_sei_recovery_in_clear_content() {
        let converter = converter(FeatureList::default());
        let mut buf = length_prefixed_sei_recovery_frame();
        let mut subsamples = Vec::new();
        let mut analysis = AnalysisResult::default();

        assert!(converter.convert_and_analyze_frame(
            &mut buf,
            false,
            &mut subsamples,
            &mut analysis
        ));
        assert!(analysis.is_sei_recovery_point.unwrap_or(false));

        let names = annexb_to_string(&buf);
        assert!(names.contains("SPS"), "{names}");
        assert!(names.contains("PPS"), "{names}");
    }

    #[test]
    fn convert_and_analyze_frame_skips_param_sets_for_sei_recovery_in_encrypted_content() {
        // Encrypted content: an SEI recovery point frame gets no parameter
        // sets. See https://crbug.com/451536366.
        let converter = converter(FeatureList::default());
        let mut buf = length_prefixed_sei_recovery_frame();
        // Entries align with the NAL unit boundaries, so the clear headers can
        // be parsed.
        let mut subsamples = vec![SubsampleEntry::new(5, 4), SubsampleEntry::new(5, 2)];
        let mut analysis = AnalysisResult::default();

        assert!(converter.convert_and_analyze_frame(
            &mut buf,
            false,
            &mut subsamples,
            &mut analysis
        ));
        assert!(analysis.is_sei_recovery_point.unwrap_or(false));
        assert_eq!(
            subsamples,
            [SubsampleEntry::new(5, 4), SubsampleEntry::new(5, 2)]
        );

        let names = annexb_to_string_with_subsamples(&buf, &subsamples);
        assert!(!names.contains("SPS"), "{names}");
        assert!(!names.contains("PPS"), "{names}");
    }

    #[test]
    fn convert_and_analyze_frame_skips_param_sets_for_regular_non_idr_frame() {
        let converter = converter(FeatureList::default());
        let mut buf = length_prefixed_non_idr_frame();
        let mut subsamples = Vec::new();
        let mut analysis = AnalysisResult::default();

        assert!(converter.convert_and_analyze_frame(
            &mut buf,
            false,
            &mut subsamples,
            &mut analysis
        ));
        assert!(!analysis.is_sei_recovery_point.unwrap_or(false));

        let names = annexb_to_string(&buf);
        assert!(!names.contains("SPS"), "{names}");
        assert!(!names.contains("PPS"), "{names}");
    }

    #[test]
    fn convert_and_analyze_frame_skips_param_sets_for_sei_recovery_when_flag_disabled() {
        let features = features_with(&MEDIA_SOURCE_SEI_RECOVERY_POINT_KEYFRAME, false);
        let converter = converter(features);
        let mut buf = length_prefixed_sei_recovery_frame();
        let mut subsamples = Vec::new();
        let mut analysis = AnalysisResult::default();

        assert!(converter.convert_and_analyze_frame(
            &mut buf,
            false,
            &mut subsamples,
            &mut analysis
        ));
        assert!(analysis.is_sei_recovery_point.unwrap_or(false));

        let names = annexb_to_string(&buf);
        assert!(!names.contains("SPS"), "{names}");
        assert!(!names.contains("PPS"), "{names}");
    }

    #[test]
    fn analysis_result_clone_copies_two_fields() {
        let original = AnalysisResult {
            is_conformant: Some(true),
            is_keyframe: Some(true),
            is_sei_recovery_point: Some(true),
        };
        let copy = original.clone();
        assert_eq!(copy.is_conformant, Some(true));
        assert_eq!(copy.is_keyframe, Some(true));
        assert_eq!(copy.is_sei_recovery_point, None);
    }

    #[test]
    fn find_subsample_index_walks_cumulative_sizes() {
        let subsamples = [SubsampleEntry::new(3, 2), SubsampleEntry::new(4, 0)];
        assert_eq!(find_subsample_index(&subsamples, 0), Some(0));
        assert_eq!(find_subsample_index(&subsamples, 4), Some(0));
        assert_eq!(find_subsample_index(&subsamples, 5), Some(1));
        assert_eq!(find_subsample_index(&subsamples, 8), Some(1));
        assert_eq!(find_subsample_index(&subsamples, 9), None);
        assert_eq!(find_subsample_index(&[], 100), Some(0));
    }
}
