// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/supported_types_unittest.cc`, for the Linux desktop
//! build flags that [`super`] uses. The tests that the C++ compiles only for
//! other build flags are not here: the platform HEVC tests (`ENABLE_PLATFORM_HEVC`
//! is false), the dav2d branch of the AV2 test (`ENABLE_DAV2D_DECODER` is false),
//! and the Windows, Mac and Android tests.

use super::*;
use media_base_s2::audio_codecs::AudioCodecProfile;
use media_base_s2::media_switches::IAMF_AUDIO_DECODING;
use media_base_s2::media_switches::{is_iamf_audio_decoding_supported, OPEN_H264_SOFTWARE_ENCODER};
use media_base_s3::eme_constants::BUILD_USE_PROPRIETARY_CODECS as K_PROP_CODECS_ENABLED;
use media_base_s4::video_color_space::{get_matrix_id, get_primary_id, get_transfer_id};
use std::collections::BTreeSet;

fn cs(
    primaries: PrimaryID,
    transfer: TransferID,
    matrix: MatrixID,
    range: RangeID,
) -> VideoColorSpace {
    VideoColorSpace::new(primaries, transfer, matrix, range)
}

fn rec709() -> VideoColorSpace {
    cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    )
}

fn vt(codec: VideoCodec, profile: VideoCodecProfile, color_space: VideoColorSpace) -> VideoType {
    VideoType {
        codec,
        profile,
        color_space,
        ..VideoType::default()
    }
}

fn vt_hdr(
    codec: VideoCodec,
    profile: VideoCodecProfile,
    color_space: VideoColorSpace,
    hdr: HdrMetadataType,
) -> VideoType {
    VideoType {
        hdr_metadata_type: hdr,
        ..vt(codec, profile, color_space)
    }
}

fn decoder(t: &VideoType) -> bool {
    is_decoder_supported_video_type(None, &FeatureList::default(), t)
}

fn encoder(t: &VideoType) -> bool {
    is_encoder_supported_video_type(None, &FeatureList::default(), t)
}

fn decoder_audio(t: &AudioType) -> bool {
    is_decoder_supported_audio_type(None, &FeatureList::default(), t)
}

fn audio(codec: AudioCodec) -> AudioType {
    AudioType {
        codec,
        profile: AudioCodecProfile::Unknown,
        spatial_rendering: false,
    }
}

#[test]
fn is_decoder_supported_video_type_basics() {
    let color_space = rec709();
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::Theora,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::Unknown,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::VC1,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::MPEG2,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert_eq!(
        decoder(&vt(
            VideoCodec::H264,
            VideoCodecProfile::H264Baseline,
            color_space
        )),
        K_PROP_CODECS_ENABLED
    );
    assert!(!decoder(&vt(
        VideoCodec::MPEG4,
        VideoCodecProfile::Unknown,
        color_space
    )));
    // HEVC has no platform decoder in the Linux build.
    assert!(!decoder(&vt(
        VideoCodec::HEVC,
        VideoCodecProfile::Unknown,
        color_space
    )));
}

#[test]
fn vp9_transfer_functions() {
    let supported = BTreeSet::from([
        TransferID::Gamma22,
        TransferID::Unspecified,
        TransferID::Bt709,
        TransferID::Smpte170M,
        TransferID::Bt2020Ten,
        TransferID::Bt2020Twelve,
        TransferID::Iec61966Part21,
        TransferID::Gamma28,
        TransferID::Smpte240M,
        TransferID::Linear,
        TransferID::Log,
        TransferID::LogSqrt,
        TransferID::Bt1361Ecg,
        TransferID::Smpte2084,
        TransferID::Iec61966Part24,
        TransferID::SmpteSt4281,
        TransferID::AribStdB67,
    ]);
    let mut num_found = 0;
    for i in 0..=256 {
        let color_space = cs(
            PrimaryID::Bt709,
            get_transfer_id(i),
            MatrixID::Bt709,
            RangeID::Limited,
        );
        let found = supported.contains(&color_space.transfer());
        if found {
            num_found += 1;
        }
        assert_eq!(
            found,
            decoder(&vt(
                VideoCodec::VP9,
                VideoCodecProfile::Vp9Profile0,
                color_space
            )),
            "transfer {i}"
        );
    }
    assert_eq!(supported.len(), num_found);
}

