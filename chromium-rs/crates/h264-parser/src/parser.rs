// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! H.264 Annex-B stream parser (chapters 7 and Annex B of the spec).
//!
//! Ported from `media/parsers/h264_parser.{h,cc}`. See the crate documentation
//! for what is left out.
//!
//! The parser keeps the SPSs and PPSs it has seen. Each parse function reads
//! from the NAL unit most recently returned by `advance_to_next_nalu`.

use std::collections::BTreeMap;

use media_base_s3::subsample_entry::{encrypted_ranges_to_subsample_entry, SubsampleEntry};
use media_base_s4::ranges::Ranges;

use crate::bit_reader::H264BitReader;
use crate::types::{
    nal_unit_type, profile_idc, H264DecRefPicMarking, H264Error, H264ModificationOfPicNum,
    H264Nalu, H264Pps, H264Result, H264SeiMessage, H264SeiRecoveryPoint, H264SliceHeader, H264Sps,
    H264WeightingFactors, SeiContentLightLevelInfo, SeiMasteringDisplayInfo,
    SeiUserDataRegisteredT35,
};

/// Default scaling lists (Table 7-3 and 7-4).
const DEFAULT_4X4_INTRA: [u8; 16] = [
    6, 13, 13, 20, 20, 20, 28, 28, 28, 28, 32, 32, 32, 37, 37, 42,
];
const DEFAULT_4X4_INTER: [u8; 16] = [
    10, 14, 14, 20, 20, 20, 24, 24, 24, 24, 27, 27, 27, 30, 30, 34,
];
const DEFAULT_8X8_INTRA: [u8; 64] = [
    6, 10, 10, 13, 11, 13, 16, 16, 16, 16, 18, 18, 18, 18, 18, 23, 23, 23, 23, 23, 23, 25, 25, 25,
    25, 25, 25, 25, 27, 27, 27, 27, 27, 27, 27, 27, 29, 29, 29, 29, 29, 29, 29, 31, 31, 31, 31, 31,
    31, 33, 33, 33, 33, 33, 36, 36, 36, 36, 38, 38, 38, 40, 40, 42,
];
const DEFAULT_8X8_INTER: [u8; 64] = [
    9, 13, 13, 15, 13, 15, 17, 17, 17, 17, 19, 19, 19, 19, 19, 21, 21, 21, 21, 21, 21, 22, 22, 22,
    22, 22, 22, 22, 24, 24, 24, 24, 24, 24, 24, 24, 25, 25, 25, 25, 25, 25, 25, 27, 27, 27, 27, 27,
    27, 28, 28, 28, 28, 28, 30, 30, 30, 30, 32, 32, 32, 33, 33, 35,
];

/// Table E-1: sample aspect ratio width and height for `aspect_ratio_idc`.
const SAR_WIDTH: [i32; 17] = [
    0, 1, 12, 10, 16, 40, 24, 20, 32, 80, 18, 15, 64, 160, 4, 3, 2,
];
const SAR_HEIGHT: [i32; 17] = [
    0, 1, 11, 11, 11, 33, 11, 11, 11, 33, 11, 11, 33, 99, 3, 2, 1,
];

/// `aspect_ratio_idc` value that means an explicit SAR follows.
const EXTENDED_SAR: u8 = 255;

/// Parser for an Annex-B H.264 byte stream.
#[derive(Debug, Default)]
pub struct H264Parser<'a> {
    /// The stream bytes not yet consumed. Starts at the next start code.
    stream: &'a [u8],
    /// Bit reader positioned in the NAL unit most recently returned.
    br: H264BitReader<'a>,
    /// Where `stream` starts in the slice that was given to the parser. The
    /// ranges below use positions in that slice.
    position: usize,
    /// The encrypted parts of the stream.
    encrypted_ranges: Ranges<usize>,
    /// The NAL unit most recently returned, without its start code.
    previous_nalu_range: Option<(usize, usize)>,
    active_spses: BTreeMap<i32, H264Sps>,
    active_ppses: BTreeMap<i32, H264Pps>,
}

impl<'a> H264Parser<'a> {
    /// Creates a parser with no stream and no parameter sets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the stream. Stored SPSs and PPSs are kept.
    pub fn reset(&mut self) {
        self.stream = &[];
        self.position = 0;
        self.encrypted_ranges = Ranges::default();
        self.previous_nalu_range = None;
    }

    /// Sets the stream to parse.
    pub fn set_stream(&mut self, stream: &'a [u8]) {
        self.set_encrypted_stream(stream, &[]);
    }

    /// Sets a stream of which `subsamples` says what is encrypted. Start codes
    /// in encrypted parts are ignored. Subsamples that go past the end of the
    /// stream are cut off there.
    pub fn set_encrypted_stream(&mut self, stream: &'a [u8], subsamples: &[SubsampleEntry]) {
        self.reset();
        self.stream = stream;
        let mut position = 0usize;
        for subsample in subsamples {
            if position >= stream.len() {
                break;
            }
            let start = position
                .saturating_add(subsample.clear_bytes as usize)
                .min(stream.len());
            let end = start
                .saturating_add(subsample.cypher_bytes as usize)
                .min(stream.len());
            self.encrypted_ranges.add(start, end);
            position = end;
        }
    }

    /// The subsamples of the NAL unit most recently returned by
    /// `advance_to_next_nalu`, without its start code. Empty if there is no
    /// such NAL unit.
    pub fn current_subsamples(&self) -> Vec<SubsampleEntry> {
        let Some((start, end)) = self.previous_nalu_range else {
            return Vec::new();
        };
        let mut nalu_range = Ranges::default();
        nalu_range.add(start, end);
        let encrypted = self.encrypted_ranges.intersection_with(&nalu_range);
        encrypted_ranges_to_subsample_entry(start, end, &encrypted)
    }

    /// Finds the next NAL unit and reads its header.
    ///
    /// The bit reader is left at the start of the NAL unit, so the parse
    /// functions below read it. Calling this again skips the current NAL unit
    /// if the caller does not parse it.
    ///
    /// Returns `EndOfStream` when no more NAL units are found. It also does so
    /// for an empty NAL unit (two start codes with nothing between them), as
    /// in the C++, which ends the parse at that point. Returns `InvalidStream`
    /// if the forbidden zero bit is set. Either way the parser has moved past
    /// the NAL unit.
    pub fn advance_to_next_nalu(&mut self) -> H264Result<H264Nalu<'a>> {
        let Some((total, start_code_size)) = self.locate_nalu() else {
            self.stream = &[];
            return Err(H264Error::EndOfStream);
        };
        let stream = self.stream;
        let (Some(data), Some(rest)) = (stream.get(start_code_size..total), stream.get(total..))
        else {
            self.stream = &[];
            return Err(H264Error::EndOfStream);
        };
        // An empty NAL unit ends parsing, as in the C++.
        let Some(br) = H264BitReader::new(data) else {
            self.stream = &[];
            return Err(H264Error::EndOfStream);
        };
        self.br = br;
        // Move past this NAL unit. The bit reader holds the rest.
        self.stream = rest;
        let nalu_start = self.position.saturating_add(start_code_size);
        self.position = self.position.saturating_add(total);

