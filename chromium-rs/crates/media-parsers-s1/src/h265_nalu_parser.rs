// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/h265_nalu_parser.{h,cc}`: an Annex-B H.265 stream
//! parser that only handles NAL unit parsing.
//!
//! The C++ `base::raw_span` members become `&[u8]` with a lifetime, and the
//! encrypted and previous NAL unit ranges are `Ranges<usize>` of absolute
//! offsets in the stream buffer. The C++ feature `kExtendedVideoBitstreamValidation`
//! is read from the `FeatureList` given to [`H265NaluParser::new`].

use chromium_base::feature::FeatureList;
use h264_parser::{find_start_code, H264BitReader};
use media_base_s2::media_switches::EXTENDED_VIDEO_BITSTREAM_VALIDATION;
use media_base_s3::subsample_entry::{encrypted_ranges_to_subsample_entry, SubsampleEntry};
use media_base_s4::ranges::Ranges;

/// Result of [`H265NaluParser::advance_to_next_nalu`]. This is the C++
/// `H265NaluParser::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum H265NaluResult {
    /// A NAL unit was found.
    Ok,
    /// Error in the stream.
    InvalidStream,
    /// The stream is not supported by the parser.
    UnsupportedStream,
    /// A PPS or SPS is missing from what was parsed.
    MissingParameterSet,
    /// End of the stream.
    EndOfStream,
}

/// A NAL unit. For explanations of each member, see the H.265 specification
/// at <http://www.itu.int/rec/T-REC-H.265>.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct H265Nalu<'a> {
    /// The NAL unit after its start code. The memory belongs to the caller of
    /// [`H265NaluParser::set_stream`], so this is a shallow copy.
    pub data: &'a [u8],
    pub nal_unit_type: i32,
    pub nuh_layer_id: i32,
    pub nuh_temporal_id_plus1: i32,
}

impl Default for H265Nalu<'_> {
    fn default() -> Self {
        Self {
            data: &[],
            nal_unit_type: 0,
            nuh_layer_id: 0,
            nuh_temporal_id_plus1: 1,
        }
    }
}

// NAL unit types, from Table 7-1 of the HEVC/H265 standard. These are the values
// of `H265NALU::Type` in the C++ code.
impl H265Nalu<'_> {
    pub const TRAIL_N: i32 = 0;
    pub const TRAIL_R: i32 = 1;
    pub const TSA_N: i32 = 2;
    pub const TSA_R: i32 = 3;
    pub const STSA_N: i32 = 4;
    pub const STSA_R: i32 = 5;
    pub const RADL_N: i32 = 6;
    pub const RADL_R: i32 = 7;
    pub const RASL_N: i32 = 8;
    pub const RASL_R: i32 = 9;
    pub const RSV_VCL_N10: i32 = 10;
    pub const RSV_VCL_R11: i32 = 11;
    pub const RSV_VCL_N12: i32 = 12;
    pub const RSV_VCL_R13: i32 = 13;
    pub const RSV_VCL_N14: i32 = 14;
    pub const RSV_VCL_R15: i32 = 15;
    pub const BLA_W_LP: i32 = 16;
    pub const BLA_W_RADL: i32 = 17;
    pub const BLA_N_LP: i32 = 18;
    pub const IDR_W_RADL: i32 = 19;
    pub const IDR_N_LP: i32 = 20;
    pub const CRA_NUT: i32 = 21;
    pub const RSV_IRAP_VCL22: i32 = 22;
    pub const RSV_IRAP_VCL23: i32 = 23;
    pub const RSV_VCL24: i32 = 24;
    pub const RSV_VCL25: i32 = 25;
    pub const RSV_VCL26: i32 = 26;
    pub const RSV_VCL27: i32 = 27;
    pub const RSV_VCL28: i32 = 28;
    pub const RSV_VCL29: i32 = 29;
    pub const RSV_VCL30: i32 = 30;
    pub const RSV_VCL31: i32 = 31;
    pub const VPS_NUT: i32 = 32;
    pub const SPS_NUT: i32 = 33;
    pub const PPS_NUT: i32 = 34;
    pub const AUD_NUT: i32 = 35;
    pub const EOS_NUT: i32 = 36;
    pub const EOB_NUT: i32 = 37;
    pub const FD_NUT: i32 = 38;
    pub const PREFIX_SEI_NUT: i32 = 39;
    pub const SUFFIX_SEI_NUT: i32 = 40;
    pub const RSV_NVCL41: i32 = 41;
    pub const RSV_NVCL42: i32 = 42;
    pub const RSV_NVCL43: i32 = 43;
    pub const RSV_NVCL44: i32 = 44;
    pub const RSV_NVCL45: i32 = 45;
    pub const RSV_NVCL46: i32 = 46;
    pub const RSV_NVCL47: i32 = 47;
    pub const UNSPEC48: i32 = 48;
    pub const UNSPEC49: i32 = 49;
    pub const UNSPEC50: i32 = 50;
    pub const UNSPEC51: i32 = 51;
    pub const UNSPEC52: i32 = 52;
    pub const UNSPEC53: i32 = 53;
    pub const UNSPEC54: i32 = 54;
    pub const UNSPEC55: i32 = 55;
    pub const UNSPEC56: i32 = 56;
    pub const UNSPEC57: i32 = 57;
    pub const UNSPEC58: i32 = 58;
    pub const UNSPEC59: i32 = 59;
    pub const UNSPEC60: i32 = 60;
    pub const UNSPEC61: i32 = 61;
    pub const UNSPEC62: i32 = 62;
    pub const UNSPEC63: i32 = 63;
}

