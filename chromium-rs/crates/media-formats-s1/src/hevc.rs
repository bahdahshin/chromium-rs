// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp4/hevc.{h,cc}`: the HEVC decoder configuration
//! record, the HEVC Annex B helpers and the HEVC bitstream converter.
//!
//! The C++ `HEVCDecoderConfigurationRecord` is a box that `box_definitions.h`
//! declares. That header is in no crate, so the record is the one that
//! `media-formats-mp4-3` defines, and its box methods are the
//! [`HevcDecoderConfigurationRecordExt`] trait here.
//!
//! The parameter set parsing of the C++ code (`ParseInternal` with
//! `ENABLE_HEVC_PARSER_AND_HW_DECODER`) is not in this file. See the crate
//! documentation.

use chromium_base::feature::FeatureList;
use media_base_s3::subsample_entry::SubsampleEntry as H265SubsampleEntry;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_formats_mp4_1::avc::{convert_frame_to_annexb, insert_param_sets_into_buffer};
use media_formats_mp4_1::bitstream_converter::{AnalysisResult, BitstreamConverter};
use media_formats_mp4_1::subsample_entry::SubsampleEntry;
use media_formats_mp4_1::video_codec::VideoCodec;
use media_formats_mp4_3::box_reader::{BoxReader, BufferReader};
use media_formats_mp4_3::fourccs::FourCc;
use media_formats_mp4_3::h265_annex_b_to_hevc_bitstream_converter::{
    HevcDecoderConfigurationRecord, HvccNalArray,
};
use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluParser, H265NaluResult};

/// `kAnnexBStartCode` in `hevc.cc`.
const ANNEX_B_START_CODE: [u8; 4] = [0, 0, 0, 1];

/// The box methods of `HEVCDecoderConfigurationRecord`, on the record that
/// `media-formats-mp4-3` defines.
pub trait HevcDecoderConfigurationRecordExt {
    /// `HEVCDecoderConfigurationRecord::BoxType`.
    fn box_type() -> FourCc;

    /// `HEVCDecoderConfigurationRecord::Parse(BoxReader*)`: reads the record
    /// from the body of a box. Returns true if it was parsed.
    fn parse_box(&mut self, reader: &mut BoxReader<'_>) -> bool;

    /// `HEVCDecoderConfigurationRecord::Parse(base::span<const uint8_t>)`.
    /// The box header is not expected in `data`. Returns true if it was parsed.
    fn parse(&mut self, data: &[u8]) -> bool;

    /// `HEVCDecoderConfigurationRecord::Serialize`. Replaces the contents of
    /// `output` with the record. Returns false if `length_size_minus_one` is
    /// larger than 3.
    fn serialize(&self, output: &mut Vec<u8>) -> bool;

    /// `HEVCDecoderConfigurationRecord::GetVideoProfile`.
    fn get_video_profile(&self) -> VideoCodecProfile;
}

impl HevcDecoderConfigurationRecordExt for HevcDecoderConfigurationRecord {
    fn box_type() -> FourCc {
        FourCc::HVCC
    }

    fn parse_box(&mut self, reader: &mut BoxReader<'_>) -> bool {
        parse_internal(self, &mut *reader)
    }

    fn parse(&mut self, data: &[u8]) -> bool {
        let mut reader = BufferReader::new(data);
        parse_internal(self, &mut reader)
    }