        // The forbidden_zero_bit must be 0.
        if bits(&mut self.br, 1)? != 0 {
            return Err(H264Error::InvalidStream);
        }
        let nal_ref_idc =
            u8::try_from(bits(&mut self.br, 2)?).map_err(|_| H264Error::InvalidStream)?;
        let nal_unit_type =
            u8::try_from(bits(&mut self.br, 5)?).map_err(|_| H264Error::InvalidStream)?;
        self.previous_nalu_range = Some((nalu_start, self.position));
        Ok(H264Nalu {
            data,
            nal_ref_idc,
            nal_unit_type,
        })
    }

    /// Moves `self.stream` to the next start code and returns the size of the
    /// NAL unit (including its start code) and the start code size.
    fn locate_nalu(&mut self) -> Option<(usize, usize)> {
        let (start, start_code_size) =
            find_start_code_in_clear_ranges(self.stream, self.position, &self.encrypted_ranges)?;
        self.stream = self.stream.get(start..)?;
        self.position = self.position.saturating_add(start);
        // Stop if there are only bytes left for the start code.
        if self.stream.len() <= start_code_size {
            return None;
        }
        let after_start_code = self.stream.get(start_code_size..)?;
        // If there is no following start code, the NAL unit runs to the end.
        let body_size = find_start_code_in_clear_ranges(
            after_start_code,
            self.position.saturating_add(start_code_size),
            &self.encrypted_ranges,
        )
        .map_or(after_start_code.len(), |(offset, _)| offset);
        Some((body_size.checked_add(start_code_size)?, start_code_size))
    }

    /// Parses an SPS from the current NAL unit and stores it, replacing any
    /// SPS with the same id. Returns the id.
    ///
    /// Any PPS that refers to an SPS which changes is removed, because its
    /// validation no longer holds.
    pub fn parse_sps(&mut self) -> H264Result<i32> {
        let sps = parse_sps_body(&mut self.br)?;
        let sps_id = sps.seq_parameter_set_id;
        if self.active_spses.get(&sps_id) != Some(&sps) {
            self.active_ppses
                .retain(|_, pps| pps.seq_parameter_set_id != sps_id);
        }
        self.active_spses.insert(sps_id, sps);
        Ok(sps_id)
    }

    /// Parses a PPS from the current NAL unit and stores it, replacing any
    /// PPS with the same id. The referenced SPS must already be stored.
    /// Returns the id.
    pub fn parse_pps(&mut self) -> H264Result<i32> {
        let pps_id = ue(&mut self.br)?;
        in_range(pps_id, 0, 255)?;
        let sps_id = ue(&mut self.br)?;
        check(sps_id < 32)?;
        let sps = self
            .active_spses
            .get(&sps_id)
            .ok_or(H264Error::InvalidStream)?;
        let encryption = PpsEncryption {
            encrypted_ranges: &self.encrypted_ranges,
            nalu_end: self.previous_nalu_range.map(|(_, end)| end),
        };
        let pps = parse_pps_body(&mut self.br, sps, pps_id, sps_id, &encryption)?;
        self.active_ppses.insert(pps_id, pps);
        Ok(pps_id)
    }

    /// Parses only the SPS id of an SPS extension NAL unit (7.3.2.1.2).
    pub fn parse_sps_ext(&mut self) -> H264Result<i32> {
        let sps_id = ue(&mut self.br)?;
        check(sps_id < 32)?;
        Ok(sps_id)
    }

    /// Returns the stored SPS with `sps_id`.
    pub fn sps(&self, sps_id: i32) -> Option<&H264Sps> {
        self.active_spses.get(&sps_id)
    }

    /// Returns the stored PPS with `pps_id`.
    pub fn pps(&self, pps_id: i32) -> Option<&H264Pps> {
        self.active_ppses.get(&pps_id)
    }

    /// Parses a slice header from the current NAL unit. `nalu` must be the
    /// unit most recently returned by `advance_to_next_nalu`.
    pub fn parse_slice_header(&mut self, nalu: &H264Nalu<'_>) -> H264Result<H264SliceHeader> {
        let mut shdr = H264SliceHeader {
            idr_pic_flag: nalu.nal_unit_type == nal_unit_type::IDR_SLICE,
            nal_ref_idc: nalu.nal_ref_idc,
            nalu_size: nalu.data.len(),
            ..Default::default()
        };
        shdr.first_mb_in_slice = ue(&mut self.br)?;
        shdr.slice_type = ue(&mut self.br)?;
        check(shdr.slice_type < 10)?;
        shdr.pic_parameter_set_id = ue(&mut self.br)?;
        let pps = self
            .active_ppses
            .get(&shdr.pic_parameter_set_id)
            .ok_or(H264Error::InvalidStream)?;
        let sps = self
            .active_spses
            .get(&pps.seq_parameter_set_id)
            .ok_or(H264Error::InvalidStream)?;
        parse_slice_header_body(&mut self.br, nalu.nal_unit_type, sps, pps, &mut shdr)?;
        Ok(shdr)
    }

    /// Parses the SEI messages in the current NAL unit (7.3.2.3).
    ///
    /// Only recovery point, content light level, mastering display and
    /// registered T.35 messages are returned. Other payload types are skipped.
    pub fn parse_sei(&mut self) -> H264Result<Vec<H264SeiMessage>> {
        // The spec does not bound the number of messages, so set a limit.
        const MAX_PARSED_SEI_MESSAGES: usize = 64;
        let br = &mut self.br;
        let mut msgs = Vec::new();
        let mut num_parsed = 0usize;
        loop {
            let sei_type = read_sei_varint(br)?;
            let payload_size = read_sei_varint(br)?;
            let initial_bits = payload_size
                .checked_mul(8)
                .ok_or(H264Error::InvalidStream)?;
            let mut num_bits_remain = initial_bits;

            let msg = match sei_type {
                // user_data_registered_itu_t_t35.
                4 => Some(parse_sei_t35(br, &mut num_bits_remain)?),
                // recovery_point.
                6 => Some(parse_sei_recovery_point(br, &mut num_bits_remain)?),
                // content_light_level_info.
                144 => Some(parse_sei_content_light_level(br, &mut num_bits_remain)?),
                // mastering_display_colour_volume.
                137 => Some(parse_sei_mastering_display(br, &mut num_bits_remain)?),
                _ => None,
            };

            check(num_bits_remain >= 0)?;
            if num_bits_remain > 0 {
                let skip =
                    usize::try_from(num_bits_remain).map_err(|_| H264Error::InvalidStream)?;
                skip_bits(br, skip)?;
            }
            // Only messages whose bits were read are returned.
            if let Some(msg) = msg.filter(|_| num_bits_remain < initial_bits) {
                msgs.push(msg);
            }

            num_parsed += 1;
            if num_parsed > MAX_PARSED_SEI_MESSAGES {
                return Err(H264Error::InvalidStream);
            }
            if !br.has_more_rbsp_data() {
                break;
            }
        }
        Ok(msgs)
    }
}

/// Parses all NAL units in an Annex-B stream.
///
/// Returns `InvalidStream` if a NAL unit header is invalid.
pub fn parse_nalus(stream: &[u8]) -> H264Result<Vec<H264Nalu<'_>>> {
    let mut parser = H264Parser::new();
    parser.set_stream(stream);
    let mut nalus = Vec::new();
    loop {
        match parser.advance_to_next_nalu() {
            Ok(nalu) => nalus.push(nalu),
            Err(H264Error::EndOfStream) => return Ok(nalus),
            Err(err) => return Err(err),
        }
    }
}