/// Parser for an Annex-B H.265 stream's NAL units.
#[derive(Debug)]
pub struct H265NaluParser<'a> {
    /// The bit reader, positioned in the NAL unit most recently returned by
    /// [`H265NaluParser::advance_to_next_nalu`]. C++ subclasses use it as
    /// `br_`.
    br: H264BitReader<'a>,
    /// Cached value of `kExtendedVideoBitstreamValidation`.
    validate_extended_bitstream: bool,
    /// The stream from the current NAL unit on. Its first byte is at
    /// `stream_offset` in the stream given to `set_encrypted_stream`.
    stream: &'a [u8],
    stream_offset: usize,
    /// Ranges of encrypted bytes, as absolute offsets in the stream.
    encrypted_ranges: Ranges<usize>,
    /// The range of the previous NAL unit found by `advance_to_next_nalu`, as
    /// absolute offsets. It holds exactly one range after a successful call.
    previous_nalu_range: Ranges<usize>,
}

impl<'a> H265NaluParser<'a> {
    /// Creates a parser. `features` gives the value of the feature
    /// `kExtendedVideoBitstreamValidation`, which C++ reads from the global
    /// feature list.
    pub fn new(features: &FeatureList) -> Self {
        let mut parser = Self {
            br: H264BitReader::default(),
            validate_extended_bitstream: features.is_enabled(&EXTENDED_VIDEO_BITSTREAM_VALIDATION),
            stream: &[],
            stream_offset: 0,
            encrypted_ranges: Ranges::default(),
            previous_nalu_range: Ranges::default(),
        };
        parser.reset();
        parser
    }

    /// Clears the stream and the ranges. The bit reader is kept, as in C++.
    pub fn reset(&mut self) {
        self.stream = &[];
        self.stream_offset = 0;
        self.encrypted_ranges.clear();
        self.previous_nalu_range.clear();
    }

    /// Sets the stream to parse. The stream is owned by the caller and must
    /// outlive the parser's use of it.
    ///
    /// # Panics
    ///
    /// When `stream` is empty. The C++ code `CHECK`s the same.
    pub fn set_stream(&mut self, stream: &'a [u8]) {
        self.set_encrypted_stream(stream, &[]);
    }

    /// Sets the stream to parse. `subsamples` gives the encrypted parts of
    /// `stream`.
    ///
    /// # Panics
    ///
    /// When `stream` is empty. The C++ code `CHECK`s the same.
    pub fn set_encrypted_stream(&mut self, stream: &'a [u8], subsamples: &[SubsampleEntry]) {
        assert!(!stream.is_empty());
        self.stream = stream;
        self.stream_offset = 0;
        self.previous_nalu_range.clear();
        self.encrypted_ranges.clear();

        // The subsample sizes may be malformed, so each size is clamped to the
        // rest of the stream.
        let mut pos = 0usize;
        let mut remaining = stream.len();
        for subsample in subsamples {
            if remaining == 0 {
                break;
            }
            let clear = (subsample.clear_bytes as usize).min(remaining);
            pos += clear;
            remaining -= clear;

            let encrypted = (subsample.cypher_bytes as usize).min(remaining);
            let start = pos;
            pos += encrypted;
            remaining -= encrypted;
            self.encrypted_ranges.add(start, pos);
        }
    }

