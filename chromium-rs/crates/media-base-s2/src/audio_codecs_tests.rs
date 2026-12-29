// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_codecs_unittest.cc`.

use crate::audio_codecs::{
    get_codec_name, get_profile_name, parse_dolby_ac4_codec_id, parse_iamf_codec_id,
    string_to_audio_codec, AudioCodec, AudioCodecProfile,
};

#[test]
fn dolby_ac4_codec_ids() {
    assert_eq!(
        parse_dolby_ac4_codec_id("ac-4.02.01.00"),
        Some((0x02, 0x01, 0))
    );
    // For IMS case:
    assert_eq!(
        parse_dolby_ac4_codec_id("ac-4.02.02.00"),
        Some((0x02, 0x02, 0))
    );
    assert_eq!(
        parse_dolby_ac4_codec_id("ac-4.02.01.04"),
        Some((0x02, 0x01, 0x04))
    );

    assert_eq!(parse_dolby_ac4_codec_id("ac-4.00.00.00"), None);
    assert_eq!(parse_dolby_ac4_codec_id("ac-4.01.00.00"), None);
    assert_eq!(parse_dolby_ac4_codec_id("ac-4.02.00.00"), None);
    assert_eq!(parse_dolby_ac4_codec_id("ac-4.02.01.08"), None);
    assert_eq!(parse_dolby_ac4_codec_id("ac4.02.01.00"), None);
    assert_eq!(parse_dolby_ac4_codec_id("ac-4.02.01.00.00"), None);
}

#[test]
fn iamf_codec_ids() {
    assert!(parse_iamf_codec_id("iamf.000.000.opus").is_some());
    assert!(parse_iamf_codec_id("iamf.000.000.Opus").is_some());
    assert!(parse_iamf_codec_id("iamf.000.000.mp4a.40.2").is_some());
    assert!(parse_iamf_codec_id("iamf.000.000.flac").is_some());
    assert!(parse_iamf_codec_id("iamf.000.000.fLaC").is_some());
    assert!(parse_iamf_codec_id("iamf.000.000.ipcm").is_some());

    assert_eq!(parse_iamf_codec_id("iamf.000.000.ipcm"), Some((0x00, 0x00)));
    assert_eq!(parse_iamf_codec_id("iamf.001.001.ipcm"), Some((0x01, 0x01)));
    assert_eq!(parse_iamf_codec_id("iamf.000.001.ipcm"), Some((0x00, 0x01)));
    assert_eq!(parse_iamf_codec_id("iamf.001.000.ipcm"), Some((0x01, 0x00)));
    assert_eq!(parse_iamf_codec_id("iamf.001.002.ipcm"), Some((0x01, 0x02)));
    assert_eq!(parse_iamf_codec_id("iamf.255.255.ipcm"), Some((0xFF, 0xFF)));

    // Invalid codec strings
    assert_eq!(parse_iamf_codec_id(""), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.000.mp4a"), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.000.mp4a.30.5"), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.000.mp4a.40.5"), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.000.000.mp4a.40.2"), None);
    assert_eq!(parse_iamf_codec_id("iamf.256.000.Opus"), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.256.Opus"), None);
    assert_eq!(parse_iamf_codec_id("iamf.00.000.ipcm"), None);
    assert_eq!(parse_iamf_codec_id("iamf.000.00.ipcm"), None);
    assert_eq!(parse_iamf_codec_id("iamd.000.000.ipcm"), None);
    assert_eq!(parse_iamf_codec_id("ia.000.000.ipcm"), None);
    assert_eq!(parse_iamf_codec_id("iamfhvc1.000.000.opus"), None);
}

#[test]
fn codec_names_and_profiles() {
    assert_eq!(get_codec_name(AudioCodec::PcmS24be), "pcm");
    assert_eq!(get_codec_name(AudioCodec::DtsXp2), "dtsx-p2");
    assert_eq!(get_codec_name(AudioCodec::Iamf), "iamf");
    assert_eq!(get_profile_name(AudioCodecProfile::XheAac), "xhe-aac");
    assert_eq!(get_profile_name(AudioCodecProfile::IamfBase), "iamf-base");
    assert_eq!(AudioCodec::Iamf as i32, 22);
}

#[test]
fn string_to_codec() {
    assert_eq!(string_to_audio_codec("mp4a.40.29"), AudioCodec::Aac);
    assert_eq!(string_to_audio_codec("ac-4.02.01.00"), AudioCodec::Ac4);
    assert_eq!(string_to_audio_codec("mp4a.a5"), AudioCodec::Ac3);
    assert_eq!(string_to_audio_codec("mhm1.0x0B"), AudioCodec::MpegHAudio);
    assert_eq!(string_to_audio_codec("ac-4x"), AudioCodec::Unknown);
    assert_eq!(string_to_audio_codec(""), AudioCodec::Unknown);
}