/// Finds the first start code in `data`.
///
/// Returns `(offset, start_code_size)`, where `start_code_size` is 3 or 4.
/// A four-byte start code is reported from its leading zero byte. Returns
/// `None` if there is no start code.
pub fn find_start_code(data: &[u8]) -> Option<(usize, usize)> {
    let mut search_from = 2usize;
    loop {
        let tail = data.get(search_from..)?;
        // The 0x01 of the start code is the first byte worth searching for.
        let one = search_from + tail.iter().position(|&b| b == 1)?;
        let offset = one.checked_sub(2)?;
        if data.get(offset..one) == Some(&[0, 0][..]) {
            let mut start = offset;
            let mut size = 3;
            if start > 0 && data.get(start - 1) == Some(&0) {
                start -= 1;
                size += 1;
            }
            return Some((start, size));
        }
        search_from = one + 1;
    }
}

/// Finds the first start code of `data` that is not encrypted. `position` is
/// where `data` starts in the positions of `encrypted_ranges`.
///
/// A start code counts as encrypted if any of its bytes, or the byte after it
/// with the NAL unit type, is encrypted.
fn find_start_code_in_clear_ranges(
    data: &[u8],
    position: usize,
    encrypted_ranges: &Ranges<usize>,
) -> Option<(usize, usize)> {
    let mut skipped = 0usize;
    loop {
        let (offset, start_code_size) = find_start_code(data.get(skipped..)?)?;
        let offset = skipped.checked_add(offset)?;
        let start = position.checked_add(offset)?;
        let end = start.checked_add(start_code_size)?.checked_add(1)?;
        if !is_encrypted(encrypted_ranges, start, end) {
            return Some((offset, start_code_size));
        }
        skipped = offset.checked_add(1)?;
    }
}

/// Whether any byte from `start` to `end` is encrypted.
fn is_encrypted(encrypted_ranges: &Ranges<usize>, start: usize, end: usize) -> bool {
    if encrypted_ranges.is_empty() {
        return false;
    }
    let mut range = Ranges::default();
    range.add(start, end);
    !encrypted_ranges.intersection_with(&range).is_empty()
}

/// What `parse_pps_body` needs to know whether the end of a PPS is encrypted.
struct PpsEncryption<'a> {
    encrypted_ranges: &'a Ranges<usize>,
    /// The position after the NAL unit.
    nalu_end: Option<usize>,
}

impl PpsEncryption<'_> {
    /// Whether the next byte to read is encrypted.
    fn is_next_byte_encrypted(&self, br: &H264BitReader<'_>) -> bool {
        self.nalu_end
            .and_then(|end| end.checked_sub(br.num_bits_left() / 8))
            .is_some_and(|next| is_encrypted(self.encrypted_ranges, next, next.saturating_add(1)))
    }
}

// Bit reading helpers. They turn a failed read into the parser's error type.

fn bits(br: &mut H264BitReader<'_>, num_bits: usize) -> H264Result<u32> {
    br.read_bits(num_bits).ok_or(H264Error::InvalidStream)
}

fn bits_i32(br: &mut H264BitReader<'_>, num_bits: usize) -> H264Result<i32> {
    i32::try_from(bits(br, num_bits)?).map_err(|_| H264Error::InvalidStream)
}

fn byte_bits(br: &mut H264BitReader<'_>, num_bits: usize) -> H264Result<u8> {
    u8::try_from(bits(br, num_bits)?).map_err(|_| H264Error::InvalidStream)
}

/// Reads `u(v)` with `log2_minus4 + 4` bits, as used for frame_num and POC.
fn bits_plus4(br: &mut H264BitReader<'_>, log2_minus4: i32) -> H264Result<i32> {
    let num_bits = log2_minus4.checked_add(4).ok_or(H264Error::InvalidStream)?;
    let num_bits = usize::try_from(num_bits).map_err(|_| H264Error::InvalidStream)?;
    bits_i32(br, num_bits)
}

fn flag(br: &mut H264BitReader<'_>) -> H264Result<bool> {
    Ok(bits(br, 1)? != 0)
}

fn ue(br: &mut H264BitReader<'_>) -> H264Result<i32> {
    let value = br.read_ue().ok_or(H264Error::InvalidStream)?;
    i32::try_from(value).map_err(|_| H264Error::InvalidStream)
}

fn se(br: &mut H264BitReader<'_>) -> H264Result<i32> {
    br.read_se().ok_or(H264Error::InvalidStream)
}

fn skip_bits(br: &mut H264BitReader<'_>, mut num_bits: usize) -> H264Result<()> {
    while num_bits > 0 {
        let chunk = num_bits.min(16);
        bits(br, chunk)?;
        num_bits -= chunk;
    }
    Ok(())
}

fn check(condition: bool) -> H264Result<()> {
    if condition {
        Ok(())
    } else {
        Err(H264Error::InvalidStream)
    }
}

fn in_range(value: i32, min: i32, max: i32) -> H264Result<()> {
    check((min..=max).contains(&value))
}

fn unsupported(condition: bool) -> H264Result<()> {
    if condition {
        Err(H264Error::UnsupportedStream)
    } else {
        Ok(())
    }
}

/// Returns the number of bits consumed since the given position, excluding
/// emulation-prevention bytes.
fn consumed_bits(
    br: &H264BitReader<'_>,
    bits_at_start: usize,
    epb_at_start: usize,
) -> H264Result<usize> {
    let consumed = bits_at_start
        .checked_sub(br.num_bits_left())
        .ok_or(H264Error::InvalidStream)?;
    let epb = br
        .num_emulation_prevention_bytes_read()
        .checked_sub(epb_at_start)
        .ok_or(H264Error::InvalidStream)?;
    consumed
        .checked_sub(epb.checked_mul(8).ok_or(H264Error::InvalidStream)?)
        .ok_or(H264Error::InvalidStream)
}

// SEI helpers.

/// Reads a SEI payload type or size: a run of 0xff bytes plus a final byte.
fn read_sei_varint(br: &mut H264BitReader<'_>) -> H264Result<i32> {
    let mut value: i32 = 0;
    let mut byte = bits(br, 8)?;
    while byte == 0xff {
        value = value.checked_add(255).ok_or(H264Error::InvalidStream)?;
        byte = bits(br, 8)?;
    }
    let last = i32::try_from(byte).map_err(|_| H264Error::InvalidStream)?;
    value.checked_add(last).ok_or(H264Error::InvalidStream)
}

/// Reads `num_bits` bits and subtracts them from `num_bits_remain`.
fn read_minus(
    br: &mut H264BitReader<'_>,
    num_bits: usize,
    num_bits_remain: &mut i32,
) -> H264Result<u32> {
    let value = bits(br, num_bits)?;
    let used = i32::try_from(num_bits).map_err(|_| H264Error::InvalidStream)?;
    *num_bits_remain = num_bits_remain
        .checked_sub(used)
        .ok_or(H264Error::InvalidStream)?;
    Ok(value)
}

fn read_flag_minus(br: &mut H264BitReader<'_>, num_bits_remain: &mut i32) -> H264Result<bool> {
    Ok(read_minus(br, 1, num_bits_remain)? != 0)
}