    fn serialize(&self, output: &mut Vec<u8>) -> bool {
        // See ISO/IEC 14496-15, section 8.3.3.1 for the format description.
        if self.length_size_minus_one > 3 {
            return false;
        }

        output.clear();
        // Each field is written with the same truncation as the C++
        // `WriteU8BigEndian` and `WriteU16BigEndian` calls, which take the
        // value converted to the field's type.
        let push_u8 = |output: &mut Vec<u8>, value: u32| output.push(value as u8);
        let push_u16 = |output: &mut Vec<u8>, value: u32| {
            output.extend_from_slice(&(value as u16).to_be_bytes())
        };

        push_u8(output, u32::from(self.configuration_version));
        // profile_space(2), tier_flag(1), profile_idc(5)
        push_u8(
            output,
            (u32::from(self.general_profile_space) << 6)
                .wrapping_add(u32::from(self.general_tier_flag) << 5)
                .wrapping_add(u32::from(self.general_profile_idc)),
        );
        output.extend_from_slice(&self.general_profile_compatibility_flags.to_be_bytes());
        // The 48 bit constraint flags: 32 bits, then 16 bits.
        output.extend_from_slice(
            &((self.general_constraint_indicator_flags >> 16) as u32).to_be_bytes(),
        );
        push_u16(
            output,
            (self.general_constraint_indicator_flags & 0xffff) as u32,
        );
        push_u8(output, u32::from(self.general_level_idc));
        // reserved(4) then min_spatial_segmentation_idc(12)
        push_u16(
            output,
            u32::from(self.min_spatial_segmentation_idc) | (0xf << 12),
        );
        push_u8(output, u32::from(self.parallelism_type) | (0x3f << 2));
        push_u8(output, u32::from(self.chroma_format) | (0x3f << 2));
        push_u8(output, u32::from(self.bit_depth_luma_minus8) | (0x1f << 3));
        push_u8(
            output,
            u32::from(self.bit_depth_chroma_minus8) | (0x1f << 3),
        );
        push_u16(output, u32::from(self.avg_frame_rate));
        // constant_frame_rate(2), num_temporal_layers(3), temporal_id_nested(1)
        // and length_size_minus_one(2)
        push_u8(
            output,
            (u32::from(self.constant_frame_rate) << 6)
                .wrapping_add(u32::from(self.num_temporal_layers) << 3)
                .wrapping_add(u32::from(self.temporal_id_nested) << 2)
                .wrapping_add(u32::from(self.length_size_minus_one)),
        );
        push_u8(output, u32::from(self.num_of_arrays));
        for array in &self.arrays {
            push_u8(output, u32::from(array.first_byte));
            push_u16(output, array.units.len() as u32);
            for nalu in &array.units {
                push_u16(output, nalu.len() as u32);
                output.extend_from_slice(nalu);
            }
        }
        true
    }