    /// Reads the stream to find the next NAL unit, identifies it, and returns
    /// that information in `nalu`. This advances the stream to the beginning
    /// of this NAL unit, but not past it, so later calls to NAL unit specific
    /// parsing functions parse this NAL unit. To skip the current NAL unit,
    /// call this function again.
    pub fn advance_to_next_nalu(&mut self, nalu: &mut H265Nalu<'a>) -> H265NaluResult {
        let Some((nalu_size_with_start_code, start_code_size)) = self.locate_nalu() else {
            self.stream = &[];
            return H265NaluResult::EndOfStream;
        };

        let stream = self.stream;
        let data_start = self.stream_offset + start_code_size;
        let Some(data) = stream.get(start_code_size..nalu_size_with_start_code) else {
            self.stream = &[];
            return H265NaluResult::EndOfStream;
        };
        nalu.data = data;

        // Initialize the bit reader at the start of the found NAL unit.
        let Some(br) = H264BitReader::new(data) else {
            return H265NaluResult::EndOfStream;
        };
        self.br = br;

        // Move the parser state to after this NAL unit, so the next call to
        // advance_to_next_nalu skips it. The other parsing functions use the
        // position saved in the bit reader.
        self.advance_stream(nalu_size_with_start_code);

        // Read the NAL unit header. The forbidden_zero_bit is skipped, but
        // checked.
        let forbidden_zero_bit: u32;
        read_bits_or_return!(self.br, 1, forbidden_zero_bit);
        true_or_return!(forbidden_zero_bit == 0);
        read_bits_or_return!(self.br, 6, nalu.nal_unit_type);
        read_bits_or_return!(self.br, 6, nalu.nuh_layer_id);
        read_bits_or_return!(self.br, 3, nalu.nuh_temporal_id_plus1);

        // The two-byte NAL unit header may fall inside an encrypted subsample when
        // a CENC packager leaves only a minimal clear leader (as little as one
        // byte). In that case the header bits read above are ciphertext, so
        // validating them by value would spuriously reject a valid stream. Only
        // validate when the header is known to be in the clear; otherwise reset the
        // fields that live in the encrypted second header byte to safe defaults so
        // bogus values are not propagated downstream (they are re-parsed after
        // decryption).
        if !self.is_nalu_header_encrypted(data_start, data.len()) {
            in_range_if_or_return!(nalu.nuh_layer_id, 0, 62, self.validate_extended_bitstream);
            true_or_return!(nalu.nuh_temporal_id_plus1 != 0);
        } else {
            nalu.nuh_layer_id = 0;
            nalu.nuh_temporal_id_plus1 = 1;
        }

        self.previous_nalu_range.clear();
        self.previous_nalu_range
            .add(data_start, data_start + data.len());
        H265NaluResult::Ok
    }

    /// Returns the subsamples of the NAL unit last returned by
    /// [`H265NaluParser::advance_to_next_nalu`]. The C++ code `DCHECK`s that
    /// such a NAL unit exists. Here the result is empty when it does not.
    pub fn get_current_subsamples(&self) -> Vec<SubsampleEntry> {
        debug_assert_eq!(self.previous_nalu_range.size(), 1);
        let intersection = self
            .encrypted_ranges
            .intersection_with(&self.previous_nalu_range);
        match (
            self.previous_nalu_range.start(0),
            self.previous_nalu_range.end(0),
        ) {
            (Some(start), Some(end)) => {
                encrypted_ranges_to_subsample_entry(start, end, &intersection)
            }
            _ => Vec::new(),
        }
    }

    /// Whether the extended bitstream checks are on.
    pub fn validate_extended_bitstream(&self) -> bool {
        self.validate_extended_bitstream
    }