fn parse_sei_t35(
    br: &mut H264BitReader<'_>,
    num_bits_remain: &mut i32,
) -> H264Result<H264SeiMessage> {
    let mut msg = SeiUserDataRegisteredT35 {
        country_code: u8::try_from(read_minus(br, 8, num_bits_remain)?)
            .map_err(|_| H264Error::InvalidStream)?,
        ..Default::default()
    };
    if msg.country_code == 0xff {
        msg.country_code_extension_byte = u8::try_from(read_minus(br, 8, num_bits_remain)?)
            .map_err(|_| H264Error::InvalidStream)?;
    }
    check(*num_bits_remain >= 0)?;
    let payload_bytes =
        usize::try_from(*num_bits_remain / 8).map_err(|_| H264Error::InvalidStream)?;
    // Grow the payload as bytes are read. The size comes from the stream, so
    // preallocating it would let a short stream claim a large allocation.
    for _ in 0..payload_bytes {
        msg.payload.push(
            u8::try_from(read_minus(br, 8, num_bits_remain)?)
                .map_err(|_| H264Error::InvalidStream)?,
        );
    }
    Ok(H264SeiMessage::UserDataRegisteredT35(msg))
}

fn parse_sei_recovery_point(
    br: &mut H264BitReader<'_>,
    num_bits_remain: &mut i32,
) -> H264Result<H264SeiMessage> {
    let (value, bits_used) = br
        .read_ue_with_bit_count()
        .ok_or(H264Error::InvalidStream)?;
    let used = i32::try_from(bits_used).map_err(|_| H264Error::InvalidStream)?;
    *num_bits_remain = num_bits_remain
        .checked_sub(used)
        .ok_or(H264Error::InvalidStream)?;
    let mut point = H264SeiRecoveryPoint {
        recovery_frame_cnt: i32::try_from(value).map_err(|_| H264Error::InvalidStream)?,
        ..Default::default()
    };
    in_range(point.recovery_frame_cnt, 0, 65535)?;
    point.exact_match_flag = read_flag_minus(br, num_bits_remain)?;
    point.broken_link_flag = read_flag_minus(br, num_bits_remain)?;
    point.changing_slice_group_idc =
        i32::try_from(read_minus(br, 2, num_bits_remain)?).map_err(|_| H264Error::InvalidStream)?;
    in_range(point.changing_slice_group_idc, 0, 2)?;
    Ok(H264SeiMessage::RecoveryPoint(point))
}

fn parse_sei_content_light_level(
    br: &mut H264BitReader<'_>,
    num_bits_remain: &mut i32,
) -> H264Result<H264SeiMessage> {
    let max_content_light_level = u16::try_from(read_minus(br, 16, num_bits_remain)?)
        .map_err(|_| H264Error::InvalidStream)?;
    let max_picture_average_light_level = u16::try_from(read_minus(br, 16, num_bits_remain)?)
        .map_err(|_| H264Error::InvalidStream)?;
    Ok(H264SeiMessage::ContentLightLevelInfo(
        SeiContentLightLevelInfo {
            max_content_light_level,
            max_picture_average_light_level,
        },
    ))
}

fn parse_sei_mastering_display(
    br: &mut H264BitReader<'_>,
    num_bits_remain: &mut i32,
) -> H264Result<H264SeiMessage> {
    let mut info = SeiMasteringDisplayInfo::default();
    for primary in info.display_primaries.iter_mut() {
        for component in primary.iter_mut() {
            *component = u16::try_from(read_minus(br, 16, num_bits_remain)?)
                .map_err(|_| H264Error::InvalidStream)?;
        }
    }
    for point in info.white_points.iter_mut() {
        *point = u16::try_from(read_minus(br, 16, num_bits_remain)?)
            .map_err(|_| H264Error::InvalidStream)?;
    }
    // The 32-bit luminance values are coded as 31 bits and a final bit, which
    // is the least significant bit.
    let max_high = read_minus(br, 31, num_bits_remain)?;
    let max_low = read_minus(br, 1, num_bits_remain)?;
    info.max_luminance = (max_high << 1) | (max_low & 1);
    let min_high = read_minus(br, 31, num_bits_remain)?;
    let min_low = read_minus(br, 1, num_bits_remain)?;
    info.min_luminance = (min_high << 1) | (min_low & 1);
    Ok(H264SeiMessage::MasteringDisplayInfo(info))
}

// Scaling lists (7.3.2.1.1.1 and 7.4.2.1.1).

/// Parses one scaling list into `list`. Returns true if the default list
/// should be used instead.
fn parse_scaling_list(br: &mut H264BitReader<'_>, list: &mut [u8]) -> H264Result<bool> {
    let mut last_scale: i32 = 8;
    let mut next_scale: i32 = 8;
    for (j, entry) in list.iter_mut().enumerate() {
        if next_scale != 0 {
            let delta_scale = se(br)?;
            in_range(delta_scale, -128, 127)?;
            next_scale = (last_scale + delta_scale + 256) & 0xff;
            if j == 0 && next_scale == 0 {
                return Ok(true);
            }
        }
        let value = if next_scale == 0 {
            last_scale
        } else {
            next_scale
        };
        *entry = u8::try_from(value).map_err(|_| H264Error::InvalidStream)?;
        last_scale = value;
    }
    Ok(false)
}

fn default_4x4(i: usize) -> [u8; 16] {
    if i < 3 {
        DEFAULT_4X4_INTRA
    } else {
        DEFAULT_4X4_INTER
    }
}

fn default_8x8(i: usize) -> [u8; 64] {
    if i.is_multiple_of(2) {
        DEFAULT_8X8_INTRA
    } else {
        DEFAULT_8X8_INTER
    }
}

/// Table 7-2 fallback for entry `i` of the 4x4 lists. Entries before `i`
/// must already be set.
fn fallback_4x4(i: usize, intra: [u8; 16], inter: [u8; 16], lists: &mut [[u8; 16]; 6]) {
    let value = match i {
        0 => intra,
        1 => lists[0],
        2 => lists[1],
        3 => inter,
        4 => lists[3],
        5 => lists[4],
        _ => return,
    };
    if let Some(slot) = lists.get_mut(i) {
        *slot = value;
    }
}

/// Table 7-2 fallback for entry `i` of the 8x8 lists. Entries before `i`
/// must already be set.
fn fallback_8x8(i: usize, intra: [u8; 64], inter: [u8; 64], lists: &mut [[u8; 64]; 6]) {
    let value = match i {
        0 => intra,
        1 => inter,
        2 => lists[0],
        3 => lists[1],
        4 => lists[2],
        5 => lists[3],
        _ => return,
    };
    if let Some(slot) = lists.get_mut(i) {
        *slot = value;
    }
}

fn parse_sps_scaling_lists(br: &mut H264BitReader<'_>, sps: &mut H264Sps) -> H264Result<()> {
    for i in 0..6 {
        if flag(br)? {
            let list = sps
                .scaling_list4x4
                .get_mut(i)
                .ok_or(H264Error::InvalidStream)?;
            if parse_scaling_list(br, list)? {
                *list = default_4x4(i);
            }
        } else {
            fallback_4x4(
                i,
                DEFAULT_4X4_INTRA,
                DEFAULT_4X4_INTER,
                &mut sps.scaling_list4x4,
            );
        }
    }
    let count_8x8: usize = if sps.chroma_format_idc != 3 { 2 } else { 6 };
    for i in 0..count_8x8 {
        if flag(br)? {
            let list = sps
                .scaling_list8x8
                .get_mut(i)
                .ok_or(H264Error::InvalidStream)?;
            if parse_scaling_list(br, list)? {
                *list = default_8x8(i);
            }
        } else {
            fallback_8x8(
                i,
                DEFAULT_8X8_INTRA,
                DEFAULT_8X8_INTER,
                &mut sps.scaling_list8x8,
            );
        }
    }
    Ok(())
}