    fn get_video_profile(&self) -> VideoCodecProfile {
        // The values of general_profile_idc are taken from the HEVC standard, see
        // the latest https://www.itu.int/rec/T-REC-H.265/en
        match self.general_profile_idc {
            1 => VideoCodecProfile::HevcMain,
            2 => VideoCodecProfile::HevcMain10,
            3 => VideoCodecProfile::HevcMainStillPicture,
            4 => VideoCodecProfile::HevcRext,
            5 => VideoCodecProfile::HevcHighThroughput,
            6 => VideoCodecProfile::HevcMultiviewMain,
            7 => VideoCodecProfile::HevcScalableMain,
            8 => VideoCodecProfile::Hevc3dMain,
            9 => VideoCodecProfile::HevcScreenExtended,
            10 => VideoCodecProfile::HevcScalableRext,
            11 => VideoCodecProfile::HevcHighThroughputScreenExtended,
            _ => VideoCodecProfile::Unknown,
        }
    }
}

/// `HEVCDecoderConfigurationRecord::ParseInternal`, for the build without
/// `ENABLE_HEVC_PARSER_AND_HW_DECODER`. The C++ reads each field into the
/// record as it goes, so a failed read leaves the fields before it set.
fn parse_internal(
    record: &mut HevcDecoderConfigurationRecord,
    reader: &mut BufferReader<'_>,
) -> bool {
    macro_rules! read_into {
        ($field:expr, $method:ident) => {
            match reader.$method() {
                Some(value) => $field = value,
                None => return false,
            }
        };
    }

    read_into!(record.configuration_version, read1);
    if record.configuration_version != 0 && record.configuration_version != 1 {
        return false;
    }
    let profile_indication = match reader.read1() {
        Some(value) => value,
        None => return false,
    };
    read_into!(record.general_profile_compatibility_flags, read4);
    let constraint_indicator_flags_hi = match reader.read4() {
        Some(value) => value,
        None => return false,
    };
    let constraint_indicator_flags_lo = match reader.read2() {
        Some(value) => value,
        None => return false,
    };
    read_into!(record.general_level_idc, read1);
    read_into!(record.min_spatial_segmentation_idc, read2);
    read_into!(record.parallelism_type, read1);
    read_into!(record.chroma_format, read1);
    read_into!(record.bit_depth_luma_minus8, read1);
    read_into!(record.bit_depth_chroma_minus8, read1);
    read_into!(record.avg_frame_rate, read2);
    let misc = match reader.read1() {
        Some(value) => value,
        None => return false,
    };
    read_into!(record.num_of_arrays, read1);

    record.general_profile_space = profile_indication >> 6;
    record.general_tier_flag = (profile_indication >> 5) & 1;
    record.general_profile_idc = profile_indication & 0x1f;

    record.general_constraint_indicator_flags = u64::from(constraint_indicator_flags_hi) << 16;
    record.general_constraint_indicator_flags |= u64::from(constraint_indicator_flags_lo);

    record.min_spatial_segmentation_idc &= 0xfff;
    record.parallelism_type &= 3;
    record.chroma_format &= 3;
    record.bit_depth_luma_minus8 &= 7;
    record.bit_depth_chroma_minus8 &= 7;

    record.constant_frame_rate = misc >> 6;
    record.num_temporal_layers = (misc >> 3) & 7;
    record.temporal_id_nested = (misc >> 2) & 1;
    record.length_size_minus_one = misc & 3;

    // The C++ resizes `arrays` and each `units` list to the counts that were
    // read. Here each entry is pushed as it is read, so a count in damaged
    // data cannot allocate more than the data holds.
    record
        .arrays
        .resize_with(usize::from(record.num_of_arrays), HvccNalArray::default);
    for j in 0..usize::from(record.num_of_arrays) {
        let Some(array) = record.arrays.get_mut(j) else {
            return false;
        };
        match reader.read1() {
            Some(value) => array.first_byte = value,
            None => return false,
        }
        let num_nalus = match reader.read2() {
            Some(value) => value,
            None => return false,
        };
        array.units.clear();
        for _ in 0..num_nalus {
            let Some(nalu_length) = reader.read2() else {
                return false;
            };
            let Some(unit) = reader.read_vec(usize::from(nalu_length)) else {
                return false;
            };
            array.units.push(unit);
        }
    }

    // The C++ code that reads the color space, chroma sampling, HDR metadata and
    // alpha mode from the parameter sets is compiled only with
    // ENABLE_HEVC_PARSER_AND_HW_DECODER, and is not ported here.
    true
}

/// The `HEVC` class of `hevc.h`: static helpers for HEVC bitstreams.
pub struct Hevc;

impl Hevc {
    /// `HEVC::ConvertConfigToAnnexB`: writes the parameter sets of `hevc_config`
    /// as Annex B NAL units into `buffer`, replacing its contents.
    pub fn convert_config_to_annexb(
        hevc_config: &HevcDecoderConfigurationRecord,
        buffer: &mut Vec<u8>,
    ) {
        buffer.clear();
        for array in &hevc_config.arrays {
            for unit in &array.units {
                buffer.extend_from_slice(&ANNEX_B_START_CODE);
                buffer.extend_from_slice(unit);
            }
        }
    }

    /// `HEVC::InsertParamSetsAnnexB`: inserts the parameter sets of
    /// `hevc_config` into the first frame in `buffer`, after an access unit
    /// delimiter if there is one. Returns false if the buffer has no NAL unit
    /// to read. It also returns false if the insert cannot be made at the
    /// computed offset or in the subsample list. In those cases the C++ has a
    /// `DCHECK` or `NOTREACHED` in `AVC::InsertParamSetsIntoBuffer` and
    /// `FindSubsampleIndex`, and `InsertParamSetsAnnexB` still returns true.
    ///
    /// An empty `buffer` returns false, and nothing is read.
    pub fn insert_param_sets_annexb(
        hevc_config: &HevcDecoderConfigurationRecord,
        buffer: &mut Vec<u8>,
        subsamples: &mut Vec<SubsampleEntry>,
        features: &FeatureList,
    ) -> bool {
        if buffer.is_empty() {
            return false;
        }
        let config_insert_offset = {
            let h265_subsamples = to_h265_subsamples(subsamples);
            let mut parser = H265NaluParser::new(features);
            parser.set_encrypted_stream(buffer, &h265_subsamples);

            let mut nalu = H265Nalu::default();
            if parser.advance_to_next_nalu(&mut nalu) != H265NaluResult::Ok {
                return false;
            }

            if nalu.nal_unit_type == H265Nalu::AUD_NUT {
                // Move insert point to just after the AUD.
                let end = nalu.data.as_ptr() as usize + nalu.data.len();
                let Some(offset) = end.checked_sub(buffer.as_ptr() as usize) else {
                    return false;
                };
                offset
            } else {
                0
            }
        };

        let mut param_sets = Vec::new();
        Hevc::convert_config_to_annexb(hevc_config, &mut param_sets);

        insert_param_sets_into_buffer(buffer, subsamples, &param_sets, config_insert_offset)
    }

