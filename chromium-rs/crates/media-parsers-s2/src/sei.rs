// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `H265Parser::ParseSEI`: the SEI messages of H.265 that the parser keeps.

use h264_parser::H264BitReader;
use media_parsers_s1::h265_nalu_parser::H265NaluResult;
use media_parsers_s1::h26x_parser::{
    H26xSEIContentLightLevelInfo, H26xSEIMasteringDisplayInfo, H26xSEIUserDataRegisteredT35,
};
use media_parsers_s1::{
    read_bits_and_minus_bits_read_or_return, read_bool_and_minus_bits_read_or_return,
    return_if_num_bits_remain_negative, skip_bits_or_return, true_or_return,
};

use crate::types::{H265SEIAlphaChannelInfo, H265SEIMessage, H265SEI};

/// The SEI payload types that are parsed, from Table D.1 of H.265.
const SEI_USER_DATA_REGISTERED_ITU_T_T35: i32 = 4;
const SEI_MASTERING_DISPLAY_INFO: i32 = 137;
const SEI_CONTENT_LIGHT_LEVEL_INFO: i32 = 144;
const SEI_ALPHA_CHANNEL_INFO: i32 = 165;

/// Reads the payload type or size of an SEI message: a sum of `0xff` bytes
/// and a last byte, per 7.3.5.
fn read_sei_value(br: &mut H264BitReader<'_>, byte: &mut u32) -> Result<i32, H265NaluResult> {
    let mut value: i32 = 0;
    read_bits_or_return_err(br, byte)?;
    while *byte == 0xff {
        value = value
            .checked_add(255)
            .ok_or(H265NaluResult::InvalidStream)?;
        read_bits_or_return_err(br, byte)?;
    }
    value = value
        .checked_add(*byte as i32)
        .ok_or(H265NaluResult::InvalidStream)?;
    Ok(value)
}

/// `READ_BITS_OR_RETURN(8, byte)` for [`read_sei_value`], which returns the
/// error in a `Result`.
fn read_bits_or_return_err(
    br: &mut H264BitReader<'_>,
    byte: &mut u32,
) -> Result<(), H265NaluResult> {
    match br.read_bits(8) {
        Some(bits) => {
            *byte = bits;
            Ok(())
        }
        None => Err(H265NaluResult::InvalidStream),
    }
}

