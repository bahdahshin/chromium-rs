// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_codec_string_parsers.h` and `.cc`: parsing of the
//! codec strings of `MIME` types, such as `vp09.00.10.08` or `avc1.640028`.

use chromium_base::strings::trim_ascii_whitespace;
use media_base_s3::video_codecs::{
    VideoCodec, VideoCodecLevel, VideoCodecProfile, NO_VIDEO_CODEC_LEVEL,
};
use media_base_s4::video_color_space::{MatrixID, PrimaryID, TransferID, VideoColorSpace};
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s8::media_types::VideoType;
use ui_gfx_s3::color_space::RangeID;

/// `base::SplitStringPiece` with `KEEP_WHITESPACE` and `SPLIT_WANT_ALL`. The
/// empty string has no pieces.
fn split_pieces(codec_id: &str) -> Vec<&str> {
    if codec_id.is_empty() {
        Vec::new()
    } else {
        codec_id.split('.').collect()
    }
}

/// `base::SplitStringPiece` with `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`.
fn split_trimmed_pieces(codec_id: &str) -> Vec<&str> {
    split_pieces(codec_id)
        .into_iter()
        .map(trim_ascii_whitespace)
        .collect()
}

/// `base::StringToUint`: optional `+`, then decimal digits that fit in `u32`.
fn string_to_uint(text: &str) -> Option<u32> {
    text.parse::<u32>().ok()
}

/// `base::HexStringToUInt`: optional `+`, then hex digits that fit in `u32`.
fn hex_string_to_uint(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('+').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn is_dolby_vision_avc_codec_id(codec_id: &str) -> bool {
    codec_id.starts_with("dva1.") || codec_id.starts_with("dvav.")
}

fn is_dolby_vision_hevc_codec_id(codec_id: &str) -> bool {
    codec_id.starts_with("dvh1.") || codec_id.starts_with("dvhe.")
}

fn is_dolby_vision_av1_codec_id(codec_id: &str) -> bool {
    codec_id.starts_with("dav1.")
}

/// Common parsed representation for AOM ISOBMFF codecs parameter strings:
///  AV1: https://aomediacodec.github.io/av1-isobmff/#codecsparam
///  AV2: https://aomediacodec.github.io/av2-isobmff/main/#codecsparam
///
/// Both specifications share a 10-field dot-separated layout.
struct ParsedAomCodecFields<'a> {
    fields: Vec<&'a str>,
    /// Parallel to `fields`. `values[0]` is a dummy.
    values: Vec<i32>,
    level: VideoCodecLevel,
    bit_depth: u8,
    color_space: VideoColorSpace,
}