    /// `HEVC::AnalyzeAnnexB`: checks the NAL unit order of `buffer` and looks for
    /// a key frame. Parsing is lax, so out-of-order NAL units do not stop the
    /// key frame check. They make `is_conformant` false.
    ///
    /// `subsamples` says which parts of `buffer` are encrypted.
    pub fn analyze_annexb(
        buffer: &[u8],
        subsamples: &[SubsampleEntry],
        features: &FeatureList,
    ) -> AnalysisResult {
        let mut result = AnalysisResult {
            // Will change if needed before return.
            is_conformant: Some(false),
            ..AnalysisResult::default()
        };

        if buffer.is_empty() {
            result.is_conformant = Some(true);
            return result;
        }

        let mut had_unexpected_nalu = false;
        let h265_subsamples = to_h265_subsamples(subsamples);
        let mut parser = H265NaluParser::new(features);
        parser.set_encrypted_stream(buffer, &h265_subsamples);

        // The states are in the order of the C++ enum, so they compare the same.
        let mut order_state = NaluOrderState::AudAllowed;

        let mut nalu = H265Nalu::default();
        loop {
            let h265_result = parser.advance_to_next_nalu(&mut nalu);
            if h265_result == H265NaluResult::EndOfStream {
                break;
            }
            if h265_result != H265NaluResult::Ok {
                return result;
            }

            if order_state == NaluOrderState::NoMoreDataAllowed {
                had_unexpected_nalu = true;
            }
            if order_state == NaluOrderState::EobitstreamAllowed
                && nalu.nal_unit_type != H265Nalu::EOB_NUT
            {
                had_unexpected_nalu = true;
            }

            match nalu.nal_unit_type {
                // When an access unit delimiter NAL unit is present, it shall be the
                // first NAL unit. There shall be at most one access unit delimiter NAL
                // unit in any access unit.
                H265Nalu::AUD_NUT => {
                    if order_state > NaluOrderState::AudAllowed {
                        had_unexpected_nalu = true;
                    }
                    if order_state < NaluOrderState::BeforeFirstVcl {
                        order_state = NaluOrderState::BeforeFirstVcl;
                    }
                }

                // When any VPS NAL units, SPS NAL units, PPS NAL units, prefix SEI NAL
                // units, NAL units with nal_unit_type in the range of
                // RSV_NVCL41..RSV_NVCL44, or NAL units with nal_unit_type in the range of
                // UNSPEC48..UNSPEC55 are present, they shall not follow the last VCL NAL
                // unit of the access unit.
                H265Nalu::VPS_NUT
                | H265Nalu::SPS_NUT
                | H265Nalu::PPS_NUT
                | H265Nalu::PREFIX_SEI_NUT
                | H265Nalu::RSV_NVCL41
                | H265Nalu::RSV_NVCL42
                | H265Nalu::RSV_NVCL43
                | H265Nalu::RSV_NVCL44
                | H265Nalu::UNSPEC48
                | H265Nalu::UNSPEC49
                | H265Nalu::UNSPEC50
                | H265Nalu::UNSPEC51
                | H265Nalu::UNSPEC52
                | H265Nalu::UNSPEC53
                | H265Nalu::UNSPEC54
                | H265Nalu::UNSPEC55 => {
                    if order_state > NaluOrderState::BeforeFirstVcl {
                        had_unexpected_nalu = true;
                    }
                    if order_state < NaluOrderState::BeforeFirstVcl {
                        order_state = NaluOrderState::BeforeFirstVcl;
                    }
                }

                // NAL units having nal_unit_type equal to FD_NUT or SUFFIX_SEI_NUT or in
                // the range of RSV_NVCL45..RSV_NVCL47 or UNSPEC56..UNSPEC63 shall not
                // precede the first VCL NAL unit of the access unit.
                H265Nalu::FD_NUT
                | H265Nalu::SUFFIX_SEI_NUT
                | H265Nalu::RSV_NVCL45
                | H265Nalu::RSV_NVCL46
                | H265Nalu::RSV_NVCL47
                | H265Nalu::UNSPEC56
                | H265Nalu::UNSPEC57
                | H265Nalu::UNSPEC58
                | H265Nalu::UNSPEC59
                | H265Nalu::UNSPEC60
                | H265Nalu::UNSPEC61
                | H265Nalu::UNSPEC62
                | H265Nalu::UNSPEC63 => {
                    if order_state < NaluOrderState::AfterFirstVcl {
                        had_unexpected_nalu = true;
                    }
                }

                // When an end of sequence NAL unit is present, it shall be the last NAL
                // unit among all NAL units in the access unit other than an end of
                // bitstream NAL unit (when present).
                H265Nalu::EOS_NUT => {
                    if order_state != NaluOrderState::AfterFirstVcl {
                        had_unexpected_nalu = true;
                    }
                    if order_state < NaluOrderState::EobitstreamAllowed {
                        order_state = NaluOrderState::EobitstreamAllowed;
                    }
                }

                // When an end of bitstream NAL unit is present, it shall be the last NAL
                // unit in the access unit.
                H265Nalu::EOB_NUT => {
                    if order_state < NaluOrderState::AfterFirstVcl {
                        had_unexpected_nalu = true;
                    }
                    if order_state < NaluOrderState::NoMoreDataAllowed {
                        order_state = NaluOrderState::NoMoreDataAllowed;
                    }
                }

                // VCL, non-IRAP
                H265Nalu::TRAIL_N
                | H265Nalu::TRAIL_R
                | H265Nalu::TSA_N
                | H265Nalu::TSA_R
                | H265Nalu::STSA_N
                | H265Nalu::STSA_R
                | H265Nalu::RADL_N
                | H265Nalu::RADL_R
                | H265Nalu::RASL_N
                | H265Nalu::RASL_R
                | H265Nalu::RSV_VCL_N10
                | H265Nalu::RSV_VCL_R11
                | H265Nalu::RSV_VCL_N12
                | H265Nalu::RSV_VCL_R13
                | H265Nalu::RSV_VCL_N14
                | H265Nalu::RSV_VCL_R15
                | H265Nalu::RSV_VCL24
                | H265Nalu::RSV_VCL25
                | H265Nalu::RSV_VCL26
                | H265Nalu::RSV_VCL27
                | H265Nalu::RSV_VCL28
                | H265Nalu::RSV_VCL29
                | H265Nalu::RSV_VCL30
                | H265Nalu::RSV_VCL31 => {
                    if order_state > NaluOrderState::AfterFirstVcl {
                        had_unexpected_nalu = true;
                    }

                    if result.is_keyframe.is_none() {
                        result.is_keyframe = Some(false);
                    }

                    if order_state < NaluOrderState::AfterFirstVcl {
                        order_state = NaluOrderState::AfterFirstVcl;
                    }
                }

                // VCL, IRAP
                H265Nalu::BLA_W_LP
                | H265Nalu::BLA_W_RADL
                | H265Nalu::BLA_N_LP
                | H265Nalu::IDR_W_RADL
                | H265Nalu::IDR_N_LP
                | H265Nalu::CRA_NUT
                | H265Nalu::RSV_IRAP_VCL22
                | H265Nalu::RSV_IRAP_VCL23 => {
                    if order_state > NaluOrderState::AfterFirstVcl {
                        had_unexpected_nalu = true;
                    }

                    if result.is_keyframe.is_none() {
                        result.is_keyframe = Some(true);
                    }

                    if order_state < NaluOrderState::AfterFirstVcl {
                        order_state = NaluOrderState::AfterFirstVcl;
                    }
                }

                // The C++ `NOTREACHED()` is here. The NAL unit types are the
                // six bit values 0 to 63, and the cases above cover all of them.
                _ => {}
            }
        }

        if result.is_keyframe.is_none() {
            return result;
        }

        result.is_conformant = Some(!had_unexpected_nalu);
        result
    }
}

/// `HEVC::AnalyzeAnnexB`'s `order_state`. The values are in the order of the C++
/// enum, so later states compare greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NaluOrderState {
    AudAllowed,
    BeforeFirstVcl,
    AfterFirstVcl,
    EobitstreamAllowed,
    NoMoreDataAllowed,
}