fn parse_pps_scaling_lists(
    br: &mut H264BitReader<'_>,
    sps: &H264Sps,
    pps: &mut H264Pps,
) -> H264Result<()> {
    for i in 0..6 {
        if flag(br)? {
            let list = pps
                .scaling_list4x4
                .get_mut(i)
                .ok_or(H264Error::InvalidStream)?;
            if parse_scaling_list(br, list)? {
                *list = default_4x4(i);
            }
        } else if !sps.seq_scaling_matrix_present_flag {
            // Table 7-2 fallback rule A.
            fallback_4x4(
                i,
                DEFAULT_4X4_INTRA,
                DEFAULT_4X4_INTER,
                &mut pps.scaling_list4x4,
            );
        } else {
            // Table 7-2 fallback rule B.
            fallback_4x4(
                i,
                sps.scaling_list4x4[0],
                sps.scaling_list4x4[3],
                &mut pps.scaling_list4x4,
            );
        }
    }
    if pps.transform_8x8_mode_flag {
        let count_8x8: usize = if sps.chroma_format_idc != 3 { 2 } else { 6 };
        for i in 0..count_8x8 {
            if flag(br)? {
                let list = pps
                    .scaling_list8x8
                    .get_mut(i)
                    .ok_or(H264Error::InvalidStream)?;
                if parse_scaling_list(br, list)? {
                    *list = default_8x8(i);
                }
            } else if !sps.seq_scaling_matrix_present_flag {
                fallback_8x8(
                    i,
                    DEFAULT_8X8_INTRA,
                    DEFAULT_8X8_INTER,
                    &mut pps.scaling_list8x8,
                );
            } else {
                fallback_8x8(
                    i,
                    sps.scaling_list8x8[0],
                    sps.scaling_list8x8[1],
                    &mut pps.scaling_list8x8,
                );
            }
        }
    }
    Ok(())
}

// SPS (7.3.2.1.1).

fn parse_sps_body(br: &mut H264BitReader<'_>) -> H264Result<H264Sps> {
    let mut sps = H264Sps {
        profile_idc: byte_bits(br, 8)?,
        constraint_set0_flag: flag(br)?,
        constraint_set1_flag: flag(br)?,
        constraint_set2_flag: flag(br)?,
        constraint_set3_flag: flag(br)?,
        constraint_set4_flag: flag(br)?,
        constraint_set5_flag: flag(br)?,
        ..Default::default()
    };
    // reserved_zero_2bits.
    bits(br, 2)?;
    sps.level_idc = byte_bits(br, 8)?;
    sps.seq_parameter_set_id = ue(br)?;
    check(sps.seq_parameter_set_id < 32)?;

    let has_chroma_syntax = matches!(
        i32::from(sps.profile_idc),
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128
    );
    if has_chroma_syntax {
        sps.chroma_format_idc = ue(br)?;
        in_range(sps.chroma_format_idc, 0, 3)?;
        if sps.chroma_format_idc == 3 {
            sps.separate_colour_plane_flag = flag(br)?;
        }
        sps.bit_depth_luma_minus8 = ue(br)?;
        in_range(sps.bit_depth_luma_minus8, 0, 6)?;
        sps.bit_depth_chroma_minus8 = ue(br)?;
        in_range(sps.bit_depth_chroma_minus8, 0, 6)?;
        sps.qpprime_y_zero_transform_bypass_flag = flag(br)?;
        sps.seq_scaling_matrix_present_flag = flag(br)?;
        if sps.seq_scaling_matrix_present_flag {
            parse_sps_scaling_lists(br, &mut sps)?;
        } else {
            fill_default_seq_scaling_lists(&mut sps);
        }
    } else {
        sps.chroma_format_idc = 1;
        fill_default_seq_scaling_lists(&mut sps);
    }

    sps.chroma_array_type = if sps.separate_colour_plane_flag {
        0
    } else {
        sps.chroma_format_idc
    };

    sps.log2_max_frame_num_minus4 = ue(br)?;
    in_range(sps.log2_max_frame_num_minus4, 0, 12)?;
    sps.pic_order_cnt_type = ue(br)?;
    in_range(sps.pic_order_cnt_type, 0, 2)?;
    match sps.pic_order_cnt_type {
        0 => {
            sps.log2_max_pic_order_cnt_lsb_minus4 = ue(br)?;
            in_range(sps.log2_max_pic_order_cnt_lsb_minus4, 0, 12)?;
            sps.expected_delta_per_pic_order_cnt_cycle = 0;
        }
        1 => {
            sps.delta_pic_order_always_zero_flag = flag(br)?;
            sps.offset_for_non_ref_pic = se(br)?;
            sps.offset_for_top_to_bottom_field = se(br)?;
            sps.num_ref_frames_in_pic_order_cnt_cycle = ue(br)?;
            in_range(sps.num_ref_frames_in_pic_order_cnt_cycle, 0, 254)?;
            let cycle_len = usize::try_from(sps.num_ref_frames_in_pic_order_cnt_cycle)
                .map_err(|_| H264Error::InvalidStream)?;
            // Read every offset, then fail if their sum overflows.
            let mut offset_sum = Some(0i32);
            for offset in sps.offset_for_ref_frame.iter_mut().take(cycle_len) {
                let value = se(br)?;
                *offset = value;
                offset_sum = offset_sum.and_then(|sum| sum.checked_add(value));
            }
            sps.expected_delta_per_pic_order_cnt_cycle =
                offset_sum.ok_or(H264Error::InvalidStream)?;
        }
        _ => {}
    }

    sps.max_num_ref_frames = ue(br)?;
    in_range(sps.max_num_ref_frames, 0, 16)?;
    sps.gaps_in_frame_num_value_allowed_flag = flag(br)?;
    sps.pic_width_in_mbs_minus1 = ue(br)?;
    // Level 6.2 limits the width and height to 544 macroblocks.
    in_range(sps.pic_width_in_mbs_minus1, 0, 543)?;
    sps.pic_height_in_map_units_minus1 = ue(br)?;
    in_range(sps.pic_height_in_map_units_minus1, 0, 543)?;
    sps.frame_mbs_only_flag = flag(br)?;
    if !sps.frame_mbs_only_flag {
        sps.mb_adaptive_frame_field_flag = flag(br)?;
    }
    sps.direct_8x8_inference_flag = flag(br)?;
    sps.frame_cropping_flag = flag(br)?;
    if sps.frame_cropping_flag {
        sps.frame_crop_left_offset = ue(br)?;
        sps.frame_crop_right_offset = ue(br)?;
        sps.frame_crop_top_offset = ue(br)?;
        sps.frame_crop_bottom_offset = ue(br)?;
    }
    sps.vui_parameters_present_flag = flag(br)?;
    if sps.vui_parameters_present_flag {
        parse_vui_parameters(br, &mut sps)?;
    }
    Ok(sps)
}

