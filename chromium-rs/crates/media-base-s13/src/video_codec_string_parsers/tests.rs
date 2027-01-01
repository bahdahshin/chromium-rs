// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_codec_string_parsers_unittest.cc`.

use super::*;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::{MatrixID, PrimaryID, TransferID};
use ui_gfx_s3::color_space::RangeID;

#[test]
fn new_style_vp9_codec_ids() {
    // Old style is not subset of new style.
    assert!(parse_new_style_vp9_codec_id("vp8").is_none());
    assert!(parse_new_style_vp9_codec_id("vp9").is_none());

    // Parsing should fail when first 4 required fields are not provided.
    assert!(parse_new_style_vp9_codec_id("vp09").is_none());
    assert!(parse_new_style_vp9_codec_id("vp09.00").is_none());
    assert!(parse_new_style_vp9_codec_id("vp09.00.10").is_none());

    // Expect success when all required fields supplied (and valid).
    // TransferID not specified by string, should default to 709.
    {
        let result = parse_new_style_vp9_codec_id("vp09.00.10.08").expect("valid");
        assert_eq!(result.codec, VideoCodec::VP9);
        assert_eq!(result.profile, VideoCodecProfile::Vp9Profile0);
        assert_eq!(result.level, 10);
        assert_eq!(result.color_space.transfer(), TransferID::Bt709);
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K420));
        assert_eq!(result.bit_depth, Some(8));
    }

    // Verify profile's 1, 2, and 3 parse correctly.
    {
        let result = parse_new_style_vp9_codec_id("vp09.01.10.08").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::Vp9Profile1);
        assert_eq!(result.bit_depth, Some(8));
    }
    {
        let result = parse_new_style_vp9_codec_id("vp09.02.10.10").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::Vp9Profile2);
        assert_eq!(result.bit_depth, Some(10));
    }
    {
        let result = parse_new_style_vp9_codec_id("vp09.03.10.12").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::Vp9Profile3);
        assert_eq!(result.bit_depth, Some(12));
    }

    // Profile 4 is not a thing.
    assert!(parse_new_style_vp9_codec_id("vp09.04.10.08").is_none());

    // Verify valid levels parse correctly.
    const VALID_VP9_LEVELS: [u32; 14] = [10, 11, 20, 21, 30, 31, 40, 41, 50, 51, 52, 60, 61, 62];
    let mut num_valid_levels = 0;
    for i in 0..99u32 {
        // Write "i" as the level.
        let codec_string = format!("vp09.00.{:02}.08", i);
        if VALID_VP9_LEVELS.contains(&i) {
            let result = parse_new_style_vp9_codec_id(&codec_string).expect("valid");
            assert_eq!(result.profile, VideoCodecProfile::Vp9Profile0);
            assert_eq!(result.level, i);
            assert_eq!(result.color_space.transfer(), TransferID::Bt709);
            num_valid_levels += 1;
        } else {
            assert!(parse_new_style_vp9_codec_id(&codec_string).is_none());
        }
    }
    assert_eq!(VALID_VP9_LEVELS.len(), num_valid_levels);

    // Verify bitdepths. Only 8, 10, 12 are valid.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.8").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.12").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.13").is_none());

    // Verify chroma subsampling values.
    let subsampling = |codec: &str| {
        parse_new_style_vp9_codec_id(codec)
            .expect("valid")
            .subsampling
    };
    assert_eq!(
        subsampling("vp09.02.10.10.00"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        subsampling("vp09.02.10.10.01"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        subsampling("vp09.01.10.10"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        subsampling("vp09.03.10.10"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        subsampling("vp09.01.10.10.02"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        subsampling("vp09.03.10.10.02"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        subsampling("vp09.01.10.10.03"),
        Some(VideoChromaSampling::K444)
    );
    assert_eq!(
        subsampling("vp09.03.10.10.03"),
        Some(VideoChromaSampling::K444)
    );

    // Values 4 - 7 are reserved.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.04").is_none());

    // Test invalid profile + sampling combinations. These are invalid but due
    // to in the wild usage will just return the default subsampling value.
    assert_eq!(
        subsampling("vp09.00.10.10.02"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        subsampling("vp09.02.10.10.02"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        subsampling("vp09.02.10.10.03"),
        Some(VideoChromaSampling::K420)
    );

    // Verify a few color profiles.
    // BT709
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01").is_some());
    // BT2020
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.09").is_some());
    // 0 is invalid.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.00").is_none());
    // 23 - 255 are reserved.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.23").is_none());

    // Verify a few common EOTFs parse correctly.
    for eotf in [1, 4, 6, 14, 15, 13, 16] {
        let codec_string = format!("vp09.02.10.10.00.01.{:02}", eotf);
        let result =
            parse_new_style_vp9_codec_id(&codec_string).unwrap_or_else(|| panic!("eotf={eotf}"));
        // The C++ test casts the value to TransferID, whose values are the
        // ISO 23001-8 codes.
        assert_eq!(result.color_space.transfer() as i32, eotf, "eotf={eotf}");
    }

    // Verify 0 and 3 are reserved EOTF values.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.08.00.01.00").is_none());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.08.00.01.03").is_none());

    // Verify a few matrix coefficients.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.00").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.01").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.11").is_some());
    // Values 12 - 255 reserved.
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.12").is_none());

    // Verify full range flag (boolean 0 or 1).
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.01.00").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.01.01").is_some());
    assert!(parse_new_style_vp9_codec_id("vp09.02.10.10.00.01.01.01.02").is_none());
}

#[test]
fn av1_verify_required_values() {
    // Old style is not subset of new style.
    assert!(parse_av1_codec_id("av1").is_none());

    // Parsing should fail when first 4 required fields are not provided.
    assert!(parse_av1_codec_id("av01").is_none());
    assert!(parse_av1_codec_id("av01.0").is_none());
    assert!(parse_av1_codec_id("av01.0.04M").is_none());

    // Expect success when all required fields supplied (and valid).
    // TransferID not specified by string, should default to 709.
    {
        let result = parse_av1_codec_id("av01.0.04M.08").expect("valid");
        assert_eq!(result.codec, VideoCodec::AV1);
        assert_eq!(result.profile, VideoCodecProfile::Av1ProfileMain);
        assert_eq!(result.level, 4);
        assert_eq!(result.color_space.transfer(), TransferID::Bt709);
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K420));
        assert_eq!(result.bit_depth, Some(8));
    }

    // Verify high and pro profiles parse correctly.
    {
        let result = parse_av1_codec_id("av01.1.04M.10").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::Av1ProfileHigh);
        assert_eq!(result.bit_depth, Some(10));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K444));
    }
    {
        let result = parse_av1_codec_id("av01.2.04M.12").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::Av1ProfilePro);
        assert_eq!(result.bit_depth, Some(12));
    }

    // Leading zeros or negative values are forbidden.
    assert!(parse_av1_codec_id("av01.00.04M.08").is_none());
    assert!(parse_av1_codec_id("av01.-0.04M.08").is_none());
    assert!(parse_av1_codec_id("av01.-1.04M.08").is_none());

    // There are no profile values > 2.
    for i in 3..=9 {
        let codec_string = format!("av01.{}.00M.08", i);
        assert!(
            parse_av1_codec_id(&codec_string).is_none(),
            "{codec_string}"
        );
    }

    // Leading zeros are required for the level.
    assert!(parse_av1_codec_id("av01.0.4M.08").is_none());
    // Negative values are not allowed.
    assert!(parse_av1_codec_id("av01.0.-4M.08").is_none());

    // Verify valid levels parse correctly. Valid levels are 00 -> 31.
    for i in 0..99u32 {
        let codec_string = format!("av01.0.{:02}M.08", i);
        if i < 32 {
            let result = parse_av1_codec_id(&codec_string).expect("valid");
            assert_eq!(result.profile, VideoCodecProfile::Av1ProfileMain);
            assert_eq!(result.level, i);
            assert_eq!(result.color_space.transfer(), TransferID::Bt709);
        } else {
            assert!(
                parse_av1_codec_id(&codec_string).is_none(),
                "{codec_string}"
            );
        }
    }

    // Verify tier parses correctly. This port checks every ASCII character. A
    // byte above 0x7f is not valid UTF-8 on its own, and `&str` cannot carry
    // it.
    for c in 0u8..=127 {
        let codec_string = format!("av01.1.00{}.08", char::from(c));
        if c == b'M' || c == b'H' {
            let result = parse_av1_codec_id(&codec_string).expect("valid");
            assert_eq!(result.profile, VideoCodecProfile::Av1ProfileHigh);
            assert_eq!(result.level, 0);
            assert_eq!(result.color_space.transfer(), TransferID::Bt709);
        } else {
            assert!(
                parse_av1_codec_id(&codec_string).is_none(),
                "{codec_string}"
            );
        }
    }

    // Leading zeros are required for the bit depth.
    assert!(parse_av1_codec_id("av01.0.04M.8").is_none());

    // Verify bitdepths. Only 8, 10, 12 are valid.
    for i in 0..99 {
        let codec_string = format!("av01.0.00M.{:02}", i);
        if i == 8 || i == 10 || i == 12 {
            let result = parse_av1_codec_id(&codec_string).expect("valid");
            assert_eq!(result.profile, VideoCodecProfile::Av1ProfileMain);
            assert_eq!(result.level, 0);
            assert_eq!(result.color_space.transfer(), TransferID::Bt709);
        } else {
            assert!(
                parse_av1_codec_id(&codec_string).is_none(),
                "{codec_string}"
            );
        }
    }
}