#[test]
fn vp9_primaries() {
    let supported = BTreeSet::from([
        PrimaryID::Bt709,
        PrimaryID::Unspecified,
        PrimaryID::Bt470M,
        PrimaryID::Bt470BG,
        PrimaryID::Smpte170M,
        PrimaryID::Smpte240M,
        PrimaryID::Film,
        PrimaryID::Bt2020,
        PrimaryID::SmpteSt4281,
        PrimaryID::SmpteRp4312,
        PrimaryID::SmpteEg4321,
        PrimaryID::Ebu3213E,
    ]);
    let mut num_found = 0;
    for i in 0..=256 {
        let color_space = cs(
            get_primary_id(i),
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        );
        let found = supported.contains(&color_space.primaries());
        if found {
            num_found += 1;
        }
        assert_eq!(
            found,
            decoder(&vt(
                VideoCodec::VP9,
                VideoCodecProfile::Vp9Profile0,
                color_space
            )),
            "primaries {i}"
        );
    }
    assert_eq!(supported.len(), num_found);
}

#[test]
fn vp9_matrix() {
    let supported = BTreeSet::from([
        MatrixID::Bt709,
        MatrixID::Unspecified,
        MatrixID::Bt470BG,
        MatrixID::Smpte170M,
        MatrixID::Bt2020Ncl,
        MatrixID::Rgb,
        MatrixID::Fcc,
        MatrixID::Smpte240M,
        MatrixID::YCoCg,
        MatrixID::YDzDx,
    ]);
    let mut num_found = 0;
    for i in 0..=256 {
        let color_space = cs(
            PrimaryID::Bt709,
            TransferID::Bt709,
            get_matrix_id(i),
            RangeID::Limited,
        );
        let found = supported.contains(&color_space.matrix());
        if found {
            num_found += 1;
        }
        assert_eq!(
            found,
            decoder(&vt(
                VideoCodec::VP9,
                VideoCodecProfile::Vp9Profile0,
                color_space
            )),
            "matrix {i}"
        );
    }
    assert_eq!(supported.len(), num_found);
}

#[test]
fn vp9_profiles() {
    let color_space = rec709();
    for profile in [
        VideoCodecProfile::Vp9Profile0,
        VideoCodecProfile::Vp9Profile1,
        VideoCodecProfile::Vp9Profile2,
        VideoCodecProfile::Vp9Profile3,
    ] {
        assert!(
            decoder(&vt(VideoCodec::VP9, profile, color_space)),
            "{profile:?}"
        );
    }
}

#[test]
fn av2_profiles_are_off_without_dav2d() {
    // The dav2d decoder is not built in the Linux build, so the feature does
    // not matter.
    let color_space = rec709();
    let mut features = FeatureList::default();
    features.set_enabled(&DAV2D_VIDEO_DECODER, true);
    let t = vt(
        VideoCodec::AV2,
        VideoCodecProfile::Av2Main42010Ip0,
        color_space,
    );
    assert!(!is_decoder_supported_video_type(None, &features, &t));
    assert!(!decoder(&t));
}

#[test]
fn spatial_rendering_is_not_supported() {
    for codec in [
        AudioCodec::Eac3,
        AudioCodec::Aac,
        AudioCodec::Mp3,
        AudioCodec::Pcm,
        AudioCodec::Vorbis,
        AudioCodec::Flac,
        AudioCodec::AmrNb,
        AudioCodec::AmrWb,
        AudioCodec::PcmMulaw,
        AudioCodec::GsmMs,
        AudioCodec::PcmS16be,
        AudioCodec::PcmS24be,
        AudioCodec::Opus,
        AudioCodec::PcmAlaw,
        AudioCodec::Alac,
        AudioCodec::Ac3,
        AudioCodec::MpegHAudio,
        AudioCodec::Dts,
        AudioCodec::DtsXp2,
        AudioCodec::Ac4,
        AudioCodec::Unknown,
    ] {
        let t = AudioType {
            codec,
            profile: AudioCodecProfile::Unknown,
            spatial_rendering: true,
        };
        assert!(!decoder_audio(&t), "{codec:?}");
    }
}

