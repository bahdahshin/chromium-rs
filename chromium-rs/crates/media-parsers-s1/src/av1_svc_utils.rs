// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/av1_svc_utils.{h,cc}`: helpers that recognize spatial
//! scalability (SVC) and the AV1 RTP payload format's wildcard operating point.
//!
//! The C++ code uses libgav1's `ObuSequenceHeader`, `ObuHeader` and `ObuParser`,
//! which are not in this repository. The fields that these helpers read are
//! plain structs here, and the parser is the trait [`Av1ObuParser`], which the
//! caller implements over libgav1. Every helper looks at operating point 0.

/// The fields of libgav1's `ObuSequenceHeader` that these helpers read, for
/// operating point 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Av1SequenceHeader {
    /// `operating_points`.
    pub operating_points: i32,
    /// `operating_point_idc[0]`.
    pub operating_point_idc: i32,
    /// `level[0]` as (`major`, `minor`).
    pub level: (i32, i32),
}

/// The fields of libgav1's `ObuHeader` that these helpers read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Av1ObuHeader {
    /// `spatial_id`.
    pub spatial_id: i32,
    /// `temporal_id`.
    pub temporal_id: i32,
}

/// The status codes of libgav1's `ObuParser` that these helpers compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Av1StatusCode {
    /// `libgav1::kStatusOk`.
    Ok,
    /// `libgav1::kStatusBitstreamError`.
    BitstreamError,
    /// Any other `libgav1::StatusCode`, with its value.
    Other(i32),
}

/// The part of libgav1's `ObuParser` that [`parse_one_av1_frame`] uses.
pub trait Av1ObuParser {
    /// The frame buffer that `ParseOneFrame` fills in, `RefCountedBufferPtr` in
    /// libgav1.
    type Frame;

    /// `ObuParser::ParseOneFrame`. On success, or on the error where the frame
    /// is set, `current_frame` holds the frame.
    fn parse_one_frame(&mut self, current_frame: &mut Option<Self::Frame>) -> Av1StatusCode;

    /// `ObuParser::sequence_header()`.
    fn sequence_header(&self) -> Av1SequenceHeader;
}

/// Returns true if `sequence_header` has a single operating point with
/// operating_point_idc[0] = 0xFFF, the AV1 RTP payload format wildcard
/// operating point (AV1 RTP Specification Section 5). The level is not checked:
/// the specification pairs the wildcard with seq_level_idx[0] = 0, and
/// [`parse_one_av1_frame`] checks for that itself.
pub fn is_av1_rtp_wildcard_operating_point(sequence_header: &Av1SequenceHeader) -> bool {
    const RTP_WILDCARD_OPERATING_POINT_IDC: i32 = 0b1111_1111_1111; // 0xfff
    sequence_header.operating_points == 1
        && sequence_header.operating_point_idc == RTP_WILDCARD_OPERATING_POINT_IDC
}

/// Returns true iff `sequence_header` explicitly specifies multiple spatial
/// layers for operating point 0. Temporal-only scalability (e.g. L1T3) and the
/// RTP wildcard operating point return false.
pub fn is_av1_spatial_layer_sequence(sequence_header: &Av1SequenceHeader) -> bool {
    if is_av1_rtp_wildcard_operating_point(sequence_header) {
        return false;
    }

    // Spec 6.4.1.
    const TEMPORAL_LAYER_BIT_MASK_BITS: i32 = 8;
    let operating_point_idc = sequence_header.operating_point_idc;
    let used_spatial_layer_bit_mask =
        (operating_point_idc >> TEMPORAL_LAYER_BIT_MASK_BITS) & 0b1111;

    // In case of an only temporal layer encoding e.g. L1T3, spatial layer#0 bit
    // is 1. We allow this case.
    used_spatial_layer_bit_mask > 1
}

/// Returns true if any of `obu_headers` belongs to a spatial layer above the
/// base layer (spatial_id > 0).
pub fn has_av1_spatial_layer_obu(obu_headers: &[Av1ObuHeader]) -> bool {
    obu_headers.iter().any(|header| header.spatial_id > 0)
}