/// Converts the subsample list of this crate to the type that the H.265 parser
/// takes. The two types have the same fields.
fn to_h265_subsamples(subsamples: &[SubsampleEntry]) -> Vec<H265SubsampleEntry> {
    subsamples
        .iter()
        .map(|entry| H265SubsampleEntry {
            clear_bytes: entry.clear_bytes,
            cypher_bytes: entry.cypher_bytes,
        })
        .collect()
}

/// `HEVCBitstreamConverter`: converts HEVC NAL units of one stream, and adds
/// the parameter sets to key frames.
#[derive(Clone, Debug)]
pub struct HevcBitstreamConverter {
    hevc_config: HevcDecoderConfigurationRecord,
    features: FeatureList,
}

impl HevcBitstreamConverter {
    /// Creates a converter for `hevc_config`. The features are read once here.
    /// The C++ reads the global feature list at each call.
    pub fn new(hevc_config: HevcDecoderConfigurationRecord, features: FeatureList) -> Self {
        Self {
            hevc_config,
            features,
        }
    }

    /// `HEVCBitstreamConverter::Analyze`: the analysis of an Annex B frame.
    /// This is the protected virtual method of the C++ base class, which the
    /// `BitstreamConverter` trait here does not have.
    pub fn analyze(&self, frame_buf: &[u8], subsamples: &[SubsampleEntry]) -> AnalysisResult {
        Hevc::analyze_annexb(frame_buf, subsamples, &self.features)
    }
}