#[test]
fn iamf_support_tracks_decoder_availability() {
    let iamf = audio(AudioCodec::Iamf);
    let mut features = FeatureList::default();
    features.set_enabled(&IAMF_AUDIO_DECODING, false);
    assert_eq!(
        is_iamf_audio_decoding_supported(&features),
        media_base_s2::media_switches::BUILD_ENABLE_PLATFORM_IAMF_AUDIO
    );
    assert_eq!(
        is_default_decoder_supported_audio_type(&features, &iamf),
        media_base_s2::media_switches::BUILD_ENABLE_PLATFORM_IAMF_AUDIO
    );
    features.set_enabled(&IAMF_AUDIO_DECODING, true);
    assert!(is_iamf_audio_decoding_supported(&features));
    assert!(is_default_decoder_supported_audio_type(&features, &iamf));
}

#[test]
fn xhe_aac_supported() {
    let aac = AudioType {
        codec: AudioCodec::Aac,
        profile: AudioCodecProfile::XheAac,
        spatial_rendering: false,
    };
    assert!(!decoder_audio(&aac));
    update_default_decoder_supported_audio_types(&BTreeSet::from([aac]));
    // The platform XHE-AAC decoders are on Android, Mac and Windows only.
    assert!(!decoder_audio(&aac));
    update_default_decoder_supported_audio_types(&BTreeSet::new());
}

#[test]
fn hdr_metadata_basics() {
    let mut color_space = rec709();
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::Theora,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space,
        HdrMetadataType::SmpteSt2086
    )));

    color_space = cs(
        PrimaryID::SmpteRp4312,
        TransferID::Smpte2084,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::Theora,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(decoder(&vt_hdr(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space,
        HdrMetadataType::SmpteSt2086
    )));

    color_space = cs(
        PrimaryID::Bt2020,
        TransferID::AribStdB67,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        color_space
    )));
    assert!(!decoder(&vt(
        VideoCodec::Theora,
        VideoCodecProfile::Unknown,
        color_space
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space,
        HdrMetadataType::SmpteSt2086
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::DolbyVision,
        VideoCodecProfile::DolbyVisionProfile5,
        color_space,
        HdrMetadataType::SmpteSt2094_10
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        color_space,
        HdrMetadataType::SmpteSt2094_40
    )));
}

#[test]
fn encoder_h264_profiles() {
    let is_h264_supported = is_open_h264_software_encoder_enabled(&FeatureList::default());
    let baseline = vt(
        VideoCodec::H264,
        VideoCodecProfile::H264Baseline,
        VideoColorSpace::default(),
    );
    let main = vt(
        VideoCodec::H264,
        VideoCodecProfile::H264Main,
        VideoColorSpace::default(),
    );
    let high = vt(
        VideoCodec::H264,
        VideoCodecProfile::H264High,
        VideoColorSpace::default(),
    );
    let extended = vt(
        VideoCodec::H264,
        VideoCodecProfile::H264Extended,
        VideoColorSpace::default(),
    );
    assert_eq!(encoder(&baseline), is_h264_supported);
    assert_eq!(encoder(&main), is_h264_supported);
    assert_eq!(encoder(&high), is_h264_supported);
    assert_eq!(encoder(&extended), is_h264_supported);
    assert!(!encoder(&vt(
        VideoCodec::H264,
        VideoCodecProfile::H264High10,
        VideoColorSpace::default()
    )));
    assert!(!encoder(&vt(
        VideoCodec::H264,
        VideoCodecProfile::H264High422,
        VideoColorSpace::default()
    )));
}

#[test]
fn encoder_vp8_hevc_vp9_av1_profiles() {
    let default_color = VideoColorSpace::default();
    assert!(encoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        default_color
    )));
    assert!(!encoder(&vt(
        VideoCodec::HEVC,
        VideoCodecProfile::HevcMain,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile1,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile2,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile3,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        default_color
    )));
    assert!(encoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileHigh,
        default_color
    )));
    assert!(!encoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfilePro,
        default_color
    )));
}

