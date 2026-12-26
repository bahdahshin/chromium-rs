// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/temporal_scalability_id_extractor.{h,cc}`: assigns a
//! temporal layer id to each encoded frame, from the bitstream if it has one,
//! and from the layer pattern otherwise.
//!
//! Differences from the C++ code, which are also listed in the crate
//! documentation:
//!
//! - VP9 chunks are rejected. The C++ `ParseVP9` keeps the VP9 parser, with its
//!   reference slots, across chunks. `vp9_parser::Vp9Parser` borrows its stream
//!   for its lifetime and has no way to set its state, so it cannot be kept in
//!   this struct.
//! - AV1 chunks are parsed through [`Av1ChunkDecoder`], which the caller
//!   implements over libgav1. Without one, AV1 chunks are rejected.
//! - The H.265 path is compiled in only when `BUILD_ENABLE_PLATFORM_HEVC` is
//!   set. The H.265 and H.264 parsers are created for each chunk. The C++ code
//!   keeps them, but they keep no state across chunks that this code reads.
//! - The feature `kExtendedVideoBitstreamValidation` is read from the
//!   `FeatureList` given to [`TemporalScalabilityIdExtractor::new`].

use chromium_base::feature::FeatureList;
use h264_parser::types::nal_unit_type;
use h264_parser::{H264Error, H264Parser};
use media_base_s3::eme_constants::BUILD_ENABLE_PLATFORM_HEVC;
use media_base_s3::video_codecs::VideoCodec;

use crate::av1_svc_utils::{Av1ObuHeader, Av1SequenceHeader, Av1StatusCode};
use crate::h265_nalu_parser::{H265Nalu, H265NaluParser, H265NaluResult};

/// Describes a slot of the reference frame buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReferenceBufferSlot {
    pub frame_id: u32,
    pub temporal_id: i32,
}

/// Metadata parsed from the encoding bitstream buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitstreamMetadata {
    pub temporal_id: i32,
    /// A list of the referenced frames of this frame. Only filled for VP9
    /// encoding, which this port does not parse (see the module documentation).
    pub ref_frame_list: Vec<ReferenceBufferSlot>,
    /// AV1 reference_frame_idx bitmasks. Only filled for AV1 encoding. If DPB
    /// slot #0 is referenced, the least significant bit is set. Similar for other
    /// DPB slots.
    pub reference_idx_flags: u8,
    /// AV1 refresh_frame_flags bitmasks. Only filled for AV1 encoding. The least
    /// significant bit corresponds to refresh_frame_flag[0]. Similar for
    /// refresh_frame_flag[1] to refresh_frame_flag[7].
    pub refresh_frame_flags: u8,
}

/// The frame header fields of libgav1's `FrameHeader` that this code reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Av1FrameHeader {
    /// `refresh_frame_flags`.
    pub refresh_frame_flags: u8,
    /// `IsIntraFrame(frame_type)`.
    pub is_intra_frame: bool,
    /// `reference_frame_index`.
    pub reference_frame_index: Vec<i8>,
}

/// The libgav1 objects that `ParseAV1` uses: an `ObuParser` for each chunk,
/// and the buffer pool and decoder state, which outlive the chunk.
///
/// The caller implements this over libgav1. The methods follow the calls that
/// `ParseAV1` makes. The current frame, which `ParseOneFrame` returns through an
/// out parameter in C++, is kept by the implementation for
/// [`Av1ChunkDecoder::update_reference_frames`].
pub trait Av1ChunkDecoder {
    /// Starts a new `ObuParser` over `chunk`, the constructor of the C++ code.
    fn start_chunk(&mut self, chunk: &[u8]);

    /// `ObuParser::set_sequence_header`.
    fn set_sequence_header(&mut self, sequence_header: Av1SequenceHeader);

    /// `ObuParser::HasData`.
    fn has_data(&self) -> bool;

    /// `ObuParser::ParseOneFrame`.
    fn parse_one_frame(&mut self) -> Av1StatusCode;

    /// Whether the last `parse_one_frame` found a frame: the C++ check that the
    /// current frame is not null.
    fn has_current_frame(&self) -> bool;

    /// `ObuParser::sequence_header_changed`.
    fn sequence_header_changed(&self) -> bool;

    /// `ObuParser::sequence_header`.
    fn sequence_header(&self) -> Av1SequenceHeader;

    /// `ObuParser::frame_header`.
    fn frame_header(&self) -> Av1FrameHeader;

    /// `ObuParser::obu_headers`.
    fn obu_headers(&self) -> Vec<Av1ObuHeader>;