/// Calls `parser.parse_one_frame()`, but ignores the level conformance failure
/// that the OBU parser reports for frames above Level 2.0 when the sequence uses
/// the RTP wildcard operating point with seq_level_idx[0] = 0, since that level
/// does not describe the stream.
pub fn parse_one_av1_frame<P: Av1ObuParser>(
    parser: &mut P,
    current_frame: &mut Option<P::Frame>,
) -> Av1StatusCode {
    let status_code = parser.parse_one_frame(current_frame);

    // `parse_one_frame` only sets the frame immediately before the level check at
    // the very end of the parse. When the RTP wildcard operating point is used
    // with seq_level_idx[0] = 0 (Level 2.0), seq_level_idx[0] does not reflect
    // the level of the operating point, and the level check fails for resolutions
    // above Level 2.0 (147,456 pixels).
    if status_code == Av1StatusCode::BitstreamError && current_frame.is_some() {
        let sequence_header = parser.sequence_header();
        if is_av1_rtp_wildcard_operating_point(&sequence_header) && sequence_header.level == (2, 0)
        {
            return Av1StatusCode::Ok;
        }
    }
    status_code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sequence_header(operating_points: i32, operating_point_idc: i32) -> Av1SequenceHeader {
        Av1SequenceHeader {
            operating_points,
            operating_point_idc,
            level: (0, 0),
        }
    }

    fn obu_header(spatial_id: i32) -> Av1ObuHeader {
        Av1ObuHeader {
            spatial_id,
            temporal_id: 0,
        }
    }

    #[test]
    fn wildcard_operating_point_is_rtp_wildcard() {
        assert!(is_av1_rtp_wildcard_operating_point(&sequence_header(
            1, 0xfff
        )));
    }

    #[test]
    fn wildcard_idc_with_several_operating_points_is_not_rtp_wildcard() {
        // The wildcard must be the only operating point.
        assert!(!is_av1_rtp_wildcard_operating_point(&sequence_header(
            2, 0xfff
        )));
    }

    #[test]
    fn no_scalability_is_not_rtp_wildcard() {
        assert!(!is_av1_rtp_wildcard_operating_point(&sequence_header(1, 0)));
    }

    #[test]
    fn explicit_spatial_layers_are_not_rtp_wildcard() {
        assert!(!is_av1_rtp_wildcard_operating_point(&sequence_header(
            1, 0x303
        )));
    }

    #[test]
    fn no_scalability_is_not_spatial_layer_sequence() {
        assert!(!is_av1_spatial_layer_sequence(&sequence_header(1, 0)));
    }

    #[test]
    fn l1t3_is_not_spatial_layer_sequence() {
        // Temporal layers only.
        assert!(!is_av1_spatial_layer_sequence(&sequence_header(3, 0x107)));
    }

    #[test]
    fn l2t2_is_spatial_layer_sequence() {
        assert!(is_av1_spatial_layer_sequence(&sequence_header(4, 0x303)));
    }

    #[test]
    fn l3t3_is_spatial_layer_sequence() {
        assert!(is_av1_spatial_layer_sequence(&sequence_header(9, 0x707)));
    }

    #[test]
    fn rtp_wildcard_is_not_spatial_layer_sequence() {
        // The RTP wildcard does not explicitly specify spatial layers.
        assert!(!is_av1_spatial_layer_sequence(&sequence_header(1, 0xfff)));
    }

    #[test]
    fn no_obus_have_no_spatial_layer_obu() {
        assert!(!has_av1_spatial_layer_obu(&[]));
    }

    #[test]
    fn base_layer_obu_is_not_spatial_layer_obu() {
        assert!(!has_av1_spatial_layer_obu(&[obu_header(0)]));
    }

    #[test]
    fn upper_layer_obu_is_spatial_layer_obu() {
        assert!(has_av1_spatial_layer_obu(&[obu_header(0), obu_header(1)]));
    }

    /// A parser that returns a fixed status and sequence header, and sets a
    /// frame when `has_frame` is true.
    struct FakeParser {
        status: Av1StatusCode,
        header: Av1SequenceHeader,
        has_frame: bool,
    }

    impl Av1ObuParser for FakeParser {
        type Frame = u32;

        fn parse_one_frame(&mut self, current_frame: &mut Option<u32>) -> Av1StatusCode {
            if self.has_frame {
                *current_frame = Some(7);
            }
            self.status
        }

        fn sequence_header(&self) -> Av1SequenceHeader {
            self.header
        }
    }

    #[test]
    fn parse_one_av1_frame_ignores_level_failure_for_level_2_0_wildcard() {
        let mut parser = FakeParser {
            status: Av1StatusCode::BitstreamError,
            header: Av1SequenceHeader {
                operating_points: 1,
                operating_point_idc: 0xfff,
                level: (2, 0),
            },
            has_frame: true,
        };
        let mut current_frame = None;
        assert_eq!(
            parse_one_av1_frame(&mut parser, &mut current_frame),
            Av1StatusCode::Ok
        );
        assert_eq!(current_frame, Some(7));
    }

    #[test]
    fn parse_one_av1_frame_keeps_error_without_frame() {
        let mut parser = FakeParser {
            status: Av1StatusCode::BitstreamError,
            header: Av1SequenceHeader {
                operating_points: 1,
                operating_point_idc: 0xfff,
                level: (2, 0),
            },
            has_frame: false,
        };
        let mut current_frame = None;
        assert_eq!(
            parse_one_av1_frame(&mut parser, &mut current_frame),
            Av1StatusCode::BitstreamError
        );
    }

    #[test]
    fn parse_one_av1_frame_keeps_error_for_other_levels() {
        let mut parser = FakeParser {
            status: Av1StatusCode::BitstreamError,
            header: Av1SequenceHeader {
                operating_points: 1,
                operating_point_idc: 0xfff,
                level: (3, 0),
            },
            has_frame: true,
        };
        let mut current_frame = None;
        assert_eq!(
            parse_one_av1_frame(&mut parser, &mut current_frame),
            Av1StatusCode::BitstreamError
        );
    }

    #[test]
    fn parse_one_av1_frame_passes_other_status_codes_through() {
        let mut parser = FakeParser {
            status: Av1StatusCode::Other(3),
            header: Av1SequenceHeader::default(),
            has_frame: false,
        };
        let mut current_frame = None;
        assert_eq!(
            parse_one_av1_frame(&mut parser, &mut current_frame),
            Av1StatusCode::Other(3)
        );
    }
}