#[test]
fn encoder_built_in_and_optional_types() {
    let features = FeatureList::default();
    let default_color = VideoColorSpace::default();
    let h264_baseline = vt(
        VideoCodec::H264,
        VideoCodecProfile::H264Baseline,
        default_color,
    );
    assert_eq!(
        is_encoder_built_in_video_type(&features, &h264_baseline),
        is_open_h264_software_encoder_enabled(&features)
    );
    assert!(is_encoder_built_in_video_type(
        &features,
        &vt(
            VideoCodec::AV1,
            VideoCodecProfile::Av1ProfileMain,
            default_color
        )
    ));
    assert!(is_encoder_built_in_video_type(
        &features,
        &vt(
            VideoCodec::VP9,
            VideoCodecProfile::Vp9Profile0,
            default_color
        )
    ));
    assert!(is_encoder_built_in_video_type(
        &features,
        &vt(VideoCodec::VP8, VideoCodecProfile::Vp8Any, default_color)
    ));
    assert!(!is_encoder_built_in_video_type(
        &features,
        &vt(VideoCodec::HEVC, VideoCodecProfile::HevcMain, default_color)
    ));
    assert!(!is_encoder_built_in_video_type(
        &features,
        &vt(
            VideoCodec::AV1,
            VideoCodecProfile::Av1ProfilePro,
            default_color
        )
    ));

    assert_eq!(
        is_encoder_optional_video_type(&features, &h264_baseline),
        !is_open_h264_software_encoder_enabled(&features)
    );
    assert!(!is_encoder_optional_video_type(
        &features,
        &vt(
            VideoCodec::AV1,
            VideoCodecProfile::Av1ProfileMain,
            default_color
        )
    ));
    assert!(!is_encoder_optional_video_type(
        &features,
        &vt(VideoCodec::HEVC, VideoCodecProfile::HevcMain, default_color)
    ));
    assert!(!is_encoder_optional_video_type(
        &features,
        &vt(
            VideoCodec::VP9,
            VideoCodecProfile::Vp9Profile0,
            default_color
        )
    ));
    assert!(!is_encoder_optional_video_type(
        &features,
        &vt(VideoCodec::VP8, VideoCodecProfile::Vp8Any, default_color)
    ));
}

#[test]
fn is_decoder_built_in_video_codec_list() {
    let features = FeatureList::default();
    assert!(is_decoder_built_in_video_codec(&features, VideoCodec::H264));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::Theora
    ));
    assert!(is_decoder_built_in_video_codec(&features, VideoCodec::VP8));
    assert!(is_decoder_built_in_video_codec(&features, VideoCodec::VP9));
    assert!(is_decoder_built_in_video_codec(&features, VideoCodec::AV1));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::Unknown
    ));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::MPEG4
    ));
    assert!(!is_decoder_built_in_video_codec(&features, VideoCodec::VC1));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::MPEG2
    ));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::HEVC
    ));
    assert!(!is_decoder_built_in_video_codec(
        &features,
        VideoCodec::DolbyVision
    ));
    assert!(!is_decoder_built_in_video_codec(&features, VideoCodec::AV2));
}

#[test]
fn may_have_and_allow_select_os_software_encoder_on_linux() {
    let features = FeatureList::default();
    // Only macOS has an OS HEVC software encoder, and only macOS and Android
    // have an OS H.264 software encoder. The Linux build has neither.
    assert!(!may_have_and_allow_select_os_software_encoder(
        &features,
        VideoCodec::HEVC
    ));
    assert!(!may_have_and_allow_select_os_software_encoder(
        &features,
        VideoCodec::H264
    ));
}