fn parse_aom_codec_fields<'a>(
    codec_id: &'a str,
    valid_fourccs: &[&str],
) -> Option<ParsedAomCodecFields<'a>> {
    let mut fields = split_pieces(codec_id);

    // The parameters sample entry 4CC, profile, level, tier, and bitDepth are
    // all mandatory fields.
    if fields.len() < 4 || fields.len() > 10 {
        return None;
    }

    if !valid_fourccs.contains(&fields[0]) {
        return None;
    }

    // The level parameter value is the 2-digit level followed by the tier,
    // 'M' or 'H'.
    let level_field = fields[2].as_bytes();
    if level_field.len() != 3 || (level_field[2] != b'M' && level_field[2] != b'H') {
        return None;
    }

    // Strip the trailing tier indicator to allow int conversion below.
    fields[2] = &fields[2][..2];

    // Fill with dummy values to keep the indices parallel with `fields`.
    let mut values: Vec<i32> = vec![0];
    for field in fields.iter().skip(1) {
        if field.is_empty() {
            return None;
        }
        if !field.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        match field.parse::<i32>() {
            Ok(value) if value >= 0 => values.push(value),
            _ => return None,
        }
    }

    if values[2] > 31 {
        return None;
    }
    let level = values[2] as VideoCodecLevel;

    // The bitDepth parameter value is 08, 10 or 12, with leading zeros.
    if fields[3].len() != 2 || (values[3] != 8 && values[3] != 10 && values[3] != 12) {
        return None;
    }
    let bit_depth = values[3] as u8;

    let mut parsed = ParsedAomCodecFields {
        fields,
        values,
        level,
        bit_depth,
        color_space: VideoColorSpace::rec709(),
    };

    // Fields 6..9 carry CICP colorPrimaries, transferCharacteristics,
    // matrixCoefficients (each 2 digits), and videoFullRangeFlag (1 digit: 0
    // or 1). Unspecified trailing fields default to ITU-R BT.709 and studio
    // swing.
    if parsed.values.len() <= 6 {
        return Some(parsed);
    }

    let primaries = VideoColorSpace::get_primary_id(parsed.values[6]);
    if parsed.fields[6].len() != 2 || primaries == PrimaryID::Invalid {
        return None;
    }

    if parsed.values.len() <= 7 {
        parsed.color_space = VideoColorSpace::new(
            primaries,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        );
        return Some(parsed);
    }

    let transfer = VideoColorSpace::get_transfer_id(parsed.values[7]);
    if parsed.fields[7].len() != 2 || transfer == TransferID::Invalid {
        return None;
    }

    if parsed.values.len() <= 8 {
        parsed.color_space =
            VideoColorSpace::new(primaries, transfer, MatrixID::Bt709, RangeID::Limited);
        return Some(parsed);
    }

    let matrix = VideoColorSpace::get_matrix_id(parsed.values[8]);
    if parsed.fields[8].len() != 2 || matrix == MatrixID::Invalid {
        // AV1/AV2 allow a few matrices that are not supported yet.
        return None;
    }

    if parsed.values.len() <= 9 {
        parsed.color_space = VideoColorSpace::new(primaries, transfer, matrix, RangeID::Limited);
        return Some(parsed);
    }

    let video_full_range_flag = parsed.values[9];
    if parsed.fields[9].len() != 1 || video_full_range_flag > 1 {
        return None;
    }
    let range = if video_full_range_flag == 1 {
        RangeID::Full
    } else {
        RangeID::Limited
    };
    parsed.color_space = VideoColorSpace::new(primaries, transfer, matrix, range);
    Some(parsed)
}

/// Handles parsing of new style vp9 codec IDs per proposed VP Codec ISO Media
/// File Format Binding specification:
/// https://storage.googleapis.com/downloads.webmproject.org/docs/vp9/vp-codec-iso-media-file-format-binding-20160516-draft.pdf
pub fn parse_new_style_vp9_codec_id(codec_id: &str) -> Option<VideoType> {
    // Initialize optional fields to their defaults.
    let mut result = VideoType {
        codec: VideoCodec::VP9,
        color_space: VideoColorSpace::rec709(),
        subsampling: Some(VideoChromaSampling::K420),
        ..VideoType::default()
    };

    let fields = split_pieces(codec_id);

    // First four fields are mandatory. No more than 9 fields are expected.
    if fields.len() < 4 || fields.len() > 9 {
        return None;
    }

    if fields[0] != "vp09" {
        return None;
    }

    let mut values: Vec<i32> = Vec::with_capacity(fields.len() - 1);
    for field in fields.iter().skip(1) {
        // Missing value is not allowed.
        if field.is_empty() {
            return None;
        }
        match field.parse::<i32>() {
            Ok(value) if value >= 0 => values.push(value),
            _ => return None,
        }
    }

    let profile_idc = values[0];
    result.profile = match profile_idc {
        0 => VideoCodecProfile::Vp9Profile0,
        1 => VideoCodecProfile::Vp9Profile1,
        2 => VideoCodecProfile::Vp9Profile2,
        3 => VideoCodecProfile::Vp9Profile3,
        _ => return None,
    };

    result.level = values[1] as VideoCodecLevel;
    match result.level {
        10 | 11 | 20 | 21 | 30 | 31 | 40 | 41 | 50 | 51 | 52 | 60 | 61 | 62 => {}
        _ => return None,
    }

    if values[2] != 8 && values[2] != 10 && values[2] != 12 {
        return None;
    }
    result.bit_depth = Some(values[2] as u8);

    // 4:2:0 isn't supported in profiles 1, 3.
    if profile_idc == 1 || profile_idc == 3 {
        result.subsampling = Some(VideoChromaSampling::K422);
    }

    if values.len() < 4 {
        return Some(result);
    }
    let chroma_subsampling = values[3];
    result.subsampling = Some(match chroma_subsampling {
        0 | 1 => VideoChromaSampling::K420,
        2 => VideoChromaSampling::K422,
        3 => VideoChromaSampling::K444,
        _ => return None,
    });

    if result.subsampling != Some(VideoChromaSampling::K420) && profile_idc != 1 && profile_idc != 3
    {
        // Ideally this would be an error, but even Netflix broke when we tried.
        result.subsampling = Some(VideoChromaSampling::K420);
    }

    if values.len() < 5 {
        return Some(result);
    }
    let primaries = VideoColorSpace::get_primary_id(values[4]);
    if primaries == PrimaryID::Invalid {
        return None;
    }

    if values.len() < 6 {
        // Default missing transfer/matrix to BT709 (per REC709 initialization).
        result.color_space = VideoColorSpace::new(
            primaries,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        );
        return Some(result);
    }
    let transfer = VideoColorSpace::get_transfer_id(values[5]);
    if transfer == TransferID::Invalid {
        return None;
    }

    if values.len() < 7 {
        result.color_space =
            VideoColorSpace::new(primaries, transfer, MatrixID::Bt709, RangeID::Limited);
        return Some(result);
    }
    let matrix = VideoColorSpace::get_matrix_id(values[6]);
    if matrix == MatrixID::Invalid {
        return None;
    }
    // A matrix of RGB with a chroma subsampling other than 4:4:4 is reported
    // by the C++ but still accepted.

    if values.len() < 8 {
        result.color_space = VideoColorSpace::new(primaries, transfer, matrix, RangeID::Limited);
        return Some(result);
    }
    let video_full_range_flag = values[7];
    if video_full_range_flag > 1 {
        return None;
    }
    let range = if video_full_range_flag == 1 {
        RangeID::Full
    } else {
        RangeID::Limited
    };
    result.color_space = VideoColorSpace::new(primaries, transfer, matrix, range);

    Some(result)
}