    /// `DecoderState::UpdateReferenceFrames` with the current frame.
    fn update_reference_frames(&mut self, refresh_frame_flags: i32);
}

/// Returns true iff the stream has multiple spatial layers.
fn is_av1_spatial_layer_stream(operating_point_idc: i32) -> bool {
    // Spec 6.4.1.
    const TEMPORAL_LAYER_BIT_MASK_BITS: i32 = 8;
    let used_spatial_layer_bit_mask =
        (operating_point_idc >> TEMPORAL_LAYER_BIT_MASK_BITS) & 0b1111;

    // In case of an only temporal layer encoding e.g. L1T3, spatial layer#0 bit
    // is 1. We allow this case.
    used_spatial_layer_bit_mask > 1
}

/// Assigns a temporal layer id to each encoded frame.
pub struct TemporalScalabilityIdExtractor {
    codec: VideoCodec,
    num_temporal_layers: i32,
    features: FeatureList,
    av1: Option<Box<dyn Av1ChunkDecoder>>,
    /// The last sequence header that was found. Used by AV1 only.
    av1_sequence_header: Option<Av1SequenceHeader>,
}

impl TemporalScalabilityIdExtractor {
    /// Creates an extractor for `codec` with `layer_count` temporal layers.
    /// `features` gives the value of `kExtendedVideoBitstreamValidation`.
    ///
    /// For AV1, use [`TemporalScalabilityIdExtractor::with_av1_decoder`]: this
    /// constructor rejects AV1 chunks.
    pub fn new(codec: VideoCodec, layer_count: i32, features: &FeatureList) -> Self {
        Self {
            codec,
            num_temporal_layers: layer_count,
            features: features.clone(),
            av1: None,
            av1_sequence_header: None,
        }
    }

    /// Like [`TemporalScalabilityIdExtractor::new`], with the libgav1 objects that
    /// `ParseAV1` uses.
    pub fn with_av1_decoder(
        codec: VideoCodec,
        layer_count: i32,
        features: &FeatureList,
        av1: Box<dyn Av1ChunkDecoder>,
    ) -> Self {
        let mut extractor = Self::new(codec, layer_count, features);
        extractor.av1 = Some(av1);
        extractor
    }

    /// Looks at the encoded chunk and returns the temporal layer id (in `md`).
    /// Returns false if the bitstream is invalid, or the metadata contradicts
    /// the expected layering pattern.
    pub fn parse_chunk(&mut self, chunk: &[u8], frame_id: u32, md: &mut BitstreamMetadata) -> bool {
        let tid_by_svc_spec = self.assign_temporal_id_by_svc_spec(frame_id);
        md.temporal_id = tid_by_svc_spec;
        match self.codec {
            VideoCodec::H264 => self.parse_h264(chunk, md),
            // Not compiled in unless `BUILD_ENABLE_PLATFORM_HEVC` is set.
            VideoCodec::HEVC => {
                if BUILD_ENABLE_PLATFORM_HEVC {
                    self.parse_hevc(chunk, md)
                } else {
                    false
                }
            }
            // `ParseVP9` is not ported; see the module documentation.
            VideoCodec::VP9 => false,
            VideoCodec::AV1 => self.parse_av1(chunk, tid_by_svc_spec, md),
            _ => false,
        }
    }

    /// Calculates a temporal id from the temporal layer pattern for the number
    /// of layers this extractor was created with.
    pub fn assign_temporal_id_by_svc_spec(&self, frame_id: u32) -> i32 {
        match self.num_temporal_layers {
            1 => 0,
            2 => {
                const TWO_TEMPORAL_LAYERS: [i32; 2] = [0, 1];
                TWO_TEMPORAL_LAYERS[(frame_id as usize) % TWO_TEMPORAL_LAYERS.len()]
            }
            3 => {
                const THREE_TEMPORAL_LAYERS: [i32; 4] = [0, 2, 1, 2];
                THREE_TEMPORAL_LAYERS[(frame_id as usize) % THREE_TEMPORAL_LAYERS.len()]
            }
            // The C++ code calls NOTIMPLEMENTED here, which logs. The result is the
            // same.
            _ => 0,
        }
    }