    /// The bit reader, which C++ subclasses use as `br_`.
    pub fn bit_reader(&mut self) -> &mut H264BitReader<'a> {
        &mut self.br
    }

    /// Moves the stream past its first `count` bytes.
    fn advance_stream(&mut self, count: usize) {
        self.stream = self.stream.get(count..).unwrap_or_default();
        self.stream_offset += count;
    }

    /// Moves the stream to the beginning of the next NAL unit, that is, to its
    /// start code. Returns the size of the NAL unit including its start code,
    /// and the size of the start code, if a NAL unit is found.
    fn locate_nalu(&mut self) -> Option<(usize, usize)> {
        // Find the start code of the next NAL unit.
        let (nalu_start_off, annexb_start_code_size) = find_start_code_in_clear_ranges(
            self.stream,
            self.stream_offset,
            &self.encrypted_ranges,
        )?;

        // Move the stream to the beginning of the NAL unit (pointing at the start
        // code).
        self.advance_stream(nalu_start_off);
        if self.stream.len() <= annexb_start_code_size {
            // End of stream.
            return None;
        }

        // Find the start code of the next NAL unit. If it is found,
        // `nalu_size_without_start_code` is the number of bytes from after this start
        // code to before the next one. If it is not found, the NAL unit is still
        // valid, since some bytes are left after the first start code: all the
        // remaining bytes belong to the current NAL unit.
        let rest = self
            .stream
            .get(annexb_start_code_size..)
            .unwrap_or_default();
        let nalu_size_without_start_code = match find_start_code_in_clear_ranges(
            rest,
            self.stream_offset + annexb_start_code_size,
            &self.encrypted_ranges,
        ) {
            Some((offset, _)) => offset,
            None => self.stream.len() - annexb_start_code_size,
        };
        Some((
            nalu_size_without_start_code + annexb_start_code_size,
            annexb_start_code_size,
        ))
    }

    /// Whether the two-byte NAL unit header at `start` (of `len` bytes, as an
    /// absolute offset) overlaps an encrypted range. When it does, the header bits
    /// are ciphertext and must not be validated by value.
    fn is_nalu_header_encrypted(&self, start: usize, len: usize) -> bool {
        if self.encrypted_ranges.is_empty() || len < 2 {
            return false;
        }
        let mut header_range = Ranges::default();
        header_range.add(start, start + 2);
        !self
            .encrypted_ranges
            .intersection_with(&header_range)
            .is_empty()
    }
}

/// Finds the first start code in `data` that is not inside an encrypted range.
/// `base` is the absolute offset of `data[0]` in the stream, and
/// `encrypted_ranges` holds absolute offsets. Returns the offset of the start
/// code in `data` and its size.
///
/// This is `H264Parser::FindStartCodeInClearRanges`, which the H.264 parser
/// does not expose in Rust.
fn find_start_code_in_clear_ranges(
    data: &[u8],
    base: usize,
    encrypted_ranges: &Ranges<usize>,
) -> Option<(usize, usize)> {
    if encrypted_ranges.size() == 0 {
        return find_start_code(data);
    }

    let mut offset_temp = 0usize;
    let mut offset;
    let mut start_code_size;
    loop {
        let (found_offset, found_size) = find_start_code(data.get(offset_temp..)?)?;
        offset = found_offset;
        start_code_size = found_size;

        // A range that holds the start code and the one byte needed to read the NAL
        // unit type.
        let start_code_start = base + offset_temp + offset;
        let mut start_code_range = Ranges::default();
        start_code_range.add(start_code_start, start_code_start + start_code_size + 1);

        if !encrypted_ranges
            .intersection_with(&start_code_range)
            .is_empty()
        {
            // The start code is inside an encrypted section, so look for another one.
            start_code_size = 0;
            offset_temp += (offset + 1).min(data.len());
        }
        if start_code_size != 0 {
            break;
        }
    }

    // Include the data that was skipped over.
    Some((offset_temp + offset, start_code_size))
}

#[cfg(test)]
mod tests {
    use super::*;

    // `RawHevcStreamFileParsing` (bear.hevc and bbb.hevc) is not ported: those test
    // streams are not in this repository. See the crate documentation.