fn fill_default_seq_scaling_lists(sps: &mut H264Sps) {
    for list in sps.scaling_list4x4.iter_mut() {
        list.fill(16);
    }
    for list in sps.scaling_list8x8.iter_mut() {
        list.fill(16);
    }
}

/// Parses `vui_parameters()` (E.1.1) into `sps`. Timing information and HRD
/// parameters are read and discarded, as in the C++.
fn parse_vui_parameters(br: &mut H264BitReader<'_>, sps: &mut H264Sps) -> H264Result<()> {
    if flag(br)? {
        // aspect_ratio_info_present_flag.
        let aspect_ratio_idc = byte_bits(br, 8)?;
        if aspect_ratio_idc == EXTENDED_SAR {
            sps.sar_width = bits_i32(br, 16)?;
            sps.sar_height = bits_i32(br, 16)?;
        } else {
            let idc = usize::from(aspect_ratio_idc);
            in_range(i32::from(aspect_ratio_idc), 0, 16)?;
            sps.sar_width = *SAR_WIDTH.get(idc).ok_or(H264Error::InvalidStream)?;
            sps.sar_height = *SAR_HEIGHT.get(idc).ok_or(H264Error::InvalidStream)?;
        }
    }
    // overscan_info_present_flag, which may be followed by a flag.
    if flag(br)? {
        flag(br)?;
    }
    sps.video_signal_type_present_flag = flag(br)?;
    if sps.video_signal_type_present_flag {
        sps.video_format = bits_i32(br, 3)?;
        sps.video_full_range_flag = flag(br)?;
        sps.colour_description_present_flag = flag(br)?;
        if sps.colour_description_present_flag {
            sps.colour_primaries = bits_i32(br, 8)?;
            sps.transfer_characteristics = bits_i32(br, 8)?;
            sps.matrix_coefficients = bits_i32(br, 8)?;
        }
    }
    // chroma_loc_info_present_flag.
    if flag(br)? {
        let top = ue(br)?;
        in_range(top, 0, 5)?;
        let bottom = ue(br)?;
        in_range(bottom, 0, 5)?;
    }
    // timing_info_present_flag. The values are read and not stored.
    if flag(br)? {
        bits(br, 16)?;
        bits(br, 16)?;
        bits(br, 16)?;
        bits(br, 16)?;
        flag(br)?;
    }
    let nal_hrd_present = parse_and_ignore_hrd_parameters(br)?;
    let vcl_hrd_present = parse_and_ignore_hrd_parameters(br)?;
    if nal_hrd_present || vcl_hrd_present {
        // low_delay_hrd_flag.
        flag(br)?;
    }
    // pic_struct_present_flag.
    flag(br)?;
    sps.bitstream_restriction_flag = flag(br)?;
    if sps.bitstream_restriction_flag {
        // motion_vectors_over_pic_boundaries_flag.
        flag(br)?;
        // max_bytes_per_pic_denom, max_bits_per_mb_denom,
        // log2_max_mv_length_horizontal and log2_max_mv_length_vertical.
        for _ in 0..4 {
            in_range(ue(br)?, 0, 16)?;
        }
        sps.max_num_reorder_frames = ue(br)?;
        sps.max_dec_frame_buffering = ue(br)?;
        check(sps.max_dec_frame_buffering >= sps.max_num_ref_frames)?;
        in_range(sps.max_num_reorder_frames, 0, sps.max_dec_frame_buffering)?;
    }
    Ok(())
}

/// Parses `hrd_parameters()` and discards it. Returns true if it was present.
fn parse_and_ignore_hrd_parameters(br: &mut H264BitReader<'_>) -> H264Result<bool> {
    if !flag(br)? {
        return Ok(false);
    }
    let cpb_cnt_minus1 = ue(br)?;
    in_range(cpb_cnt_minus1, 0, 31)?;
    // bit_rate_scale and cpb_size_scale.
    bits(br, 8)?;
    for _ in 0..=cpb_cnt_minus1 {
        // bit_rate_value_minus1, cpb_size_value_minus1 and cbr_flag.
        ue(br)?;
        ue(br)?;
        flag(br)?;
    }
    // initial_cpb_removal_delay_length_minus1, cpb_removal_delay_length_minus1,
    // dpb_output_delay_length_minus1 and time_offset_length.
    bits(br, 20)?;
    Ok(true)
}

// PPS (7.3.2.2).

fn parse_pps_body(
    br: &mut H264BitReader<'_>,
    sps: &H264Sps,
    pps_id: i32,
    sps_id: i32,
    encryption: &PpsEncryption<'_>,
) -> H264Result<H264Pps> {
    let mut pps = H264Pps {
        pic_parameter_set_id: pps_id,
        seq_parameter_set_id: sps_id,
        ..Default::default()
    };
    pps.entropy_coding_mode_flag = flag(br)?;
    pps.bottom_field_pic_order_in_frame_present_flag = flag(br)?;
    pps.num_slice_groups_minus1 = ue(br)?;
    unsupported(pps.num_slice_groups_minus1 > 0)?;
    pps.num_ref_idx_l0_default_active_minus1 = ue(br)?;
    in_range(pps.num_ref_idx_l0_default_active_minus1, 0, 31)?;
    pps.num_ref_idx_l1_default_active_minus1 = ue(br)?;
    in_range(pps.num_ref_idx_l1_default_active_minus1, 0, 31)?;
    pps.weighted_pred_flag = flag(br)?;
    pps.weighted_bipred_idc = bits_i32(br, 2)?;
    in_range(pps.weighted_bipred_idc, 0, 2)?;
    pps.pic_init_qp_minus26 = se(br)?;
    in_range(pps.pic_init_qp_minus26, -26, 25)?;
    pps.pic_init_qs_minus26 = se(br)?;
    in_range(pps.pic_init_qs_minus26, -26, 25)?;
    pps.chroma_qp_index_offset = se(br)?;
    in_range(pps.chroma_qp_index_offset, -12, 12)?;
    pps.second_chroma_qp_index_offset = pps.chroma_qp_index_offset;
    pps.deblocking_filter_control_present_flag = flag(br)?;
    pps.constrained_intra_pred_flag = flag(br)?;
    pps.redundant_pic_cnt_present_flag = flag(br)?;

    // The FRExt fields are optional. They are present only if RBSP data
    // remains after the base syntax. An encrypted remainder is not read.
    if !encryption.is_next_byte_encrypted(br) && br.has_more_rbsp_data() {
        let is_baseline_or_main = matches!(
            i32::from(sps.profile_idc),
            profile_idc::BASELINE | profile_idc::MAIN
        );
        // Baseline and Main streams may have unexpected trailing data. It is
        // ignored, as in the C++.
        if !is_baseline_or_main {
            pps.transform_8x8_mode_flag = flag(br)?;
            pps.pic_scaling_matrix_present_flag = flag(br)?;
            if pps.pic_scaling_matrix_present_flag {
                parse_pps_scaling_lists(br, sps, &mut pps)?;
            }
            pps.second_chroma_qp_index_offset = se(br)?;
            in_range(pps.second_chroma_qp_index_offset, -12, 12)?;
        }
    }
    Ok(pps)
}

// Slice header (7.3.3).