#[test]
fn av1_verify_optional_monochrome() {
    // monochrome is either 0, 1 and leading zeros are not allowed.
    assert!(parse_av1_codec_id("av01.0.04M.08.00").is_none());
    // monochrome is not allowed with high profile.
    assert!(parse_av1_codec_id("av01.1.04M.08.1").is_none());

    for i in 0..=9 {
        let codec_string = format!("av01.0.00M.08.{}", i);
        if i < 2 {
            let result = parse_av1_codec_id(&codec_string).expect("valid");
            assert_eq!(
                result.subsampling,
                Some(if i == 0 {
                    VideoChromaSampling::K420
                } else {
                    VideoChromaSampling::K400
                })
            );
        } else {
            assert!(
                parse_av1_codec_id(&codec_string).is_none(),
                "{codec_string}"
            );
        }
    }
}

fn av1_subsampling(codec: &str) -> Option<VideoChromaSampling> {
    parse_av1_codec_id(codec).expect("valid").subsampling
}

#[test]
fn av1_verify_optional_subsampling() {
    // chroma subsampling values are {0,1}{0,1}{0,3} with the last value always
    // zero if either of the first two values are zero.
    assert_eq!(
        av1_subsampling("av01.1.00M.10.0.000"),
        Some(VideoChromaSampling::K444)
    );
    assert_eq!(
        av1_subsampling("av01.2.00M.10.0.000"),
        Some(VideoChromaSampling::K444)
    );
    assert_eq!(
        av1_subsampling("av01.2.00M.10.0.100"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.010"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.111"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.112"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.113"),
        Some(VideoChromaSampling::K420)
    );

    // Invalid cases.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.101").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.102").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.103").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.011").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.012").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.013").is_none());

    // These are invalid but due to in the wild usage will just return the
    // default subsampling value.
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.100"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        av1_subsampling("av01.1.00M.10.0.100"),
        Some(VideoChromaSampling::K444)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.000"),
        Some(VideoChromaSampling::K420)
    );
    // The last value may be non-zero if the first two values are non-zero.
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.110"),
        Some(VideoChromaSampling::K420)
    );
    assert_eq!(
        av1_subsampling("av01.2.00M.10.0.100"),
        Some(VideoChromaSampling::K422)
    );
    assert_eq!(
        av1_subsampling("av01.0.00M.10.0.010"),
        Some(VideoChromaSampling::K420)
    );

    for i in 2..=9 {
        for j in 2..=9 {
            for k in 4..=9 {
                let codec_string = format!("av01.0.00M.08.0.{}{}{}", i, j, k);
                assert!(
                    parse_av1_codec_id(&codec_string).is_none(),
                    "{codec_string}"
                );
            }
        }
    }
}