/// Handles parsing of legacy VP9 codec strings defined for WebM.
pub fn parse_legacy_vp9_codec_id(codec_id: &str) -> Option<VideoType> {
    if codec_id == "vp9" || codec_id == "vp9.0" {
        // Profile is not included in the codec string. Consumers of parsed
        // codec should handle by rejecting ambiguous string or resolving to a
        // default profile.
        return Some(VideoType {
            codec: VideoCodec::VP9,
            profile: VideoCodecProfile::Unknown,
            level: NO_VIDEO_CODEC_LEVEL,
            ..VideoType::default()
        });
    }

    None
}

/// Parses the codecs parameter string for the AOM AV1 codec. See
/// https://aomediacodec.github.io/av1-isobmff/#codecsparam.
///
/// `<sample entry4CC>.<profile>.<level><tier>.<bitDepth>.<monochrome>.
/// <chromaSubsampling>.<colorPrimaries>.<transferCharacteristics>.
/// <matrixCoefficients>.<videoFullRangeFlag>`
pub fn parse_av1_codec_id(codec_id: &str) -> Option<VideoType> {
    const AV1_FOURCCS: &[&str] = &["av01"];
    let parsed = parse_aom_codec_fields(codec_id, AV1_FOURCCS)?;

    let mut result = VideoType {
        codec: VideoCodec::AV1,
        level: parsed.level,
        color_space: parsed.color_space,
        subsampling: Some(VideoChromaSampling::K420),
        bit_depth: Some(parsed.bit_depth),
        ..VideoType::default()
    };

    // The profile parameter value, represented by a single digit decimal,
    // equals the value of seq_profile in the Sequence Header.
    let profile_idc = if parsed.fields[1].len() == 1 {
        parsed.values[1]
    } else {
        -1
    };
    match profile_idc {
        0 => result.profile = VideoCodecProfile::Av1ProfileMain,
        1 => {
            result.subsampling = Some(VideoChromaSampling::K444);
            result.profile = VideoCodecProfile::Av1ProfileHigh;
        }
        2 => result.profile = VideoCodecProfile::Av1ProfilePro,
        _ => return None,
    }

    if parsed.values.len() <= 4 {
        return Some(result);
    }

    // The monochrome parameter value, represented by a single digit decimal,
    // equals the value of mono_chrome in the Sequence Header.
    let monochrome = parsed.values[4];
    if parsed.fields[4].len() != 1 || monochrome > 1 {
        return None;
    }
    if monochrome == 1 && result.profile == VideoCodecProfile::Av1ProfileHigh {
        return None;
    }

    if parsed.values.len() <= 5 {
        if monochrome == 1 {
            result.subsampling = Some(VideoChromaSampling::K400);
        }
        return Some(result);
    }

    // The chromaSubsampling parameter value, represented by a three-digit
    // decimal, has its first digit equal to subsampling_x and its second digit
    // equal to subsampling_y. If both are 1, then the third digit is
    // chroma_sample_position, otherwise it is 0.
    let subsampling_field = parsed.fields[5].as_bytes();
    if subsampling_field.len() != 3 {
        return None;
    }

    let subsampling_x = subsampling_field[0];
    let subsampling_y = subsampling_field[1];
    let chroma_sample_position = subsampling_field[2];
    if !(b'0'..=b'1').contains(&subsampling_x)
        || !(b'0'..=b'1').contains(&subsampling_y)
        || !(b'0'..=b'3').contains(&chroma_sample_position)
    {
        return None;
    }

    if (subsampling_x == b'0' || subsampling_y == b'0') && chroma_sample_position != b'0' {
        return None;
    }

    if subsampling_x == b'0' && subsampling_y == b'0' && monochrome == 0 {
        if result.profile != VideoCodecProfile::Av1ProfileMain {
            result.subsampling = Some(VideoChromaSampling::K444);
        }
    } else if subsampling_x == b'1' && subsampling_y == b'0' && monochrome == 0 {
        if result.profile == VideoCodecProfile::Av1ProfilePro {
            result.subsampling = Some(VideoChromaSampling::K422);
        }
    } else if subsampling_x == b'1' && subsampling_y == b'1' && monochrome == 0 {
        result.subsampling = Some(VideoChromaSampling::K420);
    } else if subsampling_x == b'1' && subsampling_y == b'1' && monochrome == 1 {
        result.subsampling = Some(VideoChromaSampling::K400);
    }

    Some(result)
}