fn parse_slice_header_body(
    br: &mut H264BitReader<'_>,
    nal_unit_type_value: u8,
    sps: &H264Sps,
    pps: &H264Pps,
    shdr: &mut H264SliceHeader,
) -> H264Result<()> {
    unsupported(sps.separate_colour_plane_flag)?;

    shdr.frame_num = bits_plus4(br, sps.log2_max_frame_num_minus4)?;
    if !sps.frame_mbs_only_flag {
        shdr.field_pic_flag = flag(br)?;
        // Interlaced streams are not supported.
        unsupported(shdr.field_pic_flag)?;
    }

    // first_mb_in_slice must be in [0, PicSizeInMbs - 1].
    let frame_height_factor = 2 - i32::from(sps.frame_mbs_only_flag);
    let height = sps
        .pic_height_in_map_units_minus1
        .checked_add(1)
        .and_then(|h| h.checked_mul(frame_height_factor))
        .ok_or(H264Error::InvalidStream)?;
    let pic_size = sps
        .pic_width_in_mbs_minus1
        .checked_add(1)
        .and_then(|w| w.checked_mul(height))
        .ok_or(H264Error::InvalidStream)?;
    in_range(
        shdr.first_mb_in_slice,
        0,
        pic_size.checked_sub(1).ok_or(H264Error::InvalidStream)?,
    )?;

    if shdr.idr_pic_flag {
        shdr.idr_pic_id = ue(br)?;
        in_range(shdr.idr_pic_id, 0, 65535)?;
    }

    let bits_at_poc_start = br.num_bits_left();
    let epb_at_poc_start = br.num_emulation_prevention_bytes_read();
    if sps.pic_order_cnt_type == 0 {
        shdr.pic_order_cnt_lsb = bits_plus4(br, sps.log2_max_pic_order_cnt_lsb_minus4)?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !shdr.field_pic_flag {
            shdr.delta_pic_order_cnt_bottom = se(br)?;
        }
    }
    if sps.pic_order_cnt_type == 1 && !sps.delta_pic_order_always_zero_flag {
        shdr.delta_pic_order_cnt0 = se(br)?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !shdr.field_pic_flag {
            shdr.delta_pic_order_cnt1 = se(br)?;
        }
    }
    shdr.pic_order_cnt_bit_size = consumed_bits(br, bits_at_poc_start, epb_at_poc_start)?;

    if pps.redundant_pic_cnt_present_flag {
        shdr.redundant_pic_cnt = ue(br)?;
        in_range(shdr.redundant_pic_cnt, 0, 127)?;
    }

    if shdr.is_b_slice() {
        shdr.direct_spatial_mv_pred_flag = flag(br)?;
    }

    if shdr.is_p_slice() || shdr.is_sp_slice() || shdr.is_b_slice() {
        shdr.num_ref_idx_active_override_flag = flag(br)?;
        if shdr.num_ref_idx_active_override_flag {
            shdr.num_ref_idx_l0_active_minus1 = ue(br)?;
            if shdr.is_b_slice() {
                shdr.num_ref_idx_l1_active_minus1 = ue(br)?;
            }
        } else {
            shdr.num_ref_idx_l0_active_minus1 = pps.num_ref_idx_l0_default_active_minus1;
            if shdr.is_b_slice() {
                shdr.num_ref_idx_l1_active_minus1 = pps.num_ref_idx_l1_default_active_minus1;
            }
        }
    }

    if shdr.field_pic_flag {
        in_range(shdr.num_ref_idx_l0_active_minus1, 0, 31)?;
        in_range(shdr.num_ref_idx_l1_active_minus1, 0, 31)?;
    } else {
        in_range(shdr.num_ref_idx_l0_active_minus1, 0, 15)?;
        in_range(shdr.num_ref_idx_l1_active_minus1, 0, 15)?;
    }

    // Slice extension NAL units are not supported.
    unsupported(nal_unit_type_value == nal_unit_type::CODED_SLICE_EXTENSION)?;
    parse_ref_pic_list_modifications(br, shdr)?;

    if (pps.weighted_pred_flag && (shdr.is_p_slice() || shdr.is_sp_slice()))
        || (pps.weighted_bipred_idc == 1 && shdr.is_b_slice())
    {
        parse_pred_weight_table(br, sps, shdr)?;
    }

    if shdr.nal_ref_idc != 0 {
        parse_dec_ref_pic_marking(br, shdr)?;
    }

    if pps.entropy_coding_mode_flag && !shdr.is_i_slice() && !shdr.is_si_slice() {
        shdr.cabac_init_idc = ue(br)?;
        in_range(shdr.cabac_init_idc, 0, 2)?;
    }

    shdr.slice_qp_delta = se(br)?;
    // SliceQPY = 26 + pic_init_qp_minus26 + slice_qp_delta, and
    // -QpBdOffsetY <= SliceQPY <= 51.
    let qp_bd_offset_y = sps
        .bit_depth_luma_minus8
        .checked_mul(6)
        .ok_or(H264Error::InvalidStream)?;
    let base_qp = 26 + pps.pic_init_qp_minus26;
    in_range(shdr.slice_qp_delta, -qp_bd_offset_y - base_qp, 51 - base_qp)?;

    if shdr.is_sp_slice() || shdr.is_si_slice() {
        if shdr.is_sp_slice() {
            shdr.sp_for_switch_flag = flag(br)?;
        }
        shdr.slice_qs_delta = se(br)?;
        // SliceQSY = 26 + pic_init_qs_minus26 + slice_qs_delta, and
        // 0 <= SliceQSY <= 51.
        let base_qs = 26 + pps.pic_init_qs_minus26;
        in_range(shdr.slice_qs_delta, -base_qs, 51 - base_qs)?;
    }

    if pps.deblocking_filter_control_present_flag {
        shdr.disable_deblocking_filter_idc = ue(br)?;
        in_range(shdr.disable_deblocking_filter_idc, 0, 2)?;
        if shdr.disable_deblocking_filter_idc != 1 {
            shdr.slice_alpha_c0_offset_div2 = se(br)?;
            in_range(shdr.slice_alpha_c0_offset_div2, -6, 6)?;
            shdr.slice_beta_offset_div2 = se(br)?;
            in_range(shdr.slice_beta_offset_div2, -6, 6)?;
        }
    }

    // Slice groups are not supported.
    unsupported(pps.num_slice_groups_minus1 > 0)?;

    let epb = br.num_emulation_prevention_bytes_read();
    shdr.header_bit_size = shdr
        .nalu_size
        .checked_sub(epb)
        .and_then(|bytes| bytes.checked_mul(8))
        .and_then(|bits| bits.checked_sub(br.num_bits_left()))
        .ok_or(H264Error::InvalidStream)?;
    Ok(())
}

fn parse_ref_pic_list_modification(
    br: &mut H264BitReader<'_>,
    num_ref_idx_active_minus1: i32,
    mods: &mut [H264ModificationOfPicNum; 32],
) -> H264Result<()> {
    check(num_ref_idx_active_minus1 < 32)?;
    for (i, modification) in mods.iter_mut().enumerate() {
        let idc = ue(br)?;
        modification.modification_of_pic_nums_idc = idc;
        in_range(idc, 0, 3)?;
        match idc {
            0 | 1 => {
                let value = ue(br)?;
                in_range(value, 0, 65535)?;
                modification.set_value(value);
            }
            2 => {
                let value = ue(br)?;
                in_range(value, 0, 15)?;
                modification.set_value(value);
            }
            _ => {
                // idc 3 ends the list. It cannot be empty.
                check(i != 0)?;
                return Ok(());
            }
        }
    }
    // The list has no end marker within 32 entries, so the next code must be
    // one.
    check(ue(br)? == 3)
}