#[test]
fn av1_verify_optional_color_properties() {
    // Verify a few color properties. This is non-exhaustive since validation is
    // handled by common color space function. Below we validate only portions
    // specific to the AV1 codec string.

    // Leading zeros must be provided.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.000.1").is_none());
    // Negative values are not allowed.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.000.-1").is_none());

    // BT709
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.01").expect("valid");
        assert_eq!(result.color_space.primaries(), PrimaryID::Bt709);
    }
    // BT2020
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.09").expect("valid");
        assert_eq!(result.color_space.primaries(), PrimaryID::Bt2020);
    }
    // 0 is invalid.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.00").is_none());
    // 23 - 255 are reserved.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.23").is_none());

    // Leading zeros must be provided.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.1").is_none());
    // Negative values are not allowed.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.-1").is_none());

    // Verify a few common EOTFs parse correctly.
    for eotf in [1, 4, 6, 14, 15, 13, 16] {
        let codec_string = format!("av01.0.00M.10.0.110.01.{:02}", eotf);
        let result = parse_av1_codec_id(&codec_string).unwrap_or_else(|| panic!("eotf={eotf}"));
        assert_eq!(result.color_space.transfer() as i32, eotf, "eotf={eotf}");
    }

    // Verify 0 and 3 are reserved EOTF values.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.00").is_none());
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.03").is_none());

    // Leading zeros must be provided.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.1").is_none());
    // Negative values are not allowed.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.-1").is_none());

    // Verify a few matrix coefficients.
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00").expect("valid");
        assert_eq!(result.color_space.matrix(), MatrixID::Rgb);
    }
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.01.01.01").expect("valid");
        assert_eq!(result.color_space.matrix(), MatrixID::Bt709);
    }
    // Values 12 - 255 reserved. Though 12 at least is a valid value we should
    // support in the future.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.12").is_none());
    // Leading zeros are not allowed.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00.00").is_none());
    // Negative values are not allowed.
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00.-1").is_none());

    // Verify full range flag (boolean 0 or 1).
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00.0").expect("valid");
        assert_eq!(result.color_space.range(), RangeID::Limited);
    }
    {
        let result = parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00.1").expect("valid");
        assert_eq!(result.color_space.range(), RangeID::Full);
    }
    assert!(parse_av1_codec_id("av01.0.00M.10.0.110.01.01.00.2").is_none());
}