impl BitstreamConverter for HevcBitstreamConverter {
    fn convert_and_analyze_frame(
        &self,
        frame_buf: &mut Vec<u8>,
        is_keyframe: bool,
        subsamples: &mut Vec<SubsampleEntry>,
        analysis_result: &mut AnalysisResult,
    ) -> bool {
        if !convert_frame_to_annexb(
            usize::from(self.hevc_config.length_size_minus_one) + 1,
            VideoCodec::Hevc,
            frame_buf,
            subsamples.as_mut_slice(),
            &self.features,
        ) {
            return false;
        }

        // `is_keyframe` may be incorrect. Analyze the frame to see if it is a
        // keyframe. `is_keyframe` will be used if the analysis is inconclusive.
        // The analysis is also reported to the caller.
        *analysis_result = self.analyze(frame_buf, subsamples);

        if analysis_result.is_keyframe.unwrap_or(is_keyframe) {
            // If this is a keyframe, the HEVC parameter sets are inserted at the start
            // of the frame. If subsample info is present, the clear byte count of the
            // first subsample is updated too.
            if !Hevc::insert_param_sets_annexb(
                &self.hevc_config,
                frame_buf,
                subsamples,
                &self.features,
            ) {
                return false;
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HevcStringToAnnexB` in `nalu_test_helper.cc`, without subsamples. The
    /// names of one subsample are separated by commas, and the subsamples by
    /// spaces.
    fn hevc_string_to_annexb(text: &str) -> Vec<u8> {
        fn nalu_type(name: &str) -> u8 {
            match name {
                "AUD" => 35,
                "SPS" => 33,
                "FD" => 38,
                "EOS" => 36,
                "EOB" => 37,
                // Any non-IDR slice will do: only the order and the kind matter.
                "P" => 0,
                "I" => 19,
                "PREFIX_SEI" => 39,
                _ => panic!("unexpected name {name}"),
            }
        }

        let mut buf = Vec::new();
        for spec in text.split_whitespace() {
            for name in spec.split(',').filter(|name| !name.is_empty()) {
                buf.extend_from_slice(&[0, 0, 0, 1]);
                // header1 is the type shifted, header2 is nuh_temporal_id_plus1 = 1.
                buf.push(nalu_type(name) << 1);
                buf.push(1);
                // Junk payload: the code does not read it.
                buf.extend_from_slice(&[0x32, 0x12, 0x67]);
            }
        }
        buf
    }

    fn analyze(text: &str) -> AnalysisResult {
        Hevc::analyze_annexb(&hevc_string_to_annexb(text), &[], &FeatureList::default())
    }

    #[test]
    fn valid_annexb_constructs() {
        let test_cases = [
            ("I", true),
            ("I I I I", true),
            ("AUD I", true),
            ("AUD SPS I", true),
            ("I EOS", true),
            ("I EOS EOB", true),
            ("I EOB", true),
            ("P", false),
            ("P P P P", false),
            ("AUD SPS P", false),
            ("AUD,I", true),
            ("AUD,SPS,I", true),
        ];
        for (case_string, is_keyframe) in test_cases {
            let result = analyze(case_string);
            assert_eq!(
                (result.is_conformant, result.is_keyframe),
                (Some(true), Some(is_keyframe)),
                "'{case_string}' failed"
            );
        }
    }

    #[test]
    fn empty_buffer() {
        let result = Hevc::analyze_annexb(&[], &[], &FeatureList::default());
        assert_eq!(result.is_conformant, Some(true));
        assert_eq!(result.is_keyframe, None);
    }

    #[test]
    fn invalid_annexb_constructs() {
        // For these cases, lack of conformance is determined before detecting any
        // IDR or non-IDR slices, so the non-conformant frames' keyframe analysis
        // reports None (which means undetermined analysis result).
        let test_cases: &[(&str, Option<bool>)] = &[
            ("AUD", None),             // No VCL present.
            ("AUD,SPS", None),         // No VCL present.
            ("SPS AUD I", Some(true)), // Parameter sets must come after AUD.
            ("EOS", None),             // EOS must come after a VCL.
            ("EOB", None),             // EOB must come after a VCL.
            // For these cases, IDR slice is first VCL and is detected before
            // conformance failure, so the non-conformant frame is reported as a
            // keyframe.
            ("I EOB EOS", Some(true)), // EOS must come before EOB.
            ("I SPS", Some(true)),     // SPS must come before first VCL.
            // FD before VCL is non-conformant but keyframe is detected.
            ("FD PREFIX_SEI I", Some(true)),
            ("PREFIX_SEI AUD I", Some(true)), // AUD must be first NALU.
            // For this case, P slice is first VCL and is detected before conformance
            // failure, so the non-conformant frame is reported as a non-keyframe.
            // SPS after first VCL would indicate a new access unit.
            ("P SPS P", Some(false)),
        ];
        for &(case_string, is_keyframe) in test_cases {
            let result = analyze(case_string);
            assert_eq!(
                (result.is_conformant, result.is_keyframe),
                (Some(false), is_keyframe),
                "'{case_string}' failed"
            );
        }
    }

    #[test]
    fn decoder_configuration_record_taken_from_stream() {
        let test_data: Vec<u8> = vec![
            0x01, 0x01, 0x60, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3c, 0xf0,
            0x00, 0xfc, 0xfd, 0xf8, 0xf8, 0x00, 0x00, 0x0f, 0x03, 0x20, 0x00, 0x01, 0x00, 0x18,
            0x40, 0x01, 0x0c, 0x01, 0xff, 0xff, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x80, 0x00,
            0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x3c, 0x95, 0xc0, 0x90, 0x21, 0x00, 0x01, 0x00,
            0x27, 0x42, 0x01, 0x01, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x80, 0x00, 0x00, 0x03,
            0x00, 0x00, 0x03, 0x00, 0x3c, 0xa0, 0x0a, 0x08, 0x0b, 0x9f, 0x79, 0x65, 0x79, 0x24,
            0xca, 0xe0, 0x10, 0x00, 0x00, 0x06, 0x40, 0x00, 0x00, 0xbb, 0x50, 0x80, 0x22, 0x00,
            0x01, 0x00, 0x06, 0x44, 0x01, 0xc1, 0x73, 0xd1, 0x89,
        ];
        let mut record = HevcDecoderConfigurationRecord::default();
        assert!(record.parse(&test_data));

        let mut output = Vec::new();
        assert!(record.serialize(&mut output));
        assert_eq!(test_data, output);
    }

    #[test]
    fn decoder_configuration_record_default_values() {
        let record = HevcDecoderConfigurationRecord::default();
        assert_eq!(record.configuration_version, 0);
        assert_eq!(record.general_profile_space, 0);
        assert_eq!(record.general_tier_flag, 0);
        assert_eq!(record.general_profile_idc, 0);
        assert_eq!(record.general_profile_compatibility_flags, 0);
        assert_eq!(record.general_constraint_indicator_flags, 0);
        assert_eq!(record.general_level_idc, 0);
        assert_eq!(record.min_spatial_segmentation_idc, 0);
        assert_eq!(record.parallelism_type, 0);
        assert_eq!(record.chroma_format, 0);
        assert_eq!(record.bit_depth_luma_minus8, 0);
        assert_eq!(record.bit_depth_chroma_minus8, 0);
        assert_eq!(record.avg_frame_rate, 0);
        assert_eq!(record.constant_frame_rate, 0);
        assert_eq!(record.num_temporal_layers, 0);
        assert_eq!(record.temporal_id_nested, 0);
        assert_eq!(record.length_size_minus_one, 0);
        assert_eq!(record.num_of_arrays, 0);
        assert!(record.arrays.is_empty());
    }
}