fn parse_ref_pic_list_modifications(
    br: &mut H264BitReader<'_>,
    shdr: &mut H264SliceHeader,
) -> H264Result<()> {
    if !shdr.is_i_slice() && !shdr.is_si_slice() {
        shdr.ref_pic_list_modification_flag_l0 = flag(br)?;
        if shdr.ref_pic_list_modification_flag_l0 {
            parse_ref_pic_list_modification(
                br,
                shdr.num_ref_idx_l0_active_minus1,
                &mut shdr.ref_list_l0_modifications,
            )?;
        }
    }
    if shdr.is_b_slice() {
        shdr.ref_pic_list_modification_flag_l1 = flag(br)?;
        if shdr.ref_pic_list_modification_flag_l1 {
            parse_ref_pic_list_modification(
                br,
                shdr.num_ref_idx_l1_active_minus1,
                &mut shdr.ref_list_l1_modifications,
            )?;
        }
    }
    Ok(())
}

fn parse_weighting_factors(
    br: &mut H264BitReader<'_>,
    num_ref_idx_active_minus1: i32,
    chroma_array_type: i32,
    luma_log2_weight_denom: i32,
    chroma_log2_weight_denom: i32,
    w_facts: &mut H264WeightingFactors,
) -> H264Result<()> {
    let default_luma_weight = pow2(luma_log2_weight_denom)?;
    let default_chroma_weight = pow2(chroma_log2_weight_denom)?;
    let count = usize::try_from(
        num_ref_idx_active_minus1
            .checked_add(1)
            .ok_or(H264Error::InvalidStream)?,
    )
    .map_err(|_| H264Error::InvalidStream)?;
    for i in 0..count {
        let luma_weight = w_facts
            .luma_weight
            .get_mut(i)
            .ok_or(H264Error::InvalidStream)?;
        let luma_offset = w_facts
            .luma_offset
            .get_mut(i)
            .ok_or(H264Error::InvalidStream)?;
        w_facts.luma_weight_flag = flag(br)?;
        if w_facts.luma_weight_flag {
            *luma_weight = se(br)?;
            in_range(*luma_weight, -128, 127)?;
            *luma_offset = se(br)?;
            in_range(*luma_offset, -128, 127)?;
        } else {
            *luma_weight = default_luma_weight;
            *luma_offset = 0;
        }

        if chroma_array_type != 0 {
            let chroma_weight = w_facts
                .chroma_weight
                .get_mut(i)
                .ok_or(H264Error::InvalidStream)?;
            let chroma_offset = w_facts
                .chroma_offset
                .get_mut(i)
                .ok_or(H264Error::InvalidStream)?;
            w_facts.chroma_weight_flag = flag(br)?;
            if w_facts.chroma_weight_flag {
                for j in 0..2 {
                    chroma_weight[j] = se(br)?;
                    in_range(chroma_weight[j], -128, 127)?;
                    chroma_offset[j] = se(br)?;
                    in_range(chroma_offset[j], -128, 127)?;
                }
            } else {
                for j in 0..2 {
                    chroma_weight[j] = default_chroma_weight;
                    chroma_offset[j] = 0;
                }
            }
        }
    }
    Ok(())
}

/// Returns `1 << exponent` for a weight denominator (0 to 7).
fn pow2(exponent: i32) -> H264Result<i32> {
    let shift = u32::try_from(exponent).map_err(|_| H264Error::InvalidStream)?;
    1i32.checked_shl(shift).ok_or(H264Error::InvalidStream)
}

fn parse_pred_weight_table(
    br: &mut H264BitReader<'_>,
    sps: &H264Sps,
    shdr: &mut H264SliceHeader,
) -> H264Result<()> {
    shdr.luma_log2_weight_denom = ue(br)?;
    in_range(shdr.luma_log2_weight_denom, 0, 7)?;
    if sps.chroma_array_type != 0 {
        shdr.chroma_log2_weight_denom = ue(br)?;
    }
    in_range(shdr.chroma_log2_weight_denom, 0, 7)?;
    parse_weighting_factors(
        br,
        shdr.num_ref_idx_l0_active_minus1,
        sps.chroma_array_type,
        shdr.luma_log2_weight_denom,
        shdr.chroma_log2_weight_denom,
        &mut shdr.pred_weight_table_l0,
    )?;
    if shdr.is_b_slice() {
        parse_weighting_factors(
            br,
            shdr.num_ref_idx_l1_active_minus1,
            sps.chroma_array_type,
            shdr.luma_log2_weight_denom,
            shdr.chroma_log2_weight_denom,
            &mut shdr.pred_weight_table_l1,
        )?;
    }
    Ok(())
}

/// Parses `dec_ref_pic_marking()` (7.3.3.3).
fn parse_dec_ref_pic_marking(
    br: &mut H264BitReader<'_>,
    shdr: &mut H264SliceHeader,
) -> H264Result<()> {
    let bits_at_start = br.num_bits_left();
    let epb_at_start = br.num_emulation_prevention_bytes_read();
    if shdr.idr_pic_flag {
        shdr.no_output_of_prior_pics_flag = flag(br)?;
        shdr.long_term_reference_flag = flag(br)?;
    } else {
        shdr.adaptive_ref_pic_marking_mode_flag = flag(br)?;
        if shdr.adaptive_ref_pic_marking_mode_flag {
            let mut terminated = false;
            for marking in shdr.ref_pic_marking.iter_mut() {
                parse_one_marking(br, marking)?;
                if marking.memory_mgmnt_control_operation == 0 {
                    terminated = true;
                    break;
                }
            }
            // The list must end with operation 0 within 32 entries.
            unsupported(!terminated)?;
        }
    }
    shdr.dec_ref_pic_marking_bit_size = consumed_bits(br, bits_at_start, epb_at_start)?;
    Ok(())
}

/// Parses one memory management control operation and its arguments.
fn parse_one_marking(
    br: &mut H264BitReader<'_>,
    marking: &mut H264DecRefPicMarking,
) -> H264Result<()> {
    marking.memory_mgmnt_control_operation = ue(br)?;
    let op = marking.memory_mgmnt_control_operation;
    if op == 0 {
        return Ok(());
    }
    if op == 1 || op == 3 {
        marking.difference_of_pic_nums_minus1 = ue(br)?;
        in_range(marking.difference_of_pic_nums_minus1, 0, 65535)?;
    }
    if op == 2 {
        marking.long_term_pic_num = ue(br)?;
        in_range(marking.long_term_pic_num, 0, 15)?;
    }
    if op == 3 || op == 6 {
        marking.long_term_frame_idx = ue(br)?;
        in_range(marking.long_term_frame_idx, 0, 15)?;
    }
    if op == 4 {
        marking.max_long_term_frame_idx_plus1 = ue(br)?;
        in_range(marking.max_long_term_frame_idx_plus1, 0, 16)?;
    }
    check(op <= 6)
}

#[cfg(test)]
mod tests;