#[test]
fn av2_verify_required_values() {
    assert!(parse_av2_codec_id("av2").is_none());
    assert!(parse_av2_codec_id("av02").is_none());
    assert!(parse_av2_codec_id("av02.0").is_none());
    assert!(parse_av2_codec_id("av02.0.01M").is_none());

    // All three AV2 4CCs ("av2E", "av2e", and "av02") and both 1-digit (spec
    // examples) and 2-digit (spec prose) profile fields are accepted.
    let profile_cases: [(&str, VideoCodecProfile); 13] = [
        ("0", VideoCodecProfile::Av2Main42010Ip0),
        ("00", VideoCodecProfile::Av2Main42010Ip0),
        ("1", VideoCodecProfile::Av2Main42010Ip1),
        ("01", VideoCodecProfile::Av2Main42010Ip1),
        ("2", VideoCodecProfile::Av2Main42010Ip2),
        ("02", VideoCodecProfile::Av2Main42010Ip2),
        ("3", VideoCodecProfile::Av2Main42210Ip1),
        ("03", VideoCodecProfile::Av2Main42210Ip1),
        ("4", VideoCodecProfile::Av2Main44410Ip1),
        ("04", VideoCodecProfile::Av2Main44410Ip1),
        ("5", VideoCodecProfile::Av2Main444c12Ip2),
        ("05", VideoCodecProfile::Av2Main444c12Ip2),
        ("31", VideoCodecProfile::Av2Configurable),
    ];
    for fourcc in ["av2E", "av2e", "av02"] {
        for (field, expected_profile) in profile_cases {
            let codec_string = format!("{}.{}.01M.08", fourcc, field);
            let result = parse_av2_codec_id(&codec_string).expect("valid");
            assert_eq!(result.codec, VideoCodec::AV2, "{codec_string}");
            assert_eq!(result.profile, expected_profile, "{codec_string}");
            assert_eq!(result.level, 1, "{codec_string}");
            assert_eq!(result.bit_depth, Some(8), "{codec_string}");
            assert_eq!(
                result.subsampling,
                Some(VideoChromaSampling::K420),
                "{codec_string}"
            );
            assert_eq!(
                result.color_space,
                VideoColorSpace::rec709(),
                "{codec_string}"
            );
        }
    }

    assert!(parse_av2_codec_id("av02.000.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.6.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.06.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.12.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.30.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.32.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.-0.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.+0.01M.08").is_none());
    assert!(parse_av2_codec_id("av02.0.1M.08").is_none());
    assert!(parse_av2_codec_id("av02.0.32M.08").is_none());
    assert!(parse_av2_codec_id("av02.0.01L.08").is_none());
    assert!(parse_av2_codec_id("av02.0.01M.8").is_none());
    assert!(parse_av2_codec_id("av02.0.01M.16").is_none());
}