    #[test]
    fn get_current_subsamples_normal() {
        let stream = [
            // First NALU.
            // Clear bytes = 5.
            0x00, 0x00, 0x01, // start code.
            0x28, 0x01, // Nalu type = 20, IDR slice.
            // Below is bogus data.
            // Encrypted bytes = 15.
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
            0x06, // Clear bytes = 5.
            0x07, 0x00, 0x01, 0x02, 0x03,
            // Encrypted until next NALU. Encrypted bytes = 20.
            0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
            // Note that this is still in the encrypted region but looks like a start
            // code.
            0x00, 0x00, 0x01, 0x03, 0x04, 0x05, 0x06, 0x07,
            // Second NALU. Completely clear.
            // Clear bytes = 11.
            0x00, 0x00, 0x01, // start code.
            0x42, 0x01, // nalu type = 33, SPS.
            // Bogus data.
            0xff, 0xfe, 0xfd, 0xee, 0x12, 0x33,
        ];
        let subsamples = [
            SubsampleEntry::new(5, 15),
            SubsampleEntry::new(5, 20),
            SubsampleEntry::new(11, 0),
        ];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_encrypted_stream(&stream, &subsamples);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::IDR_N_LP);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 2);
        // The NALU data starts from the NALU header, i.e. does not include the
        // start code.
        assert_eq!(nalu_subsamples[0].clear_bytes, 2);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 15);
        assert_eq!(nalu_subsamples[1].clear_bytes, 5);
        assert_eq!(nalu_subsamples[1].cypher_bytes, 20);

        // Make sure that it reached the next NALU.
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::SPS_NUT);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 1);
        assert_eq!(nalu_subsamples[0].clear_bytes, 8);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 0);
    }

    #[test]
    fn get_current_subsamples_subsample_not_starting_at_nalu_boundary() {
        let stream = [
            // First NALU.
            // Clear bytes = 5.
            0x00, 0x00, 0x01, // start code.
            0x28, 0x01, // Nalu type = 20, IDR slice.
            // Below is bogus data.
            // Encrypted bytes = 24.
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
            0x06, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
            // Clear bytes = 19. The rest is in the clear. Note that this is not at
            // a NALU boundary and a NALU starts below.
            0xaa, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
            // Second NALU. Completely clear.
            0x00, 0x00, 0x01, // start code.
            0x42, 0x01, // nalu type = 33, SPS.
            // Bogus data.
            0xff, 0xfe, 0xfd, 0xee, 0x12, 0x33,
        ];
        let subsamples = [SubsampleEntry::new(5, 24), SubsampleEntry::new(19, 0)];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_encrypted_stream(&stream, &subsamples);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::IDR_N_LP);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 2);
        assert_eq!(nalu_subsamples[0].clear_bytes, 2);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 24);
        assert_eq!(nalu_subsamples[1].clear_bytes, 8);
        assert_eq!(nalu_subsamples[1].cypher_bytes, 0);

        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::SPS_NUT);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 1);
        assert_eq!(nalu_subsamples[0].clear_bytes, 8);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 0);
    }

    #[test]
    fn encrypted_second_header_byte_skips_validation() {
        let stream = [
            0x00, 0x00, 0x01, // start code.
            0x28, // header byte 1: nal unit type = 20, IDR slice.
            0x00, // header byte 2: nuh_temporal_id_plus1 == 0.
            0x01, 0x02, 0x03, // bogus encrypted payload.
        ];
        let subsamples = [SubsampleEntry::new(4, 4)];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_encrypted_stream(&stream, &subsamples);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::IDR_N_LP);
        assert_eq!(nalu.nuh_layer_id, 0);
        assert_eq!(nalu.nuh_temporal_id_plus1, 1);
    }

    #[test]
    fn clear_second_header_byte_still_validated() {
        let stream = [
            0x00, 0x00, 0x01, // start code.
            0x28, // header byte 1: nal unit type = 20, IDR slice.
            0x00, // header byte 2: nuh_temporal_id_plus1 == 0.
            0x01, 0x02, 0x03, // bogus payload.
        ];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_stream(&stream);
        let mut nalu = H265Nalu::default();
        assert_eq!(
            parser.advance_to_next_nalu(&mut nalu),
            H265NaluResult::InvalidStream
        );
    }

    #[test]
    fn get_current_subsamples_cypher_bytes_exceed_stream() {
        let stream = [
            0x00, 0x00, 0x01, 0x28, 0x01, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18,
            0x19,
        ];
        let subsamples = [SubsampleEntry::new(5, u32::MAX)];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_encrypted_stream(&stream, &subsamples);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::IDR_N_LP);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 1);
        assert_eq!(nalu_subsamples[0].clear_bytes, 2);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 10);
        assert_eq!(
            parser.advance_to_next_nalu(&mut nalu),
            H265NaluResult::EndOfStream
        );
    }

    #[test]
    fn get_current_subsamples_clear_bytes_exceed_stream() {
        let stream = [0x00, 0x00, 0x01, 0x28, 0x01, 0x10, 0x11, 0x12, 0x13];
        let subsamples = [SubsampleEntry::new(u32::MAX, u32::MAX)];
        let mut parser = H265NaluParser::new(&FeatureList::default());
        parser.set_encrypted_stream(&stream, &subsamples);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        assert_eq!(nalu.nal_unit_type, H265Nalu::IDR_N_LP);
        let nalu_subsamples = parser.get_current_subsamples();
        assert_eq!(nalu_subsamples.len(), 1);
        assert_eq!(nalu_subsamples[0].clear_bytes, 6);
        assert_eq!(nalu_subsamples[0].cypher_bytes, 0);
    }
}
