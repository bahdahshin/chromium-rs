// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_codecs.h` and `audio_codecs.cc`.
//!
//! The codec ids are `&str`. A C++ `std::string` may hold any bytes, but
//! every comparison here is with ASCII, so a non-UTF-8 id is an unknown codec
//! in C++. Callers with raw bytes should map them to `AudioCodec::Unknown`.

use std::fmt;

use chromium_base::strings::{string_to_int, trim_ascii_whitespace};

/// `media::AudioCodec`. The values are histogrammed, so they do not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioCodec {
    Unknown = 0,
    Aac = 1,
    Mp3 = 2,
    Pcm = 3,
    Vorbis = 4,
    Flac = 5,
    AmrNb = 6,
    AmrWb = 7,
    PcmMulaw = 8,
    GsmMs = 9,
    PcmS16be = 10,
    PcmS24be = 11,
    Opus = 12,
    Eac3 = 13,
    PcmAlaw = 14,
    Alac = 15,
    Ac3 = 16,
    MpegHAudio = 17,
    Dts = 18,
    DtsXp2 = 19,
    Dtse = 20,
    Ac4 = 21,
    Iamf = 22,
}

/// `AudioCodec::kMaxValue`.
pub const AUDIO_CODEC_MAX_VALUE: AudioCodec = AudioCodec::Iamf;

/// `media::AudioCodecProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioCodecProfile {
    Unknown = 0,
    XheAac = 1,
    IamfSimple = 2,
    IamfBase = 3,
}

/// `AudioCodecProfile::kMaxValue`.
pub const AUDIO_CODEC_PROFILE_MAX_VALUE: AudioCodecProfile = AudioCodecProfile::IamfBase;

/// `GetCodecName`. The names come from ffmpeg's `codec_desc.c`.
pub fn get_codec_name(codec: AudioCodec) -> String {
    let name = match codec {
        AudioCodec::Unknown => "unknown",
        AudioCodec::Aac => "aac",
        AudioCodec::Mp3 => "mp3",
        AudioCodec::Pcm | AudioCodec::PcmS16be | AudioCodec::PcmS24be => "pcm",
        AudioCodec::Vorbis => "vorbis",
        AudioCodec::Flac => "flac",
        AudioCodec::AmrNb => "amr_nb",
        AudioCodec::AmrWb => "amr_wb",
        AudioCodec::PcmMulaw => "pcm_mulaw",
        AudioCodec::GsmMs => "gsm_ms",
        AudioCodec::Opus => "opus",
        AudioCodec::Iamf => "iamf",
        AudioCodec::PcmAlaw => "pcm_alaw",
        AudioCodec::Eac3 => "eac3",
        AudioCodec::Alac => "alac",
        AudioCodec::Ac3 => "ac3",
        AudioCodec::MpegHAudio => "mpeg-h-audio",
        AudioCodec::Dts => "dts",
        AudioCodec::DtsXp2 => "dtsx-p2",
        AudioCodec::Dtse => "dtse",
        AudioCodec::Ac4 => "ac4",
    };
    name.to_owned()
}

/// `GetProfileName`.
pub fn get_profile_name(profile: AudioCodecProfile) -> String {
    let name = match profile {
        AudioCodecProfile::Unknown => "unknown",
        AudioCodecProfile::XheAac => "xhe-aac",
        AudioCodecProfile::IamfSimple => "iamf-simple",
        AudioCodecProfile::IamfBase => "iamf-base",
    };
    name.to_owned()
}

/// `operator<<` for `AudioCodec`: writes `GetCodecName`.
impl fmt::Display for AudioCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&get_codec_name(*self))
    }
}

/// `StringToAudioCodec`.
pub fn string_to_audio_codec(codec_id: &str) -> AudioCodec {
    if codec_id == "aac" {
        return AudioCodec::Aac;
    }
    if codec_id == "ac-3" || codec_id == "mp4a.A5" || codec_id == "mp4a.a5" {
        return AudioCodec::Ac3;
    }
    if codec_id == "ac-4"
        || codec_id == "mp4a.AE"
        || codec_id == "mp4a.ae"
        || codec_id.starts_with("ac-4.")
    {
        return AudioCodec::Ac4;
    }
    if codec_id == "ec-3" || codec_id == "mp4a.A6" || codec_id == "mp4a.a6" {
        return AudioCodec::Eac3;
    }
    if codec_id == "dtsc" || codec_id == "mp4a.A9" || codec_id == "mp4a.a9" {
        return AudioCodec::Dts;
    }
    if codec_id == "dtse" || codec_id == "mp4a.AC" || codec_id == "mp4a.ac" {
        return AudioCodec::Dtse;
    }
    if codec_id == "dtsx" || codec_id == "mp4a.B2" || codec_id == "mp4a.b2" {
        return AudioCodec::DtsXp2;
    }
    if codec_id == "mp3" || codec_id == "mp4a.69" || codec_id == "mp4a.6B" {
        return AudioCodec::Mp3;
    }
    if codec_id == "alac" {
        return AudioCodec::Alac;
    }
    if codec_id == "flac" || codec_id == "fLaC" {
        return AudioCodec::Flac;
    }
    if codec_id.starts_with("mhm1.") || codec_id.starts_with("mha1.") {
        return AudioCodec::MpegHAudio;
    }
    if codec_id == "opus" || codec_id == "Opus" {
        return AudioCodec::Opus;
    }
    if codec_id == "vorbis" {
        return AudioCodec::Vorbis;
    }
    if codec_id.starts_with("mp4a.40.") {
        return AudioCodec::Aac;
    }
    if codec_id == "iamf" || codec_id.starts_with("iamf.") {
        return AudioCodec::Iamf;
    }
    AudioCodec::Unknown
}