/// `H265Parser::ParseSEI`. Parses the SEI messages of an SEI NAL unit,
/// appending the ones that are kept to `sei`.
pub(crate) fn parse_sei(
    br: &mut H264BitReader<'_>,
    validate_extended_bitstream: bool,
    sei: &mut H265SEI,
) -> H265NaluResult {
    // According to spec 7.3.2.4, the parser should loop over the SEI messages
    // as long as `more_rbsp_data` is true. The spec gives no pattern to check
    // the parsed messages against, so a limit is set on their number.
    const MAX_PARSED_SEI_MESSAGES: i32 = 64;
    let mut num_parsed_sei_msg: i32 = 0;
    loop {
        let mut byte: u32 = 0;
        let sei_type = match read_sei_value(br, &mut byte) {
            Ok(value) => value,
            Err(err) => return err,
        };

        let payload_size = match read_sei_value(br, &mut byte) {
            Ok(value) => value,
            Err(err) => return err,
        };
        let mut num_bits_remain: i32 = match payload_size.checked_mul(8) {
            Some(bits) => bits,
            None => return H265NaluResult::InvalidStream,
        };

        let mut sei_msg = H265SEIMessage::None;
        match sei_type {
            SEI_USER_DATA_REGISTERED_ITU_T_T35 => {
                let mut itu_t_t35 = H26xSEIUserDataRegisteredT35::default();
                read_bits_and_minus_bits_read_or_return!(br, 8, byte, num_bits_remain);
                itu_t_t35.country_code = byte as u8;
                if itu_t_t35.country_code == 0xff {
                    read_bits_and_minus_bits_read_or_return!(br, 8, byte, num_bits_remain);
                    itu_t_t35.country_code_extension_byte = byte as u8;
                }
                return_if_num_bits_remain_negative!(num_bits_remain);
                let payload_bytes = (num_bits_remain / 8) as usize;
                // The payload is read a byte at a time, and not allocated in
                // advance. A size in the stream does not decide the memory use.
                for _ in 0..payload_bytes {
                    read_bits_and_minus_bits_read_or_return!(br, 8, byte, num_bits_remain);
                    itu_t_t35.payload.push(byte as u8);
                }
                sei_msg = H265SEIMessage::UserDataRegisteredT35(itu_t_t35);
            }
            SEI_ALPHA_CHANNEL_INFO => {
                let mut info = H265SEIAlphaChannelInfo::default();
                read_bool_and_minus_bits_read_or_return!(
                    br,
                    info.alpha_channel_cancel_flag,
                    num_bits_remain
                );
                if !info.alpha_channel_cancel_flag {
                    read_bits_and_minus_bits_read_or_return!(
                        br,
                        3,
                        info.alpha_channel_use_idc,
                        num_bits_remain
                    );
                    in_range_or_return!(info.alpha_channel_use_idc, 0, 2);
                    read_bits_and_minus_bits_read_or_return!(
                        br,
                        3,
                        info.alpha_channel_bit_depth_minus8,
                        num_bits_remain
                    );
                    in_range_if_or_return!(
                        info.alpha_channel_bit_depth_minus8,
                        0,
                        7,
                        validate_extended_bitstream
                    );
                    read_bits_and_minus_bits_read_or_return!(
                        br,
                        info.alpha_channel_bit_depth_minus8 + 9,
                        info.alpha_transparent_value,
                        num_bits_remain
                    );
                    read_bits_and_minus_bits_read_or_return!(
                        br,
                        info.alpha_channel_bit_depth_minus8 + 9,
                        info.alpha_opaque_value,
                        num_bits_remain
                    );
                    read_bool_and_minus_bits_read_or_return!(
                        br,
                        info.alpha_channel_incr_flag,
                        num_bits_remain
                    );
                    read_bool_and_minus_bits_read_or_return!(
                        br,
                        info.alpha_channel_clip_flag,
                        num_bits_remain
                    );
                    if info.alpha_channel_clip_flag {
                        read_bool_and_minus_bits_read_or_return!(
                            br,
                            info.alpha_channel_clip_type_flag,
                            num_bits_remain
                        );
                    }
                }
                sei_msg = H265SEIMessage::AlphaChannelInfo(info);
            }
            SEI_CONTENT_LIGHT_LEVEL_INFO => {
                let mut info = H26xSEIContentLightLevelInfo::default();
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    16,
                    info.max_content_light_level,
                    num_bits_remain
                );
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    16,
                    info.max_picture_average_light_level,
                    num_bits_remain
                );
                sei_msg = H265SEIMessage::ContentLightLevelInfo(info);
            }
            SEI_MASTERING_DISPLAY_INFO => {
                let mut info = H26xSEIMasteringDisplayInfo::default();
                for primary in info.display_primaries.iter_mut() {
                    for component in primary.iter_mut() {
                        read_bits_and_minus_bits_read_or_return!(
                            br,
                            16,
                            *component,
                            num_bits_remain
                        );
                    }
                }
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    16,
                    info.white_points[0],
                    num_bits_remain
                );
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    16,
                    info.white_points[1],
                    num_bits_remain
                );
                let mut luminance_high_31bits: u32;
                let mut luminance_low_1bit: u32;
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    31,
                    luminance_high_31bits,
                    num_bits_remain
                );
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    1,
                    luminance_low_1bit,
                    num_bits_remain
                );
                info.max_luminance = (luminance_high_31bits << 1) + (luminance_low_1bit & 0x1);
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    31,
                    luminance_high_31bits,
                    num_bits_remain
                );
                read_bits_and_minus_bits_read_or_return!(
                    br,
                    1,
                    luminance_low_1bit,
                    num_bits_remain
                );
                info.min_luminance = (luminance_high_31bits << 1) + (luminance_low_1bit & 0x1);
                sei_msg = H265SEIMessage::MasteringDisplayInfo(info);
            }
            _ => {
                // An unsupported SEI message. Its bits are skipped below.
            }
        }
        true_or_return!(num_bits_remain >= 0);
        // More data in the payload, or an unsupported message: skip the bits.
        if num_bits_remain > 0 {
            skip_bits_or_return!(br, num_bits_remain);
        }
        // Only the parsed messages are added.
        if num_bits_remain < payload_size.saturating_mul(8) {
            sei.msgs.push(sei_msg);
        }
        // In case the loop never ends.
        num_parsed_sei_msg += 1;
        if num_parsed_sei_msg > MAX_PARSED_SEI_MESSAGES {
            return H265NaluResult::InvalidStream;
        }

        if !br.has_more_rbsp_data() {
            break;
        }
    }

    H265NaluResult::Ok
}