/// Parses the codecs parameter string for the AOM AV2 codec, as specified in
/// https://aomediacodec.github.io/av2-isobmff/main/#codecsparam.
///
/// `<sample entry 4CC>.<profile>.<level><tier>.<bitDepth>.<channelCount>.
/// <chromaSubsampling>.<colorPrimaries>.<transferCharacteristics>.
/// <matrixCoefficients>.<videoFullRangeFlag>`
pub fn parse_av2_codec_id(codec_id: &str) -> Option<VideoType> {
    // "av2E" and "av2e" are the VisualSampleEntry box types. "av02" is the
    // ISOBMFF brand 4CC, which is also used in the #codecsparam examples.
    const AV2_FOURCCS: &[&str] = &["av2E", "av2e", "av02"];
    let parsed = parse_aom_codec_fields(codec_id, AV2_FOURCCS)?;

    let mut result = VideoType {
        codec: VideoCodec::AV2,
        level: parsed.level,
        color_space: parsed.color_space,
        subsampling: Some(VideoChromaSampling::K420),
        bit_depth: Some(parsed.bit_depth),
        ..VideoType::default()
    };

    // AV2 seq_profile_idc is 5 bits (0..31). Accept both 1- and 2-digit
    // decimals and map AV2 Annex A Table A.1 profile IDCs to
    // VideoCodecProfile.
    if parsed.fields[1].len() != 1 && parsed.fields[1].len() != 2 {
        return None;
    }
    result.profile = match parsed.values[1] {
        0 => VideoCodecProfile::Av2Main42010Ip0,
        1 => VideoCodecProfile::Av2Main42010Ip1,
        2 => VideoCodecProfile::Av2Main42010Ip2,
        3 => VideoCodecProfile::Av2Main42210Ip1,
        4 => VideoCodecProfile::Av2Main44410Ip1,
        5 => VideoCodecProfile::Av2Main444c12Ip2,
        31 => VideoCodecProfile::Av2Configurable,
        _ => return None,
    };

    if parsed.values.len() <= 4 {
        return Some(result);
    }

    // AV2 carries a 1-digit `channelCount` (1..4): 1 = monochrome (4:0:0),
    // 2 = monochrome + alpha, 3 = 3-plane color, 4 = 3-plane color + alpha.
    let channel_count = parsed.values[4];
    if parsed.fields[4].len() != 1 || !(1..=4).contains(&channel_count) {
        return None;
    }
    let is_monochrome = channel_count <= 2;

    if parsed.values.len() <= 5 {
        if is_monochrome {
            result.subsampling = Some(VideoChromaSampling::K400);
        }
        return Some(result);
    }

    // AV2 carries a 2-digit <subsampling_type><subsampling_location>:
    //   first digit:  0 = 4:4:4 (or monochrome), 1 = 4:2:2, 2 = 4:2:0
    //   second digit: 0..5 (0 when monochrome)
    let subsampling_field = parsed.fields[5];
    if subsampling_field.len() != 2 {
        return None;
    }
    let subsampling_bytes = subsampling_field.as_bytes();
    let subsampling_type = subsampling_bytes[0];
    let subsampling_location = subsampling_bytes[1];
    if is_monochrome {
        if subsampling_field != "00" {
            return None;
        }
        result.subsampling = Some(VideoChromaSampling::K400);
    } else if subsampling_location > b'5' {
        return None;
    } else if subsampling_type == b'0' {
        result.subsampling = Some(VideoChromaSampling::K444);
    } else if subsampling_type == b'1' {
        result.subsampling = Some(VideoChromaSampling::K422);
    } else if subsampling_type == b'2' {
        result.subsampling = Some(VideoChromaSampling::K420);
    } else {
        return None;
    }

    Some(result)
}