/// `base::HexStringToUInt`. One leading `+` is accepted, as in
/// `base::StringToNumber`, then one or more hex digits. Whitespace and `-` give
/// `None`, and so does anything else.
fn hex_string_to_uint(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('+').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

/// Splits on `.`, trims whitespace from each part, and keeps empty parts
/// (`base::SplitStringPiece` with `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`).
fn split_codec_id(codec_id: &str) -> Vec<&str> {
    codec_id.split('.').map(trim_ascii_whitespace).collect()
}

/// `ParseDolbyAc4CodecId`. Returns `(bitstream_version, presentation_version,
/// presentation_level)` on success. The C++ out parameters, which may be null,
/// are this return value.
///
/// The C++ `DCHECK` that the first part is "ac-4" is not ported. It does not
/// hold for a first part such as "ac-4x", and the C++ rejects that input.
pub fn parse_dolby_ac4_codec_id(codec_id: &str) -> Option<(u8, u8, u8)> {
    // Reference: ETSI TS 103 190-2 v1.2.1 (2018-02), E.13 and 6.3.2.2.3.
    if !codec_id.starts_with("ac-4") {
        return None;
    }

    // "ac-4" (4), ".", two digits, ".", two digits, ".", two digits.
    const MAX_AC4_CODEC_ID_LENGTH: usize = 4 + 1 + 2 + 1 + 2 + 1 + 2;
    if codec_id.len() > MAX_AC4_CODEC_ID_LENGTH {
        return None;
    }

    let elem = split_codec_id(codec_id);
    if elem.len() != 4 {
        return None;
    }

    if string_to_audio_codec(elem[0]) != AudioCodec::Ac4 {
        return None;
    }

    // The bitstream version is "02". "00" and "01" are valid by the spec but
    // are not used.
    let bitstream_version = match hex_string_to_uint(elem[1]) {
        Some(value) if elem[1].len() == 2 && value == 0x02 => value,
        _ => return None,
    };

    // With bitstream version "02", presentation versions "01" and "02" are
    // valid. "02" is the AC-4 IMS case.
    let presentation_version = match hex_string_to_uint(elem[2]) {
        Some(value) if elem[2].len() == 2 && (value == 0x01 || value == 0x02) => value,
        _ => return None,
    };

    // The presentation level (mdcompat) is "00" to "07".
    let presentation_level = match hex_string_to_uint(elem[3]) {
        Some(value) if elem[3].len() == 2 && value <= 0x07 => value,
        _ => return None,
    };

    Some((
        bitstream_version as u8,
        presentation_version as u8,
        presentation_level as u8,
    ))
}

/// `ParseIamfCodecId`. Returns `(primary_profile, additional_profile)`. For
/// the bare id "iamf", which the C++ accepts for tests, the profiles are
/// `(0, 0)`. The C++ leaves its out parameters unset in that case.
pub fn parse_iamf_codec_id(codec_id: &str) -> Option<(u8, u8)> {
    // Reference: IAMF v1.0.0, 6.3. Codecs Parameter String.
    if !codec_id.starts_with("iamf") {
        return None;
    }

    // For test purposes only, just "iamf" is acceptable.
    if codec_id == "iamf" {
        return Some((0, 0));
    }

    // "iamf" (4), ".", three digits, ".", three digits, ".", and the codec
    // ("opus", "mp4a.40.2", "flac" or "ipcm"), up to 9 characters.
    const MAX_IAMF_CODEC_ID_LENGTH: usize = 4 + 1 + 3 + 1 + 3 + 1 + 9;
    if codec_id.len() > MAX_IAMF_CODEC_ID_LENGTH {
        return None;
    }

    let elem = split_codec_id(codec_id);
    if elem.len() < 4 {
        return None;
    }

    if string_to_audio_codec(elem[0]) != AudioCodec::Iamf {
        return None;
    }

    // The primary profile is three digits, 0 to 255.
    let primary_profile = match string_to_int::<u32>(elem[1]) {
        Some(value) if elem[1].len() == 3 && value <= 0xFF => value,
        _ => return None,
    };

    // The additional profile is three digits, 0 to 255.
    let additional_profile = match string_to_int::<u32>(elem[2]) {
        Some(value) if elem[2].len() == 3 && value <= 0xFF => value,
        _ => return None,
    };

    // The stream codec is "opus", "mp4a", "flac" or "ipcm", in any case.
    let codec = elem[3].to_ascii_lowercase();
    if codec.len() != 4 || !matches!(codec.as_str(), "opus" | "mp4a" | "flac" | "ipcm") {
        return None;
    }

    if codec == "mp4a" {
        // "mp4a" must be followed by "40" (MPEG-4 Audio) and "2" (AAC-LC).
        if elem.len() != 6 {
            return None;
        }

        match hex_string_to_uint(elem[4]) {
            Some(0x40) if elem[4].len() == 2 => {}
            _ => return None,
        }

        match hex_string_to_uint(elem[5]) {
            Some(0x02) if elem[5].len() == 1 => {}
            _ => return None,
        }
    }

    Some((primary_profile as u8, additional_profile as u8))
}
