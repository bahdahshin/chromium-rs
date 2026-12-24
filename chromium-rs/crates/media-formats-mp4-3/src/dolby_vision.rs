// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Dolby Vision configuration boxes (`dvcC` and `dvvC`), after
//! `media/formats/mp4/dolby_vision.{h,cc}`.
//!
//! `VideoCodecProfile` and `VideoColorSpace` are in `media/base`, which is not
//! part of this crate. The parts used here are defined in this file with the
//! C++ names and values.

use crate::box_reader::{BoxReader, BufferReader, Mp4Box};
use crate::fourccs::FourCc;
use crate::media_log::{MediaLog, NullMediaLog};

/// `dv_bl_signal_compatibility_id` for HDR10 (PQ, BT.2020).
pub const DOLBY_VISION_COMPATIBILITY_ID_HDR10: u8 = 1;
/// `dv_bl_signal_compatibility_id` for SDR (BT.709).
pub const DOLBY_VISION_COMPATIBILITY_ID_SDR: u8 = 2;
/// `dv_bl_signal_compatibility_id` for HLG (ARIB STD-B67, BT.2020).
pub const DOLBY_VISION_COMPATIBILITY_ID_HLG: u8 = 4;

/// The codec profiles that Dolby Vision configurations map to.
///
/// Stands in for `media::VideoCodecProfile`, with the Dolby Vision values only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoCodecProfile {
    /// `VIDEO_CODEC_PROFILE_UNKNOWN`. The default before any parse.
    #[default]
    Unknown,
    DolbyVisionProfile0,
    DolbyVisionProfile5,
    DolbyVisionProfile7,
    DolbyVisionProfile8,
    DolbyVisionProfile9,
    DolbyVisionProfile10,
    DolbyVisionProfile20,
}

/// The primaries of a colour space. Stands in for `VideoColorSpace::PrimaryID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrimaryId {
    #[default]
    Unspecified,
    Bt709,
    Bt2020,
}

/// The transfer function. Stands in for `VideoColorSpace::TransferID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferId {
    #[default]
    Unspecified,
    Bt709,
    SmpteSt2084,
    AribStdB67,
}

/// The matrix coefficients. Stands in for `VideoColorSpace::MatrixID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatrixId {
    #[default]
    Unspecified,
    Bt709,
    Bt2020Ncl,
}

/// The sample range. Stands in for `gfx::ColorSpace::RangeID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RangeId {
    #[default]
    Invalid,
    Limited,
    Full,
}

/// A colour space, with the four parts. Stands in for `VideoColorSpace`.
/// The default has every part unspecified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoColorSpace {
    pub primary_id: PrimaryId,
    pub transfer_id: TransferId,
    pub matrix_id: MatrixId,
    pub range_id: RangeId,
}

/// The fields of the `DOVIDecoderConfigurationRecord`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DovIDecoderConfigurationRecord {
    pub dv_version_major: u8,
    pub dv_version_minor: u8,
    pub dv_profile: u8,
    pub dv_level: u8,
    pub rpu_present_flag: u8,
    pub el_present_flag: u8,
    pub bl_present_flag: u8,
    pub dv_bl_signal_compatibility_id: u8,
    pub codec_profile: VideoCodecProfile,
}

impl DovIDecoderConfigurationRecord {
    /// Parses the record from `reader`. Returns false on error.
    ///
    /// On failure, the fields read before the error may already be changed.
    /// This matches the C++.
    pub fn parse(&mut self, reader: &mut BufferReader<'_>, _media_log: &dyn MediaLog) -> bool {
        let Some(major) = reader.read1() else {
            return false;
        };
        self.dv_version_major = major;
        let Some(minor) = reader.read1() else {
            return false;
        };
        self.dv_version_minor = minor;
        let Some(profile_track_indication) = reader.read2() else {
            return false;
        };
        // The 16 bits are: profile (7), level (6), rpu (1), el (1), bl (1).
        self.dv_profile = (profile_track_indication >> 9) as u8;
        self.dv_level = ((profile_track_indication >> 3) & 0x3f) as u8;
        self.rpu_present_flag = ((profile_track_indication >> 2) & 1) as u8;
        self.el_present_flag = ((profile_track_indication >> 1) & 1) as u8;
        self.bl_present_flag = (profile_track_indication & 1) as u8;

        // The compatibility id is optional. It is the top four bits of the
        // next byte, when that byte is there.
        if reader.has_bytes(1) {
            let Some(compatibility) = reader.read1() else {
                return false;
            };
            self.dv_bl_signal_compatibility_id = (compatibility >> 4) & 0x0f;
        }

        self.codec_profile = match self.dv_profile {
            0 => VideoCodecProfile::DolbyVisionProfile0,
            5 => VideoCodecProfile::DolbyVisionProfile5,
            7 => VideoCodecProfile::DolbyVisionProfile7,
            8 => VideoCodecProfile::DolbyVisionProfile8,
            9 => VideoCodecProfile::DolbyVisionProfile9,
            10 => VideoCodecProfile::DolbyVisionProfile10,
            20 => VideoCodecProfile::DolbyVisionProfile20,
            // Deprecated or invalid profile. The C++ returns before it sets
            // the codec profile, so it is left as it was.
            _ => return false,
        };
        true
    }