/// Parses AVC/H.264 codec ids as outlined in RFC 6381 and ISO-14496-10.
pub fn parse_avc_codec_id(codec_id: &str) -> Option<VideoType> {
    // Make sure we have avc1.xxxxxx or avc3.xxxxxx, where xxxxxx are hex
    // digits.
    if !codec_id.starts_with("avc1.") && !codec_id.starts_with("avc3.") {
        return None;
    }
    if codec_id.len() != 11 {
        return None;
    }
    let elem = hex_string_to_uint(&codec_id[5..])?;

    let level_byte = (elem & 0xFF) as u8;
    let constraints_byte = ((elem >> 8) & 0xFF) as u8;
    let profile_idc = ((elem >> 16) & 0xFF) as u8;

    // The lower two bits of `constraints_byte` are reserved and must be zero
    // according to ISO IEC 14496-10.
    if constraints_byte & 3 != 0 {
        return None;
    }

    // profile_idc values for each profile are taken from ISO IEC 14496-10 and
    // https://en.wikipedia.org/wiki/H.264/MPEG-4_AVC#Profiles
    let mut out_profile = match profile_idc {
        66 => VideoCodecProfile::H264Baseline,
        77 => VideoCodecProfile::H264Main,
        83 => VideoCodecProfile::H264ScalableBaseline,
        86 => VideoCodecProfile::H264ScalableHigh,
        88 => VideoCodecProfile::H264Extended,
        100 => VideoCodecProfile::H264High,
        110 => VideoCodecProfile::H264High10,
        118 => VideoCodecProfile::H264MultiviewHigh,
        122 => VideoCodecProfile::H264High422,
        128 => VideoCodecProfile::H264StereoHigh,
        244 => VideoCodecProfile::H264High444Predictive,
        _ => return None,
    };

    // Constraint set flags 3 through 5 are not taken into account yet.
    let constraint_set0_flag = (constraints_byte >> 7) & 1;
    let constraint_set1_flag = (constraints_byte >> 6) & 1;
    let constraint_set2_flag = (constraints_byte >> 5) & 1;
    if constraint_set2_flag == 1 && out_profile > VideoCodecProfile::H264Extended {
        out_profile = VideoCodecProfile::H264Extended;
    }
    if constraint_set1_flag == 1 && out_profile > VideoCodecProfile::H264Main {
        out_profile = VideoCodecProfile::H264Main;
    }
    if constraint_set0_flag == 1 && out_profile > VideoCodecProfile::H264Baseline {
        out_profile = VideoCodecProfile::H264Baseline;
    }

    Some(VideoType {
        codec: VideoCodec::H264,
        profile: out_profile,
        level: VideoCodecLevel::from(level_byte),
        ..VideoType::default()
    })
}