#[test]
fn av2_verify_channel_count_and_subsampling() {
    // channelCount: 1..4 (1 = mono, 2 = mono+alpha, 3 = color, 4 = color+alpha).
    assert!(parse_av2_codec_id("av02.0.01M.08.0").is_none());
    assert!(parse_av2_codec_id("av02.0.01M.08.03").is_none());
    assert!(parse_av2_codec_id("av02.0.01M.08.5").is_none());

    for channels in [1, 2] {
        let mono = parse_av2_codec_id(&format!("av02.0.01M.08.{}", channels)).expect("valid");
        assert_eq!(mono.subsampling, Some(VideoChromaSampling::K400));

        let mono_00 = parse_av2_codec_id(&format!("av02.0.01M.08.{}.00", channels)).expect("valid");
        assert_eq!(mono_00.subsampling, Some(VideoChromaSampling::K400));

        // Monochrome tracks have no chroma channels in 'pixi', so non-"00" is
        // invalid.
        assert!(parse_av2_codec_id(&format!("av02.0.01M.08.{}.22", channels)).is_none());
    }

    // 2-digit pixi chromaSubsampling (<subsampling_type><subsampling_location>).
    {
        let yuv444 = parse_av2_codec_id("av2E.00.04M.10.3.00").expect("valid");
        assert_eq!(yuv444.subsampling, Some(VideoChromaSampling::K444));
    }
    {
        let yuv422 = parse_av2_codec_id("av2E.00.04M.10.3.10").expect("valid");
        assert_eq!(yuv422.subsampling, Some(VideoChromaSampling::K422));
    }
    {
        let yuv420 = parse_av2_codec_id("av2E.00.04M.10.3.22").expect("valid");
        assert_eq!(yuv420.subsampling, Some(VideoChromaSampling::K420));
    }

    // AV1-style 3-digit subsampling, unsupported subsampling_type (>= 3), or
    // invalid subsampling_location (> 5) must fail.
    assert!(parse_av2_codec_id("av02.0.04M.10.3.112").is_none());
    assert!(parse_av2_codec_id("av02.0.04M.10.3.30").is_none());
    assert!(parse_av2_codec_id("av02.0.04M.10.3.26").is_none());

    // Full 10-field example from av2-isobmff Section 6 (#codecsparam).
    {
        let hdr = parse_av2_codec_id("av02.0.04M.10.4.22.09.16.09.0").expect("valid");
        assert_eq!(hdr.codec, VideoCodec::AV2);
        assert_eq!(hdr.profile, VideoCodecProfile::Av2Main42010Ip0);
        assert_eq!(hdr.level, 4);
        assert_eq!(hdr.bit_depth, Some(10));
        assert_eq!(hdr.subsampling, Some(VideoChromaSampling::K420));
        assert_eq!(hdr.color_space.primaries(), PrimaryID::Bt2020);
        assert_eq!(hdr.color_space.transfer(), TransferID::Smpte2084);
        assert_eq!(hdr.color_space.matrix(), MatrixID::Bt2020Ncl);
        assert_eq!(hdr.color_space.range(), RangeID::Limited);
    }
}

/// Parses each HEVC codec id, which must all be accepted.
fn hevc_accepts(codec_ids: &[&str]) -> Vec<VideoType> {
    codec_ids
        .iter()
        .map(|codec_id| parse_hevc_codec_id(codec_id).unwrap_or_else(|| panic!("{codec_id}")))
        .collect()
}