    /// Parses data that has no box header in front of it. Returns true if
    /// `data` was parsed.
    pub fn parse_for_testing(&mut self, data: &[u8]) -> bool {
        let mut reader = BufferReader::new(data);
        self.parse(&mut reader, &NullMediaLog)
    }
}

/// The `dvcC` box, for Dolby Vision profiles up to 7.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DolbyVisionConfiguration {
    pub dovi_config: DovIDecoderConfigurationRecord,
}

impl Mp4Box for DolbyVisionConfiguration {
    fn parse(&mut self, reader: &mut BoxReader<'_>) -> bool {
        let log = reader.media_log();
        self.dovi_config.parse(reader, log) && self.dovi_config.dv_profile <= 7
    }

    fn box_type(&self) -> FourCc {
        FourCc::DVCC
    }
}

/// The `dvvC` box, for Dolby Vision profiles 8 to 20.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DolbyVisionConfiguration8 {
    pub dovi_config: DovIDecoderConfigurationRecord,
}

impl Mp4Box for DolbyVisionConfiguration8 {
    fn parse(&mut self, reader: &mut BoxReader<'_>) -> bool {
        let log = reader.media_log();
        self.dovi_config.parse(reader, log)
            && self.dovi_config.dv_profile > 7
            && self.dovi_config.dv_profile <= 20
    }

    fn box_type(&self) -> FourCc {
        FourCc::DVVC
    }
}