/// Parses HEVC codec ids. The specification can be found in ISO IEC 14496-15
/// dated 2012 or newer in Annex E.3.
pub fn parse_hevc_codec_id(codec_id: &str) -> Option<VideoType> {
    if !codec_id.starts_with("hev1.") && !codec_id.starts_with("hvc1.") {
        return None;
    }

    // The longest HEVC codec id: 5 characters of prefix, 4 of profile, 9 of
    // profile compatibility, 5 of tier and level, and 18 of constraint bytes.
    const MAX_HEVC_CODEC_ID_LENGTH: usize = 5 + 4 + 9 + 5 + 18;

    if codec_id.len() > MAX_HEVC_CODEC_ID_LENGTH {
        return None;
    }

    let mut elem = split_trimmed_pieces(codec_id);

    if elem.len() < 4 {
        return None;
    }

    // An optional profile space letter, 'A' to 'C', is stripped. Its value is
    // not part of the result.
    if let Some(first) = elem[1].as_bytes().first() {
        if matches!(first, b'A' | b'B' | b'C') {
            elem[1] = &elem[1][1..];
        }
    }

    let general_profile_idc = string_to_uint(elem[1])?;
    if general_profile_idc > 0x1f {
        return None;
    }

    let general_profile_compatibility_flags = hex_string_to_uint(elem[2])?;

    let mut out_profile = VideoCodecProfile::Unknown;
    let flags = general_profile_compatibility_flags;
    // Spec A.3.8
    if general_profile_idc == 11 || (flags & 2048) != 0 {
        out_profile = VideoCodecProfile::HevcHighThroughputScreenExtended;
    }
    // Spec H.11.1.2
    if general_profile_idc == 10 || (flags & 1024) != 0 {
        out_profile = VideoCodecProfile::HevcScalableRext;
    }
    // Spec A.3.7
    if general_profile_idc == 9 || (flags & 512) != 0 {
        out_profile = VideoCodecProfile::HevcScreenExtended;
    }
    // Spec I.11.1.1
    if general_profile_idc == 8 || (flags & 256) != 0 {
        out_profile = VideoCodecProfile::Hevc3dMain;
    }
    // Spec H.11.1.1
    if general_profile_idc == 7 || (flags & 128) != 0 {
        out_profile = VideoCodecProfile::HevcScalableMain;
    }
    // Spec G.11.1.1
    if general_profile_idc == 6 || (flags & 64) != 0 {
        out_profile = VideoCodecProfile::HevcMultiviewMain;
    }
    // Spec A.3.6
    if general_profile_idc == 5 || (flags & 32) != 0 {
        out_profile = VideoCodecProfile::HevcHighThroughput;
    }
    // Spec A.3.5
    if general_profile_idc == 4 || (flags & 16) != 0 {
        out_profile = VideoCodecProfile::HevcRext;
    }
    // Spec A.3.3
    // NOTICE: Do not change the order of below sections.
    if general_profile_idc == 2 || (flags & 4) != 0 {
        out_profile = VideoCodecProfile::HevcMain10;
    }
    // Spec A.3.2
    if general_profile_idc == 1 || (flags & 2) != 0 {
        out_profile = VideoCodecProfile::HevcMain;
    }
    // Spec A.3.4
    if general_profile_idc == 3 || (flags & 8) != 0 {
        out_profile = VideoCodecProfile::HevcMainStillPicture;
    }

    if out_profile == VideoCodecProfile::Unknown {
        return None;
    }

    // The tier is 'L' (main tier, 0) or 'H' (high tier, 1).
    let tier_first = elem[3].as_bytes().first().copied();
    if tier_first != Some(b'L') && tier_first != Some(b'H') {
        return None;
    }
    elem[3] = &elem[3][1..];

    let general_level_idc = string_to_uint(elem[3])?;
    if general_level_idc > 0xff {
        return None;
    }

    let mut constraint_flags = [0u8; 6];

    if elem.len() > 10 {
        return None;
    }

    // ISO/IEC 14496-15, section E.3: each of the 6 bytes of the constraint
    // flags, as a hex number, separated by periods. Trailing bytes that are
    // zero may be omitted.
    for (i, piece) in elem.iter().enumerate().skip(4) {
        let constr_byte = hex_string_to_uint(piece)?;
        if constr_byte > 0xFF {
            return None;
        }
        if let Some(slot) = constraint_flags.get_mut(i - 4) {
            *slot = constr_byte as u8;
        }
    }

    let mut bit_depth: Option<u8> = None;
    let mut subsampling: Option<VideoChromaSampling> = None;

    // HEVC spec 7.3.3: for range extension, the low 4 bits of
    // constraint_flags[0] contain the max bit constraint flags for 12b/10b/8b,
    // followed by the yuv422 chroma sampling constraint flag.
    // constraint_flags[1] contains the yuv420 chroma sampling and monochrome
    // constraint flags.
    if out_profile == VideoCodecProfile::HevcRext {
        let max_bits_flag = (constraint_flags[0] >> 1) & 0b111;
        let max_422_flag = constraint_flags[0] & 0b1 != 0;
        let max_420_flag = constraint_flags[1] >> 7 != 0;
        let max_monochrome_flag = (constraint_flags[1] >> 6) & 0b1 != 0;

        // Spec Table A.2
        bit_depth = Some(match max_bits_flag {
            0b000 => 16,
            0b100 => 12,
            0b110 => 10,
            0b111 => 8,
            _ => return None,
        });

        if max_monochrome_flag && (!max_422_flag || !max_420_flag) {
            return None;
        }
        if max_420_flag && !max_422_flag {
            return None;
        }

        subsampling = Some(if max_monochrome_flag {
            VideoChromaSampling::K400
        } else if max_420_flag {
            VideoChromaSampling::K420
        } else if max_422_flag {
            VideoChromaSampling::K422
        } else {
            VideoChromaSampling::K444
        });
    }

    // Bit depth and chroma subsampling are configured only for range
    // extension.
    Some(VideoType {
        codec: VideoCodec::HEVC,
        profile: out_profile,
        level: general_level_idc,
        color_space: VideoColorSpace::new(
            PrimaryID::Unspecified,
            TransferID::Unspecified,
            MatrixID::Unspecified,
            RangeID::Derived,
        ),
        subsampling,
        bit_depth,
        ..VideoType::default()
    })
}