#[test]
fn color_space_unusual_but_valid_vp9() {
    let level_zero = VideoCodecProfile::Vp9Profile0;
    let valid = [
        cs(
            PrimaryID::Bt2020,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::SmpteSt4281,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::SmpteRp4312,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::Bt470M,
            TransferID::Gamma22,
            MatrixID::Fcc,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::Film,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::SmpteSt4281,
            TransferID::SmpteSt4281,
            MatrixID::YDzDx,
            RangeID::Full,
        ),
        cs(
            PrimaryID::Bt709,
            TransferID::Log,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::Bt709,
            TransferID::Linear,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Rgb,
            RangeID::Full,
        ),
    ];
    for color_space in valid {
        assert!(
            decoder(&vt(VideoCodec::VP9, level_zero, color_space)),
            "{color_space:?}"
        );
    }
}

#[test]
fn color_space_unusual_but_valid_av1() {
    let profile = VideoCodecProfile::Av1ProfileMain;
    let valid = [
        cs(
            PrimaryID::Bt2020,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::SmpteRp4312,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        cs(
            PrimaryID::SmpteSt4281,
            TransferID::SmpteSt4281,
            MatrixID::YDzDx,
            RangeID::Full,
        ),
        cs(
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Rgb,
            RangeID::Full,
        ),
    ];
    for color_space in valid {
        assert!(
            decoder(&vt(VideoCodec::AV1, profile, color_space)),
            "{color_space:?}"
        );
    }
}

#[test]
fn h264_bypasses_color_space_check() {
    let baseline = VideoCodecProfile::H264Baseline;
    assert_eq!(
        decoder(&vt(
            VideoCodec::H264,
            baseline,
            cs(
                PrimaryID::Ebu3213E,
                TransferID::Bt709,
                MatrixID::Bt709,
                RangeID::Limited
            )
        )),
        K_PROP_CODECS_ENABLED
    );
    assert_eq!(
        decoder(&vt(
            VideoCodec::H264,
            baseline,
            cs(
                PrimaryID::Invalid,
                TransferID::Invalid,
                MatrixID::Invalid,
                RangeID::Invalid
            )
        )),
        K_PROP_CODECS_ENABLED
    );
    assert_eq!(
        decoder(&vt(
            VideoCodec::H264,
            baseline,
            cs(
                PrimaryID::Bt2020,
                TransferID::Smpte2084,
                MatrixID::Bt2020Ncl,
                RangeID::Limited
            )
        )),
        K_PROP_CODECS_ENABLED
    );
}

#[test]
fn color_space_boundaries() {
    let vp9 = VideoCodecProfile::Vp9Profile0;
    let check = |color_space: VideoColorSpace| decoder(&vt(VideoCodec::VP9, vp9, color_space));

    assert!(check(cs(
        PrimaryID::Ebu3213E,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Invalid,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Invalid,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Invalid,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Invalid
    )));
    assert!(!check(cs(
        PrimaryID::Invalid,
        TransferID::Invalid,
        MatrixID::Invalid,
        RangeID::Invalid
    )));
    assert!(!decoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        cs(
            PrimaryID::Invalid,
            TransferID::Invalid,
            MatrixID::Invalid,
            RangeID::Invalid
        )
    )));
    // Mixed: each invalid component refuses the color space.
    assert!(!check(cs(
        PrimaryID::Bt2020,
        TransferID::Invalid,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(check(cs(
        PrimaryID::Ebu3213E,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Invalid,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Invalid
    )));
    // Unspecified components are accepted.
    assert!(check(cs(
        PrimaryID::Unspecified,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Limited
    )));
    assert!(check(cs(
        PrimaryID::Unspecified,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
    assert!(check(cs(
        PrimaryID::Bt2020,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Full
    )));
}

#[test]
fn profile_color_space_checks() {
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        cs(
            PrimaryID::Bt2020,
            TransferID::Bt2020Ten,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        cs(
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    // The Linux x86 build has high bit depth VP9.
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile2,
        cs(
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    assert!(decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile2,
        cs(
            PrimaryID::Bt2020,
            TransferID::AribStdB67,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    assert!(!decoder(&vt(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile2,
        cs(
            PrimaryID::Invalid,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited
        )
    )));
    assert!(decoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        cs(
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    assert!(decoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        cs(
            PrimaryID::Bt2020,
            TransferID::AribStdB67,
            MatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    )));
    assert!(!decoder(&vt(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        cs(
            PrimaryID::Invalid,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited
        )
    )));
    assert_eq!(
        decoder(&vt(
            VideoCodec::H264,
            VideoCodecProfile::H264High10,
            cs(
                PrimaryID::Bt2020,
                TransferID::Smpte2084,
                MatrixID::Bt2020Ncl,
                RangeID::Limited
            )
        )),
        K_PROP_CODECS_ENABLED
    );
}

#[test]
fn hdr_metadata_dolby_vision_h264_and_unspecified() {
    let pq = cs(
        PrimaryID::Bt2020,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    let hlg = cs(
        PrimaryID::Bt2020,
        TransferID::AribStdB67,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    assert!(!decoder(&vt_hdr(
        VideoCodec::DolbyVision,
        VideoCodecProfile::DolbyVisionProfile5,
        pq,
        HdrMetadataType::SmpteSt2094_10
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::DolbyVision,
        VideoCodecProfile::DolbyVisionProfile5,
        pq,
        HdrMetadataType::SmpteSt2094_40
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::DolbyVision,
        VideoCodecProfile::DolbyVisionProfile5,
        hlg,
        HdrMetadataType::SmpteSt2086
    )));

    let h264 = VideoCodecProfile::H264Baseline;
    assert_eq!(
        decoder(&vt_hdr(
            VideoCodec::H264,
            h264,
            pq,
            HdrMetadataType::SmpteSt2086
        )),
        K_PROP_CODECS_ENABLED
    );
    assert!(!decoder(&vt_hdr(
        VideoCodec::H264,
        h264,
        hlg,
        HdrMetadataType::SmpteSt2086
    )));
    assert!(!decoder(&vt_hdr(
        VideoCodec::H264,
        h264,
        pq,
        HdrMetadataType::SmpteSt2094_10
    )));

    let unspecified = cs(
        PrimaryID::Bt2020,
        TransferID::Unspecified,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    assert!(!decoder(&vt_hdr(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        unspecified,
        HdrMetadataType::SmpteSt2086
    )));
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        unspecified
    )));
}

#[test]
fn vp8_has_no_color_space_validation() {
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        cs(
            PrimaryID::Ebu3213E,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited
        )
    )));
    assert!(decoder(&vt(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        cs(
            PrimaryID::Invalid,
            TransferID::Invalid,
            MatrixID::Invalid,
            RangeID::Invalid
        )
    )));
}

#[test]
fn hdr_smpte_st2086_requires_pq() {
    let vp8 = VideoCodecProfile::Vp8Any;
    let check = |color_space: VideoColorSpace| {
        decoder(&vt_hdr(
            VideoCodec::VP8,
            vp8,
            color_space,
            HdrMetadataType::SmpteSt2086,
        ))
    };
    assert!(check(cs(
        PrimaryID::Bt2020,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt2020,
        TransferID::Bt2020Ten,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt2020,
        TransferID::Bt2020Twelve,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Linear,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited
    )));
    assert!(!check(cs(
        PrimaryID::Bt2020,
        TransferID::AribStdB67,
        MatrixID::Bt2020Ncl,
        RangeID::Limited
    )));
}

#[test]
fn color_space_ids_are_consistent_with_the_tests() {
    // The loops above rely on the id helpers mapping every value to a known id
    // or to the invalid one.
    assert_eq!(get_transfer_id(-1), TransferID::Invalid);
    assert_eq!(get_primary_id(-1), PrimaryID::Invalid);
    assert_eq!(get_matrix_id(-1), MatrixID::Invalid);
}

#[test]
fn update_caches_are_per_thread_and_replaceable() {
    let profiles = BTreeSet::from([VideoCodecProfile::HevcMain]);
    update_default_decoder_supported_video_profiles(&profiles);
    assert!(DECODER_VIDEO_PROFILE_CACHE
        .with(|cache| cache.is_profile_supported(&VideoCodecProfile::HevcMain)));
    update_default_decoder_supported_video_profiles(&BTreeSet::new());
    assert!(!DECODER_VIDEO_PROFILE_CACHE
        .with(|cache| cache.is_profile_supported(&VideoCodecProfile::HevcMain)));
    update_default_encoder_supported_video_profiles(&profiles);
    assert!(ENCODER_VIDEO_PROFILE_CACHE
        .with(|cache| cache.is_profile_supported(&VideoCodecProfile::HevcMain)));
    update_default_encoder_supported_video_profiles(&BTreeSet::new());
    update_default_decoder_supported_audio_types(&BTreeSet::new());
}

#[test]
fn client_answers_before_the_defaults() {
    struct Client {
        answer: bool,
    }
    impl SupportedTypesClient for Client {
        fn is_decoder_supported_audio_type(&mut self, _type_: &AudioType) -> bool {
            self.answer
        }
        fn is_decoder_supported_video_type(&mut self, _type_: &VideoType) -> bool {
            self.answer
        }
        fn is_encoder_supported_video_type(&mut self, _type_: &VideoType) -> bool {
            self.answer
        }
    }
    let features = FeatureList::default();
    let t = vt(VideoCodec::VP9, VideoCodecProfile::Vp9Profile0, rec709());
    let mut client = Client { answer: false };
    assert!(!is_decoder_supported_video_type(
        Some(&mut client),
        &features,
        &t
    ));
    let mut client = Client { answer: true };
    assert!(is_decoder_supported_video_type(
        Some(&mut client),
        &features,
        &t
    ));
    assert!(is_encoder_supported_video_type(
        Some(&mut client),
        &features,
        &t
    ));
    assert!(is_decoder_supported_audio_type(
        Some(&mut client),
        &features,
        &audio(AudioCodec::Unknown)
    ));
}

#[test]
fn open_h264_feature_is_checked() {
    let mut features = FeatureList::default();
    features.set_enabled(&OPEN_H264_SOFTWARE_ENCODER, false);
    assert!(!is_open_h264_software_encoder_enabled(&features));
}

#[test]
fn hevc_decoder_chromeos_branch_needs_feature_and_profile() {
    // The ChromeOS side of the HEVC decoder check: with the optional platform
    // decoder flag, the feature kPlatformHEVCDecoderSupport must be enabled and
    // the profile must be in the supplemental cache.
    let type_ = VideoType {
        codec: VideoCodec::HEVC,
        profile: VideoCodecProfile::HevcMain,
        color_space: rec709(),
        ..VideoType::default()
    };
    update_default_decoder_supported_video_profiles(&BTreeSet::new());
    let mut features = FeatureList::default();
    features.set_enabled(&PLATFORM_HEVC_DECODER_SUPPORT, false);
    assert!(!is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, true, true, true
    ));
    features.set_enabled(&PLATFORM_HEVC_DECODER_SUPPORT, true);
    // Enabled, but the profile is not in the cache.
    assert!(!is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, true, true, true
    ));
    update_default_decoder_supported_video_profiles(&BTreeSet::from([VideoCodecProfile::HevcMain]));
    assert!(is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, true, true, true
    ));
    // Not ChromeOS: the feature is not read.
    update_default_decoder_supported_video_profiles(&BTreeSet::new());
    features.set_enabled(&PLATFORM_HEVC_DECODER_SUPPORT, false);
    assert!(!is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, true, false, true
    ));
    // Without the optional platform decoder, the answer is true when HEVC
    // is built in. With the HEVC build flag off, the answer is always false.
    assert!(is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, true, false, false
    ));
}

#[test]
fn hevc_decoder_is_false_without_the_build_flag() {
    let type_ = VideoType {
        codec: VideoCodec::HEVC,
        profile: VideoCodecProfile::HevcMain,
        color_space: rec709(),
        ..VideoType::default()
    };
    update_default_decoder_supported_video_profiles(&BTreeSet::from([VideoCodecProfile::HevcMain]));
    let features = FeatureList::default();
    // With the build flag off, the check is false whatever the cache says.
    assert!(!is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, false, false, false
    ));
    assert!(!is_decoder_hevc_profile_supported_with_flags(
        &features, &type_, false, true, true
    ));
}