    fn parse_h264(&mut self, chunk: &[u8], md: &mut BitstreamMetadata) -> bool {
        let mut parser = H264Parser::new();
        parser.set_stream(chunk);
        loop {
            let nalu = match parser.advance_to_next_nalu() {
                Ok(nalu) => nalu,
                Err(H264Error::EndOfStream) => break,
                // The C++ code returns false for kInvalidStream. This call
                // returns no other error.
                Err(_) => return false,
            };

            // See the 7.3.1 NAL unit syntax in H264 spec.
            // https://www.itu.int/rec/T-REC-H.264
            // H264 can parse the temporal id from nal_unit_header_svc_extension
            // located in Nalu(7.3.1 NAL unit syntax).
            const PREFIX_NAL_LOCATED_BYTE_POS: usize = 3;
            const H264_SVC_EXTENSION_FLAG_LOCATED_BYTE_POS: usize = 1;
            if nalu.nal_unit_type == nal_unit_type::PREFIX
                && nalu.data.len() > PREFIX_NAL_LOCATED_BYTE_POS
            {
                let (Some(&flag_byte), Some(&tid_byte)) = (
                    nalu.data.get(H264_SVC_EXTENSION_FLAG_LOCATED_BYTE_POS),
                    nalu.data.get(PREFIX_NAL_LOCATED_BYTE_POS),
                ) else {
                    continue;
                };
                let svc_extension_flag = (flag_byte & 0b1000_0000) >> 7;
                // nal_unit_header_svc_extension exists iff svc_extension_flag is true.
                if svc_extension_flag != 0 {
                    md.temporal_id = i32::from((tid_byte & 0b1110_0000) >> 5);
                    return true;
                }
            }
        }
        true
    }

    /// `ParseHEVC`. Only compiled in when `BUILD_ENABLE_PLATFORM_HEVC` is set.
    fn parse_hevc(&mut self, chunk: &[u8], md: &mut BitstreamMetadata) -> bool {
        let mut parser = H265NaluParser::new(&self.features);
        parser.set_stream(chunk);
        let mut nalu = H265Nalu::default();
        loop {
            let result = parser.advance_to_next_nalu(&mut nalu);
            if result == H265NaluResult::EndOfStream {
                break;
            }
            if result == H265NaluResult::InvalidStream {
                return false;
            }

            // See section 7.3.1.1, NAL unit syntax in H265 spec.
            // https://www.itu.int/rec/T-REC-H.265
            // Unlike AVC, HEVC stores the temporal ID information in VCL NAL unit
            // header instead of using prefix NAL unit. According to HEVC spec,
            // TemporalId = nuh_temporal_id_plus1 − 1.
            if nalu.nal_unit_type <= H265Nalu::RSV_VCL31 {
                md.temporal_id = nalu.nuh_temporal_id_plus1 - 1;
                return true;
            }
        }
        true
    }

    /// `ParseAV1`. The `ParseChunk` caller has already set `md.temporal_id` to the
    /// id from the pattern.
    fn parse_av1(
        &mut self,
        chunk: &[u8],
        tid_by_svc_spec: i32,
        md: &mut BitstreamMetadata,
    ) -> bool {
        let Some(av1) = self.av1.as_mut() else {
            return false;
        };
        av1.start_chunk(chunk);
        if let Some(sequence_header) = self.av1_sequence_header {
            av1.set_sequence_header(sequence_header);
        }

        while av1.has_data() {
            if av1.parse_one_frame() != Av1StatusCode::Ok {
                return false;
            }
            if !av1.has_current_frame() {
                // No frame found.
                break;
            }

            if av1.sequence_header_changed() {
                let sequence_header = av1.sequence_header();
                if is_av1_spatial_layer_stream(sequence_header.operating_point_idc) {
                    // AV1 spatial layer stream is not supported.
                    return false;
                }
                self.av1_sequence_header = Some(sequence_header);
            }

            let frame_header = av1.frame_header();
            md.refresh_frame_flags = frame_header.refresh_frame_flags;
            md.reference_idx_flags = 0;
            if !frame_header.is_intra_frame {
                for &index in &frame_header.reference_frame_index {
                    // The C++ code shifts an int, and the flags are a uint8_t. The
                    // index comes from 3 bits of the stream, so it is 0 to 7.
                    md.reference_idx_flags |= 1i32.wrapping_shl(u32::from(index as u8)) as u8;
                }
            }

            av1.update_reference_frames(i32::from(frame_header.refresh_frame_flags));
        }

        md.temporal_id = match av1.obu_headers().last() {
            Some(header) => header.temporal_id,
            None => tid_by_svc_spec,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_layer_stream_needs_more_than_one_spatial_layer() {
        assert!(!is_av1_spatial_layer_stream(0x107));
        assert!(is_av1_spatial_layer_stream(0x303));
    }

    #[test]
    fn svc_spec_pattern_for_one_layer() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::VP8, 1, &FeatureList::default());
        for frame_id in 0..8 {
            assert_eq!(extractor.assign_temporal_id_by_svc_spec(frame_id), 0);
        }
    }