/// The colour space for a Dolby Vision profile and compatibility id. Returns
/// the default (all unspecified) when the pair is not known.
pub fn parse_dolby_vision_color_space(
    profile: VideoCodecProfile,
    compatibility_id: u8,
) -> VideoColorSpace {
    match profile {
        // Dolby Vision uses IPT-PQ-C2 as its matrix. Chromium has no
        // definition for that, so BT.2020 NCL is used as a close match.
        VideoCodecProfile::DolbyVisionProfile5 => VideoColorSpace {
            primary_id: PrimaryId::Bt2020,
            transfer_id: TransferId::SmpteSt2084,
            matrix_id: MatrixId::Bt2020Ncl,
            range_id: RangeId::Full,
        },
        VideoCodecProfile::DolbyVisionProfile8 => {
            if compatibility_id == DOLBY_VISION_COMPATIBILITY_ID_HDR10 {
                VideoColorSpace {
                    primary_id: PrimaryId::Bt2020,
                    transfer_id: TransferId::SmpteSt2084,
                    matrix_id: MatrixId::Bt2020Ncl,
                    range_id: RangeId::Limited,
                }
            } else if compatibility_id == DOLBY_VISION_COMPATIBILITY_ID_SDR {
                VideoColorSpace {
                    primary_id: PrimaryId::Bt709,
                    transfer_id: TransferId::Bt709,
                    matrix_id: MatrixId::Bt709,
                    range_id: RangeId::Limited,
                }
            } else if compatibility_id == DOLBY_VISION_COMPATIBILITY_ID_HLG {
                VideoColorSpace {
                    primary_id: PrimaryId::Bt2020,
                    transfer_id: TransferId::AribStdB67,
                    matrix_id: MatrixId::Bt2020Ncl,
                    range_id: RangeId::Limited,
                }
            } else {
                VideoColorSpace::default()
            }
        }
        _ => VideoColorSpace::default(),
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> (bool, DovIDecoderConfigurationRecord) {
        let mut record = DovIDecoderConfigurationRecord::default();
        let ok = record.parse_for_testing(data);
        (ok, record)
    }

    #[test]
    fn profile0_level1_el_track() {
        let (ok, dv) = parse(&[0x00, 0x00, 0x00, 0x0E]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 0);
        assert_eq!(dv.dv_version_minor, 0);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile0);
        assert_eq!(dv.dv_profile, 0);
        assert_eq!(dv.dv_level, 1);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 1);
        assert_eq!(dv.bl_present_flag, 0);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 0);
    }

    #[test]
    fn profile4_is_rejected() {
        let (ok, _) = parse(&[0x00, 0x00, 0x08, 0x16, 0x20]);
        assert!(!ok);
    }

    #[test]
    fn profile5() {
        let (ok, dv) = parse(&[0x00, 0x00, 0x0A, 0x17, 0x00]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 0);
        assert_eq!(dv.dv_version_minor, 0);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile5);
        assert_eq!(dv.dv_profile, 5);
        assert_eq!(dv.dv_level, 2);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 1);
        assert_eq!(dv.bl_present_flag, 1);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 0);
    }

    #[test]
    fn profile8_point1() {
        let (ok, dv) = parse(&[0x00, 0x00, 0x10, 0x17, 0x10]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 0);
        assert_eq!(dv.dv_version_minor, 0);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile8);
        assert_eq!(dv.dv_profile, 8);
        assert_eq!(dv.dv_level, 2);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 1);
        assert_eq!(dv.bl_present_flag, 1);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 1);
    }

    #[test]
    fn profile8_point4() {
        let (ok, dv) = parse(&[0x01, 0x00, 0x10, 0x2d, 0x40]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 1);
        assert_eq!(dv.dv_version_minor, 0);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile8);
        assert_eq!(dv.dv_profile, 8);
        assert_eq!(dv.dv_level, 5);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 0);
        assert_eq!(dv.bl_present_flag, 1);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 4);
    }

    #[test]
    fn profile9() {
        let (ok, dv) = parse(&[0x00, 0x00, 0x12, 0x17, 0x20]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 0);
        assert_eq!(dv.dv_version_minor, 0);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile9);
        assert_eq!(dv.dv_profile, 9);
        assert_eq!(dv.dv_level, 2);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 1);
        assert_eq!(dv.bl_present_flag, 1);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 2);
    }

    #[test]
    fn profile10() {
        let (ok, dv) = parse(&[0x02, 0x01, 0x14, 0x25, 0x10]);
        assert!(ok);
        assert_eq!(dv.dv_version_major, 2);
        assert_eq!(dv.dv_version_minor, 1);
        assert_eq!(dv.codec_profile, VideoCodecProfile::DolbyVisionProfile10);
        assert_eq!(dv.dv_profile, 10);
        assert_eq!(dv.dv_level, 4);
        assert_eq!(dv.rpu_present_flag, 1);
        assert_eq!(dv.el_present_flag, 0);
        assert_eq!(dv.bl_present_flag, 1);
        assert_eq!(dv.dv_bl_signal_compatibility_id, 1);
    }

    #[test]
    fn parse_not_enough_data() {
        let (ok, _) = parse(&[0x00, 0x00, 0x0C]);
        assert!(!ok);
    }

    #[test]
    fn profile5_returns_ipt_pq_approximation() {
        assert_eq!(
            parse_dolby_vision_color_space(VideoCodecProfile::DolbyVisionProfile5, 0),
            VideoColorSpace {
                primary_id: PrimaryId::Bt2020,
                transfer_id: TransferId::SmpteSt2084,
                matrix_id: MatrixId::Bt2020Ncl,
                range_id: RangeId::Full,
            }
        );
    }

    #[test]
    fn profile8_hdr10_compatibility() {
        assert_eq!(
            parse_dolby_vision_color_space(
                VideoCodecProfile::DolbyVisionProfile8,
                DOLBY_VISION_COMPATIBILITY_ID_HDR10
            ),
            VideoColorSpace {
                primary_id: PrimaryId::Bt2020,
                transfer_id: TransferId::SmpteSt2084,
                matrix_id: MatrixId::Bt2020Ncl,
                range_id: RangeId::Limited,
            }
        );
    }

    #[test]
    fn profile8_sdr_compatibility() {
        assert_eq!(
            parse_dolby_vision_color_space(
                VideoCodecProfile::DolbyVisionProfile8,
                DOLBY_VISION_COMPATIBILITY_ID_SDR
            ),
            VideoColorSpace {
                primary_id: PrimaryId::Bt709,
                transfer_id: TransferId::Bt709,
                matrix_id: MatrixId::Bt709,
                range_id: RangeId::Limited,
            }
        );
    }

    #[test]
    fn profile8_hlg_compatibility() {
        assert_eq!(
            parse_dolby_vision_color_space(
                VideoCodecProfile::DolbyVisionProfile8,
                DOLBY_VISION_COMPATIBILITY_ID_HLG
            ),
            VideoColorSpace {
                primary_id: PrimaryId::Bt2020,
                transfer_id: TransferId::AribStdB67,
                matrix_id: MatrixId::Bt2020Ncl,
                range_id: RangeId::Limited,
            }
        );
    }

    #[test]
    fn profile8_with_unknown_compatibility_id() {
        assert_eq!(
            parse_dolby_vision_color_space(VideoCodecProfile::DolbyVisionProfile8, 8),
            VideoColorSpace::default()
        );
    }
}