/// Parses Dolby Vision codec id strings. The specification can be found in
/// the Dolby Vision MPEG-DASH specification, version 2.0.
pub fn parse_dolby_vision_codec_id(codec_id: &str) -> Option<VideoType> {
    if !is_dolby_vision_avc_codec_id(codec_id)
        && !is_dolby_vision_hevc_codec_id(codec_id)
        && !is_dolby_vision_av1_codec_id(codec_id)
    {
        return None;
    }

    // 5 characters of FOURCC, a period, 2 digits of profile, a period and 2
    // digits of level.
    const MAX_DV_CODEC_ID_LENGTH: usize = 5 + 1 + 2 + 1 + 2;

    if codec_id.len() > MAX_DV_CODEC_ID_LENGTH {
        return None;
    }

    let elem = split_trimmed_pieces(codec_id);

    if elem.len() != 3 {
        return None;
    }

    // Profile string should be two digits.
    let profile_id = string_to_uint(elem[1]);
    let profile_id = match profile_id {
        Some(id) if elem[1].len() == 2 && id <= 20 => id,
        _ => return None,
    };

    let mut result = VideoType {
        codec: VideoCodec::DolbyVision,
        ..VideoType::default()
    };

    // Only profiles 0, 4, 5, 7, 8, 9, 10 and 20 are valid. Profile 0 and 9 are
    // encoded based on AVC, profile 4, 5, 7, 8 and 20 are based on HEVC,
    // profile 10 is based on AV1.
    match profile_id {
        0 | 9 => {
            if !is_dolby_vision_avc_codec_id(codec_id) {
                return None;
            }
            result.profile = if profile_id == 0 {
                VideoCodecProfile::DolbyVisionProfile0
            } else {
                VideoCodecProfile::DolbyVisionProfile9
            };
        }
        5 | 7 | 8 | 20 => {
            if !is_dolby_vision_hevc_codec_id(codec_id) {
                return None;
            }
            result.profile = match profile_id {
                5 => VideoCodecProfile::DolbyVisionProfile5,
                7 => VideoCodecProfile::DolbyVisionProfile7,
                8 => VideoCodecProfile::DolbyVisionProfile8,
                _ => VideoCodecProfile::DolbyVisionProfile20,
            };
        }
        10 => {
            if !is_dolby_vision_av1_codec_id(codec_id) {
                return None;
            }
            result.profile = VideoCodecProfile::DolbyVisionProfile10;
        }
        _ => return None,
    }

    // Level string should be two digits.
    let level_id = string_to_uint(elem[2]);
    let level_id = match level_id {
        Some(id) if elem[2].len() == 2 && (1..=13).contains(&id) => id,
        _ => return None,
    };

    result.level = level_id;
    Some(result)
}