    #[test]
    fn svc_spec_pattern_for_two_layers() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::VP8, 2, &FeatureList::default());
        let ids: Vec<i32> = (0..4)
            .map(|frame_id| extractor.assign_temporal_id_by_svc_spec(frame_id))
            .collect();
        assert_eq!(ids, [0, 1, 0, 1]);
    }

    #[test]
    fn svc_spec_pattern_for_three_layers() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::VP8, 3, &FeatureList::default());
        let ids: Vec<i32> = (0..8)
            .map(|frame_id| extractor.assign_temporal_id_by_svc_spec(frame_id))
            .collect();
        assert_eq!(ids, [0, 2, 1, 2, 0, 2, 1, 2]);
    }

    #[test]
    fn unsupported_layer_count_uses_layer_zero() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::VP8, 4, &FeatureList::default());
        assert_eq!(extractor.assign_temporal_id_by_svc_spec(3), 0);
    }

    #[test]
    fn h264_prefix_nal_sets_temporal_id() {
        // A prefix NAL unit (type 14) with svc_extension_flag set and temporal id 2
        // in the top three bits of the byte after the extension flag.
        let chunk = [
            0x00, 0x00, 0x01, 0x0e, 0x80, 0x00, 0x40, 0x01, 0x00, 0x00, 0x01,
        ];
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, 1, &FeatureList::default());
        let mut md = BitstreamMetadata::default();
        assert!(extractor.parse_chunk(&chunk, 0, &mut md));
        assert_eq!(md.temporal_id, 2);
    }

    #[test]
    fn vp9_chunks_are_rejected() {
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::VP9, 1, &FeatureList::default());
        let mut md = BitstreamMetadata::default();
        assert!(!extractor.parse_chunk(&[0x82, 0x49], 0, &mut md));
    }

    #[test]
    fn assign_temporal_id_by_svc_spec_2layers() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, 2, &FeatureList::default());
        let ids: Vec<i32> = (0..6)
            .map(|frame_id| extractor.assign_temporal_id_by_svc_spec(frame_id))
            .collect();
        assert_eq!(ids, [0, 1, 0, 1, 0, 1]);
    }

    #[test]
    fn assign_temporal_id_by_svc_spec_3layers() {
        let extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, 3, &FeatureList::default());
        let ids: Vec<i32> = (0..9)
            .map(|frame_id| extractor.assign_temporal_id_by_svc_spec(frame_id))
            .collect();
        assert_eq!(ids, [0, 2, 1, 2, 0, 2, 1, 2, 0]);
    }

    // `frame_id` doesn't matter, `temporal_id` is populated from the stream.
    #[test]
    fn h264_svc_headers() {
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, 3, &FeatureList::default());
        let mut md = BitstreamMetadata {
            temporal_id: 99,
            ..Default::default()
        };
        assert!(extractor.parse_chunk(&[0, 0, 0, 1, 0x6e, 0xc0, 0x80, 0x0f, 0x20], 0, &mut md));
        assert_eq!(md.temporal_id, 0);

        assert!(extractor.parse_chunk(&[0, 0, 0, 1, 0x0e, 0x82, 0x80, 0x4f], 0, &mut md));
        assert_eq!(md.temporal_id, 2);

        assert!(extractor.parse_chunk(&[0, 0, 0, 1, 0x6e, 0x81, 0x80, 0x2f, 0x20], 0, &mut md));
        assert_eq!(md.temporal_id, 1);
    }

    // Bitstream is corrupted, `temporal_id` is populated from `frame_id`.
    #[test]
    fn h264_corrupted_stream() {
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, 2, &FeatureList::default());
        let mut md = BitstreamMetadata {
            temporal_id: 99,
            ..Default::default()
        };
        assert!(!extractor.parse_chunk(&[0, 0, 0, 1, 0xff, 0xff, 0xff], 0, &mut md));
        assert_eq!(md.temporal_id, 0);

        assert!(!extractor.parse_chunk(&[0, 0, 0, 1, 0xff, 0xff, 0xff], 1, &mut md));
        assert_eq!(md.temporal_id, 1);

        assert!(!extractor.parse_chunk(&[0, 0, 0, 1, 0xff, 0xff, 0xff], 2, &mut md));
        assert_eq!(md.temporal_id, 0);
    }

    #[test]
    fn av1_chunks_need_a_decoder() {
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::AV1, 1, &FeatureList::default());
        let mut md = BitstreamMetadata::default();
        assert!(!extractor.parse_chunk(&[0x12, 0x00], 0, &mut md));
    }
}