#[test]
fn invalid_hevc_codec_ids() {
    // Both hev1 and hvc1 should be supported.
    {
        let result = parse_hevc_codec_id("hev1.1.6.L93.B0").expect("valid");
        assert_eq!(result.codec, VideoCodec::HEVC);
        assert_eq!(result.profile, VideoCodecProfile::HevcMain);
        assert_eq!(result.level, 93);
    }
    {
        let result = parse_hevc_codec_id("hvc1.1.6.L93.B0").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::HevcMain);
        assert_eq!(result.level, 93);
    }

    // Check that codec id string with insufficient number of dot-separated
    // elements are rejected. There must be at least 4 elements: hev1/hvc1
    // prefix, profile, profile_compatibility, tier+level.
    {
        let result = parse_hevc_codec_id("hev1.1.6.L93").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::HevcMain);
        assert_eq!(result.level, 93);
    }
    for codec_id in [
        "hvc1",
        "hev1",
        "hvc1.",
        "hvc1..",
        "hvc1...",
        "hvc1....",
        "hvc1.1",
        "hvc1.1.",
        "hvc1.1..",
        "hvc1.1...",
        "hvc1.1.6",
        "hvc1.1.6.",
        "hvc1.1.6..",
        "hvc1.1.6...",
        "hvc1.1..L93",
        "hvc1.1..L93.",
        "hvc1.1..L93..",
        "hvc1..6",
        "hvc1..6.",
        "hvc1..6..",
        "hvc1..6...",
        "hvc1..6.L93",
        "hvc1..6.L93.",
        "hvc1..6.L93..",
    ] {
        assert!(parse_hevc_codec_id(codec_id).is_none(), "{codec_id}");
    }

    // Check that codec ids with empty constraint bytes are rejected.
    for codec_id in [
        "hvc1.1.6.L93.",
        "hvc1.1.6.L93..",
        "hvc1.1.6.L93...",
        "hvc1.1.6.L93....",
        "hvc1.1.6.L93.....",
        "hvc1.1.6.L93......",
        "hvc1.1.6.L93.......",
        "hvc1.1.6.L93.......0",
        "hvc1.1.6.L93.0.",
        "hvc1.1.6.L93.0..",
        "hvc1.1.6.L93.0..0",
        "hvc1.1.6.L93.0..0.0.0.0.0",
        "hvc1.1.6.L93.0.0.0.0.0.0.",
    ] {
        assert!(parse_hevc_codec_id(codec_id).is_none(), "{codec_id}");
    }

    // Different variations of general_profile_space (empty, 'A', 'B', 'C').
    assert!(parse_hevc_codec_id("hvc1.1.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.A1.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.B1.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.C1.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.D1.6.L93.B0").is_none());

    // general_profile_idc (the number after the first dot) must be a 5-bit
    // decimal-encoded number (between 0 and 31).
    assert!(parse_hevc_codec_id("hvc1.0.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.31.6.L93.B0").is_some());

    // Spec A.3.2: when general_profile_compatibility_flag[1] is equal to 1,
    // general_profile_compatibility_flag[2] should be equal to 1 as well.
    for result in hevc_accepts(&["hvc1.1.6.L93.B0", "hvc1.1.0.L93.B0", "hvc1.0.6.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcMain);
    }

    // Spec A.3.3.
    for result in hevc_accepts(&["hvc1.2.4.L93.B0", "hvc1.2.0.L93.B0", "hvc1.0.4.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcMain10);
    }

    // Spec A.3.4: when general_profile_compatibility_flag[3] is equal to 1,
    // general_profile_compatibility_flag[1] and
    // general_profile_compatibility_flag[2] should be equal to 1 as well.
    for result in hevc_accepts(&["hvc1.3.E.L93.B0", "hvc1.0.E.L93.B0", "hvc1.3.0.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcMainStillPicture);
    }

    // Spec A.3.5.
    for result in hevc_accepts(&["hvc1.4.10.L93.B0", "hvc1.4.0.L93.B0", "hvc1.0.10.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
    }

    // HEVC range extension 8b444.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.9E.28",
        "hvc1.4.10.L93.9E.20",
        "hvc1.4.10.L93.9E.8",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(8));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K444));
    }

    // HEVC range extension 10b422. For 8-bit 422, the constraint flag is the
    // same as 10-bit 422, so the bit depth will be 10 here to indicate the
    // maximum supported value.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.9D.28",
        "hvc1.4.10.L93.9D.20",
        "hvc1.4.10.L93.9D.8",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(10));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K422));
    }

    // HEVC range extension 10b444.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.9C.28",
        "hvc1.4.10.L93.9C.20",
        "hvc1.4.10.L93.9C.8",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(10));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K444));
    }

    // HEVC range extension 12b420.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.99.A0",
        "hvc1.4.10.L93.99.A8",
        "hvc1.4.10.L93.99.88",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(12));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K420));
    }

    // HEVC range extension 12b422.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.99.20",
        "hvc1.4.10.L93.99.28",
        "hvc1.4.0.L93.99.8",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(12));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K422));
    }

    // HEVC range extension 12b444.
    for result in hevc_accepts(&[
        "hvc1.4.10.L93.98.20",
        "hvc1.4.10.L93.98.28",
        "hvc1.4.0.L93.98.8",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(12));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K444));
    }

    // HEVC range extension 16b monochrome.
    {
        let result = parse_hevc_codec_id("hvc1.4.10.L93.91.C8").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(16));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K400));
    }

    // HEVC range extension 16b444.
    for result in hevc_accepts(&["hvc1.4.10.L93.90.20", "hvc1.4.10.L93.90.28"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcRext);
        assert_eq!(result.bit_depth, Some(16));
        assert_eq!(result.subsampling, Some(VideoChromaSampling::K444));
    }

    // max_bits_flag must be valid for range extension.
    assert!(parse_hevc_codec_id("hvc1.4.10.L93.90.C8").is_none());
    // max_422_flag/max_444_flag/max_monochrome_flag combination must be valid.
    assert!(parse_hevc_codec_id("hvc1.4.10.L93.99.48").is_none());

    // Spec A.3.6.
    for result in hevc_accepts(&["hvc1.5.20.L93.B0", "hvc1.5.0.L93.B0", "hvc1.0.20.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcHighThroughput);
    }
    // Spec G.11.1.1.
    for result in hevc_accepts(&["hvc1.6.40.L93.B0", "hvc1.6.0.L93.B0", "hvc1.0.40.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcMultiviewMain);
    }
    // Spec H.11.1.1.
    for result in hevc_accepts(&["hvc1.7.80.L93.B0", "hvc1.7.0.L93.B0", "hvc1.0.80.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcScalableMain);
    }
    // Spec I.11.1.1.
    for result in hevc_accepts(&["hvc1.8.100.L93.B0", "hvc1.8.0.L93.B0", "hvc1.0.100.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::Hevc3dMain);
    }
    // Spec A.3.7.
    for result in hevc_accepts(&["hvc1.9.200.L93.B0", "hvc1.9.0.L93.B0", "hvc1.0.200.L93.B0"]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcScreenExtended);
    }
    // Spec H.11.1.2.
    for result in hevc_accepts(&[
        "hvc1.10.400.L93.B0",
        "hvc1.10.0.L93.B0",
        "hvc1.0.400.L93.B0",
    ]) {
        assert_eq!(result.profile, VideoCodecProfile::HevcScalableRext);
    }
    // Spec A.3.8.
    for result in hevc_accepts(&[
        "hvc1.11.800.L93.B0",
        "hvc1.11.0.L93.B0",
        "hvc1.0.800.L93.B0",
    ]) {
        assert_eq!(
            result.profile,
            VideoCodecProfile::HevcHighThroughputScreenExtended
        );
    }

    // Unmatched general_profile_idc and general_profile_compatibility_flags.
    assert!(parse_hevc_codec_id("hvc1.12.1000.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.12.0.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.0.1000.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.-1.6.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.32.6.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.999.6.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.A.6.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1F.6.L93.B0").is_none());

    // general_profile_compatibility_flags is a 32-bit hex number.
    assert!(parse_hevc_codec_id("hvc1.1.0.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.FF.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.FFFF.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.FFFFFFFF.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.100000000.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.FFFFFFFFF.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.-1.L93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.0G.L93.B0").is_none());

    // general_tier_flag is encoded as either character 'L' (general_tier_flag
    // is 0) or character 'H' (general_tier_flag is 1).
    assert!(parse_hevc_codec_id("hvc1.1.6.L93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.0.H93.B0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.0.93.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.0.A93.B0").is_none());

    // general_level_idc is an 8-bit decimal-encoded number after the tier.
    assert_eq!(
        parse_hevc_codec_id("hvc1.1.6.L0.B0").expect("valid").level,
        0
    );
    assert_eq!(
        parse_hevc_codec_id("hvc1.1.6.L1.B0").expect("valid").level,
        1
    );
    // Level 3.1 (93 == 3.1 * 30).
    assert_eq!(
        parse_hevc_codec_id("hvc1.1.6.L93.B0").expect("valid").level,
        93
    );
    // Level 5 (150 == 5 * 30).
    assert_eq!(
        parse_hevc_codec_id("hvc1.1.6.L150.B0")
            .expect("valid")
            .level,
        150
    );
    assert_eq!(
        parse_hevc_codec_id("hvc1.1.6.L255.B0")
            .expect("valid")
            .level,
        255
    );
    assert!(parse_hevc_codec_id("hvc1.1.6.L256.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.6.L999.B0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.6.L-1.B0").is_none());

    // The elements after the fourth dot are hex-encoded bytes containing
    // constraint flags (up to 6 bytes). Trailing zero bytes may be omitted.
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.0.0.0.0.0.0").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.00.00.00.00.00.00").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.12").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.12.34.56").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.12.34.56.78.9A.BC").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.FF.FF.FF.FF.FF.FF").is_some());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.FF.FF.FF.FF.FF.FF.0").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.100").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.1FF").is_none());
    assert!(parse_hevc_codec_id("hvc1.1.6.L0.-1").is_none());
}