/// Parses any of the codec strings that this file knows.
pub fn parse_codec(codec_id: &str) -> Option<VideoType> {
    let elem = split_trimmed_pieces(codec_id);
    if elem.is_empty() {
        return None;
    }

    if codec_id == "vp8" || codec_id == "vp8.0" {
        return Some(VideoType {
            codec: VideoCodec::VP8,
            profile: VideoCodecProfile::Vp8Any,
            level: NO_VIDEO_CODEC_LEVEL,
            ..VideoType::default()
        });
    }

    if codec_id == "theora" {
        return Some(VideoType {
            codec: VideoCodec::Theora,
            profile: VideoCodecProfile::TheoraAny,
            level: NO_VIDEO_CODEC_LEVEL,
            ..VideoType::default()
        });
    }

    if let Some(result) = parse_new_style_vp9_codec_id(codec_id) {
        return Some(result);
    }

    if let Some(result) = parse_legacy_vp9_codec_id(codec_id) {
        return Some(result);
    }

    if let Some(result) = parse_av1_codec_id(codec_id) {
        return Some(result);
    }

    if let Some(result) = parse_av2_codec_id(codec_id) {
        return Some(result);
    }

    if let Some(result) = parse_avc_codec_id(&translate_legacy_avc1_codec_ids(codec_id)) {
        return Some(result);
    }

    if let Some(result) = parse_hevc_codec_id(codec_id) {
        return Some(result);
    }

    if let Some(result) = parse_dolby_vision_codec_id(codec_id) {
        return Some(result);
    }

    None
}

/// Returns the codec of `codec_id`, or `VideoCodec::Unknown`.
pub fn string_to_video_codec(codec_id: &str) -> VideoCodec {
    match parse_codec(codec_id) {
        Some(result) => result.codec,
        None => VideoCodec::Unknown,
    }
}

/// Translates legacy avc1 codec ids (like avc1.66.30 or avc1.77.31) into new
/// style standard avc1 codec ids like avc1.4D002F. If the input codec is not
/// recognized as a legacy codec id, returns the input string unchanged.
///
/// Special handling for old, pre-RFC 6381 format avc1 strings. The old format
/// was avc1.<profile>.<level>, where <profile> is the H.264 profile_idc as a
/// decimal number (66 baseline, 77 main, 100 high) and <level> is the H.264
/// level multiplied by 10, also a decimal number (31 is level 3.1).
pub fn translate_legacy_avc1_codec_ids(codec_id: &str) -> String {
    let (level_start, prefix) = if codec_id.starts_with("avc1.66.") {
        (8, "avc1.4200")
    } else if codec_id.starts_with("avc1.77.") {
        (8, "avc1.4D00")
    } else if codec_id.starts_with("avc1.100.") {
        (9, "avc1.6400")
    } else {
        (0, "")
    };

    if level_start > 0 {
        if let Some(level) = codec_id
            .get(level_start..)
            .and_then(string_to_uint)
            .filter(|level| *level < 256)
        {
            // This is a valid legacy avc1 codec id. Return the codec id
            // translated into RFC 6381 format.
            return format!("{prefix}{:02X}", level);
        }
    }

    // This is not a valid legacy avc1 codec id. Return the original codec id.
    codec_id.to_string()
}

#[cfg(test)]
mod tests;