#[test]
fn invalid_dolby_vision_codec_ids() {
    // Codec dvav/dva1 should only contain profile 0.
    {
        let result = parse_dolby_vision_codec_id("dvav.00.07").expect("valid");
        assert_eq!(result.codec, VideoCodec::DolbyVision);
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile0);
        assert_eq!(result.level, 7);
    }
    {
        let result = parse_dolby_vision_codec_id("dva1.00.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile0);
        assert_eq!(result.level, 7);
    }
    assert!(parse_dolby_vision_codec_id("dvav.04.07").is_none());
    assert!(parse_dolby_vision_codec_id("dva1.04.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvav.05.07").is_none());
    assert!(parse_dolby_vision_codec_id("dva1.05.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvav.07.07").is_none());
    assert!(parse_dolby_vision_codec_id("dva1.07.07").is_none());

    // Codec dvhe/dvh1 should only contain profile 5, 7 and 20.
    {
        let result = parse_dolby_vision_codec_id("dvhe.05.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile5);
        assert_eq!(result.level, 7);
    }
    {
        let result = parse_dolby_vision_codec_id("dvh1.05.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile5);
        assert_eq!(result.level, 7);
    }
    {
        let result = parse_dolby_vision_codec_id("dvhe.07.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile7);
        assert_eq!(result.level, 7);
    }
    {
        let result = parse_dolby_vision_codec_id("dvh1.20.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile20);
        assert_eq!(result.level, 7);
    }
    assert!(parse_dolby_vision_codec_id("dvhe.00.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvh1.00.07").is_none());

    // Codec dav1 should only contain profile 10.
    {
        let result = parse_dolby_vision_codec_id("dav1.10.07").expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile10);
        assert_eq!(result.level, 7);
    }
    assert!(parse_dolby_vision_codec_id("dav1.05.07").is_none());
    assert!(parse_dolby_vision_codec_id("dav1.07.07").is_none());

    // Profiles 1, 2, 3, 4 and 6 are deprecated.
    assert!(parse_dolby_vision_codec_id("dvav.01.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.02.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.03.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.04.07").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.06.07").is_none());

    // Level should be two digit number and in the range [01, 13].
    assert!(parse_dolby_vision_codec_id("dvhe.05.00").is_none());
    for level in [1, 9, 10, 13] {
        let codec_id = format!("dvhe.05.{:02}", level);
        let result = parse_dolby_vision_codec_id(&codec_id).expect("valid");
        assert_eq!(result.profile, VideoCodecProfile::DolbyVisionProfile5);
        assert_eq!(result.level, level);
    }
    assert!(parse_dolby_vision_codec_id("dvhe.05.14").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.05.20").is_none());
    assert!(parse_dolby_vision_codec_id("dvhe.05.99").is_none());

    // Valid codec string is <FourCC>.<two digits profile>.<two digits level>.
    for codec_id in [
        "dvhe",
        "dvhe.",
        "dvhe..",
        "dvhe...",
        "dvhe....",
        "dvhe.5",
        "dvhe.5.",
        "dvhe.5..",
        "dvhe.5...",
        "dvhe.5.7",
        "dvhe.5.7.",
        "dvhe.5.7..",
        "dvhe.5.7...",
        "dvhe.05.7",
        "dvhe.05.007",
        "dvhe..5",
    ] {
        assert!(
            parse_dolby_vision_codec_id(codec_id).is_none(),
            "{codec_id}"
        );
    }
}
